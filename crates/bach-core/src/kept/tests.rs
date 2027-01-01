use bach_config::MAX_PROFILES;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bach_model::{Point, Scale, Turn, Wanted};

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "bach-kept-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn every_kind() -> Kept {
    without(vec![
        (
            "DEL-U2720Q-7XYZ".to_string(),
            Setting::Mode(Wanted {
                width: 2560,
                height: 1440,
                refresh_mhz: Some(143_912),
            }),
        ),
        (
            "DEL-U2720Q-7XYZ".to_string(),
            Setting::Scale(Scale::new(150).unwrap()),
        ),
        (
            "Bäcker monitor".to_string(),
            Setting::Turn(Turn::UpsideDown),
        ),
        ("port:HDMI-A-1".to_string(), Setting::Turn(Turn::Upright)),
        ("port:HDMI-A-1".to_string(), Setting::Off(true)),
        ("port:DP-2".to_string(), Setting::Off(false)),
        (
            "port:DP-2".to_string(),
            Setting::Mirror(Some("DEL-U2720Q-7XYZ".to_string())),
        ),
        ("port:DP-3".to_string(), Setting::Mirror(None)),
        ("port:DP-3".to_string(), Setting::Flip(true)),
        ("port:DP-2".to_string(), Setting::Flip(false)),
        (
            "port:DP-3".to_string(),
            Setting::Position(Point { x: -1920, y: 0 }),
        ),
    ])
}

fn without(changes: Changes) -> Kept {
    Kept {
        without: changes,
        within: BTreeMap::new(),
        ..Kept::default()
    }
}

#[test]
fn every_kept_setting_comes_back_as_it_was_written() {
    let kept = every_kind();
    assert_eq!(decode(&encode(&kept)), Some(kept));
    assert_eq!(decode(&encode(&Kept::default())), Some(Kept::default()));
}

#[test]
fn a_record_that_is_changed_or_of_another_format_is_refused() {
    let record = encode(&every_kind());
    for at in [0, HEADING.len() + 3, record.len() - 3] {
        let mut changed = record.clone();
        changed[at] ^= 1;
        assert_eq!(decode(&changed), None, "byte {at}");
    }
    assert_eq!(decode(&record[..record.len() - 1]), None);
    assert_eq!(decode(&vec![b'a'; RECORD_BYTES + 1]), None);
    for unknown in [
        &b"646464 brightness 50\n"[..],
        b"6162 scale 1.50\n",
        b"4A42 screen off\n",
        b"6162 position y=0 x=0\n",
        b"- screen off\n",
    ] {
        assert_eq!(
            decode(&forged(unknown)),
            None,
            "{:?}",
            String::from_utf8_lossy(unknown)
        );
    }
    assert_eq!(
        decode(&forged(b"6162 scale 1.5\n")).map(|kept| kept.without.len()),
        Some(1)
    );
    let mut wrong = record.clone();
    let sum_ends = HEADING.len()
        + 1
        + wrong[HEADING.len() + 1..]
            .iter()
            .position(|byte| *byte == b'\n')
            .unwrap();
    wrong[sum_ends - 1] = if wrong[sum_ends - 1] == b'0' {
        b'1'
    } else {
        b'0'
    };
    assert_eq!(decode(&wrong), None);
}

fn forged(body: &[u8]) -> Vec<u8> {
    let length = body.len().to_string();
    let mut record = format!("{HEADING}\n{length} {:016x}\n", checked(&length, body)).into_bytes();
    record.extend_from_slice(body);
    record
}

#[test]
fn all_eight_settings_of_each_of_the_64_monitors_are_written_and_no_more() {
    let full: Changes = (0..COMMANDED)
        .flat_map(|n| {
            let name = format!("DEL-U2720Q-{n:04}-a-long-serial-number");
            [
                Setting::Mode(Wanted {
                    width: 3840,
                    height: 2160,
                    refresh_mhz: Some(143_912),
                }),
                Setting::Scale(Scale::new(150).unwrap()),
                Setting::Turn(Turn::UpsideDown),
                Setting::Position(Point {
                    x: -16_000,
                    y: -16_000,
                }),
                Setting::Off(true),
                Setting::Mirror(Some(format!("DEL-U2720Q-{n:04}-another-long-serial"))),
                Setting::Flip(true),
                Setting::Main,
            ]
            .map(|setting| (name.clone(), setting))
        })
        .collect();
    assert_eq!(full.len(), 512);
    let record = encode(&without(full.clone()));
    assert!(record.len() <= RECORD_BYTES);
    assert_eq!(decode(&record), Some(without(full.clone())));
    let mut more = full.clone();
    more.push(("one too many".to_string(), Setting::Off(true)));
    assert_eq!(decode(&encode(&without(more))), Some(without(full)));
}

#[test]
fn the_file_is_read_written_and_reported_when_damaged() {
    let folder = Folder::new();
    let path = folder.0.join("kept-changes");
    assert_eq!(read(&path), Ok(Kept::default()));
    let keeper = keeper(
        path.clone(),
        folder.0.join("kept-changes.new"),
        folder.0.join("kept-changes.lock"),
    )
    .unwrap();
    keeper.put(encode(&every_kind()));
    assert!(keeper.finish(Duration::from_secs(60)));
    assert_eq!(read(&path), Ok(every_kind()));
    fs::write(&path, b"nonsense").unwrap();
    assert!(matches!(read(&path), Err(Unusable::Damaged(_))));
}

fn with_profiles() -> Kept {
    let mut kept = every_kind();
    kept.within = BTreeMap::from([
        ("Am Schreibtisch".to_string(), kept.without.clone()),
        (
            "in".to_string(),
            vec![("CMN-1417".to_string(), Setting::Off(true))],
        ),
    ]);
    kept
}

#[test]
fn what_was_kept_in_a_profile_comes_back_in_that_profile() {
    let kept = with_profiles();
    let record = encode(&kept);
    assert!(record.starts_with(HEADING_WITH_PROFILES.as_bytes()));
    assert_eq!(decode(&record), Some(kept.clone()));
    assert!(encode(&every_kind()).starts_with(HEADING.as_bytes()));
    let only = Kept {
        without: Vec::new(),
        ..kept
    };
    assert_eq!(decode(&encode(&only)), Some(only));
}

#[test]
fn a_line_of_a_profile_that_is_not_as_written_is_refused() {
    let written = |heading: &str, body: &str| {
        let length = body.len().to_string();
        let sum = checked(&length, body.as_bytes());
        decode(format!("{heading}\n{length} {sum:016x}\n{body}").as_bytes())
    };
    let line = "in 6162 6364 screen off\n";
    assert!(written(HEADING_WITH_PROFILES, line).is_some());
    assert_eq!(written(HEADING, line), None);
    assert_eq!(written(HEADING_WITH_PROFILES, "6364 screen off\n"), None);
    for broken in [
        "in 6364 screen off\n",
        "in in 6364 screen off\n",
        "in\n",
        "in 6162\n",
    ] {
        assert_eq!(written(HEADING_WITH_PROFILES, broken), None, "{broken}");
    }
}

#[test]
fn the_longest_record_can_be_read_again() {
    let long = "m".repeat(125);
    let changes = |monitors: usize| -> Changes {
        (0..monitors)
            .flat_map(|n| {
                let name = format!("{n:03}{long}");
                vec![(name, Setting::Mirror(Some(long.clone()))); 7]
            })
            .collect()
    };
    let kept = Kept {
        without: changes(COMMANDED),
        within: (0..MAX_PROFILES)
            .map(|n| (format!("{n:02}{}", "ש".repeat(30)), changes(COMMANDED)))
            .collect(),
        ..Kept::default()
    };
    let record = encode(&kept);
    assert!(record.len() <= RECORD_BYTES, "{}", record.len());
    assert_eq!(decode(&record), Some(kept));
}

fn with_saved() -> Kept {
    let mut kept = with_profiles();
    let whole = laid_over(
        &[wishing("DEL-U2720Q-7XYZ")],
        every_kind()
            .without
            .iter()
            .map(|(_, setting)| ("DEL-U2720Q-7XYZ", setting)),
    );
    kept.saved = vec![
        Saved {
            name: "Am Schreibtisch".to_string(),
            main: Vec::new(),
            wishes: vec![whole[0].clone(), wishing("a b")],
        },
        Saved {
            name: "in".to_string(),
            main: Vec::new(),
            wishes: vec![wishing("CMN-1417")],
        },
    ];
    kept.pick(vec!["CMN-1417".to_string()], None);
    kept.pick(
        vec!["DEL-U2720Q-7XYZ".to_string(), "a b".to_string()],
        Some("Am Schreibtisch".to_string()),
    );
    kept
}

#[test]
fn saved_profiles_and_picks_come_back_as_they_were_written() {
    let kept = with_saved();
    let record = encode(&kept);
    assert!(record.starts_with(HEADING_WITH_SAVED.as_bytes()));
    assert_eq!(decode(&record), Some(kept));
    let mut only = Kept::default();
    only.pick(vec!["m".to_string()], None);
    assert_eq!(decode(&encode(&only)), Some(only));
}

#[test]
fn a_line_of_a_saved_profile_that_is_not_as_written_is_refused() {
    let written = |body: &str| {
        let length = body.len().to_string();
        let sum = checked(&length, body.as_bytes());
        decode(format!("{HEADING_WITH_SAVED}\n{length} {sum:016x}\n{body}").as_bytes())
    };
    assert!(written("saved 6162\nmonitor 6364\ngives screen off\npicked 6162 6364\n").is_some());
    for broken in [
        "monitor 6364\n",
        "saved 6162\ngives screen off\n",
        "saved 6162\nmonitor 6364\ngives screen on\ngives screen off\n",
        "saved 2d61\nmonitor 6364\n",
        "saved\n",
        "picked\n",
        "picked 6162 zz\n",
    ] {
        assert_eq!(written(broken), None, "{broken}");
    }
}

#[test]
fn the_oldest_of_too_many_picks_is_forgotten_and_a_set_has_only_its_last() {
    let mut kept = Kept::default();
    for n in 0..=PICKS_KEPT {
        kept.pick(vec![format!("{n}")], None);
    }
    assert_eq!(kept.picks.len(), PICKS_KEPT);
    assert_eq!(kept.picks[0].monitors, ["1"]);
    kept.pick(vec!["1".to_string()], Some("Desk".to_string()));
    assert_eq!(kept.picks.len(), PICKS_KEPT);
    assert_eq!(kept.picks[0].monitors, ["2"]);
    assert_eq!(kept.picks.last().unwrap().profile.as_deref(), Some("Desk"));
}

#[test]
fn chosen_main_screens_come_back_in_their_order_under_a_heading_of_their_own() {
    let chosen = |names: &[&str]| -> Changes {
        let names = names.iter();
        names
            .map(|name| (name.to_string(), Setting::Main))
            .collect()
    };
    let mut kept = with_saved();
    kept.saved[0].main = vec!["a b".to_string(), "DEL-U2720Q-7XYZ".to_string()];
    let record = encode(&kept);
    assert!(record.starts_with(HEADING_WITH_MAIN.as_bytes()));
    assert_eq!(decode(&record), Some(kept));

    for kept in [
        without(chosen(&["LG", "a b"])),
        Kept {
            within: BTreeMap::from([("Desk".to_string(), chosen(&["b", "a"]))]),
            ..Kept::default()
        },
    ] {
        let record = encode(&kept);
        assert!(record.starts_with(HEADING_WITH_MAIN.as_bytes()));
        assert_eq!(decode(&record), Some(kept));
    }
    assert!(encode(&with_saved()).starts_with(HEADING_WITH_SAVED.as_bytes()));
}

#[test]
fn how_a_tablet_lies_and_its_drawing_area_come_back_as_they_were_written() {
    let rect = Rect {
        at: Point { x: 320, y: 0 },
        size: Size {
            width: 640,
            height: 400,
        },
    };
    let of = Size {
        width: 1707,
        height: 1067,
    };
    let on = |area| {
        let monitor = "Bäcker monitor".to_string();
        Some(DrawsOn { monitor, area })
    };
    for (turned, draws_on) in [
        (Turn::Upright, on(None)),
        (Turn::Upright, on(DrawingArea::new(rect, of))),
        (Turn::Right, on(DrawingArea::new(rect, of))),
        (Turn::Left, None),
        (Turn::UpsideDown, None),
    ] {
        let kept = Kept {
            tablet: Tablet { turned, draws_on },
            ..with_saved()
        };
        let record = encode(&kept);
        assert!(record.starts_with(HEADING_WITH_TABLET.as_bytes()));
        assert_eq!(decode(&record), Some(kept));
    }
}

#[test]
fn a_line_of_a_tablet_that_is_not_as_written_is_refused() {
    let written = |body: &str| {
        let length = body.len().to_string();
        let sum = checked(&length, body.as_bytes());
        decode(format!("{HEADING_WITH_TABLET}\n{length} {sum:016x}\n{body}").as_bytes())
    };
    assert!(written("tablet 6162 0 0 100 50 200 100\n").is_some());
    assert!(written("tablet turned left\ntablet 6162\n").is_some());
    for broken in [
        "tablet\n",
        "tablet active\n",
        "tablet 6162 0 0 100 50\n",
        "tablet 6162 0 0 100 50 200 100 7\n",
        "tablet 6162 +0 0 100 50 200 100\n",
        "tablet 6162 -1 0 100 50 200 100\n",
        "tablet 6162 101 0 100 50 200 100\n",
        "tablet 6162 0 0 0 0 200 100\n",
        "tablet 6162\ntablet 6162\n",
        "tablet 6162\ntablet turned left\n",
        "tablet turned\n",
        "tablet turned upright\n",
        "tablet turned sideways\n",
        "tablet turned left left\n",
        "saved 6162\n",
    ] {
        assert_eq!(written(broken), None, "{broken}");
    }
}

#[test]
fn a_line_of_main_screens_that_is_not_as_written_is_refused() {
    let written = |body: &str| {
        let length = body.len().to_string();
        let sum = checked(&length, body.as_bytes());
        decode(format!("{HEADING_WITH_MAIN}\n{length} {sum:016x}\n{body}").as_bytes())
    };
    assert!(written("saved 6162\nmain 6364\nmonitor 6364\n").is_some());
    for broken in [
        "main 6364\n",
        "saved 6162\nmain\nmonitor 6364\n",
        "saved 6162\nmonitor 6364\nmain 6364\n",
        "saved 6162\nmain 6364\nmain 6364\nmonitor 6364\n",
        "saved 6162\nmain 61 62 63 64 65 66 67 68 69\nmonitor 6364\n",
        "6364 main no\n",
    ] {
        assert_eq!(written(broken), None, "{broken}");
    }
}

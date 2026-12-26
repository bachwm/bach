use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{
    Patience, Shot, WM_SETTINGS, asks, in_control, seen_with, shot, strained, write_wm_settings,
};
use crate::guest::managed::{SEEN_WITHIN, process};
use crate::guest::{POLL, bachctl, say, send};

const PASSES_MS: u64 = 2_000;
const PASSES: Duration = Duration::from_millis(PASSES_MS);
const THERE_WITHIN: Duration = Duration::from_millis(800);
const TRIED_WITHIN: Duration = Duration::from_secs(90);
const KILLS: usize = 3;
const HELD: &str = "/run/bach-vm-holds-the-next-bach-wm";
const COLUMN: usize = 250;
const COMMITTED: (usize, usize) = (48, 719);
const NOT_THERE_YET: usize = 650;
const GREENER: u8 = 100;

pub(super) fn starts(program: &Path) -> String {
    format!(
        "\"/bin/sh\" \"-c\" \"while [ -e {HELD} ]; do sleep 0.05; done; exec \\\"$0\\\"\" \"{}\"",
        program.display()
    )
}

fn window(shot: &Shot) -> Option<(usize, usize)> {
    let green = |y: &usize| {
        let seen = shot.at((COLUMN, *y));
        seen.is_some_and(|[red, green, blue]| green.saturating_sub(red.max(blue)) >= GREENER)
    };
    let mut spots = (0..shot.pixels.len() / (3 * shot.width)).filter(green);
    let first = spots.next()?;
    Some((first, spots.next_back().unwrap_or(first)))
}

fn lacks(shot: &Shot, wanted: Option<(usize, usize)>) -> Vec<String> {
    let seen = window(shot);
    let wrong = (seen != wanted).then(|| {
        format!("the window stands from and to {seen:?} in column {COLUMN}, not {wanted:?}")
    });
    wrong.into_iter().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Looking,
    AtOnce,
    Unclear,
    Slid,
}

struct Since {
    asked: Duration,
    killed: Duration,
    gone: Duration,
    tried: Duration,
}

fn judged(stands: bool, strained: bool, since: &Since) -> Found {
    let in_time =
        since.asked < PASSES && since.killed <= THERE_WITHIN && since.tried < TRIED_WITHIN;
    match stands {
        true if in_time && !strained => Found::AtOnce,
        true => Found::Unclear,
        false if since.gone > THERE_WITHIN => Found::Slid,
        false => Found::Looking,
    }
}

fn switch() -> String {
    format!("workspace curve ms={PASSES_MS} ease=\"0 0 1 1\" style=slide;")
}

fn settings() -> String {
    format!("{WM_SETTINGS}animations {{ {} }}\n", switch())
}

fn slides(settings: &str, status: &str) -> bool {
    settings.contains(&switch()) && !strained(status)
}

pub(super) fn killed_on_the_way(bach: &Path, program: &Path) -> Result<(), String> {
    write_wm_settings(Some(&settings()))?;
    let begun = Instant::now();
    let until = begun + TRIED_WITHIN;
    let patience = || Patience::from(Instant::now()).at_most(until);
    let mut kills = 0;
    while Instant::now() < until && kills < KILLS {
        let first = in_control(bach, None)?;
        leaves(program, until)?;
        seen_with(patience(), bach, "an empty workspace", |shot| {
            lacks(shot, None)
        })?;
        if !will_slide(bach, program, until)? {
            break;
        }
        let asked = Instant::now();
        asks(program, &["workspace", "1"])?;
        if !on_its_way(bach, asked, until)? {
            seen_with(patience(), bach, "the window back at its place", |shot| {
                lacks(shot, Some(COMMITTED))
            })?;
            continue;
        }
        kills += 1;
        let found = killed(bach, first, asked, begun);
        let_go()?;
        let found = found?;
        in_control(bach, Some(first))?;
        match found {
            Found::AtOnce => {
                say("vm-guest: the window stood at its place at once when bach-wm was killed");
                return Ok(());
            }
            Found::Slid => {
                return Err(
                    "a window went on sliding after bach-wm was killed in the middle of a workspace switch"
                        .to_string(),
                );
            }
            Found::Looking | Found::Unclear => {}
        }
    }
    Err(format!(
        "no workspace switch was seen on its way and ended by a kill within {} s and {kills} kills; bachctl status said: {}",
        begun.elapsed().as_secs(),
        bachctl(bach, &["status"])?
    ))
}

fn leaves(program: &Path, until: Instant) -> Result<(), String> {
    loop {
        match asks(program, &["workspace", "2"]) {
            Err(_) if Instant::now() < until => sleep(POLL),
            asked => return asked.map(drop),
        }
    }
}

fn will_slide(bach: &Path, program: &Path, until: Instant) -> Result<bool, String> {
    while Instant::now() < until {
        let settings = asks(program, &["settings"])?;
        if slides(&settings, &bachctl(bach, &["status"])?) {
            return Ok(true);
        }
        sleep(POLL);
    }
    Ok(false)
}

fn killed(bach: &Path, first: u32, asked: Instant, tried: Instant) -> Result<Found, String> {
    fs::write(HELD, "").map_err(|e| format!("cannot write {HELD}: {e}"))?;
    let killed = Instant::now();
    send(first, "KILL")?;
    let gone = without(bach, first)?;
    loop {
        let begun = gone.elapsed();
        let stands = window(&shot(bach)?) == Some(COMMITTED);
        let since = Since {
            asked: asked.elapsed(),
            killed: killed.elapsed(),
            gone: begun,
            tried: tried.elapsed(),
        };
        let strained = stands && strained(&bachctl(bach, &["status"])?);
        match judged(stands, strained, &since) {
            Found::Looking => sleep(POLL),
            found => return Ok(found),
        }
    }
}

fn let_go() -> Result<(), String> {
    match fs::remove_file(HELD) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("cannot remove {HELD}: {e}")),
        _ => Ok(()),
    }
}

fn on_its_way(bach: &Path, asked: Instant, until: Instant) -> Result<bool, String> {
    while asked.elapsed() < PASSES && Instant::now() < until {
        if window(&shot(bach)?).is_some_and(|(_, bottom)| bottom < NOT_THERE_YET) {
            return Ok(Instant::now() < until);
        }
    }
    Ok(false)
}

fn without(bach: &Path, pid: u32) -> Result<Instant, String> {
    let begun = Instant::now();
    loop {
        if process(&bachctl(bach, &["wm"])?) != Some(pid) {
            return Ok(Instant::now());
        }
        if begun.elapsed() > SEEN_WITHIN {
            return Err(format!("Bach did not notice that bach-wm {pid} was killed"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(top: usize, bottom: usize) -> Shot {
        let width = 1024;
        let rows = (0..768).flat_map(|y| match (top..=bottom).contains(&y) {
            true => [127, 255, 127].repeat(width),
            false => vec![255; 3 * width],
        });
        Shot {
            width,
            pixels: rows.collect(),
        }
    }

    #[test]
    fn a_window_that_is_a_little_off_does_not_stand_at_its_place() {
        let (top, bottom) = COMMITTED;
        let stands = |shot: &Shot| lacks(shot, Some(COMMITTED)).is_empty();
        assert!(stands(&painted(top, bottom)));
        for (top, bottom) in [
            (top - 10, bottom - 10),
            (top - 1, bottom),
            (top, bottom + 1),
        ] {
            assert!(!stands(&painted(top, bottom)), "{top} {bottom}");
        }
        assert!(lacks(&painted(1, 0), None).is_empty());
        assert_eq!(window(&painted(0, 300)), Some((0, 300)));
    }

    #[test]
    fn only_a_window_that_is_there_in_time_with_animations_on_was_there_at_once() {
        let judged = |stands, strained, [asked, killed, gone, tried]: [u64; 4]| {
            let [asked, killed, gone, tried] =
                [asked, killed, gone, tried].map(Duration::from_millis);
            judged(
                stands,
                strained,
                &Since {
                    asked,
                    killed,
                    gone,
                    tried,
                },
            )
        };
        assert_eq!(judged(true, false, [1_900, 800, 100, 5_000]), Found::AtOnce);
        assert_eq!(judged(true, true, [1_900, 800, 100, 5_000]), Found::Unclear);
        assert_eq!(
            judged(true, false, [1_500, 900, 100, 5_000]),
            Found::Unclear
        );
        assert_eq!(
            judged(true, false, [2_000, 700, 100, 5_000]),
            Found::Unclear
        );
        assert_eq!(
            judged(true, false, [1_900, 800, 100, 90_000]),
            Found::Unclear
        );
        assert_eq!(
            judged(false, false, [1_000, 900, 800, 5_000]),
            Found::Looking
        );
        assert_eq!(judged(false, false, [1_000, 900, 801, 5_000]), Found::Slid);
    }

    #[test]
    fn a_switch_is_asked_for_only_when_it_will_slide() {
        let read = settings();
        assert!(slides(&read, "session: active\n"));
        assert!(!slides(
            &read,
            "effects: degraded: animations are left out\n"
        ));
        assert!(!slides(WM_SETTINGS, "session: active\n"));
    }

    #[test]
    fn bach_wm_waits_behind_the_gate() {
        let line = starts(Path::new("/run/bach-wm"));
        let gate = format!("while [ -e {HELD} ]; do sleep 0.05; done; exec \\\"$0\\\"");
        assert_eq!(
            line,
            format!("\"/bin/sh\" \"-c\" \"{gate}\" \"/run/bach-wm\"")
        );
    }
}

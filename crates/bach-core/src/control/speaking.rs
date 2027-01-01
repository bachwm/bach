use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::profiles::Profiles;
use bach_model::{OnTrial, Point, Rect, Scale, Setting, Size, Turn, Wanted};

use super::changing::{Asked, Done, LINES_MOST, No, Tried, What};
use super::reading::{Value, json};
use super::spoken::{Code, SILENT_LONGEST, SPEAKING_AT_ONCE, STATE_EVERY};
use super::state::{ABSENT_MOST, MODES_MOST, Monitor, Origin, PLACES_AT_LEAST, Shown, State};
use super::tablets::Tablets;
use super::*;
use crate::wayland::{LayoutTold, LayoutsTold, TabletTold};

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let folder =
            std::env::temp_dir().join(format!("bach-spoken-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Tmp(folder)
    }

    fn control(&self) -> Control {
        Control::bind(self.0.join("bach-wayland-1.sock")).unwrap()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Client(BufReader<UnixStream>);

impl Client {
    fn new(control: &Control, text: &str) -> Client {
        let stream = UnixStream::connect(control.path()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let mut client = Client(BufReader::new(stream));
        client.says(text);
        client
    }

    fn says(&mut self, text: &str) {
        self.0.get_mut().write_all(text.as_bytes()).unwrap();
    }

    fn line(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.0.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(json(&line)),
        }
    }

    fn open(&mut self) -> bool {
        let mut byte = [0_u8; 1];
        match self.0.read(&mut byte) {
            Ok(read) => read > 0,
            Err(error) => error.kind() == io::ErrorKind::WouldBlock,
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.get_mut().shutdown(std::net::Shutdown::Both);
    }
}

fn hd() -> ModeSeen {
    ModeSeen {
        width: 1920,
        height: 1080,
        refresh_mhz: 60_000,
    }
}

pub(crate) fn monitor(place: u64) -> Monitor {
    Monitor {
        id: Some(place + 100),
        place: Some(place),
        name: format!("DEL-U2720Q-{place}"),
        given: None,
        port: Some(format!("DP-{place}")),
        standing: "lit",
        why: None,
        shows: Some(Shown {
            mode: hd(),
            scale_percent: 150,
            turn: Turn::Upright,
            flipped: false,
            x: 0,
            y: -5,
            mirrors: None,
        }),
        modes: vec![hd()],
        settings: vec![(Setting::Scale(Scale::new(150).unwrap()), Origin::Guess)],
    }
}

fn absent(number: usize) -> Monitor {
    Monitor {
        id: None,
        place: None,
        name: format!("GONE-{number:03}"),
        given: None,
        port: None,
        standing: "unplugged",
        why: None,
        shows: None,
        modes: Vec::new(),
        settings: vec![(Setting::Off(true), Origin::Kept)],
    }
}

fn layout(layout: &str, variant: Option<&str>, name: &str) -> LayoutTold {
    LayoutTold {
        layout: Some(layout.to_string()),
        variant: variant.map(str::to_string),
        name: Some(name.to_string()),
    }
}

fn part(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        at: Point { x, y },
        size: Size { width, height },
    }
}

pub(crate) fn state() -> State {
    State {
        monitors: vec![monitor(1)],
        trial: None,
        main: Some(super::state::Main {
            id: 101,
            chosen: false,
        }),
        switches: None,
        profiles: Profiles {
            all: vec![super::profiles::Told {
                name: "Desk".to_string(),
                saved: true,
                fits: true,
                monitors: vec!["DEL-U2720Q-1".to_string()],
            }],
            in_use: Some("Desk".to_string()),
            automatic: false,
        },
        screens: Power::On,
        settings: Standing {
            source: Source::File,
            safe_mode: false,
            trouble: None,
        },
        locked: false,
        keyboard: Some(LayoutsTold {
            layouts: vec![
                layout("us", None, "English (US)"),
                layout("ru", Some("phonetic"), "Russian (phonetic)"),
            ],
            active: 0,
        }),
        tablets: Tablets {
            all: vec![TabletTold {
                name: "Intuos S".to_string(),
                sides_um: Some((152_000, 95_000)),
            }],
            turned: Turn::Right,
            area: Some(super::tablets::Area {
                monitor: Some(101),
                name: "DEL-U2720Q-1".to_string(),
                part: Some(part(320, 180, 640, 400)),
            }),
            kept: true,
        },
        captured: Vec::new(),
        captured_windows: 0,
        commit: Some("1882da3"),
        window_manager: Some(WmState::InControl { for_ms: 5 }),
    }
}

fn serve(control: &mut Control, now: Instant) -> Served {
    serve_with(control, now, &state())
}

fn serve_with(control: &mut Control, now: Instant, state: &State) -> Served {
    let told = state.line();
    control.serve(now, move |request| match request {
        Request::State => Said::Told(told.clone()),
        _ => "answered\n".to_string().into(),
    })
}

fn read(state: &State) -> Value {
    let line = state.line();
    assert_eq!(line.matches('\n').count(), 1);
    assert!(line.ends_with('\n'));
    let read: Value = json(&line);
    read["state"].clone()
}

#[test]
fn a_program_that_names_version_1_is_told_the_run_and_then_each_state_it_asks_for() {
    let tmp = Tmp::new("asks");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut client = Client::new(&control, "bach-control 1\n");
    let served = serve(&mut control, now);
    assert_eq!((served.greeted, served.answered, served.waiting), (1, 0, 1));
    let greeting = client.line().unwrap();
    assert_eq!(greeting["bach-control"].number(), Some(1));
    assert_eq!(greeting["speaks"], json("[1]"));
    let run = greeting["run"].text().to_string();
    assert_eq!(run.len(), 16);
    client.says("state\n");
    serve(&mut control, now);
    let told = client.line().unwrap();
    assert_eq!(told["state"]["monitors"][0]["id"].number(), Some(101));
    client.says("state\n");
    let changed = State {
        locked: true,
        ..state()
    };
    serve_with(&mut control, now + STATE_EVERY / 2, &state());
    assert_eq!(client.line(), None, "a state is made once in 50 ms");
    serve_with(&mut control, now + STATE_EVERY, &changed);
    assert_eq!(
        client.line().unwrap()["state"]["session"]["locked"],
        Value::Yes(true)
    );
    let mut second = Client::new(&control, &format!("bach-control 1 {run}\n"));
    serve(&mut control, now);
    assert_eq!(second.line().unwrap()["run"].text(), run);
}

#[test]
fn a_version_bach_does_not_speak_is_refused_with_those_it_speaks_and_the_connection_ends() {
    let tmp = Tmp::new("versions");
    let mut control = tmp.control();
    let now = Instant::now();
    for line in [
        "bach-control 2",
        "bach-control 0",
        "bach-control 01",
        "bach-control",
        "bach-control ",
        "bach-control one",
        "bach-control 99999999999999999999999999",
        "bach-control 2 0123",
    ] {
        let mut client = Client::new(&control, &format!("{line}\nstate\n"));
        let served = serve(&mut control, now);
        assert_eq!((served.turned_away, served.waiting), (1, 0), "{line}");
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "version", "{line}");
        assert_eq!(refused["speaks"], json("[1]"), "{line}");
        assert!(!client.open(), "{line}");
    }
}

#[test]
fn a_program_that_knew_an_earlier_bach_is_refused_with_run() {
    let tmp = Tmp::new("run");
    let now = Instant::now();
    let mut control = tmp.control();
    let mut client = Client::new(&control, "bach-control 1\n");
    serve(&mut control, now);
    let earlier = client.line().unwrap()["run"].text().to_string();
    drop(control);
    let mut control = tmp.control();
    for (line, code) in [
        (format!("bach-control 1 {earlier}\n"), "run"),
        (format!("bach-control 1 {earlier} more\n"), "unknown"),
    ] {
        let mut client = Client::new(&control, &line);
        serve(&mut control, now);
        assert_eq!(client.line().unwrap()["refused"]["code"].text(), code);
        assert!(!client.open());
    }
}

#[test]
fn a_request_bach_does_not_know_ends_the_connection_and_nothing_after_it_is_heard() {
    let tmp = Tmp::new("unknown");
    let mut control = tmp.control();
    let mut now = Instant::now();
    for line in ["dance 7", "", "state ", "STATE", "status", "\u{fffd}"] {
        let text = format!("bach-control 1\n{line}\nstate\nkeep\n");
        let mut client = Client::new(&control, &text);
        let mut asked = Vec::new();
        for _ in 0..4 {
            now += STATE_EVERY;
            control.serve(now, |request| {
                asked.push(request);
                String::new().into()
            });
        }
        assert_eq!(asked, [], "{line}");
        assert!(client.line().unwrap()["run"].text().len() == 16);
        assert_eq!(client.line().unwrap()["refused"]["code"].text(), "unknown");
        assert!(!client.open(), "{line}");
    }
}

#[test]
fn the_requests_of_bachctl_are_answered_beside_eight_programs_that_ask_and_a_ninth_is_told_busy() {
    let tmp = Tmp::new("busy");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut asking: Vec<Client> = (0..SPEAKING_AT_ONCE)
        .map(|_| {
            let client = Client::new(&control, "bach-control 1\n");
            serve(&mut control, now);
            client
        })
        .collect();
    assert!(asking.iter_mut().all(|client| client.line().is_some()));
    let mut ninth = Client::new(&control, "bach-control 1\n");
    let served = serve(&mut control, now);
    assert_eq!((served.turned_away, served.waiting), (1, 8));
    assert_eq!(ninth.line().unwrap()["refused"]["code"].text(), "busy");
    assert!(!ninth.open());
    let mut status = Client::new(&control, "status\n");
    assert_eq!(serve(&mut control, now).answered, 1);
    let mut text = String::new();
    status.0.read_to_string(&mut text).unwrap();
    assert_eq!(text, "answered\n");
    for client in &mut asking {
        client.says("state\n");
    }
    let mut made = 0;
    control.serve(now, |_| {
        made += 1;
        Said::Told(state().line())
    });
    assert_eq!(made, 1, "all who ask at once share one state");
    assert!(asking.iter_mut().all(|client| client.line().is_some()));
    drop(asking.pop());
    asking[0].says("state\n");
    asking[0]
        .0
        .get_ref()
        .shutdown(std::net::Shutdown::Write)
        .unwrap();
    let mut next = Client::new(&control, "bach-control 1\n");
    assert_eq!(serve(&mut control, now).waiting, 8, "a place is free");
    assert!(next.line().unwrap()["run"].text().len() == 16);
    let mut more = Client::new(&control, "bach-control 1\n");
    serve(&mut control, now + STATE_EVERY);
    assert_eq!(more.line().unwrap()["refused"]["code"].text(), "busy");
    assert!(asking[0].line().is_some(), "what it asked is answered");
}

#[test]
fn a_silent_program_is_let_go_after_ten_seconds_and_half_a_line_after_one() {
    let tmp = Tmp::new("silent");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut silent = Client::new(&control, "bach-control 1\n");
    let mut half = Client::new(&control, "bach-control 1\nsta");
    serve(&mut control, now);
    serve(&mut control, now);
    silent.line().unwrap();
    half.line().unwrap();
    let almost = now
        + REQUEST_WITHIN
            .checked_sub(Duration::from_millis(1))
            .unwrap();
    assert_eq!(serve(&mut control, almost).waiting, 2);
    assert_eq!(serve(&mut control, now + REQUEST_WITHIN).waiting, 1);
    assert_eq!(half.line().unwrap()["refused"]["code"].text(), "limit");
    assert!(!half.open());
    let almost = now
        + SILENT_LONGEST
            .checked_sub(Duration::from_millis(1))
            .unwrap();
    assert_eq!(serve(&mut control, almost).waiting, 1);
    assert_eq!(serve(&mut control, now + SILENT_LONGEST).waiting, 0);
    assert!(!silent.open());
}

#[test]
fn a_line_that_is_too_long_ends_the_connection() {
    let tmp = Tmp::new("long");
    let mut control = tmp.control();
    let now = Instant::now();
    let edge = "x".repeat(REQUEST_LONGEST);
    for (line, code) in [
        (format!("{edge}\n"), "unknown"),
        (format!("{edge}x\n"), "limit"),
        ("x".repeat(3 * REQUEST_LONGEST), "limit"),
    ] {
        let mut client = Client::new(&control, "bach-control 1\n");
        serve(&mut control, now);
        client.line().unwrap();
        client.says(&line);
        for _ in 0..3 {
            serve(&mut control, now);
        }
        assert_eq!(client.line().unwrap()["refused"]["code"].text(), code);
    }
}

#[test]
fn what_was_asked_before_the_client_stopped_writing_is_still_answered() {
    let tmp = Tmp::new("shut");
    let mut control = tmp.control();
    let mut now = Instant::now();
    let mut client = Client::new(&control, "bach-control 1\nstate\nstate\n");
    client
        .0
        .get_ref()
        .shutdown(std::net::Shutdown::Write)
        .unwrap();
    for _ in 0..6 {
        now += STATE_EVERY;
        serve(&mut control, now);
    }
    assert!(client.line().unwrap()["run"].text().len() == 16);
    assert!(client.line().unwrap()["state"]["monitors"].list().len() == 1);
    assert!(client.line().unwrap()["state"]["monitors"].list().len() == 1);
    assert!(!client.open());
}

fn crowd() -> State {
    let modes = (0..80).map(|number| ModeSeen {
        width: 1_000 + number,
        ..hd()
    });
    let mut crowded = state();
    crowded.monitors = (1..=40)
        .map(|place| Monitor {
            why: Some("\u{1}".repeat(1_000)),
            name: "\u{1}".repeat(128),
            given: Some("\u{1}".repeat(128)),
            modes: modes.clone().collect(),
            shows: Some(Shown {
                mode: ModeSeen {
                    width: 1_079,
                    ..hd()
                },
                ..monitor(place).shows.unwrap()
            }),
            ..monitor(place)
        })
        .chain((0..64).map(|number| Monitor {
            name: format!("{}{number}", "\u{1}".repeat(126)),
            ..absent(number)
        }))
        .collect();
    crowded
}

#[test]
fn a_large_state_is_read_slowly_while_bach_goes_on_and_an_unread_one_is_given_up() {
    let tmp = Tmp::new("slow");
    let mut control = tmp.control();
    let now = Instant::now();
    let crowded = crowd();
    let line = crowded.line();
    assert!(
        (240_000..spoken::ANSWER_LONGEST).contains(&line.len()),
        "{}",
        line.len()
    );
    let mut slow = Client::new(&control, "bach-control 1\nstate\n");
    let mut never = Client::new(&control, "bach-control 1\nstate\n");
    serve_with(&mut control, now, &crowded);
    serve_with(&mut control, now, &crowded);
    slow.line().unwrap();
    never.line().unwrap();
    let mut read = Vec::new();
    let mut part = vec![0_u8; 10_000];
    while read.last() != Some(&b'\n') {
        let got = slow.0.read(&mut part).unwrap();
        read.extend_from_slice(&part[..got]);
        assert_eq!(serve_with(&mut control, now, &crowded).waiting, 2);
    }
    assert_eq!(read, line.as_bytes());
    let late = now + SILENT_LONGEST;
    assert_eq!(serve_with(&mut control, late, &crowded).waiting, 0);
}

#[test]
fn a_state_says_how_many_monitors_and_modes_it_leaves_out() {
    let told = read(&crowd());
    let monitors = told["monitors"].list();
    assert_eq!(monitors.len(), PLACES_AT_LEAST + ABSENT_MOST);
    assert_eq!(told["more_monitors"].number(), Some(8));
    let modes = monitors[0]["modes"].list();
    assert_eq!(modes.len(), MODES_MOST);
    assert_eq!(monitors[0]["more_modes"].number(), Some(16));
    assert_eq!(modes[0]["width"].number(), Some(1_000));
    assert_eq!(
        modes[MODES_MOST - 1],
        monitors[0]["shows"]["mode"],
        "the mode it shows is always told"
    );
    for many in [3, MODES_MOST, MODES_MOST + 1] {
        let mut changed = crowd();
        changed.monitors.truncate(1);
        let changed_modes = &mut changed.monitors[0];
        changed_modes.modes.truncate(many);
        let shown = ModeSeen { width: 640, ..hd() };
        changed_modes.shows.as_mut().unwrap().mode = shown;
        let told = read(&changed);
        let monitor = &told["monitors"][0];
        let modes = monitor["modes"].list();
        assert_eq!(modes.len(), (many + 1).min(MODES_MOST));
        assert_eq!(modes.last().unwrap()["width"].number(), Some(640));
        let left_out = i64::try_from(many + 1 - modes.len()).unwrap();
        assert_eq!(monitor["more_modes"].number(), Some(left_out));
    }
    let mut twice = monitor(1);
    twice.modes = vec![hd(), hd()];
    let told = read(&State {
        monitors: vec![twice],
        ..state()
    });
    assert_eq!(told["monitors"][0]["modes"].list().len(), 1);
    assert_eq!(told["monitors"][0]["more_modes"].number(), Some(0));
}

fn tried(place: u64) -> Monitor {
    Monitor {
        settings: vec![(Setting::Turn(Turn::Left), Origin::Trial)],
        ..monitor(place)
    }
}

fn places(told: &Value) -> Vec<i64> {
    let monitors = told["monitors"].list();
    monitors
        .iter()
        .filter_map(|monitor| monitor["place"].number())
        .collect()
}

#[test]
fn every_name_on_trial_is_told_however_many_monitors_there_are() {
    let mut late = state();
    late.monitors = (1..40).map(monitor).chain([tried(40)]).collect();
    late.monitors.extend((0..63).map(absent));
    let told = read(&late);
    let expected: Vec<i64> = (1..32).chain([40]).collect();
    assert_eq!(places(&told), expected);
    assert_eq!(told["more_monitors"].number(), Some(8));

    late.monitors = (1..=7).map(monitor).chain((8..=40).map(tried)).collect();
    let told = read(&late);
    assert_eq!(places(&told), (8..=40).collect::<Vec<i64>>());
    assert_eq!(told["more_monitors"].number(), Some(7));

    let twin = Monitor {
        name: "DEL-U2720Q-1".to_string(),
        ..tried(65)
    };
    late.monitors = [twin].into_iter().chain((1..=64).map(tried)).collect();
    let told = read(&late);
    assert_eq!(places(&told), (1..=64).collect::<Vec<i64>>());
    assert_eq!(told["more_monitors"].number(), Some(1));
}

#[test]
fn a_state_tells_each_thing_by_its_name() {
    let mut full = state();
    full.monitors = vec![
        Monitor {
            given: Some("big".to_string()),
            settings: vec![
                (
                    Setting::Mode(Wanted {
                        width: 1920,
                        height: 1080,
                        refresh_mhz: Some(59_940),
                    }),
                    Origin::File,
                ),
                (Setting::Position(Point { x: -1, y: 2 }), Origin::Trial),
                (Setting::Mirror(Some("small one".to_string())), Origin::Kept),
                (Setting::Main, Origin::Profile),
            ],
            ..monitor(1)
        },
        absent(1),
    ];
    full.trial = Some(OnTrial {
        number: 7,
        clock: 2,
        left: 12_400,
        stands: false,
    });
    full.main = Some(super::state::Main {
        id: 101,
        chosen: true,
    });
    full.switches = Some(None);
    full.screens = Power::Off;
    full.settings.trouble = Some(Trouble::Mistakes(3));
    full.captured = vec![101, 104];
    full.captured_windows = 2;
    full.window_manager = None;
    let expected = json(
        &r#"{
        "bach": {"version": "THIS", "commit": "1882da3"},
        "monitors": [
            {
                "id": 101, "place": 1, "name": "DEL-U2720Q-1", "given": "big", "port": "DP-1",
                "plugged": true, "standing": "lit", "why": null,
                "shows": {
                    "mode": {"width": 1920, "height": 1080, "mhz": 60000}, "scale_percent": 150,
                    "turned": "upright", "flipped": false, "x": 0, "y": -5, "mirrors": null
                },
                "modes": [{"width": 1920, "height": 1080, "mhz": 60000}], "more_modes": 0,
                "settings": [
                    {"setting": "mode", "value": "1920x1080@59.94", "from": "file"},
                    {"setting": "position", "value": "x=-1 y=2", "from": "trial"},
                    {"setting": "mirror", "value": "small one", "from": "kept"},
                    {"setting": "main", "value": "yes", "from": "profile"}
                ]
            },
            {
                "id": null, "place": null, "name": "GONE-001", "given": null, "port": null,
                "plugged": false, "standing": "unplugged", "why": null, "shows": null,
                "modes": [], "more_modes": 0,
                "settings": [{"setting": "screen", "value": "off", "from": "kept"}]
            }
        ],
        "more_monitors": 0,
        "main": {"id": 101, "chosen": true},
        "trial": {
            "number": 7, "left_ms": 12400, "clock": 2, "stands": false,
            "switches": {"from": null}
        },
        "profiles": {
            "in_use": "Desk", "automatic": false,
            "all": [
                {"name": "Desk", "from": "saved", "fits": true, "monitors": ["DEL-U2720Q-1"]}
            ]
        },
        "screens": "off",
        "settings": {"source": "file", "safe_mode": false, "trouble": "mistakes", "mistakes": 3},
        "session": {"locked": false},
        "keyboard": {
            "layouts": [
                {"layout": "us", "variant": null, "name": "English (US)"},
                {"layout": "ru", "variant": "phonetic", "name": "Russian (phonetic)"}
            ],
            "active": 0
        },
        "tablets": {
            "all": [{"name": "Intuos S", "width_um": 152000, "height_um": 95000}],
            "turned": "right",
            "area": {
                "monitor": 101, "name": "DEL-U2720Q-1",
                "part": {"x": 320, "y": 180, "width": 640, "height": 400}
            },
            "kept": true
        },
        "captured": [101, 104],
        "captured_windows": 2,
        "window_manager": null
    }"#
        .replace("THIS", env!("CARGO_PKG_VERSION")),
    );
    assert_eq!(read(&full), expected);
    full.tablets.all[0].sides_um = None;
    full.tablets.area = Some(super::tablets::Area {
        monitor: None,
        name: "GONE-001".to_string(),
        part: None,
    });
    full.tablets.turned = Turn::Upright;
    full.tablets.kept = false;
    let tablets = json(
        r#"{
        "all": [{"name": "Intuos S", "width_um": null, "height_um": null}],
        "turned": "upright",
        "area": {"monitor": null, "name": "GONE-001", "part": null},
        "kept": false
    }"#,
    );
    assert_eq!(read(&full)["tablets"], tablets);
    full.tablets.area = None;
    assert_eq!(read(&full)["tablets"]["area"], Value::Null);
    full.keyboard = Some(LayoutsTold {
        layouts: vec![LayoutTold::default()],
        active: 1,
    });
    let unnamed =
        json(r#"{"layouts": [{"layout": null, "variant": null, "name": null}], "active": 1}"#);
    assert_eq!(read(&full)["keyboard"], unnamed);
    full.main = None;
    assert_eq!(read(&full)["main"], Value::Null);
    full.keyboard = None;
    assert_eq!(read(&full)["keyboard"], Value::Null);
}

#[test]
fn any_name_is_told_as_it_is_in_one_line_of_json() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let odd = [
        '"',
        '\\',
        '\n',
        '\r',
        '\0',
        '\u{7f}',
        '\u{9b}',
        '\u{2028}',
        '/',
        'é',
        '\u{1f600}',
    ];
    for _ in 0..500 {
        let name: String = (0..next() % 40)
            .map(|_| match next() % 3 {
                0 => odd[usize::try_from(next()).unwrap() % odd.len()],
                1 => char::from_u32(u32::try_from(next() % 0x11_0000).unwrap()).unwrap_or('x'),
                _ => char::from(u8::try_from(next() % 128).unwrap()),
            })
            .collect();
        let mut named = state();
        named.monitors[0].name.clone_from(&name);
        named.monitors[0].given = Some(name.clone());
        named.monitors[0].settings = vec![(Setting::Mirror(Some(name.clone())), Origin::File)];
        let told = read(&named);
        let monitor = &told["monitors"][0];
        assert_eq!(monitor["name"].text(), name);
        assert_eq!(monitor["given"].text(), name);
        assert_eq!(monitor["settings"][0]["value"].text(), name);
    }
}

#[test]
fn a_line_whose_end_comes_after_its_second_is_not_obeyed() {
    let tmp = Tmp::new("late-end");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut client = Client::new(&control, "bach-control 1\nsta");
    serve(&mut control, now);
    serve(&mut control, now);
    client.line().unwrap();
    client.says("te\n");
    let mut made = false;
    control.serve(now + REQUEST_WITHIN, |_| {
        made = true;
        Said::Told(state().line())
    });
    assert!(!made);
    assert_eq!(client.line().unwrap()["refused"]["code"].text(), "limit");
    assert!(!client.open());
}

const PAGE: &str = include_str!("../../../../docs/interfaces.md");

fn examples() -> Vec<Value> {
    PAGE.split("```json\n")
        .skip(1)
        .map(|part| json(part.split("```").next().unwrap()))
        .collect()
}

fn shape(value: &Value) -> Value {
    let named = |kind: &str| Value::Text(kind.to_string());
    match value {
        Value::Null => Value::Null,
        Value::Yes(_) => named("yes or no"),
        Value::Number(_) => named("number"),
        Value::Text(_) => named("text"),
        Value::List(items) => Value::List(items.iter().map(shape).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, value)| (name.clone(), shape(value)))
                .collect(),
        ),
    }
}

#[test]
fn the_examples_of_the_page_have_the_names_and_kinds_that_bach_tells() {
    let tmp = Tmp::new("page");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut told = |line: &str| {
        let mut client = Client::new(&control, line);
        serve(&mut control, now);
        client.line().unwrap()
    };
    let (greeting, refusal) = (told("bach-control 1\n"), told("bach-control 2\n"));
    let mut full = state();
    full.monitors[0].given = Some("big".to_string());
    full.trial = Some(OnTrial {
        number: 7,
        clock: 2,
        left: 12_400,
        stands: false,
    });
    full.switches = Some(Some("On the go".to_string()));
    let state = json(&full.line());
    let examples = examples();
    let done = json(&super::changing::answer(Ok(
        super::changing::Done::Changed(Some(7)),
    )));
    let window = |seen| crate::wayland::WindowTold {
        identifier: "2".to_string(),
        title: "Notes".to_string(),
        app: "org.notes".to_string(),
        seen,
        active: seen.is_some(),
    };
    let seen = part(0, 24, 960, 1056);
    let windows = json(&super::windows::line(&[window(Some(seen)), window(None)]));
    let open = json(&super::leaving::open(&[crate::wayland::OpenTold {
        window: 4,
        title: "notes.md".to_string(),
        app: "edit".to_string(),
    }]));
    let shown = json(&super::changing::answer(Ok(super::changing::Done::Shown(
        "profile".to_string(),
    ))));
    assert_eq!(examples.len(), 7);
    assert_eq!((&examples[1], &examples[4]), (&refusal, &done));
    let told = [greeting, refusal, state, windows, done, shown, open];
    for (example, told) in examples.iter().zip(told) {
        assert_eq!(shape(example), shape(&told));
    }
}

#[test]
fn the_page_names_every_word_the_state_can_say() {
    let words = [
        super::state::words(),
        crate::adapter::driver::standings(),
        spoken::codes(),
    ]
    .concat();
    assert!(words.len() >= 40, "{words:?}");
    for word in words {
        assert!(PAGE.contains(&format!("`{word}`")), "{word}");
    }
}

fn listener(control: &mut Control, now: Instant) -> Client {
    let mut client = Client::new(control, "bach-control 1\nwatch\n");
    serve(control, now);
    serve(control, now + STATE_EVERY);
    client.line().unwrap();
    client
}

fn on_trial(left: u64, clock: u64) -> State {
    State {
        trial: Some(OnTrial {
            number: 1,
            clock,
            left,
            stands: false,
        }),
        ..state()
    }
}

fn locked() -> State {
    State {
        locked: true,
        ..state()
    }
}

#[test]
fn a_program_that_watches_is_told_the_state_now_and_then_each_that_differs() {
    let tmp = Tmp::new("watch");
    let mut control = tmp.control();
    let mut now = Instant::now();
    let mut turn = |control: &mut Control, state: &State| {
        now += STATE_EVERY;
        serve_with(control, now, state).waiting
    };
    let mut client = Client::new(&control, "bach-control 1\nwatch\n");
    turn(&mut control, &state());
    turn(&mut control, &state());
    client.line().unwrap();
    assert_eq!(client.line().unwrap()["state"]["trial"], Value::Null);
    turn(&mut control, &locked());
    assert_eq!(client.line(), None, "it did not ask for the next one");
    client.says("next\n");
    turn(&mut control, &state());
    assert_eq!(client.line(), None, "it changed and changed back");
    turn(&mut control, &on_trial(15_000, 1));
    let told = client.line().unwrap();
    assert_eq!(told["state"]["trial"]["left_ms"].number(), Some(15_000));
    client.says("next\n");
    for second in 1..14 {
        turn(&mut control, &on_trial(15_000 - second * 1_000, 1));
    }
    assert_eq!(client.line(), None, "time passing is no change");
    turn(&mut control, &on_trial(1_000, 3));
    let told = client.line().unwrap();
    assert_eq!(told["state"]["trial"]["clock"].number(), Some(3));
    assert_eq!(told["state"]["trial"]["left_ms"].number(), Some(1_000));
    turn(&mut control, &state());
    client.says("next\n");
    turn(&mut control, &state());
    let told = client.line().expect("it differs already when it asks");
    assert_eq!(told["state"]["trial"], Value::Null);
    client.says("next\n");
    assert_eq!(turn(&mut control, &state()), 1);
    drop(client);
    assert_eq!(turn(&mut control, &state()), 0, "its place is free at once");
}

#[test]
fn each_listener_is_told_what_differs_from_what_it_was_told_itself() {
    let tmp = Tmp::new("speeds");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut quick = listener(&mut control, now);
    let mut slow = listener(&mut control, now + STATE_EVERY);
    quick.line().unwrap();
    slow.line().unwrap();
    quick.says("next\n");
    serve_with(&mut control, now + STATE_EVERY * 3, &locked());
    assert!(quick.line().is_some());
    quick.says("next\n");
    slow.says("next\n");
    serve_with(&mut control, now + STATE_EVERY * 4, &state());
    assert!(quick.line().is_some());
    assert_eq!(slow.line(), None, "it changed back before it asked");
    serve_with(&mut control, now + STATE_EVERY * 5, &locked());
    assert!(slow.line().is_some());
}

#[test]
fn sixteen_listen_beside_eight_that_ask_and_the_next_of_each_is_told_busy() {
    let tmp = Tmp::new("listeners");
    let mut control = tmp.control();
    let mut now = Instant::now();
    let mut listeners = Vec::new();
    for _ in 0..spoken::LISTENING_AT_ONCE {
        now += STATE_EVERY * 2;
        listeners.push(listener(&mut control, now));
    }
    let mut asking: Vec<Client> = (0..SPEAKING_AT_ONCE)
        .map(|_| {
            let mut client = Client::new(&control, "bach-control 1\n");
            serve(&mut control, now);
            client.line().unwrap();
            client
        })
        .collect();
    let mut ninth = Client::new(&control, "bach-control 1\n");
    assert_eq!(serve(&mut control, now).waiting, 24);
    assert_eq!(ninth.line().unwrap()["refused"]["code"].text(), "busy");
    asking[0].says("watch\n");
    now += STATE_EVERY * 2;
    assert_eq!(serve(&mut control, now).waiting, 23);
    assert_eq!(asking[0].line().unwrap()["refused"]["code"].text(), "busy");
    let status = Client::new(&control, "status\n");
    assert_eq!(serve(&mut control, now).answered, 1);
    drop(status);
    let mut gone = listeners.pop().unwrap();
    gone.says("next\n");
    drop(gone);
    let mut gone = asking.remove(1);
    gone.says("watch\n");
    drop(gone);
    asking[1].says("watch\n");
    serve(&mut control, now);
    now += STATE_EVERY * 2;
    serve(&mut control, now);
    assert_eq!(serve(&mut control, now).waiting, 21);
    assert!(asking[1].line().unwrap()["state"]["monitors"].list().len() == 1);
    now += SILENT_LONGEST;
    assert_eq!(serve(&mut control, now).waiting, 16, "listeners may wait");
}

#[test]
fn a_connection_that_watches_takes_only_next_and_one_that_does_not_takes_no_next() {
    let tmp = Tmp::new("only-next");
    let mut control = tmp.control();
    let mut now = Instant::now();
    for (lines, refused_at) in [
        ("next\n", 1),
        ("watch\nstate\n", 2),
        ("watch\nwatch\n", 2),
        ("state\nnext\n", 2),
    ] {
        let mut client = Client::new(&control, &format!("bach-control 1\n{lines}"));
        for _ in 0..5 {
            now += STATE_EVERY;
            serve(&mut control, now);
        }
        for _ in 0..refused_at {
            client.line().unwrap();
        }
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "unknown", "{lines}");
        assert!(!client.open());
    }
}

fn serve_and_try(control: &mut Control, now: Instant, tried: &mut Vec<Tried>) -> Served {
    let told = state().line();
    control.serve(now, |request| match request {
        Request::State => Said::Told(told.clone()),
        Request::Try(Tried::Keep(9)) => Said::Tried(Err(No {
            code: Code::Trial,
            line: None,
            text: "another".to_string(),
        })),
        Request::Try(one) => {
            tried.push(one.clone());
            Said::Tried(Ok(match one {
                Tried::Change { saw, .. } => Done::Changed(saw.map(|saw| saw + 1)),
                Tried::Keep(_) | Tried::Revert(_) | Tried::Profile { .. } | Tried::Tablet(_) => {
                    Done::Settled
                }
            }))
        }
        _ => "answered\n".to_string().into(),
    })
}

#[test]
fn the_windows_are_told_at_once_and_the_connection_goes_on() {
    let tmp = Tmp::new("windows");
    let mut control = tmp.control();
    let mut client = Client::new(&control, "bach-control 1\nwindows\nwindows\nstate\n");
    let mut now = Instant::now();
    for _ in 0..8 {
        now += STATE_EVERY;
        control.serve(now, |request| match request {
            Request::Windows => Said::Told("{\"windows\":[],\"more_windows\":0}\n".to_string()),
            _ => Said::Told(state().line()),
        });
    }
    client.line().unwrap();
    for _ in 0..2 {
        assert_eq!(client.line().unwrap()["more_windows"].number(), Some(0));
    }
    assert_eq!(
        client.line().unwrap()["state"]["captured_windows"].number(),
        Some(0)
    );
}

#[test]
fn logging_out_asks_tells_and_ends_and_a_listener_cannot() {
    use super::leaving::{Leaving, ends, open};
    let tmp = Tmp::new("logout");
    let mut control = tmp.control();
    let mut client = Client::new(
        &control,
        "bach-control 1\nlogout ask\nlogout open\nlogout show 7\nlogout end\nlogout end anyway\nlogout show +7\n",
    );
    let mut heard = Vec::new();
    let mut now = Instant::now();
    for _ in 0..10 {
        now += STATE_EVERY;
        control.serve(now, |request| match request {
            Request::Logout(asked) => {
                heard.push(asked);
                Said::Told(match asked {
                    Leaving::EndAnyway => ends(),
                    _ => open(&[]),
                })
            }
            _ => Said::Told(state().line()),
        });
    }
    let all = [
        Leaving::Ask,
        Leaving::Open,
        Leaving::Show(7),
        Leaving::End,
        Leaving::EndAnyway,
    ];
    assert_eq!(heard, all);
    client.line().unwrap();
    for _ in 0..4 {
        assert_eq!(client.line().unwrap()["more_open"].number(), Some(0));
    }
    assert!(matches!(client.line().unwrap()["done"], Value::Object(_)));
    let refused = client.line().unwrap();
    assert_eq!(refused["refused"]["code"].text(), "unknown");
    let mut watches = listener(&mut control, now);
    watches.says("logout end anyway\n");
    for turn in 1..4 {
        control.serve(now + STATE_EVERY * turn, |request| {
            assert!(!matches!(request, Request::Logout(_)));
            Said::Told(state().line())
        });
    }
    assert!(matches!(watches.line().unwrap()["state"], Value::Object(_)));
    let refused = watches.line().unwrap();
    assert_eq!(refused["refused"]["code"].text(), "unknown");
}

#[test]
fn a_logout_whose_caller_has_gone_away_is_off() {
    let tmp = Tmp::new("logout-gone");
    let mut control = tmp.control();
    let mut now = Instant::now();
    let mut asked = |stays: bool| {
        let mut client = Client::new(&control, "bach-control 1\n");
        for _ in 0..2 {
            now += STATE_EVERY;
            serve(&mut control, now);
        }
        client.line().unwrap();
        client.says("logout end anyway\n");
        let _client = stays.then_some(client);
        let mut heard = 0;
        for _ in 0..8 {
            now += STATE_EVERY;
            control.serve(now, |request| {
                heard += usize::from(matches!(request, Request::Logout(_)));
                Said::Told(super::leaving::open(&[]))
            });
        }
        heard
    };
    assert_eq!((asked(true), asked(false)), (1, 0));
}

#[test]
fn a_change_is_handed_over_whole_and_the_connection_goes_on() {
    let tmp = Tmp::new("change");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    let mut client = Client::new(&control, "bach-control 1\n");
    serve_and_try(&mut control, now, &mut tried);
    client.line().unwrap();
    client.says("change 7\nmonitor 3 mode 1920x1080\nmonitor 3 mirror 5\n");
    serve_and_try(&mut control, now, &mut tried);
    assert_eq!(tried, []);
    client.says("monitor 5 mirror none\nmonitor 5 position x=-5 y=0\nap");
    serve_and_try(&mut control, now, &mut tried);
    client.says("ply\nkeep 8\nkeep 9\nrevert 10\nchange none\napply\n");
    for _ in 0..5 {
        serve_and_try(&mut control, now, &mut tried);
    }
    let sets = |monitor, setting| Asked {
        monitor,
        what: What::Setting(setting),
    };
    let mode = Setting::Mode(Wanted {
        width: 1920,
        height: 1080,
        refresh_mhz: None,
    });
    assert_eq!(
        tried,
        [
            Tried::Change {
                saw: Some(7),
                asked: vec![
                    sets(3, mode),
                    Asked {
                        monitor: 3,
                        what: What::Mirror(5)
                    },
                    sets(5, Setting::Mirror(None)),
                    sets(5, Setting::Position(Point { x: -5, y: 0 })),
                ],
            },
            Tried::Keep(8),
            Tried::Revert(10),
            Tried::Change {
                saw: None,
                asked: vec![]
            },
        ]
    );
    assert_eq!(client.line().unwrap(), json("{\"done\":{\"trial\":8}}"));
    assert_eq!(client.line().unwrap(), json("{\"done\":{}}"));
    assert_eq!(
        client.line().unwrap(),
        json("{\"refused\":{\"code\":\"trial\",\"text\":\"another\"}}")
    );
    assert_eq!(client.line().unwrap(), json("{\"done\":{}}"));
    assert_eq!(client.line().unwrap(), json("{\"done\":{\"trial\":null}}"));
    client.says("state\n");
    serve_and_try(&mut control, now, &mut tried);
    assert!(client.line().is_some(), "a refused keep ends nothing");
}

#[test]
fn what_is_asked_of_a_profile_is_handed_over_with_the_trial_it_names() {
    use super::profiles::Asked as Of;
    let tmp = Tmp::new("profile");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    let mut client = Client::new(&control, "bach-control 1\n");
    serve_and_try(&mut control, now, &mut tried);
    client.line().unwrap();
    client.says("profile use none \"At home\"\nprofile use 7 \"Desk\"\nprofile automatic 8\nprofile save \"Desk\"\nprofile rename \"Desk\" \"At home\"\nprofile delete \"Desk\"\nprofile show \"Desk\"\n");
    for _ in 0..7 {
        serve_and_try(&mut control, now, &mut tried);
    }
    let (desk, home) = ("Desk".to_string(), "At home".to_string());
    let asks = |saw, asked| Tried::Profile { saw, asked };
    assert_eq!(
        tried,
        [
            asks(None, Of::Use(Some(home.clone()))),
            asks(Some(7), Of::Use(Some(desk.clone()))),
            asks(Some(8), Of::Use(None)),
            asks(None, Of::Save(desk.clone())),
            asks(None, Of::Rename(desk.clone(), home)),
            asks(None, Of::Delete(desk.clone())),
            asks(None, Of::Show(desk)),
        ]
    );
    for wrong in [
        "profile",
        "profile use \"Desk\"",
        "profile use 7 Desk",
        "profile use 7 \"Desk",
        "profile automatic",
        "profile save \"a\" \"b\"",
        "profile rename \"a\"",
        "profile forget \"a\"",
    ] {
        let mut client = Client::new(&control, &format!("bach-control 1\n{wrong}\n"));
        tried.clear();
        for _ in 0..2 {
            serve_and_try(&mut control, now, &mut tried);
        }
        client.line().unwrap();
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "unknown", "{wrong}");
        assert_eq!(tried, []);
    }
}

#[test]
fn what_is_asked_of_a_tablet_is_handed_over_and_anything_else_is_not_known() {
    use super::tablets::Asked as Of;
    let tmp = Tmp::new("tablet");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    let mut client = Client::new(&control, "bach-control 1\n");
    serve_and_try(&mut control, now, &mut tried);
    client.line().unwrap();
    client.says("tablet area active\ntablet area 3\ntablet area 3 x=320 y=-1 width=640 height=0\ntablet turned left\ntablet turned upright\ntablet keep\ntablet revert\n");
    for _ in 0..7 {
        serve_and_try(&mut control, now, &mut tried);
        assert_eq!(client.line().unwrap(), json("{\"done\":{}}"));
    }
    let wanted = [
        Of::Active,
        Of::Area(3, None),
        Of::Area(3, Some(part(320, -1, 640, 0))),
        Of::Turned(Turn::Left),
        Of::Turned(Turn::Upright),
        Of::Keep,
        Of::Revert,
    ];
    assert_eq!(tried, wanted.map(Tried::Tablet));
    for wrong in [
        "tablet",
        "tablet area",
        "tablet area big",
        "tablet area 3 x=320",
        "tablet area 3 320 180 640 400",
        "tablet area 3 y=180 x=320 width=640 height=400",
        "tablet area 3 x=320 y=180 width=-640 height=400",
        "tablet area active x=320 y=180 width=640 height=400",
        "tablet turned",
        "tablet turned sideways",
        "tablet turned left right",
        "tablet keep 7",
    ] {
        let mut client = Client::new(&control, &format!("bach-control 1\n{wrong}\n"));
        tried.clear();
        for _ in 0..2 {
            serve_and_try(&mut control, now, &mut tried);
        }
        client.line().unwrap();
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "unknown", "{wrong}");
        assert_eq!(tried, []);
    }
}

#[test]
fn a_change_with_a_wrong_line_is_read_to_its_end_and_refused_with_that_line() {
    let tmp = Tmp::new("wrong-line");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    let mut client = Client::new(&control, "bach-control 1\n");
    serve_and_try(&mut control, now, &mut tried);
    client.line().unwrap();
    for wrong in [
        "keep 7",
        "state",
        "change none",
        "",
        "monitor",
        "monitor 3",
        "monitor big scale 2",
        "monitor 3 colour red",
        "monitor 3 scale 7",
        "monitor 3 mirror DEL-1",
        "monitor 3 mirror 4 5",
        "monitor 3 scale 1.5",
        "monitor 99999999999999999999 scale 2",
    ] {
        client.says(&format!(
            "change none\nmonitor 3 scale 2\n{wrong}\nkeep 7\nmonitor x\napply\n"
        ));
        serve_and_try(&mut control, now, &mut tried);
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "setting", "{wrong}");
        assert_eq!(refused["refused"]["line"].number(), Some(2), "{wrong}");
    }
    assert_eq!(tried, []);
    client.says("keep 1\n");
    serve_and_try(&mut control, now, &mut tried);
    assert_eq!(tried, [Tried::Keep(1)]);
}

#[test]
fn a_change_that_is_too_long_or_not_whole_in_time_ends_the_connection_with_nothing_done() {
    let tmp = Tmp::new("half-change");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    let lines = |many: usize| -> String {
        (0..many)
            .map(|number| format!("monitor {number} scale 2\n"))
            .collect()
    };
    let mut whole = Client::new(&control, "bach-control 1\n");
    let mut long = Client::new(&control, "bach-control 1\n");
    let mut half = Client::new(&control, "bach-control 1\n");
    serve_and_try(&mut control, now, &mut tried);
    for client in [&mut whole, &mut long, &mut half] {
        client.line().unwrap();
    }
    whole.says(&format!("change none\n{}apply\n", lines(LINES_MOST)));
    serve_and_try(&mut control, now, &mut tried);
    assert_eq!(whole.line().unwrap()["done"]["trial"], Value::Null);
    assert_eq!(tried.len(), 1);
    tried.clear();
    long.says(&format!(
        "change none\n{}apply\nkeep 7\n",
        lines(LINES_MOST + 1)
    ));
    half.says("change none\nmonitor 3 scale 2\n");
    serve_and_try(&mut control, now, &mut tried);
    assert_eq!(long.line().unwrap()["refused"]["code"].text(), "limit");
    assert!(!long.open());
    serve_and_try(&mut control, now + REQUEST_WITHIN / 2, &mut tried);
    half.says("monitor 4 scale 2\n");
    serve_and_try(&mut control, now + REQUEST_WITHIN / 2, &mut tried);
    assert_eq!(half.line(), None);
    serve_and_try(&mut control, now + REQUEST_WITHIN, &mut tried);
    assert_eq!(half.line().unwrap()["refused"]["code"].text(), "limit");
    assert!(!half.open());
    let mut gone = Client::new(&control, "bach-control 1\nchange none\nmonitor 3 scale 2\n");
    serve_and_try(&mut control, now, &mut tried);
    serve_and_try(&mut control, now, &mut tried);
    gone.line().unwrap();
    drop(gone);
    assert_eq!(serve_and_try(&mut control, now, &mut tried).waiting, 1);
    assert_eq!(tried, []);
}

#[test]
fn a_request_bach_does_not_know_ends_the_connection_and_nothing_after_it_is_done() {
    let tmp = Tmp::new("unknown-then-keep");
    let mut control = tmp.control();
    let now = Instant::now();
    let mut tried = Vec::new();
    for line in [
        "paint blue",
        "change",
        "change seven",
        "change 7 8",
        "keep",
        "keep all",
        "revert -1",
        "apply",
        "monitor 3 scale 2",
    ] {
        let mut client = Client::new(&control, &format!("bach-control 1\n{line}\nkeep 7\n"));
        for _ in 0..3 {
            serve_and_try(&mut control, now, &mut tried);
        }
        client.line().unwrap();
        let refused = client.line().unwrap();
        assert_eq!(refused["refused"]["code"].text(), "unknown", "{line}");
        assert!(!client.open());
    }
    let mut watches = listener(&mut control, now);
    watches.line().unwrap();
    watches.says("keep 7\n");
    serve_and_try(&mut control, now + STATE_EVERY, &mut tried);
    let refused = watches.line().unwrap();
    assert_eq!(refused["refused"]["code"].text(), "unknown");
    assert_eq!(tried, []);
}

#[test]
fn a_change_names_one_main_screen_and_only_with_yes() {
    let asked = |lines: &[&str]| {
        let Some(super::changing::Begins::Change(mut change)) =
            super::changing::begins(b"change none", Instant::now())
        else {
            panic!("this begins a change");
        };
        for line in lines {
            change.takes(line.as_bytes());
        }
        change.applied().map_err(|no| (no.line, no.text))
    };
    let main = |monitor| Asked {
        monitor,
        what: What::Setting(Setting::Main),
    };
    assert_eq!(
        asked(&["monitor 5 main yes"]),
        Ok(Tried::Change {
            saw: None,
            asked: vec![main(5)],
        })
    );
    let (line, text) = asked(&[
        "monitor 5 main yes",
        "monitor 5 screen on",
        "monitor 6 main yes",
    ])
    .unwrap_err();
    assert_eq!(line, Some(3));
    assert!(text.contains("one main screen"), "{text}");
    for wrong in [
        "monitor 5 main no",
        "monitor 5 main",
        "monitor 5 main yes yes",
    ] {
        let (line, text) = asked(&[wrong]).unwrap_err();
        assert_eq!((line, text.as_str()), (Some(1), super::UNCLEAR_MAIN));
    }
}

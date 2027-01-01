use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use bach_model::{Point, Rect, Size, Turn};
use bach_screenshot::chooses_over;
use smithay::input::tablet::TabletDescriptor;

use super::hands::{LEFT, MOUSE, RIGHT};
use super::lock_screen::{Runs, until};
use super::penned::{TABLET, draws, hovers, lifts, touches};
use super::screenshots::{ENTER, ESCAPE, KEY_M, Stage};
use crate::control::state::{Monitor, Shown, State};
use crate::control::tablets::{self, Area, Tablets};
use crate::control::{ModeSeen, speaking, windows};

const KEY_A: u32 = 30;
const KEY_R: u32 = 19;
const FIRST: u64 = 101;
const DONE: &str = "{\"done\":{}}\n";
const YELLOW: [u8; 3] = [0x66, 0xd1, 0xff];
const BESIDE_THE_WINDOW: (f64, f64) = (20.0, 20.0);
const ON_THE_WINDOW: (f64, f64) = (640.0, 360.0);
const ON_THE_SAVE_BUTTON: (f64, f64) = (800.0, 640.0);
const PART: Rect = Rect {
    at: Point { x: 100, y: 100 },
    size: Size {
        width: 300,
        height: 200,
    },
};

#[derive(Default)]
struct Bach {
    state: String,
    windows: String,
    heard: Vec<String>,
}

impl Bach {
    fn answers(&mut self, request: &str) -> String {
        match request {
            "state" => self.state.clone(),
            "windows" => self.windows.clone(),
            other => {
                let words = other.strip_prefix("tablet ").unwrap();
                assert!(tablets::asked(words).is_some(), "{other}");
                self.heard.push(other.to_owned());
                DONE.to_owned()
            }
        }
    }
}

struct Picking {
    stage: Stage,
    bach: Arc<Mutex<Bach>>,
    runs: Runs,
}

fn plugs_in(stage: &mut Stage) {
    let about = TabletDescriptor {
        name: "Tablet".into(),
        usb_id: None,
        syspath: None,
    };
    let sides = Some((150.0, 100.0));
    stage.server.tablet_added(TABLET, &about, sides);
}

fn with_a_tablet() -> Stage {
    let mut stage = Stage::new();
    plugs_in(&mut stage);
    stage
}

fn state(stage: &Stage, turned: Turn, part: Option<Rect>) -> String {
    let monitors = stage.lit.iter().map(|lit| Monitor {
        shows: Some(Shown {
            mode: ModeSeen {
                width: lit.width.cast_unsigned(),
                height: lit.height.cast_unsigned(),
                refresh_mhz: lit.refresh.cast_unsigned(),
            },
            scale_percent: lit.scale * 100 / 120,
            turn: lit.turn,
            flipped: lit.flipped,
            x: lit.at.x,
            y: lit.at.y,
            mirrors: None,
        }),
        ..speaking::monitor(lit.place)
    });
    let area = part.map(|part| Area {
        monitor: Some(FIRST),
        name: stage.lit[0].called.clone(),
        part: Some(part),
    });
    let state = State {
        monitors: monitors.collect(),
        tablets: Tablets {
            all: stage.server.tablets_told(),
            turned,
            area,
            kept: true,
        },
        ..speaking::state()
    };
    state.line()
}

fn starts(stage: &mut Stage, bach: &Arc<Mutex<Bach>>) -> Runs {
    let (line, named) = stage.welcomes();
    let bach = Arc::clone(bach);
    let asks = move |request: &str| Some(bach.lock().unwrap().answers(request));
    thread::spawn(move || chooses_over(line, named, asks))
}

impl Picking {
    fn begins(mut stage: Stage, part: Option<Rect>) -> Self {
        let bach = Arc::new(Mutex::new(Bach {
            state: state(&stage, Turn::Upright, part),
            windows: windows::line(&stage.server.windows_told()),
            heard: Vec::new(),
        }));
        let runs = starts(&mut stage, &bach);
        stage.until("both screens are covered", &runs, Stage::is_covered);
        Self { stage, bach, runs }
    }

    fn bach(&self) -> MutexGuard<'_, Bach> {
        self.bach.lock().unwrap()
    }

    fn until(&mut self, what: &str, holds: impl FnMut(&mut Stage) -> bool) {
        self.stage.until(what, &self.runs, holds);
    }

    fn hears(&mut self, request: &str) {
        let bach = Arc::clone(&self.bach);
        self.until(request, |_| !bach.lock().unwrap().heard.is_empty());
        assert_eq!(std::mem::take(&mut self.bach().heard), [request]);
    }

    fn points(&mut self, at: (f64, f64)) {
        self.stage.server.pointer_to(at.0, at.1);
    }

    fn ends(mut self, heard: &[&str]) -> Stage {
        until("it ends", || {
            self.stage.goes_on();
            self.runs.is_finished().then_some(())
        });
        assert_eq!(self.bach().heard, heard);
        assert_eq!(self.runs.join().unwrap(), Ok(()));
        self.stage.goes_on();
        assert_eq!(self.stage.covered(), [false; 2]);
        self.stage
    }
}

fn dot(stage: &Stage, screen: usize, at: (i32, i32)) -> [u8; 3] {
    let dot = stage.sees(screen).at((at.0, at.1, 1, 1));
    let [blue, green, red, _] = dot.to_le_bytes();
    [blue, green, red]
}

fn is_dimmed(before: [u8; 3], now: [u8; 3]) -> bool {
    let mut both = before.into_iter().zip(now);
    before != now
        && both.all(|(before, now)| {
            let dimmed = u32::from(before) * 115 / 255;
            dimmed.abs_diff(now.into()) <= 2
        })
}

#[test]
fn a_drag_chooses_an_area_in_the_proportions_of_the_tablet_and_enter_keeps_it() {
    let stage = with_a_tablet();
    let on_the_window = (640, 360);
    let before = dot(&stage, 0, on_the_window);
    let mut picking = Picking::begins(stage, None);
    assert_eq!(dot(&picking.stage, 0, on_the_window), before);
    picking.stage.drags((100.0, 100.0), (400.0, 700.0));
    picking.hears("tablet area 101 x=100 y=100 width=300 height=200");
    picking.until("the rest is darker", |stage| {
        is_dimmed(before, dot(stage, 0, on_the_window))
    });
    picking.stage.presses(ENTER);
    let stage = picking.ends(&["tablet keep"]);
    assert_eq!(dot(&stage, 0, on_the_window), before);
}

#[test]
fn an_area_goes_to_the_other_monitor_with_the_button_held_and_escape_takes_it_back() {
    let mut picking = Picking::begins(with_a_tablet(), Some(PART));
    let (edge, inside) = ((301, 300), (320, 300));
    let before = dot(&picking.stage, 1, edge);
    picking.points((200.0, 150.0));
    picking.stage.server.button(MOUSE, LEFT, true);
    picking.points((900.0, 150.0));
    picking.points((1580.0, 150.0));
    picking.until("its edge is on the other monitor", |stage| {
        dot(stage, 1, edge) != before
    });
    assert_eq!(dot(&picking.stage, 1, inside), before);
    for key in [KEY_M, KEY_A, ENTER] {
        picking.stage.presses(key);
    }
    picking.stage.server.button(MOUSE, LEFT, false);
    picking.hears("tablet area 102 x=200 y=100 width=300 height=200");
    picking.stage.presses(ESCAPE);
    picking.ends(&["tablet revert"]);
}

#[test]
fn clicks_and_keys_choose_a_window_a_whole_monitor_and_the_active_one() {
    let mut picking = Picking::begins(with_a_tablet(), None);
    picking.points(ON_THE_WINDOW);
    picking.stage.clicks(LEFT);
    picking.hears("tablet area 101 x=490 y=260 width=300 height=200");
    picking.points((1500.0, 300.0));
    picking.stage.presses(KEY_M);
    picking.hears("tablet area 102");
    picking.stage.presses(KEY_A);
    picking.hears("tablet area active");
    picking.points(BESIDE_THE_WINDOW);
    picking.stage.clicks(LEFT);
    picking.hears("tablet area 101");
    picking.points(ON_THE_SAVE_BUTTON);
    picking.stage.clicks(LEFT);
    picking.ends(&["tablet keep"]);
}

#[test]
fn a_key_turns_the_tablet_and_the_frame_stands_as_bach_turned_it() {
    let around_the_middle = |width: u32, height: u32| Rect {
        at: Point {
            x: 640 - (width / 2).cast_signed(),
            y: 360 - (height / 2).cast_signed(),
        },
        size: Size { width, height },
    };
    let stage = with_a_tablet();
    let seen = |stage: &Stage| [(580, 370), (640, 420)].map(|at| dot(stage, 0, at));
    let before = seen(&stage);
    let framed = move |stage: &Stage| {
        let [beside, below] = seen(stage);
        [beside == before[0], below == before[1]]
    };
    let mut picking = Picking::begins(stage, Some(around_the_middle(150, 100)));
    assert_eq!(framed(&picking.stage), [true, false]);
    let on_its_side = Some(around_the_middle(100, 150));
    let told = state(&picking.stage, Turn::Right, on_its_side);
    picking.bach().state = told;
    picking.stage.presses(KEY_R);
    picking.hears("tablet turned right");
    picking.until("the frame stands on its side", |stage| {
        framed(stage) == [false, true]
    });
    picking.stage.presses(KEY_R);
    picking.hears("tablet turned upside-down");
    picking.stage.presses(ENTER);
    picking.ends(&["tablet keep"]);
}

#[test]
fn a_second_start_ends_by_itself_and_the_right_button_changes_nothing() {
    let mut picking = Picking::begins(with_a_tablet(), Some(PART));
    let second = starts(&mut picking.stage, &picking.bach);
    picking.until("the second start ends", |_| second.is_finished());
    assert_eq!(second.join().unwrap(), Ok(()));
    picking.points(BESIDE_THE_WINDOW);
    picking.stage.clicks(RIGHT);
    picking.ends(&[]);
}

#[test]
fn the_pen_is_a_dot_that_presses_nothing() {
    let mut picking = Picking::begins(with_a_tablet(), None);
    hovers(&mut picking.stage.server, (0.5, 0.5));
    picking.until("the pen is seen where it points", |stage| {
        dot(stage, 0, (640, 360)) == YELLOW
    });
    picking.until("no pointer is drawn beside it", |stage| {
        stage.server.pointer(Point { x: 0, y: 0 }, 1.0).is_empty()
    });
    for (from, to) in [((0.5, 0.5), (0.6, 0.6)), ((0.625, 0.828), (0.625, 0.828))] {
        touches(&mut picking.stage.server, from);
        draws(&mut picking.stage.server, to);
        lifts(&mut picking.stage.server, to);
    }
    picking.until("the pen is seen on the button", |stage| {
        dot(stage, 0, (800, 640)) == YELLOW
    });
    assert_eq!(picking.bach().heard, [""; 0]);
    picking.points(BESIDE_THE_WINDOW);
    picking.stage.clicks(LEFT);
    picking.hears("tablet area 101");
    picking.stage.presses(ENTER);
    picking.ends(&["tablet keep"]);
}

#[test]
fn a_monitor_that_gets_another_size_ends_it_and_takes_the_change_back() {
    let mut picking = Picking::begins(with_a_tablet(), None);
    picking.points(BESIDE_THE_WINDOW);
    picking.stage.clicks(LEFT);
    picking.hears("tablet area 101");
    picking.stage.makes_the_second_monitor_smaller();
    picking.ends(&["tablet revert"]);
}

#[test]
fn it_waits_until_a_tablet_is_plugged_in() {
    let on_the_hint = (560, 654);
    let stage = Stage::new();
    let before = dot(&stage, 0, on_the_hint);
    let mut picking = Picking::begins(stage, None);
    assert_ne!(dot(&picking.stage, 0, on_the_hint), before);
    for key in [ENTER, KEY_M, KEY_A] {
        picking.stage.presses(key);
    }
    picking.points(BESIDE_THE_WINDOW);
    picking.stage.clicks(LEFT);
    let on_the_tablet = (550, 640);
    let before = dot(&picking.stage, 0, on_the_tablet);
    plugs_in(&mut picking.stage);
    let told = state(&picking.stage, Turn::Upright, None);
    picking.bach().state = told;
    picking.until("the tablet is shown", |stage| {
        dot(stage, 0, on_the_tablet) != before
    });
    assert_eq!(picking.bach().heard, [""; 0]);
    picking.stage.presses(KEY_M);
    picking.hears("tablet area 101");
    picking.stage.presses(ESCAPE);
    picking.ends(&["tablet revert"]);
}

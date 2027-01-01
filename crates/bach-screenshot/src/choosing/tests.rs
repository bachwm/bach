use std::cell::RefCell;

use bach_theme::BUILT_IN;

use super::*;

const DONE: &str = "{\"done\":{}}";
const TABLET: &str = "{\"name\":\"Tablet\",\"width_um\":160000,\"height_um\":100000}";
const WINDOWS: &str =
    "{\"windows\":[{\"seen\":{\"x\":600,\"y\":300,\"width\":400,\"height\":300},\"active\":true}]}";
const ON_THE_ROTATE_BUTTON: (f64, f64) = (1060.0, 1000.0);
const ON_THE_SAVE_BUTTON: (f64, f64) = (1140.0, 1000.0);
const TABLETS: &str = "\"tablets\":{\"turned\":\"";

type Heard = Rc<RefCell<Vec<String>>>;

fn state(tablets: &str, area: &str) -> String {
    let monitor = |id: u32, port: &str, width: u32, height: u32| {
        format!(
            "{{\"id\":{id},\"port\":\"{port}\",\"shows\":{{\"mode\":{{\"width\":{width},\
             \"height\":{height}}},\"turned\":\"upright\"}}}}"
        )
    };
    let (large, small) = (
        monitor(3, "DP-1", 1920, 1080),
        monitor(8, "DP-2", 1500, 900),
    );
    format!(
        "{{\"state\":{{\"monitors\":[{small},{large}],\
         {TABLETS}upright\",\"all\":[{tablets}],\"area\":{area},\"kept\":true}}}}}}"
    )
}

fn screens() -> [(String, Area); 2] {
    let area = |x, width, height| Area {
        x,
        y: 0.0,
        width,
        height,
    };
    [
        ("DP-1".to_owned(), area(0.0, 1920.0, 1080.0)),
        ("DP-2".to_owned(), area(1920.0, 1000.0, 600.0)),
    ]
}

struct Picker {
    choosing: Choosing,
    look: Look,
    texts: Texts,
    heard: Heard,
    state: Rc<RefCell<String>>,
}

fn picker(tablets: &str, area: &str) -> Picker {
    picker_with(tablets, area, |_| DONE)
}

fn picker_with(tablets: &str, area: &str, answers: fn(&str) -> &'static str) -> Picker {
    let look = Look::new(BUILT_IN.dark).unwrap();
    let texts = Texts::of_the_tablet(|_| None);
    let heard = Heard::default();
    let told = Rc::new(RefCell::new(state(tablets, area)));
    let (hears, tells) = (Rc::clone(&heard), Rc::clone(&told));
    let asks = move |request: &str| {
        Some(match request {
            "state" => tells.borrow().clone(),
            "windows" => WINDOWS.to_owned(),
            other => {
                if let Some(turned) = other.strip_prefix("tablet turned ") {
                    let told = tells.borrow().clone();
                    let (before, after) = told.split_once(TABLETS).unwrap();
                    let (_, after) = after.split_once('"').unwrap();
                    *tells.borrow_mut() = format!("{before}{TABLETS}{turned}\"{after}");
                }
                hears.borrow_mut().push(other.to_owned());
                answers(other).to_owned()
            }
        })
    };
    Picker {
        choosing: Choosing::new(Box::new(asks), &screens(), &look.faces, &texts).unwrap(),
        look,
        texts,
        heard,
        state: told,
    }
}

impl Picker {
    fn drags(&mut self, screen: usize, from: (f64, f64), to: (f64, f64)) {
        self.choosing.has_the_mouse(screen, from);
        self.choosing.presses(screen, from);
        self.choosing.has_the_mouse(screen, to);
        self.choosing.lets_go();
    }

    fn clicks(&mut self, at: (f64, f64)) {
        self.drags(0, at, at);
    }

    fn shows(&mut self, screen: usize) -> Shows {
        let onto = [((1920, 1080), 1.0), ((1500, 900), 1.5)][screen];
        self.choosing.wanted(screen, onto, &self.look, &self.texts)
    }

    fn goes_on(&mut self, now: Instant) -> Goes {
        self.choosing.goes_on(now, &self.look.faces, &self.texts)
    }

    fn heard(&self) -> Vec<String> {
        self.heard.borrow_mut().drain(..).collect()
    }
}

const fn dots(x: u32, y: u32, width: u32, height: u32) -> Option<Dots> {
    Some(Dots {
        x,
        y,
        width,
        height,
    })
}

#[test]
fn it_begins_with_the_area_that_bach_has() {
    let part = "{\"monitor\":8,\"part\":{\"x\":100,\"y\":40,\"width\":320,\"height\":200}}";
    for (area, on_the_first, on_the_second) in [
        ("null", dots(0, 0, 1920, 1080), None),
        ("{\"monitor\":8,\"part\":null}", None, dots(0, 0, 1500, 900)),
        (part, None, dots(150, 60, 480, 300)),
        (
            "{\"monitor\":null,\"part\":null}",
            dots(0, 0, 1920, 1080),
            None,
        ),
        (
            "{\"monitor\":5,\"part\":null}",
            dots(0, 0, 1920, 1080),
            None,
        ),
    ] {
        let mut picker = picker(TABLET, area);
        assert_eq!(picker.shows(0).mark, on_the_first, "{area}");
        assert_eq!(picker.shows(1).mark, on_the_second, "{area}");
        assert_eq!(picker.heard(), [""; 0]);
    }
}

#[test]
fn bach_hears_of_the_area_when_the_mouse_lets_go_and_keeps_it_at_the_button() {
    let mut picker = picker(TABLET, "null");
    picker.drags(1, (100.0, 40.0), (420.0, 500.0));
    assert_eq!(
        picker.heard(),
        ["tablet area 8 x=100 y=40 width=320 height=200"]
    );
    picker.drags(1, (90.0, 30.0), (90.0, 30.0));
    assert_eq!(picker.heard(), ["tablet area 8"]);
    picker.clicks((700.0, 400.0));
    assert_eq!(
        picker.heard(),
        ["tablet area 3 x=560 y=300 width=480 height=300"]
    );
    assert!(matches!(picker.goes_on(Instant::now()), Goes::On));
    picker.clicks(ON_THE_SAVE_BUTTON);
    assert_eq!(picker.heard(), ["tablet keep"]);
    assert!(matches!(picker.goes_on(Instant::now()), Goes::Over));
    assert_eq!(picker.choosing.ended(), Ok(()));
}

#[test]
fn the_button_turns_the_tablet_by_a_quarter_and_takes_the_area_as_bach_turned_it() {
    let mut picker = picker(TABLET, "null");
    picker.clicks(ON_THE_ROTATE_BUTTON);
    picker.drags(0, (100.0, 100.0), (420.0, 260.0));
    let area = "tablet area 3 x=100 y=100 width=100 height=160";
    assert_eq!(picker.heard(), ["tablet turned right", area]);
    assert_eq!(picker.shows(0).mark, dots(100, 100, 100, 160));

    let part = "{\"monitor\":3,\"part\":{\"x\":70,\"y\":130,\"width\":160,\"height\":100}}";
    let turned = state(TABLET, part).replace("upright\",\"all", "right\",\"all");
    *picker.state.borrow_mut() = turned;
    for word in ["upside-down", "left", "upright", "right"] {
        picker.clicks(ON_THE_ROTATE_BUTTON);
        assert_eq!(picker.heard(), [format!("tablet turned {word}")]);
        assert_eq!(picker.shows(0).mark, dots(70, 130, 160, 100));
    }
    picker.choosing.gives_up();
    picker.clicks(ON_THE_ROTATE_BUTTON);
    assert_eq!(picker.heard(), ["tablet revert"]);
}

#[test]
fn a_bach_that_does_not_tell_how_the_tablet_lies_after_a_turn_ends_it() {
    let mut picker = picker(TABLET, "null");
    let silent = picker.state.borrow().replace("\"state\"", "\"\"");
    *picker.state.borrow_mut() = silent;
    picker.clicks(ON_THE_ROTATE_BUTTON);
    picker.clicks(ON_THE_SAVE_BUTTON);
    assert_eq!(picker.heard(), ["tablet turned right"]);
    let silent = Err("Bach does not answer".to_owned());
    assert_eq!(picker.choosing.ended(), silent);
}

#[test]
fn it_begins_with_the_tablet_as_it_lies() {
    for (word, wide, high) in [
        ("upright", 320, 200),
        ("right", 125, 200),
        ("upside-down", 320, 200),
        ("left", 125, 200),
        ("sideways", 320, 200),
    ] {
        let mut picker = picker("", "null");
        let told = state(TABLET, "null").replace("upright\",\"all", &format!("{word}\",\"all"));
        *picker.state.borrow_mut() = told;
        picker.goes_on(picker.choosing.looks);
        picker.drags(0, (100.0, 100.0), (420.0, 300.0));
        let area = format!("tablet area 3 x=100 y=100 width={wide} height={high}");
        assert_eq!(picker.heard(), [area], "{word}");
    }
}

#[test]
fn giving_up_goes_back_only_when_something_was_changed() {
    let mut untouched = picker(TABLET, "null");
    untouched.choosing.gives_up();
    assert_eq!(untouched.heard(), [""; 0]);
    let mut changed = picker(TABLET, "null");
    changed.clicks((50.0, 50.0));
    changed.choosing.gives_up();
    assert_eq!(changed.heard(), ["tablet area 3", "tablet revert"]);
    for picker in [&mut untouched, &mut changed] {
        assert!(matches!(picker.goes_on(Instant::now()), Goes::Over));
    }
}

#[test]
fn a_drag_that_ends_after_giving_up_changes_nothing_more() {
    let mut picker = picker(TABLET, "null");
    picker.clicks((50.0, 50.0));
    picker.choosing.presses(0, (100.0, 100.0));
    picker.choosing.has_the_mouse(0, (420.0, 300.0));
    picker.choosing.gives_up();
    picker.choosing.lets_go();
    assert_eq!(picker.heard(), ["tablet area 3", "tablet revert"]);
}

#[test]
fn a_press_on_the_bar_that_ends_elsewhere_does_nothing() {
    let mut picker = picker(TABLET, "null");
    let shape = picker.choosing.has_the_mouse(0, ON_THE_SAVE_BUTTON);
    assert_eq!(shape, Shape::Pointer);
    picker.drags(0, ON_THE_SAVE_BUTTON, (700.0, 400.0));
    let beside_the_buttons = (960.0, 951.0);
    let shape = picker.choosing.has_the_mouse(0, beside_the_buttons);
    assert_eq!(shape, Shape::Default);
    picker.clicks(beside_the_buttons);
    assert_eq!(picker.heard(), [""; 0]);
    assert!(matches!(picker.goes_on(Instant::now()), Goes::On));
}

#[test]
fn the_mouse_shows_what_a_drag_would_do() {
    let mut picker = picker(TABLET, "null");
    let shape = |picker: &mut Picker, at| picker.choosing.has_the_mouse(0, at);
    assert_eq!(shape(&mut picker, (700.0, 400.0)), Shape::Crosshair);
    picker.drags(0, (100.0, 100.0), (420.0, 300.0));
    assert_eq!(shape(&mut picker, (200.0, 200.0)), Shape::Move);
    assert_eq!(shape(&mut picker, (421.0, 299.0)), Shape::NwseResize);
}

#[test]
fn a_refusal_ends_it_with_what_bach_said_and_nothing_is_kept() {
    let refuses = |_: &str| "{\"refused\":{\"code\":\"setting\",\"text\":\"not there\"}}";
    let mut picker = picker_with(TABLET, "null", refuses);
    picker.clicks((50.0, 50.0));
    picker.clicks(ON_THE_SAVE_BUTTON);
    assert_eq!(picker.heard(), ["tablet area 3"]);
    picker.choosing.gives_up();
    assert_eq!(picker.heard(), ["tablet revert"]);
    assert!(matches!(picker.goes_on(Instant::now()), Goes::Over));
    assert_eq!(picker.choosing.ended(), Err("not there".to_owned()));
}

#[test]
fn without_a_tablet_it_waits_for_one_and_changes_nothing() {
    let mut picker = picker("", "null");
    assert!(picker.choosing.waits());
    picker.clicks((50.0, 50.0));
    picker.drags(0, (100.0, 100.0), (420.0, 300.0));
    assert_eq!(picker.heard(), [""; 0]);
    let begins = Instant::now();
    let Goes::Until(looks) = picker.goes_on(begins) else {
        panic!("it does not look again");
    };
    assert!(looks > begins && looks <= begins + LOOKS_EVERY);
    let Goes::Until(again) = picker.goes_on(looks) else {
        panic!("it does not look again");
    };
    assert_eq!(again, looks + LOOKS_EVERY);
    let shape = picker.choosing.has_the_mouse(0, (50.0, 50.0));
    assert_eq!(shape, Shape::Default);
    *picker.state.borrow_mut() = state(&TABLET.replace("160000", "200000"), "null");
    assert!(matches!(picker.goes_on(looks), Goes::Until(later) if later == again));
    assert!(matches!(picker.goes_on(again), Goes::Until(now) if now == again));
    assert!(!picker.choosing.waits());
    assert!(matches!(picker.goes_on(again), Goes::On));
    picker.drags(0, (100.0, 100.0), (500.0, 900.0));
    assert_eq!(
        picker.heard(),
        ["tablet area 3 x=100 y=100 width=400 height=200"]
    );
}

#[test]
fn the_bar_and_the_marks_stand_on_the_monitor_of_the_mouse_and_go_during_a_drag() {
    let mut picker = picker(TABLET, "null");
    let wide = |shows: &Shows| {
        shows
            .stamps
            .iter()
            .any(|stamp| stamp.picture.width() >= 400)
    };
    picker.choosing.has_the_mouse(0, (50.0, 50.0));
    assert!(wide(&picker.shows(0)) && !wide(&picker.shows(1)));
    picker.choosing.has_the_mouse(1, (50.0, 50.0));
    assert!(!wide(&picker.shows(0)) && wide(&picker.shows(1)));
    picker.choosing.presses(1, (50.0, 50.0));
    assert!(wide(&picker.shows(1)));
    picker.choosing.has_the_mouse(1, (90.0, 90.0));
    assert!(!wide(&picker.shows(1)));
    picker.choosing.lets_go();
    assert!(wide(&picker.shows(1)));
}

#[test]
fn a_window_under_the_mouse_gets_a_thin_line_around_it() {
    let mut picker = picker(TABLET, "{\"monitor\":8,\"part\":null}");
    let lines = |shows: &Shows| {
        let lines = shows.stamps.iter().map(|stamp| {
            let picture = &stamp.picture;
            (stamp.x, stamp.y, picture.width(), picture.height())
        });
        let lines: Vec<_> = lines
            .filter(|(.., wide, high)| *wide == 2 || *high == 2)
            .collect();
        lines
    };
    assert_eq!(lines(&picker.shows(0)), []);
    picker.choosing.has_the_mouse(0, (700.0, 400.0));
    let around = [
        (600, 300, 400, 2),
        (600, 598, 400, 2),
        (600, 302, 2, 296),
        (998, 302, 2, 296),
    ];
    assert_eq!(lines(&picker.shows(0)), around);
    let mut picker = self::picker(TABLET, "null");
    picker.choosing.has_the_mouse(0, (700.0, 400.0));
    assert_eq!(lines(&picker.shows(0)), around);
    picker.choosing.has_the_mouse(0, ON_THE_SAVE_BUTTON);
    assert_eq!(lines(&picker.shows(0)), []);
}

#[test]
fn the_pen_is_a_dot_where_it_draws_and_on_the_picture_of_the_tablet() {
    let mut picker = picker(TABLET, "{\"monitor\":8,\"part\":null}");
    let count = |shows: Shows| shows.stamps.len();
    let before = (count(picker.shows(0)), count(picker.shows(1)));
    picker.choosing.has_the_pen(Some(1));
    assert_eq!((count(picker.shows(0)), count(picker.shows(1))), before);
    picker.choosing.moves_the_pen((500.0, 300.0));
    let shows = picker.shows(1);
    assert_eq!(count(picker.shows(0)), before.0 + 1);
    assert_eq!(count(shows.clone()), before.1 + 1);
    let dot = shows.stamps.last().unwrap();
    let middle = |at: i32, long: u32| at + long.cast_signed() / 2;
    assert_eq!(middle(dot.x, dot.picture.width()), 750);
    assert_eq!(middle(dot.y, dot.picture.height()), 450);
    picker.choosing.has_the_pen(None);
    assert_eq!((count(picker.shows(0)), count(picker.shows(1))), before);
}

#[test]
fn while_a_pen_is_near_the_active_monitor_is_the_one_it_is_on() {
    let mut picker = picker(TABLET, "null");
    let whole = [dots(0, 0, 1920, 1080), dots(0, 0, 1500, 900)];
    picker.choosing.has_the_mouse(0, (10.0, 10.0));
    picker.choosing.has_the_pen(Some(1));
    assert_eq!([0, 1].map(|at| picker.shows(at).mark), [None, whole[1]]);
    picker.choosing.has_the_pen(None);
    assert_eq!([0, 1].map(|at| picker.shows(at).mark), [whole[0], None]);
}

#[test]
fn a_bach_that_knows_no_tablets_ends_it_at_the_start() {
    let look = Look::new(BUILT_IN.dark).unwrap();
    let texts = Texts::of_the_tablet(|_| None);
    for answer in [None, Some("{\"state\":{\"monitors\":[]}}")] {
        let asks = Box::new(move |_: &str| answer.map(str::to_owned));
        assert!(Choosing::new(asks, &screens(), &look.faces, &texts).is_err());
    }
}

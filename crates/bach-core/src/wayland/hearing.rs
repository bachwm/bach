use std::os::unix::net::UnixStream;

use bach_model::{RESTS_MS, SHORT_MS};

use super::guards::End;
use super::idling::SHOWN;
use super::life::Life;
use super::lives::{Bench, Fake};
use crate::control::{Holder, Holding, Unheard, Why};
use crate::listener::{ASKS, Notice};
use crate::starter::{Ending, HandedAs, Heard};

const NOT_HEARD: &str = "apps that ask over D-Bus to keep the screens on are not heard: the program that listens for them";
const HEARD_NOW: &str = "apps that ask over D-Bus to keep the screens on are heard by Bach now";

fn listening() -> (Bench, End) {
    let mut bench = Bench::offering(None, None, None);
    bench.life.hears_askers(bench.at);
    assert_eq!(bench.started(), 1);
    let line = listens(&mut bench, 1, 0);
    (bench, line)
}

fn listens(bench: &mut Bench, id: u64, ms: u64) -> End {
    let line = handed(bench, id);
    let pid = 70 + id as u32;
    assert!(bench.told(Heard::Started { id, pid }, bench.later(ms)));
    says(bench, &line, &Notice::Hears, ms);
    assert_eq!(bench.life.unheard(), None);
    line
}

fn handed(bench: &Bench, id: u64) -> End {
    let mut seen = bench.fake.0.borrow_mut();
    let started = &mut seen.started[id as usize - 1];
    assert_eq!(started.program, "bach");
    assert!(started.bound);
    let (how, line): (HandedAs, UnixStream) = started.handed.take().unwrap();
    assert_eq!(how, HandedAs::Argument("--listener".to_string()));
    End(line.into())
}

fn says(bench: &mut Bench, line: &End, notice: &Notice, ms: u64) {
    line.says(notice.written());
    follow(bench, ms);
}

fn follow(bench: &mut Bench, ms: u64) {
    let now = bench.later(ms);
    bench.life.follow(&mut bench.server, now);
}

fn ends(bench: &mut Bench, id: u64, ms: u64) {
    let how = Ending::Signal(6);
    assert!(bench.told(Heard::Ended { id, how }, bench.later(ms)));
}

fn player(process: i32) -> Holder {
    Holder {
        name: Some("player".to_string()),
        program: None,
        process: Some(process),
        why: Why::Asks,
    }
}

fn held(bench: &Bench) -> Vec<Holder> {
    bench.server.holding(&SHOWN).now.into_iter().collect()
}

fn no_listener(how: &str) -> Unheard {
    Unheard::NoListener(how.to_string())
}

#[test]
fn a_program_of_its_own_tells_bach_who_asks_over_the_bus() {
    let mut bench = Bench::offering(None, None, None);
    assert_eq!((bench.started(), bench.life.unheard()), (0, None));
    bench.life.hears_askers(bench.at);
    let not_yet = no_listener("has not started yet");
    assert_eq!(bench.life.unheard(), Some(&not_yet));
    let line = listens(&mut bench, 1, 5);
    says(&mut bench, &line, &Notice::Asks(7, player(812)), 10);
    says(&mut bench, &line, &Notice::Asks(8, player(900)), 10);
    assert_eq!(held(&bench), [player(812), player(900)]);
    says(&mut bench, &line, &Notice::Stops(7), 20);
    assert_eq!(held(&bench), [player(900)]);
    says(&mut bench, &line, &Notice::Stops(7), 30);
    says(&mut bench, &line, &Notice::Stops(8), 30);
    assert_eq!(bench.server.holding(&SHOWN), Holding::default());
    assert!(line.told().is_empty());
    assert!(bench.life.said().is_empty());
}

#[test]
fn what_was_asked_is_forgotten_when_the_listener_ends_and_it_starts_again_after_a_rest() {
    let (mut bench, line) = listening();
    says(&mut bench, &line, &Notice::Asks(1, player(812)), 10);
    drop(line);
    ends(&mut bench, 1, 20);
    assert_eq!(bench.server.holding(&SHOWN), Holding::default());
    let how = "ended: it was ended by signal 6";
    assert_eq!(bench.life.unheard(), Some(&no_listener(how)));
    assert!(bench.says(&format!("{NOT_HEARD} {how}")));
    let mut at = 20;
    for (failed, rest) in RESTS_MS.into_iter().skip(1).chain([8_000]).enumerate() {
        let id = failed as u64 + 2;
        assert_eq!(bench.started() as u64, id);
        ends(&mut bench, id, at);
        bench.tick(bench.later(at + rest - 1));
        assert_eq!(bench.started() as u64, id, "{rest}");
        assert_eq!(bench.life.due(), Some(bench.later(at + rest)));
        at += rest;
        bench.tick(bench.later(at));
    }
    let id = bench.started() as u64;
    let line = listens(&mut bench, id, at);
    assert_eq!(bench.life.said(), [HEARD_NOW]);
    says(&mut bench, &line, &Notice::Asks(1, player(812)), at);
    assert_eq!(held(&bench), [player(812)]);
    ends(&mut bench, id, at + SHORT_MS);
    assert_eq!(bench.started() as u64, id + 1);
}

#[test]
fn a_listener_that_breaks_the_form_or_closes_its_line_is_let_go() {
    let file = std::fs::File::open("/dev/null").unwrap();
    for (breaks, how) in [
        ("nonsense", "sent a message of the wrong form"),
        (
            "asks\n1\n5\nname\nprogram\nmore",
            "sent a message of the wrong form",
        ),
        ("", "closed its line"),
    ] {
        let (mut bench, line) = listening();
        says(&mut bench, &line, &Notice::Asks(1, player(812)), 10);
        match breaks {
            "" => drop(line),
            text => {
                line.hands(text, &[&file]);
                says(&mut bench, &line, &Notice::Asks(2, player(900)), 20);
                assert!(line.is_closed());
            }
        }
        follow(&mut bench, 20);
        assert_eq!(bench.server.holding(&SHOWN), Holding::default(), "{how}");
        assert_eq!(bench.life.unheard(), Some(&no_listener(how)));
        assert_eq!((bench.ended(), bench.started()), (vec![1], 1));
        follow(&mut bench, 30);
        assert_eq!(bench.ended(), [1]);
        ends(&mut bench, 1, 40);
        assert_eq!(bench.started(), 2);
    }
}

#[test]
fn whoever_hears_the_apps_instead_of_bach_is_named_and_recorded_without_a_name() {
    let (mut bench, line) = listening();
    let another = |name: Option<&str>, process| Notice::Another {
        name: name.map(str::to_string),
        process,
    };
    says(&mut bench, &line, &Notice::Asks(1, player(812)), 10);
    let hypridle = another(Some("hypridle"), Some(4711));
    says(&mut bench, &line, &hypridle, 20);
    assert_eq!(bench.server.holding(&SHOWN), Holding::default());
    let by = "apps that ask over D-Bus to keep the screens on are heard by";
    let named = format!("{by} `hypridle` (process 4711) and not by Bach");
    assert_eq!(bench.life.said(), std::slice::from_ref(&named));
    assert_eq!(
        bench.life.noted(),
        [format!("{by} another program and not by Bach")]
    );
    assert_eq!(bench.life.unheard().unwrap().shown(), named);
    says(&mut bench, &line, &hypridle, 30);
    assert!(bench.life.said().is_empty());
    says(&mut bench, &line, &another(None, None), 40);
    assert_eq!(
        bench.life.said(),
        [format!("{by} another program and not by Bach")]
    );
    says(&mut bench, &line, &Notice::Hears, 50);
    assert_eq!(bench.life.unheard(), None);
    assert_eq!(bench.life.said(), [HEARD_NOW]);
    says(&mut bench, &line, &Notice::Asks(2, player(812)), 60);
    assert_eq!(held(&bench), [player(812)]);
    assert!(bench.ended().is_empty());
}

#[test]
fn a_session_without_a_bus_is_told_and_the_log_does_not_grow_without_limit() {
    let mut bench = Bench::offering(None, None, None);
    bench.life.hears_askers(bench.at);
    let line = handed(&bench, 1);
    let none = |why: &str| Notice::NoBus(format!("cannot connect to the session bus: {why}"));
    says(&mut bench, &line, &none("no `such`\nfile"), 10);
    assert_eq!(
        bench.life.said(),
        [
            "apps that ask over D-Bus to keep the screens on are not heard: cannot connect to the session bus: no 'such' file"
        ]
    );
    assert_eq!(
        bench.life.noted(),
        [
            "apps that ask over D-Bus to keep the screens on are not heard, because the session bus cannot be used"
        ]
    );
    let mut said = 1;
    for turn in 0..200 {
        says(&mut bench, &line, &none(&turn.to_string()), 20);
        said += bench.life.said().len();
        says(&mut bench, &line, &Notice::Hears, 20);
        said += bench.life.said().len();
        assert_eq!(bench.life.unheard(), None);
    }
    assert_eq!(said, 64);
}

#[test]
fn a_listener_that_cannot_start_is_tried_again() {
    let mut bench = Bench::offering(None, None, None);
    bench.fake.0.borrow_mut().refuse = true;
    bench.life.hears_askers(bench.at);
    assert_eq!(bench.started(), 0);
    let how = "cannot start: the starter refused it (not now)";
    assert_eq!(bench.life.unheard(), Some(&no_listener(how)));
    assert_eq!(bench.life.said(), [format!("{NOT_HEARD} {how}")]);
    bench.fake.0.borrow_mut().refuse = false;
    bench.tick(bench.later(999));
    assert_eq!(bench.started(), 0);
    bench.tick(bench.later(1_000));
    let why = "no such program".to_string();
    assert!(bench.told(Heard::Failed { id: 1, why }, bench.later(1_000)));
    let how = "could not start: no such program";
    assert_eq!(bench.life.unheard(), Some(&no_listener(how)));
    bench.tick(bench.later(3_000));
    listens(&mut bench, 2, 3_000);
}

#[test]
fn a_session_without_a_starter_says_so_and_keeps_the_listener_that_runs() {
    let how = "cannot start: the starter is not running";
    let at = std::time::Instant::now();
    let mut life = Life::<Fake>::new(None, None, None, "wayland-9".to_string(), at);
    life.hears_askers(at);
    assert_eq!(life.unheard(), Some(&no_listener(how)));

    let (mut bench, line) = listening();
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(10);
    assert!(!bench.life.heard(&mut bench.server, now));
    bench.tick(bench.later(20));
    assert_eq!(bench.life.unheard(), None);
    says(&mut bench, &line, &Notice::Asks(1, player(812)), 20);
    assert_eq!(held(&bench), [player(812)]);
    drop(line);
    follow(&mut bench, 30);
    assert_eq!(bench.server.holding(&SHOWN), Holding::default());
    let how = no_listener("closed its line");
    assert_eq!(bench.life.unheard(), Some(&how));
    bench.tick(bench.later(60_000));
    assert_eq!(bench.life.unheard(), Some(&how));
}

#[test]
fn the_listener_ends_with_the_session() {
    let (mut bench, line) = listening();
    says(&mut bench, &line, &Notice::Asks(1, player(812)), 10);
    assert!(bench.life.stop(&mut bench.server).is_some());
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.server.holding(&SHOWN), Holding::default());
    assert!(line.is_closed());
}

#[test]
fn a_flood_of_notices_is_read_in_parts_and_never_more_asks_are_kept_than_there_may_be() {
    let (mut bench, line) = listening();
    let asks = |number: usize| {
        let name = Some(format!("player {number}"));
        let process = None;
        let one = Holder {
            name,
            process,
            ..player(1)
        };
        Notice::Asks(number as u32, one)
    };
    for number in 1..=40 {
        line.says(asks(number).written());
    }
    follow(&mut bench, 10);
    assert_eq!(held(&bench).len(), 32);
    follow(&mut bench, 10);
    assert_eq!(held(&bench).len(), 40);
    for number in 41..=ASKS + 40 {
        says(&mut bench, &line, &asks(number), 20);
    }
    assert_eq!(held(&bench).len(), ASKS);
    says(&mut bench, &line, &Notice::Stops(1), 30);
    says(&mut bench, &line, &asks(9_999), 30);
    assert_eq!(held(&bench).len(), ASKS);
    says(&mut bench, &line, &Notice::Stops(9_999), 40);
    assert_eq!(held(&bench).len(), ASKS - 1);
}

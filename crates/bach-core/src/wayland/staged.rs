use std::time::{Duration, Instant};

use bach_config::Keyboard;
use bach_config::login::{Login, OWN_LOGIN};

use super::frames::UNSEEN_PACE;
use super::guards::{End, guarded, line_of};
use super::hands::Hand;
use super::lives::Fake;
use super::lockers::{EMERGENCY, keyed};
use super::locking::locking;
use super::pacing::{JUST_BEFORE, answered, waits};
use crate::backend::stage::locks::Locks;
use crate::backend::stage::logs_in::LogsIn;
use crate::backend::stage::play::Play;
use crate::starter::GUARD;

const WINDOW: (i32, i32) = (1280, 800);
const A: u32 = 30;
const SHIFT: u32 = 42;
const ALT: u32 = 56;
const DARK: Duration = Duration::from_secs(3);
const BUSY: Duration = Duration::from_secs(10);

fn stage(at: Instant) -> (Play<Fake>, Fake) {
    let mut server = locking();
    server.keyboard(None);
    let fake = Fake::default();
    let locks = Locks::new(fake.clone(), guarded(None), at);
    let mut play = Play::new(server, Box::new(locks));
    play.screens.plugs(0);
    play.fits(WINDOW, 1.0);
    play.begins(at);
    assert!(fake.a_look_is_answered());
    (play, fake)
}

fn types(play: &mut Play<Fake>, at: Instant) {
    for pressed in [true, false] {
        play.key(A, pressed);
        play.turns(at).unwrap();
    }
}

#[test]
fn an_app_on_the_stage_hears_when_to_draw_while_its_window_shows_nothing() {
    let begun = Instant::now();
    let (mut play, _fake) = stage(begun);
    let mut hand = Hand::new(&mut play.server, "staged-app");
    let win = hand.shows(&mut play.server, 400, 300);
    for unplugged in [false, true] {
        let asked = waits(&mut hand, &mut play.server, win.surface);
        play.screens
            .were_shown(&mut play.server, None, Instant::now());
        assert_eq!(answered(&mut hand, &mut play.server, &[asked]), [asked]);
        if unplugged {
            play.screens.plugs(0);
            play.fits(WINDOW, 1.0);
        }
        let before = Instant::now();
        let asked = waits(&mut hand, &mut play.server, win.surface);
        play.turns(before + UNSEEN_PACE - JUST_BEFORE).unwrap();
        assert!(answered(&mut hand, &mut play.server, &[asked]).is_empty());
        play.turns(Instant::now() + UNSEEN_PACE).unwrap();
        assert_eq!(answered(&mut hand, &mut play.server, &[asked]), [asked]);
    }
}

#[test]
fn the_stage_ends_with_the_reason_when_its_starter_goes_away() {
    for has_begun in [false, true] {
        let at = Instant::now();
        let (mut play, fake) = stage(at);
        play.turns(at).unwrap();
        let (_, line) = fake.0.borrow_mut().started[0].handed.take().unwrap();
        let line = End(line.into());
        line.says("guarded 1");
        play.turns(at).unwrap();
        types(&mut play, at);
        assert!(!play.server.locked());
        if has_begun {
            line.says("ready");
            play.turns(at).unwrap();
            assert!(play.server.locked());
        }
        fake.0.borrow_mut().gone = true;
        let why = play.turns(at).unwrap_err();
        assert!(why.contains("the stage cannot go on"), "{why}");
        assert_eq!(play.server.locked(), has_begun);
    }
}

fn stage_of_a_login(at: Instant, keyboard: Option<&Keyboard>) -> (Play<Fake>, Fake) {
    let mut server = locking();
    server.keyboard(keyboard);
    let fake = Fake::default();
    let logs_in = LogsIn::new(fake.clone(), Login::default(), GUARD.into());
    let mut play = Play::new(server, Box::new(logs_in));
    play.screens.plugs(0);
    play.fits(WINDOW, 1.0);
    play.begins(at);
    play.turns(at).unwrap();
    (play, fake)
}

fn started(fake: &Fake) -> Vec<String> {
    let seen = fake.0.borrow();
    let programs = seen.started.iter().map(|started| started.program.clone());
    programs.collect()
}

fn chord(play: &mut Play<Fake>, keys: &[u32]) {
    for pressed in [true, false] {
        for key in keys {
            play.key(*key, pressed);
        }
    }
}

fn logs_in(play: &mut Play<Fake>, fake: &Fake, round: usize, at: Instant) {
    let guard = line_of(fake, 2 * round);
    guard.says("here");
    guard.says("started");
    play.turns(at).unwrap();
    assert!(play.screens.are_dark && guard.is_closed());
}

#[test]
fn the_stage_of_a_login_is_dark_for_a_moment_after_each_end_and_then_begins_anew() {
    let at = Instant::now();
    let (mut play, fake) = stage_of_a_login(at, None);
    for (round, said) in ["started", "failed greetd is gone"].into_iter().enumerate() {
        let at = at + DARK * u32::try_from(round).unwrap();
        play.turns(at).unwrap();
        assert_eq!(started(&fake), [GUARD, OWN_LOGIN].repeat(round + 1));
        assert!(!play.screens.are_dark);
        play.key(A, true);
        play.key(A, false);
        let guard = line_of(&fake, 2 * round);
        guard.says("here");
        guard.says(said);
        play.turns(at).unwrap();
        assert!(play.screens.are_dark && guard.is_closed());
        play.turns(at + DARK - Duration::from_millis(1)).unwrap();
        assert!(play.screens.are_dark && play.server.locked());
    }
    assert_eq!(started(&fake).len(), 4);
    fake.0.borrow_mut().gone = true;
    let why = play.turns(at + DARK * 2).unwrap_err();
    assert!(why.contains("the stage cannot go on"), "{why}");
}

#[test]
fn keys_pressed_while_the_stage_is_dark_count_for_no_login() {
    let at = Instant::now();
    let (mut play, fake) = stage_of_a_login(at, None);
    let [held, rest @ ..] = EMERGENCY;
    play.key(held, true);
    logs_in(&mut play, &fake, 0, at);
    play.key(held, false);
    chord(&mut play, &EMERGENCY);
    chord(&mut play, &rest);
    for later in [DARK, DARK * 2, DARK * 3] {
        play.turns(at + later).unwrap();
        assert!(!play.screens.are_dark);
        assert!(play.server.no_key_is_down());
        assert_eq!(started(&fake).len(), 4);
    }
    chord(&mut play, &EMERGENCY);
    play.turns(at + DARK * 3).unwrap();
    assert!(play.screens.are_dark);
}

#[test]
fn each_login_on_the_stage_begins_in_the_first_keyboard_layout() {
    let at = Instant::now();
    let two = keyed("us,ru", Some("grp:alt_shift_toggle"));
    let (mut play, fake) = stage_of_a_login(at, Some(&two));
    let active = |play: &mut Play<Fake>| play.server.layouts_told().unwrap().active;
    assert_eq!(active(&mut play), 0);
    chord(&mut play, &[ALT, SHIFT]);
    play.turns(at).unwrap();
    assert_eq!(active(&mut play), 1);
    logs_in(&mut play, &fake, 0, at);
    play.turns(at + DARK).unwrap();
    assert_eq!(active(&mut play), 0);
}

#[test]
fn the_next_login_on_the_stage_waits_until_the_last_one_could_be_ended() {
    let at = Instant::now();
    let (mut play, fake) = stage_of_a_login(at, None);
    fake.0.borrow_mut().busy_ends = usize::MAX;
    logs_in(&mut play, &fake, 0, at);
    play.turns(at + DARK).unwrap();
    assert!(play.screens.are_dark && fake.0.borrow().ended.is_empty());
    let last = at + DARK + BUSY - Duration::from_millis(1);
    play.turns(last).unwrap();
    fake.0.borrow_mut().busy_ends = 0;
    play.turns(last).unwrap();
    let mut ended = fake.0.borrow().ended.clone();
    ended.sort_unstable();
    assert_eq!(ended, [1, 2]);
    assert_eq!(started(&fake).len(), 4);
    assert!(!play.screens.are_dark);
}

#[test]
fn the_stage_of_a_login_ends_with_the_reason_when_the_last_login_cannot_be_ended() {
    let at = Instant::now();
    let (mut play, fake) = stage_of_a_login(at, None);
    fake.0.borrow_mut().busy_ends = usize::MAX;
    logs_in(&mut play, &fake, 0, at);
    let why = play.turns(at + DARK + BUSY).unwrap_err();
    assert!(why.contains("the stage cannot go on"), "{why}");
    assert_eq!(started(&fake).len(), 2);
    assert!(play.screens.are_dark && play.ends().is_some());
}

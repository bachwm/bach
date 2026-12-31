use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use bach_model::{PlaceId, Point, Size, Spot};

use crate::control::{Holder, Holding, Why};
use crate::listener::Notice;

use super::hands::{Hand, with_child};
use super::lifecycle::server;
use super::toplevels::lit;
use super::wire::{bind, globals, text, words};
use super::*;

const IDLED: u32 = 0;
const RESUMED: u32 = 1;
const SECOND: Duration = Duration::from_secs(1);
pub(super) const SHOWN: [Spot; 1] = [Spot {
    place: PlaceId(1),
    at: Point { x: 0, y: 0 },
    size: Size {
        width: 1000,
        height: 800,
    },
}];

fn global(hand: &mut Hand, server: &mut Server, name: &str, version: u32) -> u32 {
    let wire = &mut hand.app.easel.desk.wire;
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let (door, _) = globals(&events, registry)
        .into_iter()
        .find(|(_, interface)| interface == name)
        .unwrap();
    let object = wire.id();
    wire.send(registry, 0, &bind(door, name, version, object));
    object
}

fn watch(hand: &mut Hand, notifier: u32, millis: u32, input_only: bool) -> u32 {
    let seat = hand.seat;
    let wire = &mut hand.app.easel.desk.wire;
    let id = wire.id();
    let opcode = if input_only { 2 } else { 1 };
    wire.send(notifier, opcode, &words(&[id, millis, seat]));
    id
}

fn offering() -> Server {
    let mut server = server();
    server.offers_idle();
    server
}

pub(super) fn held(hand: &mut Hand, server: &mut Server, surface: u32) -> u32 {
    let manager = global(hand, server, "zwp_idle_inhibit_manager_v1", 1);
    let inhibitor = hand.app.easel.desk.wire.id();
    hand.app
        .easel
        .desk
        .wire
        .send(manager, 1, &words(&[inhibitor, surface]));
    hand.heard(server);
    inhibitor
}

fn told(hand: &mut Hand, server: &mut Server, watch: u32) -> Vec<u32> {
    hand.heard(server)
        .into_iter()
        .filter(|(from, _, _)| *from == watch)
        .map(|(_, opcode, _)| opcode)
        .collect()
}

#[test]
fn an_idle_tool_hears_when_nobody_used_the_seat_for_its_time_and_when_someone_did_again() {
    let mut server = offering();
    let mut hand = Hand::new(&mut server, "idle-tool");
    let notifier = global(&mut hand, &mut server, "ext_idle_notifier_v1", 2);
    let short = watch(&mut hand, notifier, 2_000, false);
    hand.heard(&mut server);
    let start = Instant::now();
    server.stirred(start);
    server.idle_check(start + SECOND, &SHOWN);
    assert!(told(&mut hand, &mut server, short).is_empty());
    server.idle_check(start + 2 * SECOND, &SHOWN);
    assert_eq!(told(&mut hand, &mut server, short), [IDLED]);
    server.idle_check(start + 3 * SECOND, &SHOWN);
    assert!(told(&mut hand, &mut server, short).is_empty());
    server.stirred(start + 4 * SECOND);
    assert_eq!(told(&mut hand, &mut server, short), [RESUMED]);
    server.stirred(start + 5 * SECOND);
    server.idle_check(start + 6 * SECOND, &SHOWN);
    assert!(told(&mut hand, &mut server, short).is_empty());
    server.idle_check(start + 7 * SECOND, &SHOWN);
    assert_eq!(told(&mut hand, &mut server, short), [IDLED]);
    hand.app.easel.destroy(short);
    hand.heard(&mut server);
    server.stirred(start + 8 * SECOND);
    assert!(told(&mut hand, &mut server, short).is_empty());
}

#[test]
fn a_shown_window_that_holds_the_screens_on_keeps_idle_tools_waiting_but_not_those_that_count_only_input()
 {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-held");
    let win = hand.shows(&mut server, 300, 200);
    let notifier = global(&mut hand, &mut server, "ext_idle_notifier_v1", 2);
    let screens = watch(&mut hand, notifier, 1_000, false);
    let input = watch(&mut hand, notifier, 1_000, true);
    let never = watch(&mut hand, notifier, 0, false);
    let at_once = watch(&mut hand, notifier, 0, true);
    let start = Instant::now();
    server.stirred(start);
    let inhibitor = held(&mut hand, &mut server, win.surface);
    assert!(server.holds_screens_on(&SHOWN));
    server.idle_check(start + 5 * SECOND, &SHOWN);
    let heard = hand.heard(&mut server);
    let from = |watch: u32| -> Vec<u32> {
        heard
            .iter()
            .filter(|(sender, _, _)| *sender == watch)
            .map(|(_, opcode, _)| *opcode)
            .collect()
    };
    assert!(from(screens).is_empty());
    assert!(from(never).is_empty());
    assert_eq!(from(input), [IDLED]);
    assert_eq!(from(at_once), [IDLED]);
    hand.app.easel.destroy(inhibitor);
    hand.heard(&mut server);
    assert!(!server.holds_screens_on(&SHOWN));
    assert!(server.idle_check(start + 6 * SECOND, &SHOWN));
    assert!(told(&mut hand, &mut server, screens).is_empty());
    assert!(!server.idle_check(start + 6 * SECOND + SECOND / 2, &SHOWN));
    assert!(told(&mut hand, &mut server, screens).is_empty());
    server.idle_check(start + 7 * SECOND, &SHOWN);
    assert_eq!(told(&mut hand, &mut server, screens), [IDLED]);
}

#[test]
fn what_held_the_screens_on_before_another_console_was_shown_does_not_count_after_it() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-away");
    let win = hand.shows(&mut server, 300, 200);
    let start = Instant::now();
    let inhibitor = held(&mut hand, &mut server, win.surface);
    assert!(server.idle_check(start, &SHOWN));
    server.screens_out_of_sight();
    assert!(server.idle_check(start + SECOND, &SHOWN), "it still holds");
    server.screens_out_of_sight();
    hand.app.easel.destroy(inhibitor);
    hand.heard(&mut server);
    assert!(!server.idle_check(start + 240 * SECOND, &SHOWN));
}

#[test]
fn a_window_holds_the_screens_on_only_while_it_is_drawn() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-hidden");
    let win = hand.shows(&mut server, 300, 200);
    held(&mut hand, &mut server, win.surface);
    assert!(server.holds_screens_on(&SHOWN));
    server.screens(&[]);
    assert!(!server.holds_screens_on(&SHOWN));
    server.screens(&lit(1000, 800));
    assert!(server.holds_screens_on(&SHOWN));
    hand.app.easel.attach(win.surface, 0);
    hand.app.easel.commit(win.surface);
    hand.heard(&mut server);
    assert!(!server.holds_screens_on(&SHOWN));
}

#[test]
fn a_notice_counts_its_time_from_when_it_was_asked_for() {
    let mut server = offering();
    let mut hand = Hand::new(&mut server, "idle-late");
    let notifier = global(&mut hand, &mut server, "ext_idle_notifier_v1", 2);
    let long_ago = Instant::now().checked_sub(120 * SECOND).unwrap();
    server.stirred(long_ago);
    let early = watch(&mut hand, notifier, 60_000, false);
    let input = watch(&mut hand, notifier, 60_000, true);
    hand.heard(&mut server);
    let made = Instant::now();
    assert!(!server.idle_check(made, &SHOWN));
    assert!(told(&mut hand, &mut server, early).is_empty());
    server.idle_check(made + 59 * SECOND, &SHOWN);
    assert!(told(&mut hand, &mut server, early).is_empty());
    let late = watch(&mut hand, notifier, 60_000, false);
    hand.heard(&mut server);
    let later = Instant::now();
    server.idle_check(made + 60 * SECOND, &SHOWN);
    let heard = hand.heard(&mut server);
    let from = |watch: u32| -> usize {
        heard
            .iter()
            .filter(|(sender, opcode, _)| *sender == watch && *opcode == IDLED)
            .count()
    };
    assert_eq!((from(early), from(input), from(late)), (1, 1, 0));
    server.idle_check(later + 60 * SECOND, &SHOWN);
    assert_eq!(told(&mut hand, &mut server, late), [IDLED]);
}

#[test]
fn a_hold_counts_only_while_the_screens_are_lit() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-dark");
    let win = hand.shows(&mut server, 300, 200);
    let notifier = global(&mut hand, &mut server, "ext_idle_notifier_v1", 2);
    let screens = watch(&mut hand, notifier, 1_000, false);
    let start = Instant::now();
    server.stirred(start);
    held(&mut hand, &mut server, win.surface);
    assert!(server.holds_screens_on(&SHOWN));
    assert!(!server.idle_check(start + 5 * SECOND, &[]));
    assert_eq!(told(&mut hand, &mut server, screens), [IDLED]);
}

#[test]
fn a_hold_on_a_subsurface_counts_only_while_the_subsurface_shows_a_picture() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-child");
    let (win, child, _) = with_child(&mut hand, &mut server);
    held(&mut hand, &mut server, child);
    assert!(server.holds_screens_on(&SHOWN));
    hand.app.easel.attach(child, 0);
    hand.app.easel.commit(child);
    hand.app.easel.commit(win.surface);
    hand.heard(&mut server);
    assert!(!server.holds_screens_on(&SHOWN));
    let picture = hand.app.picture(50, 50);
    hand.app.easel.gives(child, picture);
    hand.app.easel.commit(win.surface);
    hand.heard(&mut server);
    assert!(server.holds_screens_on(&SHOWN));
}

#[test]
fn a_hold_counts_only_while_a_lit_screen_shows_its_window() {
    let mut server = offering();
    let spot = |place: u64, x: i32| Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 1000,
            height: 800,
        },
    };
    let (first, second) = (spot(1, 0), spot(2, 1000));
    server.screens(&[first, second]);
    let mut hand = Hand::new(&mut server, "idle-unshown");
    let win = hand.shows(&mut server, 300, 200);
    let notifier = global(&mut hand, &mut server, "ext_idle_notifier_v1", 2);
    let screens = watch(&mut hand, notifier, 1_000, false);
    let start = Instant::now();
    server.stirred(start);
    held(&mut hand, &mut server, win.surface);
    assert!(server.holds_screens_on(&[first, second]));
    let (its, other) = if server.holds_screens_on(&[first]) {
        (first, second)
    } else {
        (second, first)
    };
    assert!(server.holds_screens_on(&[its]));
    assert!(!server.holds_screens_on(&[other]));
    assert!(!server.idle_check(start + 5 * SECOND, &[other]));
    assert_eq!(told(&mut hand, &mut server, screens), [IDLED]);
    assert!(server.idle_check(start + 6 * SECOND, &[its, other]));
}

const VIDEO: &str = "org.example.video";
const PORTAL: &str = "xdg-desktop-portal-gtk";

fn asker(name: &str, program: Option<&str>, process: i32) -> Holder {
    Holder {
        name: Some(name.to_string()),
        program: program.map(str::to_string),
        process: Some(process),
        why: Why::Asks,
    }
}

fn own() -> i32 {
    std::process::id() as i32
}

fn video() -> BTreeSet<Holder> {
    BTreeSet::from([asker(VIDEO, None, own())])
}

fn holds<const N: usize>(now: [Holder; N]) -> Holding {
    Holding {
        now: now.into_iter().collect(),
        ..Holding::default()
    }
}

fn would_hold<const N: usize>(out_of_sight: [Holder; N]) -> Holding {
    Holding {
        out_of_sight: out_of_sight.into_iter().collect(),
        ..Holding::default()
    }
}

fn playing(who: &str) -> (Server, Hand, u32) {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, who);
    let win = hand.shows(&mut server, 300, 200);
    let wire = &mut hand.app.easel.desk.wire;
    wire.send(win.top, 3, &text("org.example.video"));
    let inhibitor = held(&mut hand, &mut server, win.surface);
    (server, hand, inhibitor)
}

#[test]
fn an_app_that_holds_the_screens_on_is_named_for_as_long_as_that_counts() {
    let (mut server, mut hand, inhibitor) = playing("idle-named");
    let start = Instant::now();
    let named = Holding {
        now: video(),
        ..Holding::default()
    };
    assert_eq!(server.holding(&SHOWN), named);
    assert_eq!(server.held_since_used_by(), None);
    assert!(server.idle_check(start, &SHOWN));
    assert_eq!(server.held_since_used_by(), Some(&video()));
    hand.app.easel.destroy(inhibitor);
    hand.heard(&mut server);
    assert_eq!(server.holding(&SHOWN), Holding::default());
    assert!(server.idle_check(start + SECOND, &SHOWN));
    assert!(!server.idle_check(start + 2 * SECOND, &SHOWN));
    assert_eq!(server.held_since_used_by(), Some(&video()));
    server.stirred(start + 3 * SECOND);
    assert_eq!(server.held_since_used_by(), None);
}

#[test]
fn an_app_whose_window_is_out_of_sight_is_named_apart_from_those_that_hold() {
    let (mut server, mut hand, _) = playing("idle-unseen");
    let now = Instant::now();
    let unseen = || Holding {
        out_of_sight: video(),
        ..Holding::default()
    };
    assert_eq!(server.holding(&[]), unseen());
    assert!(!server.idle_check(now, &[]));
    let hidden = hand.shows(&mut server, 200, 100);
    let wire = &mut hand.app.easel.desk.wire;
    wire.send(hidden.top, 3, &text("org.example.video"));
    held(&mut hand, &mut server, hidden.surface);
    hand.app.easel.attach(hidden.surface, 0);
    hand.app.easel.commit(hidden.surface);
    hand.heard(&mut server);
    let one_app = Holding {
        now: video(),
        ..Holding::default()
    };
    assert_eq!(server.holding(&SHOWN), one_app);
}

#[test]
fn a_window_without_a_name_is_named_by_the_program_of_its_app() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-nameless");
    let win = hand.shows(&mut server, 300, 200);
    let wire = &mut hand.app.easel.desk.wire;
    wire.send(win.top, 3, &text(" "));
    held(&mut hand, &mut server, win.surface);
    let holding = server.holding(&SHOWN);
    let exe = std::env::current_exe().unwrap();
    let program = exe.file_name().unwrap().to_str().unwrap().to_string();
    let names: Vec<Option<String>> = holding.now.into_iter().map(|who| who.name).collect();
    assert_eq!(names, [Some(program)]);
}

#[test]
fn nobody_is_named_while_the_session_is_locked() {
    let (mut server, _hand, _) = playing("idle-locked");
    let start = Instant::now();
    assert!(server.idle_check(start, &SHOWN));
    assert_eq!(server.holding(&SHOWN).now, video());
    assert_eq!(server.held_since_used_by(), Some(&video()));
    server.locks();
    assert_eq!(server.holding(&SHOWN), Holding::default());
    assert_eq!(server.holding(&[]), Holding::default());
    assert!(server.idle_check(start + SECOND, &SHOWN));
    assert_eq!(server.held_since_used_by(), None);
}

#[test]
fn an_app_without_a_window_that_asks_over_the_bus_holds_until_it_stops() {
    let mut server = offering();
    let (first, second) = (asker("caffeine", None, 1), asker("mpris-hold", None, 2));
    server.asked_over_the_bus(4, first.clone());
    server.asked_over_the_bus(5, first.clone());
    server.asked_over_the_bus(6, second.clone());
    assert_eq!(server.holding(&SHOWN), holds([first.clone(), second]));
    assert_eq!(server.holding(&[]), Holding::default());
    server.asks_no_more(6);
    server.asks_no_more(5);
    assert_eq!(server.holding(&SHOWN), holds([first.clone()]));
    let start = Instant::now();
    assert!(server.idle_check(start, &SHOWN));
    server.asks_no_more(4);
    assert_eq!(server.holding(&SHOWN), Holding::default());
    assert!(server.idle_check(start + SECOND, &SHOWN));
    assert!(!server.idle_check(start + 2 * SECOND, &SHOWN));
    server.asked_over_the_bus(7, first);
    assert!(server.idle_check(start + 3 * SECOND, &SHOWN));
    server.forgets_the_bus();
    assert_eq!(server.holding(&SHOWN), Holding::default());
}

#[test]
fn an_app_with_windows_that_asks_over_the_bus_holds_only_while_one_is_in_sight() {
    let (mut server, mut hand, inhibitor) = playing("idle-bus");
    server.asked_over_the_bus(1, asker("video", Some("video-player"), own()));
    let named = || asker(VIDEO, None, own());
    assert_eq!(server.holding(&SHOWN), holds([named()]));
    hand.app.easel.destroy(inhibitor);
    hand.heard(&mut server);
    assert_eq!(server.holding(&SHOWN), holds([named()]));
    assert_eq!(server.holding(&[]), would_hold([named()]));
    let start = Instant::now();
    assert!(!server.idle_check(start, &[]));
    assert!(server.idle_check(start, &SHOWN));
}

#[test]
fn an_app_that_asks_through_another_program_is_known_by_the_name_of_its_window() {
    let (mut server, mut hand, inhibitor) = playing("idle-portal");
    hand.app.easel.destroy(inhibitor);
    hand.heard(&mut server);
    let of_the_portal = |name: &str| asker(name, Some(PORTAL), 812);
    server.asked_over_the_bus(1, of_the_portal(VIDEO));
    assert_eq!(server.holding(&SHOWN), holds([of_the_portal(VIDEO)]));
    assert_eq!(server.holding(&[]), would_hold([of_the_portal(VIDEO)]));
    server.asked_over_the_bus(2, of_the_portal("org.example.call"));
    let both = holds([of_the_portal(VIDEO), of_the_portal("org.example.call")]);
    assert_eq!(server.holding(&SHOWN), both);
}

#[test]
fn an_ask_over_the_bus_counts_only_while_a_lit_screen_shows_the_window_of_its_app() {
    let mut server = offering();
    let [first] = SHOWN;
    let second = Spot {
        place: PlaceId(2),
        at: Point { x: 1000, y: 0 },
        size: first.size,
    };
    server.screens(&[first, second]);
    let mut hand = Hand::new(&mut server, "idle-bus-unshown");
    hand.shows(&mut server, 300, 200);
    server.asked_over_the_bus(1, asker("player", None, own()));
    let shown_on = |server: &Server, spot| server.holding(&[spot]).now.len();
    let counts = [first, second].map(|spot| shown_on(&server, spot));
    assert_eq!(counts.iter().sum::<usize>(), 1, "{counts:?}");
    assert_eq!(server.holding(&[first, second]).now.len(), 1);
    assert!(server.holding(&[first, second]).out_of_sight.is_empty());
}

#[test]
fn a_long_name_that_another_program_passes_on_still_finds_its_window() {
    let (mut server, mut hand, inhibitor) = playing("idle-long");
    hand.app.easel.destroy(inhibitor);
    let win = hand.shows(&mut server, 300, 200);
    let long = format!("org.example.{}", "x".repeat(243));
    let wire = &mut hand.app.easel.desk.wire;
    wire.send(win.top, 3, &text(&long));
    hand.heard(&mut server);
    let written = Notice::Asks(1, asker(&long, Some(PORTAL), 812)).written();
    let Some(Notice::Asks(number, who)) = Notice::read(&written) else {
        panic!("{written:?} is no ask");
    };
    server.asked_over_the_bus(number, who.clone());
    assert_eq!(server.holding(&SHOWN), holds([who.clone()]));
    assert_eq!(server.holding(&[]), would_hold([who]));
}

#[test]
fn a_window_without_a_picture_does_not_count_as_one_of_its_app() {
    let mut server = offering();
    server.screens(&lit(1000, 800));
    let mut hand = Hand::new(&mut server, "idle-bare");
    let win = hand.shows(&mut server, 300, 200);
    let player = asker("player", Some("video-player"), own());
    server.asked_over_the_bus(1, player.clone());
    assert_eq!(server.holding(&[]).out_of_sight.len(), 1);
    hand.app.easel.attach(win.surface, 0);
    hand.app.easel.commit(win.surface);
    hand.heard(&mut server);
    assert_eq!(server.holding(&SHOWN), holds([player]));
    assert_eq!(server.holding(&[]), Holding::default());
}

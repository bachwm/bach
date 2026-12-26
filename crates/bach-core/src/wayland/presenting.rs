use bach_model::Spot;
use smithay::backend::input::InputTime;

use super::drawn::Onto;
use super::hands::{BUTTON, Hand, Heard, KEY, LEFT, MOTION, MOUSE};
use super::locking::{self, Locker, locking_two};
use super::managers::{
    FOCUS, HIDE, MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, SEAT, SET_POSITION, WINDOW, Wm,
};
use super::paneled::{Asks, BAR, Shelf, both, one, show, two};
use super::presented::{Arrival, Awaited, UNANSWERED, VERSION};
use super::sharp::drawn_by_the_cpu;
use super::toplevels::Win;
use super::wire::{hears_all, word, words};
use super::*;
use crate::resting::Resting;

const SOLID: u32 = 0xff00_ff00;
const SET_BORDER: u32 = 16;
const SET_SHADOW: u32 = 19;
const A: u32 = 30;
const J: u32 = 36;
const SYM_J: u32 = 0x6a;
const GET_KEY_BINDING: u32 = 3;
const ENABLE: u32 = 1;
const DOOR: &str = "wp_presentation";
const CLOCK: u32 = 0;
const FEEDBACK: u32 = 1;
const ON: u32 = 0;
const PRESENTED: u32 = 1;
const DISCARDED: u32 = 2;
const GET_SUBSURFACE: u32 = 1;
const SET_SUBSURFACE_POSITION: u32 = 1;
const DESTROY_PANEL: u32 = 7;
const DESTROY_LOCK: u32 = 0;
const UNLOCK: u32 = 2;
const ACK_LOCK: u32 = 1;
const MONOTONIC: u32 = 1;
const VSYNC_CLOCK_AND_COMPLETION: u32 = 1 | 2 | 4;

const ARRIVAL: Arrival = Arrival {
    at: Some(Duration::new(7, 9)),
    sequence: Some((3 << 32) | 41),
    refresh_mhz: 60_000,
};

struct Desk {
    hand: Hand,
    door: u32,
}

impl Desk {
    fn on(server: &mut Server, mut hand: Hand) -> Desk {
        server.offers_presentation();
        let door = hand.app.easel.desk.door(server, DOOR, VERSION);
        let heard = hand.heard(server);
        let clock = |(from, code, body): &(u32, u32, Vec<u8>)| {
            (*from, *code) == (door, CLOCK) && word(body, 0) == MONOTONIC
        };
        assert!(heard.iter().any(clock), "{heard:?}");
        Desk { hand, door }
    }

    fn wishes(&mut self, surface: u32) -> u32 {
        let wire = &mut self.hand.app.easel.desk.wire;
        let feedback = wire.id();
        wire.send(self.door, FEEDBACK, &words(&[surface, feedback]));
        feedback
    }

    fn draws(&mut self, surface: u32) -> u32 {
        self.draws_as_big_as(surface, (400, 300))
    }

    fn draws_as_big_as(&mut self, surface: u32, (width, height): (u32, u32)) -> u32 {
        let feedback = self.wishes(surface);
        let buffer = self.hand.app.picture(width, height);
        self.hand.app.easel.attach(surface, buffer);
        self.hand.app.easel.commit(surface);
        feedback
    }

    fn told(&mut self, server: &mut Server, feedback: u32) -> Vec<u32> {
        let heard = self.hand.heard(server);
        codes(&heard, feedback)
    }
}

fn codes(heard: &Heard, feedback: u32) -> Vec<u32> {
    let own = heard.iter().filter(|(from, _, _)| *from == feedback);
    own.map(|(_, code, _)| *code).collect()
}

fn whole(spot: Spot) -> Onto {
    let side = |length: u32| i32::try_from(length).unwrap();
    Onto::upright(side(spot.size.width), side(spot.size.height))
}

fn drawn(server: &mut Server, spot: Spot) -> Option<Awaited> {
    let waits = waits_on(server, spot);
    let (pictures, _) = server.shown_beside(spot);
    let awaited = server.awaits(spot.place, drawn_by_the_cpu(&pictures, whole(spot)).shown);
    assert!(awaited.is_some() || waits.is_none());
    awaited
}

fn waits_on(server: &mut Server, spot: Spot) -> Option<u64> {
    let (pictures, _) = server.shown_beside(spot);
    server.latest_to_present(&pictures, &whole(spot))
}

fn reaches(server: &mut Server, spot: Spot) {
    if let Some(awaited) = drawn(server, spot) {
        server.presented(awaited, ARRIVAL);
    }
}

fn awaited_on(server: &mut Server, spot: Spot) -> bool {
    drawn(server, spot).is_some()
}

fn window(server: &mut Server, name: &str) -> (Desk, Win) {
    let mut hand = Hand::new(server, name);
    let win = hand.shows(server, 400, 300);
    (Desk::on(server, hand), win)
}

#[test]
fn an_app_hears_when_its_picture_reached_which_screen() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "told-when");
    let win = shelf.hand.shows(&mut server, 400, 300);
    let output = shelf.outputs[0];
    let mut desk = Desk::on(&mut server, shelf.hand);
    let feedback = desk.draws(win.surface);
    assert!(desk.told(&mut server, feedback).is_empty());
    assert!(awaited_on(&mut server, one()));
    assert!(!awaited_on(&mut server, two()));
    reaches(&mut server, two());
    assert!(desk.told(&mut server, feedback).is_empty());
    let awaited = drawn(&mut server, one()).unwrap();
    assert!(desk.told(&mut server, feedback).is_empty());
    server.presented(awaited, ARRIVAL);
    let heard = desk.hand.heard(&mut server);
    assert_eq!(codes(&heard, feedback), [ON, PRESENTED]);
    let own: Vec<_> = heard
        .iter()
        .filter(|(from, ..)| *from == feedback)
        .collect();
    assert_eq!(own[0].2, words(&[output]));
    let told = [0, 7, 9, 16_666_666, 3, 41, VSYNC_CLOCK_AND_COMPLETION];
    assert_eq!(own[1].2, words(&told));
    reaches(&mut server, one());
    assert!(desk.told(&mut server, feedback).is_empty());
}

#[test]
fn a_picture_that_another_one_replaced_before_it_was_drawn_was_never_presented() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-late");
    let first = desk.draws(win.surface);
    let second = desk.draws(win.surface);
    let heard = desk.hand.heard(&mut server);
    assert_eq!(codes(&heard, first), [DISCARDED]);
    assert!(codes(&heard, second).is_empty());
    reaches(&mut server, one());
    assert_eq!(desk.told(&mut server, second), [PRESENTED]);
}

#[test]
fn a_picture_whose_frame_was_lost_is_presented_by_the_next_one_that_shows_it() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-lost");
    let feedback = desk.draws(win.surface);
    desk.hand.heard(&mut server);
    drop(drawn(&mut server, one()).unwrap());
    assert!(desk.told(&mut server, feedback).is_empty());
    reaches(&mut server, one());
    assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
}

#[test]
fn a_picture_replaced_while_its_frame_was_on_its_way_hears_whether_that_frame_arrived() {
    for arrives in [true, false] {
        let mut server = both();
        let (mut desk, win) = window(&mut server, "told-between");
        let first = desk.draws(win.surface);
        desk.hand.heard(&mut server);
        let awaited = drawn(&mut server, one()).unwrap();
        let second = desk.draws(win.surface);
        assert!(desk.told(&mut server, first).is_empty());
        let wanted = if arrives {
            server.presented(awaited, ARRIVAL);
            PRESENTED
        } else {
            drop(awaited);
            DISCARDED
        };
        server.tick_beside_screens(Instant::now());
        assert_eq!(desk.told(&mut server, first), [wanted]);
        reaches(&mut server, one());
        assert_eq!(desk.told(&mut server, second), [PRESENTED]);
    }
}

#[test]
fn a_surface_that_goes_while_its_frame_is_on_its_way_was_not_presented() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-gone");
    let feedback = desk.draws(win.surface);
    desk.hand.heard(&mut server);
    let awaited = drawn(&mut server, one()).unwrap();
    desk.hand.app.easel.destroy(win.surface);
    assert_eq!(desk.told(&mut server, feedback), [DISCARDED]);
    server.presented(awaited, ARRIVAL);
    assert!(desk.told(&mut server, feedback).is_empty());
}

#[test]
fn a_window_that_goes_while_its_surface_stays_was_presented_only_by_a_frame_on_its_way() {
    for drawn_before in [true, false] {
        let mut server = both();
        let (mut desk, win) = window(&mut server, "told-role");
        let feedback = desk.draws(win.surface);
        desk.hand.heard(&mut server);
        let awaited = drawn_before.then(|| drawn(&mut server, one()).unwrap());
        desk.hand.app.easel.desk.wire.send(win.top, 0, &[]);
        let told = desk.told(&mut server, feedback);
        if let Some(awaited) = awaited {
            assert!(told.is_empty());
            server.presented(awaited, ARRIVAL);
            assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
        } else {
            assert_eq!(told, [DISCARDED]);
        }
        assert!(!awaited_on(&mut server, one()));
    }
}

#[test]
fn a_bar_or_a_lock_that_goes_while_its_surface_stays_was_not_presented() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "told-bar");
    let (bar, _) = shelf.shows(&mut server, BAR);
    let desk = Desk::on(&mut server, shelf.hand);
    let of_the_bar = (
        server,
        desk,
        bar.surface,
        bar.role,
        DESTROY_PANEL,
        (1280, 30),
    );
    let (mut server, ..) = locking_two();
    let mut locker = Locker::new(&mut server, "told-lock-goes");
    let (face, surface, serials) = locker.face(&mut server, locker.output);
    let wire = &mut locker.hand.app.easel.desk.wire;
    wire.send(face, ACK_LOCK, &words(&[serials[0]]));
    let desk = Desk::on(&mut server, locker.hand);
    let whole = (locking::spot().size.width, locking::spot().size.height);
    let of_the_lock = (server, desk, surface, face, DESTROY_LOCK, whole);
    for (mut server, mut desk, surface, role, destroy, size) in [of_the_bar, of_the_lock] {
        let feedback = desk.draws_as_big_as(surface, size);
        assert!(desk.told(&mut server, feedback).is_empty());
        desk.hand.app.easel.desk.wire.send(role, destroy, &[]);
        assert_eq!(desk.told(&mut server, feedback), [DISCARDED]);
    }
}

#[test]
fn what_the_lock_program_drew_before_the_unlock_was_not_presented() {
    let (mut server, ..) = locking_two();
    let mut locker = Locker::new(&mut server, "told-unlock");
    let (surface, _) = locker.shows(&mut server);
    server.lock_shown();
    let lock = locker.lock;
    let mut desk = Desk::on(&mut server, locker.hand);
    let size = locking::spot().size;
    let feedback = desk.draws_as_big_as(surface, (size.width, size.height));
    assert!(desk.told(&mut server, feedback).is_empty());
    desk.hand.app.easel.desk.wire.send(lock, UNLOCK, &[]);
    assert_eq!(desk.told(&mut server, feedback), [DISCARDED]);
}

#[test]
fn a_bar_whose_named_screen_goes_was_not_presented_there() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "told-bar-goes");
    let output = shelf.outputs[0];
    let (named, _) = shelf.shows(&mut server, Asks { output, ..BAR });
    let (free, _) = shelf.shows(&mut server, BAR);
    let mut desk = Desk::on(&mut server, shelf.hand);
    let [of_the_named, of_the_free] =
        [named, free].map(|bar| desk.draws_as_big_as(bar.surface, (1280, 30)));
    desk.hand.heard(&mut server);
    show(&mut server, &[two()]);
    let heard = desk.hand.heard(&mut server);
    assert_eq!(codes(&heard, of_the_named), [DISCARDED]);
    assert!(codes(&heard, of_the_free).is_empty());
}

#[test]
fn a_menu_that_is_dismissed_was_not_presented() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-menu");
    let app = &mut desk.hand.app;
    let positioner = app.positioner((100, 100), (0, 0), true);
    let menu = app.unsaid_menu(win.xdg, positioner);
    app.easel.commit(menu.surface);
    let heard = desk.hand.heard(&mut server);
    menus::drawn(&mut desk.hand, &heard, &menu);
    let feedback = desk.draws_as_big_as(menu.surface, (100, 100));
    assert!(desk.told(&mut server, feedback).is_empty());
    desk.hand.app.easel.attach(win.surface, 0);
    desk.hand.app.easel.commit(win.surface);
    assert_eq!(desk.told(&mut server, feedback), [DISCARDED]);
}

#[test]
fn a_window_on_two_screens_is_presented_by_the_first_of_them_that_shows_it() {
    for quick in [0, 1] {
        let mut server = both();
        let mut shelf = Shelf::new(&mut server, "told-twice");
        let win = shelf.hand.shows(&mut server, 400, 300);
        let outputs = [shelf.outputs[0], shelf.outputs[1]];
        let mut desk = Desk::on(&mut server, shelf.hand);
        let (mut wm, heard) = Wm::binds(&mut server);
        let windows = wm.made(&heard, WINDOW);
        wm.finish(&mut server, MANAGE_FINISH);
        let between = one().size.width - 200;
        let node = wm.node(windows[0]);
        wm.wire.send(node, SET_POSITION, &words(&[between, 100]));
        wm.finish(&mut server, RENDER_FINISH);
        desk.hand.heard(&mut server);
        let feedback = desk.draws(win.surface);
        desk.hand.heard(&mut server);
        let mut frames = [one(), two()].map(|spot| drawn(&mut server, spot));
        server.presented(frames[quick].take().unwrap(), ARRIVAL);
        let heard = desk.hand.heard(&mut server);
        assert_eq!(codes(&heard, feedback), [ON, PRESENTED]);
        let told = heard.iter().find(|(from, ..)| *from == feedback);
        assert_eq!(told.unwrap().2, words(&[outputs[quick]]));
        server.presented(frames[1 - quick].take().unwrap(), ARRIVAL);
        assert!(desk.told(&mut server, feedback).is_empty());
    }
}

#[test]
fn a_commit_that_brings_no_picture_leaves_the_one_before_it_awaited() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-same");
    let feedback = desk.draws(win.surface);
    desk.hand.app.easel.commit(win.surface);
    assert!(desk.told(&mut server, feedback).is_empty());
    reaches(&mut server, one());
    assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
}

#[test]
fn an_app_that_asks_without_a_new_picture_hears_of_the_next_frame() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-again");
    let feedback = desk.wishes(win.surface);
    desk.hand.heard(&mut server);
    assert!(!awaited_on(&mut server, one()));
    desk.hand.app.easel.commit(win.surface);
    desk.hand.heard(&mut server);
    let waits = |server: &mut Server| [one(), two()].map(|spot| waits_on(server, spot));
    let asked = waits(&mut server);
    assert!(asked[0].is_some() && asked[0] == asked[1]);
    reaches(&mut server, one());
    assert_eq!(waits(&mut server), [None, None]);
    assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
}

#[test]
fn each_resting_screen_of_a_window_draws_once_for_an_app_that_asks_and_the_first_answers() {
    for quick in [0, 1] {
        let mut server = both();
        let (mut desk, win) = window(&mut server, "told-each");
        let spots = [one(), two()];
        let mut rests = [(); 2].map(|()| Resting::default());
        let mut draws = |server: &mut Server| {
            let looks = spots.iter().zip(&mut rests);
            let looks = looks.map(|(spot, rest)| {
                let waiting = waits_on(server, *spot);
                (!rest.has_tried(waiting)).then(|| {
                    rest.drew((), Instant::now(), waiting);
                    drawn(server, *spot).unwrap()
                })
            });
            looks.collect::<Vec<_>>()
        };
        assert!(draws(&mut server).iter().all(Option::is_none));
        let feedback = desk.wishes(win.surface);
        desk.hand.app.easel.commit(win.surface);
        desk.hand.heard(&mut server);
        let mut frames = draws(&mut server);
        assert!(draws(&mut server).iter().all(Option::is_none));
        server.presented(frames[quick].take().unwrap(), ARRIVAL);
        assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
        server.presented(frames[1 - quick].take().unwrap(), ARRIVAL);
        assert!(desk.told(&mut server, feedback).is_empty());
        assert!(draws(&mut server).iter().all(Option::is_none));
    }
}

#[test]
fn what_no_screen_shows_was_not_presented() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-hidden");
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.wire.send(windows[0], HIDE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    let feedback = desk.draws(win.surface);
    desk.hand.heard(&mut server);
    for spot in [one(), two()] {
        assert!(!awaited_on(&mut server, spot));
        reaches(&mut server, spot);
    }
    assert!(desk.told(&mut server, feedback).is_empty());
    desk.hand.app.easel.destroy(win.surface);
    assert_eq!(desk.told(&mut server, feedback), [DISCARDED]);
}

#[test]
fn while_locked_no_window_is_presented() {
    let (mut server, right, _) = locking_two();
    let (mut desk, win) = window(&mut server, "told-locked");
    let mut locker = Locker::new(&mut server, "told-lock");
    server.lock_shown();
    let feedback = desk.draws(win.surface);
    desk.hand.heard(&mut server);
    for spot in [right, locking::spot()] {
        assert!(!awaited_on(&mut server, spot));
    }
    locker.unlocks(&mut server);
    reaches(&mut server, right);
    reaches(&mut server, locking::spot());
    assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
}

fn child(desk: &mut Desk, server: &mut Server, parent: u32) -> (u32, u32) {
    let door = &mut desk.hand.app.easel.desk;
    let subs = door.door(server, "wl_subcompositor", 1);
    let child = desk.hand.app.easel.surface();
    let wire = &mut desk.hand.app.easel.desk.wire;
    let role = wire.id();
    wire.send(subs, GET_SUBSURFACE, &words(&[role, child, parent]));
    (child, role)
}

#[test]
fn a_surface_inside_a_window_is_presented_with_it() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-inside");
    let (child, _) = child(&mut desk, &mut server, win.surface);
    let feedback = desk.draws(child);
    desk.hand.heard(&mut server);
    assert!(!awaited_on(&mut server, one()));
    desk.hand.app.easel.commit(win.surface);
    desk.hand.heard(&mut server);
    assert!(awaited_on(&mut server, one()));
    reaches(&mut server, one());
    assert_eq!(desk.told(&mut server, feedback), [PRESENTED]);
}

#[test]
fn a_surface_that_lies_off_every_screen_waits_although_its_window_is_seen() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-outside");
    let (child, role) = child(&mut desk, &mut server, win.surface);
    let place = |desk: &mut Desk, x: u32| {
        let wire = &mut desk.hand.app.easel.desk.wire;
        wire.send(role, SET_SUBSURFACE_POSITION, &words(&[x, 0]));
    };
    place(&mut desk, 5000);
    let inside = desk.draws(child);
    let around = desk.draws(win.surface);
    desk.hand.heard(&mut server);
    reaches(&mut server, one());
    reaches(&mut server, two());
    let heard = desk.hand.heard(&mut server);
    assert_eq!(codes(&heard, around), [PRESENTED]);
    assert!(codes(&heard, inside).is_empty());
    place(&mut desk, 10);
    desk.hand.app.easel.commit(win.surface);
    desk.hand.heard(&mut server);
    reaches(&mut server, one());
    assert_eq!(desk.told(&mut server, inside), [PRESENTED]);
}

#[test]
fn all_that_an_app_asked_for_one_picture_hears_the_same_and_too_much_ends_the_app() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "told-much");
    let half = UNANSWERED / 2;
    let first: Vec<u32> = (0..half).map(|_| desk.wishes(win.surface)).collect();
    desk.hand.app.easel.commit(win.surface);
    desk.hand.heard(&mut server);
    let awaited = drawn(&mut server, one()).unwrap();
    let second: Vec<u32> = (0..half).map(|_| desk.wishes(win.surface)).collect();
    desk.hand.app.easel.commit(win.surface);
    let heard = desk.hand.heard(&mut server);
    let told = |heard: &Heard, asked: &[u32]| -> Vec<u32> {
        let own = asked.iter().flat_map(|feedback| codes(heard, *feedback));
        own.collect()
    };
    assert!(told(&heard, &first).is_empty());
    server.presented(awaited, ARRIVAL);
    reaches(&mut server, one());
    let heard = desk.hand.heard(&mut server);
    assert_eq!(told(&heard, &first), vec![PRESENTED; half]);
    assert_eq!(told(&heard, &second), vec![PRESENTED; half]);
    let clients = server.clients();
    for _ in 0..UNANSWERED {
        desk.wishes(win.surface);
    }
    desk.hand.heard(&mut server);
    assert_eq!(server.clients(), clients);
    desk.wishes(win.surface);
    hears_all(&mut server);
    assert_eq!(server.clients(), clients - 1);
}

#[test]
fn an_app_is_told_the_time_at_which_the_kernel_heard_the_person() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "told-felt");
    hand.shows(&mut server, 400, 300);
    server.pointer_to(640.0, 360.0);
    hand.heard(&mut server);
    let at = InputTime::from_micros(5_000_999);
    server.felt_at(at, |server| {
        server.key(A, true);
        server.pointer_to(650.0, 360.0);
        server.button(MOUSE, LEFT, true);
    });
    let heard = hand.heard(&mut server);
    let key = &hand.keyboard_heard(&heard, KEY)[0];
    assert_eq!((word(key, 4), word(key, 8)), (5_000, A));
    let moved = &hand.pointer_heard(&heard, MOTION)[0];
    assert_eq!(word(moved, 0), 5_000);
    let pressed = &hand.pointer_heard(&heard, BUTTON)[0];
    assert_eq!((word(pressed, 4), word(pressed, 8)), (5_000, LEFT));
    server.key(A, false);
    let heard = hand.heard(&mut server);
    let since = word(&hand.keyboard_heard(&heard, KEY)[0], 4);
    assert!(InputTime::now().millis().wrapping_sub(since) < 60_000);
}

#[test]
fn what_waited_for_the_window_manager_still_carries_the_time_at_which_the_kernel_heard_it() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "told-waited");
    hand.shows(&mut server, 400, 300);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    let binding = wm.wire.id();
    let words_of_it = words(&[binding, SYM_J, 0]);
    wm.wire.send(seat, GET_KEY_BINDING, &words_of_it);
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.pointer_to(640.0, 360.0);
    hand.heard(&mut server);
    let felt = |server: &mut Server, millis: u64, then: &dyn Fn(&mut Server)| {
        server.felt_at(InputTime::from_micros(millis * 1000), then);
    };
    felt(&mut server, 5_000, &|server| server.key(J, true));
    felt(&mut server, 5_010, &|server| {
        server.pointer_to(650.0, 360.0)
    });
    felt(&mut server, 5_020, &|server| {
        server.pointer_to(660.0, 360.0)
    });
    felt(&mut server, 5_030, &|server| {
        server.button(MOUSE, LEFT, true);
    });
    felt(&mut server, 5_040, &|server| server.key(A, true));
    let heard = hand.heard(&mut server);
    assert!(hand.pointer_heard(&heard, MOTION).is_empty(), "{heard:?}");
    wm.heard(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = hand.heard(&mut server);
    let first = |all: Vec<Vec<u8>>, at: usize| all.iter().map(|body| word(body, at)).next();
    assert_eq!(first(hand.pointer_heard(&heard, MOTION), 0), Some(5_020));
    assert_eq!(first(hand.pointer_heard(&heard, BUTTON), 4), Some(5_030));
    assert_eq!(first(hand.keyboard_heard(&heard, KEY), 4), Some(5_040));
}

#[test]
fn a_screen_has_nothing_new_to_show_until_what_moves_beside_it_reaches_it() {
    let mut server = both();
    let (mut desk, win) = window(&mut server, "beside");
    desk.draws(win.surface);
    desk.hand.heard(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    let node = wm.node(window);
    let mut stands = |server: &mut Server, right: u32, border: u32, shadow: u32| {
        let left = one().size.width - 400 - right;
        wm.wire.send(node, SET_POSITION, &words(&[left, 100]));
        wm.wire
            .send(window, SET_BORDER, &words(&[border, SOLID, SOLID]));
        wm.wire
            .send(window, SET_SHADOW, &words(&[shadow, SOLID, 0, 0]));
        wm.finish(server, RENDER_FINISH);
        wm.finish(server, MANAGE_DIRTY);
        wm.finish(server, MANAGE_FINISH);
    };
    let shows = |server: &mut Server| {
        [one(), two()].map(|spot| {
            let (mut pictures, _) = server.shown_beside(spot);
            pictures.extend(server.pointer(spot.at, 1.0));
            Gist::of(&pictures, &whole(spot))
        })
    };
    server.pointer_to(300.0, 300.0);
    stands(&mut server, 200, 3, 20);
    let mut last = shows(&mut server);
    let mut changes = |server: &mut Server, what: &str, wanted: [bool; 2]| {
        let now = shows(server);
        let changed = [last[0] != now[0], last[1] != now[1]];
        assert_eq!(changed, wanted, "{what}");
        last = now;
    };
    changes(&mut server, "nothing", [false, false]);
    server.pointer_to(400.0, 300.0);
    changes(&mut server, "the pointer far away", [true, false]);
    stands(&mut server, 30, 3, 20);
    changes(&mut server, "a shadow before the edge", [true, false]);
    stands(&mut server, 21, 3, 20);
    changes(&mut server, "a shadow over the edge", [true, true]);
    stands(&mut server, 20, 3, 0);
    changes(&mut server, "no shadow", [true, true]);
    stands(&mut server, 4, 3, 0);
    changes(&mut server, "a border before the edge", [true, false]);
    stands(&mut server, 2, 3, 0);
    changes(&mut server, "a border over the edge", [true, true]);
    stands(&mut server, 0, 0, 0);
    changes(&mut server, "a window at the edge", [true, true]);
    server.pointer_to(500.0, 300.0);
    changes(&mut server, "the pointer beside it", [true, false]);
    wm.wire
        .send(node, SET_POSITION, &words(&[one().size.width - 399, 100]));
    wm.finish(&mut server, RENDER_FINISH);
    changes(&mut server, "a window over the edge", [true, true]);
    server.pointer_to(f64::from(one().size.width) + 300.0, 300.0);
    changes(&mut server, "the pointer over there", [true, true]);
    server.pointer_to(f64::from(one().size.width) + 310.0, 300.0);
    changes(&mut server, "the pointer only there", [false, true]);
}

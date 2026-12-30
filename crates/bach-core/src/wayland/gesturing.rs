use bach_model::DeviceId;
use smithay::backend::input::InputTime;

use super::carrying;
use super::hands::{Hand, LEFT, MOUSE, screen};
use super::held::DEVICES;
use super::lifecycle::{server, stay};
use super::locking::{Locker, locking};
use super::managers::{
    FOCUS, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, SEAT, WINDOW, Wm, of,
};
use super::toplevels::Win;
use super::wire::{word, words};
use super::*;

const PAD: DeviceId = DeviceId(5);
const OTHER: DeviceId = DeviceId(6);
const GET_SWIPE: u32 = 0;
const GET_PINCH: u32 = 1;
const GET_HOLD: u32 = 3;
const BEGAN: u32 = 0;
const MOVED: u32 = 1;
const ENDED: u32 = 2;
const HOLD_ENDED: u32 = 1;
const GET_KEY_BINDING: u32 = 3;
const GET_POINTER_BINDING: u32 = 6;
const START: u32 = 7;
const GET_SWIPE_BINDING: u32 = 9;
const ENABLE: u32 = 1;
const LOGO: u32 = 64;
const SUPER: u32 = 125;
const A: u32 = 30;

struct Browser {
    hand: Hand,
    swipe: u32,
    pinch: u32,
    hold: u32,
}

type Told = (u32, Vec<u32>);

impl Browser {
    fn of(server: &mut Server, mut hand: Hand) -> Browser {
        let pointer = hand.pointer;
        let desk = &mut hand.app.easel.desk;
        let gestures = desk.door(server, "zwp_pointer_gestures_v1", 3);
        let [swipe, pinch, hold] = [GET_SWIPE, GET_PINCH, GET_HOLD].map(|asks| {
            let id = desk.wire.id();
            desk.wire.send(gestures, asks, &words(&[id, pointer]));
            id
        });
        Browser {
            hand,
            swipe,
            pinch,
            hold,
        }
    }

    fn told(&mut self, server: &mut Server, gesture: u32) -> Vec<Told> {
        let heard = self.hand.heard(server);
        heard
            .iter()
            .filter(|(from, _, _)| *from == gesture)
            .map(|(_, code, body)| {
                let all = body.len() / 4;
                (*code, (0..all).map(|at| word(body, 4 * at)).collect())
            })
            .collect()
    }

    fn hears_nothing(&mut self, server: &mut Server) {
        let ours = [self.swipe, self.pinch, self.hold];
        let heard = self.hand.heard(server);
        let heard: Vec<_> = heard
            .iter()
            .filter(|(from, _, _)| ours.contains(from))
            .collect();
        assert!(heard.is_empty(), "{heard:?}");
    }
}

fn fixed(units: f64) -> u32 {
    (units * 256.0) as i32 as u32
}

fn spread(scale: f64) -> Spread {
    Spread {
        by: (1.5, -2.0),
        scale,
        turn: 3.0,
    }
}

fn started(name: &str) -> (Server, Browser, Win) {
    let mut server = server();
    server.screens(&screen());
    let hand = Hand::new(&mut server, name);
    let mut browser = Browser::of(&mut server, hand);
    let win = browser.hand.shows(&mut server, 300, 200);
    (server, browser, win)
}

fn codes(told: &[Told]) -> Vec<u32> {
    told.iter().map(|(code, _)| *code).collect()
}

fn cancelled(told: &[Told]) -> bool {
    matches!(told, [(ENDED, body)] if body.last() == Some(&1))
}

#[test]
fn an_app_hears_a_pinch_on_its_window_from_its_start_to_its_end() {
    let (mut server, mut browser, win) = started("pinch-first");
    let pinch = browser.pinch;
    server.felt_at(InputTime::from_micros(7_000_000), |server| {
        server.gesture_began(PAD, Gesture::Pinch, 2);
        server.gesture_moved(PAD, Gesture::Pinch, spread(1.25));
        server.gesture_moved(PAD, Gesture::Pinch, spread(1.5));
        server.gesture_ended(PAD, Gesture::Pinch, false);
    });
    let told = browser.told(&mut server, pinch);
    let moved = |scale| {
        let words = [1.5, -2.0, scale, 3.0].map(fixed);
        (MOVED, [&[7_000][..], &words].concat())
    };
    assert_eq!(codes(&told), [BEGAN, MOVED, MOVED, ENDED]);
    assert_eq!(told[0].1[1..], [7_000, win.surface, 2]);
    assert_eq!(told[1..3], [moved(1.25), moved(1.5)]);
    assert_eq!(told[3].1[1..], [7_000, 0]);
}

#[test]
fn an_app_hears_fingers_that_rest_and_a_swipe_nobody_else_wants() {
    let (mut server, mut browser, win) = started("pinch-others");
    let (swipe, hold) = (browser.swipe, browser.hold);
    server.gesture_began(PAD, Gesture::Hold, 1);
    server.gesture_ended(PAD, Gesture::Hold, true);
    let told = browser.told(&mut server, hold);
    assert_eq!(codes(&told), [BEGAN, HOLD_ENDED]);
    assert_eq!(told[0].1[2..], [win.surface, 1]);
    assert_eq!(told[1].1[2], 1);
    server.swipe_began(PAD, 3, 0);
    server.swipe_moved(PAD, (4.0, -8.0), 0);
    server.swipe_ended(PAD, false, 0);
    let told = browser.told(&mut server, swipe);
    assert_eq!(codes(&told), [BEGAN, MOVED, ENDED]);
    assert_eq!(told[0].1[2..], [win.surface, 3]);
    assert_eq!(told[1].1[1..], [fixed(4.0), fixed(-8.0)]);
    assert_eq!(told[2].1[2], 0);
}

#[test]
fn a_pinch_over_no_window_is_heard_by_nobody_also_when_the_pointer_comes_to_one() {
    let (mut server, mut browser, _) = started("pinch-desktop");
    server.pointer_to(10.0, 10.0);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    server.pointer_to(640.0, 360.0);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    server.gesture_ended(PAD, Gesture::Pinch, false);
    browser.hears_nothing(&mut server);
}

#[test]
fn a_pinch_whose_window_the_pointer_leaves_ends_as_cancelled_and_no_other_app_hears_the_rest() {
    let (mut server, mut browser, _) = started("pinch-leaves");
    let hand = Hand::new(&mut server, "pinch-beside");
    let mut beside = Browser::of(&mut server, hand);
    beside.hand.shows(&mut server, 100, 80);
    server.pointer_to(500.0, 280.0);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    let pinch = browser.pinch;
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
    server.pointer_to(640.0, 360.0);
    assert!(cancelled(&browser.told(&mut server, pinch)));
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    server.pointer_to(500.0, 280.0);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    server.gesture_ended(PAD, Gesture::Pinch, false);
    browser.hears_nothing(&mut server);
    beside.hears_nothing(&mut server);
}

#[test]
fn one_gesture_runs_at_a_time_and_belongs_to_the_touchpad_that_began_it() {
    let (mut server, mut browser, _) = started("pinch-two-pads");
    let pinch = browser.pinch;
    server.gesture_began(PAD, Gesture::Pinch, 2);
    server.gesture_began(OTHER, Gesture::Pinch, 3);
    server.gesture_moved(OTHER, Gesture::Pinch, spread(3.0));
    server.gesture_ended(OTHER, Gesture::Pinch, false);
    server.gesture_ended(PAD, Gesture::Hold, false);
    server.device_gone(OTHER);
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
    server.device_gone(PAD);
    assert!(cancelled(&browser.told(&mut server, pinch)));
    server.gesture_began(OTHER, Gesture::Pinch, 2);
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
}

#[test]
fn a_touchpad_that_begins_anew_without_an_end_ends_what_it_began() {
    let (mut server, mut browser, _) = started("pinch-anew");
    let hold = browser.hold;
    server.gesture_began(PAD, Gesture::Hold, 2);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    let told = browser.told(&mut server, hold);
    assert_eq!(codes(&told), [BEGAN, HOLD_ENDED]);
    assert_eq!(told[1].1[2], 1);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    let pinch = browser.pinch;
    assert_eq!(codes(&browser.told(&mut server, pinch)), [MOVED]);
}

fn binds_a_swipe(waits: bool) -> (Server, Browser, Wm, u32) {
    let (mut server, browser, _) = started("pinch-replaced");
    let (mut wm, seat) = binds_a_key(&mut server);
    let three = wm.wire.id();
    wm.wire.send(seat, GET_SWIPE_BINDING, &words(&[three, 3]));
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    wm.heard(&mut server);
    wm.wire.send(three, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    if waits {
        server.key(SUPER, true);
        server.key(A, true);
        wm.heard(&mut server);
    }
    (server, browser, wm, three)
}

#[test]
fn a_swipe_for_the_window_manager_ends_what_its_touchpad_began_for_an_app() {
    for waits in [false, true] {
        let (mut server, mut browser, mut wm, three) = binds_a_swipe(waits);
        server.gesture_began(PAD, Gesture::Hold, 3);
        server.swipe_began(PAD, 3, 0);
        let mut heard = wm.heard(&mut server);
        heard.extend(wm.finish(&mut server, MANAGE_FINISH));
        heard.extend(wm.finish(&mut server, RENDER_FINISH));
        assert_eq!(of(&heard, three, BEGAN).len(), 1);
        let hold = browser.hold;
        let told = browser.told(&mut server, hold);
        assert_eq!(codes(&told), [BEGAN, HOLD_ENDED]);
        assert_eq!(told[1].1[2], 1);
        assert_eq!(server.hands.touching, None);
        server.swipe_ended(PAD, false, 0);
        server.gesture_began(OTHER, Gesture::Pinch, 2);
        assert_eq!(server.hands.touching, Some((OTHER, Gesture::Pinch)));
    }
}

#[test]
fn what_a_touchpad_begins_ends_its_unfinished_swipe_for_the_window_manager() {
    for waits in [false, true] {
        for what in [Gesture::Swipe, Gesture::Pinch] {
            let (mut server, mut browser, mut wm, three) = binds_a_swipe(waits);
            server.swipe_began(PAD, 3, 0);
            server.swipe_moved(PAD, (8.0, 0.0), 8);
            let ours = match what {
                Gesture::Swipe => {
                    server.swipe_began(PAD, 4, 16);
                    server.swipe_moved(PAD, (4.0, 0.0), 24);
                    server.swipe_ended(PAD, false, 32);
                    browser.swipe
                }
                _ => {
                    server.gesture_began(PAD, what, 2);
                    server.gesture_moved(PAD, what, spread(2.0));
                    server.gesture_ended(PAD, what, false);
                    browser.pinch
                }
            };
            let mut heard = wm.heard(&mut server);
            for _ in 0..2 {
                heard.extend(wm.finish(&mut server, MANAGE_FINISH));
                heard.extend(wm.finish(&mut server, RENDER_FINISH));
            }
            assert_eq!(of(&heard, three, BEGAN).len(), 1);
            let ended = of(&heard, three, ENDED);
            assert_eq!(ended.len(), 1);
            assert_eq!(word(&ended[0], 0), 1);
            let told = browser.told(&mut server, ours);
            assert_eq!(codes(&told), [BEGAN, MOVED, ENDED]);
            assert_eq!(told[2].1.last(), Some(&0));
            assert_eq!(server.hands.touching, None);
        }
    }
}

#[test]
fn a_second_swipe_for_the_window_manager_ends_the_unfinished_first() {
    for waits in [false, true] {
        let (mut server, _browser, mut wm, three) = binds_a_swipe(waits);
        server.swipe_began(PAD, 3, 0);
        server.swipe_began(PAD, 3, 8);
        server.swipe_ended(PAD, false, 16);
        let mut heard = wm.heard(&mut server);
        for _ in 0..2 {
            heard.extend(wm.finish(&mut server, MANAGE_FINISH));
            heard.extend(wm.finish(&mut server, RENDER_FINISH));
        }
        assert_eq!(of(&heard, three, BEGAN).len(), 2);
        let ended = of(&heard, three, ENDED);
        let cancelled: Vec<u32> = ended.iter().map(|body| word(body, 0)).collect();
        assert_eq!(cancelled, [1, 0]);
    }
}

#[test]
fn a_console_switch_ends_a_pinch() {
    let (mut server, mut browser, _) = started("pinch-console");
    let pinch = browser.pinch;
    server.gesture_began(PAD, Gesture::Pinch, 2);
    browser.told(&mut server, pinch);
    server.hands_away();
    assert!(cancelled(&browser.told(&mut server, pinch)));
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    server.gesture_ended(PAD, Gesture::Pinch, false);
    browser.hears_nothing(&mut server);
}

#[test]
fn a_lock_ends_a_pinch_and_while_it_stands_nobody_hears_one() {
    let mut server = locking();
    let hand = Hand::new(&mut server, "pinch-locked");
    let mut browser = Browser::of(&mut server, hand);
    browser.hand.shows(&mut server, 300, 200);
    let pinch = browser.pinch;
    server.gesture_began(PAD, Gesture::Pinch, 2);
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
    let hand = Hand::new(&mut server, "pinch-locker");
    let screen = Browser::of(&mut server, hand);
    let (swipe, pinch_there, hold) = (screen.swipe, screen.pinch, screen.hold);
    let mut locker = Locker::of(&mut server, screen.hand);
    assert!(cancelled(&browser.told(&mut server, pinch)));
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    server.gesture_ended(PAD, Gesture::Pinch, false);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    browser.hears_nothing(&mut server);
    let heard = locker.hand.heard(&mut server);
    let ours = [swipe, pinch_there, hold];
    assert!(heard.iter().all(|(from, _, _)| !ours.contains(from)));
    locker.unlocks(&mut server);
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    browser.hears_nothing(&mut server);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
}

#[test]
fn no_app_hears_a_pinch_while_something_is_carried() {
    let mut desk = carrying::desk("pinch-carried");
    desk.drags();
    let hand = std::mem::replace(
        &mut desk.to,
        Hand::new(&mut desk.server, "pinch-carried-spare"),
    );
    let mut browser = Browser::of(&mut desk.server, hand);
    desk.server.pointer_to(320.0, 270.0);
    desk.server.gesture_began(PAD, Gesture::Pinch, 2);
    desk.server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    browser.hears_nothing(&mut desk.server);
}

#[test]
fn a_swipe_the_window_manager_bound_reaches_no_app_and_one_it_did_not_bind_does() {
    let (mut server, mut browser, _) = started("pinch-bound");
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    let three = wm.wire.id();
    wm.wire.send(seat, FOCUS, &words(&[window]));
    wm.wire.send(seat, GET_SWIPE_BINDING, &words(&[three, 3]));
    wm.wire.send(three, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.swipe_began(PAD, 3, 0);
    server.swipe_moved(PAD, (4.0, 4.0), 0);
    server.swipe_ended(PAD, false, 0);
    browser.hears_nothing(&mut server);
    assert_eq!(of(&wm.heard(&mut server), three, BEGAN).len(), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.swipe_began(PAD, 4, 0);
    server.swipe_moved(PAD, (4.0, 4.0), 0);
    server.swipe_ended(PAD, false, 0);
    let swipe = browser.swipe;
    assert_eq!(
        codes(&browser.told(&mut server, swipe)),
        [BEGAN, MOVED, ENDED]
    );
}

#[test]
fn a_drag_of_the_window_manager_ends_a_pinch_and_none_begins_during_it() {
    let (mut server, mut browser, _) = started("pinch-dragged");
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    let button = wm.wire.id();
    wm.wire.send(seat, FOCUS, &words(&[window]));
    wm.wire
        .send(seat, GET_POINTER_BINDING, &words(&[button, LEFT, LOGO]));
    wm.wire.send(button, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let pinch = browser.pinch;
    server.gesture_began(PAD, Gesture::Pinch, 2);
    server.key(SUPER, true);
    server.button(MOUSE, LEFT, true);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(codes(&browser.told(&mut server, pinch)), [BEGAN]);
    wm.wire.send(seat, START, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(server.wm.dragging());
    assert!(cancelled(&browser.told(&mut server, pinch)));
    server.gesture_ended(PAD, Gesture::Pinch, false);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    browser.hears_nothing(&mut server);
}

pub(super) fn binds_a_key(server: &mut Server) -> (Wm, u32) {
    let (mut wm, heard) = Wm::binds(server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    let key = wm.wire.id();
    wm.wire.send(seat, FOCUS, &words(&[window]));
    wm.wire
        .send(seat, GET_KEY_BINDING, &words(&[key, 0x61, LOGO]));
    wm.wire.send(key, ENABLE, &[]);
    wm.finish(server, MANAGE_FINISH);
    wm.finish(server, RENDER_FINISH);
    (wm, seat)
}

#[test]
fn steps_that_wait_after_the_pointer_left_never_reach_the_app_it_left() {
    let (mut server, mut browser, _) = started("pinch-waits-leaves");
    let (mut wm, _) = binds_a_key(&mut server);
    server.key(SUPER, true);
    server.key(A, true);
    wm.heard(&mut server);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    server.gesture_moved(PAD, Gesture::Pinch, spread(1.1));
    server.pointer_by(super::keeping::moved(-600.0, 0.0));
    server.gesture_moved(PAD, Gesture::Pinch, spread(2.0));
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let pinch = browser.pinch;
    let told = browser.told(&mut server, pinch);
    assert_eq!(codes(&told), [BEGAN, ENDED]);
    assert!(cancelled(&told[1..]));
}

#[test]
fn a_pinch_that_waits_for_the_window_manager_is_told_after_it_with_its_steps_as_one() {
    let (mut server, mut browser, _) = started("pinch-waits");
    let (mut wm, _) = binds_a_key(&mut server);
    server.key(SUPER, true);
    server.key(A, true);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    server.gesture_began(PAD, Gesture::Pinch, 2);
    for at in 0..600 {
        server.gesture_moved(OTHER, Gesture::Pinch, spread(9.0));
        server.gesture_moved(PAD, Gesture::Pinch, spread(1.0 + f64::from(at) / 256.0));
        server.pointer_by(super::keeping::moved(0.0, 0.0));
    }
    browser.hears_nothing(&mut server);
    assert!(server.wm.in_control());
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let pinch = browser.pinch;
    let told = browser.told(&mut server, pinch);
    assert_eq!(codes(&told), [BEGAN, MOVED]);
    let all = [900.0, -1200.0, 1.0 + 599.0 / 256.0, 1800.0].map(fixed);
    assert_eq!(told[1].1[1..], all);
}

#[test]
fn an_app_holds_only_so_many_gestures() {
    let (mut server, mut browser, _) = started("pinch-many");
    let pointer = browser.hand.pointer;
    let desk = &mut browser.hand.app.easel.desk;
    let gestures = desk.door(&mut server, "zwp_pointer_gestures_v1", 3);
    for _ in 5..DEVICES {
        let id = desk.wire.id();
        desk.wire.send(gestures, GET_PINCH, &words(&[id, pointer]));
    }
    stay(&mut server, 1, "with as many devices as an app may hold");
    let id = desk.wire.id();
    desk.wire.send(gestures, GET_PINCH, &words(&[id, pointer]));
    stay(&mut server, 0, "after one too many");
}

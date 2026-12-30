use std::collections::BTreeSet;

use bach_config::{Keys, Tablet};
use bach_model::DeviceId;
use smithay::backend::input::{Axis, AxisSource, InputTime};
use smithay::input::pointer::AxisFrame;

use super::hands::{BUTTON, FOCUSED, Hand, Heard, KEY, LEFT, MOTION, MOUSE};
use super::keeping::moved;
use super::locking::{LOCKED, Locker, locking};
use super::paneled::{LAUNCHER, Shelf};
use super::penned::{LOWER, Pens, TABLET, draws, hovers, lifts, stroke, tablet_comes, touches};
use super::wire::{hears_all, words};
use super::*;

const PAD: DeviceId = DeviceId(5);
const A: u32 = 30;
const MIDDLE: (f64, f64) = (640.0, 360.0);
const NEAR: (f64, f64) = (0.53125, 0.5);
const AXIS: u32 = 4;
const CAPABILITIES: u32 = 0;
const POINTER_AND_KEYBOARD: u32 = 3;
const FOR_NO_APP: [&str; 3] = ["DeviceAdded", "DeviceRemoved", "SwitchToggle"];

type Does = fn(&mut Server);

const KINDS: [(&str, Does); 18] = [
    ("Keyboard", |server| {
        server.key(A, true);
        server.key(A, false);
    }),
    ("PointerMotion", |server| server.pointer_by(moved(3.0, 2.0))),
    ("PointerMotionAbsolute", |server| {
        let (x, y) = MIDDLE;
        server.pointer_to_from(MOUSE, (x + 7.0, y - 5.0), InputTime::now());
        server.pointer_to_from(MOUSE, MIDDLE, InputTime::now());
    }),
    ("PointerButton", |server| {
        server.button(MOUSE, LEFT, true);
        server.button(MOUSE, LEFT, false);
    }),
    ("PointerAxis", |server| {
        let frame = AxisFrame::new(InputTime::now()).source(AxisSource::Wheel);
        server.scroll(frame.value(Axis::Vertical, 15.0).v120(Axis::Vertical, 120));
    }),
    ("GestureSwipeBegin", |server| server.swipe_began(PAD, 3, 0)),
    ("GestureSwipeUpdate", |server| {
        server.swipe_moved(PAD, (4.0, 8.0), 8);
    }),
    ("GestureSwipeEnd", |server| {
        server.swipe_ended(PAD, false, 16);
    }),
    ("GesturePinchBegin", |server| {
        server.gesture_began(PAD, Gesture::Pinch, 2);
    }),
    ("GesturePinchUpdate", |server| {
        let spread = Spread {
            by: (1.0, 2.0),
            scale: 1.5,
            turn: 3.0,
        };
        server.gesture_moved(PAD, Gesture::Pinch, spread);
    }),
    ("GesturePinchEnd", |server| {
        server.gesture_ended(PAD, Gesture::Pinch, false);
    }),
    ("GestureHoldBegin", |server| {
        server.gesture_began(PAD, Gesture::Hold, 2);
    }),
    ("GestureHoldEnd", |server| {
        server.gesture_ended(PAD, Gesture::Hold, false);
    }),
    ("TabletToolProximity", |server| hovers(server, NEAR)),
    ("TabletToolAxis", |server| draws(server, NEAR)),
    ("TabletToolTip", |server| {
        touches(server, NEAR);
        lifts(server, NEAR);
    }),
    ("TabletToolButton", |server| {
        server.pen_pressed(TABLET, stroke(NEAR, 0.0), LOWER, true);
        server.pen_pressed(TABLET, stroke(NEAR, 0.0), LOWER, false);
        server.pen_left(TABLET);
    }),
    ("TabletPadButton", |server| {
        let keys = Keys {
            modifiers: 0,
            keysym: Some(u32::from('a')),
        };
        let tablet = Tablet {
            buttons: [(1, keys)].into(),
            ..Tablet::default()
        };
        server.tablet(Some(&tablet));
        server.tablet_button(TABLET, 0, true);
        server.tablet_button(TABLET, 0, false);
    }),
];

#[derive(Clone, Copy)]
struct Ears {
    pointer: u32,
    keyboard: u32,
    relative: u32,
    swipe: u32,
    pinch: u32,
    hold: u32,
    pen: Option<u32>,
}

impl Ears {
    fn with_a_pen(server: &mut Server, hand: &mut Hand) -> Ears {
        tablet_comes(server);
        let mut pens = Pens::of(server, hand);
        hovers(server, NEAR);
        server.pen_left(TABLET);
        pens.heard(server, hand);
        Ears {
            pen: Some(pens.tools[0]),
            ..Ears::of(server, hand)
        }
    }

    fn of(server: &mut Server, hand: &mut Hand) -> Ears {
        let (pointer, keyboard) = (hand.pointer, hand.keyboard);
        let desk = &mut hand.app.easel.desk;
        desk.wire.socket.set_nonblocking(true).unwrap();
        let mice = desk.door(server, "zwp_relative_pointer_manager_v1", 1);
        let gestures = desk.door(server, "zwp_pointer_gestures_v1", 3);
        let [relative, swipe, pinch, hold] =
            [(mice, 1), (gestures, 0), (gestures, 1), (gestures, 3)].map(|(door, asks)| {
                let id = desk.wire.id();
                desk.wire.send(door, asks, &words(&[id, pointer]));
                id
            });
        hand.heard(server);
        Ears {
            pointer,
            keyboard,
            relative,
            swipe,
            pinch,
            hold,
            pen: None,
        }
    }

    fn wanted(&self, kind: &str) -> Vec<(u32, u32)> {
        let (moves, clicks) = ((self.pointer, MOTION), (self.pointer, BUTTON));
        match kind {
            "Keyboard" | "TabletPadButton" => vec![(self.keyboard, KEY)],
            "PointerMotion" => vec![(self.relative, 0), moves],
            "PointerMotionAbsolute" => vec![moves],
            "PointerButton" => vec![clicks],
            "PointerAxis" => vec![(self.pointer, AXIS)],
            "GestureSwipeBegin" => vec![(self.swipe, 0)],
            "GestureSwipeUpdate" => vec![(self.swipe, 1)],
            "GestureSwipeEnd" => vec![(self.swipe, 2)],
            "GesturePinchBegin" => vec![(self.pinch, 0)],
            "GesturePinchUpdate" => vec![(self.pinch, 1)],
            "GesturePinchEnd" => vec![(self.pinch, 2)],
            "GestureHoldBegin" => vec![(self.hold, 0)],
            "GestureHoldEnd" => vec![(self.hold, 1)],
            "TabletToolProximity" => vec![self.pen.map_or(moves, |pen| (pen, 6))],
            "TabletToolAxis" => vec![self.pen.map_or(moves, |pen| (pen, 11))],
            "TabletToolTip" => vec![self.pen.map_or(clicks, |pen| (pen, 8))],
            "TabletToolButton" => vec![self.pen.map_or(clicks, |pen| (pen, 17))],
            other => panic!("nobody said how an app hears {other}"),
        }
    }

    fn hears(&self, kind: &str, heard: &Heard) -> bool {
        self.wanted(kind).iter().all(|(object, code)| {
            heard
                .iter()
                .any(|(from, opcode, _)| (from, opcode) == (object, code))
        })
    }
}

fn heard_of_each(server: &mut Server, hands: &mut [(&mut Hand, Ears)]) -> Vec<Vec<String>> {
    server.pointer_to(MIDDLE.0, MIDDLE.1);
    for (hand, _) in hands.iter_mut() {
        hand.heard(server);
    }
    let mut all = vec![Vec::new(); hands.len()];
    for (kind, does) in KINDS {
        does(server);
        for ((hand, ears), all) in hands.iter_mut().zip(&mut all) {
            let heard = hand.heard(server);
            if ears.hears(kind, &heard) {
                all.push(kind.to_string());
            } else if !heard.is_empty() {
                all.push(format!("only a part of {kind}"));
            }
        }
    }
    all
}

fn every_kind() -> Vec<&'static str> {
    KINDS.iter().map(|(kind, _)| *kind).collect()
}

fn without_gestures() -> Vec<&'static str> {
    let mut kinds = every_kind();
    kinds.retain(|kind| !kind.starts_with("Gesture"));
    kinds
}

fn silent(server: &mut Server, hand: &mut Hand, when: &str) {
    assert!(server.locked(), "{when}");
    server.pointer_to(MIDDLE.0, MIDDLE.1);
    for (kind, does) in KINDS {
        does(server);
        let heard: Heard = hand.heard(server);
        assert!(heard.is_empty(), "{when}, {kind}: {heard:?}");
    }
}

fn stays_silent_through_a_lock(server: &mut Server, hand: &mut Hand, ears: Ears, name: &str) {
    assert_eq!(heard_of_each(server, &mut [(hand, ears)]), [every_kind()]);
    assert!(server.locks());
    hand.heard(server);
    silent(server, hand, "Bach locked by itself");
    let mut locker = Locker::new(server, name);
    let its_ears = Ears::of(server, &mut locker.hand);
    silent(server, hand, "a lock program asked for the lock");
    server.lock_shown();
    assert_eq!(locker.told(server), [LOCKED]);
    silent(server, hand, "the lock has no surface");
    locker.shows(server);
    let heard = heard_of_each(server, &mut [(hand, ears), (&mut locker.hand, its_ears)]);
    assert_eq!(heard, [vec![], without_gestures()]);
    drop(locker);
    hears_all(server);
    silent(server, hand, "the lock program is gone");
    let mut locker = Locker::new(server, &format!("{name}-again"));
    server.lock_shown();
    locker.shows(server);
    silent(server, hand, "another lock program has the lock");
    locker.unlocks(server);
    assert!(!server.locked());
    let heard = hand.heard(server);
    let entered = hand.keyboard_heard(&heard, FOCUSED);
    assert_eq!(entered.len(), 1, "{heard:?}");
    assert_eq!(entered[0][8..], words(&[0]), "a key is still held");
    assert_eq!(heard_of_each(server, &mut [(hand, ears)]), [every_kind()]);
}

#[test]
fn no_kind_of_input_reaches_a_window_while_the_session_is_locked() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "unheard-window");
    let ears = Ears::with_a_pen(&mut server, &mut app);
    app.shows(&mut server, 300, 200);
    stays_silent_through_a_lock(&mut server, &mut app, ears, "unheard-window-lock");
}

#[test]
fn no_kind_of_input_reaches_a_launcher_while_the_session_is_locked() {
    let mut server = locking();
    let mut shelf = Shelf::new(&mut server, "unheard-launcher");
    let ears = Ears::with_a_pen(&mut server, &mut shelf.hand);
    shelf.shows(&mut server, LAUNCHER);
    stays_silent_through_a_lock(&mut server, &mut shelf.hand, ears, "unheard-launcher-lock");
}

#[test]
fn every_kind_of_input_that_bach_takes_is_tried_against_the_lock() {
    let sources = [
        include_str!("../backend/tty.rs"),
        include_str!("../backend/window.rs"),
    ];
    let taken: BTreeSet<&str> = sources
        .iter()
        .flat_map(|source| source.split("InputEvent::").skip(1))
        .map(|rest| {
            let end = rest.find(|letter: char| !letter.is_ascii_alphanumeric());
            &rest[..end.unwrap()]
        })
        .collect();
    let tried: BTreeSet<&str> = every_kind().into_iter().chain(FOR_NO_APP).collect();
    assert_eq!(taken, tried);
}

#[test]
fn the_seat_has_a_pointer_and_a_keyboard_and_nothing_that_the_lock_does_not_hold() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "unheard-seat");
    let heard = app.heard(&mut server);
    let told: Vec<&Vec<u8>> = heard
        .iter()
        .filter(|(from, code, _)| *from == app.seat && *code == CAPABILITIES)
        .map(|(_, _, body)| body)
        .collect();
    assert_eq!(told, [&words(&[POINTER_AND_KEYBOARD])]);
}

use std::os::fd::AsFd;

use bach_model::{DeviceId, Glance, PlaceId, Point, Size, Spot, Turn};
use smithay::backend::input::{Axis, InputTime};
use smithay::input::pointer::AxisFrame;

use super::activations;
use super::dmas::{Unready, offer, picture_of};
use super::drawing::on_software;
use super::hands::{BUTTON, Hand, Heard, LEFT, MOUSE, RIGHT};
use super::lifecycle::server;
use super::lock::{LockedBy, OWED};
use super::outputs::Lit;
use super::paneled::{numbers, taken_in};
use super::seat::LOCK_BUTTONS;
use super::toplevels::{App, events, name};
use super::wire::{Wire, bind, desk_over, globals, hears_all, word, words};
use super::*;

const PAD: DeviceId = DeviceId(5);
pub(super) const LOCKED: u32 = 0;
pub(super) const FINISHED: u32 = 1;
const ENTER: u32 = 1;
const LEAVE: u32 = 2;
const POINTER_CAME: u32 = 0;
const POINTER_LEFT: u32 = 1;
pub(super) const KEY: u32 = 3;
const HELD_WITH: u32 = 4;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

pub(super) fn spot() -> Spot {
    Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: WIDTH,
            height: HEIGHT,
        },
    }
}

pub(super) fn lit() -> Lit {
    Lit {
        place: 1,
        port: String::from("DP-1"),
        called: String::from("DEL-U2720Q-1"),
        millimetres: (600, 340),
        width: 1280,
        height: 720,
        refresh: 60_000,
        at: Point { x: 0, y: 0 },
        size: Size {
            width: WIDTH,
            height: HEIGHT,
        },
        scale: 120,
        turn: Turn::Upright,
        flipped: false,
    }
}

pub(super) fn locking() -> Server {
    let mut server = server();
    server.offers_lock();
    server.screens_and_outputs(Some(&[spot()]), Some(&[lit()]));
    server
}

pub(super) struct Locker {
    pub(super) hand: Hand,
    pub(super) lock: u32,
    pub(super) output: u32,
    pub(super) outputs: Vec<u32>,
    early: Vec<u32>,
}

impl Locker {
    pub(super) fn new(server: &mut Server, name: &str) -> Locker {
        let hand = Hand::new(server, name);
        Locker::of(server, hand)
    }

    pub(super) fn over(server: &mut Server, stream: UnixStream, what: &str) -> Locker {
        let desk = desk_over(server, Wire::over(stream));
        let hand = Hand::of(server, App::on(desk, &name(what)));
        Locker::of(server, hand)
    }

    pub(super) fn of(server: &mut Server, mut hand: Hand) -> Locker {
        let wire = &mut hand.app.easel.desk.wire;
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let found = globals(&wire.read(server), registry);
        let named = |wanted: &str| {
            found
                .iter()
                .find(|(_, interface)| interface == wanted)
                .map(|(name, _)| *name)
                .unwrap()
        };
        let manager_name = named("ext_session_lock_manager_v1");
        let manager = wire.id();
        wire.send(
            registry,
            0,
            &bind(manager_name, "ext_session_lock_manager_v1", 1, manager),
        );
        let outputs: Vec<u32> = found
            .iter()
            .filter(|(_, interface)| interface == "wl_output")
            .map(|(name, _)| {
                let output = wire.id();
                wire.send(registry, 0, &bind(*name, "wl_output", 4, output));
                output
            })
            .collect();
        let lock = wire.id();
        wire.send(manager, 1, &words(&[lock]));
        let mut locker = Locker {
            hand,
            lock,
            output: outputs[0],
            outputs,
            early: Vec::new(),
        };
        locker.early = locker.told(server);
        locker
    }

    pub(super) fn told(&mut self, server: &mut Server) -> Vec<u32> {
        let lock = self.lock;
        let mut told = std::mem::take(&mut self.early);
        told.extend(
            self.hand
                .heard(server)
                .into_iter()
                .filter(|(from, _, _)| *from == lock)
                .map(|(_, opcode, _)| opcode),
        );
        told
    }

    pub(super) fn shows(&mut self, server: &mut Server) -> (u32, Heard) {
        let output = self.output;
        self.shows_on(server, output)
    }

    pub(super) fn asks_for_a_face(&mut self, output: u32) -> (u32, u32) {
        let surface = self.hand.app.easel.surface();
        let wire = &mut self.hand.app.easel.desk.wire;
        let face = wire.id();
        wire.send(self.lock, 1, &words(&[face, surface, output]));
        (face, surface)
    }

    pub(super) fn face(&mut self, server: &mut Server, output: u32) -> (u32, u32, Vec<u32>) {
        let (face, surface) = self.asks_for_a_face(output);
        let heard = events(&self.hand.app.easel.desk.wire.read(server));
        (face, surface, configured(&heard, face))
    }

    pub(super) fn shows_on(&mut self, server: &mut Server, output: u32) -> (u32, Heard) {
        let (face, surface, serials) = self.face(server, output);
        let wire = &mut self.hand.app.easel.desk.wire;
        wire.send(face, 1, &words(&[serials[0]]));
        let heard = self.draws_again(server, surface);
        (surface, heard)
    }

    pub(super) fn answers(&mut self, face: u32, serial: u32) {
        let wire = &mut self.hand.app.easel.desk.wire;
        wire.send(face, 1, &words(&[serial]));
    }

    pub(super) fn comes_up(&mut self, server: &mut Server) -> Heard {
        let (face, surface) = self.asks_for_a_face(self.output);
        let mut heard = self.hand.heard(server);
        let serial = configured(&heard, face)[0];
        let wire = &mut self.hand.app.easel.desk.wire;
        wire.send(face, 1, &words(&[serial]));
        heard.extend(self.draws_again(server, surface));
        heard
    }

    pub(super) fn draws_again(&mut self, server: &mut Server, surface: u32) -> Heard {
        let picture = self.hand.app.picture(WIDTH, HEIGHT);
        self.hand.app.easel.gives(surface, picture);
        self.hand.heard(server)
    }

    pub(super) fn unlocks(&mut self, server: &mut Server) {
        self.asks_to_open();
        self.hand.heard(server);
    }

    pub(super) fn asks_to_open(&mut self) {
        let lock = self.lock;
        self.hand.app.easel.desk.wire.send(lock, 2, &[]);
    }

    pub(super) fn gives_the_lock_back(&mut self) {
        let lock = self.lock;
        self.hand.app.easel.desk.wire.send(lock, 0, &[]);
    }
}

fn configured(heard: &Heard, face: u32) -> Vec<u32> {
    heard
        .iter()
        .filter(|(from, opcode, _)| *from == face && *opcode == 0)
        .map(|(_, _, body)| {
            assert_eq!((word(body, 4), word(body, 8)), (WIDTH, HEIGHT));
            word(body, 0)
        })
        .collect()
}

pub(super) fn keys_heard(hand: &mut Hand, server: &mut Server) -> usize {
    server.key(30, true);
    server.key(30, false);
    let heard = hand.heard(server);
    hand.keyboard_heard(&heard, KEY).len()
}

#[test]
fn a_lock_hides_the_windows_and_takes_the_keys_until_it_is_unlocked() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-app");
    app.shows(&mut server, 300, 200);
    assert_eq!(keys_heard(&mut app, &mut server), 2);
    assert!(!server.shown_on(spot()).is_empty());
    let mut locker = Locker::new(&mut server, "lock-locker");
    assert!(locker.told(&mut server).is_empty());
    assert!(server.locked() && server.lock_waits());
    assert!(server.shown_on(spot()).is_empty());
    assert_eq!(keys_heard(&mut app, &mut server), 0);
    server.lock_shown();
    assert_eq!(locker.told(&mut server), [LOCKED]);
    let (face, heard) = locker.shows(&mut server);
    let entered = locker.hand.keyboard_heard(&heard, ENTER);
    assert!(
        entered.iter().any(|body| word(body, 4) == face),
        "{heard:?}"
    );
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
    assert_eq!(keys_heard(&mut app, &mut server), 0);
    assert_eq!(server.shown_on(spot()).len(), 1);
    locker.unlocks(&mut server);
    assert!(!server.locked());
    app.heard(&mut server);
    assert_eq!(keys_heard(&mut app, &mut server), 2);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 0);
}

#[test]
fn bach_locks_by_itself_and_a_lock_program_takes_the_same_lock_over() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "own-lock-app");
    app.shows(&mut server, 300, 200);
    assert_eq!(server.locked_by(), None);
    assert!(server.locks());
    assert_eq!(server.locked_by(), Some(LockedBy::Bach));
    assert!(server.lock_waits() && !server.lock_is_shown());
    assert!(server.shown_on(spot()).is_empty());
    assert_eq!(keys_heard(&mut app, &mut server), 0);
    let number = server.lock_now();
    server.lock_shown();
    assert!(!server.lock_waits() && server.lock_is_shown());
    let first = server.lock_shown_since();
    assert!(!server.locks());
    assert_eq!(server.lock_now(), number);
    let mut locker = Locker::new(&mut server, "own-lock-locker");
    assert_eq!(server.locked_by(), Some(LockedBy::Program));
    assert_eq!(server.lock_now(), number);
    assert!(server.lock_waits() && server.lock_is_shown());
    assert!(locker.told(&mut server).is_empty());
    std::thread::sleep(Duration::from_millis(2));
    server.lock_shown();
    assert_eq!(server.lock_shown_since(), first);
    assert_eq!(locker.told(&mut server), [LOCKED]);
    locker.shows(&mut server);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
    locker.unlocks(&mut server);
    assert_eq!(server.lock_shown_since(), None);
    assert_eq!(server.locked_by(), None);
    assert!(!server.lock_waits() && !server.lock_is_shown());
    app.heard(&mut server);
    assert_eq!(keys_heard(&mut app, &mut server), 2);
    assert!(server.locks());
    assert!(server.lock_waits() && !server.lock_is_shown());
    assert_ne!(server.lock_now(), number);
    server.lock_shown();
    assert!(server.lock_shown_since() > first);
}

#[test]
fn who_follows_the_lock_hears_of_it_with_the_request_and_not_a_moment_later() {
    let mut server = locking();
    let follows = server.lock_followed();
    let same = |server: &Server| {
        assert_eq!(follows.number(), server.lock_now());
        follows.number()
    };
    assert_eq!(same(&server), None);
    let mut locker = Locker::new(&mut server, "lock-followed");
    assert_eq!(same(&server), Some(1));
    server.lock_shown();
    locker.shows(&mut server);
    assert_eq!(same(&server), Some(1));
    locker.unlocks(&mut server);
    assert_eq!(same(&server), None);
    assert!(server.locks());
    assert_eq!(same(&server), Some(2));
    let locker = Locker::new(&mut server, "lock-follower");
    assert_eq!(same(&server), Some(2));
    drop(locker);
    hears_all(&mut server);
    assert_eq!(same(&server), Some(2));
}

#[test]
fn a_lock_program_that_comes_before_bach_s_own_lock_is_shown_waits_for_it() {
    let mut server = locking();
    assert!(server.locks());
    let mut locker = Locker::new(&mut server, "own-lock-early");
    assert!(server.lock_waits() && !server.lock_is_shown());
    assert!(locker.told(&mut server).is_empty());
    server.lock_shown();
    assert!(!server.lock_waits() && server.lock_is_shown());
    assert_eq!(locker.told(&mut server), [LOCKED]);
    drop(locker);
    server.dispatch().unwrap();
    server.dispatch().unwrap();
    assert_eq!(server.locked_by(), Some(LockedBy::Left));
    assert!(!server.locks());
    assert!(!server.lock_waits() && server.lock_is_shown());
}

#[test]
fn a_button_held_when_bach_locks_by_itself_is_let_go_for_the_window() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "own-lock-held");
    app.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut app, &mut server), [(LEFT, 1)]);
    assert!(server.locks());
    assert_eq!(buttons_heard(&mut app, &mut server), [(LEFT, 0)]);
    server.button(MOUSE, LEFT, false);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut app, &mut server), []);
    assert_eq!(server.hands.input().held(), 0);
}

#[test]
fn bach_keeps_none_of_its_own_keys_while_locked() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-bound-app");
    app.shows(&mut server, 300, 200);
    let mut locker = Locker::new(&mut server, "lock-bound");
    server.lock_shown();
    locker.shows(&mut server);
    locker.hand.heard(&mut server);
    server.key(125, true);
    server.key(15, true);
    server.key(15, false);
    server.key(125, false);
    let heard = locker.hand.heard(&mut server);
    assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 4);
}

#[test]
fn a_key_that_goes_down_while_nothing_of_the_lock_is_drawn_is_heard_by_nobody_nor_is_its_release() {
    use super::managers::Wm;
    for managed in [false, true] {
        let mut server = locking();
        let _wm = managed.then(|| Wm::binds(&mut server));
        let mut locker = Locker::new(&mut server, "lock-blind");
        server.lock_shown();
        locker.told(&mut server);
        server.key(28, true);
        server.key(42, true);
        let (_, heard) = locker.shows(&mut server);
        let entered = locker.hand.keyboard_heard(&heard, ENTER);
        assert!(!entered.is_empty());
        assert!(entered.iter().all(|body| word(body, 8) == 0), "{heard:?}");
        let held = locker.hand.keyboard_heard(&heard, HELD_WITH);
        assert_eq!(held.last().map(|body| word(body, 4)), Some(1));
        server.key(28, false);
        server.key(42, false);
        let heard = locker.hand.heard(&mut server);
        assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 0);
        let held = locker.hand.keyboard_heard(&heard, HELD_WITH);
        assert_eq!(held.last().map(|body| word(body, 4)), Some(0));
        assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
        server.key(28, true);
        server.key(28, false);
        let heard = locker.hand.heard(&mut server);
        assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 2);
    }
}

fn told_of_modifiers(hand: &Hand, heard: &Heard) -> Option<[u32; 4]> {
    let told = hand.keyboard_heard(heard, HELD_WITH);
    told.last()
        .map(|body| [4, 8, 12, 16].map(|at| word(body, at)))
}

#[test]
fn the_lock_knows_which_modifiers_are_held_whatever_went_down_before_it_had_the_keyboard() {
    let caps_lock = 58;
    for code in [29, 42, 54, 56, 97, 100, 125, caps_lock] {
        for before in 0..2 {
            let mut server = locking();
            server.keyboard(Some(&super::lockers::keyed("us", Some(""))));
            let mut locker = Locker::new(&mut server, "lock-modifiers");
            server.lock_shown();
            locker.told(&mut server);
            for _ in 0..before {
                server.key(code, true);
                server.key(code, false);
            }
            server.key(code, true);
            let (_, mut heard) = locker.shows(&mut server);
            for down in [true, false] {
                if !down {
                    server.key(code, false);
                    heard = locker.hand.heard(&mut server);
                }
                let stand = server.modifiers().serialized;
                let stand = [
                    stand.depressed,
                    stand.latched,
                    stand.locked,
                    stand.layout_effective,
                ];
                assert_eq!(stand[0] > 0, down, "{code} {before}");
                let told = told_of_modifiers(&locker.hand, &heard);
                assert_eq!(told, Some(stand), "{code} {before} {down}");
            }
        }
    }
}

#[test]
fn while_locked_the_emergency_key_and_the_restart_key_go_to_the_lock() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-life");
    server.lock_shown();
    locker.shows(&mut server);
    locker.hand.heard(&mut server);
    for last in [28, 19] {
        for code in [29, 56, 42, last] {
            server.key(code, true);
        }
        for code in [last, 42, 56, 29] {
            server.key(code, false);
        }
        let heard = locker.hand.heard(&mut server);
        assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 8);
        assert!(server.manager_life().is_empty());
    }
}

#[test]
fn a_lock_whose_program_goes_away_stays_until_another_lock_program_takes_over() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-left-app");
    app.shows(&mut server, 300, 200);
    let mut locker = Locker::new(&mut server, "lock-left");
    server.lock_shown();
    locker.shows(&mut server);
    drop(locker);
    server.dispatch().unwrap();
    server.dispatch().unwrap();
    assert!(server.locked());
    assert!(
        server
            .said()
            .iter()
            .any(|line| line.contains("lock program went away"))
    );
    assert!(server.shown_on(spot()).is_empty());
    assert_eq!(keys_heard(&mut app, &mut server), 0);
    let mut next = Locker::new(&mut server, "lock-next");
    assert!(server.lock_waits());
    server.lock_shown();
    assert_eq!(next.told(&mut server), [LOCKED]);
    next.shows(&mut server);
    next.unlocks(&mut server);
    assert!(!server.locked());
    app.heard(&mut server);
    assert_eq!(keys_heard(&mut app, &mut server), 2);
}

#[test]
fn a_second_lock_while_locked_is_finished_at_once() {
    let mut server = locking();
    let mut first = Locker::new(&mut server, "lock-first");
    server.lock_shown();
    assert_eq!(first.told(&mut server), [LOCKED]);
    let mut second = Locker::new(&mut server, "lock-second");
    assert_eq!(second.told(&mut server), [FINISHED]);
    assert!(server.locked() && !server.lock_waits());
    first.unlocks(&mut server);
    assert!(!server.locked());
}

#[test]
fn a_lock_surface_is_told_the_new_size_of_its_screen() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-resized");
    server.lock_shown();
    locker.shows(&mut server);
    let wider = Spot {
        size: Size {
            width: 1920,
            height: 1080,
        },
        ..spot()
    };
    let mut bigger = lit();
    bigger.size = wider.size;
    bigger.width = 1920;
    bigger.height = 1080;
    server.screens_and_outputs(Some(&[wider]), Some(&[bigger]));
    server.dispatch().unwrap();
    let heard = locker.hand.heard(&mut server);
    let sizes: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(_, opcode, body)| *opcode == 0 && body.len() == 12)
        .map(|(_, _, body)| (word(body, 4), word(body, 8)))
        .collect();
    assert!(sizes.contains(&(1920, 1080)), "{heard:?}");
}

fn buttons_heard(hand: &mut Hand, server: &mut Server) -> Vec<(u32, u32)> {
    let heard = hand.heard(server);
    hand.pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect()
}

#[test]
fn a_click_on_the_lock_reaches_it_while_no_window_is_on_the_desktop() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-click");
    server.lock_shown();
    locker.shows(&mut server);
    server.pointer_to(640.0, 360.0);
    locker.hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert_eq!(
        buttons_heard(&mut locker.hand, &mut server),
        [(LEFT, 1), (LEFT, 0)]
    );
    server.button(MOUSE, LEFT, true);
    server.button(DeviceId(2), LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
    server.button(DeviceId(2), LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 0)]);
}

#[test]
fn a_press_beside_every_lock_surface_reaches_nobody_and_so_does_its_release() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-beside");
    server.lock_shown();
    let (face, surface, serials) = locker.face(&mut server, locker.output);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    let wire = &mut locker.hand.app.easel.desk.wire;
    wire.send(face, 1, &words(&[serials[0]]));
    let picture = locker.hand.app.picture(WIDTH, HEIGHT);
    locker.hand.app.easel.gives(surface, picture);
    server.pointer_to(650.0, 360.0);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
}

#[test]
fn a_button_held_when_the_lock_starts_is_let_go_for_the_window_and_its_late_release_reaches_nobody()
{
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-held-app");
    app.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut app, &mut server), [(LEFT, 1)]);
    let mut locker = Locker::new(&mut server, "lock-held");
    assert_eq!(buttons_heard(&mut app, &mut server), [(LEFT, 0)]);
    server.lock_shown();
    locker.shows(&mut server);
    locker.hand.heard(&mut server);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
    assert_eq!(buttons_heard(&mut app, &mut server), []);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert_eq!(
        buttons_heard(&mut locker.hand, &mut server),
        [(LEFT, 1), (LEFT, 0)]
    );
    assert_eq!(server.hands.input().held(), 0);
}

#[test]
fn a_button_held_on_the_lock_is_let_go_for_it_when_its_mouse_goes_or_the_lock_ends() {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-let-go-app");
    app.shows(&mut server, 300, 200);
    let mut locker = Locker::new(&mut server, "lock-let-go");
    server.lock_shown();
    locker.shows(&mut server);
    server.pointer_to(640.0, 360.0);
    locker.hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    server.button(DeviceId(2), LEFT, true);
    server.button(MOUSE, RIGHT, true);
    assert_eq!(
        buttons_heard(&mut locker.hand, &mut server),
        [(LEFT, 1), (RIGHT, 1)]
    );
    server.device_gone(MOUSE);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(RIGHT, 0)]);
    let lock = locker.lock;
    locker.hand.app.easel.desk.wire.send(lock, 2, &[]);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 0)]);
    assert!(!server.locked());
    server.button(DeviceId(2), LEFT, false);
    assert_eq!(buttons_heard(&mut app, &mut server), []);
    assert_eq!(server.hands.input().held(), 0);
}

pub(super) fn locking_two() -> (Server, Spot, Lit) {
    let right = Spot {
        place: PlaceId(2),
        at: Point {
            x: i32::try_from(WIDTH).unwrap(),
            y: 0,
        },
        ..spot()
    };
    let mut second = lit();
    second.place = 2;
    second.port = String::from("DP-2");
    second.called = String::from("DEL-U2720Q-2");
    second.at = right.at;
    let mut server = server();
    server.offers_lock();
    server.screens_and_outputs(Some(&[spot(), right]), Some(&[lit(), second.clone()]));
    (server, right, second)
}

#[test]
fn the_keyboard_goes_to_no_lock_surface_whose_screen_went_away() {
    let (mut server, right, second) = locking_two();
    let mut locker = Locker::new(&mut server, "lock-two");
    server.lock_shown();
    assert_eq!(locker.outputs.len(), 2);
    let (left_output, right_output) = (locker.outputs[0], locker.outputs[1]);
    locker.shows_on(&mut server, left_output);
    locker.face(&mut server, right_output);
    server.pointer_to(10.0, 10.0);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
    server.screens_and_outputs(Some(&[right]), Some(&[second]));
    server.dispatch().unwrap();
    locker.hand.heard(&mut server);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 0);
}

#[test]
fn two_locked_screens_that_take_turns_upload_each_ones_lock_once() {
    let (mut server, right, _) = locking_two();
    let mut locker = Locker::new(&mut server, "lock-in-turns");
    server.lock_shown();
    let (left_output, right_output) = (locker.outputs[0], locker.outputs[1]);
    locker.shows_on(&mut server, left_output);
    locker.shows_on(&mut server, right_output);
    assert_eq!(server.shown_on(spot()).len(), 1);
    assert_eq!(server.shown_on(right).len(), 1);
    let mut gpu = on_software();
    let mut textures = Textures::default();
    taken_in(&mut gpu, &server, spot(), &mut textures);
    let both = taken_in(&mut gpu, &server, right, &mut textures);
    assert_eq!(both.len(), 2);
    for on in [spot(), right, spot()] {
        let now = taken_in(&mut gpu, &server, on, &mut textures);
        assert_eq!(numbers(&now), numbers(&both));
    }
}

#[test]
fn answering_the_first_of_eight_configures_lets_just_one_more_be_sent() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-owed");
    server.lock_shown();
    let (face, _, first) = locker.face(&mut server, locker.output);
    assert_eq!(first.len(), 1);
    let resize = |server: &mut Server, width: u32| {
        let wider = Spot {
            size: Size {
                width,
                height: HEIGHT,
            },
            ..spot()
        };
        let mut bigger = lit();
        bigger.size = wider.size;
        bigger.width = i32::try_from(width).unwrap();
        server.screens_and_outputs(Some(&[wider]), Some(&[bigger]));
        server.dispatch().unwrap();
    };
    let sent = |locker: &mut Locker, server: &mut Server| {
        locker
            .hand
            .heard(server)
            .iter()
            .filter(|(from, opcode, _)| *from == face && *opcode == 0)
            .count()
    };
    for step in 1..=9 {
        resize(&mut server, WIDTH + step);
    }
    assert_eq!(sent(&mut locker, &mut server), OWED - 1);
    locker
        .hand
        .app
        .easel
        .desk
        .wire
        .send(face, 1, &words(&[first[0]]));
    server.dispatch().unwrap();
    resize(&mut server, WIDTH + 20);
    resize(&mut server, WIDTH + 21);
    assert_eq!(sent(&mut locker, &mut server), 1);
}

#[test]
fn the_lock_holds_at_most_so_many_buttons_and_one_more_is_heard_by_nobody() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-many");
    server.lock_shown();
    locker.shows(&mut server);
    server.pointer_to(640.0, 360.0);
    locker.hand.heard(&mut server);
    let most = u32::try_from(LOCK_BUTTONS).unwrap();
    for button in 0..=most {
        server.button(MOUSE, LEFT + button, true);
    }
    assert_eq!(
        buttons_heard(&mut locker.hand, &mut server).len(),
        LOCK_BUTTONS
    );
    server.button(MOUSE, LEFT + most, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 0)]);
}

#[test]
fn a_lock_surface_that_is_taken_back_is_no_longer_shown_and_another_can_take_its_place() {
    for answered in [false, true] {
        let mut server = locking();
        let mut locker = Locker::new(&mut server, "lock-takes-back");
        server.lock_shown();
        let output = locker.output;
        let (face, surface, serials) = locker.face(&mut server, output);
        if answered {
            locker.answers(face, serials[0]);
            locker.draws_again(&mut server, surface);
            assert_eq!(server.shown_on(spot()).len(), 1);
            assert_eq!(server.glance(), Glance::Login);
        }
        locker.hand.app.easel.destroy(face);
        let heard = locker.hand.heard(&mut server);
        let left = locker.hand.keyboard_heard(&heard, LEAVE);
        assert_eq!(left.len(), usize::from(answered), "{heard:?}");
        for _ in 0..2 {
            assert!(server.shown_on(spot()).is_empty());
            assert_eq!(server.glance(), Glance::Nothing);
            assert_eq!(keys_heard(&mut locker.hand, &mut server), 0);
            locker.draws_again(&mut server, surface);
        }
        let (next, _) = locker.shows(&mut server);
        let shown = server.shown_on(spot());
        assert_eq!(shown.len(), 1);
        assert!(!server.shows_more_than_the_lock(&shown));
        assert_eq!(server.faces_on().len(), 1);
        let drawn = shown[0].counted_surface().unwrap();
        assert_eq!(drawn.id().protocol_id(), next);
        assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
    }
}

#[test]
fn a_lock_surface_taken_back_while_its_screen_was_dark_is_not_there_when_it_is_lit() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-takes-back-dark");
    server.lock_shown();
    server.screens_and_outputs(Some(&[]), Some(&[]));
    locker.hand.heard(&mut server);
    let (face, surface) = locker.asks_for_a_face(locker.output);
    locker.hand.heard(&mut server);
    assert_eq!(server.lock_faces(), 1);
    locker.hand.app.easel.destroy(face);
    locker.draws_again(&mut server, surface);
    assert_eq!(server.lock_faces(), 0);
    assert!(server.locked());
}

#[test]
fn the_same_surface_can_be_a_lock_surface_again_once_the_first_is_taken_back() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-again");
    server.lock_shown();
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    locker.answers(face, serials[0]);
    locker.draws_again(&mut server, surface);
    locker.hand.app.easel.destroy(face);
    let wire = &mut locker.hand.app.easel.desk.wire;
    let next = wire.id();
    wire.send(locker.lock, 1, &words(&[next, surface, output]));
    let heard = locker.hand.heard(&mut server);
    assert!(server.shown_on(spot()).is_empty());
    let serials = configured(&heard, next);
    assert_eq!(serials.len(), 1);
    locker.answers(next, serials[0]);
    locker.draws_again(&mut server, surface);
    assert_eq!(server.shown_on(spot()).len(), 1);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
}

fn child_of(hand: &mut Hand, surface: u32, at: [u32; 2], (width, height): (u32, u32)) -> u32 {
    let easel = &mut hand.app.easel;
    let tree = easel.desk.wire.id();
    let names = easel.desk.names;
    let registry = easel.desk.registry;
    let door = bind(names.2, "wl_subcompositor", 1, tree);
    easel.desk.wire.send(registry, 0, &door);
    let child = easel.surface();
    let role = easel.desk.wire.id();
    easel
        .desk
        .wire
        .send(tree, 1, &words(&[role, child, surface]));
    easel.desk.wire.send(role, 1, &words(&at));
    let picture = hand.app.picture(width, height);
    hand.app.easel.gives(child, picture);
    child
}

fn refused_as_drawn(heard: &Heard, lock: u32) -> bool {
    let already_constructed = 4;
    heard.iter().any(|(from, opcode, body)| {
        (*from, *opcode) == (1, 0) && (word(body, 0), word(body, 4)) == (lock, already_constructed)
    })
}

fn pointer_events(hand: &mut Hand, server: &mut Server) -> Vec<u32> {
    let heard = hand.heard(server);
    let pointer = hand.pointer;
    let heard = heard.into_iter().filter(|(from, _, _)| *from == pointer);
    heard.map(|(_, opcode, _)| opcode).collect()
}

#[test]
fn a_button_held_on_a_lock_surface_that_is_taken_back_is_let_go_there_and_nowhere_else() {
    for on_a_child in [false, true] {
        let mut server = locking();
        let mut locker = Locker::new(&mut server, "lock-held-back");
        server.lock_shown();
        let output = locker.output;
        let (face, surface, serials) = locker.face(&mut server, output);
        locker.answers(face, serials[0]);
        if on_a_child {
            child_of(&mut locker.hand, surface, [0, 0], (WIDTH, HEIGHT));
        }
        locker.draws_again(&mut server, surface);
        server.pointer_to(640.0, 360.0);
        locker.hand.heard(&mut server);
        server.button(MOUSE, LEFT, true);
        assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
        locker.hand.app.easel.destroy(face);
        let heard = locker.hand.heard(&mut server);
        let released = locker.hand.pointer_heard(&heard, BUTTON);
        assert_eq!(released.len(), 1, "{heard:?}");
        assert_eq!(word(&released[0], 12), 0);
        assert_eq!(locker.hand.pointer_heard(&heard, POINTER_LEFT).len(), 1);
        server.pointer_to(643.0, 363.0);
        server.scroll(AxisFrame::new(InputTime::now()).value(Axis::Vertical, 10.0));
        assert!(pointer_events(&mut locker.hand, &mut server).is_empty());
        locker.shows(&mut server);
        server.pointer_to(646.0, 366.0);
        server.button(MOUSE, LEFT, false);
        assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
        server.button(MOUSE, LEFT, true);
        server.button(MOUSE, LEFT, false);
        assert_eq!(
            buttons_heard(&mut locker.hand, &mut server),
            [(LEFT, 1), (LEFT, 0)]
        );
    }
}

#[test]
fn a_button_held_on_a_surface_that_is_at_once_a_lock_surface_again_is_let_go() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-held-again");
    server.lock_shown();
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    locker.answers(face, serials[0]);
    locker.draws_again(&mut server, surface);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
    locker.hand.app.easel.destroy(face);
    let wire = &mut locker.hand.app.easel.desk.wire;
    let next = wire.id();
    wire.send(locker.lock, 1, &words(&[next, surface, output]));
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 0)]);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
}

#[test]
fn a_button_held_on_a_child_of_a_lock_surface_that_goes_is_let_go_for_the_next_click() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-held-child");
    server.lock_shown();
    let (surface, _) = locker.shows(&mut server);
    let child = child_of(&mut locker.hand, surface, [0, 0], (WIDTH, HEIGHT));
    locker.hand.app.easel.commit(surface);
    server.pointer_to(640.0, 360.0);
    locker.hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
    locker.hand.app.easel.destroy(child);
    server.pointer_to(643.0, 363.0);
    let heard = locker.hand.heard(&mut server);
    let entered = locker.hand.pointer_heard(&heard, POINTER_CAME);
    assert_eq!(entered.len(), 1, "{heard:?}");
    assert_eq!(word(&entered[0], 4), surface);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
}

#[test]
fn a_button_held_on_one_lock_surface_stays_down_while_another_screens_is_taken_back() {
    let (mut server, _, _) = locking_two();
    let mut locker = Locker::new(&mut server, "lock-held-beside");
    server.lock_shown();
    let (left_output, right_output) = (locker.outputs[0], locker.outputs[1]);
    locker.shows_on(&mut server, left_output);
    let (gone, _, _) = locker.face(&mut server, right_output);
    server.pointer_to(10.0, 10.0);
    server.button(MOUSE, LEFT, true);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 1)]);
    locker.hand.app.easel.destroy(gone);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), []);
    server.button(MOUSE, LEFT, false);
    assert_eq!(buttons_heard(&mut locker.hand, &mut server), [(LEFT, 0)]);
}

#[test]
fn a_surface_whose_first_picture_is_still_drawn_by_the_card_cannot_become_a_lock_surface() {
    let mut server = locking();
    server.takes_card_pictures(offer()).unwrap();
    let mut locker = Locker::new(&mut server, "lock-drawn-soon");
    server.lock_shown();
    let desk = &mut locker.hand.app.easel.desk;
    let door = desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
    let mut drawing = Unready::new();
    let surface = locker.hand.app.easel.surface();
    let slow = picture_of([1, 1], &mut locker.hand.app, door, drawing.file.as_fd());
    locker.hand.app.easel.gives(surface, slow);
    let heard = locker.hand.heard(&mut server);
    assert!(!refused_as_drawn(&heard, locker.lock), "{heard:?}");
    assert_eq!(server.waits.now(), 1);
    let wire = &mut locker.hand.app.easel.desk.wire;
    let face = wire.id();
    wire.send(locker.lock, 1, &words(&[face, surface, locker.output]));
    let heard = locker.hand.heard(&mut server);
    assert!(refused_as_drawn(&heard, locker.lock), "{heard:?}");
    drawing.finish();
    server.tick();
    assert!(server.shown_on(spot()).is_empty());
}

#[test]
fn a_picture_that_a_taken_back_lock_surface_still_waits_for_does_not_bar_the_surface() {
    let mut server = locking();
    server.takes_card_pictures(offer()).unwrap();
    let mut locker = Locker::new(&mut server, "lock-again-soon");
    server.lock_shown();
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    locker.answers(face, serials[0]);
    let desk = &mut locker.hand.app.easel.desk;
    let door = desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
    let mut drawing = Unready::new();
    let size = [WIDTH, HEIGHT];
    let slow = picture_of(size, &mut locker.hand.app, door, drawing.file.as_fd());
    locker.hand.app.easel.gives(surface, slow);
    locker.hand.heard(&mut server);
    assert_eq!(server.waits.now(), 1);
    locker.hand.app.easel.destroy(face);
    let wire = &mut locker.hand.app.easel.desk.wire;
    let next = wire.id();
    wire.send(locker.lock, 1, &words(&[next, surface, output]));
    let heard = locker.hand.heard(&mut server);
    assert_eq!(configured(&heard, next).len(), 1);
    drawing.finish();
    server.tick();
    locker.hand.heard(&mut server);
    assert_eq!(server.waits.now(), 0);
    assert!(server.shown_on(spot()).is_empty());
    assert_eq!(server.lock_faces(), 1);
}

#[test]
fn a_surface_that_shows_a_picture_already_cannot_become_a_lock_surface() {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "lock-drawn-before");
    server.lock_shown();
    let surface = locker.hand.app.easel.surface();
    locker.draws_again(&mut server, surface);
    let wire = &mut locker.hand.app.easel.desk.wire;
    let face = wire.id();
    wire.send(locker.lock, 1, &words(&[face, surface, locker.output]));
    let heard = locker.hand.heard(&mut server);
    assert!(refused_as_drawn(&heard, locker.lock), "{heard:?}");
    server.dispatch().unwrap();
    assert!(server.shown_on(spot()).is_empty());
    assert_eq!(server.locked_by(), Some(LockedBy::Left));
}

#[test]
fn a_lock_surface_that_is_taken_back_leaves_those_of_the_other_screens_alone() {
    for drawn in [false, true] {
        let (mut server, right, second) = locking_two();
        let mut locker = Locker::new(&mut server, "lock-takes-one-back");
        server.lock_shown();
        let (left_output, right_output) = (locker.outputs[0], locker.outputs[1]);
        let (face, surface, serials) = locker.face(&mut server, right_output);
        if drawn {
            locker.answers(face, serials[0]);
            locker.draws_again(&mut server, surface);
        }
        let (gone, _, _) = locker.face(&mut server, left_output);
        locker.hand.app.easel.destroy(gone);
        locker.hand.heard(&mut server);
        assert_eq!(server.lock_faces(), 1);
        if !drawn {
            locker.answers(face, serials[0]);
            locker.draws_again(&mut server, surface);
        }
        assert!(server.shown_on(spot()).is_empty());
        assert_eq!(server.shown_on(right).len(), 1);
        let mut wider = right;
        wider.size.width = 1000;
        let mut second = second;
        second.size.width = 1000;
        server.screens_and_outputs(Some(&[spot(), wider]), Some(&[lit(), second]));
        let heard = locker.hand.heard(&mut server);
        let told: Vec<u32> = heard
            .iter()
            .filter(|(from, opcode, _)| (*from, *opcode) == (face, 0))
            .map(|(_, _, body)| word(body, 4))
            .collect();
        assert_eq!(told, [1000]);
    }
}

#[test]
fn a_second_or_late_confirmation_never_opens_the_session() {
    let mut server = locking();
    assert_eq!(server.lock_now(), None);
    let mut locker = Locker::new(&mut server, "lock-twice");
    let first = server.lock_now();
    assert!(first.is_some());
    server.lock_shown();
    server.lock_shown();
    assert!(server.locked());
    assert_eq!(locker.told(&mut server), [LOCKED]);
    locker.shows(&mut server);
    drop(locker);
    server.dispatch().unwrap();
    server.dispatch().unwrap();
    assert!(server.locked() && !server.lock_waits());
    server.lock_shown();
    assert!(server.locked());
    assert!(server.shown_on(spot()).is_empty());
    let mut next = Locker::new(&mut server, "lock-twice-next");
    assert_eq!(server.lock_now(), first);
    server.lock_shown();
    assert_eq!(next.told(&mut server), [LOCKED]);
    next.unlocks(&mut server);
    assert_eq!(server.lock_now(), None);
    Locker::new(&mut server, "lock-twice-again");
    assert!(server.lock_now().is_some());
    assert_ne!(server.lock_now(), first);
}

#[test]
fn a_frame_shows_more_than_the_lock_only_with_a_picture_outside_the_lock_surfaces_and_their_children()
 {
    let mut server = locking();
    let mut app = Hand::new(&mut server, "bared-app");
    app.shows(&mut server, 300, 200);
    let mut locker = Locker::new(&mut server, "bared-locker");
    server.lock_shown();
    let (face, _) = locker.shows(&mut server);
    child_of(&mut locker.hand, face, [10, 10], (50, 50));
    locker.hand.app.easel.commit(face);
    server.dispatch().unwrap();
    let shown = server.shown_on(spot());
    assert_eq!(shown.len(), 2);
    assert!(!server.shows_more_than_the_lock(&shown));
    let desktop = server.pictures(Point { x: 0, y: 0 });
    assert_eq!(desktop.len(), 1);
    assert!(server.shows_more_than_the_lock(&desktop));
    let mut both = server.shown_on(spot());
    both.extend(server.pictures(Point { x: 0, y: 0 }));
    assert!(server.shows_more_than_the_lock(&both));
}

#[test]
fn no_window_is_told_it_is_active_while_the_session_is_locked() {
    let mut server = locking();
    let mut app = App::new(&mut server, &name("lock-active"));
    let win = app.shows(&mut server, 300, 200);
    app.takes_the_keys(&mut server, win);
    let mut locker = Locker::new(&mut server, "lock-active-locker");
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.states, [Vec::<u32>::new()]);
    app.acks(win, heard.serials[0]);
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    assert_eq!(app.hears(&mut server, win).states, Vec::<Vec<u32>>::new());
    locker.unlocks(&mut server);
    app.takes_the_keys(&mut server, win);
}

#[test]
fn keys_typed_into_the_lock_never_reach_the_desktop_while_the_window_manager_owes_a_round() {
    use super::managers::{FOCUS, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm, of};
    const GET_KEY_BINDING: u32 = 3;
    const ENABLE: u32 = 1;
    const PRESSED: u32 = 0;
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-wm-app");
    app.shows(&mut server, 300, 200);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    let binding = wm.wire.id();
    wm.wire
        .send(seat, GET_KEY_BINDING, &words(&[binding, 0x71, 64]));
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.heard(&mut server);
    server.key(125, true);
    server.key(16, true);
    assert_eq!(of(&wm.heard(&mut server), binding, PRESSED).len(), 1);
    server.key(30, true);
    server.key(30, false);
    let mut locker = Locker::new(&mut server, "lock-wm-locker");
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    assert_eq!(keys_heard(&mut locker.hand, &mut server), 2);
    locker.unlocks(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = app.heard(&mut server);
    assert!(
        app.keyboard_heard(&heard, KEY)
            .iter()
            .all(|body| word(body, 8) != 30)
    );
    assert!(of(&wm.heard(&mut server), binding, PRESSED).is_empty());
}

#[test]
fn a_shortcut_let_go_while_the_window_manager_owes_a_round_is_released_before_the_lock() {
    use super::managers::{FOCUS, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm, of};
    const GET_KEY_BINDING: u32 = 3;
    const ENABLE: u32 = 1;
    const PRESSED: u32 = 0;
    const RELEASED: u32 = 1;
    const MODIFIERS: u32 = 4;
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-wm-shortcut-app");
    app.shows(&mut server, 300, 200);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    let binding = wm.wire.id();
    wm.wire
        .send(seat, GET_KEY_BINDING, &words(&[binding, 0x71, 64]));
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.heard(&mut server);
    server.key(125, true);
    server.key(16, true);
    assert_eq!(of(&wm.heard(&mut server), binding, PRESSED).len(), 1);
    server.key(16, false);
    server.key(125, false);
    let mut locker = Locker::new(&mut server, "lock-wm-shortcut-locker");
    assert_eq!(of(&wm.heard(&mut server), binding, RELEASED).len(), 1);
    server.lock_shown();
    locker.told(&mut server);
    let (_, mut heard) = locker.shows(&mut server);
    server.key(16, true);
    heard.extend(locker.hand.heard(&mut server));
    let keys: Vec<(u32, u32)> = locker
        .hand
        .keyboard_heard(&heard, KEY)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect();
    assert_eq!(keys, [(16, 1)]);
    let depressed: Vec<u32> = locker
        .hand
        .keyboard_heard(&heard, MODIFIERS)
        .iter()
        .map(|body| word(body, 4))
        .collect();
    assert_eq!(depressed.last(), Some(&0), "{depressed:?}");
    let heard = wm.finish(&mut server, MANAGE_FINISH);
    assert!(of(&heard, binding, RELEASED).is_empty());
    assert!(of(&wm.heard(&mut server), binding, RELEASED).is_empty());
}

#[test]
fn a_lock_ends_the_window_manager_s_drag_and_the_apps_have_the_pointer_after_the_unlock() {
    use super::hands::{ENTER as POINTER_ENTER, LEAVE as POINTER_LEAVE};
    use super::managers::{FOCUS, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm, of};
    const GET_POINTER_BINDING: u32 = 6;
    const OP_START_POINTER: u32 = 7;
    const WM_POINTER_ENTER: u32 = 1;
    const ENABLE: u32 = 1;
    const PRESSED: u32 = 0;
    const OP_DELTA: u32 = 4;
    const OP_RELEASE: u32 = 5;
    const OP_POSITION: u32 = 9;
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-wm-drag-app");
    app.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    let binding = wm.wire.id();
    wm.wire
        .send(seat, GET_POINTER_BINDING, &words(&[binding, LEFT, 64]));
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.heard(&mut server);
    server.key(125, true);
    server.button(MOUSE, LEFT, true);
    assert_eq!(of(&wm.heard(&mut server), binding, PRESSED).len(), 1);
    wm.wire.send(seat, OP_START_POINTER, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = app.heard(&mut server);
    assert_eq!(app.pointer_heard(&heard, POINTER_LEAVE).len(), 1);
    server.pointer_to(700.0, 350.0);
    let mut locker = Locker::new(&mut server, "lock-wm-drag-locker");
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    server.pointer_to(650.0, 370.0);
    let mut told = wm.heard(&mut server);
    assert!(of(&told, seat, OP_RELEASE).is_empty());
    told.extend(wm.finish(&mut server, RENDER_FINISH));
    told.extend(wm.finish(&mut server, MANAGE_FINISH));
    told.extend(wm.finish(&mut server, RENDER_FINISH));
    told.extend(wm.heard(&mut server));
    assert!(of(&told, seat, WM_POINTER_ENTER).is_empty());
    assert_eq!(of(&told, seat, OP_POSITION), [words(&[700, 350])]);
    assert_eq!(of(&told, seat, OP_DELTA).len(), 1);
    assert_eq!(of(&told, seat, OP_RELEASE).len(), 1);
    locker.unlocks(&mut server);
    let heard = app.heard(&mut server);
    assert_eq!(app.pointer_heard(&heard, POINTER_ENTER).len(), 1);
}

#[test]
fn a_drag_that_the_window_manager_starts_into_a_lock_is_told_as_let_go() {
    use super::managers::{MANAGE_FINISH, RENDER_FINISH, SEAT, Wm, of};
    const GET_POINTER_BINDING: u32 = 6;
    const OP_START_POINTER: u32 = 7;
    const ENABLE: u32 = 1;
    const PRESSED: u32 = 0;
    const OP_RELEASE: u32 = 5;
    for before_the_lock in [true, false] {
        let mut server = locking();
        let (mut wm, heard) = Wm::binds(&mut server);
        let seat = wm.made(&heard, SEAT)[0];
        let binding = wm.wire.id();
        wm.wire
            .send(seat, GET_POINTER_BINDING, &words(&[binding, LEFT, 64]));
        wm.wire.send(binding, ENABLE, &[]);
        wm.finish(&mut server, MANAGE_FINISH);
        wm.finish(&mut server, RENDER_FINISH);
        server.key(125, true);
        server.button(MOUSE, LEFT, true);
        assert_eq!(of(&wm.heard(&mut server), binding, PRESSED).len(), 1);
        if before_the_lock {
            wm.wire.send(seat, OP_START_POINTER, &[]);
            wm.heard(&mut server);
        }
        let mut locker = Locker::new(&mut server, "lock-wm-late-drag-locker");
        server.lock_shown();
        locker.told(&mut server);
        locker.shows(&mut server);
        if !before_the_lock {
            wm.wire.send(seat, OP_START_POINTER, &[]);
        }
        let mut told = Vec::new();
        for _ in 0..2 {
            told.extend(wm.finish(&mut server, MANAGE_FINISH));
            told.extend(wm.finish(&mut server, RENDER_FINISH));
        }
        assert_eq!(of(&told, seat, OP_RELEASE).len(), 1, "{before_the_lock}");
    }
}

#[test]
fn a_button_held_into_a_lock_and_let_go_there_does_not_swallow_the_next_click_after_it() {
    use super::managers::{FOCUS, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm};
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-wm-click-app");
    app.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    let heard = app.heard(&mut server);
    assert_eq!(app.pointer_heard(&heard, BUTTON).len(), 1);
    let mut locker = Locker::new(&mut server, "lock-wm-click-locker");
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    server.button(MOUSE, LEFT, false);
    locker.unlocks(&mut server);
    app.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    let heard = app.heard(&mut server);
    let pressed: Vec<(u32, u32)> = app
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect();
    assert_eq!(pressed, [(LEFT, 1)]);
}

#[test]
fn a_token_made_before_the_lock_brings_nothing_up_while_locked_nor_after() {
    let mut server = locking();
    let mut under = Hand::new(&mut server, "lock-act-under");
    let under_win = under.shows(&mut server, 400, 300);
    let mut over = Hand::new(&mut server, "lock-act-over");
    over.shows(&mut server, 200, 100);
    server.pointer_to(640.0, 360.0);
    under.heard(&mut server);
    over.heard(&mut server);
    let before: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
    let serial = activations::clicked(&mut over, &mut server);
    let first = activations::token(&mut over, &mut server, Some(serial));
    let second = activations::token(&mut over, &mut server, Some(serial));
    let mut locker = Locker::new(&mut server, "lock-act-locker");
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    activations::activates(&mut under, &mut server, &first, &under_win);
    let stack: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
    assert_eq!(stack, before);
    let made = activations::token(&mut over, &mut server, Some(serial));
    server.key(30, true);
    server.key(30, false);
    let heard = locker.hand.heard(&mut server);
    let pressed = locker.hand.keyboard_heard(&heard, KEY);
    let locks = activations::token(&mut locker.hand, &mut server, Some(word(&pressed[0], 0)));
    locker.unlocks(&mut server);
    assert!(!server.locked());
    for token in [made, locks] {
        activations::activates(&mut under, &mut server, &token, &under_win);
        let stack: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
        assert_eq!(stack, before);
    }
    activations::activates(&mut under, &mut server, &second, &under_win);
    let stack: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
    assert_eq!(stack, before);
    let minted = activations::token(&mut over, &mut server, Some(serial));
    activations::activates(&mut under, &mut server, &minted, &under_win);
    let stack: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
    assert_eq!(stack, before);
    let serial = activations::clicked(&mut over, &mut server);
    let after = activations::token(&mut over, &mut server, Some(serial));
    activations::activates(&mut under, &mut server, &after, &under_win);
    let stack: Vec<_> = server.windows().stack().iter().map(|w| w.id).collect();
    assert_eq!(stack, [before[1], before[0]]);
}

#[test]
fn a_lock_ends_the_window_manager_s_swipe_as_cancelled_and_none_starts_while_locked() {
    use super::managers::{MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, SEAT, Wm, of};
    const GET_SWIPE_BINDING: u32 = 9;
    const ENABLE: u32 = 1;
    const BEGAN: u32 = 0;
    const ENDED: u32 = 2;
    let mut server = locking();
    let mut app = Hand::new(&mut server, "lock-wm-swipe-app");
    app.shows(&mut server, 300, 200);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let binding = wm.wire.id();
    wm.wire.send(seat, GET_SWIPE_BINDING, &words(&[binding, 3]));
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.swipe_began(PAD, 3, 0);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, binding, BEGAN).len(), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let mut locker = Locker::new(&mut server, "lock-wm-swipe-locker");
    server.lock_shown();
    locker.told(&mut server);
    locker.shows(&mut server);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, binding, ENDED), [words(&[1])]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.swipe_ended(PAD, false, 0);
    server.swipe_began(PAD, 3, 0);
    server.swipe_moved(PAD, (5.0, 5.0), 0);
    let mut told = wm.heard(&mut server);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    told.extend(wm.finish(&mut server, MANAGE_FINISH));
    told.extend(wm.finish(&mut server, RENDER_FINISH));
    assert!(told.iter().all(|(from, _, _)| *from != binding));
    locker.unlocks(&mut server);
    server.swipe_began(PAD, 3, 0);
    let mut told = wm.heard(&mut server);
    told.extend(wm.finish(&mut server, MANAGE_FINISH));
    told.extend(wm.finish(&mut server, RENDER_FINISH));
    assert_eq!(of(&told, binding, BEGAN).len(), 1);
}

#[test]
fn a_lock_lets_go_of_the_modifiers_the_window_manager_watches() {
    use super::managers::{MANAGE_FINISH, RENDER_FINISH, SEAT, Wm, of};
    const WATCH_MODIFIERS: u32 = 10;
    const MODIFIERS_LET_GO: u32 = 7;
    const LOGO: u32 = 64;
    let mut server = locking();
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    server.key(125, true);
    wm.wire.send(seat, WATCH_MODIFIERS, &words(&[LOGO]));
    let mut told = wm.finish(&mut server, MANAGE_FINISH);
    told.extend(wm.finish(&mut server, RENDER_FINISH));
    assert!(of(&told, seat, MODIFIERS_LET_GO).is_empty());
    let _locker = Locker::new(&mut server, "lock-wm-watch-locker");
    let told = wm.heard(&mut server);
    assert_eq!(of(&told, seat, MODIFIERS_LET_GO).len(), 1);
}

#[test]
fn a_lock_lets_go_of_watched_modifiers_although_it_ends_before_the_open_round() {
    use super::managers::{FOCUS, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm, of};
    const GET_KEY_BINDING: u32 = 3;
    const WATCH_MODIFIERS: u32 = 10;
    const MODIFIERS_LET_GO: u32 = 7;
    const ENABLE: u32 = 1;
    const PRESSED: u32 = 0;
    const RELEASED: u32 = 1;
    for lands_first in [true, false] {
        let mut server = locking();
        let mut app = Hand::new(&mut server, "lock-wm-watch-app");
        app.shows(&mut server, 300, 200);
        let (mut wm, heard) = Wm::binds(&mut server);
        let seat = wm.made(&heard, SEAT)[0];
        let windows = wm.made(&heard, WINDOW);
        wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
        let binding = wm.wire.id();
        wm.wire
            .send(seat, GET_KEY_BINDING, &words(&[binding, 0x71, 64]));
        wm.wire.send(binding, ENABLE, &[]);
        wm.finish(&mut server, MANAGE_FINISH);
        wm.finish(&mut server, RENDER_FINISH);
        server.key(125, true);
        server.key(16, true);
        assert_eq!(of(&wm.heard(&mut server), binding, PRESSED).len(), 1);
        wm.wire.send(seat, WATCH_MODIFIERS, &words(&[64]));
        wm.heard(&mut server);
        if lands_first {
            wm.finish(&mut server, MANAGE_FINISH);
            wm.finish(&mut server, RENDER_FINISH);
            server.key(16, false);
            assert_eq!(of(&wm.heard(&mut server), binding, RELEASED).len(), 1);
        }
        let mut locker = Locker::new(&mut server, "lock-wm-watch-locker");
        server.lock_shown();
        locker.told(&mut server);
        locker.unlocks(&mut server);
        assert!(!server.locked());
        assert!(server.modifiers().logo);
        assert!(of(&wm.heard(&mut server), seat, MODIFIERS_LET_GO).is_empty());
        let mut heard = wm.finish(&mut server, MANAGE_FINISH);
        heard.extend(wm.finish(&mut server, RENDER_FINISH));
        assert_eq!(of(&heard, seat, MODIFIERS_LET_GO).len(), 1);
    }
}

use bach_config::Keyboard;
use bach_model::{DeviceId, PlaceId, Point, Size, Spot, WindowId};

use super::held::DEVICES;
use super::lifecycle::{server, stay};
use smithay::backend::input::{Axis, AxisRelativeDirection, AxisSource, InputTime};
use smithay::input::pointer::AxisFrame;

use super::seat::{KEYS, REPEAT_DELAY_MS, REPEAT_RATE, UNKEYED, folded, turned};
use super::toplevels::{App, Win, events, lit, name};
use super::wire::{bind, globals, word, words};
use super::*;

pub(super) const LEFT: u32 = 0x110;
pub(super) const RIGHT: u32 = 0x111;
pub(super) const MOUSE: DeviceId = DeviceId(1);
pub(super) const ENTER: u32 = 0;
pub(super) const LEAVE: u32 = 1;
pub(super) const MOTION: u32 = 2;
pub(super) const BUTTON: u32 = 3;
const KEYMAP: u32 = 0;
pub(super) const FOCUSED: u32 = 1;
const UNFOCUSED: u32 = 2;
pub(super) const KEY: u32 = 3;
const REPEAT: u32 = 5;

pub(super) struct Hand {
    pub(super) app: App,
    pub(super) seat: u32,
    pub(super) pointer: u32,
    pub(super) keyboard: u32,
}

pub(super) type Heard = Vec<(u32, u32, Vec<u8>)>;

impl Hand {
    pub(super) fn new(server: &mut Server, what: &str) -> Hand {
        let app = App::new(server, &name(what));
        Hand::of(server, app)
    }

    pub(super) fn of(server: &mut Server, mut app: App) -> Hand {
        let found = {
            let wire = &mut app.easel.desk.wire;
            let registry = wire.id();
            wire.send(1, 1, &words(&[registry]));
            let events = wire.read(server);
            globals(&events, registry)
        };
        let (door, _) = found
            .iter()
            .find(|(_, interface)| interface == "wl_seat")
            .unwrap();
        let registry = app.easel.desk.registry;
        let seat = app.easel.desk.wire.id();
        app.easel
            .desk
            .wire
            .send(registry, 0, &bind(*door, "wl_seat", 7, seat));
        let pointer = app.easel.desk.wire.id();
        app.easel.desk.wire.send(seat, 0, &words(&[pointer]));
        let keyboard = app.easel.desk.wire.id();
        app.easel.desk.wire.send(seat, 1, &words(&[keyboard]));
        Hand {
            app,
            seat,
            pointer,
            keyboard,
        }
    }

    pub(super) fn heard(&mut self, server: &mut Server) -> Heard {
        events(&self.app.easel.desk.wire.read(server))
    }

    pub(super) fn shows(&mut self, server: &mut Server, width: u32, height: u32) -> Win {
        let win = self.app.shows(server, width, height);
        self.heard(server);
        win
    }

    pub(super) fn pointer_heard(&self, heard: &Heard, opcode: u32) -> Vec<Vec<u8>> {
        from(heard, self.pointer, opcode)
    }

    pub(super) fn keyboard_heard(&self, heard: &Heard, opcode: u32) -> Vec<Vec<u8>> {
        from(heard, self.keyboard, opcode)
    }
}

fn from(heard: &Heard, object: u32, opcode: u32) -> Vec<Vec<u8>> {
    heard
        .iter()
        .filter(|(sender, code, _)| *sender == object && *code == opcode)
        .map(|(_, _, body)| body.clone())
        .collect()
}

fn fixed(units: i32) -> u32 {
    (units * 256) as u32
}

fn entered(body: &[u8]) -> (u32, u32, u32) {
    (word(body, 4), word(body, 8), word(body, 12))
}

fn button(body: &[u8]) -> (u32, u32) {
    (word(body, 8), word(body, 12))
}

pub(super) fn screen() -> [Spot; 1] {
    lit(1280, 720)
}

#[test]
fn an_app_hears_the_keyboard_and_the_pointer_on_its_window() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-first");
    let heard = hand.heard(&mut server);
    assert_eq!(hand.keyboard_heard(&heard, KEYMAP).len(), 1);
    assert_eq!(
        hand.keyboard_heard(&heard, REPEAT),
        [words(&[REPEAT_RATE, REPEAT_DELAY_MS])]
    );
    let win = hand.app.shows(&mut server, 300, 200);
    let heard = hand.heard(&mut server);
    let enter = hand.keyboard_heard(&heard, FOCUSED);
    assert_eq!(enter.len(), 1);
    assert_eq!(word(&enter[0], 4), win.surface);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(entered(&enter[0]), (win.surface, fixed(150), fixed(100)));
    server.pointer_to(500.0, 300.0);
    let heard = hand.heard(&mut server);
    let motion = hand.pointer_heard(&heard, MOTION);
    assert_eq!(motion.len(), 1);
    assert_eq!(
        (word(&motion[0], 4), word(&motion[0], 8)),
        (fixed(10), fixed(40))
    );
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(LEFT, 1), (LEFT, 0)]);
    server.key(30, true);
    server.key(30, false);
    let heard = hand.heard(&mut server);
    let keys: Vec<(u32, u32)> = hand
        .keyboard_heard(&heard, KEY)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect();
    assert_eq!(keys, [(30, 1), (30, 0)]);
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn the_pointer_is_heard_once_where_it_stands_and_not_again_until_it_moves() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-quiet");
    let win = hand.app.shows(&mut server, 300, 200);
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(entered(&enter[0]), (win.surface, fixed(150), fixed(100)));
    server.pointer_to(640.0, 360.0);
    server.dispatch().unwrap();
    server.screens(&screen());
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, MOTION), Vec::<Vec<u8>>::new());
    assert_eq!(hand.pointer_heard(&heard, ENTER), Vec::<Vec<u8>>::new());
    server.pointer_to(641.0, 360.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, MOTION).len(), 1);
}

#[test]
fn the_pointer_leaves_the_window_for_the_empty_desktop_and_a_press_there_is_heard_by_nobody() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-desktop");
    let win = hand.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    hand.heard(&mut server);
    server.pointer_to(10.0, 10.0);
    let heard = hand.heard(&mut server);
    let leave = hand.pointer_heard(&heard, LEAVE);
    assert_eq!(leave.len(), 1);
    assert_eq!(word(&leave[0], 4), win.surface);
    server.button(MOUSE, LEFT, true);
    server.pointer_to(500.0, 300.0);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, ENTER).len(), 1);
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
}

#[test]
fn a_click_raises_the_window_under_it_and_gives_it_the_keyboard_before_the_button() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-raise");
    let low = hand.shows(&mut server, 600, 400);
    let high = hand.shows(&mut server, 200, 100);
    assert_eq!(server.hands.input().focus(), Some(WindowId(2)));
    server.pointer_to(400.0, 200.0);
    hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    let leave = hand.keyboard_heard(&heard, UNFOCUSED);
    assert_eq!(leave.len(), 1);
    assert_eq!(word(&leave[0], 4), high.surface);
    let enter = hand.keyboard_heard(&heard, FOCUSED);
    assert_eq!(enter.len(), 1);
    assert_eq!(word(&enter[0], 4), low.surface);
    let order: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(sender, code, _)| {
            (*sender == hand.keyboard && *code == FOCUSED)
                || (*sender == hand.pointer && *code == BUTTON)
        })
        .map(|(sender, code, _)| (*sender, *code))
        .collect();
    assert_eq!(order, [(hand.keyboard, FOCUSED), (hand.pointer, BUTTON)]);
    let stack: Vec<WindowId> = server
        .windows()
        .stack()
        .iter()
        .map(|window| window.id)
        .collect();
    assert_eq!(stack, [WindowId(2), WindowId(1)]);
    server.button(MOUSE, LEFT, false);
}

#[test]
fn a_window_that_goes_during_a_drag_leaves_no_button_down_and_the_one_below_hears_no_stray_release()
{
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-drag");
    let low = hand.shows(&mut server, 600, 400);
    let high = hand.shows(&mut server, 200, 100);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON).len(), 1);
    hand.app.easel.gives(high.surface, 0);
    server.dispatch().unwrap();
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(word(&enter[0], 4), low.surface);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    server.button(MOUSE, RIGHT, true);
    let heard = hand.heard(&mut server);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(RIGHT, 1)]);
    assert_eq!(server.hands.input().pressing().len(), 1);
}

#[test]
fn a_mouse_that_goes_away_lets_go_of_its_buttons_for_the_window_that_heard_them() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-unplug");
    hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    hand.heard(&mut server);
    server.device_gone(MOUSE);
    let heard = hand.heard(&mut server);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(LEFT, 0)]);
    assert_eq!(server.hands.input().held(), 0);
}

#[test]
fn with_no_lit_screen_keys_and_the_pointer_reach_no_app() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-dark");
    let win = hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    hand.heard(&mut server);
    server.screens(&[]);
    let heard = hand.heard(&mut server);
    assert_eq!(
        word(&hand.keyboard_heard(&heard, UNFOCUSED)[0], 4),
        win.surface
    );
    assert_eq!(word(&hand.pointer_heard(&heard, LEAVE)[0], 4), win.surface);
    server.key(30, true);
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.keyboard_heard(&heard, KEY), Vec::<Vec<u8>>::new());
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    let back = [Spot {
        place: PlaceId(2),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 800,
            height: 600,
        },
    }];
    server.screens(&back);
    let heard = hand.heard(&mut server);
    assert_eq!(
        word(&hand.keyboard_heard(&heard, FOCUSED)[0], 4),
        win.surface
    );
}

#[test]
fn a_keyboard_block_changes_the_keymap_once_and_one_xkb_refuses_gives_the_default_and_is_said() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-keymap");
    hand.heard(&mut server);
    let german = Keyboard {
        layout: Some(String::from("de")),
        repeat_delay_ms: Some(300),
        repeat_rate: Some(40),
        ..Keyboard::default()
    };
    server.keyboard(Some(&german));
    let heard = hand.heard(&mut server);
    assert_eq!(hand.keyboard_heard(&heard, KEYMAP).len(), 1);
    assert_eq!(hand.keyboard_heard(&heard, REPEAT), [words(&[40, 300])]);
    assert_eq!(server.said(), Vec::<String>::new());
    server.keyboard(Some(&german));
    let heard = hand.heard(&mut server);
    assert_eq!(hand.keyboard_heard(&heard, KEYMAP), Vec::<Vec<u8>>::new());
    let unknown = Keyboard {
        layout: Some(String::from("no-such-layout")),
        ..Keyboard::default()
    };
    server.keyboard(Some(&unknown));
    let said = server.said();
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("layout \"no-such-layout\""), "{said:?}");
    assert!(said[0].contains("default keymap"), "{said:?}");
    let heard = hand.heard(&mut server);
    assert_eq!(hand.keyboard_heard(&heard, KEYMAP).len(), 1);
    assert_eq!(
        hand.keyboard_heard(&heard, REPEAT),
        [words(&[REPEAT_RATE, REPEAT_DELAY_MS])]
    );
}

#[test]
fn the_app_that_asks_for_one_keyboard_too_many_is_told_why_and_let_go() {
    let mut server = server();
    let mut hand = Hand::new(&mut server, "seat-greedy");
    hand.heard(&mut server);
    for _ in 2..DEVICES {
        let id = hand.app.easel.desk.wire.id();
        let seat = hand.seat;
        hand.app.easel.desk.wire.send(seat, 1, &words(&[id]));
    }
    stay(
        &mut server,
        1,
        "with as many keyboards and pointers as an app may hold",
    );
    assert_eq!(server.said(), Vec::<String>::new());
    let id = hand.app.easel.desk.wire.id();
    let seat = hand.seat;
    hand.app.easel.desk.wire.send(seat, 0, &words(&[id]));
    stay(&mut server, 0, "after one keyboard too many");
    let gone = server.farewells();
    assert_eq!(
        gone.iter().map(|app| &app.recorded).collect::<Vec<_>>(),
        [&format!(
            "a Wayland client (process {}) was disconnected: it holds more than {DEVICES} keyboards, pointers, copies and other devices",
            std::process::id()
        )]
    );
}

#[test]
fn keys_held_when_the_window_loses_the_desktop_are_let_go_and_their_late_release_is_heard_by_nobody()
 {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-away");
    hand.shows(&mut server, 300, 200);
    server.key(42, true);
    server.key(30, true);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(42, 1), (30, 1)]);
    server.keys_up();
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(30, 0), (42, 0)]);
    let serials: Vec<u32> = hand
        .keyboard_heard(&heard, KEY)
        .iter()
        .map(|body| word(body, 0))
        .collect();
    assert_ne!(serials[0], serials[1]);
    server.key(30, false);
    server.key(42, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), []);
    server.key(30, true);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(30, 1)]);
}

#[test]
fn a_drag_out_of_the_window_is_heard_at_every_step_until_the_release() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-out");
    let win = hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    hand.heard(&mut server);
    server.pointer_to(100.0, 100.0);
    server.pointer_to(50.0, 40.0);
    let heard = hand.heard(&mut server);
    let motion: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, MOTION)
        .iter()
        .map(|body| (word(body, 4), word(body, 8)))
        .collect();
    assert_eq!(
        motion,
        [(fixed(-390), fixed(-160)), (fixed(-440), fixed(-220))]
    );
    assert_eq!(hand.pointer_heard(&heard, LEAVE), Vec::<Vec<u8>>::new());
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(LEFT, 0)]);
    let leave = hand.pointer_heard(&heard, LEAVE);
    assert_eq!(leave.len(), 1);
    assert_eq!(word(&leave[0], 4), win.surface);
}

#[test]
fn a_release_away_from_the_window_makes_the_pointer_leave_it_at_once() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-let-go");
    let win = hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    server.pointer_to(100.0, 100.0);
    hand.heard(&mut server);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let order: Vec<u32> = heard
        .iter()
        .filter(|(sender, code, _)| *sender == hand.pointer && (*code == BUTTON || *code == LEAVE))
        .map(|(_, code, _)| *code)
        .collect();
    assert_eq!(order, [BUTTON, LEAVE]);
    assert_eq!(word(&hand.pointer_heard(&heard, LEAVE)[0], 4), win.surface);
    server.dispatch().unwrap();
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, MOTION), Vec::<Vec<u8>>::new());
    assert_eq!(hand.pointer_heard(&heard, ENTER), Vec::<Vec<u8>>::new());
}

#[test]
fn a_pressed_subsurface_that_goes_ends_the_press_and_its_parent_hears_no_stray_release() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-child");
    let (win, child, role) = with_child(&mut hand, &mut server);
    server.pointer_to(520.0, 290.0);
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(entered(&enter[0]), (child, fixed(20), fixed(20)));
    server.button(MOUSE, LEFT, true);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON).len(), 1);
    hand.app.easel.destroy(role);
    hand.app.easel.destroy(child);
    hand.app.easel.commit(win.surface);
    server.dispatch().unwrap();
    assert_eq!(server.hands.input().pressing().len(), 0);
    let heard = hand.heard(&mut server);
    let order: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(sender, code, _)| *sender == hand.pointer && (*code == BUTTON || *code == ENTER))
        .map(|(_, code, body)| {
            (
                *code,
                if *code == BUTTON {
                    word(body, 12)
                } else {
                    word(body, 4)
                },
            )
        })
        .collect();
    assert_eq!(order, [(BUTTON, 0), (ENTER, win.surface)]);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(word(&enter[0], 4), win.surface);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    server.button(MOUSE, RIGHT, true);
    server.pointer_to(10.0, 10.0);
    let heard = hand.heard(&mut server);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(RIGHT, 1)]);
    let motion = hand.pointer_heard(&heard, MOTION);
    assert_eq!(motion.len(), 1);
    assert_eq!(
        (word(&motion[0], 4), word(&motion[0], 8)),
        (fixed(-480), fixed(-250))
    );
}

pub(super) fn keys(hand: &Hand, heard: &Heard) -> Vec<(u32, u32)> {
    hand.keyboard_heard(heard, KEY)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect()
}

#[test]
fn a_drag_follows_the_pressed_subsurface_when_it_moves_away_from_the_pointer() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-child-moves");
    let (win, child, role) = with_child(&mut hand, &mut server);
    server.pointer_to(520.0, 290.0);
    server.button(MOUSE, LEFT, true);
    hand.heard(&mut server);
    hand.app.easel.desk.wire.send(role, 1, &words(&[110, 10]));
    hand.app.easel.commit(win.surface);
    server.dispatch().unwrap();
    let heard = hand.heard(&mut server);
    let motion: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, MOTION)
        .iter()
        .map(|body| (word(body, 4), word(body, 8)))
        .collect();
    assert_eq!(motion, [(fixed(-80), fixed(20))]);
    server.pointer_to(521.0, 290.0);
    let heard = hand.heard(&mut server);
    let motion: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, MOTION)
        .iter()
        .map(|body| (word(body, 4), word(body, 8)))
        .collect();
    assert_eq!(motion, [(fixed(-79), fixed(20))]);
    assert_eq!(hand.pointer_heard(&heard, ENTER), Vec::<Vec<u8>>::new());
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(word(&enter[0], 4), win.surface);
    assert!(child > win.surface);
}

pub(super) fn with_child(hand: &mut Hand, server: &mut Server) -> (Win, u32, u32) {
    let tree = hand.app.easel.desk.wire.id();
    let names = hand.app.easel.desk.names;
    let registry = hand.app.easel.desk.registry;
    hand.app
        .easel
        .desk
        .wire
        .send(registry, 0, &bind(names.2, "wl_subcompositor", 1, tree));
    let win = hand.shows(server, 300, 200);
    let child = hand.app.easel.surface();
    let role = hand.app.easel.desk.wire.id();
    hand.app
        .easel
        .desk
        .wire
        .send(tree, 1, &words(&[role, child, win.surface]));
    hand.app.easel.desk.wire.send(role, 1, &words(&[10, 10]));
    let picture = hand.app.picture(50, 50);
    hand.app.easel.gives(child, picture);
    hand.app.easel.commit(win.surface);
    server.dispatch().unwrap();
    (win, child, role)
}

#[test]
fn a_wheel_notch_is_also_a_distance_and_a_finger_lifted_stops_the_scroll() {
    let start = || AxisFrame::new(InputTime::now());
    let notch = turned(start(), Axis::Vertical, None, Some(120.0), false);
    assert_eq!(notch.axis, (0.0, 15.0));
    assert_eq!(notch.v120, Some((0, 120)));
    let back = turned(start(), Axis::Horizontal, None, Some(-240.0), false);
    assert_eq!(back.axis, (-30.0, 0.0));
    assert_eq!(back.v120, Some((-240, 0)));
    let wheel = turned(start(), Axis::Vertical, Some(15.0), Some(120.0), false);
    assert_eq!((wheel.axis, wheel.v120), ((0.0, 15.0), Some((0, 120))));
    let smooth = turned(start(), Axis::Vertical, Some(3.5), None, true);
    assert_eq!(
        (smooth.axis, smooth.v120, smooth.stop),
        ((0.0, 3.5), None, (false, false))
    );
    let lifted = turned(start(), Axis::Vertical, Some(0.0), None, true);
    assert_eq!((lifted.axis, lifted.stop), ((0.0, 0.0), (false, true)));
    let still = turned(start(), Axis::Vertical, None, None, false);
    assert_eq!((still.axis, still.v120), ((0.0, 0.0), None));
}

#[test]
fn a_scroll_keeps_the_way_the_fingers_moved_and_a_lifted_scroll_button_stops_only_its_own_axis() {
    let start = || AxisFrame::new(InputTime::now());
    let natural = folded(start(), AxisSource::Finger, |axis| match axis {
        Axis::Vertical => (Some(-4.0), None, AxisRelativeDirection::Inverted),
        Axis::Horizontal => (None, None, AxisRelativeDirection::Identical),
    });
    assert_eq!(natural.axis, (0.0, -4.0));
    assert_eq!(
        natural.relative_direction,
        (
            AxisRelativeDirection::Identical,
            AxisRelativeDirection::Inverted
        )
    );
    let released = folded(start(), AxisSource::Continuous, |axis| match axis {
        Axis::Vertical => (Some(0.0), None, AxisRelativeDirection::Identical),
        Axis::Horizontal => (None, None, AxisRelativeDirection::Identical),
    });
    assert_eq!(released.source, Some(AxisSource::Continuous));
    assert_eq!((released.axis, released.stop), ((0.0, 0.0), (false, true)));
    let wheel = folded(start(), AxisSource::Wheel, |axis| match axis {
        Axis::Vertical => (Some(0.0), Some(0.0), AxisRelativeDirection::Identical),
        Axis::Horizontal => (None, None, AxisRelativeDirection::Identical),
    });
    assert_eq!(wheel.stop, (false, false));
}

#[test]
fn two_keyboards_that_hold_one_key_let_it_go_only_when_both_have_and_one_that_goes_lets_go_of_its_own()
 {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-two-keyboards");
    hand.shows(&mut server, 300, 200);
    let (left, right) = (DeviceId(1), DeviceId(2));
    server.key_from(left, 30, true);
    server.key_from(right, 30, true);
    server.key_from(left, 30, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(30, 1)]);
    server.key_from(right, 30, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(30, 0)]);
    server.key_from(left, 42, true);
    server.key_from(right, 31, true);
    server.device_gone(left);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(42, 1), (31, 1), (42, 0)]);
    server.key_from(left, 42, false);
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), []);
}

#[test]
fn hands_taken_away_at_a_console_switch_let_go_of_every_key_and_button() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-away-all");
    hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    server.key_from(DeviceId(3), 30, true);
    server.button(MOUSE, LEFT, true);
    hand.heard(&mut server);
    server.hands_away();
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard), [(30, 0)]);
    let buttons: Vec<(u32, u32)> = hand
        .pointer_heard(&heard, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(LEFT, 0)]);
    assert_eq!(server.hands.input().held(), 0);
    server.button(MOUSE, LEFT, false);
    server.key_from(DeviceId(3), 30, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    assert_eq!(keys(&hand, &heard), []);
}

#[test]
fn a_keyboard_holds_at_most_so_many_keys_and_the_desktop_spans_every_lit_screen() {
    let mut server = server();
    assert_eq!(server.desktop(), None);
    let two = [
        Spot {
            place: PlaceId(1),
            at: Point { x: -1920, y: 0 },
            size: Size {
                width: 1920,
                height: 1080,
            },
        },
        Spot {
            place: PlaceId(2),
            at: Point { x: 0, y: 200 },
            size: Size {
                width: 1280,
                height: 1024,
            },
        },
    ];
    server.screens(&two);
    assert_eq!(server.desktop(), Some((-1920.0, 0.0, 3200, 1224)));
    let mut hand = Hand::new(&mut server, "seat-many-keys");
    hand.shows(&mut server, 300, 200);
    for code in 0..=u32::try_from(KEYS).unwrap() {
        server.key_from(DeviceId(4), code + 1, true);
    }
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard).len(), KEYS);
    server.keys_up();
    let heard = hand.heard(&mut server);
    assert_eq!(keys(&hand, &heard).len(), KEYS);
}

#[test]
fn with_no_keymap_an_app_s_window_still_hears_the_pointer_and_its_click() {
    UNKEYED.with(|unkeyed| unkeyed.set(true));
    let mut server = Server::new().unwrap();
    assert!(
        server
            .said()
            .contains(&String::from("cannot build a keymap: apps get no keyboard"))
    );
    server.keyboard(None);
    assert_eq!(
        server.said(),
        ["cannot build a keymap: apps get no keyboard"]
    );
    server.screens(&screen());
    let mut app = App::new(&mut server, &name("seat-unkeyed"));
    let found = {
        let wire = &mut app.easel.desk.wire;
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let events = wire.read(&mut server);
        globals(&events, registry)
    };
    let (door, _) = found
        .iter()
        .find(|(_, interface)| interface == "wl_seat")
        .unwrap();
    let registry = app.easel.desk.registry;
    let seat = app.easel.desk.wire.id();
    app.easel
        .desk
        .wire
        .send(registry, 0, &bind(*door, "wl_seat", 7, seat));
    let pointer = app.easel.desk.wire.id();
    app.easel.desk.wire.send(seat, 0, &words(&[pointer]));
    let win = app.shows(&mut server, 300, 200);
    events(&app.easel.desk.wire.read(&mut server));
    server.key(30, true);
    server.pointer_to(500.0, 300.0);
    server.button(MOUSE, LEFT, true);
    let heard = events(&app.easel.desk.wire.read(&mut server));
    assert_eq!(server.hands.input().focus(), Some(WindowId(1)));
    let buttons: Vec<(u32, u32)> = from(&heard, pointer, BUTTON)
        .iter()
        .map(|body| button(body))
        .collect();
    assert_eq!(buttons, [(LEFT, 1)]);
    assert_eq!(from(&heard, pointer, MOTION).len(), 1);
    server.button(MOUSE, LEFT, false);
    let desk = &mut app.easel.desk;
    let asks = desk.door(&mut server, "zwp_pointer_constraints_v1", 1);
    for (what, x) in [(1, 502.0), (2, 504.0)] {
        let asked = desk.wire.id();
        let args = words(&[asked, win.surface, pointer, 0, 2]);
        desk.wire.send(asks, what, &args);
        server.pointer_by(super::keeping::moved(1.0, 0.0));
        let heard = events(&desk.wire.read(&mut server));
        assert!(from(&heard, asked, 0).is_empty());
        server.pointer_by(super::keeping::moved(1.0, 0.0));
        assert_eq!(server.pointer_spot().x, x);
        desk.wire.send(asked, 0, &[]);
    }
    assert_eq!(server.said(), Vec::<String>::new());
    UNKEYED.with(|unkeyed| unkeyed.set(false));
}

fn region(hand: &mut Hand, parts: &[(u32, [i32; 4])]) -> u32 {
    let compositor = hand.app.easel.desk.compositor;
    let wire = &mut hand.app.easel.desk.wire;
    let region = wire.id();
    wire.send(compositor, 1, &words(&[region]));
    for (opcode, part) in parts {
        wire.send(region, *opcode, &words(&part.map(|number| number as u32)));
    }
    region
}

fn listens(hand: &mut Hand, server: &mut Server, surface: u32, region: u32) -> Heard {
    hand.app.easel.desk.wire.send(surface, 5, &words(&[region]));
    hand.app.easel.commit(surface);
    server.dispatch().unwrap();
    hand.heard(server)
}

const ADD: u32 = 1;
const SUBTRACT: u32 = 2;

#[test]
fn a_subsurface_that_listens_nowhere_lets_the_window_under_it_hear_the_pointer() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-deaf-child");
    let (win, child, _) = with_child(&mut hand, &mut server);
    server.pointer_to(520.0, 290.0);
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(entered(&enter[0]), (child, fixed(20), fixed(20)));
    let nowhere = region(&mut hand, &[]);
    listens(&mut hand, &mut server, child, nowhere);
    hand.app.easel.commit(win.surface);
    server.dispatch().unwrap();
    let heard = hand.heard(&mut server);
    let enter = hand.pointer_heard(&heard, ENTER);
    assert_eq!(enter.len(), 1);
    assert_eq!(entered(&enter[0]), (win.surface, fixed(30), fixed(30)));
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON).len(), 2);
}

#[test]
fn a_window_hears_the_pointer_only_where_it_listens_and_nothing_under_it_hears_instead() {
    let mut server = server();
    server.screens(&screen());
    let mut below = Hand::new(&mut server, "seat-below");
    below.shows(&mut server, 1000, 600);
    let mut hand = Hand::new(&mut server, "seat-hole");
    let win = hand.shows(&mut server, 300, 200);
    below.heard(&mut server);
    let holed = region(
        &mut hand,
        &[
            (ADD, [0, 0, 300, 200]),
            (SUBTRACT, [100, 50, 100, 100]),
            (ADD, [0, 0, 0, -5]),
        ],
    );
    let heard = listens(&mut hand, &mut server, win.surface, holed);
    assert_eq!(hand.pointer_heard(&heard, LEAVE).len(), 1);
    let heard = below.heard(&mut server);
    assert_eq!(below.pointer_heard(&heard, ENTER), Vec::<Vec<u8>>::new());
    for (x, y, hears) in [
        (589.5, 310.0, true),
        (590.0, 310.0, false),
        (689.5, 409.5, false),
        (690.0, 409.5, true),
        (600.0, 410.0, true),
    ] {
        server.pointer_to(500.0, 270.0);
        hand.heard(&mut server);
        server.pointer_to(x, y);
        let heard = hand.heard(&mut server);
        assert_eq!(hand.pointer_heard(&heard, LEAVE).is_empty(), hears);
    }
    server.pointer_to(640.0, 360.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    let heard = below.heard(&mut server);
    assert_eq!(below.pointer_heard(&heard, BUTTON), Vec::<Vec<u8>>::new());
    let heard = listens(&mut hand, &mut server, win.surface, 0);
    assert_eq!(hand.pointer_heard(&heard, ENTER).len(), 1);
}

#[test]
fn the_last_part_that_counts_can_cut_a_hole_and_one_more_makes_the_surface_listen_everywhere() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-last-hole");
    let win = hand.shows(&mut server, 300, 200);
    for (more, hears) in [(0, false), (1, true)] {
        server.pointer_to(10.0, 10.0);
        hand.heard(&mut server);
        let mut parts = vec![(ADD, [0, 0, 300, 200]); super::regions::PARTS - 1];
        parts.push((SUBTRACT, [100, 50, 100, 100]));
        parts.extend(vec![(SUBTRACT, [0, 0, 300, 200]); more]);
        let holed = region(&mut hand, &parts);
        listens(&mut hand, &mut server, win.surface, holed);
        server.pointer_to(640.0, 360.0);
        let heard = hand.heard(&mut server);
        assert_eq!(hand.pointer_heard(&heard, ENTER).len(), usize::from(hears));
    }
}

#[test]
fn a_region_with_too_many_parts_listens_everywhere_and_bach_keeps_no_more_of_them() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "seat-many-parts");
    let win = hand.shows(&mut server, 300, 200);
    for (parts, empty, hears) in [
        (super::regions::PARTS - 1, 1_000, false),
        (super::regions::PARTS, 1_000, false),
        (super::regions::PARTS + 1, 0, true),
        (1_000, 0, true),
    ] {
        server.pointer_to(10.0, 10.0);
        let many = region(&mut hand, &[]);
        for sent in 0..empty + parts {
            let part = words(&[0, 0, u32::from(sent >= empty), 1]);
            hand.app.easel.desk.wire.send(many, ADD, &part);
            if sent % 100 == 0 {
                super::wire::hears_all(&mut server);
            }
        }
        listens(&mut hand, &mut server, win.surface, many);
        super::wire::hears_all(&mut server);
        server.pointer_to(640.0, 360.0);
        let heard = hand.heard(&mut server);
        assert_eq!(hand.pointer_heard(&heard, ENTER).len(), usize::from(hears));
        let shell = server.shell.tops[0].surface.wl_surface().clone();
        let kept = with_states(&shell, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            cached.current().input_region.as_ref().unwrap().rects.len()
        });
        assert_eq!(kept, parts.min(super::regions::PARTS + 1));
    }
    assert_eq!(server.said(), Vec::<String>::new());
}

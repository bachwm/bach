use bach_model::{DeviceId, PlaceId, Point, Size, Spot};

use super::hands::{BUTTON, ENTER, Hand, Heard as AppHeard, LEAVE, LEFT, MOUSE, RIGHT};
use super::keeping::moved;
use super::lifecycle::server;
use super::locking::{Locker, lit as lit_output};
use super::managers::{
    FOCUS, Heard, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, OUTPUT, RENDER_FINISH, SEAT, SEQUENCE,
    SET_POSITION, WINDOW, Wm, of,
};
use super::menus::{drawn, grabbed};
use super::paneled::{Asks, BACKGROUND, BAR, Shelf, clicked};
use super::penned::{draws, hovers, lifts, tablet_comes, touches};
use super::toplevels::{Win, lit};
use super::wire::{error, word, words};
use super::wm_screens::plugged;
use super::*;

const BOARD: DeviceId = DeviceId(2);
const SUPER: u32 = 125;
const Q: u32 = 16;
const SYM_Q: u32 = 0x71;
const LOGO: u32 = 64;

const GET_KEY_BINDING: u32 = 3;
const GET_POINTER_BINDING: u32 = 6;
const OP_START_POINTER: u32 = 7;
const SET_DEFAULT: u32 = 1;
const OP_END: u32 = 8;

const POINTER_ENTER: u32 = 1;
const POINTER_LEAVE: u32 = 2;
const WINDOW_INTERACTION: u32 = 3;
const OP_DELTA: u32 = 4;
const OP_RELEASE: u32 = 5;
const POINTER_MOVED: u32 = 6;
const POINTER_OUTPUT: u32 = 8;
const OP_POSITION: u32 = 9;

const MOVE_REQUESTED: u32 = 10;
const RESIZE_REQUESTED: u32 = 11;
const FULLSCREEN_REQUESTED: u32 = 8;

const ENABLE: u32 = 1;
const PRESSED: u32 = 0;
const RELEASED: u32 = 1;

const MANAGER_STOP: u32 = 0;
const SEAT_DESTROY: u32 = 0;
const INVALID_MODIFIERS: u32 = 5;

const TOPLEVEL_MOVE: u32 = 5;
const TOPLEVEL_RESIZE: u32 = 6;
const TOPLEVEL_SET_FULLSCREEN: u32 = 11;
const BOTTOM_RIGHT: u32 = 10;

const MIDDLE: (f64, f64) = (960.0, 540.0);
const DESKTOP: (f64, f64) = (10.0, 10.0);
const BESIDE: (f64, f64) = (2000.0, 100.0);

struct Desk {
    server: Server,
    hand: Hand,
    win: Win,
    wm: Wm,
    seat: u32,
    window: u32,
}

fn desk() -> Desk {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-mouse");
    let win = hand.shows(&mut server, 400, 300);
    server.pointer_to(MIDDLE.0, MIDDLE.1);
    hand.heard(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(seat, FOCUS, &words(&[window]));
    let mut desk = Desk {
        server,
        hand,
        win,
        wm,
        seat,
        window,
    };
    desk.rounds_end();
    desk.app_heard();
    desk
}

impl Desk {
    fn binds(&mut self, button: u32, mods: u32) -> u32 {
        let binding = self.wm.wire.id();
        self.wm.wire.send(
            self.seat,
            GET_POINTER_BINDING,
            &words(&[binding, button, mods]),
        );
        binding
    }

    fn rounds_end(&mut self) -> Heard {
        let mut heard = self.wm.finish(&mut self.server, MANAGE_FINISH);
        heard.extend(self.wm.finish(&mut self.server, RENDER_FINISH));
        assert!(error(&self.wm.wire.take()).is_none());
        heard
    }

    fn until_quiet(&mut self, mut heard: Heard) -> Heard {
        let mut open = self.wm.says(&heard, MANAGE_START);
        for _ in 0..8 {
            if open == 0 {
                break;
            }
            let more = self.rounds_end();
            open = self.wm.says(&more, MANAGE_START);
            heard.extend(more);
        }
        assert_eq!(open, 0, "each round opens another: {heard:?}");
        heard
    }

    fn all_rounds_end(&mut self) -> Heard {
        let heard = self.wm_heard();
        self.until_quiet(heard)
    }

    fn manage_ends(&mut self) -> Heard {
        let heard = self.wm.finish(&mut self.server, MANAGE_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
        heard
    }

    fn render_ends(&mut self) -> Heard {
        self.wm.finish(&mut self.server, RENDER_FINISH)
    }

    fn app_heard(&mut self) -> AppHeard {
        self.hand.heard(&mut self.server)
    }

    fn app_buttons(&mut self) -> Vec<(u32, u32)> {
        let heard = self.app_heard();
        self.hand
            .pointer_heard(&heard, BUTTON)
            .iter()
            .map(|body| (word(body, 8), word(body, 12)))
            .collect()
    }

    fn wm_heard(&mut self) -> Heard {
        self.wm.heard(&mut self.server)
    }

    fn seat_said(&self, heard: &Heard, opcode: u32) -> Vec<Vec<u8>> {
        of(heard, self.seat, opcode)
    }

    fn super_left_bound(&mut self) -> u32 {
        self.bound(LEFT, LOGO)
    }

    fn right_bound(&mut self) -> u32 {
        self.bound(RIGHT, 0)
    }

    fn bound(&mut self, button: u32, mods: u32) -> u32 {
        let binding = self.binds(button, mods);
        self.wm.wire.send(self.wm.manager, MANAGE_DIRTY, &[]);
        let heard = self.wm_heard();
        assert_eq!(self.wm.says(&heard, MANAGE_START), 1);
        self.wm.wire.send(binding, ENABLE, &[]);
        self.rounds_end();
        binding
    }

    fn drags(&mut self) -> (u32, Heard) {
        let binding = self.super_left_bound();
        self.server.key_from(BOARD, SUPER, true);
        self.server.button(MOUSE, LEFT, true);
        let heard = self.wm_heard();
        assert_eq!(of(&heard, binding, PRESSED).len(), 1);
        assert_eq!(self.wm.says(&heard, MANAGE_START), 1);
        self.wm.wire.send(self.seat, OP_START_POINTER, &[]);
        self.manage_ends();
        let heard = self.render_ends();
        (binding, heard)
    }
}

fn two_screens() -> [Spot; 2] {
    let beside = Spot {
        place: PlaceId(2),
        at: Point { x: 1920, y: 0 },
        size: Size {
            width: 1280,
            height: 720,
        },
    };
    [lit(1920, 1080)[0], beside]
}

fn beside_another() -> (Desk, u32) {
    let mut desk = desk();
    desk.server.screens(&two_screens());
    let heard = desk.wm_heard();
    let output = desk.wm.made(&heard, OUTPUT)[0];
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    (desk, output)
}

fn delta(body: &[u8]) -> (i32, i32) {
    (word(body, 0) as i32, word(body, 4) as i32)
}

#[test]
fn a_bound_button_reaches_the_window_manager_and_not_the_app() {
    let mut desk = desk();
    let binding = desk.super_left_bound();
    desk.server.key_from(BOARD, SUPER, true);
    desk.server.button(MOUSE, LEFT, true);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    assert!(desk.seat_said(&heard, WINDOW_INTERACTION).is_empty());
    desk.server.button(MOUSE, LEFT, false);
    assert!(of(&desk.wm_heard(), binding, RELEASED).is_empty());
    let heard = desk.manage_ends();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    desk.render_ends();
    desk.rounds_end();
    assert!(desk.app_buttons().is_empty());
    desk.server.key_from(BOARD, SUPER, false);
    desk.server.button(MOUSE, LEFT, true);
    assert!(of(&desk.wm_heard(), binding, PRESSED).is_empty());
    assert_eq!(desk.app_buttons(), [(LEFT, 1)]);
}

#[test]
fn a_bar_keeps_the_plain_buttons_pressed_on_it_and_the_wallpaper_does_not() {
    let mut desk = desk();
    let wallpaper = Asks {
        layer: BACKGROUND,
        size: (0, 0),
        edges: 15,
        zone: -1,
        ..BAR
    };
    let mut shelf = Shelf::new(&mut desk.server, "wm-shelf");
    shelf.shows(&mut desk.server, wallpaper);
    shelf.shows(&mut desk.server, BAR);
    desk.all_rounds_end();
    let plain = desk.bound(LEFT, 0);
    let held = desk.super_left_bound();
    let presses = |desk: &mut Desk, binding: u32| {
        desk.server.button(MOUSE, LEFT, true);
        desk.server.button(MOUSE, LEFT, false);
        let heard = desk.all_rounds_end();
        of(&heard, binding, PRESSED).len()
    };
    desk.server.pointer_to(500.0, 10.0);
    desk.all_rounds_end();
    shelf.hand.heard(&mut desk.server);
    assert_eq!(presses(&mut desk, plain), 0);
    let heard = shelf.hand.heard(&mut desk.server);
    assert_eq!(shelf.hand.pointer_heard(&heard, BUTTON).len(), 2);
    desk.server.key_from(BOARD, SUPER, true);
    assert_eq!(presses(&mut desk, held), 1);
    desk.server.key_from(BOARD, SUPER, false);
    desk.server.pointer_to(10.0, 1000.0);
    desk.all_rounds_end();
    shelf.hand.heard(&mut desk.server);
    assert_eq!(presses(&mut desk, plain), 1);
    assert_eq!(clicked(&mut shelf.hand, &mut desk.server), 0);
}

fn opens_a_menu(desk: &mut Desk, serial: u32) {
    let positioner = desk.hand.app.positioner((100, 100), (0, 0), true);
    let menu = desk.hand.app.unsaid_menu(desk.win.xdg, positioner);
    grabbed(&mut desk.hand, &menu, serial);
    let told = desk.app_heard();
    drawn(&mut desk.hand, &told, &menu);
    desk.app_heard();
    assert_eq!(desk.server.hands.input().menus().len(), 1);
}

#[test]
fn a_plain_button_closes_an_open_menu_before_a_binding_hears_it() {
    let mut desk = desk();
    let serial = pressed(&mut desk);
    desk.server.button(MOUSE, LEFT, false);
    let plain = desk.bound(LEFT, 0);
    opens_a_menu(&mut desk, serial);
    desk.server.pointer_to(1900.0, 1060.0);
    desk.all_rounds_end();
    for heard_by_the_binding in [0, 1] {
        desk.server.button(MOUSE, LEFT, true);
        desk.server.button(MOUSE, LEFT, false);
        let heard = desk.all_rounds_end();
        assert_eq!(of(&heard, plain, PRESSED).len(), heard_by_the_binding);
        assert!(desk.server.hands.input().menus().is_empty());
    }
}

#[test]
fn a_button_binding_with_modifiers_bach_does_not_know_lets_the_window_manager_go() {
    let mut desk = desk();
    desk.binds(LEFT, 2);
    let heard = desk.wm.wire.read(&mut desk.server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(INVALID_MODIFIERS));
}

#[test]
fn a_click_that_reaches_a_window_is_told_once_in_the_next_manage_round() {
    let mut desk = desk();
    desk.server.button(MOUSE, LEFT, true);
    desk.server.button(MOUSE, LEFT, false);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(
        desk.seat_said(&heard, WINDOW_INTERACTION),
        [words(&[desk.window])]
    );
    desk.server.button(MOUSE, LEFT, true);
    desk.server.button(MOUSE, LEFT, false);
    desk.server.button(MOUSE, LEFT, true);
    desk.server.button(MOUSE, LEFT, false);
    assert_eq!(
        desk.app_buttons(),
        [
            (LEFT, 1),
            (LEFT, 0),
            (LEFT, 1),
            (LEFT, 0),
            (LEFT, 1),
            (LEFT, 0)
        ]
    );
    let heard = desk.rounds_end();
    assert_eq!(
        desk.seat_said(&heard, WINDOW_INTERACTION),
        [words(&[desk.window])]
    );
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, WINDOW_INTERACTION).is_empty());
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.rounds_end();
    desk.server.button(MOUSE, RIGHT, true);
    desk.server.button(MOUSE, RIGHT, false);
    let heard = desk.wm_heard();
    assert!(desk.seat_said(&heard, WINDOW_INTERACTION).is_empty());
}

#[test]
fn the_window_manager_hears_the_pointer_enter_and_leave_its_windows() {
    let mut desk = desk();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(desk.seat_said(&heard, POINTER_LEAVE).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_ENTER).is_empty());
    desk.rounds_end();
    desk.server.pointer_to(MIDDLE.0, MIDDLE.1);
    desk.server.pointer_to(MIDDLE.0 + 1.0, MIDDLE.1);
    let heard = desk.wm_heard();
    assert_eq!(
        desk.seat_said(&heard, POINTER_ENTER),
        [words(&[desk.window])]
    );
    assert_eq!(desk.seat_said(&heard, POINTER_MOVED).len(), 1);
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, POINTER_ENTER).is_empty());
    desk.server.pointer_to(MIDDLE.0 + 2.0, MIDDLE.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_window_that_comes_under_a_still_pointer_is_told_until_the_pointer_moves_as_only_entered() {
    let mut desk = desk();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.wm_heard();
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let (x, y) = (DESKTOP.0 as i32 - 10, DESKTOP.1 as i32 - 10);
    let node = desk.wm.node(desk.window);
    desk.wm.wire.send(
        node,
        SET_POSITION,
        &words(&[x.cast_unsigned(), y.cast_unsigned()]),
    );
    let heard = desk.wm.finish(&mut desk.server, RENDER_FINISH);
    let entered = [words(&[desk.window])];
    assert_eq!(desk.seat_said(&heard, POINTER_ENTER), entered);
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
    desk.rounds_end();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.server.pointer_by(moved(0.001, 0.0));
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 0);
    desk.server.pointer_to(DESKTOP.0 + 1.0, DESKTOP.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert!(desk.seat_said(&heard, POINTER_ENTER).is_empty());
    assert_eq!(desk.seat_said(&heard, POINTER_MOVED).len(), 1);
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
}

#[test]
fn what_the_pointer_did_before_a_bound_button_is_told_before_it_also_while_a_round_is_open() {
    let mut desk = desk();
    let binding = desk.super_left_bound();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.wm_heard();
    desk.rounds_end();
    desk.server.key_from(BOARD, SUPER, true);
    desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
    desk.wm_heard();
    desk.manage_ends();
    desk.server.pointer_to(MIDDLE.0, MIDDLE.1);
    assert!(desk.wm_heard().is_empty());
    desk.server.button(MOUSE, LEFT, true);
    let heard = desk.wm_heard();
    let told: Vec<(u32, u32)> = heard.iter().map(|(from, code, _)| (*from, *code)).collect();
    let seat = desk.seat;
    let wanted = [
        (seat, POINTER_ENTER),
        (seat, POINTER_MOVED),
        (binding, PRESSED),
    ];
    assert_eq!(told, wanted);
    let heard = desk.render_ends();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert!(desk.seat_said(&heard, POINTER_ENTER).is_empty());
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
}

#[test]
fn a_move_and_a_press_before_a_bound_button_are_told_before_it_and_the_release_tells_no_move() {
    let mut desk = desk();
    let binding = desk.right_bound();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.wm_heard();
    desk.manage_ends();
    desk.server.pointer_to(MIDDLE.0, MIDDLE.1);
    desk.server.button(MOUSE, LEFT, true);
    assert!(desk.wm_heard().is_empty());
    desk.server.button(MOUSE, RIGHT, true);
    let heard = desk.wm_heard();
    let told: Vec<(u32, u32)> = heard.iter().map(|(from, code, _)| (*from, *code)).collect();
    let seat = desk.seat;
    let hands = [POINTER_ENTER, POINTER_MOVED, WINDOW_INTERACTION].map(|code| (seat, code));
    assert_eq!(told[..3], hands);
    assert_eq!(told[3..], [(binding, PRESSED)]);
    let mut heard = desk.render_ends();
    desk.server.button(MOUSE, RIGHT, false);
    desk.server.button(MOUSE, LEFT, false);
    heard.extend(desk.rounds_end());
    heard.extend(desk.rounds_end());
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
}

#[test]
fn a_pen_over_a_window_is_no_move_of_the_hand_and_its_touch_is_a_click() {
    let mut desk = desk();
    tablet_comes(&mut desk.server);
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.all_rounds_end();
    hovers(&mut desk.server, (0.5, 0.5));
    hovers(&mut desk.server, (0.53125, 0.5));
    let heard = desk.all_rounds_end();
    assert_eq!(desk.seat_said(&heard, POINTER_ENTER).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
    assert!(desk.seat_said(&heard, WINDOW_INTERACTION).is_empty());
    touches(&mut desk.server, (0.53125, 0.5));
    let heard = desk.all_rounds_end();
    assert_eq!(desk.seat_said(&heard, WINDOW_INTERACTION).len(), 1);
    lifts(&mut desk.server, (0.53125, 0.5));
    let heard = desk.all_rounds_end();
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
    assert_eq!(desk.app_buttons(), [(LEFT, 1), (LEFT, 0)]);
}

#[test]
fn a_pen_moves_a_window_as_the_mouse_does() {
    let mut desk = desk();
    tablet_comes(&mut desk.server);
    hovers(&mut desk.server, (0.5, 0.5));
    desk.all_rounds_end();
    let binding = desk.super_left_bound();
    desk.server.key_from(BOARD, SUPER, true);
    touches(&mut desk.server, (0.5, 0.5));
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.rounds_end();
    draws(&mut desk.server, (0.53125, 0.5));
    let heard = desk.rounds_end();
    let told = desk.seat_said(&heard, OP_DELTA);
    assert_eq!(delta(told.last().unwrap()), (60, 0));
    lifts(&mut desk.server, (0.53125, 0.5));
    let mut heard = desk.wm_heard();
    heard.extend(desk.rounds_end());
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
    assert!(desk.app_buttons().is_empty());
}

#[test]
fn a_pen_that_moves_a_window_stays_on_its_monitor_whichever_one_is_in_use() {
    let (mut desk, second) = beside_another();
    tablet_comes(&mut desk.server);
    desk.super_left_bound();
    desk.server.key_from(BOARD, SUPER, true);
    touches(&mut desk.server, (0.5, 0.5));
    desk.wm_heard();
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.wm.wire.send(second, SET_DEFAULT, &[]);
    desk.rounds_end();
    draws(&mut desk.server, (0.53125, 0.5));
    assert_eq!(stands(&desk), (1020.0, 540.0));
    lifts(&mut desk.server, (0.53125, 0.5));
    let heard = desk.rounds_end();
    desk.until_quiet(heard);
    hovers(&mut desk.server, (0.5, 0.5));
    assert_eq!(stands(&desk), (2560.0, 360.0));
}

#[test]
fn a_window_manager_that_takes_over_is_told_the_window_under_the_pointer_in_its_first_round() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-mouse-first");
    hand.shows(&mut server, 400, 300);
    server.pointer_to(MIDDLE.0, MIDDLE.1);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    assert_eq!(of(&heard, seat, POINTER_ENTER), [words(&[window])]);
    assert!(of(&heard, seat, POINTER_LEAVE).is_empty());
    let mut heard = wm.finish(&mut server, MANAGE_FINISH);
    heard.extend(wm.finish(&mut server, RENDER_FINISH));
    heard.extend(wm.heard(&mut server));
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_window_that_closes_under_the_pointer_is_left_without_a_word() {
    let mut desk = desk();
    let top = desk.win.top;
    desk.hand.app.easel.desk.wire.send(top, 0, &[]);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(of(&heard, desk.window, 0).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_LEAVE).is_empty());
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, POINTER_LEAVE).is_empty());
    assert!(desk.seat_said(&heard, POINTER_ENTER).is_empty());
}

#[test]
fn a_drag_keeps_the_pointer_from_the_apps_and_tells_how_far_it_went_and_when_it_was_let_go() {
    let mut desk = desk();
    let (binding, heard) = desk.drags();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(desk.seat_said(&heard, POINTER_LEAVE).len(), 1);
    let heard = desk.app_heard();
    assert_eq!(desk.hand.pointer_heard(&heard, LEAVE).len(), 1);
    desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1 - 20.0);
    let heard = desk.rounds_end();
    let deltas: Vec<(i32, i32)> = desk
        .seat_said(&heard, OP_DELTA)
        .iter()
        .map(|body| delta(body))
        .collect();
    assert_eq!(deltas, [(50, -20)]);
    let places: Vec<(i32, i32)> = desk
        .seat_said(&heard, OP_POSITION)
        .iter()
        .map(|body| delta(body))
        .collect();
    assert_eq!(places, [units((MIDDLE.0 + 50.0, MIDDLE.1 - 20.0))]);
    assert!(desk.seat_said(&heard, OP_RELEASE).is_empty());
    desk.server.button(MOUSE, RIGHT, true);
    desk.server.button(MOUSE, RIGHT, false);
    assert!(desk.app_buttons().is_empty());
    desk.server.button(MOUSE, LEFT, false);
    let mut heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    heard.extend(desk.rounds_end());
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
    assert!(desk.seat_said(&heard, OP_DELTA).is_empty());
    desk.wm.wire.send(desk.seat, OP_END, &[]);
    desk.manage_ends();
    let heard = desk.app_heard();
    assert_eq!(desk.hand.pointer_heard(&heard, ENTER).len(), 1);
    let heard = desk.render_ends();
    assert_eq!(
        desk.seat_said(&heard, POINTER_ENTER),
        [words(&[desk.window])]
    );
    assert!(desk.seat_said(&heard, OP_RELEASE).is_empty());
    desk.rounds_end();
    desk.server.key_from(BOARD, SUPER, false);
    desk.server.button(MOUSE, LEFT, true);
    assert_eq!(desk.app_buttons(), [(LEFT, 1)]);
}

fn units(place: (f64, f64)) -> (i32, i32) {
    (place.0.floor() as i32, place.1.floor() as i32)
}

#[test]
fn a_drag_is_let_go_where_the_last_button_went_up_and_not_where_the_pointer_went_after_it() {
    let mut desk = desk();
    let (binding, _) = desk.drags();
    desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1);
    desk.server.button(MOUSE, LEFT, false);
    desk.server.pointer_to(MIDDLE.0 + 400.0, MIDDLE.1 + 9.0);
    let mut heard = desk.wm_heard();
    for _ in 0..3 {
        if desk.seat_said(&heard, OP_RELEASE).is_empty() {
            heard.extend(desk.rounds_end());
        }
    }
    assert_eq!(of(&heard, binding, RELEASED).len(), 1, "{heard:?}");
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1, "{heard:?}");
    desk.server.pointer_to(MIDDLE.0 + 700.0, MIDDLE.1);
    heard.extend(desk.rounds_end());
    let told = |opcode: u32| -> Vec<(i32, i32)> {
        let said = desk.seat_said(&heard, opcode);
        said.iter().map(|body| delta(body)).collect()
    };
    assert_eq!(told(OP_DELTA), [(50, 0)]);
    assert_eq!(told(OP_POSITION), [units((MIDDLE.0 + 50.0, MIDDLE.1))]);
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
}

fn way_told(desk: &Desk, heard: &Heard) -> [Vec<(i32, i32)>; 2] {
    [OP_POSITION, OP_DELTA].map(|opcode| {
        let said = desk.seat_said(heard, opcode);
        said.iter().map(|body| delta(body)).collect()
    })
}

fn screen_goes_right(desk: &mut Desk, by: i32) {
    let [mut spot] = lit(1920, 1080);
    spot.at.x += by;
    desk.server.screens(&[spot]);
}

#[test]
fn a_drag_let_go_on_a_screen_that_then_moves_ends_at_the_same_place_of_that_screen() {
    let mut desk = desk();
    desk.drags();
    desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1);
    let heard = desk.rounds_end();
    let place = units((MIDDLE.0 + 50.0, MIDDLE.1));
    assert_eq!(way_told(&desk, &heard), [[place], [(50, 0)]]);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.server.button(MOUSE, LEFT, false);
    screen_goes_right(&mut desk, 300);
    desk.server.pointer_to(MIDDLE.0, MIDDLE.1 + 90.0);
    let mut heard = desk.wm_heard();
    assert!(desk.seat_said(&heard, OP_RELEASE).is_empty());
    heard.extend(desk.rounds_end());
    let moved = (place.0 + 300, place.1);
    assert_eq!(way_told(&desk, &heard), [vec![moved], vec![]]);
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
}

#[test]
fn a_screen_that_takes_the_pointer_along_is_no_way_of_the_drag() {
    let mut desk = desk();
    desk.drags();
    desk.rounds_end();
    desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1);
    screen_goes_right(&mut desk, 300);
    desk.server.pointer_to(MIDDLE.0 + 360.0, MIDDLE.1);
    let mut heard = desk.wm_heard();
    heard.extend(desk.rounds_end());
    let [places, ways] = way_told(&desk, &heard);
    assert_eq!(places.last(), Some(&units((MIDDLE.0 + 360.0, MIDDLE.1))));
    assert_eq!(ways.last(), Some(&(60, 0)));
}

#[test]
fn a_drag_ended_and_started_in_one_round_is_a_new_one() {
    let mut desk = desk();
    let (_, heard) = desk.drags();
    desk.until_quiet(heard);
    desk.server.button(MOUSE, LEFT, false);
    let heard = desk.wm_heard();
    let heard = desk.until_quiet(heard);
    assert_eq!(of(&heard, desk.seat, OP_RELEASE).len(), 1);
    desk.server.button(MOUSE, LEFT, true);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.wm.wire.send(desk.seat, OP_END, &[]);
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    let heard = desk.until_quiet(heard);
    assert_eq!(way_told(&desk, &heard), [vec![units(MIDDLE)], vec![]]);
    assert!(of(&heard, desk.seat, OP_RELEASE).is_empty());
    desk.server.pointer_to(MIDDLE.0 + 3.0, MIDDLE.1);
    desk.server.button(MOUSE, LEFT, false);
    let heard = desk.wm_heard();
    let heard = desk.until_quiet(heard);
    assert_eq!(way_told(&desk, &heard)[1], [(3, 0)]);
    assert_eq!(of(&heard, desk.seat, OP_RELEASE).len(), 1);
}

#[test]
fn a_drag_that_ended_is_told_before_what_the_app_asked_after_it() {
    let mut desk = desk();
    desk.server.button(MOUSE, LEFT, true);
    desk.app_heard();
    desk.wm_heard();
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.manage_ends();
    let heard = desk.render_ends();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1);
    desk.server.button(MOUSE, LEFT, false);
    let top = desk.win.top;
    let wire = &mut desk.hand.app.easel.desk.wire;
    wire.send(top, TOPLEVEL_SET_FULLSCREEN, &words(&[0]));
    desk.app_heard();
    assert!(desk.wm_heard().is_empty());
    let heard = desk.rounds_end();
    let wanted = [
        (desk.seat, OP_POSITION),
        (desk.seat, OP_DELTA),
        (desk.seat, OP_RELEASE),
        (desk.window, FULLSCREEN_REQUESTED),
    ];
    let said: Vec<(u32, u32)> = heard
        .iter()
        .map(|(from, opcode, _)| (*from, *opcode))
        .filter(|one| wanted.contains(one))
        .collect();
    assert_eq!(said, wanted);
}

#[test]
fn the_way_of_a_drag_is_told_before_a_binding_unless_the_screens_changed_too() {
    for screens_change in [false, true] {
        let mut desk = desk();
        let click = desk.bound(RIGHT, LOGO);
        let (_, heard) = desk.drags();
        assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
        desk.server.pointer_to(MIDDLE.0 + 50.0, MIDDLE.1);
        if screens_change {
            screen_goes_right(&mut desk, 300);
        }
        desk.server.button(MOUSE, RIGHT, true);
        let heard = desk.wm_heard();
        let said: Vec<(u32, u32)> = heard
            .iter()
            .filter(|(from, _, _)| *from == desk.seat || *from == click)
            .map(|(from, opcode, _)| (*from, *opcode))
            .collect();
        let [position, way] = [OP_POSITION, OP_DELTA].map(|opcode| (desk.seat, opcode));
        let pressed = (click, PRESSED);
        if screens_change {
            assert_eq!(said, [pressed]);
        } else {
            assert_eq!(said, [position, way, pressed]);
        }
        let heard = desk.rounds_end();
        let (x, y) = units((MIDDLE.0 + 350.0, MIDDLE.1));
        let later = if screens_change {
            [vec![(x, y)], vec![(50, 0)]]
        } else {
            [vec![], vec![]]
        };
        assert_eq!(way_told(&desk, &heard), later);
    }
}

#[test]
fn a_drag_started_while_an_app_holds_a_button_lets_it_go_for_the_app() {
    let mut desk = desk();
    desk.server.button(MOUSE, RIGHT, true);
    assert_eq!(desk.app_buttons(), [(RIGHT, 1)]);
    desk.wm_heard();
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.manage_ends();
    assert_eq!(desk.app_buttons(), [(RIGHT, 0)]);
    desk.render_ends();
    desk.server.button(MOUSE, RIGHT, false);
    assert!(desk.app_buttons().is_empty());
    let mut heard = desk.wm_heard();
    heard.extend(desk.rounds_end());
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
}

#[test]
fn a_drag_asked_for_outside_a_manage_round_lets_the_window_manager_go() {
    let mut desk = desk();
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    let heard = desk.wm.wire.read(&mut desk.server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(SEQUENCE));
    let heard = desk.app_heard();
    assert!(desk.hand.pointer_heard(&heard, LEAVE).is_empty());
}

#[test]
fn a_window_manager_that_goes_during_a_drag_gives_the_pointer_back_to_the_apps() {
    let mut desk = desk();
    desk.drags();
    desk.app_heard();
    desk.wm.finish(&mut desk.server, MANAGER_STOP);
    let heard = desk.app_heard();
    assert_eq!(desk.hand.pointer_heard(&heard, ENTER).len(), 1);
    desk.server.key_from(BOARD, SUPER, false);
    desk.server.button(MOUSE, LEFT, false);
    desk.server.button(MOUSE, LEFT, true);
    assert_eq!(desk.app_buttons(), [(LEFT, 1)]);
}

#[test]
fn an_app_s_request_to_be_moved_or_resized_is_passed_on_only_for_a_press_it_heard() {
    let mut desk = desk();
    desk.server.button(MOUSE, LEFT, true);
    let heard = desk.app_heard();
    let pressed = desk.hand.pointer_heard(&heard, BUTTON);
    let serial = word(&pressed[0], 0);
    desk.rounds_end();
    let wire = &mut desk.hand.app.easel.desk.wire;
    wire.send(
        desk.win.top,
        TOPLEVEL_MOVE,
        &words(&[desk.hand.seat, serial + 1000]),
    );
    let heard = desk.wm_heard();
    assert!(of(&heard, desk.window, MOVE_REQUESTED).is_empty());
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 0);
    let wire = &mut desk.hand.app.easel.desk.wire;
    wire.send(
        desk.win.top,
        TOPLEVEL_MOVE,
        &words(&[desk.hand.seat, serial]),
    );
    let heard = desk.wm_heard();
    assert_eq!(
        of(&heard, desk.window, MOVE_REQUESTED),
        [words(&[desk.seat])]
    );
    desk.rounds_end();
    let wire = &mut desk.hand.app.easel.desk.wire;
    wire.send(
        desk.win.top,
        TOPLEVEL_RESIZE,
        &words(&[desk.hand.seat, serial, BOTTOM_RIGHT]),
    );
    let heard = desk.wm_heard();
    assert_eq!(
        of(&heard, desk.window, RESIZE_REQUESTED),
        [words(&[desk.seat, BOTTOM_RIGHT])]
    );
}

#[test]
fn a_mouse_unplugged_during_a_drag_releases_its_binding_and_tells_the_release() {
    let mut desk = desk();
    let (binding, _) = desk.drags();
    desk.server.device_gone(MOUSE);
    let mut heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    heard.extend(desk.rounds_end());
    assert_eq!(desk.seat_said(&heard, OP_RELEASE).len(), 1);
}

#[test]
fn a_console_switch_lets_go_of_every_button_so_the_next_press_is_heard() {
    let mut desk = desk();
    let binding = desk.super_left_bound();
    desk.server.button(MOUSE, RIGHT, true);
    assert_eq!(desk.app_buttons(), [(RIGHT, 1)]);
    desk.server.key_from(BOARD, SUPER, true);
    desk.server.button(MOUSE, LEFT, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.rounds_end();
    desk.server.hands_away();
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    desk.rounds_end();
    desk.rounds_end();
    assert_eq!(desk.app_buttons(), [(RIGHT, 0)]);
    desk.server.button(MOUSE, RIGHT, true);
    assert_eq!(desk.app_buttons(), [(RIGHT, 1)]);
}

#[test]
fn a_seat_destroyed_with_a_drag_staged_leaves_the_pointer_with_the_apps() {
    let mut desk = desk();
    desk.server.button(MOUSE, LEFT, true);
    desk.server.button(MOUSE, LEFT, false);
    desk.app_heard();
    desk.wm_heard();
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.wm.wire.send(desk.seat, SEAT_DESTROY, &[]);
    desk.manage_ends();
    desk.render_ends();
    let heard = desk.app_heard();
    assert!(desk.hand.pointer_heard(&heard, LEAVE).is_empty());
    desk.server.button(MOUSE, LEFT, true);
    assert_eq!(desk.app_buttons(), [(LEFT, 1)]);
}

fn pressed(desk: &mut Desk) -> u32 {
    desk.server.button(MOUSE, LEFT, true);
    let heard = desk.app_heard();
    word(&desk.hand.pointer_heard(&heard, BUTTON)[0], 0)
}

fn asks(desk: &mut Desk, win: Win, serial: u32, opcode: u32, more: &[u32]) {
    let mut asked = vec![desk.hand.seat, serial];
    asked.extend(more);
    let wire = &mut desk.hand.app.easel.desk.wire;
    wire.send(win.top, opcode, &words(&asked));
}

fn locks_for_a_moment(desk: &mut Desk) {
    desk.server.offers_lock();
    desk.server.screens_and_outputs(None, Some(&[lit_output()]));
    Locker::new(&mut desk.server, "wm-mouse-locker").unlocks(&mut desk.server);
}

fn locked(desk: &mut Desk) -> Locker {
    desk.server.offers_lock();
    desk.server.screens_and_outputs(None, Some(&[lit_output()]));
    let locker = Locker::new(&mut desk.server, "wm-mouse-locked");
    desk.server.lock_shown();
    assert!(desk.server.locked());
    locker
}

fn unlocked(desk: &mut Desk, mut locker: Locker) {
    locker.unlocks(&mut desk.server);
    assert!(!desk.server.locked());
}

fn lets_go(desk: &mut Desk) {
    desk.server.button(MOUSE, LEFT, false);
}

#[test]
fn a_request_to_be_moved_or_resized_made_before_the_first_commit_is_ignored() {
    for round_open in [false, true] {
        let mut desk = desk();
        let serial = pressed(&mut desk);
        let mut heard = desk.wm_heard();
        assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
        if !round_open {
            desk.rounds_end();
        }
        let torn = desk.hand.app.window();
        asks(&mut desk, torn, serial, TOPLEVEL_MOVE, &[]);
        asks(&mut desk, torn, serial, TOPLEVEL_RESIZE, &[BOTTOM_RIGHT]);
        desk.app_heard();
        assert!(desk.wm_heard().is_empty());
        desk.hand.app.easel.commit(torn.surface);
        desk.app_heard();
        heard.extend(desk.wm_heard());
        if round_open {
            heard.extend(desk.rounds_end());
        }
        let window = desk.wm.made(&heard, WINDOW)[0];
        assert!(of(&heard, window, MOVE_REQUESTED).is_empty());
        assert!(of(&heard, window, RESIZE_REQUESTED).is_empty());
    }
}

#[test]
fn a_lock_takes_back_a_request_to_be_moved_that_waits_beside_a_release() {
    let mut desk = desk();
    let binding = desk.right_bound();
    let serial = pressed(&mut desk);
    desk.wm_heard();
    desk.rounds_end();
    desk.server.button(MOUSE, RIGHT, true);
    desk.server.button(MOUSE, RIGHT, false);
    let win = desk.win;
    asks(&mut desk, win, serial, TOPLEVEL_MOVE, &[]);
    desk.app_heard();
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    assert!(of(&heard, binding, RELEASED).is_empty());
    locks_for_a_moment(&mut desk);
    let mut heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    heard.extend(desk.rounds_end());
    assert!(of(&heard, desk.window, MOVE_REQUESTED).is_empty());
}

fn clicks_the_bound_button(desk: &mut Desk) {
    desk.server.button(MOUSE, RIGHT, true);
}

#[test]
fn a_request_to_be_moved_made_after_the_first_commit_comes_with_a_window_that_waits() {
    let cases = [
        (lets_go as fn(&mut Desk), 1),
        (locks_for_a_moment, 0),
        (clicks_the_bound_button, 1),
    ];
    for (happens, wanted) in cases {
        let mut desk = desk();
        desk.right_bound();
        let serial = pressed(&mut desk);
        desk.wm_heard();
        let torn = desk.hand.app.window();
        desk.hand.app.easel.commit(torn.surface);
        asks(&mut desk, torn, serial, TOPLEVEL_MOVE, &[]);
        asks(&mut desk, torn, serial, TOPLEVEL_RESIZE, &[0]);
        desk.app_heard();
        happens(&mut desk);
        let mut heard = desk.wm_heard();
        heard.extend(desk.rounds_end());
        let window = desk.wm.made(&heard, WINDOW)[0];
        assert_eq!(of(&heard, window, MOVE_REQUESTED).len(), wanted);
        assert!(of(&heard, window, RESIZE_REQUESTED).is_empty());
    }
}

#[test]
fn the_window_manager_hears_of_a_bare_screen_only_when_the_pointer_was_moved_onto_it() {
    let (mut desk, output) = beside_another();
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(desk.seat_said(&heard, POINTER_LEAVE).len(), 1);
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    desk.rounds_end();
    desk.server.pointer_by(moved(5.0, 5.0));
    assert!(desk.wm_heard().is_empty());
    desk.server.screens(&lit(1920, 1080));
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    let heard = desk.rounds_end();
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT).len(), 1);
    assert_ne!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    desk.rounds_end();
    desk.server.pointer_to(MIDDLE.0, MIDDLE.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_MOVED).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    desk.rounds_end();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT).len(), 1);
}

#[test]
fn a_screen_not_told_as_there_yet_counts_from_the_first_move_after_it_was() {
    for held in [false, true] {
        let mut desk = desk();
        let binding = desk.right_bound();
        if held {
            plugged(&mut desk.server, &two_screens(), &[], None);
            desk.all_rounds_end();
            plugged(&mut desk.server, &lit(1920, 1080), &[2], None);
            desk.all_rounds_end();
        }
        desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
        desk.wm_heard();
        desk.manage_ends();
        plugged(&mut desk.server, &two_screens(), &[], None);
        desk.server.pointer_to(BESIDE.0, BESIDE.1);
        desk.server.button(MOUSE, RIGHT, true);
        let mut heard = desk.wm_heard();
        assert_eq!(of(&heard, binding, PRESSED).len(), 1);
        heard.extend(desk.render_ends());
        heard.extend(desk.rounds_end());
        assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
        desk.all_rounds_end();
        desk.server.pointer_by(moved(5.0, 5.0));
        let heard = desk.wm_heard();
        assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT).len(), 1, "{held}");
    }
}

#[test]
fn a_screen_that_went_dark_in_its_spot_is_not_told_before_a_binding() {
    for moved_before in [true, false] {
        let (mut desk, _) = beside_another();
        let binding = desk.right_bound();
        desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
        desk.wm_heard();
        desk.manage_ends();
        if moved_before {
            desk.server.pointer_to(BESIDE.0, BESIDE.1);
        }
        plugged(&mut desk.server, &two_screens(), &[2], None);
        if !moved_before {
            desk.server.pointer_to(BESIDE.0, BESIDE.1);
        }
        assert_eq!(desk.server.pointer_on(), Some(PlaceId(2)));
        desk.server.button(MOUSE, RIGHT, true);
        let mut heard = desk.wm_heard();
        assert_eq!(of(&heard, binding, PRESSED).len(), 1);
        heard.extend(desk.render_ends());
        heard.extend(desk.rounds_end());
        assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    }
}

#[test]
fn a_bare_screen_is_told_right_before_the_binding_that_was_used_on_it() {
    let (mut desk, output) = beside_another();
    let binding = desk.right_bound();
    desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
    desk.wm_heard();
    desk.manage_ends();
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    assert!(desk.wm_heard().is_empty());
    desk.server.button(MOUSE, RIGHT, true);
    let heard = desk.wm_heard();
    let told: Vec<(u32, u32)> = heard.iter().map(|(from, code, _)| (*from, *code)).collect();
    let seat = desk.seat;
    let wanted = [
        (seat, POINTER_LEAVE),
        (seat, POINTER_OUTPUT),
        (binding, PRESSED),
    ];
    assert_eq!(told, wanted);
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    let mut heard = desk.render_ends();
    heard.extend(desk.rounds_end());
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
}

#[test]
fn a_bare_screen_reached_with_a_button_held_or_a_menu_open_is_told_when_that_ends() {
    for with_a_menu in [false, true] {
        let (mut desk, output) = beside_another();
        let serial = pressed(&mut desk);
        if with_a_menu {
            desk.server.button(MOUSE, LEFT, false);
            opens_a_menu(&mut desk, serial);
        }
        desk.server.pointer_to(BESIDE.0, BESIDE.1);
        let heard = desk.all_rounds_end();
        assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
        if with_a_menu {
            desk.server.button(MOUSE, LEFT, true);
        }
        desk.server.button(MOUSE, LEFT, false);
        assert!(desk.server.hands.input().menus().is_empty());
        let heard = desk.wm_heard();
        assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    }
}

#[test]
fn a_bare_screen_reached_during_a_drag_is_told_with_the_first_move_after_it() {
    let (mut desk, output) = beside_another();
    desk.drags();
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    desk.server.button(MOUSE, LEFT, false);
    let mut heard = desk.wm_heard();
    desk.wm.wire.send(desk.seat, OP_END, &[]);
    heard.extend(desk.rounds_end());
    heard.extend(desk.rounds_end());
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    desk.server.pointer_by(moved(5.0, 5.0));
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
}

#[test]
fn a_lock_does_not_make_the_pointer_arrive_anew_on_the_screen_where_it_was() {
    let (mut desk, output) = beside_another();
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    desk.rounds_end();
    let locker = locked(&mut desk);
    unlocked(&mut desk, locker);
    desk.server.pointer_by(moved(5.0, 5.0));
    let heard = desk.all_rounds_end();
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
}

#[test]
fn a_move_onto_a_bare_screen_while_the_session_is_locked_does_not_count() {
    let (mut desk, output) = beside_another();
    let locker = locked(&mut desk);
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    desk.server.pointer_by(moved(5.0, 5.0));
    let mut heard = desk.all_rounds_end();
    unlocked(&mut desk, locker);
    heard.extend(desk.all_rounds_end());
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
    desk.server.pointer_by(moved(5.0, 5.0));
    let heard = desk.wm_heard();
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
}

const POINTER_TO_WINDOW: u32 = 11;
const POINTER_TO_OUTPUT: u32 = 12;

fn asks_to_bring(desk: &mut Desk, opcode: u32, to: u32) {
    desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
    desk.wm_heard();
    desk.manage_ends();
    desk.wm.wire.send(desk.seat, opcode, &words(&[to]));
}

fn brings(desk: &mut Desk, opcode: u32, to: u32) -> Heard {
    asks_to_bring(desk, opcode, to);
    let heard = desk.render_ends();
    let heard = desk.until_quiet(heard);
    assert!(error(&desk.wm.wire.take()).is_none());
    heard
}

fn stands(desk: &Desk) -> (f64, f64) {
    let spot = desk.server.pointer_spot();
    (spot.x.floor(), spot.y.floor())
}

#[test]
fn a_pointer_the_window_manager_brings_onto_a_window_enters_the_app_and_is_no_move_of_the_hand() {
    let mut desk = desk();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.all_rounds_end();
    desk.app_heard();
    let window = desk.window;
    let heard = brings(&mut desk, POINTER_TO_WINDOW, window);
    assert_eq!(stands(&desk), (MIDDLE.0 - 1.0, MIDDLE.1 - 1.0));
    let entered = [words(&[desk.window])];
    assert_eq!(desk.seat_said(&heard, POINTER_ENTER), entered);
    assert!(desk.seat_said(&heard, POINTER_MOVED).is_empty());
    let heard = desk.app_heard();
    assert_eq!(desk.hand.pointer_heard(&heard, ENTER).len(), 1);
    desk.server.pointer_by(moved(2.0, 0.0));
    let heard = desk.all_rounds_end();
    assert_eq!(desk.seat_said(&heard, POINTER_MOVED).len(), 1);
}

#[test]
fn a_pointer_brought_onto_an_empty_screen_stands_in_its_middle_and_did_not_arrive_by_hand() {
    let (mut desk, output) = beside_another();
    let heard = brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), (2560.0, 360.0));
    assert_eq!(desk.seat_said(&heard, POINTER_LEAVE).len(), 1);
    assert!(desk.seat_said(&heard, POINTER_OUTPUT).is_empty());
}

#[test]
fn a_pointer_is_not_brought_while_a_button_is_held_or_the_session_is_locked() {
    let (mut desk, output) = beside_another();
    pressed(&mut desk);
    brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), MIDDLE);
    lets_go(&mut desk);
    desk.all_rounds_end();
    let locker = locked(&mut desk);
    brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), MIDDLE);
    unlocked(&mut desk, locker);
    desk.all_rounds_end();
    brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), (2560.0, 360.0));
}

#[test]
fn bringing_the_pointer_in_a_manage_round_lets_the_window_manager_go() {
    let mut desk = desk();
    desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
    desk.wm_heard();
    let window = desk.window;
    desk.wm
        .wire
        .send(desk.seat, POINTER_TO_WINDOW, &words(&[window]));
    let heard = desk.wm.wire.read(&mut desk.server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(SEQUENCE));
}

#[test]
fn a_hand_that_goes_elsewhere_before_the_round_is_shown_wins_over_the_window_manager() {
    let (mut desk, output) = beside_another();
    let window = desk.window;
    asks_to_bring(&mut desk, POINTER_TO_WINDOW, window);
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    let heard = desk.render_ends();
    let heard = desk.until_quiet(heard);
    assert_eq!(stands(&desk), BESIDE);
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
}

#[test]
fn a_hand_that_went_elsewhere_still_wins_after_a_bound_key_told_it_to_the_window_manager() {
    let (mut desk, output) = beside_another();
    let binding = desk.wm.wire.id();
    desk.wm
        .wire
        .send(desk.seat, GET_KEY_BINDING, &words(&[binding, SYM_Q, LOGO]));
    desk.wm.wire.send(desk.wm.manager, MANAGE_DIRTY, &[]);
    desk.wm_heard();
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.rounds_end();
    desk.server.key_from(BOARD, SUPER, true);
    desk.server.key_from(BOARD, Q, true);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    desk.manage_ends();
    let window = desk.window;
    desk.wm
        .wire
        .send(desk.seat, POINTER_TO_WINDOW, &words(&[window]));
    desk.server.pointer_to(BESIDE.0, BESIDE.1);
    desk.server.key_from(BOARD, Q, false);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    assert_eq!(desk.seat_said(&heard, POINTER_OUTPUT), [words(&[output])]);
    let heard = desk.render_ends();
    desk.until_quiet(heard);
    assert_eq!(stands(&desk), BESIDE);
}

#[test]
fn a_click_on_the_bare_desktop_before_the_round_is_shown_keeps_the_pointer_there() {
    let mut desk = desk();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.all_rounds_end();
    let window = desk.window;
    asks_to_bring(&mut desk, POINTER_TO_WINDOW, window);
    desk.server.button(MOUSE, LEFT, true);
    desk.server.button(MOUSE, LEFT, false);
    let heard = desk.render_ends();
    desk.until_quiet(heard);
    assert_eq!(stands(&desk), DESKTOP);
    brings(&mut desk, POINTER_TO_WINDOW, window);
    assert_ne!(stands(&desk), DESKTOP);
}

#[test]
fn a_pointer_is_not_brought_while_a_button_that_the_window_manager_binds_is_held() {
    let (mut desk, output) = beside_another();
    desk.super_left_bound();
    desk.server.pointer_to(DESKTOP.0, DESKTOP.1);
    desk.all_rounds_end();
    desk.server.key_from(BOARD, SUPER, true);
    desk.server.button(MOUSE, LEFT, true);
    desk.all_rounds_end();
    brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), DESKTOP);
    desk.server.button(MOUSE, LEFT, false);
    desk.all_rounds_end();
    brings(&mut desk, POINTER_TO_OUTPUT, output);
    assert_eq!(stands(&desk), (2560.0, 360.0));
}

#[test]
fn a_pointer_is_not_brought_onto_a_screen_whose_monitor_went_away_during_the_round() {
    let (mut desk, output) = beside_another();
    asks_to_bring(&mut desk, POINTER_TO_OUTPUT, output);
    plugged(&mut desk.server, &two_screens(), &[2], None);
    let heard = desk.render_ends();
    desk.until_quiet(heard);
    assert_eq!(stands(&desk), MIDDLE);
}

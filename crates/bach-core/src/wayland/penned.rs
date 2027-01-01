use bach_model::{DeviceId, DrawingArea, PlaceId, Point, Rect, Size, Turn};
use smithay::backend::input::{
    Axis, AxisSource, InputTime, TabletToolCapabilities, TabletToolDescriptor, TabletToolType,
};
use smithay::input::pointer::{AxisFrame as Scrolled, CursorIcon};
use smithay::input::tablet::TabletDescriptor;
use smithay::input::tablet::tool::AxisFrame;

use super::cursors::cursor_surface;
use super::gesturing::binds_a_key;
use super::hands::{
    BUTTON, ENTER, FOCUSED, Hand, Heard, LEAVE, LEFT, MOTION, MOUSE, RIGHT, screen,
};
use super::held::DEVICES;
use super::keeping::moved;
use super::keys::{self, SHIFT, SUPER, typed};
use super::lifecycle::{server, stay};
use super::locking::{Locker, locking};
use super::managers::{MANAGE_FINISH, RENDER_FINISH};
use super::menus::{drawn, grabbed, opened, surface_of};
use super::pens::leans;
use super::toplevels::{Win, told};
use super::wire::{word, words};
use super::*;
use Says::{At, Button, Comes, Frame, Leaves, Lifts, Presses, Removed, Tilts, Touches};

pub(super) const TABLET: DeviceId = DeviceId(7);
pub(super) const LOWER: u32 = 0x14b;
const UPPER: u32 = 0x14c;
const MIDDLE: u32 = 0x112;
const GET_TABLET_SEAT: u32 = 0;
const SEAT_DESTROY: u32 = 0;
const TABLET_ADDED: u32 = 0;
const TOOL_ADDED: u32 = 1;
const TABLET_REMOVED: u32 = 4;
const TOOL_TYPE: u32 = 0;
const TOOL_CAPABILITY: u32 = 3;
const TOOL_REMOVED: u32 = 5;
pub(super) const COMES: u32 = 6;
pub(super) const TOUCHES: u32 = 8;
const FRAME: u32 = 18;
const SET_CURSOR: u32 = 0;
const GET_TABLET_TOOL: u32 = 2;
const SET_SHAPE: u32 = 1;
const TEXT: u32 = 9;
const A: u32 = 30;
const TILTS: Says = Tilts(10.0, -20.0);
const FULL: u32 = 65535;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Says {
    Comes(u32),
    Leaves,
    Touches,
    Lifts,
    At(f64, f64),
    Presses(u32),
    Tilts(f64, f64),
    Button(u32, bool),
    Frame,
    Removed,
}

fn says(code: u32, body: &[u8]) -> Option<Says> {
    let fixed = |at| f64::from(word(body, at) as i32) / 256.0;
    Some(match code {
        TOOL_REMOVED => Removed,
        COMES => Comes(word(body, 8)),
        7 => Leaves,
        TOUCHES => Touches,
        9 => Lifts,
        10 => At(fixed(0), fixed(4)),
        11 => Presses(word(body, 0)),
        13 => Tilts(fixed(0), fixed(4)),
        17 => Button(word(body, 4), word(body, 8) == 1),
        FRAME => Frame,
        _ => return None,
    })
}

pub(super) struct Pens {
    seat: u32,
    pub(super) tablets: Vec<u32>,
    pub(super) tools: Vec<u32>,
}

impl Pens {
    pub(super) fn of(server: &mut Server, hand: &mut Hand) -> Pens {
        let desk = &mut hand.app.easel.desk;
        let manager = desk.door(server, "zwp_tablet_manager_v2", 1);
        let seat = desk.wire.id();
        desk.wire
            .send(manager, GET_TABLET_SEAT, &words(&[seat, hand.seat]));
        let mut pens = Pens {
            seat,
            tablets: Vec::new(),
            tools: Vec::new(),
        };
        pens.heard(server, hand);
        pens
    }

    pub(super) fn heard(&mut self, server: &mut Server, hand: &mut Hand) -> Heard {
        let heard = hand.heard(server);
        self.learns(&heard);
        heard
    }

    pub(super) fn learns(&mut self, heard: &Heard) {
        for (from, code, body) in heard {
            match (*from == self.seat, *code) {
                (true, TABLET_ADDED) => self.tablets.push(word(body, 0)),
                (true, TOOL_ADDED) => self.tools.push(word(body, 0)),
                _ => {}
            }
        }
    }

    pub(super) fn said(&self, heard: &Heard) -> Vec<Says> {
        heard
            .iter()
            .filter(|(from, _, _)| self.tools.contains(from))
            .filter_map(|(_, code, body)| says(*code, body))
            .collect()
    }

    pub(super) fn serial(&self, heard: &Heard, of: u32) -> u32 {
        let said = heard
            .iter()
            .rfind(|(from, code, _)| self.tools.contains(from) && *code == of);
        word(&said.unwrap().2, 0)
    }
}

struct Artist {
    hand: Hand,
    pens: Pens,
}

impl Artist {
    fn opens(server: &mut Server, name: &str, width: u32, height: u32) -> (Artist, Win) {
        let mut hand = Hand::new(server, name);
        let pens = Pens::of(server, &mut hand);
        let win = hand.shows(server, width, height);
        (Artist { hand, pens }, win)
    }

    fn heard(&mut self, server: &mut Server) -> Heard {
        self.pens.heard(server, &mut self.hand)
    }

    fn told(&mut self, server: &mut Server) -> Vec<Says> {
        let heard = self.heard(server);
        self.pens.said(&heard)
    }
}

pub(super) fn tablet_comes(server: &mut Server) {
    let about = TabletDescriptor {
        name: "Tablet".into(),
        usb_id: Some((1, 2)),
        syspath: None,
    };
    server.tablet_added(TABLET, &about, None);
}

pub(super) fn stroke(at: (f64, f64), pressure: f64) -> Stroke {
    Stroke {
        tool: TabletToolDescriptor {
            tool_type: TabletToolType::Pen,
            hardware_serial: 1,
            hardware_id_wacom: 0,
            capabilities: TabletToolCapabilities::PRESSURE | TabletToolCapabilities::TILT,
        },
        at,
        axes: AxisFrame {
            pressure: Some(pressure),
            tilt: Some((10.0, -20.0)),
            ..AxisFrame::default()
        },
        touches: false,
    }
}

pub(super) fn hovers(server: &mut Server, at: (f64, f64)) {
    server.pen_moved(TABLET, stroke(at, 0.0));
}

pub(super) fn draws(server: &mut Server, at: (f64, f64)) {
    server.pen_moved(TABLET, stroke(at, 1.0));
}

pub(super) fn touches(server: &mut Server, at: (f64, f64)) {
    server.pen_pressed(TABLET, stroke(at, 1.0), TIP, true);
}

pub(super) fn lifts(server: &mut Server, at: (f64, f64)) {
    server.pen_pressed(TABLET, stroke(at, 0.0), TIP, false);
}

fn at(x: f64, y: f64, pressure: u32) -> [Says; 4] {
    [Presses(pressure), TILTS, At(x, y), Frame]
}

fn lifted(x: f64, y: f64) -> [Says; 4] {
    [Presses(0), Lifts, At(x, y), Frame]
}

fn comes(surface: u32, x: f64, y: f64, pressure: u32) -> [Says; 5] {
    [Comes(surface), Presses(pressure), TILTS, At(x, y), Frame]
}

fn started(name: &str) -> (Server, Artist, Win) {
    let mut server = locking();
    tablet_comes(&mut server);
    let (artist, win) = Artist::opens(&mut server, name, 400, 300);
    (server, artist, win)
}

fn stands(server: &Server) -> (f64, f64) {
    let spot = server.pointer_spot();
    (spot.x, spot.y)
}

fn brushes(server: &mut Server) -> Vec<Picture> {
    let mut pictures = server.pointer(Point { x: 0, y: 0 }, 1.0);
    pictures.retain(|picture| picture.surface().is_some());
    pictures
}

fn places(bodies: &[Vec<u8>], from: usize) -> Vec<(u32, u32)> {
    bodies
        .iter()
        .map(|body| (word(body, from) / 256, word(body, from + 4) / 256))
        .collect()
}

fn buttons(hand: &Hand, heard: &Heard) -> Vec<(u32, u32)> {
    hand.pointer_heard(heard, BUTTON)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect()
}

#[test]
fn an_app_that_knows_pens_hears_the_pen_and_no_mouse_until_the_pen_leaves() {
    let (mut server, mut artist, win) = started("pen-first");
    assert_eq!(artist.pens.tablets.len(), 1);
    server.felt_at(InputTime::from_micros(7_000_000), |server| {
        hovers(server, (0.5, 0.5));
    });
    let heard = artist.heard(&mut server);
    assert_eq!(
        artist.pens.said(&heard),
        comes(win.surface, 200.0, 150.0, 0)
    );
    assert_eq!(artist.hand.pointer_heard(&heard, LEAVE).len(), 1);
    assert_eq!(artist.pens.serial(&heard, FRAME), 7_000);
    let about = |wanted| {
        let said = heard
            .iter()
            .filter(|(from, _, _)| *from == artist.pens.tools[0]);
        let said = said.filter(|(_, code, _)| *code == wanted);
        said.map(|(_, _, body)| word(body, 0)).collect::<Vec<_>>()
    };
    assert_eq!(about(TOOL_TYPE), [0x140]);
    assert_eq!(about(TOOL_CAPABILITY), [2, 1]);
    hovers(&mut server, (0.625, 0.5));
    touches(&mut server, (0.625, 0.5));
    server.pen_moved(TABLET, stroke((0.375, 0.5), 0.5));
    lifts(&mut server, (0.375, 0.5));
    server.pen_left(TABLET);
    let heard = artist.heard(&mut server);
    let wanted = [
        &at(360.0, 150.0, 0)[..],
        &at(360.0, 150.0, FULL),
        &[Touches, Frame],
        &at(40.0, 150.0, FULL / 2),
        &at(40.0, 150.0, 0),
        &lifted(40.0, 150.0),
        &[Leaves, Frame],
    ];
    assert_eq!(artist.pens.said(&heard), wanted.concat());
    let entered = artist.hand.pointer_heard(&heard, ENTER);
    assert_eq!(places(&entered, 8), [(40, 150)]);
    assert!(artist.hand.pointer_heard(&heard, MOTION).is_empty());
    assert!(buttons(&artist.hand, &heard).is_empty());
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn an_app_that_knows_no_pens_hears_a_mouse() {
    let mut server = server();
    server.screens(&screen());
    tablet_comes(&mut server);
    let mut hand = Hand::new(&mut server, "pen-mouse");
    hand.shows(&mut server, 400, 300);
    hovers(&mut server, (0.625, 0.5));
    let heard = hand.heard(&mut server);
    assert_eq!(places(&hand.pointer_heard(&heard, MOTION), 4), [(360, 150)]);
    for button in [TIP, LOWER, UPPER] {
        for down in [true, false] {
            server.pen_pressed(TABLET, stroke((0.625, 0.5), 0.5), button, down);
        }
    }
    server.pen_left(TABLET);
    let heard = hand.heard(&mut server);
    let mouse = [LEFT, RIGHT, MIDDLE].map(|button| [(button, 1), (button, 0)]);
    assert_eq!(buttons(&hand, &heard), mouse.concat());
    assert!(hand.pointer_heard(&heard, LEAVE).is_empty());
}

#[test]
fn the_buttons_on_a_pen_keep_their_own_numbers_for_an_app_that_knows_pens() {
    let (mut server, mut artist, _) = started("pen-buttons");
    hovers(&mut server, (0.5, 0.5));
    artist.told(&mut server);
    for button in [LOWER, UPPER] {
        for down in [true, false] {
            server.pen_pressed(TABLET, stroke((0.5, 0.5), 0.0), button, down);
        }
    }
    let mut said = artist.told(&mut server);
    said.retain(|said| matches!(said, Button(..)));
    let wanted = [LOWER, UPPER].map(|button| [Button(button, true), Button(button, false)]);
    assert_eq!(said, wanted.concat());
}

#[test]
fn a_window_gets_the_keyboard_from_a_pen_that_touches_it_and_not_from_one_over_it() {
    let (mut server, mut artist, _) = started("pen-keyboard");
    let mut above = Hand::new(&mut server, "pen-keyboard-above");
    above.shows(&mut server, 100, 80);
    artist.heard(&mut server);
    hovers(&mut server, (0.375, 0.5));
    let heard = artist.heard(&mut server);
    assert_eq!(artist.pens.said(&heard).len(), 5);
    assert!(artist.hand.keyboard_heard(&heard, FOCUSED).is_empty());
    touches(&mut server, (0.375, 0.5));
    let heard = artist.heard(&mut server);
    assert_eq!(artist.hand.keyboard_heard(&heard, FOCUSED).len(), 1);
}

#[test]
fn a_stroke_belongs_to_the_window_it_began_on_to_its_end() {
    let (mut server, mut artist, win) = started("pen-held");
    let mut above = Hand::new(&mut server, "pen-held-above");
    above.shows(&mut server, 100, 80);
    artist.heard(&mut server);
    touches(&mut server, (0.5, 0.5));
    draws(&mut server, (0.375, 0.5));
    let heard = above.heard(&mut server);
    assert_eq!(buttons(&above, &heard), [(LEFT, 1)]);
    assert!(artist.told(&mut server).is_empty());
    lifts(&mut server, (0.375, 0.5));
    let heard = above.heard(&mut server);
    assert_eq!(buttons(&above, &heard), [(LEFT, 0)]);
    assert_eq!(above.pointer_heard(&heard, LEAVE).len(), 1);
    let said = artist.told(&mut server);
    assert_eq!(said[0], Comes(win.surface));
    assert!(!said.contains(&Lifts));
    touches(&mut server, (0.375, 0.5));
    artist.heard(&mut server);
    draws(&mut server, (0.0, 0.5));
    assert_eq!(artist.told(&mut server), at(-440.0, 150.0, FULL));
    lifts(&mut server, (0.0, 0.5));
    let wanted = [
        &at(-440.0, 150.0, 0)[..],
        &lifted(-440.0, 150.0),
        &[Leaves, Frame],
    ];
    assert_eq!(artist.told(&mut server), wanted.concat());
}

#[test]
fn a_stroke_that_ends_over_another_app_is_told_to_its_own_and_leaves_no_trace_on_the_other() {
    let (mut server, mut other, win) = started("pen-ends-over");
    let (mut artist, _) = Artist::opens(&mut server, "pen-ends", 100, 80);
    touches(&mut server, (0.5, 0.5));
    draws(&mut server, (0.625, 0.5));
    artist.heard(&mut server);
    assert_eq!(other.told(&mut server), []);
    lifts(&mut server, (0.640625, 0.5));
    let wanted = [
        &at(230.0, 40.0, 0)[..],
        &lifted(230.0, 40.0),
        &[Leaves, Frame],
    ];
    assert_eq!(artist.told(&mut server), wanted.concat());
    let said = other.told(&mut server);
    assert_eq!(said, comes(win.surface, 380.0, 150.0, 0));
}

#[test]
fn a_menu_that_a_pen_opened_is_tapped_by_the_pen_and_closed_by_a_tap_elsewhere() {
    let (mut server, mut artist, win) = started("pen-menu");
    touches(&mut server, (0.375, 0.375));
    let heard = artist.heard(&mut server);
    let serial = artist.pens.serial(&heard, TOUCHES);
    lifts(&mut server, (0.375, 0.375));
    artist.heard(&mut server);
    let menu = opened(&mut artist.hand, win.xdg, (30, 50));
    grabbed(&mut artist.hand, &menu, serial);
    let heard = artist.heard(&mut server);
    assert!(!told(&heard, &menu).done);
    assert_eq!(artist.pens.said(&heard), [Leaves, Frame]);
    let focused = artist.hand.keyboard_heard(&heard, FOCUSED);
    let focused: Vec<u32> = focused.iter().map(|body| surface_of(body)).collect();
    assert_eq!(focused, [menu.surface]);
    drawn(&mut artist.hand, &heard, &menu);
    let said = artist.told(&mut server);
    assert_eq!(said, comes(menu.surface, 0.0, 0.0, 0));
    touches(&mut server, (0.375, 0.375));
    lifts(&mut server, (0.375, 0.375));
    let heard = artist.heard(&mut server);
    assert!(artist.pens.said(&heard).contains(&Touches));
    assert!(!told(&heard, &menu).done);
    touches(&mut server, (0.0625, 0.0625));
    let heard = artist.heard(&mut server);
    assert!(told(&heard, &menu).done);
    assert!(!artist.pens.said(&heard).contains(&Touches));
}

fn ends_and_comes_back(name: &str, goes: impl FnOnce(&mut Server)) {
    let (mut server, mut artist, win) = started(name);
    hovers(&mut server, (0.5, 0.5));
    touches(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    goes(&mut server);
    assert!(!server.buttons_held());
    let heard = artist.heard(&mut server);
    let wanted = [&lifted(200.0, 150.0)[..], &[Leaves, Frame]];
    assert_eq!(artist.pens.said(&heard), wanted.concat());
    let first = (artist.pens.tablets[0], TABLET_REMOVED);
    assert!(heard.iter().any(|(from, code, _)| (*from, *code) == first));
    hovers(&mut server, (0.5, 0.5));
    assert!(artist.told(&mut server).is_empty());
    tablet_comes(&mut server);
    hovers(&mut server, (0.5, 0.5));
    let said = artist.told(&mut server);
    assert_eq!(said, comes(win.surface, 200.0, 150.0, 0));
    assert_eq!(artist.pens.tablets.len(), 2);
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn a_tablet_unplugged_in_the_middle_of_a_stroke_ends_it_and_can_come_back() {
    ends_and_comes_back("pen-unplugged", |server| server.device_gone(TABLET));
}

#[test]
fn a_console_switch_in_the_middle_of_a_stroke_ends_it_and_the_tablet_comes_back() {
    ends_and_comes_back("pen-console", Server::hands_away);
}

#[test]
fn a_lock_that_comes_in_the_middle_of_a_stroke_ends_it_and_hears_a_mouse_itself() {
    let (mut server, mut artist, win) = started("pen-locked");
    touches(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    assert!(server.locks());
    let said = artist.told(&mut server);
    let wanted = [&lifted(200.0, 150.0)[..], &[Leaves, Frame]];
    assert_eq!(said, wanted.concat());
    let mut locker = Locker::new(&mut server, "pen-lock");
    let mut its = Pens::of(&mut server, &mut locker.hand);
    server.lock_shown();
    locker.shows(&mut server);
    draws(&mut server, (0.625, 0.5));
    lifts(&mut server, (0.625, 0.5));
    let heard = its.heard(&mut server, &mut locker.hand);
    assert!(buttons(&locker.hand, &heard).is_empty());
    touches(&mut server, (0.625, 0.5));
    lifts(&mut server, (0.625, 0.5));
    let heard = its.heard(&mut server, &mut locker.hand);
    assert_eq!(buttons(&locker.hand, &heard), [(LEFT, 1), (LEFT, 0)]);
    assert_eq!(its.said(&heard), []);
    assert!(artist.heard(&mut server).is_empty());
    locker.unlocks(&mut server);
    let said = artist.told(&mut server);
    assert_eq!(said, comes(win.surface, 360.0, 150.0, 0));
}

#[test]
fn a_pen_that_only_lies_on_the_tablet_leaves_the_pointer_to_the_mouse() {
    let (mut server, mut artist, win) = started("pen-rests");
    hovers(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    server.pointer_by(moved(8.0, 0.0));
    let heard = artist.heard(&mut server);
    assert_eq!(artist.pens.said(&heard), [Leaves, Frame]);
    let entered = artist.hand.pointer_heard(&heard, ENTER);
    assert_eq!(places(&entered, 8), [(200, 150)]);
    let went = artist.hand.pointer_heard(&heard, MOTION);
    assert_eq!(places(&went, 4), [(208, 150)]);
    hovers(&mut server, (0.509, 0.491));
    hovers(&mut server, (0.5, 0.5));
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = artist.heard(&mut server);
    assert!(artist.pens.said(&heard).is_empty());
    assert!(artist.hand.pointer_heard(&heard, MOTION).is_empty());
    assert_eq!(buttons(&artist.hand, &heard), [(LEFT, 1), (LEFT, 0)]);
    hovers(&mut server, (0.53125, 0.5));
    let said = artist.told(&mut server);
    assert_eq!(said, comes(win.surface, 240.0, 150.0, 0));
    server.pointer_by(moved(1.0, 0.0));
    artist.heard(&mut server);
    touches(&mut server, (0.53125, 0.5));
    let wanted = [
        &comes(win.surface, 240.0, 150.0, FULL)[..],
        &[Touches, Frame],
    ];
    assert_eq!(artist.told(&mut server), wanted.concat());
}

#[test]
fn a_button_let_go_on_a_pen_leaves_the_pointer_where_the_mouse_took_it() {
    let mut server = server();
    server.screens(&screen());
    tablet_comes(&mut server);
    let mut hand = Hand::new(&mut server, "pen-lets-go");
    hand.shows(&mut server, 400, 300);
    let still = stroke((0.5, 0.5), 0.0);
    server.pen_pressed(TABLET, still.clone(), LOWER, true);
    server.pointer_by(moved(8.0, 0.0));
    let before = stands(&server);
    server.pen_pressed(TABLET, still, LOWER, false);
    assert_eq!(stands(&server), before);
    let heard = hand.heard(&mut server);
    assert_eq!(buttons(&hand, &heard), [(RIGHT, 1), (RIGHT, 0)]);
}

#[test]
fn nothing_else_disturbs_a_stroke() {
    let (mut server, mut artist, _) = started("pen-undisturbed");
    hovers(&mut server, (0.5, 0.5));
    touches(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    let before = stands(&server);
    server.pointer_by(moved(50.0, 0.0));
    server.pointer_to(20.0, 20.0);
    server.button(MOUSE, RIGHT, true);
    server.button(MOUSE, RIGHT, false);
    let wheel = Scrolled::new(InputTime::now()).source(AxisSource::Wheel);
    server.scroll(wheel.value(Axis::Vertical, 15.0));
    server.gesture_began(MOUSE, Gesture::Pinch, 2);
    server.gesture_ended(MOUSE, Gesture::Pinch, false);
    assert!(artist.heard(&mut server).is_empty());
    assert_eq!(stands(&server), before);
    lifts(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    server.button(MOUSE, RIGHT, true);
    server.button(MOUSE, RIGHT, false);
    let heard = artist.heard(&mut server);
    assert_eq!(artist.pens.said(&heard), [Leaves, Frame]);
    assert_eq!(buttons(&artist.hand, &heard), [(RIGHT, 1), (RIGHT, 0)]);
}

fn beside() -> [bach_model::Spot; 2] {
    let second = bach_model::Spot {
        place: PlaceId(2),
        at: Point { x: 1280, y: 0 },
        size: Size {
            width: 1280,
            height: 720,
        },
    };
    [screen()[0], second]
}

#[test]
fn a_pen_draws_on_the_monitor_in_use_and_a_stroke_stays_on_its_own() {
    let mut server = server();
    server.screens(&beside());
    tablet_comes(&mut server);
    server.pointer_to(1920.0, 360.0);
    let mut hand = Hand::new(&mut server, "pen-monitors");
    hand.shows(&mut server, 400, 300);
    hovers(&mut server, (0.5, 0.5));
    assert_eq!(stands(&server), (640.0, 360.0));
    let far = hand.shows(&mut server, 400, 300);
    typed(&mut server, &[SUPER, SHIFT], keys::RIGHT);
    hovers(&mut server, (0.625, 0.5));
    assert_eq!(stands(&server), (2080.0, 360.0));
    touches(&mut server, (0.5, 0.5));
    hand.app.easel.gives(far.surface, 0);
    hand.heard(&mut server);
    draws(&mut server, (0.625, 0.5));
    assert_eq!(stands(&server), (2080.0, 360.0));
    lifts(&mut server, (0.625, 0.5));
    hovers(&mut server, (0.625, 0.5));
    assert_eq!(stands(&server), (800.0, 360.0));
}

#[test]
fn a_monitor_that_goes_under_a_stroke_leaves_the_pen_on_another() {
    let mut server = server();
    server.screens(&beside());
    tablet_comes(&mut server);
    let mut hand = Hand::new(&mut server, "pen-monitor-goes");
    hand.shows(&mut server, 400, 300);
    typed(&mut server, &[SUPER, SHIFT], keys::RIGHT);
    touches(&mut server, (0.5, 0.5));
    assert_eq!(stands(&server), (1920.0, 360.0));
    server.screens(&screen());
    draws(&mut server, (0.625, 0.5));
    assert_eq!(stands(&server), (800.0, 360.0));
    lifts(&mut server, (0.625, 0.5));
    assert!(!server.buttons_held());
}

fn half(monitor: u64) -> Option<(PlaceId, Option<DrawingArea>)> {
    let rect = Rect {
        at: Point { x: 640, y: 180 },
        size: Size {
            width: 640,
            height: 360,
        },
    };
    let area = DrawingArea::new(rect, beside()[1].size);
    Some((PlaceId(monitor), Some(area.unwrap())))
}

#[test]
fn a_pen_draws_on_the_area_that_was_chosen_whichever_monitor_is_in_use() {
    let mut server = server();
    server.screens(&beside());
    tablet_comes(&mut server);
    server.draws_on(half(2));
    for (at, stood) in [
        ((0.0, 0.0), (1920.0, 180.0)),
        ((0.5, 0.5), (2240.0, 360.0)),
        ((0.75, 0.25), (2400.0, 270.0)),
    ] {
        hovers(&mut server, at);
        assert_eq!(stands(&server), stood);
    }
    server.draws_on(Some((PlaceId(2), None)));
    hovers(&mut server, (0.5, 0.5));
    assert_eq!(stands(&server), (1920.0, 360.0));
    server.draws_on(half(9));
    server.pointer_to(20.0, 20.0);
    hovers(&mut server, (0.0, 0.5));
    assert_eq!(stands(&server), (0.0, 360.0));
}

#[test]
fn another_area_and_another_turn_count_only_after_the_stroke() {
    let mut server = server();
    server.screens(&beside());
    tablet_comes(&mut server);
    server.draws_on(half(2));
    touches(&mut server, (0.5, 0.5));
    server.draws_on(half(1));
    server.tablet_turned(Turn::UpsideDown);
    draws(&mut server, (0.75, 0.25));
    assert_eq!(stands(&server), (2400.0, 270.0));
    lifts(&mut server, (0.0, 0.0));
    assert_eq!(stands(&server), (1920.0, 180.0));
    hovers(&mut server, (0.75, 0.25));
    assert_eq!(stands(&server), (800.0, 450.0));
}

#[test]
fn a_chosen_area_waits_from_the_moment_its_monitor_is_unplugged() {
    let mut server = server();
    server.screens(&beside());
    tablet_comes(&mut server);
    server.draws_on(half(2));
    for (unplugged, stood) in [
        (&[][..], (2240.0, 360.0)),
        (&[2], (640.0, 360.0)),
        (&[], (2240.0, 360.0)),
    ] {
        server.monitors(&[], unplugged);
        hovers(&mut server, (0.5, 0.5));
        assert_eq!(stands(&server), stood);
    }
}

#[test]
fn bach_tells_the_tablets_that_are_plugged_in_with_their_sizes() {
    let mut server = server();
    assert_eq!(server.tablets_told(), []);
    let about = |name: &str| TabletDescriptor {
        name: name.into(),
        usb_id: None,
        syspath: None,
    };
    for (device, sides) in [
        (5, Some((152.4, 95.25))),
        (6, None),
        (7, Some((0.0, 100.0))),
    ] {
        server.tablet_added(DeviceId(device), &about(&format!("Tablet {device}")), sides);
    }
    let told = |device, sides_um| TabletTold {
        name: format!("Tablet {device}"),
        sides_um,
    };
    assert_eq!(
        server.tablets_told(),
        [
            told(5, Some((152_400, 95_250))),
            told(6, None),
            told(7, None)
        ]
    );
    server.device_gone(DeviceId(5));
    assert_eq!(server.tablets_told(), [told(6, None), told(7, None)]);
}

#[test]
fn a_tablet_that_is_known_to_tell_a_wrong_size_gets_its_true_one() {
    let mut server = server();
    server.screens(&screen());
    let about = |product| TabletDescriptor {
        name: "Upright".into(),
        usb_id: Some((product, 0x28bd)),
        syspath: None,
    };
    let upright = Some((99.9, 159.84));
    server.tablet_added(DeviceId(6), &about(0x0929), upright);
    server.tablet_added(TABLET, &about(0x0928), upright);
    let told: Vec<_> = server
        .tablets_told()
        .iter()
        .map(|told| told.sides_um)
        .collect();
    assert_eq!(told, [Some((99_900, 159_840)), Some((177_800, 111_100))]);

    let from = (0.5, 0.5);
    hovers(&mut server, from);
    let (x, y) = stands(&server);
    hovers(&mut server, (from.0 + 20.0 / 177.8, from.1));
    let across = stands(&server).0 - x;
    hovers(&mut server, (from.0, from.1 + 20.0 / 111.1));
    let down = stands(&server).1 - y;
    assert!(
        across > 0.0 && (across - down).abs() < 0.1,
        "{across} {down}"
    );
}

#[test]
fn a_tablet_of_another_shape_than_the_monitor_draws_in_true_proportions() {
    let mut server = server();
    server.screens(&screen());
    let about = TabletDescriptor {
        name: "Square".into(),
        usb_id: None,
        syspath: None,
    };
    server.tablet_added(TABLET, &about, Some((100.0, 100.0)));
    hovers(&mut server, (0.625, 0.625));
    assert_eq!(stands(&server), (800.0, 520.0));
}

#[test]
fn a_turned_tablet_draws_as_if_it_lay_upright() {
    let (mut server, mut artist, win) = started("pen-turned");
    hovers(&mut server, (0.55, 0.52));
    let upright = artist.told(&mut server);
    assert!(upright.contains(&Comes(win.surface)) && upright.contains(&TILTS));
    for (turned, at, tilts) in [
        (Turn::Right, (0.52, 0.45), Tilts(20.0, 10.0)),
        (Turn::UpsideDown, (0.45, 0.48), Tilts(-10.0, 20.0)),
        (Turn::Left, (0.48, 0.55), Tilts(-20.0, -10.0)),
        (Turn::Upright, (0.55, 0.52), TILTS),
    ] {
        server.pen_left(TABLET);
        artist.told(&mut server);
        server.tablet_turned(turned);
        hovers(&mut server, at);
        let wanted = upright.iter().map(|says| match says {
            Tilts(..) => tilts,
            _ => *says,
        });
        let wanted: Vec<Says> = wanted.collect();
        assert_eq!(artist.told(&mut server), wanted, "{turned:?}");
    }

    let axes = AxisFrame {
        rotation: Some(200.0),
        ..stroke((0.5, 0.5), 0.5).axes
    };
    for (turned, rotation) in [
        (Turn::Upright, 200.0),
        (Turn::Right, 290.0),
        (Turn::UpsideDown, 20.0),
        (Turn::Left, 110.0),
    ] {
        let leans = leans(turned, axes.clone());
        assert_eq!(leans.rotation, Some(rotation), "{turned:?}");
        assert_eq!((leans.pressure, leans.slider), (Some(0.5), None));
    }
}

#[test]
fn the_tip_of_the_pen_shows_what_the_app_gave_it_until_it_leaves() {
    let (mut server, mut artist, _) = started("pen-cursor");
    hovers(&mut server, (0.5, 0.5));
    let heard = artist.heard(&mut server);
    let serial = artist.pens.serial(&heard, COMES);
    let brush = cursor_surface(&mut artist.hand, 16);
    let tool = artist.pens.tools[0];
    let desk = &mut artist.hand.app.easel.desk;
    let shapes = desk.door(&mut server, "wp_cursor_shape_manager_v1", 1);
    let shape = desk.wire.id();
    desk.wire
        .send(shapes, GET_TABLET_TOOL, &words(&[shape, tool]));
    desk.wire.send(shape, SET_SHAPE, &words(&[serial, TEXT]));
    artist.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Text));
    let gives = |artist: &mut Artist, serial| {
        let wire = &mut artist.hand.app.easel.desk.wire;
        wire.send(tool, SET_CURSOR, &words(&[serial, brush, 0, 0]));
    };
    gives(&mut artist, serial.wrapping_add(1000));
    artist.heard(&mut server);
    assert!(brushes(&mut server).is_empty());
    gives(&mut artist, serial);
    artist.heard(&mut server);
    assert_eq!(brushes(&mut server).len(), 1);
    hovers(&mut server, (0.625, 0.5));
    touches(&mut server, (0.625, 0.5));
    lifts(&mut server, (0.625, 0.5));
    assert_eq!(brushes(&mut server).len(), 1);
    server.pen_left(TABLET);
    assert!(brushes(&mut server).is_empty());
    gives(&mut artist, serial);
    artist.heard(&mut server);
    assert!(brushes(&mut server).is_empty());
}

#[test]
fn a_window_that_goes_in_the_middle_of_a_stroke_ends_it_there() {
    let (mut server, mut artist, win) = started("pen-window-goes");
    touches(&mut server, (0.5, 0.5));
    artist.heard(&mut server);
    artist.hand.app.easel.gives(win.surface, 0);
    let wanted = [&lifted(200.0, 150.0)[..], &[Leaves, Frame]];
    assert_eq!(artist.told(&mut server), wanted.concat());
    draws(&mut server, (0.625, 0.5));
    lifts(&mut server, (0.625, 0.5));
    assert!(!server.buttons_held());
    assert_eq!(artist.told(&mut server), []);
    artist.hand.shows(&mut server, 400, 300);
    hovers(&mut server, (0.5, 0.5));
    assert_eq!(artist.told(&mut server), at(200.0, 150.0, 0));
}

#[test]
fn an_app_that_ends_in_the_middle_of_a_stroke_takes_nothing_with_it() {
    let (mut server, artist, _) = started("pen-app-ends");
    touches(&mut server, (0.5, 0.5));
    drop(artist);
    let mut hand = Hand::new(&mut server, "pen-app-stays");
    stay(&mut server, 1, "after the other app ended");
    hand.shows(&mut server, 400, 300);
    draws(&mut server, (0.625, 0.5));
    lifts(&mut server, (0.625, 0.5));
    let heard = hand.heard(&mut server);
    assert!(buttons(&hand, &heard).is_empty());
    touches(&mut server, (0.5, 0.5));
    lifts(&mut server, (0.5, 0.5));
    let heard = hand.heard(&mut server);
    assert_eq!(buttons(&hand, &heard), [(LEFT, 1), (LEFT, 0)]);
}

#[test]
fn an_app_is_never_told_of_more_than_so_many_pens_at_once() {
    let (mut server, mut artist, _) = started("pen-many");
    let mut here = 0;
    for serial in 0..100 {
        let mut stroke = stroke((0.5, 0.5), 0.0);
        stroke.tool.hardware_serial = serial;
        server.pen_moved(TABLET, stroke);
        let known = artist.pens.tools.len();
        let said = artist.told(&mut server);
        let gone = said.iter().filter(|said| **said == Removed).count();
        assert_eq!(artist.pens.tools.len(), known + 1);
        here = here + 1 - gone;
        assert!(here <= 16, "{here}");
    }
    let tools = artist.pens.tools.len();
    let mut stroke = stroke((0.625, 0.5), 0.0);
    stroke.tool.hardware_serial = 99;
    server.pen_moved(TABLET, stroke);
    artist.told(&mut server);
    assert_eq!(artist.pens.tools.len(), tools);
}

#[test]
fn strokes_that_wait_for_the_window_manager_are_told_after_it_as_one() {
    let (mut server, mut artist, _) = started("pen-waits");
    hovers(&mut server, (0.5, 0.5));
    let (mut wm, _) = binds_a_key(&mut server);
    artist.heard(&mut server);
    server.key(SUPER, true);
    server.key(A, true);
    wm.heard(&mut server);
    touches(&mut server, (0.5, 0.5));
    for step in 0..600 {
        draws(&mut server, (0.5 - f64::from(step) / 4096.0, 0.5));
    }
    lifts(&mut server, (0.375, 0.5));
    assert!(artist.told(&mut server).is_empty());
    assert!(server.wm.in_control());
    for _ in 0..3 {
        wm.finish(&mut server, MANAGE_FINISH);
        wm.finish(&mut server, RENDER_FINISH);
    }
    let said = artist.told(&mut server);
    let count = |wanted| said.iter().filter(|said| **said == wanted).count();
    assert_eq!((count(Touches), count(Lifts)), (1, 1), "{said:?}");
    assert!(said.len() < 40, "{said:?}");
}

#[test]
fn an_app_gets_only_so_many_seats_for_tablets_even_when_it_gives_them_back() {
    let (mut server, mut artist, _) = started("pen-many-seats");
    let seat = artist.hand.seat;
    let desk = &mut artist.hand.app.easel.desk;
    let manager = desk.door(&mut server, "zwp_tablet_manager_v2", 1);
    let mut asks = |times| {
        for _ in 0..times {
            let id = desk.wire.id();
            desk.wire
                .send(manager, GET_TABLET_SEAT, &words(&[id, seat]));
            desk.wire.send(id, SEAT_DESTROY, &[]);
        }
    };
    asks(DEVICES - 3);
    stay(&mut server, 1, "with as many seats as an app may ask for");
    asks(1);
    stay(&mut server, 0, "after one too many");
}

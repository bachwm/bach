use super::hands::{BUTTON, Hand, LEFT, MOUSE};
use super::lifecycle::server;
use super::managers::{
    FOCUS, Heard, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, SEAT, SEQUENCE, WINDOW,
    Wm,
};
use super::penned::{Pens, Says, lifts, tablet_comes, touches};
use super::toplevels::lit;
use super::wire::{error, hears_all, word, words};
use super::*;

const PAD: bach_model::DeviceId = bach_model::DeviceId(5);
const GET_POINTER_BINDING: u32 = 6;
const OP_START_POINTER: u32 = 7;
const GET_SWIPE_BINDING: u32 = 9;
const ENABLE: u32 = 1;
const DISABLE: u32 = 2;
const DESTROY: u32 = 0;
const BEGAN: u32 = 0;
const MOVED: u32 = 1;
const ENDED: u32 = 2;
const PASSED: u32 = 3;
const INVALID_SWIPE: u32 = 9;
const LOGO: u32 = 64;
const SUPER: u32 = 125;

struct Pad {
    server: Server,
    hand: Hand,
    wm: Wm,
    seat: u32,
    top: u32,
}

fn pad() -> Pad {
    pad_with(&[(400, 300)])
}

fn pad_with(windows: &[(u32, u32)]) -> Pad {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-swipes");
    let shown = windows.iter();
    let shown = shown.map(|(width, height)| hand.shows(&mut server, *width, *height).top);
    let top = shown.last().unwrap();
    server.pointer_to(960.0, 540.0);
    hand.heard(&mut server);
    let (wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    let mut pad = Pad {
        server,
        hand,
        wm,
        seat,
        top,
    };
    pad.wm.wire.send(seat, FOCUS, &words(&[window]));
    pad.rounds_end();
    pad
}

impl Pad {
    fn binds(&mut self, fingers: u32) -> u32 {
        let binding = self.wm.wire.id();
        self.wm
            .wire
            .send(self.seat, GET_SWIPE_BINDING, &words(&[binding, fingers]));
        binding
    }

    fn manage_round(&mut self) -> Heard {
        self.wm.wire.send(self.wm.manager, MANAGE_DIRTY, &[]);
        self.wm.heard(&mut self.server)
    }

    fn rounds_end(&mut self) -> Heard {
        let mut heard = self.wm.finish(&mut self.server, MANAGE_FINISH);
        heard.extend(self.wm.finish(&mut self.server, RENDER_FINISH));
        assert!(error(&self.wm.wire.take()).is_none());
        heard
    }

    fn bound(&mut self, fingers: u32) -> u32 {
        let binding = self.binds(fingers);
        self.manage_round();
        self.wm.wire.send(binding, ENABLE, &[]);
        self.rounds_end();
        binding
    }

    fn binds_a_button(&mut self) -> u32 {
        let button = self.wm.wire.id();
        let asks = words(&[button, LEFT, LOGO]);
        self.wm.wire.send(self.seat, GET_POINTER_BINDING, &asks);
        self.manage_round();
        self.wm.wire.send(button, ENABLE, &[]);
        self.rounds_end();
        self.server.key(SUPER, true);
        self.heard();
        button
    }

    fn rounds(&mut self, count: usize) -> Heard {
        let mut heard = self.heard();
        for _ in 0..count {
            heard.extend(self.wm.finish(&mut self.server, MANAGE_FINISH));
            heard.extend(self.wm.finish(&mut self.server, RENDER_FINISH));
        }
        heard
    }

    fn until_quiet(&mut self) -> Heard {
        let mut heard = self.heard();
        let mut open = self.wm.says(&heard, MANAGE_START);
        while open > 0 {
            let more = self.rounds_end();
            open = self.wm.says(&more, MANAGE_START);
            heard.extend(more);
        }
        heard
    }

    fn heard(&mut self) -> Heard {
        hears_all(&mut self.server);
        self.wm.heard(&mut self.server)
    }

    fn error(&mut self) -> Option<(u32, String)> {
        hears_all(&mut self.server);
        let _ = self.server.flush();
        error(&self.wm.wire.ended().0)
    }
}

fn told(heard: &Heard, binding: u32) -> Vec<(u32, Vec<i32>)> {
    heard
        .iter()
        .filter(|(from, code, _)| *from == binding && *code != PASSED)
        .map(|(_, code, body)| {
            let words = (0..body.len() / 4)
                .map(|at| word(body, at * 4) as i32)
                .collect();
            (*code, words)
        })
        .collect()
}

fn passed(heard: &Heard, binding: u32) -> Vec<Vec<i32>> {
    let steps = heard.iter();
    let steps = steps.filter(|(from, code, _)| *from == binding && *code == PASSED);
    let words = |body: &Vec<u8>| [0, 4, 8].map(|at| word(body, at) as i32).to_vec();
    steps.map(|(_, _, body)| words(body)).collect()
}

fn before_start(heard: &Heard, wm: &Wm, binding: u32) -> bool {
    let start = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == MANAGE_START);
    let last = heard.iter().rposition(|(from, _, _)| *from == binding);
    matches!((start, last), (Some(start), Some(last)) if last < start)
}

#[test]
fn a_bound_swipe_is_told_with_its_whole_distance_before_the_next_manage_round_starts() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.server.swipe_began(PAD, 3, 0);
    let heard = pad.heard();
    assert_eq!(told(&heard, binding), [(BEGAN, vec![])]);
    assert!(before_start(&heard, &pad.wm, binding));
    pad.server.swipe_moved(PAD, (10.0, 0.5), 0);
    pad.server.swipe_moved(PAD, (5.0, -2.0), 0);
    assert!(pad.heard().is_empty());
    let heard = pad.rounds_end();
    assert_eq!(told(&heard, binding), [(MOVED, vec![15 * 256, -384])]);
    assert!(before_start(&heard, &pad.wm, binding));
    pad.server.swipe_moved(PAD, (1.0, 0.0), 0);
    pad.server.swipe_ended(PAD, false, 0);
    let heard = pad.rounds_end();
    assert_eq!(
        told(&heard, binding),
        [(MOVED, vec![16 * 256, -384]), (ENDED, vec![0])]
    );
    let heard = pad.rounds_end();
    assert!(told(&heard, binding).is_empty());
    assert_eq!(pad.wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn nothing_is_told_during_an_open_round_and_it_comes_in_the_next() {
    let mut pad = pad();
    let binding = pad.bound(4);
    pad.manage_round();
    pad.server.swipe_began(PAD, 4, 0);
    pad.server.swipe_ended(PAD, true, 0);
    assert!(told(&pad.heard(), binding).is_empty());
    let heard = pad.wm.finish(&mut pad.server, MANAGE_FINISH);
    assert!(told(&heard, binding).is_empty());
    let heard = pad.wm.finish(&mut pad.server, RENDER_FINISH);
    assert_eq!(told(&heard, binding), [(BEGAN, vec![]), (ENDED, vec![1])]);
    assert!(before_start(&heard, &pad.wm, binding));
}

#[test]
fn a_swipe_of_other_fingers_or_of_a_binding_not_yet_enabled_reaches_nobody_and_starts_no_round() {
    let mut pad = pad();
    let binding = pad.binds(3);
    pad.manage_round();
    pad.wm.wire.send(binding, ENABLE, &[]);
    hears_all(&mut pad.server);
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_ended(PAD, false, 0);
    pad.rounds_end();
    pad.server.swipe_began(PAD, 4, 0);
    pad.server.swipe_moved(PAD, (3.0, 3.0), 0);
    pad.server.swipe_ended(PAD, false, 0);
    let heard = pad.heard();
    assert!(heard.is_empty());
    pad.server.swipe_began(PAD, 3, 0);
    let heard = pad.heard();
    assert_eq!(told(&heard, binding), [(BEGAN, vec![])]);
    pad.rounds_end();
    pad.manage_round();
    pad.wm.wire.send(binding, DISABLE, &[]);
    pad.rounds_end();
    pad.server.swipe_ended(PAD, false, 0);
    assert_eq!(told(&pad.heard(), binding), [(ENDED, vec![0])]);
    pad.rounds_end();
    pad.server.swipe_began(PAD, 3, 0);
    assert!(pad.heard().is_empty());
}

#[test]
fn a_swipe_binding_for_two_or_five_fingers_or_a_second_for_three_lets_the_window_manager_go() {
    for fingers in [2, 5] {
        let mut pad = pad();
        pad.binds(fingers);
        assert_eq!(pad.error().map(|(code, _)| code), Some(INVALID_SWIPE));
        assert!(!pad.server.wm.in_control());
    }
    let mut pad = pad();
    pad.binds(3);
    pad.binds(4);
    hears_all(&mut pad.server);
    assert!(pad.server.wm.in_control());
    pad.binds(3);
    assert_eq!(pad.error().map(|(code, _)| code), Some(INVALID_SWIPE));
}

#[test]
fn enabling_a_swipe_outside_a_manage_round_lets_the_window_manager_go() {
    let mut pad = pad();
    let binding = pad.binds(3);
    pad.wm.wire.send(binding, ENABLE, &[]);
    assert_eq!(pad.error().map(|(code, _)| code), Some(SEQUENCE));
}

#[test]
fn a_binding_destroyed_during_its_swipe_is_told_nothing_more_and_a_new_one_can_take_its_fingers() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.server.swipe_began(PAD, 3, 0);
    pad.heard();
    pad.rounds_end();
    pad.wm.wire.send(binding, DESTROY, &[]);
    hears_all(&mut pad.server);
    pad.server.swipe_moved(PAD, (4.0, 4.0), 0);
    pad.server.swipe_ended(PAD, false, 0);
    let heard = pad.heard();
    assert!(told(&heard, binding).is_empty());
    assert_eq!(pad.wm.says(&heard, MANAGE_START), 0);
    let again = pad.bound(3);
    pad.server.swipe_began(PAD, 3, 0);
    assert_eq!(told(&pad.heard(), again), [(BEGAN, vec![])]);
}

#[test]
fn no_swipe_starts_during_a_drag_and_none_reaches_an_app() {
    let mut pad = pad();
    let binding = pad.bound(3);
    let button = pad.wm.wire.id();
    pad.wm
        .wire
        .send(pad.seat, GET_POINTER_BINDING, &words(&[button, LEFT, LOGO]));
    pad.manage_round();
    pad.wm.wire.send(button, ENABLE, &[]);
    pad.rounds_end();
    pad.server.key(SUPER, true);
    pad.server.button(MOUSE, LEFT, true);
    pad.heard();
    pad.wm.wire.send(pad.seat, OP_START_POINTER, &[]);
    pad.rounds_end();
    assert!(pad.server.wm.dragging());
    pad.hand.heard(&mut pad.server);
    pad.server.swipe_began(PAD, 3, 0);
    let mut heard = pad.heard();
    pad.wm.wire.send(pad.wm.manager, MANAGE_DIRTY, &[]);
    heard.extend(pad.rounds_end());
    heard.extend(pad.rounds_end());
    assert!(told(&heard, binding).is_empty());
    assert!(pad.hand.heard(&mut pad.server).is_empty());
}

#[test]
fn no_swipe_starts_during_a_stroke_and_a_stroke_ends_the_one_that_runs() {
    let mut pad = pad();
    tablet_comes(&mut pad.server);
    let mut pens = Pens::of(&mut pad.server, &mut pad.hand);
    let binding = pad.bound(3);
    let swipes = |pad: &mut Pad| {
        pad.server.swipe_began(PAD, 3, 0);
        pad.server.swipe_moved(PAD, (9.0, 0.0), 8);
        pad.server.swipe_ended(PAD, false, 16);
    };
    touches(&mut pad.server, (0.5, 0.5));
    swipes(&mut pad);
    assert!(told(&pad.until_quiet(), binding).is_empty());
    lifts(&mut pad.server, (0.5, 0.5));
    pad.server.swipe_began(PAD, 3, 0);
    assert_eq!(told(&pad.until_quiet(), binding), [(BEGAN, vec![])]);
    touches(&mut pad.server, (0.5, 0.5));
    pad.server.swipe_moved(PAD, (9.0, 0.0), 8);
    pad.server.swipe_ended(PAD, false, 16);
    assert_eq!(told(&pad.until_quiet(), binding), [(ENDED, vec![1])]);
    lifts(&mut pad.server, (0.5, 0.5));
    pad.binds_a_button();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.key(SUPER, false);
    pens.heard(&mut pad.server, &mut pad.hand);
    touches(&mut pad.server, (0.5, 0.5));
    swipes(&mut pad);
    assert!(told(&pad.until_quiet(), binding).is_empty());
    let heard = pens.heard(&mut pad.server, &mut pad.hand);
    assert!(pens.said(&heard).contains(&Says::Touches));
    assert!(pad.hand.pointer_heard(&heard, BUTTON).is_empty());
}

#[test]
fn when_the_window_manager_goes_its_swipe_goes_with_it() {
    let mut pad = pad();
    pad.bound(3);
    pad.server.swipe_began(PAD, 3, 0);
    pad.wm.finish(&mut pad.server, 0);
    hears_all(&mut pad.server);
    assert!(!pad.server.wm.in_control());
    assert!(!pad.server.wm.swipes().swiping());
    pad.server.swipe_moved(PAD, (1.0, 1.0), 0);
    pad.server.swipe_ended(PAD, false, 0);
    assert!(!pad.server.wm.swipes().waits());
}

const OTHER_PAD: bach_model::DeviceId = bach_model::DeviceId(6);

#[test]
fn another_touchpad_neither_moves_nor_ends_the_swipe_that_runs() {
    let mut pad = pad();
    let three = pad.bound(3);
    let four = pad.bound(4);
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_moved(PAD, (2.0, 0.0), 0);
    let heard = pad.heard();
    assert_eq!(told(&heard, three), [(BEGAN, vec![])]);
    pad.server.swipe_began(OTHER_PAD, 4, 0);
    pad.server.swipe_moved(OTHER_PAD, (50.0, 50.0), 0);
    pad.server.swipe_ended(OTHER_PAD, false, 0);
    pad.server.swipe_moved(PAD, (1.0, 0.0), 0);
    let heard = pad.rounds_end();
    assert_eq!(told(&heard, three), [(MOVED, vec![3 * 256, 0])]);
    assert!(told(&heard, four).is_empty());
    pad.server.swipe_ended(PAD, false, 0);
    let heard = pad.rounds_end();
    assert_eq!(told(&heard, three), [(ENDED, vec![0])]);
}

#[test]
fn a_console_switch_or_an_unplugged_touchpad_ends_the_swipe_as_cancelled_once() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.server.swipe_began(PAD, 3, 0);
    assert_eq!(told(&pad.heard(), binding), [(BEGAN, vec![])]);
    pad.rounds_end();
    pad.server.hands_away();
    pad.server.swipe_ended(PAD, false, 0);
    let heard = pad.heard();
    assert_eq!(told(&heard, binding), [(ENDED, vec![1])]);
    pad.rounds_end();
    pad.server.swipe_began(PAD, 3, 0);
    assert_eq!(told(&pad.heard(), binding), [(BEGAN, vec![])]);
    pad.rounds_end();
    pad.server.device_gone(OTHER_PAD);
    assert!(pad.heard().is_empty());
    pad.server.device_gone(PAD);
    assert_eq!(told(&pad.heard(), binding), [(ENDED, vec![1])]);
}

#[test]
fn a_swipe_that_begins_before_the_end_of_the_last_is_told_keeps_every_step() {
    let mut pad = pad();
    let three = pad.bound(3);
    let four = pad.bound(4);
    pad.manage_round();
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_ended(PAD, false, 0);
    pad.server.swipe_began(PAD, 4, 0);
    pad.server.swipe_moved(PAD, (1.0, 0.0), 0);
    pad.wm.finish(&mut pad.server, MANAGE_FINISH);
    let heard = pad.wm.finish(&mut pad.server, RENDER_FINISH);
    assert_eq!(told(&heard, three), [(BEGAN, vec![]), (ENDED, vec![0])]);
    assert_eq!(told(&heard, four), [(BEGAN, vec![]), (MOVED, vec![256, 0])]);
    let ended = heard
        .iter()
        .position(|(from, code, _)| *from == three && *code == ENDED);
    let began = heard
        .iter()
        .position(|(from, code, _)| *from == four && *code == BEGAN);
    assert!(ended < began);
    pad.server.swipe_moved(PAD, (1.0, 0.0), 0);
    pad.server.swipe_ended(PAD, true, 0);
    let heard = pad.rounds_end();
    assert_eq!(
        told(&heard, four),
        [(MOVED, vec![512, 0]), (ENDED, vec![1])]
    );
}

#[test]
fn the_steps_that_waited_for_a_round_are_told_with_their_times_before_the_end() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.manage_round();
    pad.server.swipe_began(PAD, 3, 700);
    pad.server.swipe_moved(PAD, (-8.0, 12.0), 708);
    pad.server.swipe_moved(PAD, (-292.0, 0.0), 790);
    pad.server.swipe_ended(PAD, false, 800);
    pad.wm.finish(&mut pad.server, MANAGE_FINISH);
    let heard = pad.wm.finish(&mut pad.server, RENDER_FINISH);
    let ours = heard.iter().filter(|(from, _, _)| *from == binding);
    let ours: Vec<_> = ours.map(|(_, code, body)| (*code, body.clone())).collect();
    let step = |after, dx: i32, dy: i32| {
        let at = [dx, dy].map(|by| (by * 256).cast_unsigned());
        (PASSED, words(&[after, at[0], at[1]]))
    };
    let moved = words(&[(-300_i32 * 256).cast_unsigned(), 12 * 256]);
    assert_eq!(
        ours,
        [
            (BEGAN, vec![]),
            step(8, -8, 12),
            step(90, -300, 12),
            step(100, -300, 12),
            (MOVED, moved),
            (ENDED, words(&[0]))
        ]
    );
}

#[test]
fn what_a_swipe_did_before_a_key_is_told_before_the_key_even_during_a_round() {
    let mut pad = pad();
    let binding = pad.bound(3);
    let button = pad.wm.wire.id();
    pad.wm
        .wire
        .send(pad.seat, GET_POINTER_BINDING, &words(&[button, LEFT, LOGO]));
    pad.manage_round();
    pad.wm.wire.send(button, ENABLE, &[]);
    pad.rounds_end();
    pad.server.key(SUPER, true);
    pad.heard();
    pad.manage_round();
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_moved(PAD, (-200.0, 0.0), 30);
    assert!(told(&pad.heard(), binding).is_empty());
    pad.server.button(MOUSE, LEFT, true);
    let heard = pad.heard();
    let far = (-200_i32) * 256;
    assert_eq!(
        told(&heard, binding),
        [(BEGAN, vec![]), (MOVED, vec![far, 0])]
    );
    let first = |object: u32| heard.iter().position(|(from, _, _)| *from == object);
    let last = heard.iter().rposition(|(from, _, _)| *from == binding);
    assert!(last < first(button), "{heard:?}");
    pad.server.swipe_ended(PAD, false, 40);
    assert!(told(&pad.heard(), binding).is_empty());
    pad.wm.finish(&mut pad.server, MANAGE_FINISH);
    let heard = pad.wm.finish(&mut pad.server, RENDER_FINISH);
    assert_eq!(told(&heard, binding), [(ENDED, vec![0])]);
}

#[test]
fn a_swipe_after_a_key_that_waits_is_told_after_that_key() {
    let mut pad = pad();
    let binding = pad.bound(3);
    let button = pad.binds_a_button();
    pad.heard();
    pad.manage_round();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.swipe_began(PAD, 3, 0);
    for at in 1..=100 {
        pad.server.swipe_moved(PAD, (-2.0, 0.0), at * 8);
    }
    pad.server.swipe_ended(PAD, false, 805);
    let heard = pad.rounds(3);
    let whole = (-200_i32) * 256;
    assert_eq!(
        told(&heard, binding),
        [(BEGAN, vec![]), (MOVED, vec![whole, 0]), (ENDED, vec![0])]
    );
    let first = heard.iter().position(|(from, _, _)| *from == binding);
    let last = heard.iter().rposition(|(from, _, _)| *from == button);
    assert_eq!(heard.iter().filter(|one| one.0 == button).count(), 2);
    assert!(last < first, "{heard:?}");
    let times: Vec<i32> = passed(&heard, binding).iter().map(|step| step[0]).collect();
    assert_eq!(times.len(), 64);
    assert_eq!((times[0], times[31]), (8, 256));
    assert_eq!((times[62], times[63]), (800, 805));
}

#[test]
fn a_swipe_that_waits_behind_a_key_goes_with_its_touchpad() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.binds_a_button();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_moved(PAD, (-200.0, 0.0), 30);
    pad.server.device_gone(PAD);
    let heard = pad.rounds(2);
    assert!(told(&heard, binding).is_empty());
}

#[test]
fn a_swipe_that_waits_tells_its_first_steps_as_one_that_does_not() {
    let steps = [(-6.0, 12.0), (-14.0, 0.0), (-80.0, 0.0), (-90.0, 0.0)];
    let told = [false, true].map(|waits| {
        let mut pad = pad();
        let binding = pad.bound(3);
        pad.binds_a_button();
        pad.manage_round();
        if waits {
            pad.server.button(MOUSE, LEFT, true);
            pad.server.button(MOUSE, LEFT, false);
        }
        pad.server.swipe_began(PAD, 3, 0);
        for (at, by) in (1..).zip(steps) {
            pad.server.swipe_moved(PAD, by, at * 8);
        }
        pad.server.swipe_ended(PAD, false, 40);
        let rounds = if waits { 3 } else { 1 };
        passed(&pad.rounds(rounds), binding)
    });
    assert_eq!(told[0].first(), Some(&vec![8, -6 * 256, 12 * 256]));
    assert_eq!(told[0].len(), 5);
    assert_eq!(told[0], told[1]);
}

#[test]
fn a_swipe_that_waits_is_only_for_the_binding_that_was_on_when_it_began() {
    let mut pad = pad();
    let old = pad.bound(3);
    let off = pad.binds(4);
    pad.binds_a_button();
    pad.manage_round();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    for fingers in [3, 4] {
        pad.server.swipe_began(PAD, fingers, 0);
        pad.server.swipe_moved(PAD, (-200.0, 0.0), 30);
        pad.server.swipe_ended(PAD, false, 40);
    }
    pad.wm.wire.send(off, ENABLE, &[]);
    pad.wm.wire.send(old, DESTROY, &[]);
    let new = pad.binds(3);
    pad.wm.wire.send(new, ENABLE, &[]);
    let heard = pad.rounds(3);
    for binding in [old, off, new] {
        assert!(told(&heard, binding).is_empty(), "{heard:?}");
    }
    pad.server.swipe_began(PAD, 3, 50);
    assert_eq!(told(&pad.heard(), new), [(BEGAN, vec![])]);
}

fn alternates(pad: &mut Pad) {
    pad.binds_a_button();
    pad.manage_round();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.swipe_began(PAD, 3, 0);
    for at in 1..=300 {
        pad.server.pointer_by(super::keeping::moved(1.0, 0.0));
        pad.server.swipe_moved(PAD, (-0.5, 0.0), at * 6);
    }
    pad.server.swipe_ended(PAD, false, 1810);
}

#[test]
fn a_swipe_and_a_mouse_that_move_at_once_do_not_fill_the_queue() {
    let mut pad = pad();
    let binding = pad.bound(3);
    let stood = pad.server.hands.input.pointer();
    alternates(&mut pad);
    let heard = pad.rounds(3);
    let whole = (-150_i32) * 256;
    assert_eq!(
        told(&heard, binding),
        [(BEGAN, vec![]), (MOVED, vec![whole, 0]), (ENDED, vec![0])]
    );
    assert_eq!(pad.server.hands.input.pointer().x, stood.x + 300 * 256);
    assert!(pad.server.wm.in_control());
}

#[test]
fn a_swipe_that_nobody_bound_waits_for_the_app_and_does_not_fill_the_queue() {
    let mut pad = pad();
    alternates(&mut pad);
    assert_eq!(pad.server.wm.waiting().len(), 5);
    pad.rounds(3);
    assert!(pad.server.wm.in_control());
}

#[test]
fn a_long_slow_swipe_that_waits_goes_as_far_as_one_that_does_not() {
    let told = [false, true].map(|waits| {
        let mut pad = pad();
        let binding = pad.bound(3);
        pad.binds_a_button();
        pad.manage_round();
        if waits {
            pad.server.button(MOUSE, LEFT, true);
            pad.server.button(MOUSE, LEFT, false);
        }
        pad.server.swipe_began(PAD, 3, 0);
        for at in 1..=80 {
            pad.server.swipe_moved(PAD, (-1.999, 0.0), at * 8);
        }
        pad.server.swipe_ended(PAD, false, 750);
        let rounds = if waits { 3 } else { 1 };
        told(&pad.rounds(rounds), binding)
    });
    assert_eq!(told[0], told[1]);
}

fn order(heard: &Heard, wanted: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let told = heard.iter().map(|(from, code, _)| (*from, *code));
    told.filter(|one| wanted.contains(one)).collect()
}

#[test]
fn what_the_mouse_did_before_during_and_after_a_swipe_is_told_in_that_order() {
    let mut pad = pad();
    let binding = pad.bound(3);
    let button = pad.binds_a_button();
    let (enter, leave) = ((pad.seat, 1), (pad.seat, 2));
    let (began, ended) = ((binding, BEGAN), (binding, ENDED));
    for by_a_click in [false, true] {
        pad.manage_round();
        pad.server.pointer_to(10.0, 10.0);
        pad.server.swipe_began(PAD, 3, 0);
        pad.server.pointer_to(960.0, 540.0);
        pad.server.swipe_moved(PAD, (-190.0, 0.0), 8);
        pad.server.swipe_ended(PAD, false, 16);
        pad.server.pointer_to(10.0, 10.0);
        assert!(order(&pad.heard(), &[enter, leave, began, ended]).is_empty());
        if by_a_click {
            pad.server.button(MOUSE, LEFT, true);
        }
        let heard = if by_a_click {
            pad.heard()
        } else {
            pad.rounds(1)
        };
        let mut wanted = vec![leave, began, enter, ended, leave];
        if by_a_click {
            wanted.push((button, 0));
        }
        assert_eq!(order(&heard, &wanted), wanted);
        pad.rounds(2);
        pad.server.pointer_to(960.0, 540.0);
        pad.rounds(1);
    }
}

#[test]
fn a_second_touchpad_is_not_heard_while_the_swipe_of_the_first_waits() {
    let mut pad = pad();
    let three = pad.bound(3);
    let four = pad.bound(4);
    pad.binds_a_button();
    pad.manage_round();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_began(OTHER_PAD, 4, 0);
    for at in 1..=200 {
        pad.server.swipe_moved(PAD, (-0.5, 0.0), at * 6);
        pad.server.swipe_moved(OTHER_PAD, (0.5, 0.0), at * 6);
    }
    pad.server.swipe_ended(PAD, false, 1210);
    pad.server.swipe_ended(OTHER_PAD, false, 1210);
    pad.server.swipe_began(OTHER_PAD, 4, 1220);
    pad.server.swipe_ended(OTHER_PAD, true, 1230);
    let heard = pad.rounds(3);
    let whole = (-100_i32) * 256;
    assert_eq!(
        told(&heard, three),
        [(BEGAN, vec![]), (MOVED, vec![whole, 0]), (ENDED, vec![0])]
    );
    assert_eq!(told(&heard, four), [(BEGAN, vec![]), (ENDED, vec![1])]);
    assert!(pad.server.wm.in_control());
}

#[test]
fn only_four_ended_swipes_wait_to_be_told() {
    let mut pad = pad();
    let binding = pad.bound(3);
    pad.manage_round();
    for at in 0..6 {
        pad.server.swipe_began(PAD, 3, at);
        pad.server.swipe_ended(PAD, false, at);
    }
    let heard = pad.rounds(1);
    assert_eq!(told(&heard, binding).len(), 8);
}

#[test]
fn a_window_that_closes_before_its_part_is_told_leaves_no_loose_pointer_event() {
    for goes_off in [false, true] {
        let mut pad = pad();
        let binding = pad.bound(3);
        pad.server.pointer_to(10.0, 10.0);
        pad.rounds(1);
        pad.manage_round();
        pad.server.pointer_to(960.0, 540.0);
        pad.server.swipe_began(PAD, 3, 0);
        if goes_off {
            pad.server.pointer_to(10.0, 10.0);
            pad.server.swipe_ended(PAD, false, 8);
        }
        pad.hand.app.easel.desk.wire.send(pad.top, 0, &[]);
        let heard = pad.rounds(2);
        let pointer = [1, 2, 6].map(|code| (pad.seat, code));
        assert!(order(&heard, &pointer).is_empty(), "{heard:?}");
        assert_eq!(order(&heard, &[(binding, BEGAN)]).len(), 1);
    }
}

#[test]
fn a_binding_that_goes_makes_room_for_the_swipes_of_another() {
    let mut pad = pad();
    let three = pad.bound(3);
    let four = pad.bound(4);
    pad.binds_a_button();
    pad.manage_round();
    pad.server.button(MOUSE, LEFT, true);
    pad.server.button(MOUSE, LEFT, false);
    pad.server.swipe_began(PAD, 3, 0);
    pad.server.swipe_moved(PAD, (-5.0, 0.0), 8);
    pad.wm.wire.send(three, DESTROY, &[]);
    pad.heard();
    pad.server.swipe_began(OTHER_PAD, 4, 10);
    pad.server.swipe_moved(PAD, (-5.0, 0.0), 12);
    pad.server.swipe_ended(PAD, false, 14);
    pad.server.swipe_ended(OTHER_PAD, false, 20);
    let heard = pad.rounds(3);
    assert_eq!(told(&heard, four), [(BEGAN, vec![]), (ENDED, vec![0])]);

    let mut pad = self::pad();
    let three = pad.bound(3);
    let four = pad.bound(4);
    pad.manage_round();
    for at in 0..4 {
        pad.server.swipe_began(PAD, 3, at);
        pad.server.swipe_ended(PAD, false, at);
    }
    pad.wm.wire.send(three, DESTROY, &[]);
    pad.heard();
    pad.server.swipe_began(PAD, 4, 10);
    pad.server.swipe_ended(PAD, false, 20);
    let heard = pad.rounds(1);
    assert_eq!(told(&heard, four), [(BEGAN, vec![]), (ENDED, vec![0])]);
}

#[test]
fn the_pointer_leaves_a_window_that_closes_before_it_enters_the_next_one() {
    let mut pad = pad_with(&[(800, 600), (400, 300)]);
    let binding = pad.bound(3);
    let button = pad.binds_a_button();
    pad.server.pointer_to(10.0, 10.0);
    pad.rounds(1);
    pad.manage_round();
    pad.server.pointer_to(960.0, 540.0);
    pad.server.swipe_began(PAD, 3, 0);
    pad.hand.app.easel.desk.wire.send(pad.top, 0, &[]);
    pad.heard();
    pad.server.pointer_to(950.0, 540.0);
    pad.server.button(MOUSE, LEFT, true);
    let heard = pad.heard();
    let (enter, leave) = ((pad.seat, 1), (pad.seat, 2));
    let wanted = [enter, (binding, BEGAN), leave, enter, (button, 0)];
    assert_eq!(order(&heard, &wanted), wanted);
}

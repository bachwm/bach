use bach_config::{Keyboard, LOCK_KEY};
use bach_model::DeviceId;

use super::hands::{Hand, Heard as AppHeard, LEFT, MOUSE};
use super::keeping::moved;
use super::lifecycle::server;
use super::lock::MayLock;
use super::managers::{
    FOCUS, Heard, LATE, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, SEAT, SEQUENCE,
    SET_POSITION, WINDOW, Wm, ended_after, of,
};
use super::toplevels::lit;
use super::wire::{error, hears_all, word, words};
use super::wm::Life;
use super::*;

pub(super) const BOARD: DeviceId = DeviceId(2);
pub(super) const OTHER_BOARD: DeviceId = DeviceId(3);
pub(super) const SUPER: u32 = 125;
pub(super) const SHIFT: u32 = 42;
const TAB: u32 = 15;
const Q: u32 = 16;
pub(super) const A: u32 = 30;

const SYM_Q: u32 = 0x71;
const SYM_J: u32 = 0x6a;
const J: u32 = 36;
const BACH_S: [u32; 3] = [29, 56, SHIFT];
const RETURN: u32 = 28;
const R: u32 = 19;
const L: u32 = 38;
pub(super) const LOGO: u32 = 64;
const ESCAPE: u32 = 1;
const SYM_ESCAPE: u32 = 0xff1b;

pub(super) const GET_KEY_BINDING: u32 = 3;
const EAT_NEXT_KEY: u32 = 4;
const CANCEL_EAT_NEXT_KEY: u32 = 5;
const ATE_UNBOUND_KEY: u32 = 0;
const WATCH_MODIFIERS: u32 = 10;
const MODIFIERS_LET_GO: u32 = 7;

const STOP: u32 = 0;
const BINDING_DESTROY: u32 = 0;
const SEAT_DESTROY: u32 = 0;
pub(super) const ENABLE: u32 = 1;
pub(super) const REPEAT: u32 = 5;
pub(super) const PRESSED: u32 = 0;
pub(super) const RELEASED: u32 = 1;
pub(super) const REPEATED: u32 = 2;

const INVALID_MODIFIERS: u32 = 5;
const TOO_MANY_BINDINGS: u32 = 6;

const KEY: u32 = 3;
pub(super) const DOWN: u32 = 1;
pub(super) const UP: u32 = 0;

pub(super) struct Desk {
    pub(super) server: Server,
    pub(super) hand: Hand,
    pub(super) wm: Wm,
    seat: u32,
}

fn desk(keyboard: Option<Keyboard>) -> Desk {
    let mut server = server();
    server.keyboard(keyboard.as_ref());
    server.screens(&lit(1920, 1080));
    desk_of(server)
}

pub(super) fn desk_of(mut server: Server) -> Desk {
    let mut hand = Hand::new(&mut server, "wm-bindings");
    hand.shows(&mut server, 400, 300);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    Desk {
        server,
        hand,
        wm,
        seat,
    }
}

impl Desk {
    pub(super) fn binds(&mut self, sym: u32, mods: u32) -> u32 {
        let binding = self.wm.wire.id();
        self.wm
            .wire
            .send(self.seat, GET_KEY_BINDING, &words(&[binding, sym, mods]));
        binding
    }

    pub(super) fn rounds_end(&mut self) -> Heard {
        let mut heard = self.wm.finish(&mut self.server, MANAGE_FINISH);
        heard.extend(self.wm.finish(&mut self.server, RENDER_FINISH));
        assert!(error(&self.wm.wire.take()).is_none());
        heard
    }

    pub(super) fn key(&mut self, device: DeviceId, code: u32, down: bool) {
        self.server.key_from(device, code, down);
    }

    pub(super) fn app_keys(&mut self) -> Vec<(u32, u32)> {
        let heard = self.hand.heard(&mut self.server);
        keys(&self.hand, &heard)
    }

    pub(super) fn wm_heard(&mut self) -> Heard {
        self.wm.heard(&mut self.server)
    }
}

pub(super) fn keys(hand: &Hand, heard: &AppHeard) -> Vec<(u32, u32)> {
    hand.keyboard_heard(heard, KEY)
        .iter()
        .map(|body| (word(body, 8), word(body, 12)))
        .collect()
}

fn super_q_bound() -> (Desk, u32) {
    let mut desk = desk(None);
    let binding = desk.binds(SYM_Q, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.rounds_end();
    desk.app_keys();
    (desk, binding)
}

#[test]
fn a_bound_key_reaches_the_window_manager_and_not_the_app() {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.key(BOARD, Q, false);
    assert!(of(&desk.wm_heard(), binding, RELEASED).is_empty());
    let heard = desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    desk.wm.finish(&mut desk.server, RENDER_FINISH);
    desk.key(BOARD, SUPER, false);
    assert_eq!(desk.app_keys(), [(SUPER, DOWN)]);
    desk.rounds_end();
    assert_eq!(desk.app_keys(), [(SUPER, UP)]);
    assert!(error(&desk.wm.wire.take()).is_none());
}

#[test]
fn escape_during_a_drag_cancels_it_and_reaches_neither_the_window_manager_nor_an_app() {
    let mut desk = desk(None);
    let binding = desk.binds(SYM_ESCAPE, 0);
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.rounds_end();
    desk.app_keys();
    desk.server.button(MOUSE, LEFT, true);
    assert!(desk.server.hands.input.carry(&desk.server.shell.windows));
    desk.key(BOARD, ESCAPE, true);
    desk.key(BOARD, ESCAPE, false);
    assert!(!desk.server.hands.input.is_carrying());
    assert!(of(&desk.wm_heard(), binding, PRESSED).is_empty());
    assert!(desk.app_keys().is_empty());
    desk.key(BOARD, ESCAPE, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
}

#[test]
fn a_binding_is_not_matched_until_its_manage_round_ends() {
    let mut desk = desk(None);
    let binding = desk.binds(SYM_Q, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.wm.heard(&mut desk.server);
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.key(BOARD, Q, false);
    desk.key(BOARD, SUPER, false);
    assert!(of(&desk.wm_heard(), binding, PRESSED).is_empty());
    assert_eq!(
        desk.app_keys(),
        [(SUPER, DOWN), (Q, DOWN), (Q, UP), (SUPER, UP)]
    );
}

#[test]
fn enabling_a_binding_outside_a_manage_round_drops_the_window_manager() {
    let mut desk = desk(None);
    desk.rounds_end();
    let binding = desk.binds(SYM_Q, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    let (bytes, ended) = ended_after(&mut desk.wm.wire, &mut desk.server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, SEQUENCE, "{said}");
    assert!(ended);
    assert!(!desk.server.wm.in_control());
}

#[test]
fn a_binding_with_a_modifier_that_does_not_exist_drops_the_window_manager() {
    let mut desk = desk(None);
    desk.binds(SYM_Q, LOGO | 2);
    let (bytes, ended) = ended_after(&mut desk.wm.wire, &mut desk.server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, INVALID_MODIFIERS, "{said}");
    assert!(ended);
}

#[test]
fn more_bindings_than_bach_keeps_drop_the_window_manager() {
    let mut desk = desk(None);
    for sym in 0..bach_model::BINDINGS as u32 {
        desk.binds(0x61 + sym, 0);
        if sym % 64 == 63 {
            hears_all(&mut desk.server);
        }
    }
    desk.wm.heard(&mut desk.server);
    assert!(desk.server.wm.in_control());
    desk.binds(SYM_Q, 0);
    let (bytes, ended) = ended_after(&mut desk.wm.wire, &mut desk.server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, TOO_MANY_BINDINGS, "{said}");
    assert!(ended);
}

#[test]
fn keys_after_a_binding_wait_for_the_manage_round_and_then_reach_the_app_in_order() {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.key(BOARD, Q, false);
    desk.key(BOARD, SUPER, false);
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert_eq!(desk.app_keys(), [(SUPER, DOWN)]);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, PRESSED).len(), 1);
    let heard = desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    assert_eq!(of(&heard, binding, RELEASED).len(), 1);
    desk.wm.finish(&mut desk.server, RENDER_FINISH);
    assert!(desk.app_keys().is_empty());
    desk.rounds_end();
    assert_eq!(desk.app_keys(), [(SUPER, UP), (A, DOWN), (A, UP)]);
}

#[test]
fn bach_s_own_keys_do_not_wait_for_a_window_manager_that_holds_its_round() {
    for code in [RETURN, R, L] {
        let (mut desk, _) = super_q_bound();
        desk.server.may_lock(MayLock::Only(None));
        desk.server.lock_key_is(Some(LOCK_KEY));
        desk.key(BOARD, SUPER, true);
        desk.key(BOARD, Q, true);
        desk.wm_heard();
        desk.app_keys();
        desk.key(BOARD, Q, false);
        desk.key(BOARD, SUPER, false);
        desk.key(BOARD, A, true);
        desk.key(BOARD, A, false);
        assert_eq!(desk.app_keys(), [], "they wait for the round");
        desk.server.manager_life();
        for held in BACH_S {
            desk.key(BOARD, held, true);
        }
        assert!(desk.server.manager_life().is_empty() && !desk.server.locked());
        desk.key(BOARD, code, true);
        let told = desk.server.manager_life();
        let emergency = told.iter().any(|told| matches!(told, Life::EmergencyKey));
        let restart = told.iter().any(|told| matches!(told, Life::RestartKey));
        assert_eq!(
            (emergency, restart, desk.server.locked()),
            (code == RETURN, code == R, code == L)
        );
        desk.key(BOARD, code, false);
        for held in BACH_S {
            desk.key(BOARD, held, false);
        }
        desk.rounds_end();
        desk.rounds_end();
        let heard = desk.app_keys();
        assert!(heard.iter().all(|(key, _)| *key != code), "{heard:?}");
        assert_eq!(heard.contains(&(A, DOWN)), code != L);
    }
}

#[test]
fn a_layout_changed_while_a_round_is_held_makes_no_difference_for_the_lock_key() {
    const ALTGR: u32 = 100;
    const ALT: u32 = 56;
    const SPACE: u32 = 57;
    let (mut desk, _) = super_q_bound();
    desk.server.keyboard(Some(&Keyboard {
        layout: Some("us,pl".to_string()),
        options: Some("grp:win_space_toggle".to_string()),
        ..Keyboard::default()
    }));
    desk.server.may_lock(MayLock::Only(None));
    desk.server.lock_key_is(bach_config::wm::chord("Alt+l"));
    for (code, down) in [(SUPER, true), (Q, true), (Q, false)] {
        desk.key(BOARD, code, down);
    }
    desk.wm_heard();
    let types = |desk: &mut Desk, alt| {
        for (code, down) in [(alt, true), (L, true), (L, false), (alt, false)] {
            desk.key(BOARD, code, down);
        }
        desk.server.locked()
    };
    assert!(!types(&mut desk, ALTGR));
    for (code, down) in [(SPACE, true), (SPACE, false), (SUPER, false)] {
        desk.key(BOARD, code, down);
    }
    assert!(!types(&mut desk, ALTGR));
    assert!(types(&mut desk, ALT));
    desk.server.opens();
    desk.rounds_end();
    desk.rounds_end();
    assert!(!types(&mut desk, ALTGR));
    assert!(types(&mut desk, ALT));
}

#[test]
fn a_key_pressed_while_a_round_is_held_is_still_down_after_the_lock_until_it_is_let_go() {
    let (mut desk, _) = super_q_bound();
    desk.server.may_lock(MayLock::Only(None));
    desk.server.lock_key_is(Some(LOCK_KEY));
    for (code, down) in [(SUPER, true), (Q, true), (Q, false), (SUPER, false)] {
        desk.key(BOARD, code, down);
    }
    desk.wm_heard();
    desk.key(BOARD, A, true);
    for down in [true, false] {
        for code in BACH_S.into_iter().chain([L]) {
            desk.key(BOARD, code, down);
        }
    }
    assert!(desk.server.locked());
    desk.rounds_end();
    desk.rounds_end();
    assert!(!desk.server.no_key_is_down());
    desk.key(BOARD, A, false);
    assert!(desk.server.no_key_is_down());
}

#[test]
fn a_round_is_not_late_for_the_time_in_which_bach_itself_stood_still() {
    for stood in [true, false] {
        let (mut desk, _binding) = super_q_bound();
        let pulse = Pulse::default();
        desk.server.has_the_pulse(pulse.clone());
        desk.key(BOARD, SUPER, true);
        desk.key(BOARD, Q, true);
        let heard = desk.wm_heard();
        assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
        if stood {
            let _busy = pulse.busy(Doing::Drawing);
            std::thread::sleep(Duration::from_millis(120));
        }
        desk.server.wm.clock += 1100;
        desk.server.wm_tick();
        assert_eq!(desk.server.wm.in_control(), stood);
    }
}

#[test]
fn a_finish_that_is_read_late_in_long_work_still_counts() {
    for long in [true, false] {
        let (mut desk, _binding) = super_q_bound();
        let pulse = Pulse::default();
        desk.server.has_the_pulse(pulse.clone());
        desk.key(BOARD, SUPER, true);
        desk.key(BOARD, Q, true);
        let heard = desk.wm_heard();
        assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
        desk.server.wm.clock += 900;
        desk.server.wm_tick();
        let _busy = long.then(|| pulse.busy(Doing::Clients));
        if long {
            std::thread::sleep(Duration::from_millis(120));
        }
        desk.server.wm.clock += 120;
        desk.server.wm_finishes(bach_model::RoundKind::Manage);
        assert_eq!(desk.server.wm.in_control(), long);
    }
}

#[test]
fn more_waiting_input_than_bach_keeps_lets_the_window_manager_go_and_the_keys_reach_the_app() {
    let (mut desk, _binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.key(BOARD, Q, false);
    desk.key(BOARD, SUPER, false);
    desk.wm_heard();
    let pairs = (bach_model::QUEUED - 2) / 2;
    for _ in 0..pairs {
        desk.key(BOARD, A, true);
        desk.key(BOARD, A, false);
    }
    assert!(desk.server.wm.in_control());
    desk.key(BOARD, A, true);
    let bytes = desk.wm.wire.read(&mut desk.server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, LATE, "{said}");
    assert!(!desk.server.wm.in_control());
    let typed = desk.app_keys();
    assert_eq!(typed.len(), 3 + 2 * pairs);
    assert_eq!(typed.first(), Some(&(SUPER, DOWN)));
    assert_eq!(typed.last(), Some(&(A, DOWN)));
}

#[test]
fn safe_modes_super_keys_reach_the_app_while_a_window_manager_is_in_control() {
    let mut desk = desk(None);
    desk.rounds_end();
    desk.app_keys();
    let before = desk.server.windows().stack().len();
    for (code, down) in [
        (SUPER, true),
        (TAB, true),
        (TAB, false),
        (SHIFT, true),
        (Q, true),
        (Q, false),
        (SHIFT, false),
        (SUPER, false),
    ] {
        desk.key(BOARD, code, down);
    }
    let typed = desk.app_keys();
    assert!(typed.contains(&(TAB, DOWN)), "{typed:?}");
    assert!(typed.contains(&(Q, DOWN)), "{typed:?}");
    assert_eq!(desk.server.windows().stack().len(), before);
}

#[test]
fn a_binding_that_asks_for_repeat_repeats_at_the_keyboards_rate() {
    let keyboard = Keyboard {
        repeat_delay_ms: Some(300),
        repeat_rate: Some(20),
        ..Keyboard::default()
    };
    let mut desk = desk(Some(keyboard));
    let binding = desk.binds(SYM_Q, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.wm.wire.send(binding, REPEAT, &[]);
    desk.rounds_end();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.rounds_end();
    desk.server.wm.clock += 299;
    desk.server.wm_tick();
    assert!(of(&desk.wm_heard(), binding, REPEATED).is_empty());
    desk.server.wm.clock += 1;
    desk.server.wm_tick();
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, binding, REPEATED).len(), 1);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.server.wm.clock += 50;
    desk.server.wm_tick();
    assert!(of(&desk.wm_heard(), binding, REPEATED).is_empty());
    let heard = desk.rounds_end();
    assert_eq!(of(&heard, binding, REPEATED).len(), 1);
    desk.rounds_end();
    desk.key(BOARD, Q, false);
    assert_eq!(of(&desk.wm_heard(), binding, RELEASED).len(), 1);
    desk.rounds_end();
    desk.server.wm.clock += 1_000;
    desk.server.wm_tick();
    assert!(of(&desk.wm_heard(), binding, REPEATED).is_empty());
}

#[test]
fn a_destroyed_binding_s_key_is_released_to_nobody() {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.wm_heard();
    desk.wm.wire.send(binding, BINDING_DESTROY, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.key(BOARD, Q, false);
    assert!(of(&desk.wm_heard(), binding, RELEASED).is_empty());
    assert_eq!(desk.app_keys(), [(SUPER, DOWN)]);
    desk.wm.finish(&mut desk.server, RENDER_FINISH);
    desk.key(BOARD, Q, true);
    assert_eq!(desk.app_keys(), [(Q, DOWN)]);
}

#[test]
fn a_window_manager_that_takes_over_hears_its_own_bindings_and_not_its_predecessors() {
    let (mut desk, _binding) = super_q_bound();
    desk.wm.finish(&mut desk.server, STOP);
    assert!(!desk.server.wm.in_control());
    let (mut next, heard) = Wm::binds(&mut desk.server);
    let seat = next.made(&heard, SEAT)[0];
    let binding = next.wire.id();
    next.wire
        .send(seat, GET_KEY_BINDING, &words(&[binding, SYM_Q, LOGO]));
    next.wire.send(binding, ENABLE, &[]);
    next.finish(&mut desk.server, MANAGE_FINISH);
    next.finish(&mut desk.server, RENDER_FINISH);
    assert!(error(&next.wire.take()).is_none());
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&next.heard(&mut desk.server), binding, PRESSED).len(), 1);
}

#[test]
fn when_the_window_manager_goes_its_held_key_is_released_to_nobody_and_waiting_keys_reach_the_app()
{
    let (mut desk, _binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    desk.wm_heard();
    desk.wm.finish(&mut desk.server, STOP);
    desk.wm_heard();
    assert!(!desk.server.wm.in_control());
    desk.key(BOARD, Q, false);
    desk.key(BOARD, SUPER, false);
    assert_eq!(
        desk.app_keys(),
        [(SUPER, DOWN), (A, DOWN), (A, UP), (SUPER, UP)]
    );
}

#[test]
fn a_keyboard_that_goes_takes_its_waiting_keys_with_it() {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    desk.key(OTHER_BOARD, A, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.server.device_gone(OTHER_BOARD);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    assert_eq!(desk.app_keys(), [(SUPER, DOWN)]);
}

#[test]
fn a_binding_held_on_a_keyboard_that_goes_hears_its_release() {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.rounds_end();
    desk.server.device_gone(BOARD);
    assert_eq!(of(&desk.wm_heard(), binding, RELEASED).len(), 1);
    assert_eq!(desk.app_keys(), [(SUPER, DOWN), (SUPER, UP)]);
}

#[test]
fn the_next_key_is_eaten_when_the_window_manager_asks() {
    let (mut desk, _binding) = super_q_bound();
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, EAT_NEXT_KEY, &[]);
    desk.rounds_end();
    desk.key(BOARD, A, true);
    let heard = desk.wm_heard();
    assert_eq!(of(&heard, desk.seat, ATE_UNBOUND_KEY).len(), 1);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.key(BOARD, A, false);
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert_eq!(desk.app_keys(), [(A, DOWN), (A, UP)]);
}

#[test]
fn a_cancelled_eat_eats_nothing() {
    let (mut desk, _binding) = super_q_bound();
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, EAT_NEXT_KEY, &[]);
    desk.wm.wire.send(desk.seat, CANCEL_EAT_NEXT_KEY, &[]);
    desk.rounds_end();
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert!(of(&desk.wm_heard(), desk.seat, ATE_UNBOUND_KEY).is_empty());
    assert_eq!(desk.app_keys(), [(A, DOWN), (A, UP)]);
}

#[test]
fn super_q_matches_while_a_layout_without_latin_letters_is_active() {
    let keyboard = Keyboard {
        layout: Some("ru,us".into()),
        ..Keyboard::default()
    };
    let mut desk = desk(Some(keyboard));
    let binding = desk.binds(SYM_Q, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    desk.rounds_end();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
}

#[test]
fn keys_that_waited_reach_the_window_the_window_manager_chose_once_its_manage_round_ends() {
    let mut desk = desk(None);
    let mut other = Hand::new(&mut desk.server, "wm-bindings-other");
    other.shows(&mut desk.server, 400, 300);
    let binding = desk.binds(SYM_J, LOGO);
    desk.wm.wire.send(binding, ENABLE, &[]);
    let heard = desk.rounds_end();
    let windows = desk.wm.made(&heard, WINDOW);
    assert_eq!(windows.len(), 1);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let node = desk.wm.node(windows[0]);
    desk.wm.wire.send(node, SET_POSITION, &words(&[900, 100]));
    desk.wm.finish(&mut desk.server, RENDER_FINISH);
    desk.app_keys();
    other.heard(&mut desk.server);
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, J, true);
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.wm.wire.send(desk.seat, FOCUS, &words(&[windows[0]]));
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let heard = other.heard(&mut desk.server);
    assert_eq!(keys(&other, &heard), [(A, DOWN), (A, UP)]);
    assert_eq!(desk.app_keys(), [(SUPER, DOWN)]);
}

#[test]
fn a_window_manager_that_destroys_its_seat_eats_no_more_keys() {
    let mut desk = desk(None);
    desk.wm.wire.send(desk.seat, EAT_NEXT_KEY, &[]);
    desk.rounds_end();
    desk.app_keys();
    desk.wm.wire.send(desk.seat, SEAT_DESTROY, &[]);
    desk.wm_heard();
    desk.key(BOARD, A, true);
    desk.key(BOARD, A, false);
    assert_eq!(desk.app_keys(), [(A, DOWN), (A, UP)]);
    let heard = desk.wm_heard();
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_console_switch_forgets_the_pointer_input_that_waited() {
    let (mut desk, binding) = super_q_bound();
    let before = desk.server.pointer_spot();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.server.pointer_by(moved(40.0, 30.0));
    desk.server.hands_away();
    desk.rounds_end();
    desk.rounds_end();
    assert_eq!(desk.server.pointer_spot(), before);
}

fn super_watched() -> (Desk, u32) {
    let (mut desk, binding) = super_q_bound();
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, true);
    assert_eq!(of(&desk.wm_heard(), binding, PRESSED).len(), 1);
    desk.wm
        .wire
        .send(desk.seat, WATCH_MODIFIERS, &words(&[LOGO]));
    (desk, binding)
}

fn let_go(desk: &Desk, heard: &Heard) -> usize {
    of(heard, desk.seat, MODIFIERS_LET_GO).len()
}

#[test]
fn watched_modifiers_that_are_let_go_are_told_once_and_the_next_key_waits_for_the_round() {
    let (mut desk, _binding) = super_watched();
    let heard = desk.rounds_end();
    assert_eq!(let_go(&desk, &heard), 0);
    desk.key(BOARD, Q, false);
    let heard = desk.rounds_end();
    assert_eq!(let_go(&desk, &heard), 0);
    desk.app_keys();
    desk.key(BOARD, SUPER, false);
    desk.key(BOARD, A, true);
    let heard = desk.wm_heard();
    assert_eq!(let_go(&desk, &heard), 1);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    assert_eq!(desk.app_keys(), [(SUPER, UP)]);
    desk.rounds_end();
    assert_eq!(desk.app_keys(), [(A, DOWN)]);
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, SUPER, false);
    let heard = desk.wm_heard();
    assert_eq!(let_go(&desk, &heard), 0);
}

#[test]
fn modifiers_let_go_before_the_watch_begins_are_told_before_any_waiting_key() {
    let (mut desk, binding) = super_watched();
    desk.key(BOARD, SUPER, false);
    desk.key(BOARD, SUPER, true);
    desk.key(BOARD, Q, false);
    desk.key(BOARD, Q, true);
    let heard = desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    assert_eq!(let_go(&desk, &heard), 1);
    assert!(of(&heard, binding, PRESSED).is_empty());
}

#[test]
fn a_super_key_on_another_keyboard_keeps_the_watch() {
    let (mut desk, _binding) = super_watched();
    desk.key(BOARD, Q, false);
    desk.rounds_end();
    desk.rounds_end();
    desk.key(OTHER_BOARD, SUPER, true);
    desk.key(BOARD, SUPER, false);
    let heard = desk.wm_heard();
    assert_eq!(let_go(&desk, &heard), 0);
    desk.server.device_gone(OTHER_BOARD);
    let heard = desk.wm_heard();
    assert_eq!(let_go(&desk, &heard), 1);
}

#[test]
fn a_console_switch_lets_go_of_watched_modifiers() {
    let (mut desk, _binding) = super_watched();
    desk.key(BOARD, Q, false);
    desk.rounds_end();
    desk.rounds_end();
    desk.server.hands_away();
    let heard = desk.wm_heard();
    assert_eq!(let_go(&desk, &heard), 1);
}

#[test]
fn a_watch_is_taken_back_with_no_modifier_or_with_the_seat() {
    for seat_goes in [true, false] {
        let (mut desk, _binding) = super_watched();
        if seat_goes {
            desk.wm.wire.send(desk.seat, SEAT_DESTROY, &[]);
        } else {
            desk.wm.wire.send(desk.seat, WATCH_MODIFIERS, &words(&[0]));
        }
        desk.rounds_end();
        desk.key(BOARD, Q, false);
        desk.rounds_end();
        desk.key(BOARD, SUPER, false);
        let heard = desk.wm_heard();
        assert_eq!(let_go(&desk, &heard), 0);
    }
}

#[test]
fn a_watch_for_a_modifier_that_does_not_exist_or_outside_a_round_drops_the_window_manager() {
    for (mods, in_round, wanted) in [(2, true, INVALID_MODIFIERS), (LOGO, false, SEQUENCE)] {
        let mut desk = desk(None);
        if !in_round {
            desk.rounds_end();
        }
        desk.wm
            .wire
            .send(desk.seat, WATCH_MODIFIERS, &words(&[mods]));
        let (bytes, ended) = ended_after(&mut desk.wm.wire, &mut desk.server);
        assert_eq!(error(&bytes).unwrap().0, wanted);
        assert!(ended);
    }
}

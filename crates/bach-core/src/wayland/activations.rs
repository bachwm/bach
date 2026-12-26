use bach_model::WindowId;

use super::activation::{LASTS_MS, TOKENS};
use super::hands::{BUTTON, Hand, LEFT, MOUSE};
use super::lifecycle::server;
use super::locking::{Locker, lit as output};
use super::managers::{
    FOCUS, HIDE, Heard, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, SEAT, WINDOW, Wm, of, text_of,
};
use super::toplevels::{Win, lit};
use super::wire::{bind, error, globals, text, word, words};
use super::*;

const GET_ACTIVATION_TOKEN: u32 = 1;
const ACTIVATE: u32 = 2;
const SET_SERIAL: u32 = 0;
const COMMIT: u32 = 3;
const DESTROY_TOKEN: u32 = 4;
const DONE: u32 = 0;
const ACTIVATION_REQUESTED: u32 = 12;
const UNTRUSTED: u32 = 0;
const TRUSTED: u32 = 1;

pub(super) fn activator(hand: &mut Hand, server: &mut Server) -> u32 {
    let wire = &mut hand.app.easel.desk.wire;
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let found = globals(&wire.read(server), registry);
    let (name, _) = found
        .iter()
        .find(|(_, interface)| interface == "xdg_activation_v1")
        .unwrap();
    let activation = wire.id();
    wire.send(
        registry,
        0,
        &bind(*name, "xdg_activation_v1", 1, activation),
    );
    activation
}

fn done_with(hand: &mut Hand, object: u32) {
    hand.app.easel.desk.wire.send(object, 0, &[]);
}

pub(super) fn token(hand: &mut Hand, server: &mut Server, serial: Option<u32>) -> String {
    let activation = activator(hand, server);
    let seat = hand.seat;
    let wire = &mut hand.app.easel.desk.wire;
    let token = wire.id();
    wire.send(activation, GET_ACTIVATION_TOKEN, &words(&[token]));
    if let Some(serial) = serial {
        wire.send(token, SET_SERIAL, &words(&[serial, seat]));
    }
    wire.send(token, COMMIT, &[]);
    let heard = hand.heard(server);
    let done: Vec<String> = heard
        .iter()
        .filter(|(from, opcode, _)| *from == token && *opcode == DONE)
        .filter_map(|(_, _, body)| text_of(body))
        .collect();
    assert_eq!(done.len(), 1);
    hand.app.easel.desk.wire.send(token, DESTROY_TOKEN, &[]);
    done_with(hand, activation);
    done[0].clone()
}

pub(super) fn activates(hand: &mut Hand, server: &mut Server, token: &str, win: &Win) {
    let activation = activator(hand, server);
    let mut args = text(token);
    args.extend(words(&[win.surface]));
    hand.app.easel.desk.wire.send(activation, ACTIVATE, &args);
    done_with(hand, activation);
    hand.heard(server);
}

pub(super) fn clicked(hand: &mut Hand, server: &mut Server) -> u32 {
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(server);
    let pressed = hand.pointer_heard(&heard, BUTTON);
    word(&pressed[0], 0)
}

fn order(server: &Server) -> Vec<WindowId> {
    server
        .windows()
        .stack()
        .iter()
        .map(|window| window.id)
        .collect()
}

struct Two {
    server: Server,
    under: Hand,
    under_win: Win,
    over: Hand,
    over_win: Win,
    ids: (WindowId, WindowId),
}

fn two(what: &str) -> Two {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut under = Hand::new(&mut server, &format!("{what}-under"));
    let under_win = under.shows(&mut server, 400, 300);
    let mut over = Hand::new(&mut server, &format!("{what}-over"));
    let over_win = over.shows(&mut server, 200, 100);
    server.pointer_to(500.0, 400.0);
    under.heard(&mut server);
    over.heard(&mut server);
    let stack = order(&server);
    let ids = (stack[0], stack[1]);
    assert_eq!(server.windows().keyboard(), Some(ids.1));
    Two {
        server,
        under,
        under_win,
        over,
        over_win,
        ids,
    }
}

impl Two {
    fn brought_up(&self) -> bool {
        order(&self.server) == [self.ids.1, self.ids.0]
            && self.server.windows().keyboard() == Some(self.ids.0)
    }

    fn clicked(&mut self) -> u32 {
        clicked(&mut self.over, &mut self.server)
    }

    fn token(&mut self, serial: Option<u32>) -> String {
        token(&mut self.over, &mut self.server, serial)
    }

    fn activates(&mut self, token: &str) {
        let win = Win { ..self.under_win };
        activates(&mut self.under, &mut self.server, token, &win);
    }
}

#[test]
fn a_token_from_the_app_with_the_keyboard_after_its_latest_click_brings_another_window_up() {
    let mut two = two("act-click");
    let serial = two.clicked();
    let token = two.token(Some(serial));
    two.activates(&token);
    assert!(two.brought_up());
    assert_eq!(two.server.windows().broken(), None);
}

#[test]
fn a_token_with_the_serial_of_a_key_press_brings_a_window_up() {
    let mut two = two("act-key");
    two.server.key(30, true);
    two.server.key(30, false);
    let heard = two.over.heard(&mut two.server);
    let pressed = two.over.keyboard_heard(&heard, 3);
    let token = two.token(Some(word(&pressed[0], 0)));
    two.activates(&token);
    assert!(two.brought_up());
}

#[test]
fn a_token_with_an_older_click_than_the_latest_or_none_brings_nothing_up() {
    let mut two = two("act-older");
    let older = two.clicked();
    two.clicked();
    for serial in [Some(older), None, Some(older.wrapping_add(1000))] {
        let token = two.token(serial);
        two.activates(&token);
        assert!(!two.brought_up(), "{serial:?}");
    }
}

#[test]
fn a_token_from_an_app_without_the_keyboard_brings_nothing_up() {
    let mut two = two("act-unkeyed");
    let serial = two.clicked();
    two.server.pointer_to(320.0, 270.0);
    clicked(&mut two.under, &mut two.server);
    assert!(two.brought_up());
    let token = two.token(Some(serial));
    let over = Win { ..two.over_win };
    activates(&mut two.over, &mut two.server, &token, &over);
    assert!(two.brought_up());
}

#[test]
fn a_token_works_once_and_for_ten_seconds() {
    let mut two = two("act-once");
    let serial = two.clicked();
    let first = two.token(Some(serial));
    let second = two.token(Some(serial));
    two.activates(&first);
    assert!(two.brought_up());
    let over = Win { ..two.over_win };
    activates(&mut two.over, &mut two.server, &first, &over);
    assert!(two.brought_up());
    two.server.brings_up(two.ids.1);
    two.server.wm.clock += LASTS_MS + 1;
    two.activates(&second);
    assert!(!two.brought_up());
}

#[test]
fn a_token_ten_seconds_old_still_works() {
    let mut two = two("act-ten");
    let serial = two.clicked();
    let token = two.token(Some(serial));
    two.server.wm.clock += LASTS_MS;
    two.activates(&token);
    assert!(two.brought_up());
}

#[test]
fn a_token_made_more_than_ten_seconds_after_the_press_brings_nothing_up() {
    let mut two = two("act-late-made");
    let serial = two.clicked();
    two.server.wm.clock += LASTS_MS;
    let token = two.token(Some(serial));
    two.server.wm.clock += 1;
    let late = two.token(Some(serial));
    two.activates(&late);
    assert!(!two.brought_up());
    two.activates(&token);
    assert!(two.brought_up());
}

#[test]
fn bach_keeps_at_most_so_many_tokens_and_drops_untrusted_ones_first() {
    let mut two = two("act-many");
    let serial = two.clicked();
    let trusted = two.token(Some(serial));
    for _ in 0..TOKENS + 8 {
        two.token(None);
    }
    assert_eq!(two.server.activation.tokens().count(), TOKENS);
    two.activates(&trusted);
    assert!(two.brought_up());
}

#[test]
fn old_tokens_are_forgotten_when_a_new_one_is_made() {
    let mut two = two("act-forgotten");
    for _ in 0..8 {
        two.token(None);
    }
    two.server.wm.clock += LASTS_MS + 1;
    two.token(None);
    assert_eq!(two.server.activation.tokens().count(), 1);
}

#[test]
fn a_hidden_window_brought_up_is_shown_again() {
    let mut two = two("act-hidden");
    let (mut wm, heard) = Wm::binds(&mut two.server);
    let windows = wm.made(&heard, WINDOW);
    wm.finish(&mut two.server, MANAGE_FINISH);
    wm.wire.send(windows[0], HIDE, &[]);
    wm.finish(&mut two.server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    drop(wm);
    super::wire::hears_all(&mut two.server);
    let under = two.server.windows().get(two.ids.0).unwrap();
    assert!(under.hidden);
    let serial = two.clicked();
    let token = two.token(Some(serial));
    two.activates(&token);
    assert!(two.brought_up());
    assert!(!two.server.windows().get(two.ids.0).unwrap().hidden);
}

fn told(heard: &Heard, window: u32) -> Vec<u32> {
    of(heard, window, ACTIVATION_REQUESTED)
        .iter()
        .map(|body| word(body, 0))
        .collect()
}

#[test]
fn the_window_manager_is_told_each_activation_once_in_the_next_manage_round_and_bach_brings_nothing_up()
 {
    let mut two = two("act-wm");
    let serial = two.clicked();
    let trusted = two.token(Some(serial));
    let untrusted = two.token(None);
    let again = two.token(None);
    let (mut wm, heard) = Wm::binds(&mut two.server);
    let under = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut two.server, MANAGE_FINISH);
    wm.finish(&mut two.server, RENDER_FINISH);
    two.activates(&untrusted);
    let heard = wm.heard(&mut two.server);
    assert_eq!(told(&heard, under), [UNTRUSTED]);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    two.activates(&trusted);
    two.activates(&again);
    assert!(told(&wm.heard(&mut two.server), under).is_empty());
    wm.finish(&mut two.server, MANAGE_FINISH);
    let mut heard = wm.finish(&mut two.server, RENDER_FINISH);
    heard.extend(wm.heard(&mut two.server));
    assert_eq!(told(&heard, under), [TRUSTED]);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(order(&two.server), [two.ids.0, two.ids.1]);
    wm.finish(&mut two.server, MANAGE_FINISH);
    let mut heard = wm.finish(&mut two.server, RENDER_FINISH);
    heard.extend(wm.heard(&mut two.server));
    assert!(told(&heard, under).is_empty());
    assert!(error(&wm.wire.take()).is_none());
}

#[test]
fn an_activation_during_a_round_is_told_in_the_next() {
    let mut two = two("act-during");
    let serial = two.clicked();
    let token = two.token(Some(serial));
    let (mut wm, heard) = Wm::binds(&mut two.server);
    let under = wm.made(&heard, WINDOW)[0];
    two.activates(&token);
    let heard = wm.heard(&mut two.server);
    assert!(told(&heard, under).is_empty());
    wm.finish(&mut two.server, MANAGE_FINISH);
    let mut heard = wm.finish(&mut two.server, RENDER_FINISH);
    heard.extend(wm.heard(&mut two.server));
    assert_eq!(told(&heard, under), [TRUSTED]);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

type Happens = fn(&mut Server);

fn locks_for_a_moment(server: &mut Server) {
    server.offers_lock();
    server.screens_and_outputs(None, Some(&[output()]));
    Locker::new(server, "act-early-locker").unlocks(server);
}

#[test]
fn an_activation_before_the_first_commit_comes_with_the_window_and_is_trusted_for_so_long() {
    let meanwhile: [(Happens, u32); 4] = [
        (|_| {}, TRUSTED),
        (|server| server.wm.clock += LASTS_MS, TRUSTED),
        (|server| server.wm.clock += LASTS_MS + 1, UNTRUSTED),
        (locks_for_a_moment, UNTRUSTED),
    ];
    for (at, (happens, wanted)) in meanwhile.into_iter().enumerate() {
        let mut two = two(&format!("act-early-{at}"));
        let serial = two.clicked();
        let token = two.token(Some(serial));
        let (mut wm, _) = Wm::binds(&mut two.server);
        wm.finish(&mut two.server, MANAGE_FINISH);
        wm.finish(&mut two.server, RENDER_FINISH);
        let win = two.under.app.window();
        activates(&mut two.under, &mut two.server, &token, &win);
        assert!(wm.heard(&mut two.server).is_empty());
        happens(&mut two.server);
        let heard = wm.heard(&mut two.server);
        assert!(wm.made(&heard, WINDOW).is_empty());
        if wm.says(&heard, MANAGE_START) == 1 {
            wm.finish(&mut two.server, MANAGE_FINISH);
            wm.finish(&mut two.server, RENDER_FINISH);
        }
        two.under.app.easel.commit(win.surface);
        two.under.heard(&mut two.server);
        let heard = wm.heard(&mut two.server);
        let opened = wm.made(&heard, WINDOW);
        assert_eq!(opened.len(), 1);
        assert_eq!(told(&heard, opened[0]), [wanted], "case {at}");
    }
}

#[test]
fn a_lock_takes_the_trust_from_an_activation_whose_window_waits_for_its_round() {
    for (at, (happens, wanted)) in [(None, TRUSTED), (Some(locks_for_a_moment), UNTRUSTED)]
        .into_iter()
        .enumerate()
    {
        let mut two = two(&format!("act-opening-{at}"));
        let serial = two.clicked();
        let token = two.token(Some(serial));
        let (mut wm, _) = Wm::binds(&mut two.server);
        let win = two.under.app.window();
        activates(&mut two.under, &mut two.server, &token, &win);
        two.under.app.easel.commit(win.surface);
        two.under.heard(&mut two.server);
        if let Some(happens) = happens {
            happens(&mut two.server);
        }
        let heard = wm.heard(&mut two.server);
        assert!(wm.made(&heard, WINDOW).is_empty());
        let mut heard = wm.finish(&mut two.server, MANAGE_FINISH);
        heard.extend(wm.finish(&mut two.server, RENDER_FINISH));
        let opened = wm.made(&heard, WINDOW);
        assert_eq!(opened.len(), 1);
        assert_eq!(told(&heard, opened[0]), [wanted]);
    }
}

#[test]
fn a_token_made_while_a_window_manager_gives_the_keyboard_is_trusted_from_the_app_it_chose() {
    let mut two = two("act-wm-keys");
    let (mut wm, heard) = Wm::binds(&mut two.server);
    let windows = wm.made(&heard, WINDOW);
    let seat = wm.made(&heard, SEAT)[0];
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    wm.finish(&mut two.server, MANAGE_FINISH);
    wm.finish(&mut two.server, RENDER_FINISH);
    assert_eq!(two.server.windows().keyboard(), Some(two.ids.0));
    two.server.key(30, true);
    two.server.key(30, false);
    let heard = two.over.heard(&mut two.server);
    assert!(two.over.keyboard_heard(&heard, 3).is_empty());
    let heard = two.under.heard(&mut two.server);
    let pressed = two.under.keyboard_heard(&heard, 3);
    let token = token(&mut two.under, &mut two.server, Some(word(&pressed[0], 0)));
    let over = Win { ..two.over_win };
    activates(&mut two.over, &mut two.server, &token, &over);
    let mut heard = wm.heard(&mut two.server);
    if wm.says(&heard, MANAGE_START) == 0 {
        heard.extend(wm.heard(&mut two.server));
    }
    assert_eq!(told(&heard, windows[1]), [TRUSTED]);
}

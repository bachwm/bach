use std::os::fd::AsFd;

use bach_model::{DeviceId, Size};
use smithay::backend::input::InputTime;

use super::dmas::{Unready, offer, picture_of};
use super::hands::{BUTTON, ENTER, Hand, Heard, LEAVE, LEFT, MOTION, MOUSE, screen};
use super::held::DEVICES;
use super::lifecycle::{server, stay};
use super::paneled::placed;
use super::toplevels::Win;
use super::wire::{error, word, words};
use super::*;

const FRAME: u32 = 5;
const LOCK: u32 = 1;
const CONFINE: u32 = 2;
const ONCE: u32 = 1;
const ALWAYS: u32 = 2;
const HINT: u32 = 1;
const DESYNC: u32 = 5;
const SUPER: u32 = 125;
const TAB: u32 = 15;

pub(super) fn moved(x: f64, y: f64) -> Moved {
    Moved {
        by: (x, y),
        raw: (2.0 * x, 2.0 * y),
        at: InputTime::from_micros((3 << 32) + 7),
    }
}

struct Player {
    hand: Hand,
    asks: u32,
    follows: u32,
}

fn fixed(units: f64) -> u32 {
    (units * 256.0) as i32 as u32
}

impl Player {
    fn new(server: &mut Server, name: &str) -> Player {
        let hand = Hand::new(server, name);
        Player::of(server, hand)
    }

    fn of(server: &mut Server, mut hand: Hand) -> Player {
        let desk = &mut hand.app.easel.desk;
        let asks = desk.door(server, "zwp_pointer_constraints_v1", 1);
        let relative = desk.door(server, "zwp_relative_pointer_manager_v1", 1);
        let follows = desk.wire.id();
        let words = words(&[follows, hand.pointer]);
        desk.wire.send(relative, 1, &words);
        Player {
            hand,
            asks,
            follows,
        }
    }

    fn send(&mut self, object: u32, opcode: u32, args: &[u32]) {
        let wire = &mut self.hand.app.easel.desk.wire;
        wire.send(object, opcode, &words(args));
    }

    fn wants(&mut self, what: u32, surface: u32, region: u32, life: u32) -> u32 {
        let asked = self.hand.app.easel.desk.wire.id();
        let pointer = self.hand.pointer;
        self.send(self.asks, what, &[asked, surface, pointer, region, life]);
        asked
    }

    fn region(&mut self, parts: &[[u32; 4]]) -> u32 {
        let region = self.hand.app.easel.desk.wire.id();
        self.send(self.hand.app.easel.desk.compositor, 1, &[region]);
        for part in parts {
            self.send(region, 1, part);
        }
        region
    }

    fn commit(&mut self, win: Win) {
        self.hand.app.easel.commit(win.surface);
    }

    fn told(&mut self, server: &mut Server, asked: u32) -> Vec<u32> {
        said(&self.hand.heard(server), asked)
    }

    fn movements(&self, heard: &Heard) -> Vec<[u32; 6]> {
        heard
            .iter()
            .filter(|(from, _, _)| *from == self.follows)
            .map(|(_, _, body)| std::array::from_fn(|at| word(body, 4 * at)))
            .collect()
    }

    fn motions(&self, heard: &Heard) -> Vec<(f64, f64)> {
        let at = |body: &[u8], from| f64::from(word(body, from).cast_signed()) / 256.0;
        self.hand
            .pointer_heard(heard, MOTION)
            .iter()
            .map(|body| (at(body, 4), at(body, 8)))
            .collect()
    }
}

fn said(heard: &Heard, asked: u32) -> Vec<u32> {
    heard
        .iter()
        .filter(|(from, _, _)| *from == asked)
        .map(|(_, opcode, _)| *opcode)
        .collect()
}

fn spot(server: &Server) -> (f64, f64) {
    let spot = server.pointer_spot();
    (spot.x, spot.y)
}

fn started(name: &str) -> (Server, Player, Win) {
    let mut server = server();
    server.screens(&screen());
    let mut player = Player::new(&mut server, name);
    let win = player.hand.shows(&mut server, 300, 200);
    assert_eq!(spot(&server), (640.0, 360.0));
    (server, player, win)
}

#[test]
fn a_game_that_locks_the_pointer_hears_each_movement_while_the_pointer_stands_still() {
    let (mut server, mut player, win) = started("keep-lock");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    for _ in 0..3 {
        server.pointer_by(moved(400.0, -30.5));
        let heard = player.hand.heard(&mut server);
        let (x, y) = (fixed(400.0), fixed(-30.5));
        let raw = (fixed(800.0), fixed(-61.0));
        assert_eq!(player.movements(&heard), [[3, 7, x, y, raw.0, raw.1]]);
        assert_eq!(player.motions(&heard), []);
        assert_eq!(player.hand.pointer_heard(&heard, FRAME).len(), 1);
        assert_eq!(player.hand.pointer_heard(&heard, LEAVE).len(), 0);
        assert_eq!(spot(&server), (640.0, 360.0));
    }
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.hand.pointer_heard(&heard, BUTTON).len(), 2);
    player.send(lock, 0, &[]);
    assert!(player.told(&mut server, lock).is_empty());
    server.pointer_by(moved(10.0, 5.0));
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), [(160.0, 105.0)]);
    let (follows, pointer) = (player.follows, player.hand.pointer);
    let order: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(from, _, _)| [follows, pointer].contains(from))
        .map(|(from, opcode, _)| (*from, *opcode))
        .collect();
    assert_eq!(order, [(follows, 0), (pointer, MOTION), (pointer, FRAME)]);
}

#[test]
fn a_confined_pointer_goes_to_the_edge_of_its_area_and_no_further() {
    let (mut server, mut player, win) = started("keep-confine");
    let area = player.region(&[[100, 50, 100, 100]]);
    let inside = player.wants(CONFINE, win.surface, area, ALWAYS);
    player.send(area, 0, &[]);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_by(moved(900.0, 10.0));
    let heard = player.hand.heard(&mut server);
    let edge = 200.0 - 1.0 / 256.0;
    assert_eq!(player.motions(&heard), [(edge, 110.0)]);
    assert_eq!(player.movements(&heard)[0][2], fixed(900.0));
    server.pointer_to(20.0, 720.0);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), [(100.0, 150.0 - 1.0 / 256.0)]);
    assert!(player.told(&mut server, inside).is_empty());
    player.send(inside, 1, &[0]);
    server.pointer_by(moved(-900.0, 0.0));
    player.hand.heard(&mut server);
    assert_eq!(spot(&server).0, 590.0);
    player.send(inside, 1, &[0]);
    player.commit(win);
    player.hand.heard(&mut server);
    server.pointer_by(moved(-900.0, 0.0));
    player.hand.heard(&mut server);
    assert_eq!(spot(&server).0, 490.0);
    let small = player.region(&[[200, 0, 20, 20]]);
    player.send(inside, 1, &[small]);
    player.commit(win);
    assert_eq!(player.told(&mut server, inside), [1]);
    server.pointer_to(490.0 + 210.0, 260.0 + 10.0);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_to(0.0, 0.0);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (690.0, 260.0));
}

#[test]
fn only_the_part_that_hears_the_pointer_keeps_it() {
    let (mut server, mut player, win) = started("keep-listens");
    let listens = player.region(&[[0, 0, 160, 200]]);
    player.send(win.surface, 5, &[listens]);
    player.commit(win);
    let inside = player.wants(CONFINE, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_by(moved(900.0, 0.0));
    player.hand.heard(&mut server);
    assert_eq!(spot(&server).0, 650.0 - 1.0 / 256.0);
    let parts: Vec<[u32; 4]> = (0..70).map(|at| [at, 0, 1, 1]).collect();
    let many = player.region(&parts);
    player.send(inside, 1, &[many]);
    player.commit(win);
    assert_eq!(player.told(&mut server, inside), [1]);
    player.send(win.surface, 5, &[many]);
    player.send(inside, 1, &[0]);
    player.commit(win);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_by(moved(900.0, -900.0));
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (790.0 - 1.0 / 256.0, 260.0));
    let all = player.region(&[[0, 0, 2000, 2000]]);
    for region in [0, all] {
        player.send(win.surface, 5, &[region]);
        player.send(inside, 1, &[region]);
        player.commit(win);
        for (by, edge) in [(-900.0, (490.0, 260.0)), (900.0, (790.0, 460.0))] {
            server.pointer_by(moved(by, by));
            player.hand.heard(&mut server);
            let last = if by > 0.0 { 1.0 / 256.0 } else { 0.0 };
            assert_eq!(spot(&server), (edge.0 - last, edge.1 - last));
        }
    }
    assert!(player.told(&mut server, inside).is_empty());
}

#[test]
fn a_region_of_more_than_64_parts_keeps_no_pointer() {
    let (mut server, mut player, win) = started("keep-parts");
    for (count, told) in [(65, &[][..]), (64, &[0])] {
        let mut parts: Vec<[u32; 4]> = (1..count).map(|at| [at, 0, 1, 1]).collect();
        parts.push([0, 0, 300, 200]);
        let region = player.region(&parts);
        for what in [LOCK, CONFINE] {
            let asked = player.wants(what, win.surface, region, ALWAYS);
            assert_eq!(player.told(&mut server, asked), told);
            player.send(asked, 0, &[]);
        }
    }
}

#[test]
fn a_new_wish_in_place_of_one_that_was_kept_is_kept_and_told() {
    let (mut server, mut player, win) = started("keep-anew");
    let first = player.wants(CONFINE, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, first), [0]);
    player.send(first, 0, &[]);
    let next = player.wants(CONFINE, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, next), [0]);
    player.send(next, 0, &[]);
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
}

#[test]
fn a_button_held_in_a_window_that_goes_with_its_lock_is_let_go() {
    let (mut server, mut player, win) = started("keep-button");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    player.hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    player.hand.heard(&mut server);
    player.hand.app.easel.gives(win.surface, 0);
    player.send(lock, 0, &[]);
    player.hand.heard(&mut server);
    assert!(!server.hands.pointer.is_grabbed());
    let win = player.hand.shows(&mut server, 300, 200);
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
}

fn bach_brings_up_the_next(server: &mut Server) {
    for (key, down) in [(SUPER, true), (TAB, true), (TAB, false), (SUPER, false)] {
        server.key(key, down);
    }
}

#[test]
fn the_pointer_is_free_when_the_keyboard_goes_elsewhere_and_a_lasting_wish_counts_again_later() {
    for (life, again) in [(ALWAYS, vec![0]), (ONCE, vec![])] {
        let (mut server, mut player, win) = started("keep-keys");
        let mut other = Player::new(&mut server, "keep-keys-other");
        let beside = other.hand.shows(&mut server, 300, 200);
        let early = other.wants(LOCK, beside.surface, 0, life);
        assert_eq!(other.told(&mut server, early), [0]);
        let lock = player.wants(LOCK, win.surface, 0, life);
        assert!(player.told(&mut server, lock).is_empty());
        bach_brings_up_the_next(&mut server);
        assert_eq!(other.told(&mut server, early), [1]);
        assert_eq!(player.told(&mut server, lock), [0]);
        server.pointer_by(moved(5.0, 5.0));
        assert_eq!(spot(&server), (640.0, 360.0));
        bach_brings_up_the_next(&mut server);
        assert_eq!(player.told(&mut server, lock), [1]);
        assert_eq!(other.told(&mut server, early), again);
    }
}

#[test]
fn a_lock_that_waits_begins_when_the_pointer_comes_into_its_area() {
    let (mut server, mut player, win) = started("keep-waits");
    let area = player.region(&[[0, 0, 50, 50]]);
    let lock = player.wants(LOCK, win.surface, area, ALWAYS);
    assert!(player.told(&mut server, lock).is_empty());
    server.pointer_to(10.0, 10.0);
    assert!(player.told(&mut server, lock).is_empty());
    server.pointer_to(500.0, 270.0);
    let heard = player.hand.heard(&mut server);
    assert_eq!(said(&heard, lock), [0]);
    assert_eq!(player.hand.pointer_heard(&heard, ENTER).len(), 1);
    server.pointer_by(moved(100.0, 100.0));
    assert_eq!(spot(&server), (500.0, 270.0));
}

#[test]
fn after_a_lock_the_pointer_is_where_the_app_drew_its_own_and_the_app_is_not_told_of_it() {
    let (mut server, mut player, win) = started("keep-hint");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    player.send(lock, HINT, &[fixed(20.5), fixed(180.0)]);
    player.commit(win);
    player.send(lock, HINT, &[fixed(1.0), fixed(1.0)]);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (640.0, 360.0));
    player.send(lock, 0, &[]);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), []);
    assert_eq!(player.hand.pointer_heard(&heard, FRAME).len(), 0);
    assert_eq!(spot(&server), (510.5, 440.0));
    server.pointer_by(moved(1.0, 1.0));
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), [(21.5, 181.0)]);
}

#[test]
fn a_place_outside_the_window_or_of_a_lock_that_never_began_moves_the_pointer_nowhere() {
    let (mut server, mut player, win) = started("keep-hint-off");
    for (x, y) in [(-1.0, 5.0), (300.0, 5.0), (5.0, 200.0)] {
        let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
        player.send(lock, HINT, &[fixed(x), fixed(y)]);
        player.commit(win);
        player.send(lock, 0, &[]);
        player.hand.heard(&mut server);
        assert_eq!(spot(&server), (640.0, 360.0));
    }
    let far = player.region(&[[0, 0, 10, 10]]);
    let lock = player.wants(LOCK, win.surface, far, ALWAYS);
    player.send(lock, HINT, &[fixed(50.0), fixed(50.0)]);
    player.commit(win);
    player.send(lock, 0, &[]);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (640.0, 360.0));
}

#[test]
fn a_place_beyond_the_edge_of_the_screen_moves_the_pointer_nowhere() {
    let mut server = server();
    let [mut small] = screen();
    small.size.width = 400;
    server.screens(&[small]);
    let mut player = Player::new(&mut server, "keep-hint-edge");
    let win = player.hand.shows(&mut server, 500, 200);
    let (left, top) = placed(&server, small)[0].1;
    assert!(left + 500 > 400);
    let mut there = spot(&server);
    for (x, lands) in [(400 - left, false), (399 - left, true)] {
        let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
        assert_eq!(player.told(&mut server, lock), [0]);
        player.send(lock, HINT, &[fixed(f64::from(x)), fixed(50.0)]);
        player.commit(win);
        player.send(lock, 0, &[]);
        let heard = player.hand.heard(&mut server);
        assert_eq!(player.motions(&heard), []);
        if lands {
            there = (399.0, f64::from(top) + 50.0);
        }
        assert_eq!(spot(&server), there);
    }
}

#[test]
fn a_lock_hint_and_unlock_in_one_go_place_the_pointer() {
    let (mut server, mut player, win) = started("keep-warp");
    let lock = player.wants(LOCK, win.surface, 0, ONCE);
    player.send(lock, HINT, &[fixed(30.0), fixed(40.0)]);
    player.commit(win);
    player.send(lock, 0, &[]);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), []);
    assert_eq!(spot(&server), (520.0, 300.0));
}

#[test]
fn a_mouse_that_says_where_it_is_tells_how_far_it_went_from_its_second_word_on() {
    let (mut server, mut player, win) = started("keep-absolute");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    player.hand.heard(&mut server);
    server.pointer_to(700.0, 300.0);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.movements(&heard), Vec::<[u32; 6]>::new());
    server.pointer_to(705.0, 290.0);
    let heard = player.hand.heard(&mut server);
    let by = [fixed(5.0), fixed(-10.0)];
    assert_eq!(player.movements(&heard)[0][2..], [by, by].concat());
    assert_eq!(player.motions(&heard), []);
    for goes in [Server::unfocused, Server::hands_away] {
        goes(&mut server);
        server.pointer_to(10.0, 10.0);
        let heard = player.hand.heard(&mut server);
        assert_eq!(player.movements(&heard), Vec::<[u32; 6]>::new());
        assert!(said(&heard, lock).is_empty());
        server.pointer_to(15.0, 0.0);
        let heard = player.hand.heard(&mut server);
        assert_eq!(player.movements(&heard)[0][2..], [by, by].concat());
    }
    assert_eq!(spot(&server), (640.0, 360.0));
}

#[test]
fn each_mouse_that_says_where_it_is_has_a_first_word_of_its_own() {
    const OTHER: DeviceId = DeviceId(7);
    let (mut server, mut player, win) = started("keep-pointed");
    player.wants(LOCK, win.surface, 0, ALWAYS);
    player.hand.heard(&mut server);
    let mut goes = |server: &mut Server, device: DeviceId, x: f64, y: f64| {
        server.pointer_to_from(device, (x, y), InputTime::from_micros((3 << 32) + 7));
        let heard = player.hand.heard(server);
        player.movements(&heard)
    };
    let by = |x: f64, y: f64| [[3, 7, fixed(x), fixed(y), fixed(x), fixed(y)]];
    assert!(goes(&mut server, MOUSE, 900.0, 500.0).is_empty());
    assert!(goes(&mut server, OTHER, 100.0, 100.0).is_empty());
    assert_eq!(goes(&mut server, MOUSE, 901.0, 502.0), by(1.0, 2.0));
    assert_eq!(goes(&mut server, OTHER, 97.0, 96.0), by(-3.0, -4.0));
    server.device_gone(OTHER);
    assert!(goes(&mut server, OTHER, 500.0, 500.0).is_empty());
    assert_eq!(goes(&mut server, MOUSE, 902.0, 502.0), by(1.0, 0.0));
    let wider = bach_model::Spot {
        size: Size {
            width: 1400,
            height: 720,
        },
        ..screen()[0]
    };
    server.screens(&[wider]);
    assert!(goes(&mut server, MOUSE, 987.0, 502.0).is_empty());
    assert_eq!(goes(&mut server, MOUSE, 988.0, 502.0), by(1.0, 0.0));
    for more in 0..200 {
        server.pointer_to_from(DeviceId(100 + more), (5.0, 5.0), InputTime::now());
    }
    assert_eq!(server.hands.pointed.len(), bach_model::DEVICES);
    assert_eq!(goes(&mut server, MOUSE, 989.0, 502.0), by(1.0, 0.0));
}

#[test]
fn a_click_that_a_game_answers_with_a_lock_is_let_go_in_the_game() {
    let (mut server, mut player, win) = started("keep-click");
    server.button(MOUSE, LEFT, true);
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    server.pointer_by(moved(500.0, 0.0));
    server.button(MOUSE, LEFT, false);
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.movements(&heard).len(), 1);
    assert_eq!(player.motions(&heard), []);
    assert_eq!(player.hand.pointer_heard(&heard, BUTTON).len(), 1);
    assert!(player.told(&mut server, lock).is_empty());
    server.pointer_by(moved(500.0, 0.0));
    assert_eq!(spot(&server), (640.0, 360.0));
}

fn under(server: &mut Server, player: &mut Player, parent: u32, at: [u32; 2]) -> (u32, u32) {
    let desk = &mut player.hand.app.easel.desk;
    let subs = desk.door(server, "wl_subcompositor", 1);
    let child = player.hand.app.easel.surface();
    let sub = player.hand.app.easel.desk.wire.id();
    player.send(subs, 1, &[sub, child, parent]);
    player.send(sub, 1, &at);
    let picture = player.hand.app.picture(20, 20);
    player.hand.app.easel.gives(child, picture);
    (child, sub)
}

fn child(server: &mut Server, player: &mut Player, win: Win) -> (u32, u32) {
    let made = under(server, player, win.surface, [140, 90]);
    player.commit(win);
    made
}

#[test]
fn a_child_that_comes_under_a_locked_pointer_does_not_take_it_away() {
    let (mut server, mut player, win) = started("keep-child-later");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    child(&mut server, &mut player, win);
    server.pointer_by(moved(1.0, 1.0));
    let heard = player.hand.heard(&mut server);
    assert!(said(&heard, lock).is_empty());
    assert_eq!(player.hand.pointer_heard(&heard, LEAVE).len(), 0);
    assert_eq!(player.movements(&heard).len(), 1);
}

#[test]
fn a_child_that_listens_under_a_confined_pointer_hears_it_and_ends_the_confinement() {
    let (mut server, mut player, win) = started("keep-child-listens");
    let inside = player.wants(CONFINE, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.button(MOUSE, LEFT, true);
    let (child, _) = child(&mut server, &mut player, win);
    let lock = player.wants(LOCK, child, 0, ONCE);
    let heard = player.hand.heard(&mut server);
    assert!(said(&heard, inside).is_empty());
    assert_eq!(player.hand.pointer_heard(&heard, LEAVE).len(), 0);
    server.button(MOUSE, LEFT, false);
    let heard = player.hand.heard(&mut server);
    assert_eq!(said(&heard, inside), [1]);
    let enters = player.hand.pointer_heard(&heard, ENTER);
    assert_eq!(enters.len(), 1);
    assert_eq!(word(&enters[0], 4), child);
    assert_eq!(said(&heard, lock), [0]);
    player.send(lock, 0, &[]);
    let deaf = player.region(&[]);
    player.send(child, 5, &[deaf]);
    player.hand.app.easel.commit(child);
    player.commit(win);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_by(moved(1.0, 1.0));
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.motions(&heard), [(151.0, 101.0)]);
    assert!(said(&heard, inside).is_empty());
    let lock = player.wants(LOCK, child, 0, ONCE);
    player.send(child, 5, &[0]);
    player.hand.app.easel.commit(child);
    player.commit(win);
    let heard = player.hand.heard(&mut server);
    assert_eq!(said(&heard, inside), [1]);
    assert_eq!(said(&heard, lock), [0]);
}

#[test]
fn a_locked_pointer_says_nothing_of_a_surface_that_moves_under_it_until_it_is_free() {
    for hint in [false, true] {
        let (mut server, mut player, win) = started("keep-moves");
        let (child, sub) = child(&mut server, &mut player, win);
        let lock = player.wants(LOCK, child, 0, ALWAYS);
        assert_eq!(player.told(&mut server, lock), [0]);
        for down in [true, false] {
            let at = if down { [141, 90] } else { [142, 91] };
            player.send(sub, 1, &at);
            player.commit(win);
            server.button(MOUSE, LEFT, down);
            server.pointer_by(moved(2.0, 3.0));
            let heard = player.hand.heard(&mut server);
            assert_eq!(player.motions(&heard), []);
            assert!(said(&heard, lock).is_empty());
            assert_eq!(player.movements(&heard).len(), 1);
            assert_eq!(player.hand.pointer_heard(&heard, BUTTON).len(), 1);
        }
        if hint {
            player.send(lock, HINT, &[fixed(3.0), fixed(4.0)]);
            player.hand.app.easel.commit(child);
            player.commit(win);
        }
        player.send(lock, 0, &[]);
        let heard = player.hand.heard(&mut server);
        let (told, there) = if hint {
            (vec![], (490.0 + 145.0, 260.0 + 95.0))
        } else {
            (vec![(8.0, 9.0)], (640.0, 360.0))
        };
        assert_eq!(player.motions(&heard), told);
        assert_eq!(spot(&server), there);
        if hint {
            let lock = player.wants(LOCK, child, 0, ALWAYS);
            player.send(lock, HINT, &[fixed(3.0), fixed(4.0)]);
            player.hand.app.easel.commit(child);
            player.commit(win);
            assert_eq!(player.told(&mut server, lock), [0]);
            player.send(lock, 0, &[]);
            let heard = player.hand.heard(&mut server);
            assert_eq!(player.motions(&heard), []);
            assert_eq!(spot(&server), there);
        }
        let second = player.hand.app.easel.desk.wire.id();
        player.send(player.hand.seat, 0, &[second]);
        let heard = player.hand.heard(&mut server);
        let (x, y) = if hint { (3.0, 4.0) } else { (8.0, 9.0) };
        let enters: Vec<[u32; 3]> = heard
            .iter()
            .filter(|(from, opcode, _)| (*from, *opcode) == (second, ENTER))
            .map(|(_, _, body)| std::array::from_fn(|at| word(body, 4 * at + 4)))
            .collect();
        assert_eq!(enters, [[child, fixed(x), fixed(y)]]);
        server.pointer_by(moved(1.0, 1.0));
        let heard = player.hand.heard(&mut server);
        let next = if hint { (4.0, 5.0) } else { (9.0, 10.0) };
        assert_eq!(player.motions(&heard), [next]);
    }
}

#[test]
fn a_launcher_that_hangs_over_its_screen_keeps_the_pointer_on_it() {
    use super::paneled::{Asks, LAUNCHER, Shelf, both};
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "keep-launcher");
    let asks = Asks {
        output: shelf.outputs[0],
        edges: 8,
        ..LAUNCHER
    };
    let (face, _) = shelf.shows_with(&mut server, asks, |shelf, face| {
        shelf.send(face.role, 3, &[0, (-100_i32).cast_unsigned(), 0, 0]);
    });
    let mut player = Player::of(&mut server, shelf.hand);
    server.pointer_to(1270.0, 360.0);
    let inside = player.wants(CONFINE, face.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_by(moved(20.0, 0.0));
    assert!(player.told(&mut server, inside).is_empty());
    assert_eq!(spot(&server), (1280.0 - 1.0 / 256.0, 360.0));
    player.send(inside, 0, &[]);
    for (x, lands) in [(300.0, false), (299.0, true)] {
        let lock = player.wants(LOCK, face.surface, 0, ALWAYS);
        assert_eq!(player.told(&mut server, lock), [0]);
        player.send(lock, HINT, &[fixed(x), fixed(1.0)]);
        player.hand.app.easel.commit(face.surface);
        player.send(lock, 0, &[]);
        player.hand.heard(&mut server);
        let there = if lands { 1279.0 } else { 1280.0 - 1.0 / 256.0 };
        assert_eq!(spot(&server).0, there);
    }
}

#[test]
fn what_a_child_says_of_its_wish_counts_with_its_own_commit() {
    let (mut server, mut player, win) = started("keep-child-says");
    let (child, _) = child(&mut server, &mut player, win);
    let inside = player.wants(CONFINE, child, 0, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    let corner = player.region(&[[0, 0, 5, 5]]);
    player.send(inside, 1, &[corner]);
    player.commit(win);
    assert!(player.told(&mut server, inside).is_empty());
    player.hand.app.easel.commit(child);
    assert!(player.told(&mut server, inside).is_empty());
    player.commit(win);
    assert_eq!(player.told(&mut server, inside), [1]);
    player.send(inside, 0, &[]);
    let lock = player.wants(LOCK, child, 0, ALWAYS);
    player.send(lock, HINT, &[fixed(3.0), fixed(4.0)]);
    player.hand.app.easel.commit(child);
    player.send(lock, HINT, &[fixed(8.0), fixed(9.0)]);
    player.commit(win);
    assert_eq!(player.told(&mut server, lock), [0]);
    player.send(lock, 0, &[]);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (490.0 + 143.0, 260.0 + 94.0));
}

#[test]
fn a_child_that_the_window_moves_with_its_area_stays_held() {
    for desync in [false, true] {
        let (mut server, mut player, win) = started("keep-moved-along");
        server.takes_card_pictures(offer()).unwrap();
        let desk = &mut player.hand.app.easel.desk;
        let door = desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
        let (child, sub) = child(&mut server, &mut player, win);
        let inside = player.wants(CONFINE, child, 0, ONCE);
        assert_eq!(player.told(&mut server, inside), [0]);
        let corner = player.region(&[[15, 15, 5, 5]]);
        player.send(inside, 1, &[corner]);
        player.hand.app.easel.commit(child);
        player.send(win.xdg, 3, &[6, 6, 300, 200]);
        let mut drawing = Unready::new();
        let file = drawing.file.as_fd();
        let slow = picture_of([306, 206], &mut player.hand.app, door, file);
        player.hand.app.easel.gives(win.surface, slow);
        if desync {
            player.send(sub, DESYNC, &[]);
        }
        assert!(player.told(&mut server, inside).is_empty());
        assert_eq!(server.waits.now(), 2);
        drawing.finish();
        server.tick();
        assert!(player.told(&mut server, inside).is_empty());
        assert_eq!(server.waits.now(), 0);
        server.pointer_by(moved(-90.0, -90.0));
        assert_eq!(spot(&server), (490.0 + 149.0, 260.0 + 99.0));
    }
}

#[test]
fn a_hint_of_an_earlier_lock_is_not_one_of_the_next() {
    let (mut server, mut player, win) = started("keep-old-hint");
    let first = player.wants(LOCK, win.surface, 0, ALWAYS);
    player.send(first, HINT, &[fixed(30.0), fixed(40.0)]);
    player.commit(win);
    player.send(first, 0, &[]);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (520.0, 300.0));
    server.pointer_to(700.0, 400.0);
    let next = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, next), [0]);
    player.send(next, 0, &[]);
    player.hand.heard(&mut server);
    assert_eq!(spot(&server), (700.0, 400.0));
}

#[test]
fn what_an_app_says_of_its_wish_waits_for_the_picture_it_came_with() {
    let (mut server, mut player, win) = started("keep-unfinished");
    server.takes_card_pictures(offer()).unwrap();
    let desk = &mut player.hand.app.easel.desk;
    let door = desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
    let inside = player.wants(CONFINE, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    let mut drawing = Unready::new();
    let file = drawing.file.as_fd();
    let slow = picture_of([300, 200], &mut player.hand.app, door, file);
    let corner = player.region(&[[0, 0, 10, 10]]);
    player.send(inside, 1, &[corner]);
    player.hand.app.easel.gives(win.surface, slow);
    assert!(player.told(&mut server, inside).is_empty());
    server.aim();
    assert!(player.told(&mut server, inside).is_empty());
    drawing.finish();
    server.tick();
    assert_eq!(player.told(&mut server, inside), [1]);
    assert_eq!(server.waits.now(), 0);
}

#[test]
fn a_wish_for_one_time_is_over_with_the_first_commit_it_does_not_fit() {
    let edge = |x: f64| (x - 1.0 / 256.0, 360.0);
    for (life, told, end) in [
        (ONCE, &[1][..], edge(1280.0)),
        (ALWAYS, &[1, 0], edge(790.0)),
    ] {
        let (mut server, mut player, win) = started("keep-one-commit");
        let inside = player.wants(CONFINE, win.surface, 0, life);
        assert_eq!(player.told(&mut server, inside), [0]);
        let corner = player.region(&[[0, 0, 10, 10]]);
        for region in [corner, 0] {
            player.send(inside, 1, &[region]);
            player.commit(win);
        }
        assert_eq!(player.told(&mut server, inside), told);
        server.pointer_by(moved(900.0, 0.0));
        assert_eq!(spot(&server), end);
    }
}

#[test]
fn a_wish_that_is_over_says_nothing_for_the_next_one_and_two_at_once_are_refused() {
    let (mut server, mut player, win) = started("keep-over");
    let first = player.wants(CONFINE, win.surface, 0, ONCE);
    let corner = player.region(&[[0, 0, 10, 10]]);
    player.send(first, 1, &[corner]);
    player.commit(win);
    assert_eq!(player.told(&mut server, first), [0, 1]);
    let next = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, next), [0]);
    player.send(first, 1, &[corner]);
    player.commit(win);
    player.send(first, 0, &[]);
    assert!(player.told(&mut server, next).is_empty());
    server.pointer_by(moved(9.0, 9.0));
    assert_eq!(spot(&server), (640.0, 360.0));
    player.wants(CONFINE, win.surface, 0, ONCE);
    let desk = &mut player.hand.app.easel.desk;
    let refused = error(&desk.wire.read(&mut server));
    assert_eq!(refused.map(|(code, _)| code), Some(1));
    assert!(server.hands.wishes.is_empty());
    assert!(server.hands.kept.is_none());
}

#[test]
fn a_child_hidden_with_its_parent_while_a_button_is_held_is_unlocked_once() {
    let (mut server, mut player, win) = started("keep-hidden");
    let (parent, _) = child(&mut server, &mut player, win);
    let (inner, _) = under(&mut server, &mut player, parent, [0, 0]);
    player.hand.app.easel.commit(parent);
    player.commit(win);
    let lock = player.wants(LOCK, inner, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    server.button(MOUSE, LEFT, true);
    player.hand.app.easel.gives(parent, 0);
    player.commit(win);
    assert_eq!(player.told(&mut server, lock), [1]);
    for _ in 0..3 {
        server.pointer_by(moved(0.5, 0.5));
        assert!(player.told(&mut server, lock).is_empty());
    }
    let picture = player.hand.app.picture(20, 20);
    player.hand.app.easel.gives(parent, picture);
    player.commit(win);
    assert_eq!(player.told(&mut server, lock), [0]);
}

#[test]
fn a_child_under_the_pointer_keeps_its_parent_from_locking_it() {
    let (mut server, mut player, win) = started("keep-child");
    let (child, _) = child(&mut server, &mut player, win);
    let above = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert!(player.told(&mut server, above).is_empty());
    let lock = player.wants(LOCK, child, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    player.hand.app.easel.destroy(child);
    let heard = player.hand.heard(&mut server);
    assert_eq!(said(&heard, above), [0]);
    server.pointer_by(moved(9.0, 9.0));
    assert_eq!(spot(&server), (640.0, 360.0));
}

#[test]
fn an_app_that_goes_while_it_locks_the_pointer_leaves_it_free() {
    let (mut server, mut player, win) = started("keep-gone");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    drop(player);
    stay(&mut server, 0, "after the game left");
    server.pointer_by(moved(9.0, 9.0));
    assert_eq!(spot(&server), (649.0, 369.0));
    let mut player = Player::new(&mut server, "keep-gone-window");
    let win = player.hand.shows(&mut server, 300, 200);
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    player.hand.app.easel.gives(win.surface, 0);
    assert_eq!(player.told(&mut server, lock), [1]);
    server.pointer_by(moved(9.0, 9.0));
    assert_eq!(spot(&server), (658.0, 378.0));
}

#[test]
fn a_locked_session_ends_a_game_s_lock_and_no_lock_program_may_lock_the_pointer() {
    use super::locking::{Locker, locking};
    let mut server = locking();
    let mut player = Player::new(&mut server, "keep-session");
    let win = player.hand.shows(&mut server, 300, 200);
    server.pointer_to(640.0, 360.0);
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    let mut locker = Locker::new(&mut server, "keep-session-locker");
    server.lock_shown();
    let (surface, _) = locker.shows(&mut server);
    assert_eq!(player.told(&mut server, lock), [1]);
    let asks = locker
        .hand
        .app
        .easel
        .desk
        .door(&mut server, "zwp_pointer_constraints_v1", 1);
    let own = locker.hand.app.easel.desk.wire.id();
    let args = words(&[own, surface, locker.hand.pointer, 0, ALWAYS]);
    locker.hand.app.easel.desk.wire.send(asks, LOCK, &args);
    server.pointer_by(moved(7.0, 7.0));
    let heard = locker.hand.heard(&mut server);
    assert!(said(&heard, own).is_empty());
    assert_eq!(spot(&server), (647.0, 367.0));
    let heard = player.hand.heard(&mut server);
    assert!(player.movements(&heard).is_empty());
    locker.unlocks(&mut server);
    assert_eq!(player.told(&mut server, lock), [0]);
}

#[test]
fn a_region_may_have_a_corner_and_the_pointer_walks_round_it() {
    let (mut server, mut player, win) = started("keep-corner");
    let bent = player.region(&[[0, 90, 160, 20], [140, 0, 20, 110]]);
    let inside = player.wants(CONFINE, win.surface, bent, ALWAYS);
    assert_eq!(player.told(&mut server, inside), [0]);
    server.pointer_to(500.0, 270.0);
    player.hand.heard(&mut server);
    let (x, y) = spot(&server);
    let hears = |x: f64, y: f64| {
        let (x, y) = (x - 490.0, y - 260.0);
        (0.0..160.0).contains(&x) && (90.0..110.0).contains(&y)
            || (140.0..160.0).contains(&x) && (0.0..110.0).contains(&y)
    };
    assert!(hears(x, y), "{x} {y}");
    assert!(player.told(&mut server, inside).is_empty());
}

#[test]
fn an_area_in_more_than_256_pieces_keeps_no_pointer() {
    let (mut server, mut player, win) = started("keep-pieces");
    let rows: Vec<[u32; 4]> = (0..64).map(|at| [0, 2 * at, 300, 1]).collect();
    let rows = player.region(&rows);
    for (columns, told) in [(5, &[][..]), (4, &[0])] {
        let columns: Vec<[u32; 4]> = (0..columns).map(|at| [150 + 3 * at, 0, 2, 200]).collect();
        let columns = player.region(&columns);
        player.send(win.surface, 5, &[columns]);
        player.commit(win);
        let inside = player.wants(CONFINE, win.surface, rows, ALWAYS);
        assert_eq!(player.told(&mut server, inside), told);
        player.send(inside, 0, &[]);
    }
}

#[test]
fn an_app_holds_only_so_many_locks_and_followers() {
    let (mut server, mut player, win) = started("keep-many");
    let relative = {
        let desk = &mut player.hand.app.easel.desk;
        desk.door(&mut server, "zwp_relative_pointer_manager_v1", 1)
    };
    let one = player.wants(LOCK, win.surface, 0, ALWAYS);
    player.send(one, 0, &[]);
    player.wants(LOCK, win.surface, 0, ALWAYS);
    let pointer = player.hand.pointer;
    for _ in 4..DEVICES {
        let id = player.hand.app.easel.desk.wire.id();
        player.send(relative, 1, &[id, pointer]);
    }
    stay(&mut server, 1, "with as many devices as an app may hold");
    server.pointer_by(moved(1.0, 1.0));
    let id = player.hand.app.easel.desk.wire.id();
    player.send(relative, 1, &[id, pointer]);
    stay(&mut server, 0, "after one too many");
    assert_eq!(server.pointer_over(), None);
}

#[test]
fn a_drag_of_the_window_manager_ends_a_lock_and_movements_that_waited_for_it_are_told_as_one() {
    use super::managers::{FOCUS, MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, SEAT, WINDOW, Wm};
    const GET_POINTER_BINDING: u32 = 6;
    const START: u32 = 7;
    const END: u32 = 8;
    const ENABLE: u32 = 1;
    let (mut server, mut player, win) = started("keep-manager");
    let lock = player.wants(LOCK, win.surface, 0, ALWAYS);
    assert_eq!(player.told(&mut server, lock), [0]);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    let binding = wm.wire.id();
    wm.wire.send(seat, FOCUS, &words(&[window]));
    wm.wire
        .send(seat, GET_POINTER_BINDING, &words(&[binding, LEFT, 64]));
    wm.wire.send(binding, ENABLE, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(player.told(&mut server, lock).is_empty());

    server.key(SUPER, true);
    server.button(MOUSE, LEFT, true);
    wm.heard(&mut server);
    server.pointer_by(moved(3.0, 4.0));
    server.pointer_by(moved(5.0, -1.0));
    let heard = player.hand.heard(&mut server);
    assert_eq!(player.movements(&heard), Vec::<[u32; 6]>::new());
    wm.wire.send(seat, START, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = player.hand.heard(&mut server);
    assert_eq!(said(&heard, lock), [1]);
    assert_eq!(player.movements(&heard), Vec::<[u32; 6]>::new());
    assert_eq!(spot(&server), (648.0, 363.0));
    server.button(MOUSE, LEFT, false);
    wm.heard(&mut server);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    wm.wire.send(seat, END, &[]);
    for _ in 0..3 {
        wm.finish(&mut server, MANAGE_FINISH);
        wm.finish(&mut server, RENDER_FINISH);
    }
    assert_eq!(player.told(&mut server, lock), [0]);

    server.button(MOUSE, LEFT, true);
    wm.heard(&mut server);
    server.pointer_by(moved(3.0, 4.0));
    server.pointer_by(Moved {
        at: InputTime::from_micros((3 << 32) + 9),
        ..moved(5.0, -1.0)
    });
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = player.hand.heard(&mut server);
    let told = [3, 9, fixed(8.0), fixed(3.0), fixed(16.0), fixed(6.0)];
    assert_eq!(player.movements(&heard), [told]);
    assert_eq!(spot(&server), (648.0, 363.0));

    server.button(MOUSE, LEFT, false);
    wm.heard(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    player.hand.heard(&mut server);
    server.button(MOUSE, LEFT, true);
    wm.heard(&mut server);
    for (device, x, y) in [
        (MOUSE, 700.0, 300.0),
        (DeviceId(7), 10.0, 20.0),
        (MOUSE, 705.0, 290.0),
        (DeviceId(7), 11.0, 21.0),
        (DeviceId(8), 500.0, 500.0),
    ] {
        let at = InputTime::from_micros((3 << 32) + 11);
        server.pointer_to_from(device, (x, y), at);
    }
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = player.hand.heard(&mut server);
    let by = [fixed(6.0), fixed(-9.0)];
    let told: Vec<u32> = [[3, 11], by, by].concat();
    assert_eq!(player.movements(&heard).concat(), told);
    assert_eq!(player.motions(&heard), []);
}

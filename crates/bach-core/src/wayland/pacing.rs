use bach_model::{REDRAW_MS, Spot};

use super::cursors::{cursor_surface, entered_with, set_cursor};
use super::frames::UNSEEN_PACE;
use super::hands::Hand;
use super::locking::{self, Locker, locking_two};
use super::managers::{
    HIDE, MANAGE_DIRTY, MANAGE_FINISH, PROPOSE, RENDER_FINISH, RENDER_START, SET_POSITION, WINDOW,
    Wm,
};
use super::menus::drawn;
use super::paneled::{Asks, BAR, Shelf, both, one, show, two};
use super::wire::words;
use super::*;

const FRAME: u32 = 3;
const COMMIT: u32 = 6;
pub(super) const JUST_BEFORE: Duration = Duration::from_millis(1);

pub(super) fn waits(hand: &mut Hand, server: &mut Server, surface: u32) -> u32 {
    let wire = &mut hand.app.easel.desk.wire;
    let callback = wire.id();
    wire.send(surface, FRAME, &words(&[callback]));
    wire.send(surface, COMMIT, &[]);
    assert!(answered(hand, server, &[callback]).is_empty());
    callback
}

pub(super) fn answered(hand: &mut Hand, server: &mut Server, asked: &[u32]) -> Vec<u32> {
    let heard = hand.heard(server);
    let from = heard.iter().map(|(from, _, _)| *from);
    from.filter(|from| asked.contains(from)).collect()
}

fn managed(server: &mut Server) -> (Wm, Vec<u32>) {
    let (mut wm, heard) = Wm::binds(server);
    let windows = wm.made(&heard, WINDOW);
    wm.finish(server, MANAGE_FINISH);
    (wm, windows)
}

#[test]
fn an_app_hears_when_to_draw_from_the_screen_its_window_stands_on() {
    let begun = Instant::now();
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-screens");
    let left = hand.shows(&mut server, 400, 300);
    let right = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    for (window, x) in windows.iter().zip([100, 1400]) {
        let node = wm.node(*window);
        wm.wire.send(node, SET_POSITION, &words(&[x, 100]));
    }
    wm.finish(&mut server, RENDER_FINISH);
    let desk = &mut hand.app.easel.desk;
    let subs = desk.door(&mut server, "wl_subcompositor", 1);
    let child = hand.app.easel.surface();
    let wire = &mut hand.app.easel.desk.wire;
    let role = wire.id();
    wire.send(subs, 1, &words(&[role, child, right.surface]));
    wire.send(role, 5, &[]);
    let on_left = waits(&mut hand, &mut server, left.surface);
    let on_right = waits(&mut hand, &mut server, right.surface);
    let below = waits(&mut hand, &mut server, child);
    let all = [on_left, on_right, below];
    server.drew(one());
    assert_eq!(answered(&mut hand, &mut server, &all), [on_left]);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &all).is_empty());
    server.drew(two());
    assert_eq!(answered(&mut hand, &mut server, &all), [on_right, below]);
}

#[test]
fn a_bar_hears_from_its_own_screen() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "pace-bars");
    let on = |output| Asks { output, ..BAR };
    let (first, second) = (on(shelf.outputs[0]), on(shelf.outputs[1]));
    let (left, _) = shelf.shows(&mut server, first);
    let (right, _) = shelf.shows(&mut server, second);
    let hand = &mut shelf.hand;
    let all = [left, right].map(|bar| waits(hand, &mut server, bar.surface));
    server.drew(two());
    assert_eq!(answered(hand, &mut server, &all), [all[1]]);
    server.drew(one());
    assert_eq!(answered(hand, &mut server, &all), [all[0]]);
}

#[test]
fn an_app_whose_window_no_screen_shows_hears_ten_times_a_second() {
    let begun = Instant::now();
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-hidden");
    let win = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    wm.wire.send(windows[0], HIDE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    let before = Instant::now();
    let asked = waits(&mut hand, &mut server, win.surface);
    let after = Instant::now();
    server.drew(one());
    server.drew(two());
    server.tick_beside_screens(before + UNSEEN_PACE - JUST_BEFORE);
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
    server.tick_beside_screens(after + UNSEEN_PACE);
    assert_eq!(answered(&mut hand, &mut server, &[asked]), [asked]);
    show(&mut server, &[]);
    let asked = waits(&mut hand, &mut server, win.surface);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
    server.tick_beside_screens(Instant::now() + UNSEEN_PACE);
    assert_eq!(answered(&mut hand, &mut server, &[asked]), [asked]);
}

#[test]
fn an_unseen_window_that_a_round_waits_for_hears_at_the_next_tick() {
    for outside in [false, true] {
        hears_while_a_round_waits(outside);
    }
}

fn hears_while_a_round_waits(outside: bool) {
    let begun = Instant::now();
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-resized");
    let win = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    if outside {
        let node = wm.node(windows[0]);
        wm.wire.send(node, SET_POSITION, &words(&[5000, 100]));
    } else {
        wm.wire.send(windows[0], HIDE, &[]);
    }
    wm.finish(&mut server, RENDER_FINISH);
    let told = hand.app.hears(&mut server, win);
    if let Some(serial) = told.serials.last() {
        hand.app.acks(win, *serial);
    }
    let asked = waits(&mut hand, &mut server, win.surface);
    wm.finish(&mut server, MANAGE_DIRTY);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
    wm.wire.send(windows[0], PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    server.tick_beside_screens(begun);
    assert_eq!(answered(&mut hand, &mut server, &[asked]), [asked]);
    server.wm.clock += REDRAW_MS;
    server.tick_beside_screens(begun);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    let begun = Instant::now();
    let asked = waits(&mut hand, &mut server, win.surface);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
}

#[test]
fn a_window_out_of_every_screen_s_sight_hears_from_none() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-off");
    let win = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    let node = wm.node(windows[0]);
    let steps: [(i32, &[Spot]); 4] = [
        (5000, &[]),
        (-3999, &[one()]),
        (-4000, &[]),
        (1279, &[two()]),
    ];
    for (x, shows) in steps {
        wm.wire
            .send(node, SET_POSITION, &words(&[x.cast_unsigned(), 100]));
        wm.finish(&mut server, RENDER_FINISH);
        let asked = waits(&mut hand, &mut server, win.surface);
        for on in [one(), two()] {
            server.drew(on);
            let wanted: &[u32] = if shows.contains(&on) { &[asked] } else { &[] };
            assert_eq!(answered(&mut hand, &mut server, &[asked]), wanted, "{x}");
        }
        wm.finish(&mut server, MANAGE_DIRTY);
        wm.finish(&mut server, MANAGE_FINISH);
    }
}

#[test]
fn while_a_screen_is_held_the_other_one_that_shows_a_part_of_the_window_answers() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-held");
    let win = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    let node = wm.node(windows[0]);
    wm.wire.send(node, SET_POSITION, &words(&[1200, 100]));
    wm.finish(&mut server, RENDER_FINISH);
    let steps: [(&[u64], Spot); 3] = [(&[], two()), (&[2], one()), (&[], two())];
    for (held, answers) in steps {
        server.monitors(&[], held);
        let asked = waits(&mut hand, &mut server, win.surface);
        for on in [one(), two()] {
            server.drew(on);
            let wanted: &[u32] = if on == answers { &[asked] } else { &[] };
            assert_eq!(answered(&mut hand, &mut server, &[asked]), wanted);
        }
    }
}

#[test]
fn a_menu_that_only_the_next_screen_shows_hears_from_that_one() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-menu");
    let win = hand.shows(&mut server, 400, 300);
    let (mut wm, windows) = managed(&mut server);
    let node = wm.node(windows[0]);
    wm.wire.send(node, SET_POSITION, &words(&[980, 100]));
    wm.finish(&mut server, RENDER_FINISH);
    let positioner = hand.app.positioner((100, 100), (370, 0), false);
    let menu = hand.app.unsaid_menu(win.xdg, positioner);
    hand.app.easel.commit(menu.surface);
    let heard = hand.heard(&mut server);
    drawn(&mut hand, &heard, &menu);
    let asked = [win.surface, menu.surface].map(|of| waits(&mut hand, &mut server, of));
    server.drew(one());
    assert_eq!(answered(&mut hand, &mut server, &asked), [asked[0]]);
    server.drew(two());
    assert_eq!(answered(&mut hand, &mut server, &asked), [asked[1]]);
}

#[test]
fn a_lock_during_a_resize_hides_the_window_that_the_round_waits_for() {
    let begun = Instant::now();
    let (mut server, ..) = locking_two();
    let mut hand = Hand::new(&mut server, "pace-both");
    let wins = [
        hand.shows(&mut server, 400, 300),
        hand.shows(&mut server, 400, 300),
    ];
    let (mut wm, windows) = managed(&mut server);
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.wire.send(windows[0], PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    let asked = wins.map(|win| waits(&mut hand, &mut server, win.surface));
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &asked).is_empty());
    let _locker = Locker::new(&mut server, "pace-over");
    server.tick_beside_screens(begun);
    assert_eq!(answered(&mut hand, &mut server, &asked), [asked[0]]);
    server.wm.clock += REDRAW_MS;
    server.tick_beside_screens(begun);
    let begun = Instant::now();
    let again = waits(&mut hand, &mut server, wins[0].surface);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &[again]).is_empty());
}

#[test]
fn while_locked_each_screen_answers_its_lock_and_no_window() {
    let (mut server, right, _) = locking_two();
    let mut hand = Hand::new(&mut server, "pace-behind");
    let win = hand.shows(&mut server, 400, 300);
    let mut locker = Locker::new(&mut server, "pace-lock");
    server.lock_shown();
    let on: Vec<u32> = locker.outputs.clone();
    let faces = [0, 1].map(|at| locker.shows_on(&mut server, on[at]).0);
    let behind = waits(&mut hand, &mut server, win.surface);
    let all = faces.map(|face| waits(&mut locker.hand, &mut server, face));
    let turns: [(Spot, u32); 2] = [(right, all[1]), (locking::spot(), all[0])];
    for (spot, wanted) in turns {
        server.drew(spot);
        assert_eq!(answered(&mut locker.hand, &mut server, &all), [wanted]);
    }
    assert!(answered(&mut hand, &mut server, &[behind]).is_empty());
    locker.unlocks(&mut server);
    server.drew(right);
    server.drew(locking::spot());
    assert_eq!(answered(&mut hand, &mut server, &[behind]), [behind]);
}

#[test]
fn the_pointer_an_app_draws_hears_from_the_screen_the_pointer_is_on() {
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-pointer");
    hand.app.shows(&mut server, 400, 300);
    server.pointer_to(640.0, 360.0);
    let serial = entered_with(&mut hand, &mut server);
    let cursor = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, cursor, (3, 4));
    let asked = waits(&mut hand, &mut server, cursor);
    server.drew(two());
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
    server.drew(one());
    assert_eq!(answered(&mut hand, &mut server, &[asked]), [asked]);
}

#[test]
fn a_surface_that_goes_is_answered_at_the_next_tick() {
    let begun = Instant::now();
    let mut server = both();
    let mut hand = Hand::new(&mut server, "pace-gone");
    let surface = hand.app.easel.surface();
    let asked = waits(&mut hand, &mut server, surface);
    server.tick_beside_screens(begun);
    assert!(answered(&mut hand, &mut server, &[asked]).is_empty());
    hand.app.easel.destroy(surface);
    hand.heard(&mut server);
    server.tick_beside_screens(begun);
    assert_eq!(answered(&mut hand, &mut server, &[asked]), [asked]);
}

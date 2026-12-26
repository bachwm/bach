use bach_model::{Point, Size, Spot};

use super::managers::{
    Heard, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, OUTPUT, RENDER_FINISH, SEQUENCE, Wm,
    ended_after, of,
};
use super::paneled::{Asks, BAR, LAUNCHER, Shelf, both, on_screen, one, show, two};
use super::wire::{error, word};
use super::*;

const DIMENSIONS: u32 = 2;
const HELD: u32 = 5;
const LIT: u32 = 6;
const FREE_AREA: u32 = 8;
const SET_DEFAULT: u32 = 1;

fn free(heard: &Heard, output: u32) -> Vec<(i32, i32, i32, i32)> {
    of(heard, output, FREE_AREA)
        .iter()
        .map(|body| {
            let at = |byte| word(body, byte) as i32;
            (at(0), at(4), at(8), at(12))
        })
        .collect()
}

fn rounds_end(wm: &mut Wm, server: &mut Server) {
    wm.finish(server, MANAGE_FINISH);
    wm.finish(server, RENDER_FINISH);
}

fn taken(server: &mut Server) -> (Wm, Vec<u32>, Heard) {
    let (mut wm, heard) = Wm::binds(server);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(outputs.len(), 2);
    rounds_end(&mut wm, server);
    (wm, outputs, heard)
}

fn on_the_second(shelf: &Shelf) -> Asks {
    Asks {
        output: shelf.outputs[1],
        ..BAR
    }
}

#[test]
fn each_screen_tells_what_its_bars_leave_free_when_they_come_and_go() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "bars");
    let on = shelf.outputs[1];
    let (_, _) = shelf.shows(&mut server, Asks { output: on, ..BAR });
    let (mut wm, outputs, heard) = taken(&mut server);
    assert_eq!(free(&heard, outputs[0]), [(0, 0, 1280, 720)]);
    assert_eq!(free(&heard, outputs[1]), [(0, 30, 1000, 570)]);

    let (bar, _) = shelf.shows(&mut server, Asks { zone: 40, ..BAR });
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(free(&heard, outputs[0]), [(0, 40, 1280, 680)]);
    assert!(free(&heard, outputs[1]).is_empty());
    assert!(of(&heard, outputs[0], DIMENSIONS).is_empty());
    let told = heard.iter().position(|(_, code, _)| *code == FREE_AREA);
    let start = heard
        .iter()
        .position(|(from, code, _)| *from == wm.manager && *code == MANAGE_START);
    assert!(told < start, "{heard:?}");
    rounds_end(&mut wm, &mut server);

    shelf.send(bar.role, 7, &[]);
    shelf.hand.heard(&mut server);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(free(&heard, outputs[0]), [(0, 0, 1280, 720)]);
}

#[test]
fn a_launcher_takes_no_room_and_starts_no_round() {
    let mut server = both();
    let (mut wm, _, _) = taken(&mut server);
    let mut shelf = Shelf::new(&mut server, "launcher");
    shelf.shows(&mut server, LAUNCHER);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_bar_that_comes_during_a_round_is_told_at_the_start_of_the_next() {
    let mut server = both();
    let (mut wm, outputs, _) = taken(&mut server);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    assert_eq!(wm.heard(&mut server).len(), 1);
    let mut shelf = Shelf::new(&mut server, "bars");
    shelf.shows(&mut server, BAR);
    assert!(wm.heard(&mut server).is_empty());
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(free(&heard, outputs[0]), [(0, 30, 1280, 690)]);
}

#[test]
fn a_screen_that_changes_its_size_tells_the_free_area_after_it() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "bars");
    shelf.shows(&mut server, BAR);
    let (mut wm, outputs, _) = taken(&mut server);
    let size = Size {
        width: 1280,
        height: 800,
    };
    show(&mut server, &[Spot { size, ..one() }, two()]);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(free(&heard, outputs[0]), [(0, 30, 1280, 770)]);
    assert!(free(&heard, outputs[1]).is_empty());
    let sized = heard
        .iter()
        .position(|(from, code, _)| *from == outputs[0] && *code == DIMENSIONS);
    let told = heard
        .iter()
        .position(|(from, code, _)| *from == outputs[0] && *code == FREE_AREA);
    assert!(sized.is_some() && sized < told, "{heard:?}");
}

#[test]
fn a_held_screen_keeps_its_free_area_and_says_a_new_one_when_its_monitor_is_back() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "bars");
    let asks = on_the_second(&shelf);
    let (_, _) = shelf.shows(&mut server, asks);
    let (mut wm, outputs, _) = taken(&mut server);
    server.monitors(&[], &[2]);
    show(&mut server, &[one()]);
    server.screens_settled();
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], HELD).len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert!(free(&heard, outputs[1]).is_empty());
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
    server.monitors(&[], &[]);
    show(&mut server, &[one(), two()]);
    server.screens_settled();
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], LIT).len(), 1);
    assert_eq!(free(&heard, outputs[1]), [(0, 0, 1000, 600)]);
}

#[test]
fn a_launcher_opens_on_the_screen_the_window_manager_made_the_default() {
    let mut server = both();
    let (mut wm, outputs, _) = taken(&mut server);
    let mut shelf = Shelf::new(&mut server, "launcher");
    let (first, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, one()), [first.surface]);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    wm.wire.send(outputs[1], SET_DEFAULT, &[]);
    wm.heard(&mut server);
    let (early, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, one()), [first.surface, early.surface]);
    rounds_end(&mut wm, &mut server);
    let (late, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, two()), [late.surface]);
    let asks = Asks {
        output: shelf.outputs[0],
        ..LAUNCHER
    };
    let (named, _) = shelf.shows(&mut server, asks);
    assert_eq!(
        on_screen(&server, one()),
        [first.surface, early.surface, named.surface]
    );
    drop(wm);
    super::wire::hears_all(&mut server);
    let (after, _) = shelf.shows(&mut server, LAUNCHER);
    assert!(on_screen(&server, one()).contains(&after.surface));
}

#[test]
fn a_launcher_opens_elsewhere_while_the_default_is_held_in_its_spot() {
    let mut server = both();
    let (mut wm, outputs, _) = taken(&mut server);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    wm.wire.send(outputs[1], SET_DEFAULT, &[]);
    wm.heard(&mut server);
    rounds_end(&mut wm, &mut server);
    server.monitors(&[], &[2]);
    server.screens_settled();
    rounds_end(&mut wm, &mut server);
    let mut shelf = Shelf::new(&mut server, "launcher");
    let (dark, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, one()), [dark.surface]);
    server.rebuilds();
    let (again, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, one()), [dark.surface, again.surface]);
    server.monitors(&[], &[]);
    server.screens_settled();
    rounds_end(&mut wm, &mut server);
    let (back, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, two()), [back.surface]);
    assert!(server.wm.in_control());
}

#[test]
fn a_default_made_outside_a_manage_round_ends_the_window_manager() {
    let mut server = both();
    let (mut wm, outputs, _) = taken(&mut server);
    wm.wire.send(outputs[1], SET_DEFAULT, &[]);
    let (said, ended) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(error(&said).map(|(code, _)| code), Some(SEQUENCE));
    assert!(ended);
}

#[test]
fn making_a_screen_that_left_the_default_changes_nothing() {
    let mut server = both();
    let (mut wm, outputs, _) = taken(&mut server);
    show(&mut server, &[one()]);
    wm.heard(&mut server);
    wm.wire.send(outputs[1], SET_DEFAULT, &[]);
    rounds_end(&mut wm, &mut server);
    assert!(server.wm.in_control());
    let back = Spot {
        at: Point { x: 1280, y: 0 },
        ..two()
    };
    show(&mut server, &[one(), back]);
    rounds_end(&mut wm, &mut server);
    let mut shelf = Shelf::new(&mut server, "launcher");
    let (face, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(on_screen(&server, one()), [face.surface]);
}

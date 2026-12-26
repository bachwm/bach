use super::super::blurring::wallpaper;
use super::super::capturing::lit;
use super::super::drawing::onto_screen_at;
use super::super::outputs::tests::{names, surface_told};
use super::super::toplevels::events;
use super::super::wire::{bind, heard_from, word};
use super::*;
use crate::backend::gpu::Drawing;

const KEEP_ON_OUTPUT: u32 = 25;
const HOLD_ROW: u32 = 4;
const LET_GO_OF_ROW: u32 = 5;
const SET_SHADOW: u32 = 19;
const CLOSE: u32 = 4;
const DESTROY: u32 = 0;
const FRAME: u32 = 3;
const COMMIT: u32 = 6;
const LEFT: Point = Point { x: 0, y: 0 };
const RIGHT: Point = Point { x: WIDE, y: 0 };

struct Pair {
    desk: Desk,
    outputs: [u32; 2],
    gpu: Drawing,
    kept: Textures<GlesTexture>,
}

fn pair() -> Pair {
    let mut desk = desk();
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    let both = [lit(1, "DP-1", LEFT.x), lit(2, "DP-2", RIGHT.x)];
    desk.server.screens(&both.clone().map(|lit| lit.spot()));
    desk.server.outputs(&both);
    let heard = desk.wm.heard(&mut desk.server);
    let right = desk.wm.made(&heard, OUTPUT)[0];
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    Pair {
        outputs: [desk.output, right],
        desk,
        gpu: on_software(),
        kept: Textures::default(),
    }
}

impl Pair {
    fn opens_a_round(&mut self) {
        self.desk.wm.finish(&mut self.desk.server, MANAGE_DIRTY);
        self.desk.wm.finish(&mut self.desk.server, MANAGE_FINISH);
    }

    fn keeps_on(&mut self, output: u32) {
        let wire = &mut self.desk.wm.wire;
        wire.send(self.desk.window, KEEP_ON_OUTPUT, &words(&[output]));
    }

    fn stands_at(&mut self, x: i32) {
        self.opens_a_round();
        self.desk.places(x.cast_unsigned(), 10);
        self.both(0);
    }

    fn both(&mut self, ms: u64) -> [Onscreen; 2] {
        self.desk.passes(ms);
        [LEFT, RIGHT].map(|corner| {
            let onto = Onto::upright(WIDE, HIGH);
            let (renderer, server) = (self.gpu.renderer(), &mut self.desk.server);
            onto_screen_at::<_, GlesTexture>(corner, renderer, server, onto, &mut self.kept).0
        })
    }

    fn reds(&mut self, ms: u64) -> [Option<(i32, i32, i32, i32)>; 2] {
        self.both(ms).map(|seen| holds(&seen, RED))
    }

    fn hears_from(&mut self) -> [bool; 2] {
        let Desk {
            server,
            studio,
            win,
            ..
        } = &mut self.desk;
        let wire = &mut studio.desk.wire;
        let spots = [server.windows().lit()[0], server.windows().lit()[1]];
        spots.map(|spot| {
            let callback = wire.id();
            wire.send(win.surface, FRAME, &words(&[callback]));
            wire.send(win.surface, COMMIT, &[]);
            wire.read(server);
            server.drew(spot);
            heard_from(&wire.read(server), callback)
        })
    }

    fn points_at(&mut self, x: f64) -> bool {
        self.desk.server.pointer_to(x, 20.0);
        self.desk.server.pointer_beneath().is_some()
    }
}

#[test]
fn a_window_kept_on_its_screen_is_seen_heard_and_pointed_at_only_there() {
    let mut pair = pair();
    pair.stands_at(180);
    pair.both(200);
    let (whole, over) = (Some((180, 10, 20, 20)), Some((0, 10, 20, 20)));
    assert_eq!(pair.reds(0), [whole, over]);
    assert!(pair.points_at(190.0) && pair.points_at(210.0));
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(180, 10);
    assert_eq!(pair.reds(0), [whole, None]);
    assert!(pair.points_at(190.0) && !pair.points_at(210.0));
    assert_eq!(pair.hears_from(), [true, false]);
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[1]);
    pair.desk.places(180, 10);
    assert_eq!(pair.reds(0), [None, over]);
    assert!(!pair.points_at(190.0) && pair.points_at(210.0));
    assert_eq!(pair.hears_from(), [false, true]);
    pair.opens_a_round();
    pair.keeps_on(0);
    pair.desk.places(180, 10);
    assert_eq!(pair.reds(0), [whole, over]);
}

#[test]
fn nothing_of_a_kept_window_with_all_its_looks_is_seen_beside_its_screen() {
    let mut pair = pair();
    let Desk { server, studio, .. } = &mut pair.desk;
    wallpaper(studio, server, [BLUE, BLUE]);
    let empty = pair.both(0)[1].at((5, 15, 1, 1));
    pair.opens_a_round();
    for (request, asked) in [
        (SET_BORDER, vec![4, GREEN, GREEN]),
        (SET_CORNERS, vec![8]),
        (SET_SHADOW, vec![12, 0xff00_0000, 0, 0]),
        (SET_OPACITY, vec![50, 50]),
        (SET_WALLPAPER_BLUR, vec![8]),
        (SET_REAL_BLUR, vec![1]),
    ] {
        let wire = &mut pair.desk.wm.wire;
        wire.send(pair.desk.window, request, &words(&asked));
    }
    pair.desk.places(180, 10);
    pair.both(0);
    let [_, right] = pair.both(200);
    assert_ne!(right.at((5, 15, 1, 1)), empty);
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(180, 10);
    let [left, right] = pair.both(0);
    assert_eq!(left.at((177, 20, 1, 1)), GREEN);
    for y in [2, 7, 12, 20, 28, 32, 36] {
        for x in [0, 5, 18, 22, 28] {
            assert_eq!(right.at((x, y, 1, 1)), empty, "{x} {y}");
        }
    }
}

#[test]
fn a_menu_of_a_kept_window_is_only_on_its_screen() {
    let mut pair = pair();
    pair.stands_at(175);
    pair.both(200);
    pair.desk.opens_a_menu(60, 10);
    let greens = |pair: &mut Pair| pair.both(0).map(|seen| holds(&seen, GREEN).is_some());
    assert!(greens(&mut pair)[1]);
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(175, 10);
    assert_eq!(greens(&mut pair), [true, false]);
}

#[test]
fn a_kept_window_glides_in_and_out_over_the_edge_of_its_screen() {
    let mut pair = pair();
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(10, 10);
    pair.both(200);
    pair.stands_at(310);
    assert_eq!(pair.reds(50), [Some((160, 10, 40, 20)), None]);
    assert_eq!(pair.reds(30), [None, None]);
    assert_eq!(pair.reds(20), [None, None]);
    assert!(!pair.desk.server.moving());
    assert_eq!(pair.hears_from(), [false, false]);
    pair.stands_at(10);
    assert_eq!(pair.reds(50), [Some((160, 10, 40, 20)), None]);
    pair.stands_at(-90);
    assert_eq!(pair.reds(100), [None, None]);
    pair.stands_at(10);
    assert_eq!(pair.reds(80), [Some((0, 10, 30, 20)), None]);
}

#[test]
fn a_kept_window_that_lies_over_a_whole_other_screen_keeps_its_border() {
    let mut pair = pair();
    pair.desk.wm.finish(&mut pair.desk.server, MANAGE_DIRTY);
    pair.desk.answers(400, 200);
    pair.keeps_on(pair.outputs[0]);
    let border = words(&[3, GREEN, GREEN]);
    let wire = &mut pair.desk.wm.wire;
    wire.send(pair.desk.window, SET_BORDER, &border);
    pair.desk.places(200, 0);
    pair.both(0);
    let [left, right] = pair.both(200);
    assert_eq!(holds(&left, GREEN), Some((197, 0, 3, 100)));
    assert_eq!(holds(&right, GREEN).or(holds(&right, RED)), None);
}

#[test]
fn a_kept_window_that_closes_is_seen_closing_only_on_its_screen() {
    let mut pair = pair();
    pair.opens_a_round();
    let line = words(&[CLOSE, 100, 0, 0, 1000, 1000]);
    let manager = pair.desk.wm.manager;
    pair.desk.wm.wire.send(manager, CURVE, &line);
    let style = words(&[0, 0]);
    pair.desk.wm.wire.send(manager, CLOSE_STYLE, &style);
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(180, 10);
    pair.both(0);
    pair.both(200);
    let surface = pair.desk.win.surface;
    for id in [surface + 2, surface + 1, surface] {
        pair.desk.studio.desk.wire.send(id, DESTROY, &[]);
    }
    pair.desk.studio.settles(&mut pair.desk.server);
    assert_eq!(pair.reds(0), [Some((180, 10, 20, 20)), None]);
    let [left, right] = pair.both(50);
    assert!(close_to(left.at((190, 20, 1, 1)), [0x80, 0, 0]));
    assert!(close_to(right.at((10, 20, 1, 1)), [0, 0, 0]));
}

#[test]
fn a_kept_window_that_is_resized_keeps_its_old_picture_while_other_screens_are_drawn() {
    let mut pair = pair();
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(10, 10);
    pair.both(200);
    pair.desk.wm.finish(&mut pair.desk.server, MANAGE_DIRTY);
    pair.desk.asks(80, 40);
    let renderer = pair.gpu.renderer();
    pair.desk.server.keeps_the_resized(renderer, &mut pair.kept);
    assert_eq!(pair.kept.kept_before(), 1);
    pair.desk.acks();
    let picture = pair.desk.studio.painted(80, 40, BLUE);
    pair.desk.studio.gives(pair.desk.win.surface, picture);
    pair.desk.studio.settles(&mut pair.desk.server);
    assert_eq!(pair.reds(20), [Some((10, 10, 40, 20)), None]);
}

#[test]
fn an_app_is_told_only_the_output_its_window_is_kept_on() {
    let mut pair = pair();
    let Desk {
        server,
        studio,
        win,
        ..
    } = &mut pair.desk;
    let events = studio.desk.wire.read(server);
    let mut bound = Vec::new();
    for name in names(&events, studio.desk.registry, "wl_output") {
        let output = studio.desk.wire.id();
        let bind = bind(name, "wl_output", 4, output);
        studio.desk.wire.send(studio.desk.registry, 0, &bind);
        bound.push(output);
    }
    assert_eq!(bound.len(), 2);
    let surface = win.surface;
    let told = |pair: &mut Pair| {
        let events = pair.desk.studio.desk.wire.read(&mut pair.desk.server);
        surface_told(&events, surface)
    };
    let first = told(&mut pair);
    let [(0, left)] = first[..] else {
        panic!("{first:?}")
    };
    let right = *bound.iter().find(|output| **output != left).unwrap();
    pair.stands_at(180);
    assert_eq!(told(&mut pair), [(0, right)]);
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(180, 10);
    assert_eq!(told(&mut pair), [(1, right)]);
    pair.stands_at(250);
    assert_eq!(told(&mut pair), [(1, left)]);
}

#[test]
fn an_app_beyond_the_edge_is_told_the_scale_of_the_screen_its_window_is_kept_on() {
    let mut pair = pair();
    let Desk {
        server,
        studio,
        win,
        ..
    } = &mut pair.desk;
    let door = studio
        .desk
        .door(server, "wp_fractional_scale_manager_v1", 1);
    let scale = studio.desk.wire.id();
    let asked = words(&[scale, win.surface]);
    studio.desk.wire.send(door, 1, &asked);
    let told = |pair: &mut Pair| -> Vec<u32> {
        let heard = pair.desk.studio.desk.wire.read(&mut pair.desk.server);
        let heard = events(&heard).into_iter();
        let heard = heard.filter(|(from, _, _)| *from == scale);
        heard.map(|(_, _, body)| word(&body, 0)).collect()
    };
    pair.stands_at(10);
    assert_eq!(told(&mut pair), [120]);
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(210, 10);
    let mut both = [lit(1, "DP-1", LEFT.x), lit(2, "DP-2", RIGHT.x)];
    both[0].scale = 180;
    both[1].scale = 240;
    pair.desk.server.outputs(&both);
    assert_eq!(told(&mut pair), [180]);
}

#[test]
fn a_window_kept_on_a_screen_that_goes_is_not_shown_until_it_is_back() {
    let mut pair = pair();
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[1]);
    pair.desk.places(180, 10);
    assert_eq!(pair.desk.server.windows().drawn().len(), 1);
    let both = pair.desk.server.windows().lit().to_vec();
    pair.desk.server.screens(&both[..1]);
    assert_eq!(pair.desk.server.windows().drawn(), []);
    pair.desk.server.screens(&both);
    assert_eq!(pair.desk.server.windows().drawn().len(), 1);
}

#[test]
fn an_output_that_was_removed_keeps_no_window() {
    let mut pair = pair();
    let first = pair.desk.server.windows().lit()[..1].to_vec();
    pair.desk.server.screens(&first);
    pair.desk.wm.finish(&mut pair.desk.server, MANAGE_FINISH);
    pair.keeps_on(pair.outputs[1]);
    pair.desk.places(10, 10);
    let drawn = pair.desk.server.windows().drawn();
    assert!(drawn.len() == 1 && !drawn[0].confined, "{drawn:?}");
}

#[test]
fn the_windows_kept_on_a_screen_follow_the_hand_and_run_on_when_it_lets_go() {
    let mut pair = pair();
    pair.opens_a_round();
    pair.keeps_on(pair.outputs[0]);
    pair.desk.places(10, 10);
    pair.both(200);
    let asks = |pair: &mut Pair, request, args: &[u32], x: i32| {
        pair.opens_a_round();
        let wire = &mut pair.desk.wm.wire;
        wire.send(pair.outputs[0], request, &words(args));
        pair.desk.places(x.cast_unsigned(), 10);
    };
    asks(&mut pair, HOLD_ROW, &[], 170);
    assert_eq!(pair.reds(0), [Some((170, 10, 30, 20)), None]);
    asks(&mut pair, HOLD_ROW, &[], 100);
    assert_eq!(pair.reds(0), [Some((100, 10, 40, 20)), None]);
    asks(&mut pair, LET_GO_OF_ROW, &[400, 300, 0], -20);
    assert_eq!(pair.reds(0), [Some((100, 10, 40, 20)), None]);
    let [Some((x, ..)), None] = pair.reds(50) else {
        panic!("it is not seen on its own screen alone")
    };
    assert!((1..100).contains(&x), "{x}");
    assert_eq!(pair.reds(2000), [Some((0, 10, 20, 20)), None]);
    assert!(!pair.desk.server.moving());
    pair.stands_at(100);
    let [Some((x, ..)), None] = pair.reds(50) else {
        panic!("it is not seen on its own screen alone")
    };
    assert!((1..100).contains(&x), "{x}");
}

#[test]
fn a_row_let_go_with_a_spring_out_of_bounds_is_an_error() {
    for (ms, bounce, broken) in [
        (300, 0, false),
        (0, 0, true),
        (2001, 0, true),
        (300, 51, true),
    ] {
        let mut pair = pair();
        pair.opens_a_round();
        let Desk { wm, server, .. } = &mut pair.desk;
        let asked = words(&[0, ms, bounce]);
        wm.wire.send(pair.outputs[0], LET_GO_OF_ROW, &asked);
        hears_all(server);
        let _ = server.flush();
        let said = error(&wm.wire.ended().0).map(|(code, _)| code);
        assert_eq!(said, broken.then_some(INVALID_ANIMATION), "{ms} {bounce}");
    }
}

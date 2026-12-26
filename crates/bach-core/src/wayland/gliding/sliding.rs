use super::super::capturing::{BLACK, HIDE_FROM_CAPTURE, Recorder, lit, seen_by_the_card};
use super::super::managers::{HIDE, SHOW};
use super::super::wire::heard_from;
use super::*;

const FRAME: u32 = 3;
const COMMIT: u32 = 6;
const PASS: u32 = 5;
const PASS_STYLE: u32 = 16;
const GET_WORKSPACE: u32 = 5;
const SET_NUMBER: u32 = 2;
const SET_OUTPUT: u32 = 3;
const SET_STATE: u32 = 4;
const SET_SHADOW: u32 = 19;
pub(super) const SET_WORKSPACE: u32 = 15;
pub(super) const SLIDE: u32 = 0;
const FADES: u32 = 1;

pub(super) struct Passes {
    pub(super) desk: Desk,
    pub(super) windows: [u32; 2],
    pub(super) spaces: [u32; 2],
}

pub(super) fn passes(style: u32) -> Passes {
    let mut desk = desk();
    let other = desk.opens([0, 0], BLUE);
    desk.after(500);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let windows = [desk.window, other];
    let spaces = [1, 2].map(|number| {
        let space = desk.wm.wire.id();
        let manager = desk.wm.manager;
        let wire = &mut desk.wm.wire;
        wire.send(manager, GET_WORKSPACE, &words(&[space]));
        wire.send(space, SET_NUMBER, &words(&[number]));
        wire.send(space, SET_OUTPUT, &words(&[desk.output]));
        space
    });
    let mut one = Passes {
        desk,
        windows,
        spaces,
    };
    let (manager, wire) = (one.desk.wm.manager, &mut one.desk.wm.wire);
    wire.send(manager, CURVE, &words(&[PASS, 100, 0, 0, 1000, 1000]));
    wire.send(manager, PASS_STYLE, &words(&[style]));
    for (window, space) in windows.into_iter().zip(spaces) {
        wire.send(window, SET_WORKSPACE, &words(&[space]));
    }
    one.shows(0);
    one.desk.passes(0);
    one
}

impl Passes {
    pub(super) fn shows(&mut self, at: usize) {
        self.shows_at(at, 10);
    }

    pub(super) fn shows_at(&mut self, at: usize, y: u32) {
        let wire = &mut self.desk.wm.wire;
        for (index, (window, space)) in self.windows.into_iter().zip(self.spaces).enumerate() {
            wire.send(window, if index == at { SHOW } else { HIDE }, &[]);
            wire.send(space, SET_STATE, &words(&[u32::from(index == at)]));
        }
        self.desk.places(10, y);
    }

    fn goes_to(&mut self, at: usize) {
        self.desk.wm.finish(&mut self.desk.server, MANAGE_DIRTY);
        self.desk.wm.finish(&mut self.desk.server, MANAGE_FINISH);
        self.shows(at);
    }

    pub(super) fn hears_from<const N: usize>(&mut self, spots: [Spot; N]) -> [bool; N] {
        self.hears_on(self.desk.win.surface, spots)
    }

    pub(super) fn hears_on<const N: usize>(&mut self, surface: u32, spots: [Spot; N]) -> [bool; N] {
        let Desk { server, studio, .. } = &mut self.desk;
        let wire = &mut studio.desk.wire;
        spots.map(|spot| {
            let callback = wire.id();
            wire.send(surface, FRAME, &words(&[callback]));
            wire.send(surface, COMMIT, &[]);
            wire.read(server);
            server.drew(spot);
            heard_from(&wire.read(server), callback)
        })
    }

    pub(super) fn after(&mut self, ms: u64, drawn: usize) -> Onscreen {
        self.desk.drawn = drawn;
        self.desk.after(ms)
    }
}

#[test]
fn the_windows_of_two_workspaces_pass_one_above_the_other_with_their_borders() {
    let mut one = passes(SLIDE);
    assert_eq!(red(&one.after(0, 1)), (10, 10, 40, 20));
    one.goes_to(1);
    assert_eq!(one.desk.server.windows().drawn().len(), 1);
    assert_eq!(red(&one.after(0, 1)), (10, 10, 40, 20));
    let seen = one.after(20, 1);
    assert_eq!(holds(&seen, RED), Some((10, 0, 40, 10)));
    let seen = one.after(15, 0);
    assert_eq!(holds(&seen, RED), None);
    let seen = one.after(45, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 60, 60, 40)));
    assert_eq!(seen.at((130, 59, 1, 1)), GREEN);
    let seen = one.after(20, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 40, 60, 40)));
    assert!(!one.desk.server.moving());
    one.goes_to(0);
    one.after(0, 1);
    let seen = one.after(20, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 60, 60, 40)));
    assert_eq!(red(&one.after(80, 1)), (10, 10, 40, 20));
}

#[test]
fn a_window_that_hangs_over_the_edge_is_cut_where_its_workspace_ends() {
    let mut one = passes(SLIDE);
    let spot = one.desk.server.windows().lit()[0];
    one.goes_to(1);
    one.after(0, 1);
    one.after(100, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.shows_at(0, 90);
    one.after(0, 1);
    let seen = one.after(100, 1);
    assert_eq!(holds(&seen, RED), Some((10, 90, 40, 10)));
    one.goes_to(1);
    one.after(0, 1);
    let seen = one.after(50, 2);
    assert_eq!(holds(&seen, RED), Some((10, 40, 40, 10)));
    one.desk.passes(45);
    assert_eq!(one.hears_from([spot]), [true]);
    let seen = one.after(0, 2);
    assert_eq!(holds(&seen, RED), Some((10, 0, 40, 5)));
    one.desk.passes(5);
    assert_eq!(one.hears_from([spot]), [false]);
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, RED), None);
}

#[test]
fn a_window_hidden_from_capture_is_captured_black_only_up_to_where_its_workspace_ends() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    desk.server.offers_capture();
    desk.server.outputs(&[lit(1, "DP-1", 0)]);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.wm.wire.send(desk.window, HIDE_FROM_CAPTURE, &[]);
    one.shows_at(0, 90);
    one.after(0, 1);
    one.after(200, 1);
    let recorder = Recorder::new(&mut one.desk.server, &mut one.desk.studio);
    let session = recorder.session(&mut one.desk.studio.desk.wire, 0);
    one.goes_to(1);
    one.after(0, 1);
    let shown = one.after(50, 2);
    assert_eq!(holds(&shown, RED), Some((10, 40, 40, 10)));
    let Desk { server, studio, .. } = &mut one.desk;
    let captured = seen_by_the_card(studio, server, session);
    assert_eq!(holds(&captured, RED), None);
    assert_eq!(holds(&captured, BLACK), Some((10, 40, 40, 10)));
}

#[test]
fn nothing_of_a_window_with_all_its_looks_reaches_beyond_its_workspace() {
    for corners in [0, 8] {
        for real in [0, 1] {
            let mut one = passes(SLIDE);
            let desk = &mut one.desk;
            wallpaper(&mut desk.studio, &mut desk.server, [BLUE, BLUE]);
            desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
            desk.wm.finish(&mut desk.server, MANAGE_FINISH);
            for (request, asked) in [
                (SET_BORDER, vec![4, GREEN, GREEN]),
                (SET_CORNERS, vec![corners]),
                (SET_SHADOW, vec![12, 0xff00_0000, 0, 0]),
                (SET_OPACITY, vec![50, 50]),
                (SET_WALLPAPER_BLUR, vec![8]),
                (SET_REAL_BLUR, vec![real]),
            ] {
                desk.wm.wire.send(desk.window, request, &words(&asked));
            }
            one.shows_at(0, 85);
            one.after(0, 3);
            one.after(200, 3);
            one.goes_to(1);
            one.after(0, 3);
            let seen = one.after(50, 4);
            let bare = seen.at((190, 60, 1, 1));
            for on in [(30, 45), (7, 45), (30, 25)] {
                assert_ne!(seen.at((on.0, on.1, 1, 1)), bare, "{on:?}");
            }
            for x in [2, 7, 12, 30, 48, 52, 56] {
                for y in [50, 52, 55, 57, 62] {
                    let beyond = seen.at((x, y, 1, 1));
                    assert_eq!(beyond, bare, "{corners} {real} {x} {y}");
                }
            }
        }
    }
}

#[test]
fn a_workspace_fades_into_the_other_at_its_place() {
    let mut one = passes(FADES);
    one.goes_to(1);
    one.after(0, 2);
    let half = one.after(50, 2);
    assert!(close_to(half.at((30, 20, 1, 1)), [0x80, 0, 0]));
    assert!(close_to(half.at((130, 60, 1, 1)), [0, 0, 0x80]));
    assert!(close_to(half.at((99, 60, 1, 1)), [0, 0x80, 0]));
    let end = one.after(50, 1);
    assert_eq!(holds(&end, RED), None);
    assert_eq!(holds(&end, BLUE), Some((100, 40, 60, 40)));
}

#[test]
fn the_pointer_and_the_keys_know_nothing_of_a_window_that_slides_away() {
    let mut one = passes(SLIDE);
    one.goes_to(1);
    one.after(0, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.desk.wm.finish(&mut one.desk.server, RENDER_FINISH);
    let mut heard = Vec::new();
    for (x, y, entered) in [(20.0, 20.0, 0), (120.0, 60.0, 1)] {
        one.desk.server.pointer_to(x, y);
        for opcode in [MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH] {
            heard.extend(one.desk.wm.finish(&mut one.desk.server, opcode));
        }
        let enters = of(&heard, one.desk.seat, POINTER_ENTER).len();
        assert_eq!(enters, entered, "{x} {y}");
    }
}

#[test]
fn a_window_that_slides_is_drawn_only_on_its_own_screen() {
    let mut one = passes(SLIDE);
    one.goes_to(1);
    one.after(0, 1);
    one.desk.passes(50);
    let server = &one.desk.server;
    let spots = [(1, 0), (2, 200)].map(|(place, x)| Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 200,
            height: 100,
        },
    });
    let on = spots.map(|spot| server.shown_beside(spot).0.len());
    assert!(on[0] >= 2 && on[1] == 0, "{on:?}");
}

#[test]
fn a_switch_on_its_way_ends_where_the_windows_stand_when_the_window_manager_goes() {
    let mut one = passes(SLIDE);
    one.goes_to(1);
    one.after(0, 1);
    one.goes_to(0);
    one.after(50, 1);
    assert!(one.desk.server.moving());
    one.desk.wm.wire.send(one.desk.wm.manager, STOP, &[]);
    hears_all(&mut one.desk.server);
    let seen = one.after(0, 1);
    assert!(!one.desk.server.moving());
    assert_eq!(red(&seen), (10, 10, 40, 20));
}

#[test]
fn an_app_hears_from_the_screen_until_its_window_has_slid_away() {
    let mut one = passes(SLIDE);
    let spot = one.desk.server.windows().lit()[0];
    one.goes_to(1);
    one.after(0, 1);
    for (ms, answers) in [(10, true), (50, false)] {
        one.desk.passes(ms);
        assert_eq!(one.hears_from([spot]), [answers], "after {ms}");
    }
}

#[test]
fn an_app_hears_from_the_screen_its_window_slides_on_and_from_no_other() {
    let mut one = passes(SLIDE);
    let spots = [(1, 0), (2, 200)].map(|(place, x)| Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size {
            width: 200,
            height: 100,
        },
    });
    one.desk.server.screens(&spots);
    one.after(0, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.desk.places(10, 10);
    one.after(0, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.desk.places(185, 70);
    one.after(0, 1);
    assert_eq!(one.hears_from(spots), [false, true]);
    one.goes_to(1);
    one.after(0, 1);
    one.desk.passes(50);
    assert_eq!(one.hears_from(spots), [true, false]);
}

#[test]
fn a_menu_opened_while_its_workspace_is_still_clear_is_seen_and_its_app_hears_so() {
    let mut one = passes(FADES);
    let spot = one.desk.server.windows().lit()[0];
    one.goes_to(1);
    one.after(0, 2);
    one.after(200, 1);
    one.goes_to(0);
    one.desk.passes(0);
    let menu = one.desk.opens_a_menu(30, 10);
    let drawn = one.desk.server.windows().drawn();
    let popup = drawn
        .iter()
        .find(|one| matches!(one.part, bach_model::Part::Popup(_)));
    let at = popup.unwrap().at;
    let seen = one.after(0, 3);
    assert_eq!(seen.at((at.x + 5, at.y + 5, 1, 1)), GREEN);
    assert_eq!(holds(&seen, RED), None);
    assert_eq!(one.hears_on(menu, [spot]), [true]);
    assert_eq!(one.hears_from([spot]), [false]);
}

#[test]
fn an_app_hears_nothing_from_the_screen_once_its_window_has_faded_away() {
    let mut one = passes(FADES);
    let spot = one.desk.server.windows().lit()[0];
    one.goes_to(1);
    one.after(0, 2);
    one.after(25, 2);
    assert_eq!(one.hears_from([spot]), [true]);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    let space = one.desk.wm.wire.id();
    let manager = one.desk.wm.manager;
    let output = one.desk.output;
    let wire = &mut one.desk.wm.wire;
    wire.send(manager, GET_WORKSPACE, &words(&[space]));
    wire.send(space, SET_NUMBER, &words(&[3]));
    wire.send(space, SET_OUTPUT, &words(&[output]));
    wire.send(space, SET_STATE, &words(&[1]));
    one.shows(2);
    one.desk.passes(0);
    one.desk.passes(50);
    assert!(one.desk.server.moving());
    assert_eq!(one.hears_from([spot]), [false]);
}

#[test]
fn an_app_hears_from_the_screen_when_its_window_glides_into_sight_while_it_slides() {
    let mut one = passes(SLIDE);
    let spot = one.desk.server.windows().lit()[0];
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    let (manager, wire) = (one.desk.wm.manager, &mut one.desk.wm.wire);
    wire.send(manager, CURVE, &words(&[MOVE, 100, 0, 0, 1000, 1000]));
    one.shows(1);
    one.after(0, 1);
    one.after(200, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.shows_at(0, 80);
    one.after(0, 1);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    one.desk.places(10, 10);
    one.after(0, 1);
    let seen = one.after(50, 2);
    assert_eq!(holds(&seen, RED), Some((10, 0, 40, 15)));
    assert_eq!(one.hears_from([spot]), [true]);
}

#[test]
fn a_style_of_a_workspace_that_does_not_exist_ends_the_window_manager() {
    let mut desk = desk();
    let manager = desk.wm.manager;
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.wm.wire.send(manager, PASS_STYLE, &words(&[2]));
    hears_all(&mut desk.server);
    let _ = desk.server.flush();
    let (told, _) = desk.wm.wire.ended();
    assert_eq!(error(&told).map(|(code, _)| code), Some(INVALID_ANIMATION));
}

const KEEP_ON_OUTPUT: u32 = 25;
const HOLD_VIEW: u32 = 2;
const LET_GO: u32 = 3;

impl Passes {
    pub(super) fn opens_a_round(&mut self) {
        self.desk.wm.finish(&mut self.desk.server, MANAGE_DIRTY);
        self.desk.wm.finish(&mut self.desk.server, MANAGE_FINISH);
    }

    fn holds(&mut self, beside: u32, by: i32) {
        self.opens_a_round();
        let held = words(&[beside, by.cast_unsigned()]);
        self.desk.wm.wire.send(self.desk.output, HOLD_VIEW, &held);
        self.desk.places(10, 10);
    }
}

#[test]
fn the_workspaces_follow_the_hand_and_run_on_when_it_lets_go() {
    let mut one = passes(SLIDE);
    let spot = one.desk.server.windows().lit()[0];
    let manager = one.desk.wm.manager;
    one.opens_a_round();
    one.desk.wm.wire.send(manager, NOT, &words(&[PASS]));
    one.desk.places(10, 10);
    one.holds(one.spaces[1], 60);
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 80, 60, 20)));
    assert_eq!(holds(&seen, RED), None);
    let seen = one.after(300, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 80, 60, 20)));
    assert_eq!(one.desk.server.windows().drawn().len(), 1);
    assert_eq!(one.hears_from([spot]), [false]);
    one.holds(one.spaces[1], 15);
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, RED), Some((10, 0, 40, 15)));
    assert_eq!(holds(&seen, BLUE), None);
    one.holds(one.spaces[1], 60);
    one.opens_a_round();
    let let_go = words(&[500, 200, 0]);
    let output = one.desk.output;
    one.desk.wm.wire.send(output, LET_GO, &let_go);
    one.shows(1);
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 80, 60, 20)));
    let seen = one.after(40, 1);
    let (_, y, ..) = holds(&seen, BLUE).unwrap();
    assert!((41..80).contains(&y), "{y}");
    let seen = one.after(2000, 1);
    assert_eq!(holds(&seen, BLUE), Some((100, 40, 60, 40)));
    assert!(!one.desk.server.moving());
}

#[test]
fn a_window_kept_on_another_screen_takes_no_part_when_its_workspace_slides() {
    let mut one = passes(SLIDE);
    let both = [lit(1, "DP-1", 0), lit(2, "DP-2", WIDE)];
    let spots = both.clone().map(|lit| lit.spot());
    one.desk.server.screens(&spots);
    one.desk.server.outputs(&both);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    let heard = one.desk.wm.finish(&mut one.desk.server, RENDER_FINISH);
    let right = one.desk.wm.made(&heard, OUTPUT)[0];
    one.desk.wm.finish(&mut one.desk.server, MANAGE_FINISH);
    for window in one.windows {
        let kept = words(&[right]);
        one.desk.wm.wire.send(window, KEEP_ON_OUTPUT, &kept);
    }
    one.desk.places(10, 10);
    one.holds(one.spaces[1], 60);
    let seen = one.after(0, 0);
    assert_eq!((holds(&seen, RED), holds(&seen, BLUE)), (None, None));
    assert_eq!(one.hears_from(spots), [false, false]);
    assert_eq!(one.hears_on(one.desk.opened, spots), [false, false]);
    one.goes_to(1);
    one.after(0, 0);
    let seen = one.after(50, 0);
    assert_eq!((holds(&seen, RED), holds(&seen, BLUE)), (None, None));
    assert_eq!(one.hears_on(one.desk.opened, spots), [false, false]);
}

#[test]
fn a_view_let_go_with_a_spring_out_of_bounds_is_an_error() {
    for (ms, bounce, broken) in [
        (200, 0, false),
        (0, 0, true),
        (2001, 0, true),
        (200, 51, true),
    ] {
        let mut one = passes(SLIDE);
        one.opens_a_round();
        let output = one.desk.output;
        let wm = &mut one.desk.wm;
        wm.wire.send(output, LET_GO, &words(&[0, ms, bounce]));
        hears_all(&mut one.desk.server);
        let _ = one.desk.server.flush();
        let said = error(&one.desk.wm.wire.ended().0).map(|(code, _)| code);
        assert_eq!(said, broken.then_some(INVALID_ANIMATION), "{ms} {bounce}");
    }
}

#[test]
fn a_view_is_held_in_a_render_round_only() {
    let mut one = passes(SLIDE);
    one.desk.wm.finish(&mut one.desk.server, MANAGE_DIRTY);
    let output = one.desk.output;
    let wm = &mut one.desk.wm;
    wm.wire.send(output, HOLD_VIEW, &words(&[0, 5]));
    hears_all(&mut one.desk.server);
    let _ = one.desk.server.flush();
    assert!(error(&one.desk.wm.wire.ended().0).is_some());
}

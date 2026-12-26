use bach_model::WindowId;
use smithay::backend::renderer::pixman::PixmanRenderer;

use super::sliding::{Passes, SLIDE, passes};
use super::*;

pub(super) const SET_BACKDROP: u32 = 17;
pub(super) const HOLD_OVERVIEW: u32 = 6;
pub(super) const LET_GO_OF_OVERVIEW: u32 = 7;
const LET_GO_OF_CARDS: u32 = 8;
const SET_CARD: u32 = 6;
const REMOVE_CARD: u32 = 7;
const SET_DIMMING: u32 = 22;
const SET_TINTED_BACKDROP: u32 = 19;
const INVALID_WORKSPACE: u32 = 8;
const INVALID_BLUR: u32 = 15;
const GREY: u32 = 0xff40_4040;
const PALE: u32 = 0xffc0_c0c0;
pub(super) const BARE: u32 = 0xff17_1a1f;
pub(super) const OPENS: [i32; 4] = [1, 0, 200, 0];
pub(super) const CLOSES: [i32; 4] = [0, 0, 200, 0];
pub(super) const CARDS: [[i32; 3]; 2] = [[50, 25, 100], [150, 25, 50]];

type Side = (i32, i32, i32, i32);

pub(super) fn told<const N: usize>(numbers: [i32; N]) -> Vec<u8> {
    words(&numbers.map(i32::cast_unsigned))
}

impl Passes {
    pub(super) fn lays(&mut self, cards: [[i32; 3]; 2]) {
        for (space, card) in self.spaces.into_iter().zip(cards) {
            self.desk.wm.wire.send(space, SET_CARD, &told(card));
        }
    }

    pub(super) fn asks<const N: usize>(&mut self, request: u32, asked: [i32; N]) {
        let output = self.desk.output;
        self.desk.wm.wire.send(output, request, &told(asked));
    }

    pub(super) fn wishes(&mut self, wish: impl FnOnce(&mut Passes)) {
        self.wishes_at(10, wish);
    }

    fn wishes_at(&mut self, at: u32, wish: impl FnOnce(&mut Passes)) {
        self.opens_a_round();
        wish(self);
        let Desk {
            wm, server, node, ..
        } = &mut self.desk;
        wm.wire.send(*node, SET_POSITION, &words(&[at, at]));
        let mut heard = wm.finish(server, RENDER_FINISH);
        while wm.says(&heard, MANAGE_START) > 0 {
            wm.finish(server, MANAGE_FINISH);
            heard = wm.finish(server, RENDER_FINISH);
        }
        assert!(error(&wm.wire.take()).is_none());
    }

    pub(super) fn opens_wide(&mut self) {
        self.wishes(|one| {
            one.lays(CARDS);
            one.asks(LET_GO_OF_OVERVIEW, OPENS);
        });
        self.desk.passes(0);
        self.desk.passes(2000);
        assert!(!self.desk.server.moving());
    }

    pub(super) fn end_of(&mut self, wish: impl FnOnce(&mut Passes)) -> Option<u32> {
        self.opens_a_round();
        wish(self);
        hears_all(&mut self.desk.server);
        let _ = self.desk.server.flush();
        error(&self.desk.wm.wire.ended().0).map(|(code, _)| code)
    }
}

fn both(seen: &Onscreen) -> [Option<Side>; 2] {
    [RED, BLUE].map(|color| holds(seen, color))
}

#[test]
fn an_overview_shows_every_workspace_on_its_card_with_its_live_windows() {
    let mut one = passes(SLIDE);
    one.opens_wide();
    let seen = one.after(0, 2);
    assert_eq!(
        both(&seen),
        [Some((55, 30, 20, 10)), Some((175, 35, 15, 10))]
    );
    for (x, y, color) in [
        (49, 50, 0xff00_0000),
        (50, 25, BARE),
        (149, 74, BARE),
        (199, 49, BARE),
        (160, 50, 0xff00_0000),
    ] {
        assert_eq!(seen.at((x, y, 1, 1)), color, "{x} {y}");
    }
    assert_eq!(one.desk.server.windows().drawn().len(), 1);
    let desk = &mut one.desk;
    let picture = desk.studio.painted(40, 20, GREEN);
    desk.studio.gives(desk.win.surface, picture);
    desk.studio.settles(&mut desk.server);
    let seen = one.after(0, 2);
    assert_eq!(seen.at((60, 35, 1, 1)), GREEN);
}

#[test]
fn an_overview_zooms_out_of_the_active_workspace_and_back_into_it() {
    let mut one = passes(SLIDE);
    one.wishes(|one| {
        one.lays(CARDS);
        one.asks(LET_GO_OF_OVERVIEW, OPENS);
    });
    assert_eq!(both(&one.after(0, 1)), [Some((10, 10, 40, 20)), None]);
    one.desk.passes(80);
    assert!(one.desk.server.moving());
    let seen = one.after(0, 2);
    let (x, _, wide, _) = holds(&seen, RED).unwrap();
    assert!((11..55).contains(&x) && (21..40).contains(&wide), "{x}");
    one.after(2000, 2);
    assert!(!one.desk.server.moving());
    one.wishes(|one| one.asks(LET_GO_OF_OVERVIEW, CLOSES));
    one.after(0, 2);
    let seen = one.after(2000, 1);
    assert_eq!(both(&seen), [Some((10, 10, 40, 20)), None]);
    assert_eq!(seen.at((180, 40, 1, 1)), 0xff00_0000);
    assert!(!one.desk.server.moving());
}

#[test]
fn an_overview_follows_the_hand_and_runs_on_when_it_lets_go() {
    let mut one = passes(SLIDE);
    one.wishes(|one| {
        one.lays(CARDS);
        one.asks(HOLD_OVERVIEW, [500]);
    });
    let seen = one.after(0, 1);
    let held = holds(&seen, RED).unwrap();
    let (_, _, wide, high) = held;
    assert_eq!((wide, high), (28, 14));
    assert_eq!(holds(&one.after(500, 1), RED), Some(held));
    assert!(!one.desk.server.moving());
    one.wishes(|one| one.asks(HOLD_OVERVIEW, [5000]));
    assert_eq!(holds(&one.after(0, 2), RED), Some((55, 30, 20, 10)));
    one.wishes(|one| one.asks(HOLD_OVERVIEW, [500]));
    one.wishes(|one| one.asks(LET_GO_OF_OVERVIEW, CLOSES));
    assert_eq!(holds(&one.after(0, 1), RED), Some(held));
    let seen = one.after(2000, 1);
    assert_eq!(holds(&seen, RED), Some((10, 10, 40, 20)));
}

#[test]
fn cards_run_to_new_places_only_when_the_window_manager_lets_them_go() {
    let mut one = passes(SLIDE);
    one.opens_wide();
    one.wishes(|one| one.lays([[50, 45, 100], [150, 45, 50]]));
    assert_eq!(holds(&one.after(0, 2), RED), Some((55, 50, 20, 10)));
    one.wishes(|one| {
        one.lays(CARDS);
        one.asks(LET_GO_OF_CARDS, [0, 200, 0]);
    });
    assert_eq!(holds(&one.after(0, 2), RED), Some((55, 50, 20, 10)));
    let (_, y, ..) = holds(&one.after(80, 2), RED).unwrap();
    assert!((31..50).contains(&y), "{y}");
    assert_eq!(holds(&one.after(2000, 2), RED), Some((55, 30, 20, 10)));
}

#[test]
fn every_card_has_the_wallpaper_and_what_lies_between_is_blurred_and_dark() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    wallpaper(&mut desk.studio, &mut desk.server, [GREY, PALE]);
    one.desk.passes(0);
    one.opens_wide();
    let seen = one.after(0, 4);
    for (x, y, color) in [
        (52, 60, GREY),
        (99, 60, GREY),
        (100, 60, PALE),
        (149, 60, PALE),
        (170, 40, GREY),
        (195, 40, PALE),
        (20, 90, GREY),
        (180, 90, PALE),
    ] {
        assert_eq!(seen.at((x, y, 1, 1)), color, "{x} {y}");
    }
    let manager = one.desk.wm.manager;
    one.wishes(|one| {
        let backdrop = told([20, 50]);
        one.desk.wm.wire.send(manager, SET_BACKDROP, &backdrop);
    });
    let seen = one.after(0, 4);
    assert_eq!(seen.at((52, 60, 1, 1)), GREY);
    assert!(close_to(seen.at((2, 90, 1, 1)), [0x20; 3]));
    let [middle, ..] = channels(seen.at((100, 95, 1, 1)));
    assert!((0x30..0x50).contains(&middle), "{middle:x}");
    let covered = |one: &mut Passes, share, color| {
        one.wishes(|one| {
            let backdrop = told([20, share, color]);
            one.desk
                .wm
                .wire
                .send(manager, SET_TINTED_BACKDROP, &backdrop);
        });
        let seen = one.after(0, 4);
        assert_eq!(seen.at((52, 60, 1, 1)), GREY);
        seen.at((2, 90, 1, 1))
    };
    assert!(close_to(
        covered(&mut one, 75, 0xff_ff80),
        [0xcf, 0xcf, 0x70]
    ));
    assert!(close_to(covered(&mut one, 50, 0), [0x20; 3]));
}

#[test]
fn the_blur_of_a_window_shows_the_wallpaper_of_its_card() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    wallpaper(&mut desk.studio, &mut desk.server, [GREY, PALE]);
    one.desk.passes(0);
    one.wishes(|one| {
        for (request, asked) in [
            (SET_OPACITY, vec![1, 1]),
            (SET_WALLPAPER_BLUR, vec![4]),
            (SET_REAL_BLUR, vec![1]),
        ] {
            for window in one.windows {
                one.desk.wm.wire.send(window, request, &words(&asked));
            }
        }
    });
    one.opens_wide();
    let seen = one.after(0, 4);
    assert!(close_to(seen.at((60, 35, 1, 1)), [0x42, 0x40, 0x40]));
    assert!(close_to(seen.at((187, 40, 1, 1)), [0xc0, 0xc0, 0xc0]));
}

#[test]
fn the_looks_of_a_window_get_as_small_as_its_card_and_stay_on_it() {
    let mut one = passes(SLIDE);
    one.wishes(|one| {
        let wire = &mut one.desk.wm.wire;
        for window in one.windows {
            wire.send(window, SET_BORDER, &words(&[4, GREEN, GREEN]));
        }
    });
    one.opens_wide();
    let seen = one.after(0, 2);
    assert_eq!(both(&seen)[1], Some((175, 35, 15, 10)));
    for (x, y, color) in [
        (174, 40, GREEN),
        (173, 40, BARE),
        (180, 34, GREEN),
        (180, 33, BARE),
        (51, 35, GREEN),
    ] {
        assert_eq!(seen.at((x, y, 1, 1)), color, "{x} {y}");
    }
    one.opens_a_round();
    one.shows_at(0, 85);
    one.desk.passes(0);
    let seen = one.after(500, 2);
    assert_eq!(holds(&seen, RED), Some((55, 68, 20, 7)));
    assert_eq!(seen.at((60, 75, 1, 1)), 0xff00_0000);
}

#[test]
fn a_window_over_its_whole_screen_is_dimmed_only_on_its_card() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    let picture = desk.studio.painted(200, 100, GREEN);
    desk.studio.gives(desk.win.surface, picture);
    desk.studio.settles(&mut desk.server);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, CLEAR_FOCUS, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.wm.finish(&mut desk.server, RENDER_FINISH);
    let window = one.windows[0];
    one.wishes_at(0, |one| {
        one.desk.wm.wire.send(window, SET_DIMMING, &words(&[50]));
    });
    let seen = one.after(2000, 1);
    assert_eq!(seen.at((100, 50, 1, 1)), GREEN);
    one.wishes_at(0, |one| {
        one.lays(CARDS);
        one.asks(LET_GO_OF_OVERVIEW, OPENS);
    });
    one.desk.passes(0);
    let seen = one.after(2000, 2);
    let green = seen.at((75, 50, 1, 1)) >> 8 & 0xff;
    assert!((0x7e..=0x81).contains(&green), "{green:x}");
    one.wishes_at(0, |one| one.asks(LET_GO_OF_OVERVIEW, CLOSES));
    one.desk.passes(0);
    let seen = one.after(2000, 1);
    assert_eq!(seen.at((100, 50, 1, 1)), GREEN);
}

#[test]
fn an_overview_also_opens_without_the_graphics_card() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    wallpaper(&mut desk.studio, &mut desk.server, [GREY, PALE]);
    one.desk.server.moves(false);
    let manager = one.desk.wm.manager;
    one.wishes(|one| {
        one.lays(CARDS);
        one.asks(LET_GO_OF_OVERVIEW, OPENS);
        let backdrop = told([20, 50]);
        one.desk.wm.wire.send(manager, SET_BACKDROP, &backdrop);
    });
    one.desk.server.moves(false);
    assert!(!one.desk.server.moving());
    let mut cpu = PixmanRenderer::new().unwrap();
    let onto = Onto::upright(WIDE, HIGH);
    let server = &mut one.desk.server;
    let seen = onto_drawing::<_, smithay::reexports::pixman::Image<'static, 'static>>(
        &mut cpu, server, onto, 4,
    );
    assert_eq!(
        both(&seen),
        [Some((55, 30, 20, 10)), Some((175, 35, 15, 10))]
    );
    assert_eq!(seen.at((52, 60, 1, 1)), GREY);
    assert!(close_to(seen.at((180, 90, 1, 1)), [0x60; 3]));
    one.wishes(|one| one.asks(LET_GO_OF_OVERVIEW, CLOSES));
    let server = &mut one.desk.server;
    server.moves(false);
    let seen = onto_drawing::<_, smithay::reexports::pixman::Image<'static, 'static>>(
        &mut cpu, server, onto, 3,
    );
    assert_eq!(both(&seen), [Some((10, 10, 40, 20)), None]);
}

#[test]
fn only_a_screen_that_shows_a_card_wakes_the_apps_on_it() {
    let mut one = passes(SLIDE);
    let spot = one.desk.server.windows().lit()[0];
    let other = one.desk.opened;
    assert_eq!(one.hears_on(other, [spot]), [false]);
    one.opens_wide();
    assert_eq!(one.hears_on(other, [spot]), [true]);
    assert_eq!(one.hears_from([spot]), [true]);
    one.wishes(|one| one.lays([CARDS[0], [150, 200, 50]]));
    one.desk.passes(0);
    assert_eq!(one.hears_on(other, [spot]), [false]);
    one.wishes(|one| {
        one.lays(CARDS);
        let space = one.spaces[1];
        one.desk.wm.wire.send(space, REMOVE_CARD, &[]);
    });
    one.desk.passes(0);
    assert_eq!(one.hears_on(other, [spot]), [false]);
    assert_eq!(both(&one.after(0, 1)), [Some((55, 30, 20, 10)), None]);
}

#[test]
fn no_window_hears_the_pointer_or_the_keys_while_the_overview_is_open() {
    let mut one = passes(SLIDE);
    let window = |server: &Server| server.windows().typed_in();
    assert!(window(&one.desk.server).is_some());
    one.opens_wide();
    assert_eq!(window(&one.desk.server), None::<WindowId>);
    let mut heard = Vec::new();
    for (x, y) in [(20.0, 20.0), (60.0, 35.0)] {
        one.desk.server.pointer_to(x, y);
        for opcode in [MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH] {
            heard.extend(one.desk.wm.finish(&mut one.desk.server, opcode));
        }
    }
    assert_eq!(of(&heard, one.desk.seat, POINTER_ENTER).len(), 0);
    one.wishes(|one| {
        let space = one.spaces[0];
        one.desk.wm.wire.send(space, REMOVE_CARD, &[]);
    });
    assert!(window(&one.desk.server).is_some());
    assert_eq!(one.desk.server.windows().within_reach().len(), 1);
    one.wishes(|one| one.lays(CARDS));
    assert_eq!(window(&one.desk.server), None::<WindowId>);
    assert_eq!(one.desk.server.windows().within_reach().len(), 0);
}

type Asks<'a> = &'a dyn Fn(&mut Passes);

#[test]
fn a_wish_for_an_overview_out_of_its_bounds_ends_the_window_manager() {
    let backdrop = |one: &mut Passes, asked: [i32; 2]| {
        let manager = one.desk.wm.manager;
        one.desk.wm.wire.send(manager, SET_BACKDROP, &told(asked));
    };
    let tinted = |one: &mut Passes, asked: [i32; 3]| {
        let manager = one.desk.wm.manager;
        let wire = &mut one.desk.wm.wire;
        wire.send(manager, SET_TINTED_BACKDROP, &told(asked));
    };
    let ends: [(Asks<'_>, u32); 7] = [
        (
            &|one| one.asks(LET_GO_OF_OVERVIEW, [1, 0, 0, 0]),
            INVALID_ANIMATION,
        ),
        (
            &|one| one.asks(LET_GO_OF_CARDS, [0, 200, 51]),
            INVALID_ANIMATION,
        ),
        (&|one| one.lays([[0, 0, 0], [0, 0, 50]]), INVALID_WORKSPACE),
        (&|one| backdrop(one, [65, 0]), INVALID_BLUR),
        (&|one| backdrop(one, [0, 101]), INVALID_BLUR),
        (&|one| tinted(one, [65, 0, 7]), INVALID_BLUR),
        (&|one| tinted(one, [0, 101, 7]), INVALID_BLUR),
    ];
    for (index, (wish, code)) in ends.into_iter().enumerate() {
        let mut one = passes(SLIDE);
        assert_eq!(one.end_of(wish), Some(code), "{index}");
    }
    passes(SLIDE).wishes(|one| {
        backdrop(one, [64, 100]);
        one.lays([[-9000, -9000, 1], [9000, 9000, 1]]);
        one.asks(HOLD_OVERVIEW, [i32::MIN]);
        one.asks(LET_GO_OF_OVERVIEW, [7, i32::MAX, 2000, 50]);
    });
}

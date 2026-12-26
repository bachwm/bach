use crate::backend::gpu::Drawing;
use smithay::backend::renderer::gles::GlesTexture;

use super::super::asking::{SET_APPS_BLUR, asks, sets};
use super::super::blurring::{ADD, EDGE, SUBTRACT};
use super::super::drawing::onto_counted;
use super::super::drawn::{Drawn, Onto, Textures};
use super::super::sharp::part;
use super::*;

const WHITE: u32 = 0xffff_ffff;
const ARGB: u32 = 0;
const XRGB: u32 = 1;
const CLOSE: u32 = 4;
const DESTROY: u32 = 0;
const HALF_RED: u32 = 0x8080_0000;
const OLD: (u32, u32) = (40, 20);
const NEW: (u32, u32) = (80, 40);

struct Stage {
    desk: Desk,
    gpu: Drawing,
    kept: Textures<GlesTexture>,
    format: u32,
}

fn stage() -> Stage {
    stage_of(XRGB, OLD, RED)
}

fn stage_of(format: u32, size: (u32, u32), color: u32) -> Stage {
    let mut stage = Stage {
        desk: desk(),
        gpu: super::on_software(),
        kept: Textures::default(),
        format,
    };
    stage.draws(size, color);
    stage.after(0);
    stage
}

impl Stage {
    fn draws(&mut self, (width, height): (u32, u32), color: u32) {
        let studio = &mut self.desk.studio;
        let picture = studio.laid_out(width, height, width * 4, self.format, color);
        if self.format == XRGB {
            studio.stains_last([30, 0, 4, height], width, height, WHITE);
        }
        studio.gives(self.desk.win.surface, picture);
        studio.settles(&mut self.desk.server);
    }

    fn asks(&mut self, (width, height): (u32, u32)) {
        self.desk.wm.finish(&mut self.desk.server, MANAGE_DIRTY);
        self.desk.asks(width, height);
    }

    fn keeps(&mut self) {
        let renderer = self.gpu.renderer();
        self.desk.server.keeps_the_resized(renderer, &mut self.kept);
    }

    fn after(&mut self, ms: u64) -> Onscreen {
        self.desk.passes(ms);
        self.on(Onto::upright(WIDE, HIGH))
    }

    fn on(&mut self, onto: Onto) -> Onscreen {
        self.told(onto).0
    }

    fn told(&mut self, onto: Onto) -> (Onscreen, Drawn) {
        let server = &mut self.desk.server;
        onto_counted::<_, GlesTexture>(self.gpu.renderer(), server, onto, &mut self.kept)
    }

    fn drawn(&mut self) -> Drawn {
        self.told(Onto::upright(WIDE, HIGH)).1
    }

    fn resizes(&mut self, to: (u32, u32), color: u32) {
        self.asks(to);
        self.keeps();
        self.desk.acks();
        self.draws(to, color);
    }
}

#[track_caller]
fn looks(seen: &Onscreen, wide: i32, high: i32, color: u32) {
    assert_eq!(holds(seen, color), Some((10, 10, wide, high)));
    assert_eq!(holds(seen, WHITE), Some((40, 10, 4, high)));
}

#[test]
fn a_window_that_grows_shows_its_old_picture_and_then_the_new_one_at_its_own_size() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    looks(&stage.after(0), 40, 20, RED);
    looks(&stage.after(20), 40, 20, RED);
    stage.desk.places(10, 10);
    looks(&stage.after(0), 40, 20, RED);
    let mixed = stage.after(25);
    assert_eq!(holds(&mixed, WHITE), Some((40, 10, 4, 25)));
    assert_eq!(holds(&mixed, RED), None);
    let [red, _, blue] = channels(mixed.at((15, 15, 1, 1)));
    assert!(
        (100..156).contains(&red) && (100..156).contains(&blue),
        "{red} {blue}"
    );
    assert_eq!(mixed.at((56, 15, 1, 1)), BLUE);
    looks(&stage.after(25), 60, 30, BLUE);
    looks(&stage.after(50), 80, 40, BLUE);
}

#[test]
fn a_window_that_shrinks_shows_its_old_picture_where_the_new_one_does_not_reach() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    stage.desk.places(10, 10);
    stage.after(200);
    stage.resizes(OLD, RED);
    stage.desk.places(10, 10);
    looks(&stage.after(0), 80, 40, BLUE);
    let seen = stage.after(50);
    assert_eq!(holds(&seen, RED), Some((10, 10, 40, 20)));
    assert_eq!(holds(&seen, WHITE), Some((40, 10, 4, 30)));
    assert_eq!(holds(&seen, BLUE), Some((10, 10, 60, 30)));
    assert_eq!(seen.at((69, 12, 1, 1)), BLUE);
    assert_eq!(seen.at((12, 39, 1, 1)), BLUE);
    looks(&stage.after(50), 40, 20, RED);
}

#[test]
fn a_window_whose_old_picture_could_not_be_kept_is_cut_while_it_grows() {
    let mut stage = stage();
    stage.asks(NEW);
    stage.kept = Textures::default();
    stage.desk.acks();
    stage.draws(NEW, BLUE);
    looks(&stage.after(0), 40, 20, BLUE);
    stage.desk.places(10, 10);
    looks(&stage.after(50), 60, 30, BLUE);
    looks(&stage.after(50), 80, 40, BLUE);
}

#[test]
fn nothing_of_the_old_picture_is_kept_once_the_window_has_its_size() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    assert_eq!(stage.kept.kept_before(), 1);
    stage.desk.places(10, 10);
    stage.after(200);
    stage.after(0);
    assert_eq!(stage.kept.kept_before(), 0);
}

#[test]
fn a_window_is_never_empty_when_the_card_loses_its_old_picture() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    looks(&stage.after(0), 40, 20, RED);
    stage.kept = Textures::default();
    looks(&stage.after(0), 40, 20, BLUE);
    stage.desk.places(10, 10);
    looks(&stage.after(50), 60, 30, BLUE);
}

fn is_red(seen: &Onscreen, at: (i32, i32)) -> bool {
    seen.at((at.0, at.1, 1, 1)) == RED
}

#[test]
fn a_window_that_becomes_narrower_and_higher_has_no_hole_in_its_corner() {
    for (from, to, half) in [
        ((80, 20), (40, 40), (60, 30)),
        ((40, 40), (80, 20), (60, 30)),
    ] {
        let mut stage = stage_of(XRGB, from, RED);
        stage.resizes(to, RED);
        stage.desk.places(10, 10);
        stage.after(0);
        let seen = stage.after(50);
        let background = seen.at((5, 5, 1, 1));
        for (x, y) in (0..half.0).flat_map(|x| (0..half.1).map(move |y| (x + 10, y + 10))) {
            assert_ne!(seen.at((x, y, 1, 1)), background, "{x} {y}");
        }
        assert!(is_red(&seen, (69, 39)) && !is_red(&seen, (70, 39)));
        let again = stage.after(50);
        assert_eq!(again.at((9 + to.0 as i32, 9 + to.1 as i32, 1, 1)), RED);
    }
}

#[test]
fn a_window_one_sees_through_keeps_its_brightness_while_its_picture_changes() {
    for (from, to) in [(OLD, NEW), (NEW, OLD)] {
        let mut stage = stage_of(ARGB, from, HALF_RED);
        let still = stage.after(0).at((15, 15, 1, 1));
        stage.resizes(to, HALF_RED);
        assert_eq!(stage.after(0).at((15, 15, 1, 1)), still);
        stage.desk.places(10, 10);
        for step in 0..22 {
            let seen = stage.after(5);
            assert_eq!(seen.at((15, 15, 1, 1)), still, "{step}");
            assert_eq!(
                holds(&seen, still).map(|area| (area.0, area.1)),
                Some((10, 10))
            );
        }
    }
}

#[test]
fn a_window_resized_again_on_its_way_shows_what_it_showed_until_the_next_round() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    stage.resizes(OLD, RED);
    stage.desk.places(10, 10);
    stage.after(0);
    let seen = stage.after(50);
    assert!(is_red(&seen, (12, 12)));
    assert_eq!(seen.at((60, 12, 1, 1)), BLUE);
    stage.resizes((50, 20), GREEN);
    let seen = stage.after(0);
    assert!(is_red(&seen, (12, 12)));
    assert_eq!(seen.at((60, 12, 1, 1)), BLUE);
    assert_eq!(seen.at((12, 37, 1, 1)), BLUE);
    stage.desk.places(10, 10);
    assert!(is_red(&stage.after(0), (12, 12)));
    let [red, green, _] = channels(stage.after(25).at((12, 12, 1, 1)));
    assert!((100..156).contains(&red) && (100..156).contains(&green));
    assert_eq!(stage.after(25).at((12, 12, 1, 1)), GREEN);
    let end = stage.after(50);
    assert_eq!(holds(&end, BLUE), None);
    assert_eq!(holds(&end, GREEN), Some((10, 10, 50, 20)));
}

#[test]
fn a_window_resized_again_in_the_middle_of_its_fade_does_not_flash() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    stage.desk.places(10, 10);
    stage.after(0);
    let mixed = stage.after(25).at((12, 12, 1, 1));
    assert!(close_to(mixed, [0x80, 0, 0x80]));
    stage.resizes(OLD, GREEN);
    let [red, _, blue] = channels(mixed);
    assert!(close_to(stage.after(0).at((12, 12, 1, 1)), [red, 0, blue]));
    stage.desk.places(10, 10);
    assert!(close_to(stage.after(0).at((12, 12, 1, 1)), [red, 0, blue]));
    assert_eq!(stage.after(100).at((12, 12, 1, 1)), GREEN);
}

#[test]
fn the_room_of_an_old_picture_is_counted_once_and_as_long_as_a_closing_window_shows_it() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    let manager = stage.desk.wm.manager;
    let line = words(&[CLOSE, 100, 0, 0, 1000, 1000]);
    stage.resizes(OLD, RED);
    stage.desk.wm.wire.send(manager, CURVE, &line);
    stage.desk.places(10, 10);
    stage.after(0);
    stage.after(25);
    assert_eq!(stage.kept.room(), 80 * 40);
    let win = stage.desk.win;
    for id in [win.surface + 2, win.surface + 1, win.surface] {
        stage.desk.studio.desk.wire.send(id, DESTROY, &[]);
    }
    stage.desk.studio.settles(&mut stage.desk.server);
    stage.after(0);
    assert!(holds(&stage.after(10), BLUE).is_none());
    assert_eq!(stage.kept.kept_before(), 0);
    assert_eq!(stage.kept.left(), 1);
    assert_eq!(stage.kept.room(), 80 * 40);
    stage.after(200);
    stage.after(0);
    assert_eq!(stage.kept.room(), 0);
}

#[test]
fn a_resized_window_hides_the_blur_behind_it_unless_a_part_of_it_can_be_seen_through() {
    for (first, last, seen_through) in [(XRGB, XRGB, false), (ARGB, XRGB, true)] {
        let mut stage = stage_of(first, NEW, BLUE);
        let desk = &mut stage.desk;
        wallpaper(&mut desk.studio, &mut desk.server, [GREEN, GREEN]);
        desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        for (request, asked) in [(SET_WALLPAPER_BLUR, 8), (SET_REAL_BLUR, 1)] {
            desk.wm.wire.send(desk.window, request, &words(&[asked]));
        }
        desk.places(10, 10);
        stage.after(500);
        stage.kept = Textures::default();
        stage.after(0);
        assert_eq!(stage.kept.blurs().len(), usize::from(seen_through));
        stage.format = last;
        stage.resizes(OLD, RED);
        stage.desk.places(10, 10);
        for step in 0..9 {
            stage.desk.passes(10);
            assert_eq!(stage.drawn().blurs, seen_through, "{step}");
        }
    }
}

#[test]
fn an_old_picture_keeps_the_rows_an_app_drew_closer_than_its_columns() {
    let mut stage = stage();
    let desk = &mut stage.desk;
    let own = view(&mut desk.studio.desk, &mut desk.server, desk.win.surface);
    sized(&mut desk.studio.desk, own, 40, 20);
    let studio = &mut desk.studio;
    let picture = studio.laid_out(40, 40, 160, XRGB, RED);
    for row in 0..20 {
        studio.stains_last([0, row * 2, 40, 1], 40, 40, BLUE);
    }
    studio.gives(desk.win.surface, picture);
    studio.settles(&mut desk.server);
    let twice = Onto {
        scale: 2.0,
        ..Onto::upright(2 * WIDE, 2 * HIGH)
    };
    let rows = |seen: &Onscreen| {
        let row = |y: i32| seen.at((40, 20 + y, 1, 1));
        (0..40).map(row).collect::<Vec<u32>>()
    };
    let before = rows(&stage.on(twice));
    assert_eq!((before[0], before[1]), (BLUE, RED));
    stage.asks(NEW);
    stage.keeps();
    let desk = &mut stage.desk;
    sized(&mut desk.studio.desk, own, NEW.0 as i32, NEW.1 as i32);
    stage.desk.acks();
    stage.draws(NEW, GREEN);
    assert_eq!(rows(&stage.on(twice)), before);
}

fn opened_with_a_pop() -> Stage {
    let mut stage = stage();
    let desk = &mut stage.desk;
    desk.window = desk.opens([1, 50], RED);
    desk.win = Win {
        surface: desk.opened,
        xdg: desk.opened + 1,
    };
    stage.draws((60, 40), RED);
    stage.after(0);
    stage
}

#[test]
fn the_first_resize_of_a_window_that_grew_open_squeezes_nothing() {
    let mut stage = opened_with_a_pop();
    stage.after(200);
    stage.resizes((90, 50), BLUE);
    let seen = stage.after(0);
    let line = |seen: &Onscreen| [129, 130, 133, 134].map(|x| seen.at((x, 60, 1, 1)));
    assert_eq!(line(&seen), [RED, WHITE, WHITE, RED]);
    assert_eq!(holds(&seen, BLUE), None);
    stage.desk.places(10, 10);
    stage.after(0);
    let seen = stage.after(50);
    assert_eq!(line(&seen), [BLUE, WHITE, WHITE, BLUE]);
    assert_eq!(seen.at((174, 50, 1, 1)), BLUE);
}

#[test]
fn a_window_resized_while_it_grows_open_is_scaled_as_it_was() {
    let mut stage = opened_with_a_pop();
    stage.resizes((90, 50), BLUE);
    let seen = stage.after(50);
    assert!(close_to(seen.at((112, 60, 1, 1)), [0x80, 0, 0]));
    assert!(close_to(seen.at((131, 60, 1, 1)), [0x80, 0x80, 0x80]));
    assert!(close_to(seen.at((135, 60, 1, 1)), [0x80, 0, 0]));
}

#[test]
fn what_lies_behind_a_resized_window_is_blurred_in_each_frame_while_it_is_seen() {
    let mut stage = stage_of(ARGB, NEW, HALF_RED);
    let desk = &mut stage.desk;
    desk.window = desk.opens([1, 100], HALF_RED);
    desk.win = Win {
        surface: desk.opened,
        xdg: desk.opened + 1,
    };
    desk.node = desk.opened_node;
    wallpaper(&mut desk.studio, &mut desk.server, [GREEN, GREEN]);
    stage.draws(NEW, HALF_RED);
    stage.after(500);
    let desk = &mut stage.desk;
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    for (request, asked) in [(SET_WALLPAPER_BLUR, 8), (SET_REAL_BLUR, 1)] {
        desk.wm.wire.send(desk.window, request, &words(&[asked]));
    }
    desk.places(10, 10);
    stage.after(500);
    stage.desk.passes(0);
    assert!(stage.drawn().real_blurs);
    stage.resizes(OLD, HALF_RED);
    stage.desk.places(10, 10);
    for step in 0..12 {
        stage.desk.passes(10);
        assert!(stage.drawn().real_blurs, "{step}");
    }
}

#[test]
fn a_window_that_names_less_of_its_picture_is_never_drawn_twice_in_one_spot() {
    let mut stage = stage_of(ARGB, NEW, HALF_RED);
    let still = stage.after(0).at((15, 15, 1, 1));
    stage.asks(OLD);
    stage.keeps();
    stage.desk.takes_the_size_first(OLD.0, OLD.1);
    stage.desk.places(10, 10);
    for step in 0..11 {
        let seen = stage.after(10);
        let background = seen.at((5, 5, 1, 1));
        for at in [(15, 15), (48, 12), (52, 15), (15, 32), (55, 32), (60, 20)] {
            let shown = seen.at((at.0, at.1, 1, 1));
            assert!(shown == still || shown == background, "{step} {at:?}");
        }
    }
}

#[test]
fn a_window_moved_while_it_grows_open_does_not_jump_inside() {
    let mut stage = opened_with_a_pop();
    stage.desk.node = stage.desk.opened_node;
    stage.after(50);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_DIRTY);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_FINISH);
    let before = stage.after(0);
    stage.desk.places(120, 40);
    let after = stage.after(0);
    for x in 100..WIDE {
        for y in 40..HIGH {
            assert_eq!(before.at((x, y, 1, 1)), after.at((x, y, 1, 1)), "{x} {y}");
        }
    }
}

#[test]
fn a_window_dragged_to_another_size_costs_no_copies() {
    let mut stage = stage();
    let desk = &mut stage.desk;
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    stage.after(0);
    stage.resizes(NEW, BLUE);
    assert_eq!(stage.desk.server.motions.outgrown().count(), 0);
    assert_eq!(stage.kept.kept_before(), 0);
    stage.desk.places(10, 10);
    let seen = stage.after(0);
    assert_eq!(holds(&seen, BLUE), Some((10, 10, 80, 40)));
    let desk = &mut stage.desk;
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, OP_END, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    stage.after(0);
    stage.resizes(OLD, RED);
    assert_eq!(stage.kept.kept_before(), 1);
    looks(&stage.after(0), 80, 40, BLUE);
}

#[test]
fn a_window_that_names_less_of_its_picture_does_not_flash_when_it_is_asked_again() {
    let mut stage = stage_of(ARGB, NEW, HALF_RED);
    stage.asks(OLD);
    stage.keeps();
    stage.desk.takes_the_size_first(OLD.0, OLD.1);
    stage.desk.places(10, 10);
    stage.after(0);
    let before = stage.after(50);
    stage.asks((30, 20));
    stage.keeps();
    stage.desk.takes_the_size_first(30, 20);
    let after = stage.after(0);
    assert_eq!(stage.kept.kept_before(), 1);
    for (x, y) in (0..WIDE).flat_map(|x| (0..HIGH).map(move |y| (x, y))) {
        let at = (x, y, 1, 1);
        assert_eq!(before.at(at), after.at(at), "{x} {y}");
    }
}

#[test]
fn a_window_whose_first_old_picture_had_no_room_still_fills_its_frame_when_asked_again() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    stage.kept = Textures::with_room_for_copies(1000);
    stage.after(0);
    stage.resizes(OLD, RED);
    assert_eq!(stage.kept.kept_before(), 0);
    stage.desk.places(10, 10);
    stage.after(0);
    assert_eq!(holds(&stage.after(50), RED), Some((10, 10, 60, 30)));
    stage.resizes((100, 50), GREEN);
    assert_eq!(stage.kept.kept_before(), 1);
    assert_eq!(holds(&stage.after(0), RED), Some((10, 10, 60, 30)));
}

#[test]
fn an_old_picture_shows_nothing_from_outside_the_part_that_the_app_named() {
    for (across, down) in [(1_u16, 2_u16), (2, 1)] {
        let mut stage = stage();
        let desk = &mut stage.desk;
        let (wide, high) = (40 * across, 20 * down);
        let studio = &mut desk.studio;
        let own = view(&mut studio.desk, &mut desk.server, desk.win.surface);
        part(&mut studio.desk, own, [2.0, 2.0, wide.into(), high.into()]);
        sized(&mut studio.desk, own, 40, 20);
        let (row, rows) = (u32::from(wide) + 4, u32::from(high) + 4);
        let picture = studio.laid_out(row, rows, row * 4, XRGB, RED);
        studio.stains_last([2, 2, u32::from(wide), u32::from(high)], row, rows, BLUE);
        studio.gives(desk.win.surface, picture);
        studio.settles(&mut desk.server);
        let is_blue = |seen: &Onscreen| {
            for (x, y) in (10..50).flat_map(|x| (10..30).map(move |y| (x, y))) {
                assert_eq!(seen.at((x, y, 1, 1)), BLUE, "{across} {down}: {x} {y}");
            }
        };
        is_blue(&stage.after(0));
        stage.asks(NEW);
        stage.keeps();
        assert_eq!(stage.kept.kept_before(), 1);
        stage.desk.acks();
        let desk = &mut stage.desk;
        sized(&mut desk.studio.desk, own, NEW.0 as i32, NEW.1 as i32);
        desk.studio.desk.wire.send(desk.win.surface, 6, &[]);
        desk.studio.settles(&mut desk.server);
        is_blue(&stage.after(0));
    }
}

#[test]
fn a_window_that_drew_something_new_since_its_round_shows_that_when_asked_again() {
    let mut stage = stage();
    stage.kept = Textures::with_room_for_copies(1000);
    stage.after(0);
    stage.asks(NEW);
    stage.keeps();
    let desk = &mut stage.desk;
    desk.server.wm.clock += 200;
    desk.server.tick();
    desk.wm.heard(&mut desk.server);
    desk.studio.serials(&mut desk.server, desk.win.xdg);
    desk.places(10, 10);
    stage.after(0);
    stage.draws(OLD, BLUE);
    looks(&stage.after(0), 40, 20, BLUE);
    stage.resizes((60, 30), GREEN);
    looks(&stage.after(0), 40, 20, BLUE);
}

#[test]
fn a_window_asked_again_in_its_fade_does_not_flash_when_its_app_answers_after_the_motion() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    stage.desk.places(10, 10);
    stage.after(0);
    let mixed = stage.after(25).at((12, 12, 1, 1));
    stage.asks(OLD);
    stage.keeps();
    for ms in [0, 80, 20] {
        assert!(
            close_to(stage.after(ms).at((12, 12, 1, 1)), [0x80, 0, 0x80]),
            "{ms}"
        );
    }
    stage.desk.acks();
    stage.draws(OLD, GREEN);
    assert_eq!(stage.after(0).at((12, 12, 1, 1)), mixed);
    stage.desk.places(10, 10);
    assert_eq!(stage.after(0).at((12, 12, 1, 1)), mixed);
    assert_eq!(stage.after(100).at((12, 12, 1, 1)), GREEN);
}

#[test]
fn an_old_picture_keeps_the_contrast_inside_a_narrow_part() {
    let mut stage = stage();
    let desk = &mut stage.desk;
    let studio = &mut desk.studio;
    let own = view(&mut studio.desk, &mut desk.server, desk.win.surface);
    part(&mut studio.desk, own, [2.0, 2.0, 2.0, 40.0]);
    sized(&mut studio.desk, own, 2, 20);
    let picture = studio.laid_out(6, 44, 24, XRGB, RED);
    studio.stains_last([2, 2, 1, 40], 6, 44, BLUE);
    studio.stains_last([3, 2, 1, 40], 6, 44, GREEN);
    studio.gives(desk.win.surface, picture);
    studio.settles(&mut desk.server);
    let line = |seen: &Onscreen| [10, 11].map(|x| channels(seen.at((x, 20, 1, 1))));
    let before = line(&stage.after(0));
    assert!(before[0][2] > 200 && before[1][1] > 200, "{before:?}");
    stage.asks(NEW);
    stage.keeps();
    assert_eq!(stage.kept.kept_before(), 1);
    stage.desk.acks();
    let desk = &mut stage.desk;
    sized(&mut desk.studio.desk, own, NEW.0 as i32, NEW.1 as i32);
    desk.studio.desk.wire.send(desk.win.surface, 6, &[]);
    desk.studio.settles(&mut desk.server);
    let after = line(&stage.after(0));
    for (one, other) in before.iter().flatten().zip(after.iter().flatten()) {
        assert!(one.abs_diff(*other) < 40, "{before:?} {after:?}");
    }
}

#[test]
fn a_window_asked_again_in_its_fade_shows_its_app_again_once_the_round_is_shown_in_vain() {
    let mut stage = stage();
    stage.resizes(NEW, BLUE);
    stage.desk.places(10, 10);
    stage.after(0);
    stage.after(25);
    stage.asks(OLD);
    stage.keeps();
    let purple = |seen: &Onscreen| close_to(seen.at((12, 12, 1, 1)), [0x80, 0, 0x80]);
    assert!(purple(&stage.after(100)));
    let desk = &mut stage.desk;
    desk.server.wm.clock += 100;
    desk.server.tick();
    desk.wm.heard(&mut desk.server);
    let serials = desk.studio.serials(&mut desk.server, desk.win.xdg);
    desk.places(10, 10);
    looks(&stage.after(0), 80, 40, BLUE);
    stage.draws(NEW, RED);
    looks(&stage.after(10), 80, 40, RED);
    stage.keeps();
    assert_eq!(stage.kept.kept_before(), 1);
    let xdg = stage.desk.win.xdg;
    stage.desk.studio.desk.wire.send(xdg, 4, &words(&serials));
    stage.draws(OLD, GREEN);
    looks(&stage.after(0), 80, 40, RED);
    assert_eq!(stage.after(50).at((60, 12, 1, 1)), RED);
    assert_eq!(stage.after(50).at((12, 12, 1, 1)), GREEN);
}

#[test]
fn an_app_that_goes_on_drawing_and_answers_late_fades_from_its_latest_picture() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    stage.asks(OLD);
    stage.keeps();
    let desk = &mut stage.desk;
    let xdg = desk.win.xdg;
    let serials = desk.studio.serials(&mut desk.server, xdg);
    desk.server.wm.clock += 200;
    desk.server.tick();
    desk.wm.heard(&mut desk.server);
    desk.places(10, 10);
    for color in [RED, BLUE, RED] {
        stage.draws(NEW, color);
        looks(&stage.after(10), 80, 40, color);
    }
    stage.desk.studio.desk.wire.send(xdg, 4, &words(&serials));
    stage.draws(OLD, GREEN);
    stage.keeps();
    looks(&stage.after(0), 80, 40, RED);
    assert_eq!(stage.kept.kept_before(), 1);
}

impl Stage {
    fn misses_a_round(&mut self, size: (u32, u32)) -> Vec<u32> {
        self.asks(size);
        self.keeps();
        let desk = &mut self.desk;
        let serials = desk.studio.serials(&mut desk.server, desk.win.xdg);
        desk.server.wm.clock += 200;
        desk.server.tick();
        desk.wm.heard(&mut desk.server);
        desk.places(10, 10);
        serials
    }

    fn answers_late(&mut self, serials: &[u32]) {
        let xdg = self.desk.win.xdg;
        self.desk.studio.desk.wire.send(xdg, 4, &words(serials));
        self.draws(OLD, GREEN);
        self.keeps();
    }
}

#[test]
fn an_app_that_pans_its_picture_and_answers_late_fades_from_what_it_showed() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    let desk = &mut stage.desk;
    let studio = &mut desk.studio;
    let own = view(&mut studio.desk, &mut desk.server, desk.win.surface);
    part(&mut studio.desk, own, [0.0, 0.0, 80.0, 40.0]);
    let picture = studio.laid_out(160, 40, 640, XRGB, RED);
    studio.stains_last([80, 0, 80, 40], 160, 40, BLUE);
    studio.gives(desk.win.surface, picture);
    studio.settles(&mut desk.server);
    assert_eq!(holds(&stage.after(0), RED), Some((10, 10, 80, 40)));
    let serials = stage.misses_a_round(OLD);
    stage.after(0);
    let desk = &mut stage.desk;
    part(&mut desk.studio.desk, own, [80.0, 0.0, 80.0, 40.0]);
    desk.studio.desk.wire.send(desk.win.surface, 6, &[]);
    desk.studio.settles(&mut desk.server);
    assert_eq!(holds(&stage.after(10), BLUE), Some((10, 10, 80, 40)));
    let studio = &mut stage.desk.studio;
    part(&mut studio.desk, own, [0.0, 0.0, 40.0, 20.0]);
    stage.answers_late(&serials);
    assert_eq!(holds(&stage.after(0), BLUE), Some((10, 10, 80, 40)));
}

#[test]
fn an_old_picture_that_is_stale_and_cannot_be_read_again_is_let_go() {
    let mut stage = stage_of(XRGB, NEW, BLUE);
    let serials = stage.misses_a_round(OLD);
    assert_eq!(stage.kept.kept_before(), 1);
    stage.draws(NEW, RED);
    looks(&stage.after(10), 80, 40, RED);
    stage.kept.come_from_the_card();
    stage.answers_late(&serials);
    assert_eq!(stage.kept.kept_before(), 0);
    let seen = stage.after(0);
    assert_eq!(holds(&seen, BLUE), None);
    assert_eq!(holds(&seen, GREEN), Some((10, 10, 80, 40)));
}

#[test]
fn a_window_looks_as_before_until_its_round_is_shown_whatever_its_app_draws() {
    let mut stage = stage();
    stage.asks(NEW);
    stage.keeps();
    let desk = &mut stage.desk;
    let xdg = desk.win.xdg;
    let serials = desk.studio.serials(&mut desk.server, xdg);
    looks(&stage.after(10), 40, 20, RED);
    stage.draws(OLD, BLUE);
    looks(&stage.after(10), 40, 20, RED);
    stage.desk.studio.desk.wire.send(xdg, 4, &words(&serials));
    stage.draws(NEW, GREEN);
    looks(&stage.after(10), 40, 20, RED);
    stage.desk.places(10, 10);
    looks(&stage.after(0), 40, 20, RED);
    looks(&stage.after(100), 80, 40, GREEN);
}

fn blurred(size: (u32, u32), asked: [u32; 4]) -> Stage {
    let mut stage = stage_of(ARGB, size, HALF_RED);
    let desk = &mut stage.desk;
    let surface = desk.win.surface;
    wallpaper(&mut desk.studio, &mut desk.server, [GREEN, BLUE]);
    if asked[2] > 0 {
        asks(&mut desk.studio, &mut desk.server, surface, &[(ADD, asked)]);
    }
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.server.can_blur(true);
    let manager = desk.wm.manager;
    desk.wm.wire.send(manager, SET_APPS_BLUR, &words(&[8]));
    stage
}

fn is_soft(seen: &Onscreen, x: i32, y: i32) -> bool {
    let [_, green, blue] = channels(seen.at((x, y, 1, 1)));
    green > 20 && blue > 20
}

#[test]
fn the_blur_that_an_app_asked_for_stays_with_its_old_picture() {
    let mut stage = blurred(NEW, [0, 0, 500, 500]);
    stage.desk.places(30, 10);
    let before = stage.after(500);
    let soft = |seen: &Onscreen, y: i32| is_soft(seen, EDGE - 1, y);
    assert!(soft(&before, 45) && !soft(&before, 55));
    stage.resizes((80, 20), HALF_RED);
    let held = stage.after(0);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let here = (x, y, 1, 1);
            assert_eq!(held.at(here), before.at(here), "{x} {y}");
        }
    }
    stage.desk.places(30, 10);
    let leaving = stage.after(25);
    assert!(soft(&leaving, 20) && soft(&leaving, 40) && !soft(&leaving, 55));
    let last = stage.after(500);
    assert!(soft(&last, 20) && !soft(&last, 40));
}

#[test]
fn the_blurred_parts_of_an_old_picture_do_not_grow_in_number_with_each_size() {
    let mut stage = blurred(NEW, [0, 0, 500, 500]);
    stage.desk.places(30, 10);
    stage.after(500);
    for step in 1..=8 {
        let to = (80 - step * 5, if step % 2 == 0 { 40 } else { 30 });
        stage.resizes(to, HALF_RED);
        assert_eq!(stage.kept.blurs_before(), 1, "{step}");
        stage.desk.places(30, 10);
        stage.after(25);
    }
}

#[test]
fn a_blurred_part_of_an_old_picture_does_not_spread_into_the_corner() {
    let mut stage = blurred((80, 20), [0, 0, 10, 10]);
    stage.desk.places(75, 10);
    stage.after(500);
    stage.resizes((40, 40), HALF_RED);
    stage.desk.places(75, 10);
    for step in 1..10 {
        let seen = stage.after(10);
        for y in 0..HIGH {
            assert!(!is_soft(&seen, EDGE - 1, y), "{step} {y}");
        }
    }
    let mut stage = blurred((80, 20), [60, 0, 20, 20]);
    stage.desk.places(35, 10);
    stage.after(500);
    stage.resizes((40, 40), HALF_RED);
    stage.desk.places(35, 10);
    let early = stage.after(10);
    assert!(is_soft(&early, EDGE - 1, 15) && is_soft(&early, EDGE - 1, 31));
}

#[test]
fn a_blur_of_the_window_manager_does_not_stay_with_an_old_picture() {
    let mut stage = blurred(NEW, [0; 4]);
    let desk = &mut stage.desk;
    let sets = words(&[8]);
    desk.wm.wire.send(desk.window, SET_WALLPAPER_BLUR, &sets);
    desk.places(30, 10);
    assert!(is_soft(&stage.after(500), EDGE - 1, 40));
    stage.resizes((80, 20), HALF_RED);
    let desk = &mut stage.desk;
    let clear = words(&[0]);
    desk.wm.wire.send(desk.window, SET_WALLPAPER_BLUR, &clear);
    desk.places(30, 10);
    let seen = stage.after(25);
    for y in 0..HIGH {
        assert!(!is_soft(&seen, EDGE - 1, y), "{y}");
    }
}

#[test]
fn the_blur_beside_a_window_one_sees_through_is_as_strong_as_behind_it() {
    let mut stage = blurred(NEW, [0, 0, 500, 500]);
    let desk = &mut stage.desk;
    let half = words(&[50, 50]);
    desk.wm.wire.send(desk.window, SET_OPACITY, &half);
    desk.places(30, 10);
    stage.after(500);
    stage.resizes((80, 20), HALF_RED);
    stage.desk.places(30, 10);
    let seen = stage.after(50);
    for x in [EDGE - 3, EDGE - 1, EDGE, EDGE + 2] {
        let [above, below] = [20, 35].map(|y| channels(seen.at((x, y, 1, 1))));
        for (above, below) in above.into_iter().zip(below) {
            assert!(above.abs_diff(below) < 8, "{x} {above} {below}");
        }
    }
}

#[test]
fn a_blur_that_reaches_into_the_corner_fills_all_of_it() {
    let mut stage = blurred((80, 20), [0, 0, 500, 500]);
    stage.desk.places(50, 10);
    stage.after(500);
    stage.resizes((40, 40), HALF_RED);
    stage.desk.places(50, 10);
    stage.after(25);
    stage.asks((60, 30));
    stage.keeps();
    let seen = stage.after(25);
    for y in 10..40 {
        assert!(is_soft(&seen, EDGE - 1, y), "{y}");
    }

    let mut stage = blurred((80, 21), [0, 0, 500, 500]);
    stage.desk.places(48, 10);
    stage.after(500);
    stage.resizes((40, 41), HALF_RED);
    stage.desk.places(48, 10);
    stage.desk.passes(50);
    assert!((38..=40).contains(&soft_rows(&stage.on(LARGER()))));

    let mut stage = blurred((140, 5), [0, 0, 500, 500]);
    stage.desk.places(59, 10);
    stage.after(500);
    stage.resizes((40, 85), HALF_RED);
    stage.desk.places(59, 10);
    stage.desk.passes(98);
    assert!((103..=105).contains(&soft_rows(&stage.on(LARGER()))));
}

const LARGER: fn() -> Onto = || Onto {
    scale: 1.25,
    ..Onto::upright(WIDE * 5 / 4, HIGH * 5 / 4)
};

fn soft_rows(seen: &Onscreen) -> usize {
    let edge = EDGE * 5 / 4 - 1;
    let red = |y: &i32| channels(seen.at((edge, *y, 1, 1)))[0] > 40;
    let rows: Vec<i32> = (0..HIGH * 5 / 4).filter(red).collect();
    for y in &rows {
        assert!(is_soft(seen, edge, *y), "{y}");
    }
    rows.len()
}

#[test]
fn a_blurred_part_of_an_old_picture_ends_at_the_same_pixel_as_before() {
    let mut stage = blurred(NEW, [0, 0, 41, 500]);
    let desk = &mut stage.desk;
    let own = view(&mut desk.studio.desk, &mut desk.server, desk.win.surface);
    sized(&mut desk.studio.desk, own, 80, 40);
    desk.places(60, 10);
    stage.draws((120, 60), HALF_RED);
    stage.desk.passes(500);
    let before = stage.on(LARGER());
    stage.asks((80, 20));
    stage.keeps();
    stage.desk.acks();
    let studio = &mut stage.desk.studio;
    sized(&mut studio.desk, own, 80, 20);
    stage.draws((120, 30), HALF_RED);
    let held = stage.on(LARGER());
    assert!(is_soft(&before, 124, 40));
    for y in 0..HIGH * 5 / 4 {
        for x in 0..WIDE * 5 / 4 {
            let here = (x, y, 1, 1);
            assert_eq!(held.at(here), before.at(here), "{x} {y}");
        }
    }
}

#[test]
fn what_an_app_asked_for_counts_again_when_the_window_manager_takes_its_blur_away() {
    for (left, soft) in [(70, true), (40, false)] {
        let mut stage = blurred(NEW, [0, 20, 40, 20]);
        let desk = &mut stage.desk;
        let sets = words(&[8]);
        desk.wm.wire.send(desk.window, SET_WALLPAPER_BLUR, &sets);
        desk.places(left, 10);
        assert!(is_soft(&stage.after(500), EDGE - 1, 40));
        stage.resizes((80, 20), HALF_RED);
        assert!(is_soft(&stage.after(0), EDGE - 1, 40));
        let desk = &mut stage.desk;
        let clear = words(&[0]);
        desk.wm.wire.send(desk.window, SET_WALLPAPER_BLUR, &clear);
        desk.places(left, 10);
        let seen = stage.after(25);
        assert_eq!(is_soft(&seen, EDGE - 1, 37), soft, "{left}");
        assert!(!is_soft(&seen, EDGE - 1, 20));
    }
}

#[test]
fn a_blurred_corner_stays_as_it_is_when_the_window_is_asked_again() {
    let mut stage = blurred((80, 20), [60, 0, 20, 20]);
    stage.desk.places(50, 10);
    stage.after(500);
    stage.resizes((40, 40), HALF_RED);
    stage.desk.places(50, 10);
    let before = stage.after(25);
    stage.asks((60, 30));
    stage.keeps();
    let held = stage.after(0);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let [now, was] = [&held, &before].map(|seen| channels(seen.at((x, y, 1, 1))));
            for (now, was) in now.into_iter().zip(was) {
                assert!(now.abs_diff(was) < 6, "{x} {y} {now} {was}");
            }
        }
    }
}

#[test]
fn a_blurred_part_beside_the_margin_of_its_app_ends_at_the_same_pixel_as_before() {
    let mut stage = blurred((82, 40), [1, 0, 40, 40]);
    let desk = &mut stage.desk;
    let names = |desk: &mut Desk, high: u32| {
        let named = words(&[1, 0, 80, high]);
        desk.studio.desk.wire.send(desk.win.xdg, 3, &named);
    };
    names(desk, 40);
    desk.places(60, 10);
    stage.draws((82, 40), HALF_RED);
    stage.desk.passes(500);
    let before = stage.on(LARGER());
    stage.asks((80, 20));
    stage.keeps();
    stage.desk.acks();
    names(&mut stage.desk, 20);
    stage.draws((82, 20), HALF_RED);
    let held = stage.on(LARGER());
    assert!(is_soft(&before, 125, 40));
    for y in 0..HIGH * 5 / 4 {
        for x in 75..175 {
            let here = (x, y, 1, 1);
            assert_eq!(held.at(here), before.at(here), "{x} {y}");
        }
    }
}

#[test]
fn a_surface_first_seen_in_an_old_picture_counts_as_shown_from_then_on() {
    let mut stage = stage();
    let surface = stage.desk.win.surface;
    let child = stage.desk.studio.child(surface, 65, 0, false);
    let picture = stage.desk.studio.painted(10, 10, GREEN);
    stage.desk.studio.gives(child, picture);
    stage.resizes(NEW, BLUE);
    stage.desk.places(10, 10);
    let shows = |stage: &mut Stage| {
        let shown = stage.drawn().shown;
        shown.iter().any(|one| one.protocol_id() == child)
    };
    stage.desk.passes(25);
    assert!(!shows(&mut stage));
    stage.asks((60, 30));
    stage.keeps();
    stage.desk.passes(10);
    assert!(!shows(&mut stage));
    stage.desk.passes(40);
    assert!(shows(&mut stage));
    let picture = stage.desk.studio.painted(10, 10, WHITE);
    stage.desk.studio.gives(child, picture);
    stage.draws(NEW, BLUE);
    assert!(!shows(&mut stage));
}

fn with_a_child(size: (u32, u32), at: (i32, i32)) -> (Stage, u32) {
    let mut stage = stage_of(XRGB, size, BLUE);
    let studio = &mut stage.desk.studio;
    let child = studio.child(stage.desk.win.surface, at.0, at.1, false);
    let picture = studio.painted(5, 5, GREEN);
    studio.gives(child, picture);
    (stage, child)
}

fn shows(stage: &mut Stage, child: u32) -> bool {
    let shown = stage.drawn().shown;
    shown.iter().any(|one| one.protocol_id() == child)
}

#[test]
fn a_surface_that_is_only_turned_does_not_count_as_shown_by_an_old_picture() {
    const TURNS: u32 = 7;
    let (mut stage, child) = with_a_child(NEW, (5, 5));
    stage.draws(NEW, BLUE);
    stage.after(0);
    stage.asks(OLD);
    stage.keeps();
    let desk = &mut stage.desk;
    let serials = desk.studio.serials(&mut desk.server, desk.win.xdg);
    stage.desk.passes(10);
    assert!(shows(&mut stage, child));
    let surface = stage.desk.win.surface;
    let wire = &mut stage.desk.studio.desk.wire;
    wire.send(child, TURNS, &words(&[2]));
    wire.send(child, 6, &[]);
    wire.send(surface, 6, &[]);
    stage.desk.studio.settles(&mut stage.desk.server);
    assert!(!shows(&mut stage, child));
    let xdg = stage.desk.win.xdg;
    let last = words(&serials[serials.len() - 1..]);
    stage.desk.studio.desk.wire.send(xdg, 4, &last);
    stage.draws(OLD, BLUE);
    stage.desk.places(10, 10);
    stage.desk.passes(500);
    assert!(shows(&mut stage, child));
}

#[test]
fn a_surface_does_not_count_as_shown_between_two_places_it_had() {
    let (mut stage, child) = with_a_child((80, 80), (65, 5));
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_DIRTY);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_FINISH);
    stage.desk.places(155, 80);
    stage.draws((80, 80), BLUE);
    stage.after(500);
    let moved = words(&[5, 35]);
    stage.desk.studio.desk.wire.send(child + 1, 1, &moved);
    stage.resizes((40, 40), RED);
    stage.desk.places(155, 80);
    stage.desk.passes(25);
    assert!(!shows(&mut stage, child));
    stage.asks((60, 60));
    stage.keeps();
    stage.desk.passes(5);
    assert!(!shows(&mut stage, child));
}

#[test]
fn a_surface_does_not_count_as_shown_by_the_picture_of_a_closing_window() {
    let (mut stage, child) = with_a_child(NEW, (5, 5));
    let manager = stage.desk.wm.manager;
    let line = words(&[CLOSE, 100, 0, 0, 1000, 1000]);
    stage.draws(NEW, BLUE);
    stage.after(0);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_DIRTY);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_FINISH);
    stage.desk.wm.wire.send(manager, CURVE, &line);
    stage.desk.places(10, 10);
    stage.asks(OLD);
    stage.keeps();
    stage.desk.passes(10);
    assert!(shows(&mut stage, child));
    let win = stage.desk.win;
    for id in [win.surface + 2, win.surface + 1] {
        stage.desk.studio.desk.wire.send(id, DESTROY, &[]);
    }
    stage.desk.studio.settles(&mut stage.desk.server);
    stage.desk.passes(10);
    assert!(!shows(&mut stage, child));
    assert_eq!(stage.kept.left(), 1);
}

#[test]
fn a_blurred_part_joined_from_two_sizes_keeps_both_its_ends() {
    let mut stage = blurred((82, 40), [1, 0, 60, 40]);
    let names = |desk: &mut Desk, named: [u32; 4]| {
        let wire = &mut desk.studio.desk.wire;
        wire.send(desk.win.xdg, 3, &words(&named));
    };
    names(&mut stage.desk, [1, 0, 80, 40]);
    stage.desk.places(100, 10);
    stage.draws((82, 40), HALF_RED);
    stage.desk.passes(500);
    stage.on(LARGER());
    stage.asks((40, 40));
    stage.keeps();
    stage.desk.acks();
    names(&mut stage.desk, [0, 0, 40, 40]);
    stage.draws((40, 40), HALF_RED);
    stage.desk.places(100, 10);
    stage.desk.passes(25);
    let before = stage.on(LARGER());
    stage.asks((60, 40));
    stage.keeps();
    let held = stage.on(LARGER());
    for y in 0..HIGH * 5 / 4 {
        for x in 0..WIDE * 5 / 4 {
            let [now, was] = [&held, &before].map(|seen| channels(seen.at((x, y, 1, 1))));
            for (now, was) in now.into_iter().zip(was) {
                assert!(now.abs_diff(was) < 6, "{x} {y} {now} {was}");
            }
        }
    }
}

#[test]
fn a_surface_that_lay_outside_an_old_picture_does_not_count_as_shown_by_it() {
    let mut stage = stage_of(XRGB, (40, 80), BLUE);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_DIRTY);
    stage.desk.wm.finish(&mut stage.desk.server, MANAGE_FINISH);
    stage.desk.places(155, 10);
    let win = stage.desk.win;
    let studio = &mut stage.desk.studio;
    let child = studio.child(win.surface, 50, 50, false);
    let picture = studio.painted(5, 5, GREEN);
    studio.gives(child, picture);
    let named = words(&[0, 0, 40, 80]);
    studio.desk.wire.send(win.xdg, 3, &named);
    stage.draws((40, 80), BLUE);
    stage.after(500);
    assert!(!shows(&mut stage, child));
    stage.asks((80, 40));
    stage.keeps();
    stage.desk.acks();
    let named = words(&[0, 0, 80, 40]);
    stage.desk.studio.desk.wire.send(win.xdg, 3, &named);
    stage.draws((80, 40), RED);
    stage.desk.places(10, 10);
    stage.desk.passes(50);
    assert!(!shows(&mut stage, child));
    stage.asks((60, 60));
    stage.keeps();
    stage.desk.passes(5);
    assert!(!shows(&mut stage, child));
}

#[test]
fn blurred_parts_whose_shared_edge_lies_on_two_rows_stay_apart() {
    let mut stage = blurred((80, 42), [0; 4]);
    let named = words(&[0, 1, 80, 40]);
    let win = stage.desk.win;
    let Desk { studio, server, .. } = &mut stage.desk;
    let effect = asks(studio, server, win.surface, &[(ADD, [0, 2, 80, 20])]);
    stage.desk.studio.desk.wire.send(win.xdg, 3, &named);
    stage.desk.places(50, 20);
    stage.draws((80, 42), HALF_RED);
    stage.desk.passes(500);
    stage.on(LARGER());
    stage.asks((40, 40));
    stage.keeps();
    let desk = &mut stage.desk;
    desk.acks();
    let named = words(&[0, 0, 40, 40]);
    desk.studio.desk.wire.send(win.xdg, 3, &named);
    let part = [(ADD, [0, 1, 40, 20])];
    sets(&mut desk.studio, effect, win.surface, &part);
    stage.draws((40, 40), HALF_RED);
    stage.desk.places(50, 20);
    stage.desk.passes(25);
    let before = stage.on(LARGER());
    stage.asks((70, 40));
    stage.keeps();
    let held = stage.on(LARGER());
    for y in 0..HIGH * 5 / 4 {
        for x in 0..WIDE * 5 / 4 {
            let [now, was] = [&held, &before].map(|seen| channels(seen.at((x, y, 1, 1))));
            for (now, was) in now.into_iter().zip(was) {
                assert!(now.abs_diff(was) < 6, "{x} {y} {now} {was}");
            }
        }
    }
}

#[test]
fn a_blurred_part_that_begins_where_an_old_picture_is_cut_begins_there_after_another_size() {
    stays_for_another_size(((81, 40), (42, 40), (70, 40)), [42, 0, 39, 40], (58, 10));
}

#[test]
fn a_blurred_part_beside_the_corner_of_the_screen_stays_where_it_is_for_another_size() {
    let mut stage = blurred((80, 40), [49, 0, 30, 40]);
    stage.desk.places(51, 10);
    let before = stage.after(500);
    stage.asks((60, 40));
    stage.keeps();
    let held = stage.after(0);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let here = (x, y, 1, 1);
            assert_eq!(held.at(here), before.at(here), "{x} {y}");
        }
    }
}

#[test]
fn as_many_blurred_parts_as_an_app_may_have_are_all_there_after_two_sizes() {
    let mut stage = blurred((80, 64), [0; 4]);
    let surface = stage.desk.win.surface;
    let bands = (0..32).map(|band| (ADD, [0, band * 2, 80, 1]));
    let gaps = (1..8).map(|gap| (SUBTRACT, [gap * 10, 0, 1, 64]));
    let parts: Vec<_> = bands.chain(gaps).collect();
    let Desk { studio, server, .. } = &mut stage.desk;
    asks(studio, server, surface, &parts);
    stage.desk.places(25, 10);
    stage.after(500);
    stage.resizes((78, 64), HALF_RED);
    assert_eq!(stage.kept.blurs_before(), 256);
    stage.desk.places(25, 10);
    stage.after(25);
    stage.resizes((76, 64), HALF_RED);
    assert_eq!(stage.kept.blurs_before(), 256);
}

fn stays_for_another_size(
    (from, to, then): ((u32, u32), (u32, u32), (u32, u32)),
    asked: [u32; 4],
    at: (u32, u32),
) {
    let mut stage = blurred(from, asked);
    stage.desk.places(at.0, at.1);
    stage.desk.passes(500);
    stage.on(LARGER());
    stage.resizes(to, HALF_RED);
    stage.desk.places(at.0, at.1);
    stage.desk.passes(25);
    let before = stage.on(LARGER());
    stage.asks(then);
    stage.keeps();
    let held = stage.on(LARGER());
    for y in 0..HIGH * 5 / 4 {
        for x in 0..WIDE * 5 / 4 {
            let [now, was] = [&held, &before].map(|seen| channels(seen.at((x, y, 1, 1))));
            for (now, was) in now.into_iter().zip(was) {
                assert!(now.abs_diff(was) < 6, "{x} {y} {now} {was}");
            }
        }
    }
}

#[test]
fn a_blurred_column_that_only_rounding_shows_stays_for_another_size() {
    stays_for_another_size(((82, 40), (41, 40), (70, 40)), [0, 0, 41, 40], (59, 10));
}

#[test]
fn a_blurred_row_that_only_rounding_shows_stays_for_another_size() {
    stays_for_another_size(((60, 82), (60, 41), (60, 70)), [0, 0, 60, 41], (70, 19));
}

#[test]
fn a_strip_that_only_rounding_shows_goes_first_when_there_are_too_many_blurred_parts() {
    let mut stage = blurred((82, 68), [0; 4]);
    let win = stage.desk.win;
    let Desk { studio, server, .. } = &mut stage.desk;
    let effect = asks(studio, server, win.surface, &[(ADD, [0, 0, 41, 1])]);
    stage.desk.places(59, 10);
    stage.after(500);
    stage.asks((41, 68));
    stage.keeps();
    let desk = &mut stage.desk;
    desk.acks();
    let bands = (2..34).map(|band| (ADD, [0, band * 2, 41, 1]));
    let gaps = (1..8).map(|gap| (SUBTRACT, [gap * 5, 0, 1, 68]));
    let parts: Vec<_> = bands.chain(gaps).collect();
    sets(&mut desk.studio, effect, win.surface, &parts);
    stage.draws((41, 68), HALF_RED);
    stage.desk.places(59, 10);
    stage.after(25);
    stage.asks((60, 68));
    stage.keeps();
    assert_eq!(stage.kept.blurs_before(), 256);
}

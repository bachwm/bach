use bach_model::{Opacity, Point, Turn};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::reexports::pixman::Image;

use super::drawing::{BLUE, GREEN, Onscreen, RED, YELLOW, on_software, onto_drawing};
use super::drawn::{Onto, Picture, Textures};
use super::managers::{PLACE_TOP, RENDER_FINISH, SET_POSITION};
use super::rounding::{HIGH, Stage, WIDE, channels, drawn_on, part_inside, red_window, stage};
use super::wire::{error, hears_all, words};
use crate::counter;

const STOP: u32 = 0;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const SET_OPACITY: u32 = 21;
const SET_DIMMING: u32 = 22;
const SET_WINDOW_GEOMETRY: u32 = 3;
const INVALID_OPACITY: u32 = 14;
const LEFT: i32 = 33;
const TOP: i32 = 29;
const HALF_RED: u32 = 0x8080_0000;

#[derive(Clone, Copy)]
struct Veil {
    radius: u32,
    border: u32,
    opacity: (u32, u32),
    dimming: u32,
}

const VEIL: Veil = Veil {
    radius: 8,
    border: 3,
    opacity: (100, 60),
    dimming: 25,
};

fn over_a_blue_window(lower: u32, upper: Option<(u32, [i32; 4])>) -> Stage {
    let mut stage = stage(|studio, server| {
        let win = studio.window(server);
        if let Some((color, [left, top, wide, high])) = upper {
            let inner = studio.child(win.surface, left, top, false);
            let part = studio.painted(wide.cast_unsigned(), high.cast_unsigned(), color);
            studio.gives(inner, part);
        }
        let whole = studio.painted(60, 40, lower);
        studio.gives(win.surface, whole);
        studio.shows(server, WIDE as u32, HIGH as u32, BLUE);
    });
    let node = stage.wm.node(stage.window);
    let at = words(&[LEFT.cast_unsigned(), TOP.cast_unsigned()]);
    stage.wm.wire.send(node, SET_POSITION, &at);
    stage.wm.wire.send(node, PLACE_TOP, &[]);
    stage
}

impl Stage {
    fn veiled(&mut self, veil: Veil) {
        let mut sends = |request, asked: &[u32]| {
            self.wm.wire.send(self.window, request, &words(asked));
        };
        sends(SET_BORDER, &[veil.border, GREEN, GREEN]);
        sends(SET_CORNERS, &[veil.radius]);
        sends(SET_OPACITY, &[veil.opacity.0, veil.opacity.1]);
        sends(SET_DIMMING, &[veil.dimming]);
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }

    fn drawn_by_the_gpu(&mut self, onto: Onto) -> Onscreen {
        let pictures = self.server.pictures(Point { x: 0, y: 0 });
        let counted = |picture: &&Picture| picture.counted_surface().is_some();
        let drawn = pictures.iter().filter(counted).count();
        drop(pictures);
        let mut gpu = on_software();
        assert_eq!(gpu.plain(), None);
        onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut self.server, onto, drawn)
    }

    fn typed_in(&mut self, typed_in: bool) {
        let id = typed_in.then_some(self.id);
        let _ = self.server.shell.windows.lay_keyboard(id);
        assert_eq!(self.server.windows().active(), id);
    }
}

fn premultiplied(color: u32) -> [f64; 4] {
    let [red, green, blue] = channels(color);
    let alpha = (color >> 24) as i32;
    [red, green, blue, alpha].map(|channel| f64::from(channel) / 255.0)
}

fn looks_veiled(
    seen: impl Fn(i32, i32) -> u32,
    scale: f64,
    veil: Veil,
    typed_in: bool,
    color: impl Fn(f64, f64) -> u32,
) {
    let (opacity, light) = if typed_in {
        (f64::from(veil.opacity.0) / 100.0, 1.0)
    } else {
        let light = 1.0 - f64::from(veil.dimming) / 100.0;
        (f64::from(veil.opacity.1) / 100.0, light)
    };
    let long = |units: i32| (f64::from(units) * scale).round();
    let window = [LEFT, TOP, 60, 40].map(long);
    let thick = (f64::from(veil.border) * scale).round();
    let radius = f64::from(veil.radius) * scale;
    let outer = if radius > 0.0 { radius + thick } else { 0.0 };
    let [left, top, wide, high] = window;
    let around = [
        left - thick,
        top - thick,
        wide + 2.0 * thick,
        high + 2.0 * thick,
    ];
    let mut inner = 0;
    for y in 0..long(HIGH) as i32 {
        for x in 0..long(WIDE) as i32 {
            let part = part_inside(window, radius, x, y);
            let rim = (part_inside(around, outer, x, y) - part).max(0.0);
            let at = |place: i32, from: f64| (f64::from(place) + 0.5 - from) / scale;
            let [red, green, blue, alpha] = premultiplied(color(at(x, left), at(y, top)));
            let shown = [red, green, blue].map(|channel| channel * light * opacity * part);
            let behind = 1.0 - rim - alpha * opacity * part;
            let wanted = [shown[0], shown[1] + rim, shown[2] + behind];
            let most = if part == 1.0 { 3.0 } else { 26.0 };
            for (told, wanted) in channels(seen(x, y)).into_iter().zip(wanted) {
                let off = f64::from(told) - wanted * 255.0;
                assert!(off.abs() < most, "{x} {y}: {told} is off by {off}");
            }
            inner += u32::from(part == 1.0);
        }
    }
    assert!(inner > 1000, "{inner}");
}

fn looks_right(stage: &mut Stage, veil: Veil, color: impl Fn(f64, f64) -> u32 + Copy) {
    stage.veiled(veil);
    for typed_in in [true, false] {
        stage.typed_in(typed_in);
        for scale in [1.0, 1.5] {
            let long = |units: i32| (f64::from(units) * scale).round() as i32;
            let seen = stage.drawn_by_the_gpu(Onto {
                scale,
                ..Onto::upright(long(WIDE), long(HIGH))
            });
            looks_veiled(|x, y| seen.at((x, y, 1, 1)), scale, veil, typed_in, color);
        }
    }
}

#[test]
fn a_window_lets_through_what_lies_behind_it_and_is_dimmed_while_you_type_elsewhere() {
    let veils = [
        VEIL,
        Veil { radius: 0, ..VEIL },
        Veil { border: 0, ..VEIL },
        Veil {
            radius: 0,
            border: 0,
            ..VEIL
        },
        Veil {
            opacity: (80, 100),
            ..VEIL
        },
        Veil { dimming: 0, ..VEIL },
        Veil {
            opacity: (100, 0),
            dimming: 100,
            ..VEIL
        },
    ];
    for veil in veils {
        for color in [RED, HALF_RED] {
            looks_right(&mut over_a_blue_window(color, None), veil, |_, _| color);
        }
    }
}

#[test]
fn a_see_through_window_does_not_show_what_its_own_parts_hide() {
    for radius in [0, 8] {
        for at in [[0, 0, 60, 40], [20, 10, 24, 16], [40, 0, 20, 20]] {
            let mut stage = over_a_blue_window(YELLOW, Some((RED, at)));
            looks_right(&mut stage, Veil { radius, ..VEIL }, |x, y| {
                let [left, top, wide, high] = at.map(f64::from);
                let inside = x > left && y > top && x < left + wide && y < top + high;
                if inside { RED } else { YELLOW }
            });
        }
    }
}

#[test]
fn a_part_that_stands_out_of_a_square_window_stays_whole() {
    let mut stage = over_a_blue_window(RED, Some((RED, [50, 10, 30, 10])));
    stage.veiled(Veil {
        radius: 0,
        border: 0,
        ..VEIL
    });
    stage.typed_in(false);
    let seen = stage.drawn_by_the_gpu(Onto::upright(WIDE, HIGH));
    let inside = seen.at((LEFT + 20, TOP + 15, 1, 1));
    assert_eq!(seen.at((LEFT + 75, TOP + 15, 1, 1)), inside);
    assert_ne!(inside, BLUE);
    assert_eq!(seen.at((LEFT + 85, TOP + 15, 1, 1)), BLUE);
}

#[test]
fn a_veil_looks_the_same_on_turned_and_flipped_screens() {
    let part = [40, 0, 20, 20];
    let mut stage = over_a_blue_window(YELLOW, Some((RED, part)));
    stage.veiled(VEIL);
    stage.typed_in(false);
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let (width, height) = match turn {
                Turn::Right | Turn::Left => (HIGH, WIDE),
                _ => (WIDE, HIGH),
            };
            let seen = stage.drawn_by_the_gpu(Onto {
                turn,
                flipped,
                ..Onto::upright(width, height)
            });
            let on_the_glass = |x: i32, y: i32| {
                let x = if flipped { WIDE - 1 - x } else { x };
                seen.at(counter::onto_the_screen((x, y, 1, 1), turn, width, height))
            };
            looks_veiled(on_the_glass, 1.0, VEIL, false, |x, y| {
                if x > 40.0 && y < 20.0 { RED } else { YELLOW }
            });
        }
    }
}

#[test]
fn a_see_through_window_of_several_parts_is_joined_once_and_drawn_without_room_too() {
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    for radius in [0, 8] {
        let mut stage = over_a_blue_window(YELLOW, Some((RED, [40, 0, 20, 20])));
        stage.veiled(Veil { radius, ..VEIL });
        let mut kept = Textures::default();
        stage.typed_in(true);
        drawn_on(&mut gpu, &mut stage, here, &mut kept);
        assert_eq!(kept.corners().len(), if radius > 0 { 4 } else { 0 });
        stage.typed_in(false);
        let mut kept = Textures::default();
        for _ in 0..2 {
            let told = drawn_on(&mut gpu, &mut stage, here, &mut kept);
            assert_eq!((told.pictures, told.refused), (3, None));
            assert_eq!(kept.corner_pixels(), 60 * 40);
        }
        let mut none = Textures::<GlesTexture>::without_corners();
        let told = drawn_on(&mut gpu, &mut stage, here, &mut none);
        assert_eq!((told.pictures, told.refused), (3, None));
        assert!(none.corners().is_empty());
    }
}

#[test]
fn the_cpu_and_a_window_over_its_whole_screen_draw_a_window_as_it_is() {
    let mut stage = over_a_blue_window(YELLOW, Some((RED, [40, 0, 20, 20])));
    stage.veiled(VEIL);
    stage.typed_in(false);
    let mut cpu = PixmanRenderer::new().unwrap();
    let upright = Onto::upright(WIDE, HIGH);
    let seen = onto_drawing::<_, Image<'static, 'static>>(&mut cpu, &mut stage.server, upright, 3);
    assert_eq!(seen.at((LEFT + 50, TOP + 5, 1, 1)), RED);
    assert_eq!(seen.at((LEFT + 5, TOP + 30, 1, 1)), YELLOW);
    let mut whole = red_window(WIDE as u32, HIGH as u32);
    whole.veiled(VEIL);
    whole.typed_in(false);
    let seen = whole.drawn_by_the_gpu(upright);
    assert_eq!(seen.at((50, 50, 1, 1)), RED);
}

#[test]
fn a_share_over_100_lets_the_window_manager_go_and_veils_end_with_it() {
    let mut stage = red_window(60, 40);
    stage.veiled(VEIL);
    let told = |stage: &Stage| {
        let windows = stage.server.windows();
        let looks = windows.looks(stage.id);
        (looks.opacity, looks.dimming)
    };
    let wanted = Opacity {
        focused: 100,
        other: 60,
    };
    assert_eq!(told(&stage), (wanted, 25));
    stage.wm.finish(&mut stage.server, STOP);
    hears_all(&mut stage.server);
    assert_eq!(told(&stage), (Opacity::default(), 0));
    for (request, asked) in [
        (SET_OPACITY, vec![101, 100]),
        (SET_OPACITY, vec![100, 101]),
        (SET_DIMMING, vec![101]),
    ] {
        let mut stage = red_window(60, 40);
        stage.wm.wire.send(stage.window, request, &words(&asked));
        hears_all(&mut stage.server);
        let _ = stage.server.flush();
        let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
        assert_eq!(told, Some(INVALID_OPACITY));
    }
}

#[test]
fn a_border_is_whole_where_a_see_through_app_draws_less_than_its_window() {
    let mut seen = Vec::new();
    for opacity in [100, 60] {
        let mut stage = stage(|studio, server| {
            let win = studio.window(server);
            let inner = studio.child(win.surface, 20, 10, false);
            let part = studio.painted(10, 10, YELLOW);
            studio.gives(inner, part);
            studio
                .desk
                .wire
                .send(win.xdg, SET_WINDOW_GEOMETRY, &words(&[1, 0, 61, 40]));
            let whole = studio.painted(62, 40, RED);
            studio.gives(win.surface, whole);
        });
        let node = stage.wm.node(stage.window);
        let at = words(&[LEFT.cast_unsigned(), TOP.cast_unsigned()]);
        stage.wm.wire.send(node, SET_POSITION, &at);
        stage.veiled(Veil {
            opacity: (opacity, opacity),
            dimming: 0,
            ..VEIL
        });
        seen.push(stage.drawn_by_the_gpu(Onto {
            scale: 1.5,
            ..Onto::upright(300, 150)
        }));
    }
    let mut looked = 0;
    for y in 40..110 {
        for x in 140..148 {
            let [_, whole, _] = channels(seen[0].at((x, y, 1, 1)));
            let [_, see_through, _] = channels(seen[1].at((x, y, 1, 1)));
            assert!(
                whole.abs_diff(see_through) < 3,
                "{x} {y}: {whole} {see_through}"
            );
            looked += u32::from(x == 141 && whole > 100);
        }
    }
    assert!(looked > 0);
}

#[test]
fn a_part_cut_away_with_the_corners_is_not_counted_as_drawn() {
    let mut gpu = on_software();
    for opacity in [100, 60] {
        let mut stage = stage(|studio, server| {
            let win = studio.window(server);
            for (left, top) in [(20, 10), (70, 0)] {
                let inner = studio.child(win.surface, left, top, false);
                let part = studio.painted(10, 10, BLUE);
                studio.gives(inner, part);
            }
            let whole = studio.painted(60, 40, RED);
            studio.gives(win.surface, whole);
        });
        stage.veiled(Veil {
            opacity: (opacity, opacity),
            ..VEIL
        });
        let mut kept = Textures::default();
        let onto = Onto::upright(WIDE, HIGH);
        let told = drawn_on(&mut gpu, &mut stage, onto, &mut kept);
        assert_eq!((told.pictures, told.refused), (2, None), "{opacity}");
    }
}

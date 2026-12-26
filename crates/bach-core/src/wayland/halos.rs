use bach_model::Turn;

use super::drawing::{BLUE, GREEN, Onscreen, RED, on_software, on_software_with, onto};
use super::drawn::{Onto, Textures};
use super::managers::{RENDER_FINISH, SET_POSITION};
use super::rounded::{Rounds, SMEAR, ready_with};
use super::rounding::{HIGH, Stage, WIDE, channels, drawn_on, part_inside, red_window, stage};
use super::wire::{error, hears_all, words};
use crate::counter;

const STOP: u32 = 0;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const SET_SHADOW: u32 = 19;
const SET_GLOW: u32 = 20;
const INVALID_HALO: u32 = 13;
const HALF_BLUE: u32 = 0x8000_00ff;
const HALF_GREEN: u32 = 0x8000_ff00;
const HALF: f64 = 128.0 / 255.0;

#[derive(Clone, Copy)]
struct Look {
    radius: u32,
    border: u32,
    rim: u32,
    size: u32,
    by: (i32, i32),
}

const LOOK: Look = Look {
    radius: 8,
    border: 3,
    rim: GREEN,
    size: 20,
    by: (6, -4),
};

impl Stage {
    fn wears(&mut self, look: Look) {
        self.wears_at(look, [33, 29]);
    }

    fn wears_at(&mut self, look: Look, at: [u32; 2]) {
        let node = self.wm.node(self.window);
        self.wm.wire.send(node, SET_POSITION, &words(&at));
        let border = words(&[look.border, look.rim, look.rim]);
        self.wm.wire.send(self.window, SET_BORDER, &border);
        self.wm
            .wire
            .send(self.window, SET_CORNERS, &words(&[look.radius]));
        let (x, y) = (look.by.0.cast_unsigned(), look.by.1.cast_unsigned());
        let shadow = words(&[look.size, HALF_BLUE, x, y]);
        self.wm.wire.send(self.window, SET_SHADOW, &shadow);
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }
}

fn grown([left, top, wide, high]: [f64; 4], by: f64) -> [f64; 4] {
    [left - by, top - by, wide + 2.0 * by, high + 2.0 * by]
}

fn beyond([left, top, wide, high]: [f64; 4], radius: f64, x: i32, y: i32) -> f64 {
    let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    let near = |at: f64, from: f64, long: f64| {
        at - at.clamp(from + radius, (from + long - radius).max(from + radius))
    };
    near(x, left, wide).hypot(near(y, top, high)) - radius
}

fn looks_soft(
    seen: impl Fn(i32, i32) -> u32,
    room: (i32, i32),
    window: [f64; 4],
    scale: f64,
    look: Look,
) {
    let thick = (f64::from(look.border) * scale).round();
    let inner = f64::from(look.radius) * scale;
    let outer = if inner > 0.0 { inner + thick } else { 0.0 };
    let around = grown(window, thick);
    let mut cast = around;
    cast[0] += (f64::from(look.by.0) * scale).round();
    cast[1] += (f64::from(look.by.1) * scale).round();
    let (mut strong, mut weak) = (0, 0);
    for y in 0..room.1 {
        for x in 0..room.0 {
            let far = beyond(cast, outer, x, y) / (f64::from(look.size) * scale);
            let near = (1.0 - far).clamp(0.0, 1.0);
            let wanted = HALF * near * near * (1.0 - part_inside(around, outer, x, y));
            let [_, _, blue] = channels(seen(x, y));
            let off = f64::from(blue) - wanted * 255.0;
            assert!(off.abs() < 16.0, "{x} {y}: {blue} is off by {off}");
            strong += u32::from(wanted > 0.4);
            weak += u32::from(wanted > 0.02 && wanted < 0.1);
        }
    }
    assert!(strong > 50 && weak > 50, "{strong} {weak}");
}

#[test]
fn a_glow_hides_the_shadow_behind_it_also_where_a_see_through_border_ends() {
    let mut stage = red_window(60, 40);
    let still = Look {
        by: (0, 0),
        rim: HALF_GREEN,
        ..LOOK
    };
    stage
        .wm
        .wire
        .send(stage.window, SET_GLOW, &words(&[20, RED]));
    stage.wears(still);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    let around = grown(stage.area(1.0), 3.0);
    let mut shared = 0;
    for y in 0..HIGH {
        for x in 0..WIDE {
            let far = beyond(around, 11.0, x, y) / 20.0;
            let near = (1.0 - far).clamp(0.0, 1.0).powi(2);
            let open = 1.0 - part_inside(around, 11.0, x, y);
            let wanted = HALF * near * (1.0 - near) * open;
            let [_, _, blue] = channels(seen.at((x, y, 1, 1)));
            let off = f64::from(blue) - wanted * 255.0;
            assert!(off.abs() < 8.0, "{x} {y}: {blue} is off by {off}");
            shared += u32::from(open > 0.2 && open < 0.8);
        }
    }
    assert!(shared >= 8, "{shared}");
}

#[test]
fn a_shadow_keeps_its_distance_while_its_window_moves_on_a_scaled_screen() {
    let look = Look {
        radius: 0,
        border: 0,
        size: 1,
        by: (1, 1),
        ..LOOK
    };
    let mut seen = Vec::new();
    for at in [[33, 29], [34, 30]] {
        let mut stage = red_window(60, 40);
        stage.wears_at(look, at);
        let shown = stage.by_the_gpu(Onto {
            scale: 1.5,
            ..Onto::upright(300, 150)
        });
        let [x, y, wide, high] = stage.area(1.5).map(|length| length as i32);
        let right = |by: i32| channels(shown.at((x + wide + by, y + 30, 1, 1)))[2];
        let below = |by: i32| channels(shown.at((x + 30, y + high + by, 1, 1)))[2];
        seen.push([
            right(0),
            right(1),
            right(2),
            right(3),
            below(0),
            below(1),
            below(2),
        ]);
    }
    assert_eq!(seen[0], seen[1]);
    assert!(seen[0][0] > 100 && seen[0][3] == 0, "{seen:?}");
}

#[test]
fn a_fade_shorter_than_a_pixel_stays_short_on_a_mirror_at_half_the_scale() {
    for request in [SET_SHADOW, SET_GLOW] {
        for (size, seen_outside) in [(1, false), (4, true)] {
            let mut stage = red_window(60, 40);
            let mut asked = vec![size, BLUE];
            if request == SET_SHADOW {
                asked.extend([0, 0]);
            }
            let node = stage.wm.node(stage.window);
            stage.wm.wire.send(node, SET_POSITION, &words(&[40, 30]));
            stage.wm.wire.send(stage.window, request, &words(&asked));
            stage.wm.finish(&mut stage.server, RENDER_FINISH);
            let seen = stage.by_the_gpu(Onto {
                scale: 0.5,
                ..Onto::upright(WIDE / 2, HIGH / 2)
            });
            assert_eq!(seen.at((49, 25, 1, 1)), RED);
            let [_, _, blue] = channels(seen.at((50, 25, 1, 1)));
            assert_eq!(blue > 0, seen_outside, "{request} {size}: {blue}");
        }
    }
}

#[test]
fn a_busy_card_draws_no_shadow_and_no_glow_and_keeps_corners_and_borders() {
    let mut stage = red_window(60, 40);
    stage
        .wm
        .wire
        .send(stage.window, SET_GLOW, &words(&[20, BLUE]));
    stage.wears(LOOK);
    let upright = Onto::upright(WIDE, HIGH);
    let before = stage.by_the_gpu(upright);
    stage.server.draws_effects(false);
    let seen = stage.by_the_gpu(upright);
    no_blue(&seen);
    let mut plain = red_window(60, 40);
    plain.wears(Look { size: 0, ..LOOK });
    let plain = plain.by_the_gpu(upright);
    stage.server.draws_effects(true);
    let again = stage.by_the_gpu(upright);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let at = (x, y, 1, 1);
            assert_eq!(seen.at(at), plain.at(at), "{x} {y}");
            assert_eq!(again.at(at), before.at(at), "{x} {y}");
        }
    }
    assert_eq!(seen.at((30, 26, 1, 1)), 0xff00_0000);
    assert!(channels(again.at((30, 26, 1, 1)))[2] > 0);
}

#[test]
fn only_a_halo_that_is_drawn_counts_as_one_to_leave_out() {
    let mut gpu = on_software();
    let mut draws = |stage: &mut Stage, onto: Onto| {
        let mut kept = Textures::default();
        drawn_on(&mut gpu, stage, onto, &mut kept).halos
    };
    let upright = Onto::upright(WIDE, HIGH);
    let mut stage = red_window(60, 40);
    stage.wears(Look { size: 0, ..LOOK });
    assert!(!draws(&mut stage, upright));
    let mut shadowed = red_window(60, 40);
    shadowed.wears(LOOK);
    assert!(draws(&mut shadowed, upright));
    assert!(!draws(&mut shadowed, Onto::upright(10, 5)));
    let mut glowing = red_window(60, 40);
    let glow = words(&[20, BLUE]);
    glowing.wm.wire.send(glowing.window, SET_GLOW, &glow);
    glowing.wears(Look { size: 0, ..LOOK });
    assert!(draws(&mut glowing, upright));
    let _ = glowing.server.shell.windows.lay_keyboard(None);
    assert!(!draws(&mut glowing, upright));
    let mut whole = red_window(WIDE as u32, HIGH as u32);
    let shadow = words(&[20, BLUE, 0, 0]);
    whole.wm.wire.send(whole.window, SET_SHADOW, &shadow);
    whole.wm.finish(&mut whole.server, RENDER_FINISH);
    assert!(!draws(&mut whole, Onto::upright(WIDE + 50, HIGH + 50)));
}

#[test]
fn corners_and_borders_stay_when_only_the_soft_shader_cannot_be_built() {
    let mut gpu = on_software_with(|gl| ready_with(gl, "void main() { nothing", SMEAR));
    let why = gpu.plain().unwrap();
    assert!(why.starts_with("windows get no shadow and no glow"));
    assert!(gpu.renderer().cuts() && gpu.renderer().smears());
}

fn no_blue(seen: &Onscreen) {
    for y in 0..HIGH {
        for x in 0..WIDE {
            assert_eq!(channels(seen.at((x, y, 1, 1)))[2], 0, "{x} {y}");
        }
    }
}

#[test]
fn a_shadow_fades_around_the_window_and_its_border() {
    let looks = [
        LOOK,
        Look { border: 0, ..LOOK },
        Look { radius: 0, ..LOOK },
        Look {
            radius: 0,
            border: 0,
            by: (0, 0),
            ..LOOK
        },
        Look {
            rim: HALF_GREEN,
            ..LOOK
        },
        Look {
            size: 4,
            by: (40, 20),
            ..LOOK
        },
    ];
    for look in looks {
        let mut stage = red_window(60, 40);
        stage.wears(look);
        for scale in [1.0, 1.5] {
            let long = |units: i32| (f64::from(units) * scale).round() as i32;
            let (wide, high) = (long(WIDE), long(HIGH));
            let seen = stage.by_the_gpu(Onto {
                scale,
                ..Onto::upright(wide, high)
            });
            let window = stage.area(scale);
            looks_soft(
                |x, y| seen.at((x, y, 1, 1)),
                (wide, high),
                window,
                scale,
                look,
            );
        }
    }
}

#[test]
fn a_shadow_falls_the_same_way_on_turned_and_flipped_screens() {
    let mut stage = red_window(60, 40);
    stage.wears(LOOK);
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let (width, height) = match turn {
                Turn::Right | Turn::Left => (HIGH, WIDE),
                _ => (WIDE, HIGH),
            };
            let seen = stage.by_the_gpu(Onto {
                turn,
                flipped,
                ..Onto::upright(width, height)
            });
            let on_the_glass = |x: i32, y: i32| {
                let x = if flipped { WIDE - 1 - x } else { x };
                seen.at(counter::onto_the_screen((x, y, 1, 1), turn, width, height))
            };
            let window = stage.area(1.0);
            looks_soft(on_the_glass, (WIDE, HIGH), window, 1.0, LOOK);
        }
    }
}

#[test]
fn a_see_through_window_is_not_darkened_by_its_own_shadow() {
    let mut stage = stage(|studio, server| {
        studio.shows(server, 60, 40, 0);
    });
    stage.wears(LOOK);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    looks_soft(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        stage.area(1.0),
        1.0,
        LOOK,
    );
}

#[test]
fn a_glow_is_drawn_only_while_the_window_has_the_keyboard() {
    let mut stage = red_window(60, 40);
    stage
        .wm
        .wire
        .send(stage.window, SET_GLOW, &words(&[20, HALF_BLUE]));
    stage.wears(Look { size: 0, ..LOOK });
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    let still = Look { by: (0, 0), ..LOOK };
    let window = stage.area(1.0);
    looks_soft(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        window,
        1.0,
        still,
    );
    let _ = stage.server.shell.windows.lay_keyboard(None);
    assert_eq!(stage.server.windows().active(), None);
    no_blue(&stage.by_the_gpu(Onto::upright(WIDE, HIGH)));
}

#[test]
fn the_cpu_and_a_window_over_its_whole_screen_have_no_shadow() {
    let mut stage = red_window(60, 40);
    stage.wears(LOOK);
    no_blue(&onto(&mut stage.server, Onto::upright(WIDE, HIGH)));
    let mut whole = red_window(WIDE as u32, HIGH as u32);
    let shadow = words(&[20, BLUE, 0, 0]);
    whole.wm.wire.send(whole.window, SET_SHADOW, &shadow);
    whole.wm.finish(&mut whole.server, RENDER_FINISH);
    assert!(
        whole
            .server
            .windows()
            .looks(whole.id)
            .shadow
            .drawn()
            .is_some()
    );
    let seen = whole.by_the_gpu(Onto::upright(WIDE + 50, HIGH + 50));
    assert_eq!(seen.at((WIDE + 2, 5, 1, 1)), 0xff00_0000);
    assert_eq!(seen.at((WIDE - 1, 5, 1, 1)), RED);
}

#[test]
fn a_shadow_too_big_lets_the_window_manager_go_and_shadows_end_with_it() {
    let mut stage = red_window(60, 40);
    stage
        .wm
        .wire
        .send(stage.window, SET_GLOW, &words(&[20, BLUE]));
    stage.wears(LOOK);
    let halos = |stage: &Stage| {
        let looks = stage.server.windows().looks(stage.id);
        [looks.shadow, looks.glow].map(|halo| halo.drawn().is_some())
    };
    assert_eq!(halos(&stage), [true, true]);
    stage.wm.finish(&mut stage.server, STOP);
    hears_all(&mut stage.server);
    assert_eq!(halos(&stage), [false, false]);

    for (request, asked) in [
        (SET_SHADOW, vec![101, BLUE, 0, 0]),
        (SET_SHADOW, vec![1, BLUE, 101, 0]),
        (SET_GLOW, vec![101, BLUE]),
    ] {
        let mut stage = red_window(60, 40);
        stage.wm.wire.send(stage.window, request, &words(&asked));
        hears_all(&mut stage.server);
        let _ = stage.server.flush();
        let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
        assert_eq!(told, Some(INVALID_HALO));
    }
}

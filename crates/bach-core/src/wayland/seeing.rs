use std::ops::Range;

use bach_model::{Point, Turn};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, ImportMem, Texture};
use smithay::utils::{Physical, Rectangle, Transform};

use super::asking::{SET_APPS_BLUR, asks};
use super::blurring::{ADD, LEFT, TOP, close, papered, papered_at};
use super::blurs::{Blurs, Wallpaper};
use super::drawing::{BLUE, GREEN, Onscreen, Studio, YELLOW, on_software, onto_keeping};
use super::drawn::{Drawn, Given, Key, Onto, Textures};
use super::edged::{Edges, Piece, room_to_blur};
use super::managers::{RENDER_FINISH, SET_POSITION};
use super::rounded::Look;
use super::rounding::{HIGH, Stage, WIDE, channels, drawn_on, part_inside};
use super::wire::{error, words};
use crate::backend::gpu::Drawing;
use crate::counter;

const STOP: u32 = 0;
const SET_APPS_REAL_BLUR: u32 = 10;
const ANIMATE_WITH_CURVE: u32 = 12;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const SET_SHADOW: u32 = 19;
const SET_WALLPAPER_BLUR: u32 = 23;
const SET_REAL_BLUR: u32 = 24;
const CLEAR: u32 = 0;
const WITHIN: f64 = 12.0;

type Light = [f64; 3];

struct Scene {
    wide: i32,
    high: i32,
    edge: i32,
    light: Vec<Light>,
}

impl Scene {
    fn of(seen: &Onscreen, wide: i32, high: i32) -> Scene {
        let light = (0..high)
            .flat_map(|y| (0..wide).map(move |x| (x, y)))
            .map(|(x, y)| channels(seen.at((x, y, 1, 1))).map(f64::from))
            .collect();
        Scene {
            wide,
            high,
            edge: 1,
            light,
        }
    }

    fn at(&self, x: i32, y: i32) -> Light {
        let (x, y) = (x.clamp(0, self.wide - 1), y.clamp(0, self.high - 1));
        self.light[(y * self.wide + x) as usize]
    }

    fn past(&self, x: i32, y: i32) -> Light {
        if x >= 0 {
            return self.at(x, y);
        }
        let mut sum = [0.0; 3];
        for x in 0..self.edge {
            let one = self.at(x, y);
            (0..3).for_each(|at| sum[at] += one[at] / f64::from(self.edge));
        }
        sum
    }

    fn along(&self, spread: f64, step: (i32, i32), [xs, ys]: [&Range<i32>; 2]) -> Scene {
        let reach = (spread * 4.0).ceil() as i32;
        let bell = |far: i32| (-0.5 * (f64::from(far) / spread).powi(2)).exp();
        let whole: f64 = (-reach..=reach).map(bell).sum();
        let shares: Vec<(i32, f64)> = (-reach..=reach)
            .map(|far| (far, bell(far) / whole))
            .collect();
        let mut light = self.light.clone();
        for y in ys.clone() {
            for x in xs.clone() {
                let mut sum = [0.0; 3];
                for (far, share) in &shares {
                    let one = self.past(x + far * step.0, y + far * step.1);
                    (0..3).for_each(|at| sum[at] += one[at] * share);
                }
                light[(y * self.wide + x) as usize] = sum;
            }
        }
        Scene { light, ..*self }
    }

    fn blurred(&self, spread: f64, area: &[Range<i32>; 2]) -> Scene {
        let [xs, ys] = area;
        let reach = (spread * 4.0).ceil() as i32;
        let more = (ys.start - reach).max(0)..(ys.end + reach).min(self.high);
        self.along(spread, (1, 0), [xs, &more])
            .along(spread, (0, 1), [xs, ys])
    }
}

struct Glass {
    window: [f64; 4],
    radius: f64,
}

fn looks_through(seen: &Onscreen, scene: &Scene, spread: f64, glass: &Glass, turned: Onto) {
    let (wide, high) = counter::as_seen(turned.turn, scene.wide, scene.high);
    let on_the_glass = |area: counter::Rect| {
        let (x, y, w, h) = area;
        let x = if turned.flipped { wide - x - w } else { x };
        counter::onto_the_screen((x, y, w, h), turned.turn, scene.wide, scene.high)
    };
    let [left, top, across, down] = glass.window.map(|side| side as i32);
    let (x, y, w, h) = on_the_glass((left, top, across, down));
    let soft = scene.blurred(spread, &[x..x + w, y..y + h]);
    let mut changed = 0;
    for y in 0..high {
        for x in 0..wide {
            let over = (left..left + across).contains(&x) && (top..top + down).contains(&y);
            let inside = if over {
                part_inside(glass.window, glass.radius, x, y)
            } else {
                0.0
            };
            let (sx, sy, _, _) = on_the_glass((x, y, 1, 1));
            let (sharp, soft) = (scene.at(sx, sy), soft.at(sx, sy));
            let wanted = [0, 1, 2].map(|at| soft[at] * inside + sharp[at] * (1.0 - inside));
            let within = if inside == 0.0 { 0.0 } else { WITHIN };
            close(seen.at((sx, sy, 1, 1)), wanted, within, (x, y));
            let off = (0..3).any(|at| (soft[at] - sharp[at]).abs() > 40.0);
            changed += u32::from(inside == 1.0 && off);
        }
    }
    assert!(changed > 100, "{changed}");
}

fn over_a_window() -> Stage {
    papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
    })
    .0
}

impl Stage {
    fn sends(&mut self, window: u32, request: u32, asked: &[u32]) {
        self.wm.wire.send(window, request, &words(asked));
    }

    fn shown(&mut self) {
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
        self.next_round();
    }

    fn glass(&mut self, size: u32, radius: u32) {
        let window = self.window;
        self.sends(window, SET_CORNERS, &[radius]);
        self.sends(window, SET_WALLPAPER_BLUR, &[size]);
        self.sends(window, SET_REAL_BLUR, &[1]);
        self.shown();
    }
}

fn here() -> Onto {
    Onto::upright(WIDE, HIGH)
}

struct Card {
    gpu: Drawing,
    kept: Textures<GlesTexture>,
}

impl Card {
    fn new() -> Card {
        Card::with(Textures::default())
    }

    fn with(kept: Textures<GlesTexture>) -> Card {
        Card {
            gpu: on_software(),
            kept,
        }
    }

    fn draws(&mut self, stage: &mut Stage) -> (bool, bool) {
        let drawn = drawn_on(&mut self.gpu, stage, here(), &mut self.kept);
        assert_eq!(drawn.refused, None);
        (drawn.blurs, drawn.real_blurs)
    }

    fn shows(&mut self, stage: &mut Stage, count: usize) -> Onscreen {
        let (renderer, kept) = (self.gpu.renderer(), &mut self.kept);
        onto_keeping::<_, GlesTexture>(renderer, &mut stage.server, here(), count, kept)
    }

    fn held(&self) -> (usize, usize) {
        (self.kept.blurs().len(), self.kept.canvases().len())
    }
}

#[test]
fn a_window_with_real_blur_shows_what_lies_behind_it_blurred_and_only_inside_its_shape() {
    for size in [3, 8, 20] {
        for scale in [1.0, 1.5, 2.0] {
            let long = |units: i32| (f64::from(units) * scale).round();
            let (wide, high) = (long(WIDE) as i32, long(HIGH) as i32);
            let onto = Onto {
                scale,
                ..Onto::upright(wide, high)
            };
            let mut stage = over_a_window();
            stage.shown();
            let scene = Scene::of(&stage.seen(onto, 4), wide, high);
            stage.glass(size, 10);
            let glass = Glass {
                window: [LEFT, TOP, 60, 40].map(long),
                radius: 10.0 * scale,
            };
            let spread = f64::from(size) * scale;
            looks_through(&stage.seen(onto, 4), &scene, spread, &glass, onto);
        }
    }
}

#[test]
fn fine_stripes_behind_a_window_of_any_width_blur_to_one_even_colour() {
    for (wide, high) in [(61, 41), (63, 39)] {
        for left in [LEFT, LEFT + 1] {
            for size in [3, 8] {
                let (mut stage, _) = papered_at([left, TOP], |studio, server| {
                    studio.shows(server, wide, high, CLEAR);
                    let striped = studio.shows(server, 160, 90, YELLOW);
                    let stripes = |x, _| if x % 2 == 0 { YELLOW } else { BLUE };
                    let stripes = studio.drawn_with(160, 90, stripes);
                    studio.gives(striped.surface, stripes);
                });
                stage.shown();
                let scene = Scene::of(&stage.seen(here(), 4), WIDE, HIGH);
                stage.glass(size, 0);
                let glass = Glass {
                    window: [left, TOP, wide as i32, high as i32].map(f64::from),
                    radius: 0.0,
                };
                let seen = stage.seen(here(), 4);
                looks_through(&seen, &scene, f64::from(size), &glass, here());
            }
        }
    }
}

#[test]
fn at_the_edge_of_the_screen_a_blur_takes_no_colour_from_the_far_side() {
    for corner in [[0, 0], [WIDE - 61, HIGH - 41]] {
        for (real, size) in [(0, 8), (1, 8), (0, 20), (1, 20)] {
            let (mut stage, _) = papered_at(corner, |studio, server| {
                studio.shows(server, 61, 41, CLEAR);
                studio.shows(server, 152, HIGH as u32, YELLOW);
            });
            if real == 0 {
                let node = stage.wm.node(stage.windows[1]);
                stage.sends(node, SET_POSITION, &[WIDE as u32, 0]);
            }
            stage.shown();
            let count = 3 + usize::from(real == 1);
            let scene = Scene::of(&stage.seen(here(), count), WIDE, HIGH);
            stage.glass(size, 0);
            let window = stage.window;
            stage.sends(window, SET_REAL_BLUR, &[real]);
            stage.shown();
            let seen = stage.seen(here(), count);
            let [xs, ys] = [corner[0]..corner[0] + 61, corner[1]..corner[1] + 41];
            let soft = scene.blurred(f64::from(size), &[xs.clone(), ys.clone()]);
            for y in ys {
                for x in xs.clone() {
                    close(seen.at((x, y, 1, 1)), soft.at(x, y), WITHIN, (x, y));
                }
            }
        }
    }
}

#[test]
fn real_blur_looks_the_same_on_turned_and_flipped_screens() {
    let glass = Glass {
        window: [LEFT, TOP, 60, 40].map(f64::from),
        radius: 10.0,
    };
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let (width, height) = match turn {
                Turn::Right | Turn::Left => (HIGH, WIDE),
                _ => (WIDE, HIGH),
            };
            let onto = Onto {
                turn,
                flipped,
                ..Onto::upright(width, height)
            };
            let mut stage = over_a_window();
            stage.shown();
            let scene = Scene::of(&stage.seen(onto, 4), width, height);
            stage.glass(8, 10);
            looks_through(&stage.seen(onto, 4), &scene, 8.0, &glass, onto);
        }
    }
}

#[test]
fn a_glass_window_over_another_shows_that_ones_blur_and_never_its_own_border_or_shadow() {
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
        studio.shows(server, 90, 30, CLEAR);
    });
    let windows = stage.windows.clone();
    stage.sends(windows[2], SET_WALLPAPER_BLUR, &[6]);
    stage.sends(windows[2], SET_REAL_BLUR, &[1]);
    stage.sends(windows[2], SET_SHADOW, &[12, 0xff00_0000, 4, 4]);
    stage.sends(windows[2], SET_BORDER, &[4, GREEN, GREEN]);
    stage.shown();
    let scene = Scene::of(&stage.seen(here(), 5), WIDE, HIGH);
    let window = stage.window;
    stage.sends(window, SET_SHADOW, &[12, 0xff00_0000, 4, 4]);
    stage.sends(window, SET_BORDER, &[4, GREEN, GREEN]);
    stage.glass(8, 0);
    let seen = stage.seen(here(), 5);
    let soft = scene.blurred(8.0, &[LEFT..LEFT + 60, TOP..TOP + 40]);
    for y in TOP..TOP + 40 {
        for x in LEFT..LEFT + 60 {
            close(seen.at((x, y, 1, 1)), soft.at(x, y), WITHIN, (x, y));
        }
    }
    assert_eq!(seen.at((LEFT - 2, TOP + 20, 1, 1)), GREEN);
}

#[test]
fn a_menu_that_asks_shows_the_window_under_it_blurred() {
    let mut under = None;
    let (mut stage, _) = papered(|studio, server| {
        under = Some(studio.shows(server, 60, 40, YELLOW));
    });
    let manager = stage.wm.manager;
    stage.server.can_blur(true);
    stage.sends(manager, SET_APPS_BLUR, &[4]);
    stage.sends(manager, SET_APPS_REAL_BLUR, &[1]);
    stage.shown();
    let studio: &mut Studio = &mut stage._studio;
    let menu = studio.menu(&mut stage.server, under.unwrap(), 40, 50);
    let picture = studio.painted(40, 50, CLEAR);
    studio.gives(menu.surface, picture);
    studio.settles(&mut stage.server);
    let scene = Scene::of(&stage.seen(here(), 4), WIDE, HIGH);
    let parts = [(ADD, [0, 0, 40, 20]), (ADD, [0, 20, 30, 30])];
    asks(&mut stage._studio, &mut stage.server, menu.surface, &parts);
    stage._studio.settles(&mut stage.server);
    let areas: Vec<_> = (stage.server.pictures(Point { x: 0, y: 0 }).iter())
        .filter(|one| one.is_a_backdrop())
        .map(|one| one.bounds().to_i32_round::<i32>())
        .collect();
    assert_eq!(areas.len(), 2);
    let seen = stage.seen(here(), 4);
    let soft = scene.blurred(4.0, &[0..WIDE, 0..HIGH]);
    let mut changed = 0;
    for y in 0..HIGH {
        for x in 0..WIDE {
            let inside = areas.iter().any(|area| area.contains((x, y)));
            let (wanted, within) = if inside {
                (soft.at(x, y), WITHIN)
            } else {
                (scene.at(x, y), 0.0)
            };
            close(seen.at((x, y, 1, 1)), wanted, within, (x, y));
            let off = (0..3).any(|at| (soft.at(x, y)[at] - scene.at(x, y)[at]).abs() > 40.0);
            changed += u32::from(inside && off);
        }
    }
    assert!(changed > 50, "{changed}");
}

#[test]
fn an_app_that_asks_never_sees_its_own_border_or_shadow_blurred() {
    for over in [false, true] {
        let count = 3 + usize::from(over);
        let mut asking = None;
        let (mut stage, _) = papered(|studio, server| {
            asking = Some(studio.shows(server, 60, 40, CLEAR));
            if over {
                studio.shows(server, 50, 60, YELLOW);
            }
        });
        let scene = Scene::of(&stage.seen(here(), count), WIDE, HIGH);
        let (window, manager) = (stage.window, stage.wm.manager);
        stage.server.can_blur(true);
        stage.sends(manager, SET_APPS_BLUR, &[8]);
        stage.sends(manager, SET_APPS_REAL_BLUR, &[1]);
        stage.sends(window, SET_SHADOW, &[12, 0xff00_0000, 4, 4]);
        stage.sends(window, SET_BORDER, &[4, GREEN, GREEN]);
        stage.shown();
        let surface = asking.unwrap().surface;
        let whole = [(ADD, [0, 0, 60, 40])];
        asks(&mut stage._studio, &mut stage.server, surface, &whole);
        stage._studio.settles(&mut stage.server);
        assert_eq!(Card::new().draws(&mut stage), (true, over));
        let seen = stage.seen(here(), count);
        let soft = scene.blurred(8.0, &[LEFT..LEFT + 60, TOP..TOP + 40]);
        for y in TOP..TOP + 40 {
            for x in LEFT..LEFT + 60 {
                close(seen.at((x, y, 1, 1)), soft.at(x, y), WITHIN, (x, y));
            }
        }
    }
}

#[test]
fn over_nothing_but_the_wallpaper_real_blur_costs_no_more_than_the_wallpapers() {
    let mut card = Card::new();
    let (mut alone, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 30, 40, YELLOW);
    });
    let other = alone.windows[1];
    let node = alone.wm.node(other);
    alone.sends(node, SET_POSITION, &[LEFT as u32 + 62, TOP as u32]);
    alone.sends(other, SET_SHADOW, &[12, 0xff00_0000, 0, 0]);
    alone.glass(8, 10);
    assert_eq!(card.draws(&mut alone), (true, false));
    assert_eq!(card.held(), (1, 0));
    alone.sends(node, SET_POSITION, &[LEFT as u32 + 59, TOP as u32]);
    alone.shown();
    assert_eq!(card.draws(&mut alone), (true, true));
    assert_eq!(card.held().1, 1);
    let [_, green, _] = channels(card.shows(&mut alone, 4).at((LEFT + 57, TOP + 20, 1, 1)));
    assert!(green > 60, "{green}");
}

#[test]
fn what_a_blur_shows_at_the_edge_of_the_screen_stays_while_its_window_is_dragged() {
    for size in [3, 8, 20] {
        let mut before = None;
        for step in 0..8 {
            let (mut stage, _) = papered_at([90 + step, 40 + step], |studio, server| {
                studio.shows(server, 110, 60, CLEAR);
                let lined = studio.shows(server, 100, 90, YELLOW);
                let line = |x, y| if x == 99 || y == 89 { YELLOW } else { BLUE };
                let picture = studio.drawn_with(100, 90, line);
                studio.gives(lined.surface, picture);
            });
            let node = stage.wm.node(stage.windows[1]);
            stage.sends(node, SET_POSITION, &[100, 10]);
            stage.glass(size, 0);
            let mut card = Card::new();
            assert_eq!(card.draws(&mut stage), (true, true));
            let seen = card.shows(&mut stage, 4);
            let at = [(199, 75), (150, 99), (199, 99)];
            let now = at.map(|(x, y)| channels(seen.at((x, y, 1, 1))));
            let before = before.get_or_insert(now);
            for (one, other) in before.iter().flatten().zip(now.iter().flatten()) {
                assert!((one - other).abs() <= 3, "{size} {step} {before:?} {now:?}");
            }
        }
    }
}

#[test]
fn a_window_between_the_parts_an_app_names_lies_behind_none_of_them() {
    let mut asking = None;
    let (mut stage, _) = papered(|studio, server| {
        asking = Some(studio.shows(server, 60, 40, CLEAR));
        studio.shows(server, 20, 20, YELLOW);
    });
    let node = stage.wm.node(stage.windows[1]);
    let manager = stage.wm.manager;
    stage.server.can_blur(true);
    stage.sends(manager, SET_APPS_BLUR, &[4]);
    stage.sends(manager, SET_APPS_REAL_BLUR, &[1]);
    stage.sends(node, SET_POSITION, &[LEFT as u32 + 20, TOP as u32 + 10]);
    stage.shown();
    let surface = asking.unwrap().surface;
    let sides = [(ADD, [0, 0, 20, 40]), (ADD, [40, 0, 20, 40])];
    asks(&mut stage._studio, &mut stage.server, surface, &sides);
    stage._studio.settles(&mut stage.server);
    let mut card = Card::new();
    assert_eq!(card.draws(&mut stage), (true, false));
    assert_eq!(card.held(), (1, 0));
    stage.sends(node, SET_POSITION, &[LEFT as u32 + 21, TOP as u32 + 10]);
    stage.shown();
    assert_eq!(card.draws(&mut stage), (true, true));
    let [_, green, _] = channels(card.shows(&mut stage, 4).at((LEFT + 41, TOP + 20, 1, 1)));
    assert!(green > 60, "{green}");
}

#[test]
fn what_round_corners_cut_off_a_window_does_not_lie_behind_another() {
    for (radius, real) in [(0, true), (8, false)] {
        let (mut stage, _) = papered_at([45, 30], |studio, server| {
            studio.shows(server, 20, 40, CLEAR);
            let shaded = studio.shows(server, 100, 60, YELLOW);
            studio.frames(shaded, [30, 10, 40, 40]);
            let picture = studio.painted(100, 60, YELLOW);
            studio.gives(shaded.surface, picture);
        });
        let shaded = stage.windows[1];
        let node = stage.wm.node(shaded);
        stage.sends(node, SET_POSITION, &[70, 30]);
        stage.sends(shaded, SET_CORNERS, &[radius]);
        stage.glass(8, 0);
        let mut card = Card::new();
        assert_eq!(card.draws(&mut stage), (true, real), "{radius}");
        assert_eq!(card.held(), (usize::from(!real), usize::from(real)));
    }
}

#[test]
fn windows_that_meet_only_where_a_round_corner_is_cut_off_do_not_lie_over_each_other() {
    for (glass, low, border, over, real) in [
        (0, 16, 0, 3, false),
        (0, 16, 0, 7, true),
        (16, 0, 0, 3, false),
        (16, 0, 0, 7, true),
        (16, 16, 0, 7, false),
        (16, 16, 0, 12, true),
        (0, 16, 4, 3, false),
        (0, 16, 4, 8, true),
        (0, 0, 4, 1, true),
        (0, 0, 0, 0, false),
    ] {
        let (mut stage, _) = papered_at([40, 20], |studio, server| {
            studio.shows(server, 50, 40, CLEAR);
            studio.shows(server, 60, 40, YELLOW);
        });
        let lower = stage.windows[1];
        let node = stage.wm.node(lower);
        let at = [90, 60].map(|far: u32| far + border - over);
        stage.sends(node, SET_POSITION, &at);
        stage.sends(lower, SET_CORNERS, &[low]);
        stage.sends(lower, SET_BORDER, &[border, GREEN, GREEN]);
        stage.glass(8, glass);
        let mut card = Card::new();
        let told = card.draws(&mut stage);
        assert_eq!(told, (true, real), "{glass} {low} {border} {over}");
        assert_eq!(card.held(), (usize::from(!real), usize::from(real)));
    }
}

#[test]
fn without_room_for_every_real_blur_the_lowest_windows_show_the_wallpapers() {
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
        studio.shows(server, 90, 30, CLEAR);
    });
    let low = stage.windows[2];
    stage.sends(low, SET_WALLPAPER_BLUR, &[8]);
    stage.sends(low, SET_REAL_BLUR, &[1]);
    stage.glass(8, 0);
    let (high_one, low_one) = (30 * 25, 38 * 23);
    let look = |stage: &mut Stage, most: u64| {
        let mut card = Card::with(Textures::with_room_for_real_blurs(most));
        let seen = card.shows(stage, 5);
        let green = |x: i32, y: i32| channels(seen.at((x, y, 1, 1)))[1];
        (green(LEFT + 30, TOP + 1) > 100, green(LEFT - 2, 50) > 20)
    };
    assert_eq!(look(&mut stage, high_one + low_one), (true, true));
    assert_eq!(look(&mut stage, high_one + low_one - 1), (true, false));
    assert_eq!(look(&mut stage, high_one), (true, false));
    assert_eq!(look(&mut stage, 0), (false, false));
}

#[test]
fn the_parts_of_one_app_take_room_for_one_real_blur() {
    let mut asking = None;
    let (mut stage, _) = papered(|studio, server| {
        asking = Some(studio.shows(server, 60, 40, CLEAR));
        studio.shows(server, 50, 60, YELLOW);
    });
    let manager = stage.wm.manager;
    stage.server.can_blur(true);
    stage.sends(manager, SET_APPS_BLUR, &[4]);
    stage.sends(manager, SET_APPS_REAL_BLUR, &[1]);
    stage.shown();
    let surface = asking.unwrap().surface;
    let parts = [(ADD, [0, 0, 60, 10]), (ADD, [0, 20, 50, 20])];
    asks(&mut stage._studio, &mut stage.server, surface, &parts);
    stage._studio.settles(&mut stage.server);
    let one = 44 * 35;
    for (most, real) in [(one, true), (one - 1, false)] {
        let mut card = Card::with(Textures::with_room_for_real_blurs(most));
        assert_eq!(card.draws(&mut stage), (true, real));
        assert_eq!(card.held().1, usize::from(real));
    }
}

#[test]
fn real_blur_goes_with_the_other_effects() {
    let mut stage = over_a_window();
    stage.glass(8, 0);
    let mut card = Card::new();
    let look = |stage: &mut Stage, effects: bool| {
        stage.server.draws_effects(effects);
        let seen = stage.seen(here(), 4);
        channels(seen.at((LEFT + 20, TOP + 20, 1, 1)))
    };
    let [red, green, _] = look(&mut stage, true);
    assert!(red > 230 && green > 150, "{red} {green}");
    assert_eq!(card.draws(&mut stage), (true, true));
    assert_eq!(look(&mut stage, false), channels(YELLOW));
    assert_eq!(card.draws(&mut stage), (false, false));
}

#[test]
fn real_blur_seen_only_in_the_round_corners_counts_as_drawn() {
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 16, 16, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
    });
    stage.glass(8, 8);
    assert_eq!(Card::new().draws(&mut stage), (true, true));
}

#[test]
fn an_opaque_window_needs_no_real_blur() {
    for (color, glass) in [(CLEAR, true), (GREEN, false)] {
        let (mut stage, _) = papered(|studio, server| {
            let win = studio.shows(server, 60, 40, color);
            let format = u32::from(color == GREEN);
            let picture = studio.laid_out(60, 40, 240, format, color);
            studio.gives(win.surface, picture);
            studio.shows(server, 50, 60, YELLOW);
        });
        stage.glass(8, 0);
        let told = Card::new().draws(&mut stage);
        assert_eq!(told, (glass, glass));
    }
}

#[test]
fn an_opaque_window_needs_no_real_blur_on_its_way_either() {
    for (color, glass) in [(CLEAR, true), (GREEN, false)] {
        let (mut stage, _) = papered(|studio, server| {
            let win = studio.shows(server, 60, 40, color);
            let format = u32::from(color == GREEN);
            let picture = studio.laid_out(60, 40, 240, format, color);
            studio.gives(win.surface, picture);
            studio.shows(server, 50, 60, YELLOW);
        });
        stage.server.moves(true);
        let manager = stage.wm.manager;
        stage.sends(manager, ANIMATE_WITH_CURVE, &[0, 100, 0, 0, 1000, 1000]);
        stage.glass(8, 0);
        stage.server.moves(true);
        let node = stage.node.unwrap();
        stage.sends(node, SET_POSITION, &[LEFT as u32 + 9, TOP as u32 + 7]);
        stage.shown();
        stage.server.wm.clock += 50;
        stage.server.moves(true);
        let mut card = Card::new();
        assert_eq!(card.draws(&mut stage), (glass, glass));
        let mut moves = |onto| {
            let kept = &mut card.kept;
            drawn_on(&mut card.gpu, &mut stage, onto, kept).motion
        };
        assert!(moves(here()));
        assert!(!moves(Onto::upright(LEFT, HIGH)));
    }
}

#[test]
fn one_canvas_serves_every_glass_window_and_goes_when_none_needs_it() {
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
        studio.shows(server, 90, 30, CLEAR);
    });
    let other = stage.windows[2];
    stage.sends(other, SET_WALLPAPER_BLUR, &[6]);
    stage.sends(other, SET_REAL_BLUR, &[1]);
    stage.glass(8, 10);
    let mut card = Card::new();
    let mut canvases = |stage: &mut Stage| {
        card.draws(stage);
        let ids = card.kept.canvases();
        ids.iter().map(|one| one.tex_id()).collect::<Vec<u32>>()
    };
    let first = canvases(&mut stage);
    assert_eq!(first.len(), 1);
    for _ in 0..20 {
        assert_eq!(canvases(&mut stage), first);
    }
    stage.server.draws_effects(false);
    for _ in 0..20 {
        canvases(&mut stage);
    }
    assert!(canvases(&mut stage).is_empty());
}

#[test]
fn real_blur_ends_with_the_window_manager_and_needs_a_size() {
    let mut stage = over_a_window();
    stage.glass(8, 0);
    assert_eq!(Card::new().draws(&mut stage), (true, true));
    let window = stage.window;
    stage.sends(window, SET_WALLPAPER_BLUR, &[0]);
    stage.shown();
    assert_eq!(Card::new().draws(&mut stage), (false, false));
    stage.sends(window, SET_WALLPAPER_BLUR, &[8]);
    stage.shown();
    assert_eq!(Card::new().draws(&mut stage), (true, true));
    stage.wm.finish(&mut stage.server, STOP);
    assert_eq!(Card::new().draws(&mut stage), (false, false));
}

fn read(renderer: &mut GlesRenderer, mut texture: GlesTexture) -> Onscreen {
    let size = texture.size();
    let target = renderer.bind(&mut texture).unwrap();
    let whole = Rectangle::from_size(size);
    let mapping = renderer
        .copy_framebuffer(&target, whole, Fourcc::Abgr8888)
        .unwrap();
    Onscreen::of(renderer.map_texture(&mapping).unwrap().to_vec(), size.w)
}

fn upright(texture: GlesTexture, dst: Rectangle<i32, Physical>) -> Piece<GlesTexture> {
    Piece {
        src: Rectangle::from_size(texture.size()).to_f64(),
        texture,
        dst,
        turn: Transform::Normal,
        look: Look::PLAIN,
        card: false,
    }
}

fn drawn_as(
    renderer: &mut GlesRenderer,
    (wide, high): (i32, i32),
    light: impl Fn(i32, i32) -> [u8; 3],
) -> GlesTexture {
    let pixels: Vec<u8> = (0..high)
        .flat_map(|y| (0..wide).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let [red, green, blue] = light(x, y);
            [red, green, blue, 255]
        })
        .collect();
    let size = (wide, high).into();
    renderer
        .import_memory(&pixels, Fourcc::Abgr8888, size, false)
        .unwrap()
}

fn paper(pieces: &[Piece<GlesTexture>], area: Rectangle<i32, Physical>) -> Wallpaper<GlesTexture> {
    let pieces = pieces.iter().enumerate().map(|(at, piece)| {
        let from = Given {
            key: Key::Arrow(at as u64),
            given: 1,
            part: None,
        };
        let texture = piece.texture.clone();
        (from, Piece { texture, ..*piece })
    });
    Wallpaper::of(pieces, area)
}

fn blurred_wallpaper(
    renderer: &mut GlesRenderer,
    pieces: &[Piece<GlesTexture>],
    area: Rectangle<i32, Physical>,
    spread: i32,
) -> Onscreen {
    let mut told = false;
    let spread = f64::from(spread);
    let blurred = Blurs::default()
        .of(renderer, &mut paper(pieces, area), spread)
        .unwrap();
    assert!(blurred.over.contains_rect(area));
    let size = blurred.texture.size();
    let room = u64::from((size.w * size.h).unsigned_abs());
    assert_eq!(room_to_blur(area, spread), room);
    let shown = [upright(blurred.texture, blurred.over)];
    let shown = renderer.joined(None, area, &shown, &mut told).unwrap();
    read(renderer, shown)
}

const ODD: (i32, i32) = (101, 67);

fn quarters(x: i32, y: i32) -> [u8; 3] {
    [u8::from(x > 40) * 255, u8::from(y > 25) * 255, 60]
}

#[test]
fn a_wallpaper_of_an_odd_size_is_blurred_where_it_stands() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let area = Rectangle::<i32, Physical>::new((7, 5).into(), ODD.into());
    let picture = drawn_as(renderer, ODD, quarters);
    let scene = Scene::of(&read(renderer, picture.clone()), ODD.0, ODD.1);
    for spread in [3, 8] {
        let pieces = [upright(picture.clone(), area)];
        let seen = blurred_wallpaper(renderer, &pieces, area, spread);
        let soft = scene.blurred(f64::from(spread), &[0..ODD.0, 0..ODD.1]);
        for y in 0..ODD.1 {
            for x in 0..ODD.0 {
                close(seen.at((x, y, 1, 1)), soft.at(x, y), WITHIN, (x, y));
            }
        }
    }
}

#[test]
fn what_a_wallpaper_has_past_the_edge_of_the_screen_is_not_in_the_blur() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let area = Rectangle::<i32, Physical>::from_size(ODD.into());
    let beyond = |x: i32, y: i32| [u8::from(x >= ODD.0 || y >= ODD.1) * 255; 3];
    let bigger = (ODD.0 + 1, ODD.1 + 1);
    let picture = drawn_as(renderer, bigger, beyond);
    let pieces = [upright(picture, Rectangle::from_size(bigger.into()))];
    for spread in [3, 8, 20] {
        let seen = blurred_wallpaper(renderer, &pieces, area, spread);
        for (x, y) in [(ODD.0 - 1, 30), (30, ODD.1 - 1), (ODD.0 - 1, ODD.1 - 1)] {
            assert_eq!(channels(seen.at((x, y, 1, 1))), [0; 3], "{spread} {x} {y}");
        }
    }
}

#[test]
fn a_wallpaper_of_two_surfaces_blurs_as_one_of_a_single_picture_does() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let area = Rectangle::<i32, Physical>::from_size(ODD.into());
    for at in [50, 51] {
        let stripe = |x: i32, _| [u8::from(x == at) * 255; 3];
        let one = drawn_as(renderer, ODD, stripe);
        let black = drawn_as(renderer, ODD, |_, _| [0; 3]);
        let white = drawn_as(renderer, (1, ODD.1), |_, _| [255; 3]);
        let child = Rectangle::new((at, 0).into(), (1, ODD.1).into());
        let one = [upright(one, area)];
        let two = [upright(black, area), upright(white, child)];
        for spread in [3, 8] {
            let one = blurred_wallpaper(renderer, &one, area, spread);
            let two = blurred_wallpaper(renderer, &two, area, spread);
            for x in 0..ODD.0 {
                let at = (x, 30, 1, 1);
                assert_eq!(one.at(at), two.at(at), "{spread} {x}");
            }
        }
    }
}

#[test]
fn a_wallpaper_is_drawn_whole_once_for_blurs_of_every_size_and_not_for_kept_ones() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let area = Rectangle::<i32, Physical>::from_size(ODD.into());
    let pieces = [upright(drawn_as(renderer, ODD, quarters), area)];
    let mut blurs = Blurs::default();
    let mut first = paper(&pieces, area);
    assert!(first.whole().is_none());
    let mut wholes = Vec::new();
    for spread in [4.0, 12.0, 4.0] {
        assert!(blurs.of(renderer, &mut first, spread).is_some());
        wholes.push(first.whole().unwrap().tex_id());
    }
    assert_eq!(wholes, [wholes[0]; 3]);
    let mut again = paper(&pieces, area);
    for spread in [4.0, 12.0] {
        assert!(blurs.of(renderer, &mut again, spread).is_some());
        assert!(again.whole().is_none());
    }
}

#[test]
fn past_the_edge_the_last_pixels_count_together_and_not_the_last_one_alone() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let area = Rectangle::<i32, Physical>::from_size((100, 60).into());
    let line = drawn_as(renderer, (100, 60), |x, _| [u8::from(x == 0) * 255; 3]);
    let scene = Scene::of(&read(renderer, line.clone()), 100, 60);
    let pieces = [upright(line, area)];
    for (spread, texel) in [(3, 2), (8, 4), (20, 8)] {
        let seen = blurred_wallpaper(renderer, &pieces, area, spread);
        let scene = Scene {
            edge: texel,
            light: scene.light.clone(),
            ..scene
        };
        let soft = scene.blurred(f64::from(spread), &[0..60, 30..31]);
        for x in 0..60 {
            close(seen.at((x, 30, 1, 1)), soft.at(x, 30), WITHIN, (x, 30));
        }
        let first = channels(seen.at((0, 30, 1, 1)))[0];
        assert!(first < 90, "{first}");
    }
}

#[test]
fn a_canvas_with_a_picture_missing_is_not_blurred() {
    let whole = Drawn::default();
    assert_eq!(whole.whole(), Ok(()));
    let missing = Drawn {
        pictures: 3,
        refused: Some("cannot draw an app's picture".to_string()),
        ..Drawn::default()
    };
    assert!(missing.whole().is_err());
}

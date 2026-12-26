use bach_model::{Point, Turn};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::reexports::pixman::Image;

use super::drawing::{
    BLUE, GREEN, Onscreen, RED, Studio, XRGB, YELLOW, on_software, on_software_with, onto_drawing,
    onto_keeping,
};
use super::drawn::{Onto, Textures};
use super::managers::{PLACE_TOP, RENDER_FINISH, SET_POSITION};
use super::rounded::{HALO_MAIN, Rounds, ready_with};
use super::rounding::{
    HIGH, Stage, WIDE, bottom_right, channels, drawn_on, missing_without_each, part_inside, stage,
    with_a_part_in_one_corner,
};
use super::sharp::{part, sized, view};
use super::wire::{error, hears_all, text, word, words};
use super::*;
use crate::counter;

const STOP: u32 = 0;
const SET_CORNERS: u32 = 17;
const SET_SHADOW: u32 = 19;
const SET_OPACITY: u32 = 21;
pub(super) const SET_WALLPAPER_BLUR: u32 = 23;
pub(super) const SET_REAL_BLUR: u32 = 24;
const INVALID_BLUR: u32 = 15;
pub(super) const LEFT: i32 = 70;
pub(super) const TOP: i32 = 29;
pub(super) const EDGE: i32 = 100;
const CLEAR: u32 = 0;

pub(super) fn wallpaper(studio: &mut Studio, server: &mut Server, colors: [u32; 2]) -> [u32; 2] {
    let shell = studio.desk.door(server, "zwlr_layer_shell_v1", 5);
    let surface = studio.surface();
    let wire = &mut studio.desk.wire;
    let role = wire.id();
    let mut asked = words(&[role, surface, 0, 0]);
    asked.extend(text("wallpaper"));
    wire.send(shell, 0, &asked);
    wire.send(role, 0, &words(&[0, 0]));
    wire.send(role, 1, &words(&[15]));
    wire.send(role, 2, &words(&[u32::MAX]));
    wire.send(surface, 6, &[]);
    let heard = wire.read(server);
    let at = heard
        .windows(8)
        .position(|at| word(at, 0) == role && word(at, 4) & 0xffff == 0)
        .expect("a size for the wallpaper");
    assert_eq!(word(&heard, at + 12), WIDE as u32);
    let serial = word(&heard, at + 8);
    wire.send(role, 6, &words(&[serial]));
    let half = studio.child(surface, EDGE, 0, false);
    papers(studio, [surface, half], colors);
    [surface, half]
}

fn papers(studio: &mut Studio, [whole, half]: [u32; 2], [left, right]: [u32; 2]) {
    let right = studio.painted((WIDE - EDGE) as u32, HIGH as u32, right);
    studio.gives(half, right);
    let left = studio.painted(WIDE as u32, HIGH as u32, left);
    studio.gives(whole, left);
}

pub(super) fn papered(dress: impl FnOnce(&mut Studio, &mut Server)) -> (Stage, [u32; 2]) {
    papered_at([LEFT, TOP], dress)
}

pub(super) fn papered_at(
    at: [i32; 2],
    dress: impl FnOnce(&mut Studio, &mut Server),
) -> (Stage, [u32; 2]) {
    let mut faces = [0; 2];
    let mut stage = stage(|studio, server| {
        faces = wallpaper(studio, server, [RED, BLUE]);
        dress(studio, server);
    });
    let node = stage.wm.node(stage.window);
    let at = words(&at.map(i32::cast_unsigned));
    stage.wm.wire.send(node, SET_POSITION, &at);
    stage.wm.wire.send(node, PLACE_TOP, &[]);
    stage.node = Some(node);
    (stage, faces)
}

fn over_a_wallpaper(color: u32) -> Stage {
    let window = |studio: &mut Studio, server: &mut Server| {
        studio.shows(server, 60, 40, color);
    };
    papered(window).0
}

#[derive(Clone, Copy)]
struct Behind {
    size: u32,
    radius: u32,
    opacity: u32,
}

const BEHIND: Behind = Behind {
    size: 8,
    radius: 10,
    opacity: 100,
};

impl Stage {
    fn blurs(&mut self, behind: Behind) {
        let mut sends = |request, asked: &[u32]| {
            self.wm.wire.send(self.window, request, &words(asked));
        };
        sends(SET_CORNERS, &[behind.radius]);
        sends(SET_OPACITY, &[behind.opacity, behind.opacity]);
        sends(SET_WALLPAPER_BLUR, &[behind.size]);
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }

    pub(super) fn seen(&mut self, onto: Onto, drawn: usize) -> Onscreen {
        let mut gpu = on_software();
        assert_eq!(gpu.plain(), None);
        onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut self.server, onto, drawn)
    }
}

fn below(at: f64) -> f64 {
    let steps = 400;
    let step = 8.0 / f64::from(steps);
    let bell = |at: f64| (-at * at / 2.0).exp() / std::f64::consts::TAU.sqrt();
    (0..steps)
        .map(|i| -8.0 + (f64::from(i) + 0.5) * step)
        .map(|far| if far < at { bell(far) * step } else { 0.0 })
        .sum::<f64>()
        + if at > 0.0 { half_past(at) } else { 0.0 }
}

fn half_past(at: f64) -> f64 {
    let step = at / 200.0;
    let bell = |at: f64| (-at * at / 2.0).exp() / std::f64::consts::TAU.sqrt();
    (0..200)
        .map(|i| bell((f64::from(i) + 0.5) * step) * step)
        .sum()
}

pub(super) fn close(seen: u32, wanted: [f64; 3], within: f64, at: (i32, i32)) {
    for (seen, wanted) in channels(seen).into_iter().zip(wanted) {
        let off = f64::from(seen) - wanted;
        assert!(off.abs() <= within, "{at:?}: {seen} for {wanted}");
    }
}

fn mixed(one: [f64; 3], other: [f64; 3], share: f64) -> [f64; 3] {
    [0, 1, 2].map(|at| one[at] * share + other[at] * (1.0 - share))
}

fn as_light(color: u32) -> [f64; 3] {
    channels(color).map(f64::from)
}

fn looks_blurred(seen: impl Fn(i32, i32) -> u32, scale: f64, behind: Behind, over: Option<u32>) {
    let long = |units: i32| (f64::from(units) * scale).round();
    let window = [LEFT, TOP, 60, 40].map(long);
    let radius = f64::from(behind.radius) * scale;
    let mut softened = 0;
    for y in 0..long(HIGH) as i32 {
        for x in 0..long(WIDE) as i32 {
            let far = f64::from(x) + 0.5 - long(EDGE);
            let sharp = as_light(if far < 0.0 { RED } else { BLUE });
            let part = below(far / (f64::from(behind.size) * scale));
            let soft = mixed(as_light(BLUE), as_light(RED), part);
            let own = over.map_or(soft, |color| {
                mixed(as_light(color), soft, f64::from(behind.opacity) / 100.0)
            });
            let inside = part_inside(window, radius, x, y);
            let within = if inside == 0.0 { 0.0 } else { 9.0 };
            close(seen(x, y), mixed(own, sharp, inside), within, (x, y));
            softened += u32::from(inside == 1.0 && part > 0.1 && part < 0.9);
        }
    }
    assert!(softened > 100, "{softened}");
}

#[test]
fn a_see_through_window_shows_the_wallpaper_blurred_and_only_inside_its_round_shape() {
    for size in [3, 8, 20] {
        for scale in [1.0, 1.5, 2.0] {
            let behind = Behind { size, ..BEHIND };
            let mut stage = over_a_wallpaper(CLEAR);
            stage.blurs(behind);
            let long = |units: i32| (f64::from(units) * scale) as i32;
            let onto = Onto {
                scale,
                ..Onto::upright(long(WIDE), long(HIGH))
            };
            let seen = stage.seen(onto, 3);
            looks_blurred(|x, y| seen.at((x, y, 1, 1)), scale, behind, None);
        }
    }
}

#[test]
fn a_window_made_see_through_lies_over_the_blur_also_in_its_corners() {
    let behind = Behind {
        opacity: 60,
        ..BEHIND
    };
    let mut single = over_a_wallpaper(GREEN);
    let (mut parted, _) = papered(|studio, server| {
        let win = studio.window(server);
        let part = studio.child(win.surface, 30, 0, false);
        let half = studio.painted(30, 40, GREEN);
        studio.gives(part, half);
        let whole = studio.painted(60, 40, GREEN);
        studio.gives(win.surface, whole);
    });
    for (stage, drawn) in [(&mut single, 3), (&mut parted, 4)] {
        stage.blurs(behind);
        let seen = stage.seen(Onto::upright(WIDE, HIGH), drawn);
        looks_blurred(|x, y| seen.at((x, y, 1, 1)), 1.0, behind, Some(GREEN));
    }
}

#[test]
fn a_part_in_one_corner_of_a_see_through_window_is_shown_only_with_that_corner() {
    let mut own = [0; 2];
    let (mut stage, _) = papered(|studio, server| own = with_a_part_in_one_corner(studio, server));
    stage.blurs(Behind {
        opacity: 80,
        ..BEHIND
    });
    let missing = missing_without_each(&stage.server, &own);
    assert_eq!(missing, [(bottom_right([LEFT, TOP], 10), vec![own[1]])]);
}

#[test]
fn the_blur_looks_the_same_on_turned_and_flipped_screens() {
    let mut stage = over_a_wallpaper(CLEAR);
    stage.blurs(BEHIND);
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
            let seen = stage.seen(onto, 3);
            let on_the_glass = |x: i32, y: i32| {
                let x = if flipped { WIDE - 1 - x } else { x };
                seen.at(counter::onto_the_screen((x, y, 1, 1), turn, width, height))
            };
            looks_blurred(on_the_glass, 1.0, BEHIND, None);
        }
    }
}

#[test]
fn a_window_between_the_wallpaper_and_a_blurred_one_is_not_seen_through_it() {
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 60, 40, YELLOW);
    });
    stage.blurs(BEHIND);
    let windows = stage.server.windows().stack();
    assert_eq!(windows.len(), 2);
    let seen = stage.seen(Onto::upright(WIDE, HIGH), 4);
    let middle = seen.at((LEFT + 5, TOP + 20, 1, 1));
    let [red, green, _] = channels(middle);
    assert!(red > 240 && green < 5, "{middle:x}");
}

#[test]
fn only_a_window_that_can_be_seen_through_is_given_a_blur() {
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    let mut blurs = |stage: &mut Stage, onto: Onto| {
        let mut kept = Textures::default();
        let drawn = drawn_on(&mut gpu, stage, onto, &mut kept);
        assert_eq!(drawn.refused, None);
        assert_eq!(kept.blurs().len(), usize::from(drawn.blurs));
        drawn.blurs
    };
    let mut clear = over_a_wallpaper(CLEAR);
    clear.blurs(BEHIND);
    assert!(blurs(&mut clear, here));
    clear.server.draws_effects(false);
    assert!(!blurs(&mut clear, here));
    clear.server.draws_effects(true);
    assert!(blurs(&mut clear, here));
    clear.next_round();
    clear.blurs(Behind { size: 0, ..BEHIND });
    assert!(!blurs(&mut clear, here));
    let (mut said, _) = papered(|studio, server| {
        let win = studio.shows(server, 60, 40, CLEAR);
        let region = studio.desk.wire.id();
        let compositor = studio.desk.compositor;
        let wire = &mut studio.desk.wire;
        wire.send(compositor, 1, &words(&[region]));
        wire.send(region, 1, &words(&[0, 0, 30, 40]));
        wire.send(region, 1, &words(&[30, 0, 30, 40]));
        wire.send(win.surface, 4, &words(&[region]));
        wire.send(win.surface, 6, &[]);
    });
    said.blurs(BEHIND);
    assert!(!blurs(&mut said, here));
    said.next_round();
    said.blurs(Behind {
        opacity: 90,
        ..BEHIND
    });
    assert!(blurs(&mut said, here));
    let mut bare = stage(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
    });
    bare.blurs(BEHIND);
    assert!(!blurs(&mut bare, here));
}

#[test]
fn a_blurred_wallpaper_is_made_once_and_anew_only_when_the_wallpaper_changes() {
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    let (mut stage, faces) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
    });
    stage.blurs(BEHIND);
    let mut kept = Textures::default();
    let mut made = |stage: &mut Stage| {
        let server = &mut stage.server;
        let seen = onto_keeping::<_, GlesTexture>(gpu.renderer(), server, here, 3, &mut kept);
        let mut made: Vec<u32> = kept.blurs().iter().map(|made| made.tex_id()).collect();
        made.sort_unstable();
        (made, seen.at((LEFT + 5, TOP + 20, 1, 1)))
    };
    let (first, seen) = made(&mut stage);
    assert_eq!(first.len(), 1);
    assert!(is_nearly(seen, RED), "{seen:x}");
    for _ in 0..40 {
        assert_eq!(made(&mut stage), (first.clone(), seen));
    }
    papers(&mut stage._studio, faces, [BLUE, GREEN]);
    stage._studio.settles(&mut stage.server);
    let (second, seen) = made(&mut stage);
    assert_eq!(second.len(), 1);
    assert!(is_nearly(seen, BLUE), "{seen:x}");
    for size in 1..=12 {
        stage.next_round();
        stage.blurs(Behind { size, ..BEHIND });
        assert!(made(&mut stage).0.len() <= 8);
    }
    for _ in 0..20 {
        made(&mut stage);
    }
    assert_eq!(made(&mut stage).0.len(), 1);
    stage.next_round();
    stage.blurs(Behind { size: 0, ..BEHIND });
    for _ in 0..20 {
        made(&mut stage);
    }
    assert!(made(&mut stage).0.is_empty());
}

fn is_nearly(seen: u32, wanted: u32) -> bool {
    let off = |(seen, wanted): (i32, i32)| (seen - wanted).abs() <= 9;
    channels(seen).into_iter().zip(channels(wanted)).all(off)
}

#[test]
fn a_wallpaper_that_shows_another_part_of_its_picture_is_blurred_anew() {
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    let (mut stage, [whole, half]) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
    });
    stage.blurs(BEHIND);
    let studio = &mut stage._studio;
    let view = view(&mut studio.desk, &mut stage.server, half);
    let picture = studio.drawn_with(100, 50, |x, _| if x < 50 { RED } else { BLUE });
    studio.desk.wire.send(half, 1, &words(&[picture, 0, 0]));
    sized(&mut studio.desk, view, WIDE - EDGE, HIGH);
    let mut kept = Textures::default();
    for (from, color, blurs) in [(0.0, RED, 1), (50.0, BLUE, 2), (0.0, RED, 2)] {
        let studio = &mut stage._studio;
        part(&mut studio.desk, view, [from, 0.0, 50.0, 50.0]);
        studio.desk.wire.send(half, 6, &[]);
        studio.desk.wire.send(whole, 6, &[]);
        studio.settles(&mut stage.server);
        for _ in 0..2 {
            let server = &mut stage.server;
            let seen = onto_keeping::<_, GlesTexture>(gpu.renderer(), server, here, 3, &mut kept);
            assert_eq!(seen.at((EDGE + 60, TOP + 20, 1, 1)), color);
            let behind = seen.at((EDGE + 25, TOP + 20, 1, 1));
            assert!(is_nearly(behind, color), "{from}: {behind:x}");
        }
        assert_eq!(kept.blurs().len(), blurs);
    }
}

#[test]
fn a_blur_seen_only_in_the_round_corners_counts_as_drawn() {
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    for (at, size, joined) in [([LEFT, TOP], [16, 16], 4), ([-55, -35], [60, 40], 1)] {
        let (mut stage, _) = papered_at(at, |studio, server| {
            studio.shows(server, size[0], size[1], CLEAR);
        });
        stage.blurs(Behind {
            radius: 8,
            ..BEHIND
        });
        let mut kept = Textures::default();
        let drawn = drawn_on(&mut gpu, &mut stage, here, &mut kept);
        assert_eq!((drawn.pictures, drawn.refused), (3, None));
        assert_eq!(kept.corners().len(), joined);
        assert!(drawn.blurs, "{at:?}");
        let mut none = Textures::<GlesTexture>::without_corners();
        assert!(!drawn_on(&mut gpu, &mut stage, here, &mut none).blurs);
        stage.server.draws_effects(false);
        assert!(!drawn_on(&mut gpu, &mut stage, here, &mut kept).blurs);
    }
}

pub(super) const ADD: u32 = 1;
pub(super) const SUBTRACT: u32 = 2;

pub(super) type Parts<'a> = &'a [(u32, [u32; 4])];

pub(super) fn region(studio: &mut Studio, parts: Parts<'_>) -> u32 {
    let wire = &mut studio.desk.wire;
    let region = wire.id();
    wire.send(studio.desk.compositor, 1, &words(&[region]));
    for (kind, part) in parts {
        wire.send(region, *kind, &words(part));
    }
    region
}

fn says_opaque(studio: &mut Studio, surface: u32, parts: Parts<'_>) {
    let region = region(studio, parts);
    let wire = &mut studio.desk.wire;
    wire.send(surface, 4, &words(&[region]));
    wire.send(surface, 6, &[]);
}

const WHOLE: [u32; 4] = [0, 0, 60, 40];
const PART: [u32; 4] = [10, 5, 20, 20];

fn is_blurred_behind(onto: Onto, dress: impl FnOnce(&mut Studio, &mut Server, u32)) -> bool {
    let (mut stage, _) = papered(|studio, server| {
        let win = studio.window(server);
        dress(studio, server, win.surface);
    });
    stage.blurs(BEHIND);
    let mut kept = Textures::default();
    let drawn = drawn_on(&mut on_software(), &mut stage, onto, &mut kept);
    assert_eq!(kept.blurs().len(), usize::from(drawn.blurs));
    drawn.blurs
}

fn scaled(scale: f64) -> Onto {
    let long = |units: i32| (f64::from(units) * scale) as i32;
    Onto {
        scale,
        ..Onto::upright(long(WIDE), long(HIGH))
    }
}

fn dressed(studio: &mut Studio, surface: u32, own: Parts<'_>, child: Option<Parts<'_>>) {
    if let Some(parts) = child {
        let child = studio.child(surface, 10, 5, false);
        let picture = studio.painted(20, 20, CLEAR);
        studio.gives(child, picture);
        says_opaque(studio, child, parts);
    }
    let picture = studio.painted(60, 40, CLEAR);
    studio.gives(surface, picture);
    says_opaque(studio, surface, own);
}

#[test]
fn what_an_app_takes_out_of_its_opaque_region_and_puts_back_counts_in_order() {
    let hole = [(ADD, WHOLE), (SUBTRACT, PART)];
    let filled = [(ADD, WHOLE), (SUBTRACT, PART), (ADD, PART)];
    let mut strips = [(ADD, WHOLE); 33];
    for at in 0..16 {
        strips[at as usize] = (ADD, [at * 2, 0, 1, 40]);
        strips[at as usize + 16] = (ADD, [0, at * 2, 60, 1]);
    }
    let cases: [(Parts<'_>, bool); 9] = [
        (&[], true),
        (&[(ADD, WHOLE)], false),
        (&hole, true),
        (&filled, false),
        (&[(ADD, PART), (ADD, WHOLE), (SUBTRACT, PART)], true),
        (&[(SUBTRACT, PART), (ADD, WHOLE)], false),
        (&[(ADD, WHOLE); 64], false),
        (&[(ADD, WHOLE); 65], true),
        (&strips, false),
    ];
    for (own, blurred) in cases {
        for scale in [1.0, 1.25, 1.5] {
            let told = is_blurred_behind(scaled(scale), |studio, _, surface| {
                dressed(studio, surface, own, None);
            });
            assert_eq!(told, blurred, "{own:?} {scale}");
        }
    }
}

#[test]
fn an_opaque_part_of_a_window_covers_a_hole_in_the_part_below_it() {
    let own = [0, 0, 20, 20];
    let hole = [(ADD, WHOLE), (SUBTRACT, PART)];
    let mut most = [(ADD, WHOLE); 63];
    most[62] = (SUBTRACT, PART);
    let cases: [(Parts<'_>, Parts<'_>, bool); 6] = [
        (&hole, &[], true),
        (&hole, &[(ADD, [0, 0, 500, 500])], false),
        (&hole, &[(ADD, own), (SUBTRACT, [5, 5, 1, 1])], true),
        (&[(ADD, WHOLE)], &[(ADD, own), (SUBTRACT, own)], false),
        (&most, &[(ADD, own)], false),
        (&most, &[(ADD, own); 2], true),
    ];
    for (own, child, blurred) in cases {
        let told = is_blurred_behind(scaled(1.0), |studio, _, surface| {
            dressed(studio, surface, own, Some(child));
        });
        assert_eq!(told, blurred, "{own:?} {child:?}");
    }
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
            for (child, blurred) in [(own, false), ([0, 0, 20, 19], true)] {
                let told = is_blurred_behind(onto, |studio, _, surface| {
                    dressed(studio, surface, &hole, Some(&[(ADD, child)]));
                });
                assert_eq!(told, blurred, "{turn:?} {flipped} {child:?}");
            }
        }
    }
}

#[test]
fn a_part_of_a_turned_picture_covers_what_it_covers_on_the_screen() {
    for (hole, blurred) in [(PART, false), ([10, 5, 21, 20], true)] {
        let told = is_blurred_behind(scaled(1.0), |studio, _, surface| {
            let child = studio.child(surface, 10, 5, false);
            let picture = studio.laid_out(20, 20, 80, XRGB, RED);
            studio.gives(child, picture);
            studio.desk.wire.send(surface, 7, &words(&[1]));
            let picture = studio.painted(40, 60, CLEAR);
            studio.gives(surface, picture);
            says_opaque(studio, surface, &[(ADD, WHOLE), (SUBTRACT, hole)]);
        });
        assert_eq!(told, blurred, "{hole:?}");
    }
}

#[test]
fn what_blends_with_a_see_through_neighbour_is_not_covered() {
    for (scale, blurred) in [(1.0, false), (2.0, true)] {
        let told = is_blurred_behind(scaled(scale), |studio, _, surface| {
            let child = studio.child(surface, 30, 0, false);
            let picture = studio.laid_out(30, 40, 120, XRGB, RED);
            studio.gives(child, picture);
            let picture = studio.painted(60, 40, CLEAR);
            studio.gives(surface, picture);
            says_opaque(studio, surface, &[(ADD, [0, 0, 30, 40])]);
        });
        assert_eq!(told, blurred, "{scale}");
    }
}

#[test]
fn a_gap_that_rounding_leaves_between_two_opaque_parts_shows_the_blur() {
    let mut gpu = on_software();
    let (mut stage, _) = papered_at([73, TOP], |studio, server| {
        let win = studio.window(server);
        for (at, wide) in [(0, 29), (29, 31)] {
            let child = studio.child(win.surface, at, 0, false);
            let picture = studio.laid_out(wide, 40, wide * 4, XRGB, BLUE);
            studio.gives(child, picture);
        }
        let picture = studio.painted(60, 40, CLEAR);
        studio.gives(win.surface, picture);
        studio.shows(server, 60, 40, YELLOW);
    });
    stage.blurs(BEHIND);
    let mut kept = Textures::default();
    let whole = drawn_on(&mut gpu, &mut stage, scaled(1.0), &mut kept);
    assert!(!whole.blurs && kept.blurs().is_empty());
    let server = &mut stage.server;
    let onto = scaled(1.25);
    let seen = onto_keeping::<_, GlesTexture>(gpu.renderer(), server, onto, 6, &mut kept);
    assert_eq!(kept.blurs().len(), 1);
    for x in 120..135 {
        let color = seen.at((x, 60, 1, 1));
        let [red, green, blue] = channels(color);
        if x == 127 {
            assert!(red > 50 && green < 5 && blue > 50, "{color:x}");
        } else {
            assert_eq!(color, BLUE, "{x}");
        }
    }
}

#[test]
fn a_part_that_starts_between_two_pixels_of_its_picture_does_not_hide_the_blur() {
    let mut gpu = on_software();
    for (from, blurred) in [(0.0, false), (0.25, true)] {
        let (mut stage, _) = papered(|studio, server| {
            let win = studio.window(server);
            let child = studio.child(win.surface, 30, 0, false);
            let picture = studio.laid_out(30, 40, 120, XRGB, BLUE);
            studio.gives(child, picture);
            let view = view(&mut studio.desk, server, win.surface);
            part(&mut studio.desk, view, [from, 0.0, 120.0, 40.0]);
            sized(&mut studio.desk, view, 60, 40);
            let picture = studio.drawn_with(121, 40, |x, _| if x < 60 { GREEN } else { CLEAR });
            studio.gives(win.surface, picture);
            says_opaque(studio, win.surface, &[(ADD, [0, 0, 30, 40])]);
            studio.shows(server, 60, 40, YELLOW);
        });
        stage.blurs(BEHIND);
        let mut kept = Textures::default();
        let onto = scaled(2.0);
        let told = drawn_on(&mut gpu, &mut stage, onto, &mut kept);
        assert_eq!(told.blurs, blurred, "{from}");
        let server = &mut stage.server;
        let seen = onto_keeping::<_, GlesTexture>(gpu.renderer(), server, onto, 5, &mut kept);
        let color = seen.at((2 * LEFT + 59, 2 * TOP + 40, 1, 1));
        if blurred {
            let [red, green, blue] = channels(color);
            assert!(red > 20 && green < 200 && blue > 20, "{color:x}");
        } else {
            assert_eq!(color, GREEN);
        }
    }
}

#[test]
fn a_part_too_wide_to_be_placed_exactly_does_not_hide_the_blur() {
    for (own, blurred) in [([0, 0, 1 << 24, 40], true), ([0, 0, 1 << 28, 40], false)] {
        let told = is_blurred_behind(scaled(1.0), |studio, server, surface| {
            let child = studio.child(surface, -5_000_000, 0, false);
            let view = view(&mut studio.desk, server, child);
            sized(&mut studio.desk, view, 1 << 28, 40);
            let picture = studio.drawn_with(16, 40, |x, _| if x < 2 { GREEN } else { CLEAR });
            studio.gives(child, picture);
            says_opaque(studio, child, &[(ADD, own)]);
            let picture = studio.painted(60, 40, CLEAR);
            studio.gives(surface, picture);
        });
        assert_eq!(told, blurred, "{own:?}");
    }
}

#[test]
fn a_part_whose_picture_cannot_be_drawn_covers_nothing() {
    let mut gpu = on_software();
    for (stride, drawn) in [(240, 4), (242, 3)] {
        let (mut stage, _) = papered(|studio, server| {
            let win = studio.window(server);
            let child = studio.child(win.surface, 0, 0, false);
            let picture = studio.laid_out(60, 40, stride, XRGB, GREEN);
            studio.gives(child, picture);
            let picture = studio.painted(60, 40, CLEAR);
            studio.gives(win.surface, picture);
            studio.shows(server, 60, 40, YELLOW);
        });
        stage.blurs(BEHIND);
        let mut kept = Textures::default();
        let here = scaled(1.0);
        let told = drawn_on(&mut gpu, &mut stage, here, &mut kept);
        assert_eq!((told.blurs, told.pictures), (drawn == 3, drawn + 1));
        let server = &mut stage.server;
        let seen =
            onto_keeping::<_, GlesTexture>(gpu.renderer(), server, here, drawn + 1, &mut kept);
        let seen = seen.at((LEFT + 5, TOP + 20, 1, 1));
        assert!(
            is_nearly(seen, if drawn == 3 { RED } else { GREEN }),
            "{seen:x}"
        );
    }
}

#[test]
fn without_room_for_corners_the_blur_stays_off_the_round_corners() {
    let mut gpu = on_software();
    let mut stage = over_a_wallpaper(CLEAR);
    stage.blurs(BEHIND);
    let mut none = Textures::<GlesTexture>::without_corners();
    let told = drawn_on(&mut gpu, &mut stage, Onto::upright(WIDE, HIGH), &mut none);
    assert_eq!((told.pictures, told.refused), (3, None));
    assert!(told.blurs && none.corners().is_empty());
}

#[test]
fn the_cpu_and_a_window_over_its_whole_screen_blur_nothing() {
    let mut stage = over_a_wallpaper(CLEAR);
    stage.blurs(BEHIND);
    let mut cpu = PixmanRenderer::new().unwrap();
    let here = Onto::upright(WIDE, HIGH);
    let seen = onto_drawing::<_, Image<'static, 'static>>(&mut cpu, &mut stage.server, here, 3);
    assert_eq!(seen.at((EDGE - 1, TOP + 20, 1, 1)), RED);
    assert_eq!(seen.at((EDGE, TOP + 20, 1, 1)), BLUE);
    let (mut whole, _) = papered_at([0, 0], |studio, server| {
        studio.shows(server, WIDE as u32, HIGH as u32, CLEAR);
    });
    let pictures = |stage: &Stage| stage.server.pictures(Point { x: 0, y: 0 }).len();
    let before = pictures(&whole);
    whole.blurs(BEHIND);
    assert_eq!(pictures(&whole), before);
}

#[test]
fn shadows_and_corners_stay_when_only_the_blur_cannot_be_built() {
    let mut gpu = on_software_with(|gl| ready_with(gl, HALO_MAIN, "void main() { nothing"));
    assert!(gpu.plain().unwrap().starts_with("windows blur nothing"));
    assert!(gpu.renderer().cuts() && !gpu.renderer().smears());
    let (mut stage, _) = papered(|studio, server| {
        studio.shows(server, 60, 40, CLEAR);
        studio.shows(server, 50, 60, YELLOW);
    });
    let shadow = words(&[12, GREEN, 0, 0]);
    let window = stage.window;
    stage.wm.wire.send(window, SET_SHADOW, &shadow);
    stage.wm.wire.send(window, SET_REAL_BLUR, &words(&[1]));
    stage.blurs(BEHIND);
    let onto = Onto::upright(WIDE, HIGH);
    let mut kept = Textures::default();
    let drawn = drawn_on(&mut gpu, &mut stage, onto, &mut kept);
    assert!(drawn.halos && !drawn.blurs && !drawn.real_blurs);
    assert_eq!((kept.blurs().len(), kept.canvases().len()), (0, 0));
}

#[test]
fn a_blur_over_64_lets_the_window_manager_go_and_blurs_end_with_it() {
    let mut stage = over_a_wallpaper(CLEAR);
    stage.blurs(BEHIND);
    assert_eq!(stage.server.windows().looks(stage.id).blur, 8);
    stage.wm.finish(&mut stage.server, STOP);
    hears_all(&mut stage.server);
    assert_eq!(stage.server.windows().looks(stage.id).blur, 0);
    let mut stage = over_a_wallpaper(CLEAR);
    let asked = words(&[65]);
    stage.wm.wire.send(stage.window, SET_WALLPAPER_BLUR, &asked);
    hears_all(&mut stage.server);
    let _ = stage.server.flush();
    let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
    assert_eq!(told, Some(INVALID_BLUR));
}

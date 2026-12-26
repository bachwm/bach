use std::collections::HashSet;

use bach_model::{Point, Turn, WindowId};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Frame, Offscreen, Renderer};
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use super::drawing::{BLUE, GREEN, Onscreen, RED, Studio, on_software, onto, onto_by, screen};
use super::drawn::{Drawn, Onto};
use super::lifecycle::server;
use super::managers::{
    MANAGE_DIRTY, MANAGE_FINISH, OUTPUT, RENDER_FINISH, SET_POSITION, WINDOW, Wm,
};
use super::rounded::{Look, Round};
use super::wire::{error, hears_all, words};
use super::*;
use crate::counter;

const STOP: u32 = 0;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const SET_GRADIENT_BORDER: u32 = 18;
const INVALID_BORDER: u32 = 10;
const INVALID_CORNERS: u32 = 12;
pub(super) const WIDE: i32 = 200;
pub(super) const HIGH: i32 = 100;
const DARK: u32 = 0xff00_0000;

pub(super) struct Stage {
    pub(super) server: Server,
    pub(super) _studio: Studio,
    pub(super) wm: Wm,
    pub(super) window: u32,
    pub(super) windows: Vec<u32>,
    pub(super) output: u32,
    pub(super) id: WindowId,
    pub(super) node: Option<u32>,
}

pub(super) fn stage(dress: impl FnOnce(&mut Studio, &mut Server)) -> Stage {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    dress(&mut studio, &mut server);
    studio.settles(&mut server);
    let id = server.windows().stack()[0].id;
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    let window = windows[0];
    let output = wm.made(&heard, OUTPUT)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    Stage {
        server,
        _studio: studio,
        wm,
        window,
        windows,
        output,
        id,
        node: None,
    }
}

pub(super) fn red_window(width: u32, height: u32) -> Stage {
    stage(|studio, server| {
        studio.shows(server, width, height, RED);
    })
}

impl Stage {
    pub(super) fn asks(&mut self, radius: u32, border: u32) {
        let border = words(&[border, GREEN, GREEN]);
        self.wm.wire.send(self.window, SET_BORDER, &border);
        self.asks_corners(radius);
    }

    fn asks_corners(&mut self, radius: u32) {
        self.wm
            .wire
            .send(self.window, SET_CORNERS, &words(&[radius]));
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }

    pub(super) fn next_round(&mut self) {
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
    }

    fn fades(&mut self, radius: u32, width: u32, angle: u32) {
        let border = words(&[width, GREEN, BLUE, GREEN, BLUE, angle]);
        self.wm.wire.send(self.window, SET_GRADIENT_BORDER, &border);
        self.asks_corners(radius);
    }

    pub(super) fn area(&self, scale: f64) -> [f64; 4] {
        let drawn = self.server.windows().drawn()[0];
        let (x, y) = (f64::from(drawn.at.x), f64::from(drawn.at.y));
        let (wide, high) = (f64::from(drawn.size.width), f64::from(drawn.size.height));
        [x, y, wide, high].map(|units| (units * scale).round())
    }

    pub(super) fn by_the_gpu(&mut self, onto: Onto) -> Onscreen {
        let mut gpu = on_software();
        assert_eq!(gpu.plain(), None);
        onto_by::<_, GlesTexture>(gpu.renderer(), &mut self.server, onto)
    }
}

pub(super) fn part_inside([left, top, wide, high]: [f64; 4], radius: f64, x: i32, y: i32) -> f64 {
    const STEPS: u32 = 16;
    let mut inside = 0;
    for down in 0..STEPS {
        for across in 0..STEPS {
            let step = |at: i32, by: u32| f64::from(at) + (f64::from(by) + 0.5) / f64::from(STEPS);
            let (px, py) = (step(x, across) - left, step(y, down) - top);
            if px < 0.0 || py < 0.0 || px > wide || py > high {
                continue;
            }
            let past = |at: f64, side: f64| (radius - at).max(at - (side - radius)).max(0.0);
            let (dx, dy) = (past(px, wide), past(py, high));
            inside += u32::from(dx * dx + dy * dy <= radius * radius);
        }
    }
    f64::from(inside) / f64::from(STEPS * STEPS)
}

pub(super) fn channels(color: u32) -> [i32; 3] {
    let [blue, green, red, _] = color.to_le_bytes();
    [red, green, blue].map(i32::from)
}

fn looks_round(
    seen: impl Fn(i32, i32) -> u32,
    room: (i32, i32),
    window: [f64; 4],
    bend: (f64, f64),
) {
    looks_round_in(seen, room, window, bend, [1.0, 0.0, 0.0]);
}

fn looks_round_in(
    seen: impl Fn(i32, i32) -> u32,
    (wide, high): (i32, i32),
    window: [f64; 4],
    (radius, thick): (f64, f64),
    fill: [f64; 3],
) {
    let [left, top, across, down] = window;
    let around = [
        left - thick,
        top - thick,
        across + 2.0 * thick,
        down + 2.0 * thick,
    ];
    let mut cut = 0;
    for y in 0..high {
        for x in 0..wide {
            let part = part_inside(window, radius, x, y);
            let whole = part_inside(around, radius + thick, x, y);
            let told = channels(seen(x, y));
            let rim = [0.0, (whole - part).max(0.0), 0.0];
            for ((told, fill), rim) in told.into_iter().zip(fill).zip(rim) {
                let off = f64::from(told) - (fill * part + rim) * 255.0;
                assert!(
                    off.abs() < 26.0,
                    "{x} {y}: {told}, off by {off} with {part} of {whole} inside"
                );
            }
            cut += u32::from(part > 0.05 && part < 0.95);
        }
    }
    assert!(cut >= 8, "only {cut} pixels lie on a corner's edge");
}

#[test]
fn the_gpu_cuts_a_window_s_corners_and_its_border_follows_them() {
    let mut stage = red_window(60, 40);
    stage.asks(8, 3);
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let long = |units: i32| (f64::from(units) * scale).round() as i32;
        let (wide, high) = (long(WIDE), long(HIGH));
        let seen = stage.by_the_gpu(Onto {
            scale,
            ..Onto::upright(wide, high)
        });
        looks_round(
            |x, y| seen.at((x, y, 1, 1)),
            (wide, high),
            stage.area(scale),
            (8.0 * scale, (3.0 * scale).round()),
        );
    }
}

fn fades(
    seen: impl Fn(i32, i32) -> u32,
    window: [f64; 4],
    (radius, thick): (f64, f64),
    angle: f64,
) {
    let [left, top, across, down] = window;
    let around = [
        left - thick,
        top - thick,
        across + 2.0 * thick,
        down + 2.0 * thick,
    ];
    let reach = if radius > 0.0 { radius + thick } else { 0.0 };
    let way = (angle.to_radians().cos(), angle.to_radians().sin());
    let along = |x: f64, y: f64| x * way.0 + y * way.1;
    let far = [
        along(around[0], around[1]),
        along(around[0] + around[2], around[1]),
        along(around[0], around[1] + around[3]),
        along(around[0] + around[2], around[1] + around[3]),
    ];
    let first = far.into_iter().fold(f64::INFINITY, f64::min);
    let last = far.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (mut early, mut late) = (0, 0);
    let (mut looked, mut least, mut most) = (0, 1.0_f64, 0.0_f64);
    for y in around[1] as i32..(around[1] + around[3]) as i32 {
        for x in around[0] as i32..(around[0] + around[2]) as i32 {
            let whole = part_inside(around, reach, x, y);
            let inside = part_inside(window, radius, x, y);
            if whole < 1.0 || inside == 1.0 {
                continue;
            }
            let part = (along(f64::from(x) + 0.5, f64::from(y) + 0.5) - first) / (last - first);
            let [r, g, b] = channels(seen(x, y));
            let near = |told: i32, wanted: f64| {
                let most = if inside > 0.0 { 26.0 } else { 4.0 };
                (f64::from(told) - wanted * 255.0).abs() < most
            };
            let rim = 1.0 - inside;
            assert!(
                near(r, inside) && near(g, rim * (1.0 - part)) && near(b, rim * part),
                "{x} {y} at {angle}: {r} {g} {b}, wanted {part} of the way"
            );
            if inside > 0.0 {
                early += u32::from(rim > 0.3 && part < 0.2);
                late += u32::from(rim > 0.3 && part > 0.8);
                continue;
            }
            looked += 1;
            least = least.min(part);
            most = most.max(part);
        }
    }
    assert!(
        looked > 500 && least < 0.2 && most > 0.8,
        "{looked} {least} {most}"
    );
    let shares = radius == 0.0 || (early > 0 && late > 0);
    assert!(shares, "{early} {late} at {angle}");
}

#[test]
fn a_border_fades_along_its_angle_on_every_screen() {
    let mut stage = red_window(60, 40);
    for (radius, angle) in [(8, 0), (8, 45), (0, 45), (8, 90), (8, 200), (0, 300)] {
        stage.fades(radius, 8, angle);
        stage.next_round();
        for scale in [1.0, 1.5] {
            let long = |units: i32| (f64::from(units) * scale).round() as i32;
            let (wide, high) = (long(WIDE), long(HIGH));
            for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
                for flipped in [false, true] {
                    let (width, height) = match turn {
                        Turn::Right | Turn::Left => (high, wide),
                        _ => (wide, high),
                    };
                    let seen = stage.by_the_gpu(Onto {
                        turn,
                        flipped,
                        scale,
                        ..Onto::upright(width, height)
                    });
                    let on_the_glass = |x: i32, y: i32| {
                        let x = if flipped { wide - 1 - x } else { x };
                        seen.at(counter::onto_the_screen((x, y, 1, 1), turn, width, height))
                    };
                    fades(
                        on_the_glass,
                        stage.area(scale),
                        (f64::from(radius) * scale, 8.0 * scale),
                        f64::from(angle),
                    );
                }
            }
        }
    }
}

#[test]
fn the_cpu_draws_a_fading_border_in_its_first_colour() {
    let mut stage = red_window(60, 40);
    stage.fades(8, 3, 45);
    let [left, top, across, down] = stage.area(1.0).map(|length| length as i32);
    let seen = onto(&mut stage.server, Onto::upright(WIDE, HIGH));
    for (x, y) in [
        (left - 3, top - 3),
        (left + across + 2, top - 3),
        (left - 3, top + down + 2),
        (left + across + 2, top + down + 2),
    ] {
        assert_eq!(seen.at((x, y, 1, 1)), GREEN, "{x} {y}");
    }
}

#[test]
fn a_plain_border_replaces_a_fading_one() {
    let mut stage = red_window(60, 40);
    stage.fades(8, 3, 359);
    stage.next_round();
    stage.asks(8, 3);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    looks_round(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        stage.area(1.0),
        (8.0, 3.0),
    );
}

#[test]
fn a_gradient_that_turns_all_the_way_round_lets_the_window_manager_go() {
    let mut stage = red_window(60, 40);
    let border = words(&[3, GREEN, BLUE, GREEN, BLUE, 360]);
    stage
        .wm
        .wire
        .send(stage.window, SET_GRADIENT_BORDER, &border);
    hears_all(&mut stage.server);
    let _ = stage.server.flush();
    let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
    assert_eq!(told, Some(INVALID_BORDER));
}

#[test]
fn corners_without_a_border_show_what_lies_behind() {
    let mut stage = red_window(60, 40);
    stage.asks(12, 0);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    looks_round(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        stage.area(1.0),
        (12.0, 0.0),
    );
}

#[test]
fn a_radius_over_half_the_window_counts_as_half() {
    let mut stage = red_window(40, 20);
    stage.asks(64, 2);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    looks_round(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        stage.area(1.0),
        (10.0, 2.0),
    );
}

#[test]
fn corners_are_round_on_turned_and_flipped_screens() {
    let mut stage = red_window(60, 40);
    let node = stage.wm.node(stage.window);
    stage.wm.wire.send(node, SET_POSITION, &words(&[13, 9]));
    stage.asks(8, 3);
    let window = stage.area(1.0);
    assert_eq!(window, [13.0, 9.0, 60.0, 40.0]);
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let on_its_side = matches!(turn, Turn::Right | Turn::Left);
            let (width, height) = if on_its_side {
                (HIGH, WIDE)
            } else {
                (WIDE, HIGH)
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
            looks_round(on_the_glass, (WIDE, HIGH), window, (8.0, 3.0));
        }
    }
}

#[test]
fn corners_are_round_in_a_frame_drawn_from_the_bottom_up() {
    from_the_bottom_up(red_window(60, 31));
    from_the_bottom_up(in_two_parts(BLUE, RED, (0, 0), (60, 40)));
}

fn from_the_bottom_up(mut stage: Stage) {
    stage.asks(8, 3);
    let pictures = stage.server.pictures(Point { x: 0, y: 0 });
    let mut gpu = on_software();
    let renderer: &mut GlesRenderer = gpu.renderer();
    let onto = Onto::upright(WIDE, HIGH);
    let (ready, _) = imported(renderer, &pictures, &mut Textures::default(), &onto);
    let room = Size::<i32, Buffer>::from((WIDE, HIGH));
    let size = Size::<i32, Physical>::from((WIDE, HIGH));
    let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let mut target = renderer.bind(&mut texture).unwrap();
    {
        let mut frame = renderer
            .render(&mut target, size, Transform::Flipped180)
            .unwrap();
        frame
            .clear(Color32F::BLACK, &[Rectangle::from_size(size)])
            .unwrap();
        shows::<GlesRenderer>(&mut frame, &ready, onto).unwrap();
        let _ = frame.finish().unwrap();
    }
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(room), Fourcc::Abgr8888)
        .unwrap();
    let pixels = renderer.map_texture(&mapping).unwrap();
    looks_round(
        |x, y| {
            let at = usize::try_from(((HIGH - 1 - y) * WIDE + x) * 4).unwrap();
            let [red, green, blue, alpha] = pixels[at..at + 4].try_into().unwrap();
            u32::from_be_bytes([alpha, red, green, blue])
        },
        (WIDE, HIGH),
        stage.area(1.0),
        (8.0, 3.0),
    );
}

#[test]
fn the_cpu_draws_square_corners_and_a_whole_border() {
    let mut stage = red_window(60, 40);
    stage.asks(8, 3);
    let [left, top, ..] = stage.area(1.0).map(|length| length as i32);
    let seen = onto(&mut stage.server, Onto::upright(WIDE, HIGH));
    assert_eq!(seen.at((left, top, 1, 1)), RED);
    assert_eq!(seen.at((left - 3, top - 3, 1, 1)), GREEN);
}

#[test]
fn a_window_over_its_whole_screen_keeps_its_corners() {
    let mut stage = red_window(WIDE as u32, HIGH as u32);
    stage.asks(20, 0);
    assert_eq!(stage.server.windows().looks(stage.id).corners, 20);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    for (x, y) in [
        (0, 0),
        (WIDE - 1, 0),
        (0, HIGH - 1),
        (WIDE - 1, HIGH - 1),
        (WIDE / 2, HIGH / 2),
    ] {
        assert_eq!(seen.at((x, y, 1, 1)), RED, "{x} {y}");
    }
}

#[test]
fn what_an_app_draws_around_its_window_is_cut_with_the_corners() {
    let mut stage = stage(|studio, server| {
        let win = studio.window(server);
        studio.desk.wire.send(win.xdg, 3, &words(&[10, 10, 60, 40]));
        let buffer = studio.painted(80, 60, RED);
        studio.gives(win.surface, buffer);
    });
    let [left, top, ..] = stage.area(1.0).map(|length| length as i32);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    assert_eq!(seen.at((left - 5, top - 5, 1, 1)), RED);
    stage.asks(8, 0);
    let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
    looks_round(
        |x, y| seen.at((x, y, 1, 1)),
        (WIDE, HIGH),
        stage.area(1.0),
        (8.0, 0.0),
    );
}

#[test]
fn a_part_the_app_draws_in_a_surface_of_its_own_is_cut_too() {
    let mut inner = 0;
    let mut stage = stage(|studio, server| {
        let win = studio.window(server);
        inner = studio.child(win.surface, 0, 0, false);
        let blue = studio.painted(20, 20, BLUE);
        studio.gives(inner, blue);
        let red = studio.painted(60, 40, RED);
        studio.gives(win.surface, red);
    });
    stage.asks(10, 0);
    let [left, top, ..] = stage.area(1.0).map(|length| length as i32);
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    let seen = drawing::onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut stage.server, onto, 2);
    assert_eq!(seen.at((left, top, 1, 1)), DARK);
    assert_eq!(seen.at((left + 10, top + 10, 1, 1)), BLUE);
}

pub(super) fn drawn_on(
    gpu: &mut crate::backend::gpu::Drawing,
    stage: &mut Stage,
    onto: Onto,
    kept: &mut Textures<GlesTexture>,
) -> Drawn {
    let (_, drawn) = drawn_without(gpu, &stage.server, onto, kept, None).unwrap();
    let each: HashSet<&ObjectId> = drawn.shown.iter().collect();
    assert_eq!(each.len(), drawn.pictures);
    drawn
}

fn drawn_without(
    gpu: &mut crate::backend::gpu::Drawing,
    server: &Server,
    onto: Onto,
    kept: &mut Textures<GlesTexture>,
    left_out: Option<usize>,
) -> Option<(Option<Rectangle<i32, Physical>>, Drawn)> {
    let pictures = server.pictures(Point { x: 0, y: 0 });
    let renderer: &mut GlesRenderer = gpu.renderer();
    let (mut ready, _) = imported(renderer, &pictures, kept, &onto);
    let left_out = match left_out {
        Some(left_out) if left_out < ready.len() => ready.remove(left_out).made_for(),
        Some(_) => return None,
        None => None,
    };
    let room = Size::<i32, Buffer>::from((onto.width, onto.height));
    let size = Size::<i32, Physical>::from((onto.width, onto.height));
    let mut texture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let mut target = renderer.bind(&mut texture).unwrap();
    let mut frame = renderer
        .render(&mut target, size, Transform::Normal)
        .unwrap();
    let drawn = shows::<GlesRenderer>(&mut frame, &ready, onto).unwrap();
    let _ = frame.finish().unwrap();
    Some((left_out, drawn))
}

pub(super) type Missing = (Option<Rectangle<i32, Physical>>, Vec<u32>);

pub(super) fn missing_without_each(server: &Server, surfaces: &[u32]) -> Vec<Missing> {
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    let mut kept = Textures::default();
    let mut missing = |left_out| {
        let (left_out, drawn) = drawn_without(&mut gpu, server, onto, &mut kept, left_out)?;
        let seen: HashSet<u32> = drawn.shown.iter().map(ObjectId::protocol_id).collect();
        let missing = surfaces.iter().filter(|surface| !seen.contains(surface));
        Some((left_out, missing.copied().collect::<Vec<u32>>()))
    };
    assert_eq!(missing(None), Some((None, Vec::new())));
    let each = (0..).map_while(|index| missing(Some(index)));
    each.filter(|(_, missing)| !missing.is_empty()).collect()
}

pub(super) fn bottom_right([left, top]: [i32; 2], side: i32) -> Option<Rectangle<i32, Physical>> {
    let corner = (left + 60 - side, top + 40 - side);
    Some(Rectangle::new(corner.into(), (side, side).into()))
}

pub(super) fn with_a_part_in_one_corner(studio: &mut Studio, server: &mut Server) -> [u32; 2] {
    let win = studio.window(server);
    let part = studio.child(win.surface, 52, 32, false);
    let blue = studio.painted(8, 8, BLUE);
    studio.gives(part, blue);
    let red = studio.painted(60, 40, RED);
    studio.gives(win.surface, red);
    [win.surface, part]
}

#[test]
fn a_part_that_lies_in_one_corner_is_shown_only_with_the_picture_of_that_corner() {
    let mut own = [0; 2];
    let mut stage = stage(|studio, server| own = with_a_part_in_one_corner(studio, server));
    stage.asks(12, 0);
    let missing = missing_without_each(&stage.server, &own);
    let [left, top, ..] = stage.area(1.0).map(|length| length as i32);
    assert_eq!(missing, [(bottom_right([left, top], 12), vec![own[1]])]);
}

#[test]
fn two_shapes_meet_exactly_where_a_pixel_shows_both() {
    let shape = |x, y, w, h, radius| Round {
        area: Rectangle::new((x, y).into(), (w, h).into()),
        radius,
        look: Look::PLAIN,
    };
    let share = |of: &Round, x: i32, y: i32| {
        let Rectangle { loc, size } = of.area.to_f64();
        let past = |at: i32, from: f64, long: f64| {
            (f64::from(at) + 0.5 - from - long / 2.0).abs() - long / 2.0 + of.radius
        };
        let (across, down) = (past(x, loc.x, size.w), past(y, loc.y, size.h));
        let beyond = across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - of.radius;
        (0.5 - beyond).clamp(0.0, 1.0)
    };
    let within = Rectangle::new((0, 0).into(), (60, 50).into());
    let mut met = [0; 2];
    for (wide, high) in [(20, 16), (21, 17), (3, 30), (1, 1)] {
        for radii in [(0.0, 0.0), (0.0, 7.5), (6.0, 8.0), (10.5, 0.4)] {
            for x in 0..34 {
                for y in 0..30 {
                    let half = f64::from(wide.min(high)) / 2.0;
                    let one = shape(30, 25, 21, 21, radii.0);
                    let other = shape(x, y, wide, high, f64::min(radii.1, half));
                    let shown = (0..50).any(|y| {
                        (0..60).any(|x| share(&one, x, y) >= 0.002 && share(&other, x, y) >= 0.002)
                    });
                    assert_eq!(one.meets(&other, within), shown, "{one:?} {other:?}");
                    met[usize::from(shown)] += 1;
                }
            }
        }
    }
    assert!(met.iter().all(|count| *count > 1000), "{met:?}");
    let (one, other) = (shape(0, 0, 20, 20, 5.0), shape(10, 10, 20, 20, 5.0));
    let apart = Rectangle::new((0, 0).into(), (10, 20).into());
    assert!(!one.meets(&other, apart));
}

#[test]
fn only_what_is_seen_of_a_cut_window_is_counted_as_drawn() {
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    for (at, size, border, drawn) in [
        ((70, 0), (10, 10), 0, 1),
        ((70, 0), (10, 10), 3, 1),
        ((0, 0), (5, 5), 0, 2),
        ((55, 35), (30, 30), 0, 2),
        ((20, 10), (10, 10), 0, 2),
        ((400, 0), (10, 10), 0, 1),
    ] {
        let mut stage = in_two_parts(RED, BLUE, at, size);
        stage.asks(10, border);
        let mut kept = Textures::default();
        let told = drawn_on(&mut gpu, &mut stage, onto, &mut kept);
        let joined = matches!(at, (0, 0) | (55, 35));
        assert_eq!(kept.corners().len(), if joined { 4 } else { 0 }, "{at:?}");
        assert_eq!((told.pictures, told.refused), (drawn, None), "{at:?}");
    }
}

#[test]
fn the_pictures_of_corners_are_used_again_whichever_screen_was_drawn_between() {
    let mut stage = in_two_parts(RED, BLUE, (0, 0), (60, 40));
    stage.asks(10, 0);
    let mut gpu = on_software();
    let here = Onto::upright(WIDE, HIGH);
    let elsewhere = Onto::upright(10, 5);
    let mirror = Onto { scale: 2.0, ..here };
    let mut kept = Textures::default();
    let ids = |kept: &Textures<GlesTexture>| -> Vec<u32> {
        let mut ids: Vec<u32> = kept
            .corners()
            .iter()
            .map(|corner| corner.tex_id())
            .collect();
        ids.sort_unstable();
        ids
    };
    drawn_on(&mut gpu, &mut stage, here, &mut kept);
    let first = ids(&kept);
    assert_eq!(first.len(), 4);
    drawn_on(&mut gpu, &mut stage, elsewhere, &mut kept);
    drawn_on(&mut gpu, &mut stage, here, &mut kept);
    assert_eq!(ids(&kept), first);
    drawn_on(&mut gpu, &mut stage, mirror, &mut kept);
    let both = ids(&kept);
    assert!(both.len() > first.len() && first.iter().all(|id| both.contains(id)));
    drawn_on(&mut gpu, &mut stage, here, &mut kept);
    drawn_on(&mut gpu, &mut stage, mirror, &mut kept);
    assert_eq!(ids(&kept), both);
    for _ in 0..17 {
        drawn_on(&mut gpu, &mut stage, elsewhere, &mut kept);
    }
    assert_eq!(kept.corner_pixels(), 0);
}

#[test]
fn the_pictures_of_corners_have_a_limit_and_make_room_when_they_go() {
    use super::edged::Spares;
    let corner = Rectangle::<i32, Physical>::from_size((512, 512).into());
    let other = Rectangle::<i32, Physical>::from_size((256, 1024).into());
    let mut spares = Spares::default();
    spares.next_draw();
    for id in 0..32 {
        assert!(spares.has_room_for(&[corner]));
        assert_eq!(spares.takes(corner.size), None);
        spares.keeps(id, corner.size);
    }
    assert_eq!(spares.room(), 8 << 20);
    assert!(!spares.has_room_for(&[corner]));
    spares.next_draw();
    assert!(spares.has_room_for(&[corner; 32]) && !spares.has_room_for(&[corner; 33]));
    assert!(spares.takes(corner.size).is_some());
    spares.keeps(100, corner.size);
    assert_eq!(spares.takes(other.size), None);
    spares.keeps(101, other.size);
    assert_eq!(spares.room(), 8 << 20);
}

fn in_two_parts(low: u32, high: u32, at: (i32, i32), size: (u32, u32)) -> Stage {
    let mut stage = stage(|studio, server| {
        let win = studio.window(server);
        let inner = studio.child(win.surface, at.0, at.1, false);
        let upper = studio.painted(size.0, size.1, high);
        studio.gives(inner, upper);
        let lower = studio.painted(60, 40, low);
        studio.gives(win.surface, lower);
    });
    let node = stage.wm.node(stage.window);
    stage.wm.wire.send(node, SET_POSITION, &words(&[13, 9]));
    stage
}

#[test]
fn what_an_app_covers_with_another_part_does_not_shine_through_at_a_corner() {
    for border in [0, 3] {
        let mut stage = in_two_parts(BLUE, RED, (0, 0), (60, 40));
        stage.asks(10, border);
        for turn in [Turn::Upright, Turn::Right] {
            let (width, height) = match turn {
                Turn::Right => (HIGH, WIDE),
                _ => (WIDE, HIGH),
            };
            let onto = Onto {
                turn,
                ..Onto::upright(width, height)
            };
            let mut gpu = on_software();
            let seen =
                drawing::onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut stage.server, onto, 2);
            looks_round(
                |x, y| seen.at(counter::onto_the_screen((x, y, 1, 1), turn, width, height)),
                (WIDE, HIGH),
                stage.area(1.0),
                (10.0, f64::from(border)),
            );
        }
    }
}

#[test]
fn a_part_that_ends_inside_a_corner_leaves_the_rest_to_the_part_below() {
    two_parts_look_right((3, 2), (50, 30));
}

#[test]
fn a_part_that_reaches_no_corner_is_drawn_whole() {
    two_parts_look_right((20, 10), (10, 10));
}

fn two_parts_look_right((left, top): (i32, i32), (wide, high): (i32, i32)) {
    let size = (wide.cast_unsigned(), high.cast_unsigned());
    let mut stage = in_two_parts(RED, BLUE, (left, top), size);
    stage.asks(10, 0);
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    let seen = drawing::onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut stage.server, onto, 2);
    let window = stage.area(1.0);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let part = part_inside(window, 10.0, x, y);
            let (across, down) = (x - 13 - left, y - 9 - top);
            let upper = (0..wide).contains(&across) && (0..high).contains(&down);
            let wanted = if upper {
                [0.0, 0.0, part]
            } else {
                [part, 0.0, 0.0]
            };
            for (told, wanted) in channels(seen.at((x, y, 1, 1))).into_iter().zip(wanted) {
                let off = f64::from(told) - wanted * 255.0;
                assert!(off.abs() < 26.0, "{x} {y}: off by {off}");
            }
        }
    }
}

#[test]
fn a_see_through_window_does_not_show_its_border_inside_its_corner() {
    const HALF_RED: u32 = 0x8080_0000;
    let half = 128.0 / 255.0;
    for (color, fill) in [(HALF_RED, half), (0, 0.0)] {
        let mut stage = stage(|studio, server| {
            studio.shows(server, 60, 40, color);
        });
        stage.asks(8, 3);
        let seen = stage.by_the_gpu(Onto::upright(WIDE, HIGH));
        looks_round_in(
            |x, y| seen.at((x, y, 1, 1)),
            (WIDE, HIGH),
            stage.area(1.0),
            (8.0, 3.0),
            [fill, 0.0, 0.0],
        );
    }
}

#[test]
fn corners_over_64_let_the_window_manager_go_and_corners_end_with_it() {
    let mut stage = red_window(60, 40);
    stage.asks(64, 0);
    assert_eq!(stage.server.windows().looks(stage.id).corners, 64);
    stage.wm.finish(&mut stage.server, STOP);
    hears_all(&mut stage.server);
    assert_eq!(stage.server.windows().looks(stage.id).corners, 0);

    let mut stage = red_window(60, 40);
    stage.wm.wire.send(stage.window, SET_CORNERS, &words(&[65]));
    hears_all(&mut stage.server);
    let _ = stage.server.flush();
    let told = error(&stage.wm.wire.ended().0).map(|(code, _)| code);
    assert_eq!(told, Some(INVALID_CORNERS));
}

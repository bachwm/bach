use bach_model::{PlaceId, Point, Size, Spot, Turn};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Frame, Offscreen, Renderer};
use smithay::input::pointer::CursorImageStatus;
use smithay::reexports::pixman::Image;

use super::cursors::{cursor_surface, entered_with, set_cursor};
use super::drawing::{Studio, on_software, onto, onto_counting, onto_drawing, screen};
use super::drawn::Onto;
use super::hands::Hand;
use super::lifecycle::server;
use super::locking::{self, Locker, locking};
use super::outputs::Lit;
use super::outputs::tests::lit;
use super::toplevels::{App, events, name};
use super::wire::{Desk, answered, error, hears_all, word, words};
use super::*;

const VIEWPORT_EXISTS: u32 = 0;
const SCALE_EXISTS: u32 = 0;
const BAD_VALUE: u32 = 0;
const BAD_SIZE: u32 = 1;
const OUT_OF_BUFFER: u32 = 2;
const NO_SURFACE: u32 = 3;
const WRONG_SIZE: u32 = 2;
const RED: u32 = 0xffff_0000;
const GREEN: u32 = 0xff00_ff00;
const BLUE: u32 = 0xff00_00ff;
const YELLOW: u32 = 0xffff_ff00;
const WIDE: i32 = 200;
const HIGH: i32 = 100;

pub(super) fn view(desk: &mut Desk, server: &mut Server, surface: u32) -> u32 {
    let door = desk.door(server, "wp_viewporter", 1);
    let view = desk.wire.id();
    desk.wire.send(door, 1, &words(&[view, surface]));
    view
}

pub(super) fn part(desk: &mut Desk, view: u32, part: [f64; 4]) {
    let fixed = part.map(|units| ((units * 256.0) as i32).cast_unsigned());
    desk.wire.send(view, 1, &words(&fixed));
}

pub(super) fn sized(desk: &mut Desk, view: u32, width: i32, height: i32) {
    desk.wire.send(
        view,
        2,
        &words(&[width.cast_unsigned(), height.cast_unsigned()]),
    );
}

fn at_scale(scale: f64, turn: Turn) -> Onto {
    let (width, height) = match turn {
        Turn::Upright | Turn::UpsideDown => (WIDE, HIGH),
        Turn::Left | Turn::Right => (HIGH, WIDE),
    };
    Onto {
        scale,
        turn,
        ..Onto::upright(
            (f64::from(width) * scale) as i32,
            (f64::from(height) * scale) as i32,
        )
    }
}

fn own_color(x: u32, y: u32) -> u32 {
    0xff00_005a | (x << 16) | (y << 8)
}

fn told(events_heard: &[u8], object: u32) -> Vec<u32> {
    events(events_heard)
        .into_iter()
        .filter(|(from, opcode, _)| *from == object && *opcode == 0)
        .map(|(_, _, body)| word(&body, 0))
        .collect()
}

fn scaling(desk: &mut Desk, server: &mut Server) -> u32 {
    desk.door(server, "wp_fractional_scale_manager_v1", 1)
}

fn scales(desk: &mut Desk, door: u32, surface: u32) -> u32 {
    let scale = desk.wire.id();
    desk.wire.send(door, 1, &words(&[scale, surface]));
    scale
}

#[test]
fn a_picture_made_for_a_screen_of_scale_one_and_a_half_is_shown_pixel_for_pixel() {
    let mut gpu = on_software();
    for (scale, units) in [
        (1.5, (20, 10)),
        (1.5, (21, 11)),
        (1.5, (22, 13)),
        (1.25, (21, 11)),
        (1.25, (23, 14)),
        (1.75, (25, 17)),
    ] {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        let view = view(&mut studio.desk, &mut server, win.surface);
        sized(&mut studio.desk, view, units.0, units.1);
        let made = |units: i32| (f64::from(units) * scale).round() as u32;
        let (wide, high) = (made(units.0), made(units.1));
        let buffer = studio.drawn_with(wide, high, own_color);
        studio.gives(win.surface, buffer);
        studio.settles(&mut server);
        let spot = server.windows().drawn()[0];
        assert_eq!(
            (spot.size.width, spot.size.height),
            (units.0 as u32, units.1 as u32)
        );
        let left = (f64::from(spot.at.x) * scale).round() as i32;
        let top = (f64::from(spot.at.y) * scale).round() as i32;
        for turn in [Turn::Upright, Turn::Right, Turn::UpsideDown] {
            let screen = at_scale(scale, turn);
            let cpu = onto(&mut server, screen);
            let gpu = onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut server, screen, 1);
            for x in -1..=wide as i32 {
                for y in -1..=high as i32 {
                    let inside = x >= 0 && y >= 0 && x < wide as i32 && y < high as i32;
                    let wanted = if inside {
                        own_color(x as u32, y as u32) & 0x00ff_ffff
                    } else {
                        0
                    };
                    let there = crate::counter::onto_the_screen(
                        (left + x, top + y, 1, 1),
                        turn,
                        screen.width,
                        screen.height,
                    );
                    for (by, seen) in [("CPU", &cpu), ("GPU", &gpu)] {
                        assert_eq!(
                            seen.at(there) & 0x00ff_ffff,
                            wanted,
                            "{by}, scale {scale}, {units:?}, {turn:?}, pixel {x} {y}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn only_the_part_an_app_names_is_shown_and_at_the_size_it_names() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let view = view(&mut studio.desk, &mut server, win.surface);
    part(&mut studio.desk, view, [20.0, 0.0, 20.0, 10.0]);
    let buffer = studio.quartered(40, 20);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let spot = server.windows().drawn()[0];
    assert_eq!((spot.size.width, spot.size.height), (20, 10));
    let at = |x: i32, y: i32| (spot.at.x + x, spot.at.y + y, 1, 1);
    let seen = onto(&mut server, at_scale(1.0, Turn::Upright));
    for corner in [(0, 0), (19, 0), (0, 9), (19, 9)] {
        assert_eq!(seen.at(at(corner.0, corner.1)), GREEN, "{corner:?}");
    }
    assert_eq!(seen.at(at(20, 0)) & 0x00ff_ffff, 0);
    part(&mut studio.desk, view, [10.0, 5.0, 20.0, 10.0]);
    sized(&mut studio.desk, view, 40, 20);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    let size = server.windows().drawn()[0].size;
    assert_eq!((size.width, size.height), (40, 20));
    let spot = server.windows().drawn()[0];
    let at = |x: i32, y: i32| (spot.at.x + x, spot.at.y + y, 1, 1);
    let seen = onto(&mut server, at_scale(1.0, Turn::Upright));
    assert_eq!(seen.at(at(2, 2)), RED);
    assert_eq!(seen.at(at(37, 2)), GREEN);
    assert_eq!(seen.at(at(2, 17)), BLUE);
    assert_eq!(seen.at(at(37, 17)), YELLOW);
}

#[test]
fn a_part_of_a_turned_scaled_picture_is_the_part_the_app_sees() {
    let mut gpu = on_software();
    let corners = [
        (RED, (0, 0)),
        (GREEN, (1, 0)),
        (BLUE, (0, 1)),
        (YELLOW, (1, 1)),
    ];
    for transform in 0..8 {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        studio.desk.wire.send(win.surface, 7, &words(&[transform]));
        studio.desk.wire.send(win.surface, 8, &words(&[2]));
        let sides = if transform % 2 == 1 {
            (32, 64)
        } else {
            (64, 32)
        };
        let buffer = studio.quartered(sides.0, sides.1);
        studio.gives(win.surface, buffer);
        studio.settles(&mut server);
        let spot = server.windows().drawn()[0];
        assert_eq!((spot.size.width, spot.size.height), (32, 16));
        let whole = onto(&mut server, at_scale(1.0, Turn::Upright));
        let view = view(&mut studio.desk, &mut server, win.surface);
        for (_, (right, below)) in corners {
            let seen_whole =
                whole.at((spot.at.x + 8 + 16 * right, spot.at.y + 4 + 8 * below, 1, 1));
            part(
                &mut studio.desk,
                view,
                [f64::from(16 * right), f64::from(8 * below), 16.0, 8.0],
            );
            sized(&mut studio.desk, view, 32, 16);
            studio.desk.wire.send(win.surface, 6, &[]);
            studio.settles(&mut server);
            let screen = at_scale(1.0, Turn::Upright);
            let cpu = onto(&mut server, screen);
            let gpu = onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut server, screen, 1);
            for (x, y) in [(2, 2), (29, 2), (2, 13), (29, 13), (16, 8)] {
                let at = (spot.at.x + x, spot.at.y + y, 1, 1);
                let what = format!("transform {transform}, part {right} {below}, at {x} {y}");
                assert_eq!(cpu.at(at), seen_whole, "CPU, {what}");
                assert_eq!(gpu.at(at), seen_whole, "GPU, {what}");
            }
        }
    }
}

#[test]
fn a_viewport_waits_for_the_commit_and_goes_with_the_commit_after_it_is_destroyed() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 40, 20, RED);
    let view = view(&mut studio.desk, &mut server, win.surface);
    let size = |server: &Server| {
        let size = server.windows().drawn()[0].size;
        (size.width, size.height)
    };
    sized(&mut studio.desk, view, 20, 10);
    studio.settles(&mut server);
    assert_eq!(size(&server), (40, 20));
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(size(&server), (20, 10));
    studio.desk.wire.send(view, 0, &[]);
    studio.settles(&mut server);
    assert_eq!(size(&server), (20, 10));
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(size(&server), (40, 20));
}

#[test]
fn a_viewport_of_a_subsurface_is_shown_with_its_parent_s_commit() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let child = studio.child(win.surface, 2, 2, false);
    let view = view(&mut studio.desk, &mut server, child);
    sized(&mut studio.desk, view, 4, 4);
    let green = studio.painted(8, 8, GREEN);
    studio.gives(child, green);
    sized(&mut studio.desk, view, 12, 6);
    let red = studio.painted(20, 10, RED);
    studio.gives(win.surface, red);
    studio.settles(&mut server);
    let spot = server.windows().drawn()[0];
    let at = |x: i32, y: i32| (spot.at.x + x, spot.at.y + y, 1, 1);
    let drawn = |server: &mut Server| onto_counting(server, at_scale(1.0, Turn::Upright), 2);
    let seen = drawn(&mut server);
    assert_eq!(seen.at(at(5, 5)), GREEN);
    assert_eq!(seen.at(at(6, 5)), RED);
    assert_eq!(seen.at(at(5, 6)), RED);
    studio.desk.wire.send(child, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(drawn(&mut server).at(at(6, 5)), RED);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    let seen = drawn(&mut server);
    assert_eq!(seen.at(at(12, 6)), GREEN);
    assert_eq!(seen.at(at(3, 3)), GREEN);
    assert_eq!(seen.at(at(14, 7)), RED);
    assert_eq!(seen.at(at(13, 8)), RED);
}

#[test]
fn the_pointer_is_heard_on_the_size_the_viewport_gives() {
    let mut server = server();
    server.screens(&super::hands::screen());
    let mut hand = Hand::new(&mut server, "sharp-pointer");
    let win = hand.shows(&mut server, 300, 200);
    hand.app.claims(win, 150, 100);
    let view = view(&mut hand.app.easel.desk, &mut server, win.surface);
    sized(&mut hand.app.easel.desk, view, 150, 100);
    hand.app.easel.desk.wire.send(win.surface, 6, &[]);
    hand.heard(&mut server);
    let spot = server.windows().drawn()[0];
    assert_eq!((spot.size.width, spot.size.height), (150, 100));
    let (left, top) = (f64::from(spot.at.x), f64::from(spot.at.y));
    server.pointer_to(left + 149.0, top + 99.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, 0).len(), 1);
    server.pointer_to(left + 151.0, top + 50.0);
    let heard = hand.heard(&mut server);
    assert_eq!(hand.pointer_heard(&heard, 1).len(), 1);
    assert!(hand.pointer_heard(&heard, 0).is_empty());
}

fn refused(asks: impl FnOnce(&mut Studio, &mut Server, u32)) -> Option<(u32, String)> {
    let mut server = server();
    screen(&mut server);
    let mut neighbour = Studio::new(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 40, 20, RED);
    asks(&mut studio, &mut server, win.surface);
    hears_all(&mut server);
    let _ = server.flush();
    let (heard, closed) = studio.desk.wire.ended();
    assert!(answered(&mut neighbour.desk.wire, &mut server));
    let told = error(&heard);
    assert_eq!(told.is_some(), closed);
    told
}

#[test]
fn an_app_that_uses_a_viewport_or_a_scale_wrongly_is_told_why_and_let_go_alone() {
    let code = |told: Option<(u32, String)>| told.map(|(code, _)| code);
    for wrong in [
        [-1.0, 0.0, 4.0, 4.0],
        [0.0, 0.0, 0.0, 4.0],
        [0.0, 0.0, 4.0, -1.0],
    ] {
        let told = refused(|studio, server, surface| {
            let view = view(&mut studio.desk, server, surface);
            part(&mut studio.desk, view, wrong);
        });
        assert_eq!(code(told), Some(BAD_VALUE), "{wrong:?}");
    }
    let told = refused(|studio, server, surface| {
        let view = view(&mut studio.desk, server, surface);
        sized(&mut studio.desk, view, 0, 5);
    });
    assert_eq!(code(told), Some(BAD_VALUE));
    let told = refused(|studio, server, surface| {
        let view = view(&mut studio.desk, server, surface);
        part(&mut studio.desk, view, [0.0, 0.0, 4.5, 4.0]);
        studio.desk.wire.send(surface, 6, &[]);
    });
    assert_eq!(code(told), Some(BAD_SIZE));
    let told = refused(|studio, server, surface| {
        let view = view(&mut studio.desk, server, surface);
        part(&mut studio.desk, view, [30.0, 0.0, 11.0, 4.0]);
        studio.desk.wire.send(surface, 6, &[]);
    });
    assert_eq!(code(told), Some(OUT_OF_BUFFER));
    let told = refused(|studio, server, surface| {
        let view = view(&mut studio.desk, server, surface);
        part(&mut studio.desk, view, [30.0, 0.0, 10.0, 4.0]);
        studio.desk.wire.send(surface, 6, &[]);
        let smaller = studio.painted(39, 20, BLUE);
        studio.gives(surface, smaller);
    });
    assert_eq!(code(told), Some(OUT_OF_BUFFER));
    let told = refused(|studio, server, surface| {
        view(&mut studio.desk, server, surface);
        view(&mut studio.desk, server, surface);
    });
    assert_eq!(code(told), Some(VIEWPORT_EXISTS));
    let told = refused(|studio, server, surface| {
        let door = scaling(&mut studio.desk, server);
        scales(&mut studio.desk, door, surface);
        scales(&mut studio.desk, door, surface);
    });
    assert_eq!(code(told), Some(SCALE_EXISTS));
    let told = refused(|studio, server, _| {
        let gone = studio.surface();
        let view = view(&mut studio.desk, server, gone);
        studio.desk.wire.send(gone, 0, &[]);
        sized(&mut studio.desk, view, 4, 4);
    });
    assert_eq!(code(told), Some(NO_SURFACE));
}

#[test]
fn a_part_outside_the_picture_of_a_subsurface_is_told_with_the_parent_s_commit() {
    let told = refused(|studio, server, surface| {
        let child = studio.child(surface, 0, 0, false);
        let view = view(&mut studio.desk, server, child);
        part(&mut studio.desk, view, [4.0, 4.0, 8.0, 8.0]);
        let green = studio.painted(8, 8, GREEN);
        studio.gives(child, green);
        studio.settles(server);
        studio.desk.wire.send(surface, 6, &[]);
    });
    assert_eq!(told.map(|(code, _)| code), Some(OUT_OF_BUFFER));
}

#[test]
fn a_part_past_the_last_pixel_of_an_uneven_picture_is_refused_and_one_before_it_is_shown() {
    let uneven = |at: f64| {
        refused(move |studio, server, surface| {
            let view = view(&mut studio.desk, server, surface);
            part(&mut studio.desk, view, [at, 0.0, 0.5, 1.0]);
            sized(&mut studio.desk, view, 1, 1);
            studio.desk.wire.send(surface, 8, &words(&[2]));
            let green = studio.painted(5, 4, GREEN);
            studio.gives(surface, green);
        })
    };
    assert_eq!(uneven(2.5).map(|(code, _)| code), Some(OUT_OF_BUFFER));
    assert_eq!(uneven(2.0), None);
}

#[test]
fn the_edge_of_an_uneven_flipped_picture_is_shown_and_not_the_whole_of_it() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let own = view(&mut studio.desk, &mut server, win.surface);
    part(&mut studio.desk, own, [0.0, 0.0, 0.5, 1.0]);
    sized(&mut studio.desk, own, 10, 10);
    studio.desk.wire.send(win.surface, 7, &words(&[4]));
    studio.desk.wire.send(win.surface, 8, &words(&[2]));
    let picture = studio.drawn_with(5, 4, |x, _| if x == 4 { RED } else { GREEN });
    studio.gives(win.surface, picture);
    studio.settles(&mut server);
    let spot = server.windows().drawn()[0];
    let seen = onto(&mut server, at_scale(1.0, Turn::Upright));
    for x in 0..10 {
        for y in 0..10 {
            assert_eq!(
                seen.at((spot.at.x + x, spot.at.y + y, 1, 1)) & 0x00ff_ffff,
                RED & 0x00ff_ffff,
                "{x}, {y}"
            );
        }
    }
}

#[test]
fn a_real_screen_shows_a_picture_dot_for_dot_where_its_desktop_is_rounded() {
    for (mode, scale, units) in [
        ((2560, 1440), 180, (601, 13)),
        ((1366, 768), 180, (601, 13)),
        ((2560, 1600), 210, (333, 21)),
        ((1366, 768), 300, (301, 11)),
    ] {
        let desktop = bach_model::on_the_desktop(
            Size {
                width: mode.0,
                height: mode.1,
            },
            bach_model::Scale::new(scale).unwrap(),
            Turn::Upright,
        );
        assert_ne!(desktop.width * scale, mode.0 * 120);
        let mut server = server();
        let mut shown = lit(1, "DP-1");
        (shown.width, shown.height) = (mode.0 as i32, mode.1 as i32);
        (shown.scale, shown.size) = (scale, desktop);
        screens(&mut server, std::slice::from_ref(&shown));
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        let view = view(&mut studio.desk, &mut server, win.surface);
        sized(&mut studio.desk, view, units.0, units.1);
        let made = |units: i32| (f64::from(units) * f64::from(scale) / 120.0).round() as u32;
        let (wide, high) = (made(units.0), made(units.1));
        let buffer = studio.drawn_with(wide, high, own_color);
        studio.gives(win.surface, buffer);
        studio.settles(&mut server);
        let on = Spot {
            place: PlaceId(1),
            at: shown.at,
            size: shown.size,
        };
        let screen = server
            .onto(on, (shown.width, shown.height), Turn::Upright, false)
            .unwrap();
        let seen = onto(&mut server, screen);
        let spot = server.windows().drawn()[0];
        let left = (f64::from(spot.at.x) * screen.scale).round() as i32;
        let top = (f64::from(spot.at.y) * screen.scale).round() as i32;
        for x in 0..wide as i32 {
            for y in 0..high as i32 {
                assert_eq!(
                    seen.at((left + x, top + y, 1, 1)) & 0x00ff_ffff,
                    own_color(x as u32, y as u32) & 0x00ff_ffff,
                    "{x}, {y} at {scale} on {mode:?}"
                );
            }
        }
    }
}

#[test]
fn a_screen_that_was_told_to_no_app_is_drawn_at_the_scale_of_its_desktop() {
    let server = server();
    let spot = Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 500,
            height: 1000,
        },
    };
    let screen = server.onto(spot, (1500, 750), Turn::Left, true).unwrap();
    assert!((screen.scale - 1.5).abs() < 1e-9);
    assert_eq!((screen.turn, screen.flipped), (Turn::Left, true));
    let empty = Spot {
        size: Size {
            width: 0,
            height: 0,
        },
        ..spot
    };
    assert_eq!(server.onto(empty, (1500, 750), Turn::Left, true), None);
}

fn all_red(studio: &mut Studio, server: &mut Server, win: u32, units: (i32, i32), why: &str) {
    studio.desk.wire.send(win, 6, &[]);
    studio.settles(server);
    let mut gpu = on_software();
    let spot = server.windows().drawn()[0];
    for (scale, turn) in [(1.0, Turn::Upright), (1.5, Turn::Right), (1.25, Turn::Left)] {
        let screen = at_scale(scale, turn);
        let cpu = onto_drawing::<_, Image<'static, 'static>>(
            &mut PixmanRenderer::new().unwrap(),
            server,
            screen,
            2,
        );
        let gpu = onto_drawing::<_, GlesTexture>(gpu.renderer(), server, screen, 2);
        let on = |units: i32| (f64::from(units) * scale).round() as i32;
        let (left, top) = (on(spot.at.x + 4), on(spot.at.y + 4));
        for x in -1..=on(units.0) {
            for y in -1..=on(units.1) {
                let inside = x >= 0 && y >= 0 && x < on(units.0) && y < on(units.1);
                let there = crate::counter::onto_the_screen(
                    (left + x, top + y, 1, 1),
                    turn,
                    screen.width,
                    screen.height,
                );
                let wanted = if inside { RED } else { BLUE };
                for (by, seen) in [("CPU", &cpu), ("GPU", &gpu)] {
                    assert_eq!(
                        seen.at(there) & 0x00ff_ffff,
                        wanted & 0x00ff_ffff,
                        "{why}: {x}, {y} at {scale} {turn:?} by the {by}"
                    );
                }
            }
        }
    }
}

#[test]
fn an_enlarged_part_shows_nothing_of_the_picture_around_it() {
    for (parts, turned, why) in [
        (Some([1.0, 1.0, 1.0, 1.0]), 0, "one pixel in the middle"),
        (Some([1.25, 1.5, 0.25, 0.25]), 0, "a part inside a pixel"),
        (Some([1.0, 1.0, 1.0, 1.0]), 5, "a turned picture"),
        (None, 0, "a whole picture of one pixel"),
    ] {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.shows(&mut server, 60, 50, BLUE);
        let child = studio.child(win.surface, 4, 4, false);
        let own = view(&mut studio.desk, &mut server, child);
        sized(&mut studio.desk, own, 32, 30);
        studio.desk.wire.send(child, 7, &words(&[turned]));
        let picture = match parts {
            Some(cut) => {
                part(&mut studio.desk, own, cut);
                studio.drawn_with(3, 3, |x, y| if (x, y) == (1, 1) { RED } else { GREEN })
            }
            None => studio.painted(1, 1, RED),
        };
        studio.gives(child, picture);
        all_red(&mut studio, &mut server, win.surface, (32, 30), why);
    }
}

#[test]
fn the_copies_made_for_clean_edges_have_a_limit_and_go_with_their_pictures() {
    let mut server = server();
    screen(&mut server);
    let mut app = App::new(&mut server, &name("edges"));
    let mut wins = Vec::new();
    for _ in 0..3 {
        let win = app.window();
        app.easel.commit(win.surface);
        let heard = app.hears(&mut server, win);
        app.acks(win, heard.serials[0]);
        let view = view(&mut app.easel.desk, &mut server, win.surface);
        sized(&mut app.easel.desk, view, 4100, 3100);
        let big = app.big;
        app.easel.gives(win.surface, big);
        wins.push(win);
    }
    hears_all(&mut server);
    let mut renderer = PixmanRenderer::new().unwrap();
    let mut textures = Textures::default();
    let enlarged = Onto::upright(WIDE, HIGH);
    let shrunk = Onto {
        scale: 0.5,
        ..enlarged
    };
    let mut drawn = |server: &Server, onto: &Onto| {
        let pictures = server.pictures(Point { x: 0, y: 0 });
        let (ready, failed) = imported(&mut renderer, &pictures, &mut textures, onto);
        assert_eq!(failed, None);
        (ready.len(), textures.edged())
    };
    assert_eq!(drawn(&server, &shrunk), (3, 0));
    assert_eq!(drawn(&server, &enlarged), (3, 2));
    assert_eq!(drawn(&server, &shrunk), (3, 2));
    app.easel.desk.wire.send(wins[0].top, 0, &[]);
    hears_all(&mut server);
    assert_eq!(drawn(&server, &enlarged).0, 2);
    assert_eq!(drawn(&server, &enlarged), (2, 2));
    app.easel.desk.wire.send(wins[1].top, 0, &[]);
    app.easel.desk.wire.send(wins[2].top, 0, &[]);
    hears_all(&mut server);
    assert_eq!(drawn(&server, &enlarged), (0, 0));
}

pub(super) fn refused_by_the_cpu(server: &mut Server, onto: Onto) -> Drawn {
    let pictures = server.pictures(Point { x: 0, y: 0 });
    drawn_by_the_cpu(&pictures, onto)
}

pub(super) fn drawn_by_the_cpu(pictures: &[Picture], onto: Onto) -> Drawn {
    let mut renderer = PixmanRenderer::new().unwrap();
    let size = smithay::utils::Size::from((onto.width, onto.height));
    let mut image: Image<'static, 'static> = renderer
        .create_buffer(Fourcc::Abgr8888, (onto.width, onto.height).into())
        .unwrap();
    let (imported, failed) = imported(&mut renderer, pictures, &mut Textures::default(), &onto);
    assert_eq!(failed, None);
    let mut target = renderer.bind(&mut image).unwrap();
    let mut frame = renderer
        .render(&mut target, size, smithay::utils::Transform::Normal)
        .unwrap();
    let drawn = shows::<PixmanRenderer>(&mut frame, &imported, onto).unwrap();
    let _ = frame.finish().unwrap();
    drawn
}

#[test]
fn a_picture_the_renderer_refuses_is_left_out_and_the_others_are_drawn() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let huge = studio.shows(&mut server, 8, 8, RED);
    let own = view(&mut studio.desk, &mut server, huge.surface);
    sized(&mut studio.desk, own, i32::MAX, i32::MAX);
    let child = studio.child(huge.surface, i32::MAX, i32::MAX, false);
    let below = view(&mut studio.desk, &mut server, child);
    sized(&mut studio.desk, below, i32::MAX, i32::MAX);
    let green = studio.painted(8, 8, GREEN);
    studio.gives(child, green);
    studio.desk.wire.send(huge.surface, 6, &[]);
    let shrunk = studio.window(&mut server);
    studio.desk.wire.send(shrunk.surface, 8, &words(&[4000]));
    let long = studio.painted(32_000, 1, BLUE);
    studio.gives(shrunk.surface, long);
    let seen = studio.shows(&mut server, 20, 10, YELLOW);
    server.pointer_to(100.0, 50.0);
    studio.settles(&mut server);
    for turn in [Turn::Upright, Turn::Right] {
        let drawn = refused_by_the_cpu(&mut server, at_scale(1.5, turn));
        assert_eq!(drawn.pictures, 1, "{turn:?}, {drawn:?}");
        let shown = drawn.shown.iter().map(ObjectId::protocol_id);
        assert_eq!(shown.collect::<Vec<u32>>(), [seen.surface]);
        assert_eq!(
            drawn.refused.as_deref(),
            Some("cannot draw an app's picture: The requested operation is not supported")
        );
        let mut gpu = on_software();
        let seen =
            onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut server, at_scale(1.5, turn), 3);
        assert_ne!(seen.at((10, 10, 1, 1)) & 0x00ff_ffff, 0);
    }
}

fn screens(server: &mut Server, lit: &[Lit]) {
    let spots: Vec<Spot> = lit
        .iter()
        .map(|lit| Spot {
            place: PlaceId(lit.place),
            at: lit.at,
            size: lit.size,
        })
        .collect();
    server.screens_and_outputs(Some(&spots), Some(lit));
}

fn beside() -> [Lit; 2] {
    let mut first = lit(1, "DP-1");
    first.scale = 180;
    first.size = Size {
        width: 683,
        height: 512,
    };
    let mut second = lit(2, "DP-2");
    second.at = Point { x: 683, y: 0 };
    [first, second]
}

#[test]
fn a_window_is_told_the_exact_scale_of_its_screen_and_each_change_once() {
    let mut server = server();
    let [mut first, second] = beside();
    screens(&mut server, &[first.clone(), second.clone()]);
    server.pointer_to(700.0, 10.0);
    let mut studio = Studio::new(&mut server);
    let door = scaling(&mut studio.desk, &mut server);
    let surface = studio.surface();
    let early = scales(&mut studio.desk, door, surface);
    let heard = studio.desk.wire.read(&mut server);
    assert_eq!(told(&heard, early), [120]);
    server.pointer_to(10.0, 10.0);
    let win = studio.window(&mut server);
    let child = studio.child(win.surface, 0, 0, false);
    let scale = scales(&mut studio.desk, door, win.surface);
    let below = scales(&mut studio.desk, door, child);
    let heard = studio.desk.wire.read(&mut server);
    assert_eq!(
        (told(&heard, scale), told(&heard, below)),
        (vec![180], vec![180])
    );
    let red = studio.painted(20, 10, RED);
    studio.gives(win.surface, red);
    let heard = studio.desk.wire.read(&mut server);
    let on = server.windows().drawn()[0].at.x;
    let second_has_it = on >= 683;
    let expected: &[u32] = if second_has_it { &[120] } else { &[] };
    assert_eq!(told(&heard, scale), expected);
    first.scale = 150;
    screens(&mut server, std::slice::from_ref(&first));
    let heard = studio.desk.wire.read(&mut server);
    assert_eq!(
        (told(&heard, scale), told(&heard, below)),
        (vec![150], vec![150])
    );
    screens(&mut server, std::slice::from_ref(&first));
    let heard = studio.desk.wire.read(&mut server);
    assert!(told(&heard, scale).is_empty());
    assert!(told(&heard, early).is_empty());
}

#[test]
fn a_window_over_two_screens_is_told_the_bigger_scale() {
    let mut server = server();
    let [first, second] = beside();
    screens(&mut server, &[first.clone(), second.clone()]);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 20, 10, RED);
    let door = scaling(&mut studio.desk, &mut server);
    let scale = scales(&mut studio.desk, door, win.surface);
    studio.desk.wire.read(&mut server);
    let spot = server.windows().drawn()[0];
    let mut third = lit(3, "DP-3");
    third.at = Point {
        x: spot.at.x + 10,
        y: spot.at.y,
    };
    third.scale = 240;
    server.outputs(&[first, second, third]);
    let heard = studio.desk.wire.read(&mut server);
    assert_eq!(told(&heard, scale), [240]);
}

#[test]
fn with_no_screen_no_scale_is_told_and_the_first_screen_brings_it() {
    let mut server = server();
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let door = scaling(&mut studio.desk, &mut server);
    let scale = scales(&mut studio.desk, door, win.surface);
    let red = studio.painted(20, 10, RED);
    studio.gives(win.surface, red);
    let heard = studio.desk.wire.read(&mut server);
    assert!(told(&heard, scale).is_empty());
    let [first, _] = beside();
    screens(&mut server, std::slice::from_ref(&first));
    let heard = studio.desk.wire.read(&mut server);
    assert_eq!(told(&heard, scale), [180]);
    screens(&mut server, &[]);
    screens(&mut server, &[first]);
    let heard = studio.desk.wire.read(&mut server);
    assert!(told(&heard, scale).is_empty());
}

#[test]
fn an_app_s_pointer_is_told_the_scale_of_the_screen_the_pointer_is_on() {
    let mut server = server();
    let [first, mut second] = beside();
    second.scale = 210;
    screens(&mut server, &[first, second]);
    let mut hand = Hand::new(&mut server, "sharp-cursor");
    hand.app.shows(&mut server, 300, 200);
    hears_all(&mut server);
    let spot = server.windows().drawn()[0];
    server.pointer_to(f64::from(spot.at.x) + 5.0, f64::from(spot.at.y) + 5.0);
    let serial = entered_with(&mut hand, &mut server);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, surface, (0, 0));
    let door = scaling(&mut hand.app.easel.desk, &mut server);
    let scale = scales(&mut hand.app.easel.desk, door, surface);
    let on_the_first = spot.at.x < 683;
    let mut heard = Vec::new();
    for _ in 0..2 {
        for corner in [Point { x: 0, y: 0 }, Point { x: 683, y: 0 }] {
            assert!(server.pointer(corner, 1.0)[0].surface().is_some());
        }
        heard.extend(told(&hand.app.easel.desk.wire.read(&mut server), scale));
    }
    assert_eq!(heard, [if on_the_first { 180 } else { 210 }]);
    let away = if on_the_first { 700.0 } else { 10.0 };
    server.pointer_to(away, 10.0);
    server
        .cursor
        .told(CursorImageStatus::Surface(the(&server, surface)));
    server.pointer(Point { x: 0, y: 0 }, 1.0);
    let heard = hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(told(&heard, scale), [if on_the_first { 210 } else { 180 }]);
}

fn the(server: &Server, wanted: u32) -> WlSurface {
    server
        .surfaces
        .iter()
        .filter_map(|surface| surface.upgrade().ok())
        .find(|surface| surface.id().protocol_id() == wanted)
        .unwrap()
}

fn locked(what: impl FnOnce(&mut App, &mut Server, u32, u32)) -> Option<(u32, String)> {
    let mut server = locking();
    let mut locker = Locker::new(&mut server, "sharp-lock-size");
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    let app = &mut locker.hand.app;
    app.easel.desk.wire.send(face, 1, &words(&[serials[0]]));
    let own = view(&mut app.easel.desk, &mut server, surface);
    what(app, &mut server, surface, own);
    hears_all(&mut server);
    let _ = server.flush();
    let (heard, closed) = app.easel.desk.wire.ended();
    let told = error(&heard);
    assert_eq!(told.is_some(), closed);
    if !closed {
        assert!(answered(&mut app.easel.desk.wire, &mut server));
        assert_eq!(server.shown_on(locking::spot()).len(), 1);
    }
    told
}

#[test]
fn a_lock_surface_is_measured_by_the_part_it_shows() {
    let (wide, high) = (1280, 720);
    let (across, down) = (f64::from(wide), f64::from(high));
    let cut = |app: &mut App, own: u32, wide: f64, high: f64| {
        part(&mut app.easel.desk, own, [0.0, 0.0, wide, high]);
    };
    assert_eq!(
        locked(|app, server, surface, own| {
            cut(app, own, across, down);
            let bigger = app.picture(1920, 1080);
            app.easel.gives(surface, bigger);
            assert!(answered(&mut app.easel.desk.wire, server));
            let unset = (-256_i32).cast_unsigned();
            app.easel.desk.wire.send(own, 1, &words(&[unset; 4]));
            let exact = app.picture(wide, high);
            app.easel.gives(surface, exact);
            assert!(answered(&mut app.easel.desk.wire, server));
            app.easel.commit(surface);
        }),
        None
    );
    let told = locked(|app, _, surface, own| {
        cut(app, own, across / 2.0, down / 2.0);
        let exact = app.picture(wide, high);
        app.easel.gives(surface, exact);
    });
    assert_eq!(told.map(|(code, _)| code), Some(WRONG_SIZE));
    let told = locked(|app, server, surface, own| {
        let exact = app.picture(wide, high);
        app.easel.gives(surface, exact);
        assert!(answered(&mut app.easel.desk.wire, server));
        cut(app, own, across / 2.0, down / 2.0);
        app.easel.commit(surface);
    });
    assert_eq!(told.map(|(code, _)| code), Some(WRONG_SIZE));
    let told = locked(|app, server, surface, own| {
        cut(app, own, across, down);
        let bigger = app.picture(1920, 1080);
        app.easel.gives(surface, bigger);
        assert!(answered(&mut app.easel.desk.wire, server));
        let unset = (-256_i32).cast_unsigned();
        app.easel.desk.wire.send(own, 1, &words(&[unset; 4]));
        app.easel.commit(surface);
    });
    assert_eq!(told.map(|(code, _)| code), Some(WRONG_SIZE));
}

#[test]
fn a_lock_surface_that_took_a_new_size_must_have_it_from_its_next_commit_on() {
    for (follows, wanted) in [(true, None), (false, Some(WRONG_SIZE))] {
        let mut server = locking();
        let mut locker = Locker::new(&mut server, "sharp-lock-grows");
        let output = locker.output;
        let (face, surface, serials) = locker.face(&mut server, output);
        let app = &mut locker.hand.app;
        app.easel.desk.wire.send(face, 1, &words(&[serials[0]]));
        let own = view(&mut app.easel.desk, &mut server, surface);
        sized(&mut app.easel.desk, own, 1280, 720);
        let picture = app.picture(640, 360);
        app.easel.gives(surface, picture);
        app.easel.desk.wire.read(&mut server);
        let mut grown = locking::lit();
        (grown.width, grown.height) = (1920, 1080);
        grown.size = Size {
            width: 1920,
            height: 1080,
        };
        screens(&mut server, &[grown]);
        let heard = events(&app.easel.desk.wire.read(&mut server));
        app.easel.commit(surface);
        assert!(answered(&mut app.easel.desk.wire, &mut server));
        let grown = heard
            .iter()
            .find(|(from, opcode, _)| *from == face && *opcode == 0)
            .map(|(_, _, body)| (word(body, 0), word(body, 4), word(body, 8)));
        let (serial, wide, high) = grown.unwrap();
        assert_eq!((wide, high), (1920, 1080));
        app.easel.desk.wire.send(face, 1, &words(&[serial]));
        if follows {
            sized(&mut app.easel.desk, own, 1920, 1080);
        }
        app.easel.commit(surface);
        hears_all(&mut server);
        let _ = server.flush();
        let (heard, _) = app.easel.desk.wire.ended();
        assert_eq!(error(&heard).map(|(code, _)| code), wanted);
    }
}

#[test]
fn a_lock_surface_is_told_the_scale_of_its_own_screen() {
    let mut server = locking();
    let mut first = locking::lit();
    first.scale = 180;
    let mut second = locking::lit();
    second.place = 2;
    second.port = String::from("DP-2");
    second.at = Point { x: 1280, y: 0 };
    second.scale = 150;
    screens(&mut server, &[first, second]);
    server.pointer_to(10.0, 10.0);
    let mut locker = Locker::new(&mut server, "sharp-lock");
    let door = scaling(&mut locker.hand.app.easel.desk, &mut server);
    let mut heard_scales = Vec::new();
    for output in locker.outputs.clone() {
        let (_, surface) = locker.asks_for_a_face(output);
        let desk = &mut locker.hand.app.easel.desk;
        let scale = scales(desk, door, surface);
        let heard = desk.wire.read(&mut server);
        heard_scales.push(told(&heard, scale));
    }
    heard_scales.sort_unstable();
    assert_eq!(heard_scales, [[150], [180]]);
}

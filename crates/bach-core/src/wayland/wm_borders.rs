use bach_model::WindowId;

use super::drawing::{by_the_cpu, onto};
use super::drawn::Onto;
use super::lifecycle::server;
use super::managers::{MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, WINDOW, Wm};
use super::paneled::{Asks, LAUNCHER, Shelf};
use super::toplevels::{App, Win, lit, name};
use super::wire::{error, hears_all, words};
use super::*;

const STOP: u32 = 0;
const SET_BORDER: u32 = 16;
const INVALID_BORDER: u32 = 10;
const RED: u32 = 0xffff_0000;
const BLUE: u32 = 0xff00_00ff;

fn one_window(server: &mut Server) -> (App, Win, WindowId) {
    server.screens(&lit(200, 100));
    let mut app = App::new(server, &name("wm-borders"));
    let win = app.shows(server, 40, 20);
    app.easel.desk.wire.read(server);
    let id = server.windows().stack()[0].id;
    (app, win, id)
}

fn taken(server: &mut Server) -> (Wm, Vec<u32>) {
    let (mut wm, heard) = Wm::binds(server);
    let windows = wm.made(&heard, WINDOW);
    wm.finish(server, MANAGE_FINISH);
    (wm, windows)
}

fn next_render(wm: &mut Wm, server: &mut Server) {
    wm.finish(server, MANAGE_DIRTY);
    wm.finish(server, MANAGE_FINISH);
}

#[test]
fn a_border_is_drawn_around_the_window_once_its_render_round_is_shown() {
    let mut server = server();
    let (_app, _win, id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    let spot = server.windows().drawn()[0];
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[3, RED, BLUE]));
    hears_all(&mut server);
    assert_eq!(server.windows().looks(id).border.width, 0);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(server.windows().looks(id).border.width, 3);
    let (x, y) = (
        u32::try_from(spot.at.x).unwrap(),
        u32::try_from(spot.at.y).unwrap(),
    );
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(x - 1, y), RED);
    assert_eq!(seen.at(x - 3, y - 3), RED);
    assert_eq!(seen.at(x + 5, y - 1), RED);
    assert_ne!(seen.at(x - 4, y), RED);
    assert_ne!(seen.at(x + 5, y - 4), RED);
}

#[test]
fn a_window_without_the_keyboard_has_the_other_colour() {
    let mut server = server();
    let (_app, _win, id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[2, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    let spot = server.windows().drawn()[0];
    let (x, y) = (
        u32::try_from(spot.at.x).unwrap(),
        u32::try_from(spot.at.y).unwrap(),
    );
    assert_eq!(server.windows().keyboard(), Some(id));
    assert_eq!(by_the_cpu(&mut server).at(x - 1, y), RED);
    let _ = server.shell.windows.lay_keyboard(None);
    assert_eq!(by_the_cpu(&mut server).at(x - 1, y), BLUE);
}

#[test]
fn a_border_wider_than_32_lets_the_window_manager_go() {
    let mut server = server();
    let (_app, _win, _id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[33, RED, BLUE]));
    hears_all(&mut server);
    let _ = server.flush();
    assert_eq!(
        error(&wm.wire.ended().0).map(|(code, _)| code),
        Some(INVALID_BORDER)
    );
}

#[test]
fn a_border_of_width_zero_draws_nothing_and_safe_mode_draws_none() {
    let mut server = server();
    let (_app, _win, id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[4, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(server.windows().looks(id).border.width > 0);
    next_render(&mut wm, &mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[0, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(server.windows().looks(id).border.width, 0);
    next_render(&mut wm, &mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[4, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(server.windows().looks(id).border.width > 0);
    wm.finish(&mut server, STOP);
    hears_all(&mut server);
    assert_eq!(server.windows().looks(id).border.width, 0);
    let pictures = server.pictures(bach_model::Point { x: 0, y: 0 });
    assert!(pictures.iter().all(|picture| picture.surface().is_some()));
}

#[test]
fn on_a_scaled_screen_a_border_touches_its_window_on_every_side() {
    let mut server = server();
    let (_app, _win, _id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[3, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    let spot = server.windows().drawn()[0];
    for scale in [1.25, 1.5, 1.75, 2.0] {
        let pixels = |units: u32| (f64::from(units) * scale).round() as i32;
        let (wide, high) = (pixels(200), pixels(100));
        let seen = onto(
            &mut server,
            Onto {
                scale,
                ..Onto::upright(wide, high)
            },
        );
        let left = (f64::from(spot.at.x) * scale).round() as i32;
        let top = (f64::from(spot.at.y) * scale).round() as i32;
        let (across, down) = (pixels(spot.size.width), pixels(spot.size.height));
        let thick = pixels(3);
        let red = |x: i32, y: i32| seen.at((x, y, 1, 1)) == RED;
        let row: Vec<i32> = (0..wide).filter(|x| red(*x, top + down / 2)).collect();
        let column: Vec<i32> = (0..high).filter(|y| red(left + across / 2, *y)).collect();
        let sides = |start: i32, length: i32| -> Vec<i32> {
            (start - thick..start)
                .chain(start + length..start + length + thick)
                .collect()
        };
        assert_eq!(row, sides(left, across), "scale {scale}");
        assert_eq!(column, sides(top, down), "scale {scale}");
        for (x, y) in [
            (left - thick, top - thick),
            (left + across + thick - 1, top - thick),
            (left - thick, top + down + thick - 1),
            (left + across + thick - 1, top + down + thick - 1),
        ] {
            assert!(red(x, y), "scale {scale}, corner {x} {y}");
        }
    }
}

#[test]
fn no_window_has_the_focused_colour_while_a_launcher_has_the_keyboard() {
    let mut server = server();
    let (_app, _win, id) = one_window(&mut server);
    let (mut wm, windows) = taken(&mut server);
    wm.wire
        .send(windows[0], SET_BORDER, &words(&[2, RED, BLUE]));
    wm.finish(&mut server, RENDER_FINISH);
    let spot = server.windows().drawn()[0];
    let (x, y) = (
        u32::try_from(spot.at.x).unwrap(),
        u32::try_from(spot.at.y).unwrap(),
    );
    assert_eq!(by_the_cpu(&mut server).at(x - 1, y), RED);
    let mut shelf = Shelf::new(&mut server, "wm-borders-launcher");
    let small = Asks {
        size: (4, 4),
        ..LAUNCHER
    };
    shelf.shows(&mut server, small);
    assert_eq!(server.windows().keyboard(), Some(id));
    assert_eq!(by_the_cpu(&mut server).at(x - 1, y), BLUE);
    drop(shelf);
    hears_all(&mut server);
    assert_eq!(by_the_cpu(&mut server).at(x - 1, y), RED);
}

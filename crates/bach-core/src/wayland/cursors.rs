use bach_model::Point;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Frame, Offscreen, Renderer};
use smithay::reexports::pixman::Image;
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use super::cursor::WIDEST;
use super::hands::{ENTER, Hand, screen};
use super::lifecycle::server;
use super::wire::{bind, globals, word, words};
use super::*;
use crate::smooth::Loaded;
use smithay::input::pointer::CursorIcon;

const CORNER: Point = Point { x: 0, y: 0 };

fn exact(pictures: &[Picture]) -> Vec<(f64, f64, f64, f64)> {
    pictures
        .iter()
        .filter_map(Picture::exact)
        .map(|rect| (rect.loc.x, rect.loc.y, rect.size.w, rect.size.h))
        .collect()
}

pub(super) fn entered_with(hand: &mut Hand, server: &mut Server) -> u32 {
    let heard = hand.heard(server);
    let enter = hand.pointer_heard(&heard, ENTER);
    word(enter.last().unwrap(), 0)
}

pub(super) fn cursor_surface(hand: &mut Hand, width: u32) -> u32 {
    let easel = &mut hand.app.easel;
    let surface = easel.surface();
    let buffer = easel.desk.wire.id();
    easel
        .desk
        .wire
        .send(easel.pool, 0, &words(&[buffer, 0, width, 1, width * 4, 0]));
    easel.gives(surface, buffer);
    surface
}

pub(super) fn set_cursor(hand: &mut Hand, serial: u32, surface: u32, hot: (i32, i32)) {
    let pointer = hand.pointer;
    hand.app.easel.desk.wire.send(
        pointer,
        0,
        &words(&[serial, surface, hot.0 as u32, hot.1 as u32]),
    );
}

#[test]
fn bach_draws_its_arrow_with_its_tip_on_the_pointer_and_the_same_size_on_every_screen() {
    let mut server = server();
    server.screens(&screen());
    server.pointer_to(500.0, 300.0);
    assert_eq!(
        exact(&server.pointer(CORNER, 1.0)),
        [(500.0, 300.0, 12.0, 20.0)]
    );
    assert_eq!(
        exact(&server.pointer(Point { x: 400, y: 100 }, 2.0)),
        [(100.0, 200.0, 12.0, 20.0)]
    );
    assert!(server.pointer(CORNER, 1.0)[0].surface().is_none());
}

#[test]
fn bach_s_own_arrows_count_as_no_picture_of_an_app() {
    let mut server = server();
    server.screens(&screen());
    server.pointer_to(20.0, 10.0);
    let mut renderer = PixmanRenderer::new().unwrap();
    let mut textures = Textures::default();
    for scale in [1.0, 2.0, 1.0, 2.0] {
        let pictures = server.pointer(CORNER, scale);
        assert_eq!(pictures.len(), 1);
        let onto = Onto::upright(64, 48);
        let (ready, failed) = imported(&mut renderer, &pictures, &mut textures, &onto);
        assert_eq!((ready.len(), failed), (1, None));
    }
    assert_eq!(textures.takes_loaded(), Loaded::default());
    assert_eq!(textures.takes_loading(), Duration::ZERO);
}

#[test]
fn the_arrow_is_drawn_over_the_windows_and_is_not_counted_as_a_window() {
    let mut server = server();
    server.screens(&screen());
    server.pointer_to(20.0, 10.0);
    let pictures = server.pointer(CORNER, 1.0);
    let mut renderer = PixmanRenderer::new().unwrap();
    let mut textures = Textures::default();
    let (ready, failed) = imported(
        &mut renderer,
        &pictures,
        &mut textures,
        &Onto::upright(64, 48),
    );
    assert_eq!(failed, None);
    let room = Size::<i32, Buffer>::from((64, 48));
    let mut image: Image<'static, 'static> =
        renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let mut target = renderer.bind(&mut image).unwrap();
    let size = Size::<i32, Physical>::from((64, 48));
    {
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .unwrap();
        frame
            .clear(
                Color32F::new(0.0, 0.0, 1.0, 1.0),
                &[Rectangle::from_size(size)],
            )
            .unwrap();
        assert_eq!(
            shows::<PixmanRenderer>(&mut frame, &ready, Onto::upright(64, 48)).unwrap(),
            Drawn::default()
        );
        let _ = frame.finish().unwrap();
    }
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(room), Fourcc::Abgr8888)
        .unwrap();
    let pixels = renderer.map_texture(&mapping).unwrap().to_vec();
    let at = |x: usize, y: usize| pixels[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].to_vec();
    assert_eq!(at(20, 10), [0, 0, 0, 255]);
    assert_eq!(at(21, 13), [255, 255, 255, 255]);
    assert_eq!(at(19, 10), [0, 0, 255, 255]);
    assert_eq!(at(40, 10), [0, 0, 255, 255]);
}

#[test]
fn an_app_s_cursor_stands_on_its_hotspot_and_bach_s_arrow_comes_back_when_the_pointer_leaves() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-own");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, surface, (3, 4));
    hand.heard(&mut server);
    let pictures = server.pointer(CORNER, 1.0);
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].at, (497, 296).into());
    assert_eq!(
        pictures[0].surface().map(|s| s.id().protocol_id()),
        Some(surface)
    );
    server.pointer_to(1000.0, 300.0);
    hand.heard(&mut server);
    assert_eq!(
        exact(&server.pointer(CORNER, 1.0)),
        [(1000.0, 300.0, 12.0, 20.0)]
    );
}

#[test]
fn an_app_may_hide_the_pointer_over_its_window_and_only_with_a_serial_it_was_given() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-hidden");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    set_cursor(&mut hand, serial.wrapping_add(1000), 0, (0, 0));
    hand.heard(&mut server);
    assert_eq!(server.pointer(CORNER, 1.0).len(), 1);
    set_cursor(&mut hand, serial, 0, (0, 0));
    hand.heard(&mut server);
    assert!(server.pointer(CORNER, 1.0).is_empty());
}

#[test]
fn a_cursor_too_big_or_gone_gives_bach_s_arrow_and_one_with_nothing_shown_draws_nothing() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-big");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let big = cursor_surface(&mut hand, (WIDEST + 1) as u32);
    set_cursor(&mut hand, serial, big, (0, 0));
    hand.heard(&mut server);
    assert_eq!(
        exact(&server.pointer(CORNER, 1.0)),
        [(500.0, 300.0, 12.0, 20.0)]
    );
    assert_eq!(server.pointer_surfaces().count(), 0);
    let fits = cursor_surface(&mut hand, WIDEST as u32);
    set_cursor(&mut hand, serial, fits, (0, 0));
    hand.heard(&mut server);
    assert!(server.pointer(CORNER, 1.0)[0].surface().is_some());
    assert_eq!(server.pointer_surfaces().count(), 1);
    hand.app.easel.destroy(fits);
    hand.heard(&mut server);
    assert_eq!(exact(&server.pointer(CORNER, 1.0)).len(), 1);
    let empty = hand.app.easel.surface();
    set_cursor(&mut hand, serial, empty, (0, 0));
    hand.heard(&mut server);
    assert!(server.pointer(CORNER, 1.0).is_empty());
}

#[test]
fn a_buffer_attached_with_an_offset_moves_the_hotspot_the_other_way() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-offset");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, surface, (3, 4));
    let easel = &mut hand.app.easel;
    let buffer = easel.buffer();
    easel.desk.wire.send(surface, 1, &words(&[buffer, 2, 1]));
    easel.commit(surface);
    hand.heard(&mut server);
    assert_eq!(server.pointer(CORNER, 1.0)[0].at, (499, 297).into());
}

fn shapes(hand: &mut Hand, server: &mut Server) -> u32 {
    let wire = &mut hand.app.easel.desk.wire;
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    let (door, _) = globals(&events, registry)
        .into_iter()
        .find(|(_, interface)| interface == "wp_cursor_shape_manager_v1")
        .unwrap();
    let manager = wire.id();
    wire.send(
        registry,
        0,
        &bind(door, "wp_cursor_shape_manager_v1", 1, manager),
    );
    let device = wire.id();
    let pointer = hand.pointer;
    hand.app
        .easel
        .desk
        .wire
        .send(manager, 1, &words(&[device, pointer]));
    device
}

#[test]
fn an_app_asks_for_a_shape_by_name_only_with_its_serial_and_loses_it_when_the_pointer_leaves() {
    const TEXT: u32 = 9;
    const WAIT: u32 = 6;
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-shape");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let device = shapes(&mut hand, &mut server);
    hand.app
        .easel
        .desk
        .wire
        .send(device, 1, &words(&[serial.wrapping_add(1000), WAIT]));
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
    hand.app
        .easel
        .desk
        .wire
        .send(device, 1, &words(&[serial, TEXT]));
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Text));
    assert_eq!(
        exact(&server.pointer(CORNER, 1.0)),
        [(500.0, 300.0, 12.0, 20.0)]
    );
    server.pointer_to(1000.0, 300.0);
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
}

fn press(server: &mut Server) {
    server.button(bach_model::DeviceId(1), 0x110, true);
}

#[test]
fn a_serial_other_than_the_last_enter_s_changes_nothing_while_a_button_is_held() {
    const TEXT: u32 = 9;
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-held");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let device = shapes(&mut hand, &mut server);
    press(&mut server);
    hand.heard(&mut server);
    let stale = serial.wrapping_sub(1);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, stale, surface, (0, 0));
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
    hand.app
        .easel
        .desk
        .wire
        .send(device, 1, &words(&[stale, TEXT]));
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
    hand.app
        .easel
        .desk
        .wire
        .send(device, 1, &words(&[serial, TEXT]));
    hand.heard(&mut server);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Text));
    set_cursor(&mut hand, serial, surface, (0, 0));
    hand.heard(&mut server);
    assert!(server.pointer(CORNER, 1.0)[0].surface().is_some());
}

#[test]
fn an_app_s_cursor_and_bach_s_arrow_keep_the_pointer_s_fraction_of_a_unit() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-fraction");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.25, 300.5);
    let at = |pictures: &[Picture]| {
        pictures
            .first()
            .map(Picture::bounds)
            .map(|bounds| (bounds.loc.x, bounds.loc.y))
    };
    assert_eq!(at(&server.pointer(CORNER, 2.0)), Some((500.25, 300.5)));
    let serial = entered_with(&mut hand, &mut server);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, surface, (3, 4));
    hand.heard(&mut server);
    let pictures = server.pointer(CORNER, 2.0);
    assert!(pictures[0].surface().is_some());
    assert_eq!(at(&pictures), Some((497.25, 296.5)));
}

fn with_child(hand: &mut Hand, server: &mut Server, child_x: i32) -> u32 {
    let tree = {
        let wire = &mut hand.app.easel.desk.wire;
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let events = wire.read(server);
        let (door, _) = globals(&events, registry)
            .into_iter()
            .find(|(_, interface)| interface == "wl_subcompositor")
            .unwrap();
        let tree = wire.id();
        wire.send(registry, 0, &bind(door, "wl_subcompositor", 1, tree));
        tree
    };
    let easel = &mut hand.app.easel;
    let parent = easel.surface();
    let child = easel.surface();
    let role = easel.desk.wire.id();
    easel
        .desk
        .wire
        .send(tree, 1, &words(&[role, child, parent]));
    easel
        .desk
        .wire
        .send(role, 1, &words(&[child_x.cast_unsigned(), 0]));
    let buffer = easel.desk.wire.id();
    easel
        .desk
        .wire
        .send(easel.pool, 0, &words(&[buffer, 0, 16, 1, 64, 0]));
    easel.gives(child, buffer);
    let buffer = easel.desk.wire.id();
    easel
        .desk
        .wire
        .send(easel.pool, 0, &words(&[buffer, 0, 16, 1, 64, 0]));
    easel.gives(parent, buffer);
    parent
}

#[test]
fn a_cursor_whose_child_reaches_past_the_limit_gives_bach_s_arrow() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-child");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let near = with_child(&mut hand, &mut server, WIDEST - 16);
    set_cursor(&mut hand, serial, near, (0, 0));
    hand.heard(&mut server);
    let pictures = server.pointer(CORNER, 1.0);
    assert_eq!(pictures.len(), 2);
    assert!(pictures.iter().all(|picture| picture.surface().is_some()));
    let far = with_child(&mut hand, &mut server, WIDEST - 15);
    set_cursor(&mut hand, serial, far, (0, 0));
    hand.heard(&mut server);
    assert_eq!(
        exact(&server.pointer(CORNER, 1.0)),
        [(500.0, 300.0, 12.0, 20.0)]
    );
    let behind = with_child(&mut hand, &mut server, -WIDEST);
    set_cursor(&mut hand, serial, behind, (0, 0));
    hand.heard(&mut server);
    assert_eq!(exact(&server.pointer(CORNER, 1.0)).len(), 1);
}

#[test]
fn an_app_s_own_pointer_picture_goes_with_the_lock_and_cannot_come_back_before_the_opening() {
    let mut server = server();
    server.screens(&screen());
    let mut hand = Hand::new(&mut server, "cursor-locked");
    hand.app.shows(&mut server, 300, 200);
    server.pointer_to(500.0, 300.0);
    let serial = entered_with(&mut hand, &mut server);
    let surface = cursor_surface(&mut hand, 16);
    set_cursor(&mut hand, serial, surface, (0, 0));
    hand.heard(&mut server);
    assert_eq!(server.pointer_surfaces().count(), 1);
    assert!(server.locks());
    assert_eq!(server.pointer_surfaces().count(), 0);
    assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
    for (surface, hot) in [(surface, (0, 0)), (surface, (3, 4)), (0, (0, 0))] {
        set_cursor(&mut hand, serial, surface, hot);
        hand.heard(&mut server);
        server.pointer_to(501.0, 301.0);
        assert_eq!(server.pointer_surfaces().count(), 0);
        assert_eq!(server.cursor.shape(), Some(CursorIcon::Default));
    }
}

use std::time::Instant;

use bach_kit::hands::{LEFT_BUTTON, Mouse};
use bach_kit::hears;
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_callback::WlCallback;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, WEnum, delegate_noop};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};

use crate::program::Program;

const FRAMES_SINCE: u32 = 5;

hears!(Program, WlRegistry, GlobalListContents, |_, _, _, _, _| {});

hears!(Program, XdgWmBase, (), |_, shell, event, (), _| {
    if let xdg_wm_base::Event::Ping { serial } = event {
        shell.pong(serial);
    }
});

hears!(Program, XdgSurface, (), |program, window, event, (), _| {
    if let xdg_surface::Event::Configure { serial } = event {
        window.ack_configure(serial);
        program.window.asks_for_its_size();
        program.window.configured = true;
        program.window.answers = true;
        program.window.waits_for_a_frame = false;
    }
});

hears!(Program, XdgToplevel, (), |program, _, event, (), _| {
    let sides = |width: i32, height: i32| {
        let side = |side: i32| u32::try_from(side).ok().filter(|side| *side > 0);
        side(width).zip(side(height))
    };
    match event {
        xdg_toplevel::Event::Configure { width, height, .. } => {
            program.window.told = sides(width, height);
        }
        xdg_toplevel::Event::ConfigureBounds { width, height } => {
            program.window.room = sides(width, height);
        }
        xdg_toplevel::Event::Close => program.closed = true,
        _ => {}
    }
});

hears!(
    Program,
    WpFractionalScaleV1,
    (),
    |program, _, event, (), _| {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && scale > 0
        {
            program.window.scale = scale;
        }
    }
);

hears!(Program, WlCallback, (), |program, _, _, (), _| {
    program.window.waits_for_a_frame = false;
});

hears!(Program, WlBuffer, (), |program, buffer, _, (), _| {
    program.sheets.is_free_again(buffer);
});

hears!(Program, WlSeat, (), |program, seat, event, (), handle| {
    let shapes = program.shapes.as_ref();
    program.hands.hears_the_seat(seat, event, shapes, handle);
    if !program.hands.have_a_keyboard() {
        program.hits.keyboard.stops_repeating();
    }
    if !program.hands.have_a_mouse() {
        program.loses_the_pointer();
    }
});
hears!(Program, WlKeyboard, (), |program, _, event, (), _| {
    if let Some(code) = program.hits.keyboard.hears(event) {
        program.is_hit(code, Instant::now());
    }
});
hears!(Program, WlPointer, (), |program, there, event, (), _| {
    let framed = there.version() >= FRAMES_SINCE;
    match event {
        wl_pointer::Event::Axis {
            axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
            value,
            ..
        } => {
            program.wheel.moves(value);
            if !framed {
                program.rolls();
            }
        }
        wl_pointer::Event::AxisValue120 {
            axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
            value120,
        } => program.wheel.notches(value120),
        wl_pointer::Event::Frame => program.rolls(),
        _ => {}
    }
    match program.hands.hears_the_pointer(event) {
        Some(Mouse::Comes | Mouse::Moves) => program.has_the_pointer(),
        Some(Mouse::Leaves) => program.loses_the_pointer(),
        Some(Mouse::Presses(LEFT_BUTTON, _)) => program.presses(),
        Some(Mouse::LetsGo(LEFT_BUTTON)) => program.lets_go(),
        _ => {}
    }
});

delegate_noop!(Program: WlCompositor);
delegate_noop!(Program: WlShmPool);
delegate_noop!(Program: WpViewporter);
delegate_noop!(Program: WpViewport);
delegate_noop!(Program: WpFractionalScaleManagerV1);
delegate_noop!(Program: WpCursorShapeManagerV1);
delegate_noop!(Program: WpCursorShapeDeviceV1);
delegate_noop!(Program: ignore WlShm);
delegate_noop!(Program: ignore WlSurface);

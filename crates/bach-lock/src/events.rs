use std::time::Instant;

use bach_kit::hands::{LEFT_BUTTON, Mouse};
use bach_kit::hears;
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, WEnum, delegate_noop};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::{
    self, ExtSessionLockSurfaceV1,
};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::{
    self, ExtSessionLockV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use crate::program::Program;

hears!(
    Program,
    WlRegistry,
    GlobalListContents,
    |program, registry, event, _, handle| match event {
        wl_registry::Event::Global {
            name,
            interface,
            version,
        } if interface == WlOutput::interface().name => {
            let output = registry.bind(name, version.min(4), handle, ());
            let Program { screens, lock, .. } = program;
            screens.comes(name, output, lock, handle);
        }
        wl_registry::Event::GlobalRemove { name } => program.screens.goes(name),
        _ => {}
    }
);
hears!(Program, WlSeat, (), |program, seat, event, (), handle| {
    let shapes = program.shapes.as_ref();
    program.hands.hears_the_seat(seat, event, shapes, handle);
    if !program.hands.have_a_keyboard() {
        program.front.board().stops_repeating();
    }
    if !program.hands.have_a_mouse() {
        program.moved = None;
    }
});
hears!(Program, WlKeyboard, (), |program, _, event, (), _| {
    let serial = match event {
        wl_keyboard::Event::Key { serial, .. } => serial,
        _ => 0,
    };
    if let Some(code) = program.front.board().hears(event) {
        program.hears_a_key(serial, code, Instant::now());
    }
});
hears!(Program, WlPointer, (), |program, _, event, (), _| {
    match &event {
        wl_pointer::Event::Enter { surface, .. } => program.screens.has_the_pointer(surface),
        wl_pointer::Event::Axis {
            axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
            value,
            ..
        } => program.front.is_scrolled(*value),
        _ => {}
    }
    match program.hands.hears_the_pointer(event) {
        Some(Mouse::Comes) => program.is_on_a_screen(),
        Some(Mouse::Moves) => program.has_the_pointer(Instant::now()),
        Some(Mouse::Presses(LEFT_BUTTON, _)) => program.is_clicked(Instant::now()),
        _ => {}
    }
});
hears!(Program, ExtSessionLockV1, (), |program, _, event, (), _| {
    match event {
        ext_session_lock_v1::Event::Locked => program.locked = true,
        ext_session_lock_v1::Event::Finished => program.finished = true,
        _ => {}
    }
});
hears!(
    Program,
    ExtSessionLockSurfaceV1,
    u32,
    |program, lock_surface, event, name, _| {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            lock_surface.ack_configure(serial);
            program.screens.is_sized(*name, width, height);
        }
    }
);
hears!(
    Program,
    WpFractionalScaleV1,
    u32,
    |program, _, event, name, _| {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            program.screens.is_scaled(*name, scale);
        }
    }
);
hears!(Program, WlBuffer, (), |program, buffer, _, (), _| {
    program.screens.is_free_again(buffer);
});

delegate_noop!(Program: WlCompositor);
delegate_noop!(Program: WlShmPool);
delegate_noop!(Program: WpViewporter);
delegate_noop!(Program: WpViewport);
delegate_noop!(Program: WpFractionalScaleManagerV1);
delegate_noop!(Program: WpCursorShapeManagerV1);
delegate_noop!(Program: WpCursorShapeDeviceV1);
delegate_noop!(Program: ExtSessionLockManagerV1);
delegate_noop!(Program: ignore WlShm);
delegate_noop!(Program: ignore WlSurface);
delegate_noop!(Program: ignore WlOutput);

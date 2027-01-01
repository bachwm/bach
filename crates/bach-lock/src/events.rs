use std::time::{Duration, Instant};

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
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

use crate::board::Repeats;
use crate::program::{Pointer, Program};
use bach_kit::keys::Keys;

const RELEASED_SINCE: u32 = 3;
const FASTEST_REPEAT: u64 = 100;
const LONGEST_DELAY: u64 = 10_000;
const LEFT_BUTTON: u32 = 0x110;

impl Dispatch<WlRegistry, GlobalListContents> for Program {
    fn event(
        program: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let output = registry.bind(name, version.min(4), handle, ());
                let Self { screens, lock, .. } = program;
                screens.comes(name, output, lock, handle);
            }
            wl_registry::Event::GlobalRemove { name } => program.screens.goes(name),
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Program {
    fn event(
        program: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        let releases = seat.version() >= RELEASED_SINCE;
        match (
            has.contains(wl_seat::Capability::Keyboard),
            &program.keyboard,
        ) {
            (true, None) => program.keyboard = Some(seat.get_keyboard(handle, ())),
            (false, Some(keyboard)) => {
                if releases {
                    keyboard.release();
                }
                program.keyboard = None;
                program.front.board().stops_repeating();
            }
            _ => {}
        }
        match (has.contains(wl_seat::Capability::Pointer), &program.pointer) {
            (true, None) => {
                let pointer = seat.get_pointer(handle, ());
                let shapes = program.shapes.as_ref();
                program.pointer = Some(Pointer {
                    shape: shapes.map(|shapes| shapes.get_pointer(&pointer, handle, ())),
                    pointer,
                    entered: 0,
                    at: (0.0, 0.0),
                    moved: None,
                });
            }
            (false, Some(there)) => {
                if let Some(shape) = &there.shape {
                    shape.destroy();
                }
                if releases {
                    there.pointer.release();
                }
                program.pointer = None;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Program {
    fn event(
        program: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                let keymap = bach_kit::keys::handed(&fd, size);
                let keys = keymap.and_then(|keymap| Keys::read(keymap, &program.locale));
                program.front.board().has_keys(keys);
            }
            wl_keyboard::Event::Keymap { .. } => program.front.board().has_keys(None),
            wl_keyboard::Event::Enter { .. } | wl_keyboard::Event::Leave { .. } => {
                program.front.board().stops_repeating();
            }
            wl_keyboard::Event::Key {
                serial,
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => program.hears_a_key(serial, key, Instant::now()),
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Released),
                ..
            } => program.front.board().is_let_go(key),
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let stand = [mods_depressed, mods_latched, mods_locked, group];
                program.front.board().keys_stand(stand);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                let rate = u64::try_from(rate).unwrap_or(0).min(FASTEST_REPEAT);
                let delay = u64::try_from(delay).unwrap_or(0).min(LONGEST_DELAY);
                let every = 1_000_u64.checked_div(rate).map(Duration::from_millis);
                program.front.board().repeats(every.map(|every| Repeats {
                    after: Duration::from_millis(delay),
                    every,
                }));
            }
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for Program {
    fn event(
        program: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                program.screens.has_the_pointer(&surface);
                if let Some(pointer) = &mut program.pointer {
                    pointer.is_on_a_screen(serial, (surface_x, surface_y));
                }
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => program.has_the_pointer_at((surface_x, surface_y), Instant::now()),
            wl_pointer::Event::Button {
                button: LEFT_BUTTON,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => program.is_clicked(Instant::now()),
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => program.is_scrolled(value),
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for Program {
    fn event(
        program: &mut Self,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => program.locked = true,
            ext_session_lock_v1::Event::Finished => program.finished = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, u32> for Program {
    fn event(
        program: &mut Self,
        lock_surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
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
}

impl Dispatch<WpFractionalScaleV1, u32> for Program {
    fn event(
        program: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            program.screens.is_scaled(*name, scale);
        }
    }
}

impl Dispatch<WlBuffer, ()> for Program {
    fn event(
        program: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            program.screens.is_free_again(buffer);
        }
    }
}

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

use std::time::Instant;

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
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

use crate::program::{Pointer, Program};
use crate::wheel::Wheel;

const LEFT_BUTTON: u32 = 0x110;
const RELEASED_SINCE: u32 = 3;
const FRAMES_SINCE: u32 = 5;

impl Dispatch<WlRegistry, GlobalListContents> for Program {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgWmBase, ()> for Program {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Program {
    fn event(
        program: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            program.window.asks_for_its_size();
            program.window.configured = true;
            program.window.answers = true;
            program.window.waits_for_a_frame = false;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Program {
    fn event(
        program: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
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
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for Program {
    fn event(
        program: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && scale > 0
        {
            program.window.scale = scale;
        }
    }
}

impl Dispatch<WlCallback, ()> for Program {
    fn event(
        program: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            program.window.waits_for_a_frame = false;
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
            program.sheets.is_free_again(buffer);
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
        let types = has.contains(wl_seat::Capability::Keyboard);
        match (types, program.keyboard.take()) {
            (true, None) => program.keyboard = Some(seat.get_keyboard(handle, ())),
            (true, there) => program.keyboard = there,
            (false, there) => {
                program.keys.stop();
                if let Some(keyboard) = there.filter(|_| releases) {
                    keyboard.release();
                }
            }
        }
        let points = has.contains(wl_seat::Capability::Pointer);
        match (points, program.pointer.is_some()) {
            (true, false) => {
                let pointer = seat.get_pointer(handle, ());
                let shapes = program.shapes.as_ref();
                program.pointer = Some(Pointer {
                    shape: shapes.map(|shapes| shapes.get_pointer(&pointer, handle, ())),
                    pointer,
                    entered: None,
                    shown: None,
                    at: (0.0, 0.0),
                    wheel: Wheel::default(),
                });
            }
            (false, true) => {
                program.leaves();
                if let Some(there) = program.pointer.take() {
                    if let Some(shape) = there.shape {
                        shape.destroy();
                    }
                    if releases {
                        there.pointer.release();
                    }
                }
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
            } => program.keys.are(&fd, size),
            wl_keyboard::Event::Enter { .. } | wl_keyboard::Event::Leave { .. } => {
                program.keys.stop();
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(state),
                ..
            } => match state {
                wl_keyboard::KeyState::Pressed => {
                    program.is_hit(key, Instant::now());
                }
                _ => program.keys.is_let_go(key),
            },
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                let stand = [mods_depressed, mods_latched, mods_locked, group];
                program.keys.stand(stand);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => program.keys.repeat(rate, delay),
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for Program {
    fn event(
        program: &mut Self,
        there: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let framed = there.version() >= FRAMES_SINCE;
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                if let Some(pointer) = &mut program.pointer {
                    pointer.entered = Some(serial);
                    pointer.shown = None;
                }
                program.has_a_pointer_at((surface_x, surface_y));
            }
            wl_pointer::Event::Leave { .. } => program.leaves(),
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => program.has_a_pointer_at((surface_x, surface_y)),
            wl_pointer::Event::Button {
                button: LEFT_BUTTON,
                state: WEnum::Value(state),
                ..
            } => match state {
                wl_pointer::ButtonState::Pressed => program.presses(),
                _ => program.lets_go(),
            },
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                if let Some(pointer) = &mut program.pointer {
                    pointer.wheel.moves(value);
                }
                if !framed {
                    program.rolls();
                }
            }
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value120,
            } => {
                if let Some(pointer) = &mut program.pointer {
                    pointer.wheel.notches(value120);
                }
            }
            wl_pointer::Event::Frame => program.rolls(),
            _ => {}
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
delegate_noop!(Program: ignore WlShm);
delegate_noop!(Program: ignore WlSurface);

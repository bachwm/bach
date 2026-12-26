use std::env;

use bach_keys::Keys;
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
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, ZwlrLayerSurfaceV1,
};

use crate::pane::Place;
use crate::program::Program;

const LEFT_BUTTON: u32 = 0x110;

delegate_noop!(Program: WlCompositor);
delegate_noop!(Program: WlShmPool);
delegate_noop!(Program: WpViewporter);
delegate_noop!(Program: WpViewport);
delegate_noop!(Program: WpCursorShapeManagerV1);
delegate_noop!(Program: WpCursorShapeDeviceV1);
delegate_noop!(Program: ZwlrLayerShellV1);
delegate_noop!(Program: ExtImageCaptureSourceV1);
delegate_noop!(Program: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Program: ExtImageCopyCaptureManagerV1);
delegate_noop!(Program: ignore WlShm);
delegate_noop!(Program: ignore WlOutput);

macro_rules! hears {
    ($object:ty, $data:ty, $event:ty, $heard:expr) => {
        impl Dispatch<$object, $data> for Program {
            fn event(
                program: &mut Self,
                object: &$object,
                event: $event,
                data: &$data,
                _: &Connection,
                handle: &QueueHandle<Self>,
            ) {
                let heard: fn(&mut Self, &$object, $event, &$data, &QueueHandle<Self>) = $heard;
                heard(program, object, event, data, handle);
            }
        }
    };
}

hears!(
    WlRegistry,
    GlobalListContents,
    wl_registry::Event,
    |_, _, _, _, _| {}
);
hears!(
    WlSurface,
    Place,
    wl_surface::Event,
    |program, _, event, place, handle| {
        if let (wl_surface::Event::Enter { output }, Place::Curtain) = (event, place) {
            program.is_on(output, handle);
        }
    }
);
hears!(
    WlBuffer,
    (),
    wl_buffer::Event,
    |program, buffer, _, (), _| program.is_free_again(buffer)
);
hears!(
    ZwlrLayerSurfaceV1,
    Place,
    zwlr_layer_surface_v1::Event,
    |program, _, event, place, _| match event {
        zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } => program.is_of(*place, serial, (width, height)),
        zwlr_layer_surface_v1::Event::Closed => program.is_closed(*place),
        _ => {}
    }
);
hears!(
    ExtImageCopyCaptureSessionV1,
    (),
    ext_image_copy_capture_session_v1::Event,
    |program, _, event, (), handle| program.hears_of_the_shot(event, handle)
);
hears!(
    ExtImageCopyCaptureFrameV1,
    (),
    ext_image_copy_capture_frame_v1::Event,
    |program, _, event, (), _| {
        if let Some(shot) = &mut program.shot {
            shot.hears_of_its_frame(event);
        }
    }
);
hears!(
    WlSeat,
    (),
    wl_seat::Event,
    |program, seat, event, (), handle| {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            let types = has.contains(wl_seat::Capability::Keyboard);
            let points = has.contains(wl_seat::Capability::Pointer);
            let shapes = program.shapes.as_ref();
            program.hands.have(seat, (types, points), shapes, handle);
        }
    }
);
hears!(
    WlKeyboard,
    (),
    wl_keyboard::Event,
    |program, _, event, (), _| match event {
        wl_keyboard::Event::Keymap {
            format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
            fd,
            size,
        } => {
            let locale = bach_keys::locale(|name| env::var_os(name));
            let keymap = bach_keys::handed(&fd, size);
            program.hands.keys = keymap.and_then(|keymap| Keys::read(keymap, &locale));
        }
        wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } => program.is_hit(key),
        wl_keyboard::Event::Modifiers {
            mods_depressed,
            mods_latched,
            mods_locked,
            group,
            ..
        } => {
            if let Some(keys) = &mut program.hands.keys {
                keys.stand([mods_depressed, mods_latched, mods_locked, group]);
            }
        }
        _ => {}
    }
);
hears!(
    WlPointer,
    (),
    wl_pointer::Event,
    |program, _, event, (), _| match event {
        wl_pointer::Event::Enter {
            serial,
            surface,
            surface_x,
            surface_y,
        } => {
            let place = surface.data::<Place>().copied();
            program
                .hands
                .come_over(place, serial, (surface_x, surface_y));
            program.points(false);
        }
        wl_pointer::Event::Leave { .. } => program.leaves_the_pointer(),
        wl_pointer::Event::Motion {
            surface_x,
            surface_y,
            ..
        } => {
            program.hands.at = (surface_x, surface_y);
            program.points(true);
        }
        wl_pointer::Event::Button {
            button: LEFT_BUTTON,
            state: WEnum::Value(state),
            ..
        } => match state {
            wl_pointer::ButtonState::Pressed => program.presses(),
            _ => program.lets_go(),
        },
        _ => {}
    }
);

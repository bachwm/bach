use bach_kit::hands::{LEFT_BUTTON, Mouse};
use bach_kit::hears;
use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::delegate_noop;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1;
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

hears!(Program, WlRegistry, GlobalListContents, |_, _, _, _, _| {});
hears!(
    Program,
    WlSurface,
    Place,
    |program, _, event, place, handle| {
        if let (wl_surface::Event::Enter { output }, Place::Curtain) = (event, place) {
            program.is_on(output, handle);
        }
    }
);
hears!(Program, WlBuffer, (), |program, buffer, _, (), _| program
    .is_free_again(buffer));
hears!(
    Program,
    ZwlrLayerSurfaceV1,
    Place,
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
    Program,
    ExtImageCopyCaptureSessionV1,
    (),
    |program, _, event, (), handle| program.hears_of_the_shot(event, handle)
);
hears!(
    Program,
    ExtImageCopyCaptureFrameV1,
    (),
    |program, _, event, (), _| {
        if let Some(shot) = &mut program.shot {
            shot.hears_of_its_frame(event);
        }
    }
);
hears!(Program, WlSeat, (), |program, seat, event, (), handle| {
    let shapes = program.shapes.as_ref();
    program.hands.hears_the_seat(seat, event, shapes, handle);
});
hears!(Program, WlKeyboard, (), |program, _, event, (), _| {
    if let Some(key) = program.hands.hears_the_keyboard(event) {
        program.is_hit(key);
    }
});
hears!(Program, WlPointer, (), |program, _, event, (), _| {
    match program.hands.hears_the_pointer(event) {
        Some(Mouse::Comes) => program.points(false),
        Some(Mouse::Moves) => program.points(true),
        Some(Mouse::Leaves) => program.loses_the_pointer(),
        Some(Mouse::Presses(LEFT_BUTTON, _)) => program.presses(),
        Some(Mouse::LetsGo(LEFT_BUTTON)) => program.lets_go(),
        _ => {}
    }
});

#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_void};
use std::os::fd::IntoRawFd;

use crate::Compositor;

const DESCRIPTOR_VERSION: u32 = 1;
const SERVER_VERSION: u32 = 3;
const INTEGRATION_VERSION: u32 = 1;
const POINTER_VERSION: u32 = 1;
const TOUCH_VERSION: u32 = 1;

#[repr(C)]
pub struct WlcsExtensionDescriptor {
    name: *const c_char,
    version: u32,
}

#[repr(C)]
pub struct WlcsIntegrationDescriptor {
    version: u32,
    num_extensions: usize,
    supported_extensions: *const WlcsExtensionDescriptor,
}

unsafe impl Sync for WlcsExtensionDescriptor {}
unsafe impl Sync for WlcsIntegrationDescriptor {}

#[repr(C)]
pub struct WlcsDisplayServer {
    version: u32,
    start: unsafe extern "C" fn(*mut WlcsDisplayServer),
    stop: unsafe extern "C" fn(*mut WlcsDisplayServer),
    create_client_socket: unsafe extern "C" fn(*mut WlcsDisplayServer) -> c_int,
    position_window_absolute:
        unsafe extern "C" fn(*mut WlcsDisplayServer, *mut c_void, *mut c_void, c_int, c_int),
    create_pointer: unsafe extern "C" fn(*mut WlcsDisplayServer) -> *mut WlcsPointer,
    create_touch: unsafe extern "C" fn(*mut WlcsDisplayServer) -> *mut WlcsTouch,
    get_descriptor:
        unsafe extern "C" fn(*const WlcsDisplayServer) -> *const WlcsIntegrationDescriptor,
    start_on_this_thread: Option<unsafe extern "C" fn(*mut WlcsDisplayServer, *mut c_void)>,
}

#[repr(C)]
pub struct WlcsPointer {
    version: u32,
    move_absolute: unsafe extern "C" fn(*mut WlcsPointer, i32, i32),
    move_relative: unsafe extern "C" fn(*mut WlcsPointer, i32, i32),
    button_up: unsafe extern "C" fn(*mut WlcsPointer, c_int),
    button_down: unsafe extern "C" fn(*mut WlcsPointer, c_int),
    destroy: unsafe extern "C" fn(*mut WlcsPointer),
}

#[repr(C)]
pub struct WlcsTouch {
    version: u32,
    touch_down: unsafe extern "C" fn(*mut WlcsTouch, i32, i32),
    touch_move: unsafe extern "C" fn(*mut WlcsTouch, i32, i32),
    touch_up: unsafe extern "C" fn(*mut WlcsTouch),
    destroy: unsafe extern "C" fn(*mut WlcsTouch),
}

#[repr(C)]
pub struct WlcsServerIntegration {
    version: u32,
    create_server: unsafe extern "C" fn(c_int, *const *const c_char) -> *mut WlcsDisplayServer,
    destroy_server: unsafe extern "C" fn(*mut WlcsDisplayServer),
}

static EXTENSIONS: [WlcsExtensionDescriptor; 3] = [
    WlcsExtensionDescriptor {
        name: c"wl_compositor".as_ptr(),
        version: 5,
    },
    WlcsExtensionDescriptor {
        name: c"wl_subcompositor".as_ptr(),
        version: 1,
    },
    WlcsExtensionDescriptor {
        name: c"xdg_wm_base".as_ptr(),
        version: 7,
    },
];

static DESCRIPTOR: WlcsIntegrationDescriptor = WlcsIntegrationDescriptor {
    version: DESCRIPTOR_VERSION,
    num_extensions: EXTENSIONS.len(),
    supported_extensions: EXTENSIONS.as_ptr(),
};

#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static wlcs_server_integration: WlcsServerIntegration = WlcsServerIntegration {
    version: INTEGRATION_VERSION,
    create_server,
    destroy_server,
};

#[repr(C)]
struct Handle {
    server: WlcsDisplayServer,
    compositor: Compositor,
}

unsafe fn compositor<'a>(server: *const WlcsDisplayServer) -> Option<&'a Compositor> {
    let handle = server.cast::<Handle>();
    unsafe { handle.as_ref() }.map(|handle| &handle.compositor)
}

unsafe extern "C" fn create_server(
    _argc: c_int,
    _argv: *const *const c_char,
) -> *mut WlcsDisplayServer {
    let handle = Box::new(Handle {
        server: WlcsDisplayServer {
            version: SERVER_VERSION,
            start,
            stop,
            create_client_socket,
            position_window_absolute,
            create_pointer,
            create_touch,
            get_descriptor,
            start_on_this_thread: None,
        },
        compositor: Compositor::default(),
    });
    Box::into_raw(handle).cast::<WlcsDisplayServer>()
}

unsafe extern "C" fn destroy_server(server: *mut WlcsDisplayServer) {
    if server.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(server.cast::<Handle>()) });
}

unsafe extern "C" fn start(server: *mut WlcsDisplayServer) {
    if let Some(compositor) = unsafe { compositor(server) }
        && let Err(error) = compositor.start()
    {
        eprintln!("bach-wlcs: {error}");
    }
}

unsafe extern "C" fn stop(server: *mut WlcsDisplayServer) {
    if let Some(compositor) = unsafe { compositor(server) } {
        compositor.stop();
    }
}

unsafe extern "C" fn create_client_socket(server: *mut WlcsDisplayServer) -> c_int {
    let Some(compositor) = (unsafe { compositor(server) }) else {
        return -1;
    };
    match compositor.client() {
        Ok(fd) => fd.into_raw_fd(),
        Err(error) => {
            eprintln!("bach-wlcs: cannot make a client socket: {error}");
            -1
        }
    }
}

unsafe extern "C" fn position_window_absolute(
    _server: *mut WlcsDisplayServer,
    _display: *mut c_void,
    _surface: *mut c_void,
    _x: c_int,
    _y: c_int,
) {
}

unsafe extern "C" fn create_pointer(_server: *mut WlcsDisplayServer) -> *mut WlcsPointer {
    Box::into_raw(Box::new(WlcsPointer {
        version: POINTER_VERSION,
        move_absolute: pointer_moves,
        move_relative: pointer_moves,
        button_up: pointer_button,
        button_down: pointer_button,
        destroy: destroy_pointer,
    }))
}

unsafe extern "C" fn pointer_moves(_pointer: *mut WlcsPointer, _x: i32, _y: i32) {}

unsafe extern "C" fn pointer_button(_pointer: *mut WlcsPointer, _button: c_int) {}

unsafe extern "C" fn destroy_pointer(pointer: *mut WlcsPointer) {
    if !pointer.is_null() {
        drop(unsafe { Box::from_raw(pointer) });
    }
}

unsafe extern "C" fn create_touch(_server: *mut WlcsDisplayServer) -> *mut WlcsTouch {
    Box::into_raw(Box::new(WlcsTouch {
        version: TOUCH_VERSION,
        touch_down: touch_moves,
        touch_move: touch_moves,
        touch_up,
        destroy: destroy_touch,
    }))
}

unsafe extern "C" fn touch_moves(_touch: *mut WlcsTouch, _x: i32, _y: i32) {}

unsafe extern "C" fn touch_up(_touch: *mut WlcsTouch) {}

unsafe extern "C" fn destroy_touch(touch: *mut WlcsTouch) {
    if !touch.is_null() {
        drop(unsafe { Box::from_raw(touch) });
    }
}

unsafe extern "C" fn get_descriptor(
    _server: *const WlcsDisplayServer,
) -> *const WlcsIntegrationDescriptor {
    &raw const DESCRIPTOR
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;
    use std::mem::{offset_of, size_of};
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::ptr;

    use super::*;

    #[test]
    fn the_structs_are_laid_out_as_wlcs_headers_say() {
        assert_eq!(size_of::<WlcsExtensionDescriptor>(), 16);
        assert_eq!(offset_of!(WlcsExtensionDescriptor, version), 8);
        assert_eq!(size_of::<WlcsIntegrationDescriptor>(), 24);
        assert_eq!(offset_of!(WlcsIntegrationDescriptor, num_extensions), 8);
        assert_eq!(
            offset_of!(WlcsIntegrationDescriptor, supported_extensions),
            16
        );
        assert_eq!(size_of::<WlcsDisplayServer>(), 72);
        assert_eq!(offset_of!(WlcsDisplayServer, start), 8);
        assert_eq!(offset_of!(WlcsDisplayServer, stop), 16);
        assert_eq!(offset_of!(WlcsDisplayServer, create_client_socket), 24);
        assert_eq!(offset_of!(WlcsDisplayServer, position_window_absolute), 32);
        assert_eq!(offset_of!(WlcsDisplayServer, create_pointer), 40);
        assert_eq!(offset_of!(WlcsDisplayServer, create_touch), 48);
        assert_eq!(offset_of!(WlcsDisplayServer, get_descriptor), 56);
        assert_eq!(offset_of!(WlcsDisplayServer, start_on_this_thread), 64);
        assert_eq!(size_of::<WlcsPointer>(), 48);
        assert_eq!(offset_of!(WlcsPointer, destroy), 40);
        assert_eq!(size_of::<WlcsTouch>(), 40);
        assert_eq!(offset_of!(WlcsTouch, destroy), 32);
        assert_eq!(size_of::<WlcsServerIntegration>(), 24);
        assert_eq!(offset_of!(WlcsServerIntegration, destroy_server), 16);
        assert_eq!(offset_of!(Handle, server), 0);
    }

    #[test]
    fn bach_offers_what_it_serves() {
        let descriptor = unsafe { &*get_descriptor(ptr::null()) };
        assert_eq!(descriptor.version, DESCRIPTOR_VERSION);
        assert_eq!(descriptor.num_extensions, EXTENSIONS.len());
        let offered: Vec<(&str, u32)> = EXTENSIONS
            .iter()
            .map(|extension| {
                let name = unsafe { CStr::from_ptr(extension.name) };
                (name.to_str().unwrap(), extension.version)
            })
            .collect();
        assert_eq!(
            offered,
            [
                ("wl_compositor", 5),
                ("wl_subcompositor", 1),
                ("xdg_wm_base", 7)
            ]
        );
    }

    #[test]
    fn wlcs_can_start_bach_take_a_socket_and_stop_it() {
        let integration = &wlcs_server_integration;
        assert_eq!(integration.version, INTEGRATION_VERSION);
        unsafe {
            let server = (integration.create_server)(0, ptr::null());
            assert!(!server.is_null());
            assert_eq!((*server).version, SERVER_VERSION);
            assert!((*server).start_on_this_thread.is_none());
            assert_eq!(((*server).create_client_socket)(server), -1);
            ((*server).start)(server);
            let fd = ((*server).create_client_socket)(server);
            assert!(fd >= 0);
            drop(OwnedFd::from_raw_fd(fd));
            ((*server).position_window_absolute)(server, ptr::null_mut(), ptr::null_mut(), 1, 2);
            let pointer = ((*server).create_pointer)(server);
            ((*pointer).move_absolute)(pointer, 1, 2);
            ((*pointer).button_down)(pointer, 272);
            ((*pointer).destroy)(pointer);
            let touch = ((*server).create_touch)(server);
            ((*touch).touch_down)(touch, 1, 2);
            ((*touch).touch_up)(touch);
            ((*touch).destroy)(touch);
            ((*server).stop)(server);
            assert_eq!(((*server).create_client_socket)(server), -1);
            ((*server).start)(server);
            (integration.destroy_server)(server);
            (integration.destroy_server)(ptr::null_mut());
            start(ptr::null_mut());
            stop(ptr::null_mut());
            assert_eq!(create_client_socket(ptr::null_mut()), -1);
        }
    }
}

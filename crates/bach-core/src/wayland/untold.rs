use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::Server;
use super::documented::{Offered, documented, told, with_everything};
use super::lock::LockedBy;
use super::locking::{LOCKED, Locker};
use super::wire::{Wire, bind, error, globals, hears_all, words};

const TYPES_AND_POINTS_FOR_NOBODY: [(&str, u32); 37] = [
    ("bach_wm_v1", 5),
    ("ext_background_effect_manager_v1", 1),
    ("ext_data_control_manager_v1", 1),
    ("ext_foreign_toplevel_image_capture_source_manager_v1", 1),
    ("ext_foreign_toplevel_list_v1", 1),
    ("ext_idle_notifier_v1", 2),
    ("ext_image_copy_capture_manager_v1", 1),
    ("ext_output_image_capture_source_manager_v1", 1),
    ("ext_session_lock_manager_v1", 1),
    ("ext_workspace_manager_v1", 1),
    ("org_kde_kwin_server_decoration_manager", 1),
    ("wl_compositor", 5),
    ("wl_data_device_manager", 3),
    ("wl_output", 4),
    ("wl_seat", 10),
    ("wl_shm", 2),
    ("wl_subcompositor", 1),
    ("wp_cursor_shape_manager_v1", 2),
    ("wp_fractional_scale_manager_v1", 1),
    ("wp_linux_drm_syncobj_manager_v1", 1),
    ("wp_presentation", 2),
    ("wp_security_context_manager_v1", 1),
    ("wp_viewporter", 1),
    ("xdg_activation_v1", 1),
    ("xdg_wm_base", 7),
    ("zwlr_data_control_manager_v1", 2),
    ("zwlr_layer_shell_v1", 5),
    ("zwlr_output_manager_v1", 4),
    ("zwp_idle_inhibit_manager_v1", 1),
    ("zwp_linux_dmabuf_v1", 5),
    ("zwp_pointer_constraints_v1", 1),
    ("zwp_pointer_gestures_v1", 3),
    ("zwp_primary_selection_device_manager_v1", 1),
    ("zwp_relative_pointer_manager_v1", 1),
    ("zwp_tablet_manager_v2", 1),
    ("zxdg_decoration_manager_v1", 2),
    ("zxdg_output_manager_v1", 3),
];

fn of_all() -> Vec<Offered> {
    documented(|row| row.when != "window manager")
}

fn of_sandboxed() -> Vec<Offered> {
    documented(|row| row.sandboxed)
}

fn connects(server: &mut Server, boxed: bool) -> Wire {
    let (ours, theirs) = UnixStream::pair().unwrap();
    theirs
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    if boxed {
        server.welcome_sandboxed(ours).unwrap();
    } else {
        server.welcome(ours).unwrap();
    }
    Wire {
        socket: theirs,
        next: 2,
    }
}

fn finds(server: &mut Server, wire: &mut Wire) -> (u32, Vec<(u32, String)>) {
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let events = wire.read(server);
    (registry, globals(&events, registry))
}

fn tells_no_more(server: &mut Server, early: &mut Wire, when: &str) {
    assert!(server.locked(), "{when}");
    assert_eq!(early.read(server), Vec::<u8>::new(), "{when}");
    assert_eq!(told(server, Server::welcome), of_all(), "{when}");
    let boxed = told(server, Server::welcome_sandboxed);
    assert_eq!(boxed, of_sandboxed(), "{when}");
    let mut open = connects(server, false);
    let (_, found) = finds(server, &mut open);
    let hidden = of_all()
        .into_iter()
        .filter(|global| !of_sandboxed().contains(global));
    for (interface, _) in hidden {
        let (name, _) = found.iter().find(|(_, one)| *one == interface).unwrap();
        let mut wire = connects(server, true);
        let (registry, _) = finds(server, &mut wire);
        let id = wire.id();
        wire.send(registry, 0, &bind(*name, &interface, 1, id));
        let events = wire.read(server);
        assert!(error(&events).is_some(), "{when}: {interface} was bound");
    }
}

#[test]
fn a_locked_session_tells_sandboxed_and_other_apps_of_nothing_more_than_an_open_one() {
    let mut server = with_everything();
    let mut early = connects(&mut server, true);
    finds(&mut server, &mut early);
    assert!(server.locks());
    tells_no_more(&mut server, &mut early, "Bach locked by itself");
    let mut locker = Locker::new(&mut server, "untold-locker");
    server.lock_shown();
    assert_eq!(locker.told(&mut server), [LOCKED]);
    assert_eq!(server.locked_by(), Some(LockedBy::Program));
    tells_no_more(&mut server, &mut early, "a lock program has the lock");
    drop(locker);
    hears_all(&mut server);
    tells_no_more(&mut server, &mut early, "the lock program is gone");
}

#[test]
fn nothing_that_bach_offers_lets_a_program_type_or_point_for_the_person() {
    let mut server = with_everything();
    let offered = told(&mut server, Server::welcome_window_manager);
    let reviewed = TYPES_AND_POINTS_FOR_NOBODY.map(|(name, version)| (name.to_string(), version));
    assert_eq!(
        offered, reviewed,
        "look whether what is new lets a program type or point for the person: if it does, it needs a test that it reaches only the lock while the session is locked (L.47)"
    );
}

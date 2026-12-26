use bach_config::Keyboard;
use bach_core::Server;
use bach_model::{DeviceId, PlaceId, Point, Size, Spot};

const NO_XKB: &str = "BACH_TEST_NO_XKB";
const UNKEYED: &str = "cannot build a keymap: apps get no keyboard";

#[test]
fn with_no_xkb_files_the_seat_has_no_keyboard_and_bach_says_so_and_goes_on() {
    if std::env::var_os(NO_XKB).is_none() {
        let run = again("with_no_xkb_files_the_seat_has_no_keyboard_and_bach_says_so_and_goes_on")
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        return;
    }
    let mut server = Server::new().unwrap();
    assert!(server.said().contains(&String::from(UNKEYED)));
    let german = Keyboard {
        layout: Some(String::from("de")),
        ..Keyboard::default()
    };
    server.keyboard(Some(&german));
    assert_eq!(server.said(), [UNKEYED]);
    server.screens(&[Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 1280,
            height: 720,
        },
    }]);
    server.key(30, true);
    server.pointer_to(500.0, 300.0);
    server.button(DeviceId(1), 0x110, true);
    server.button(DeviceId(1), 0x110, false);
    server.keys_up();
    server.dispatch().unwrap();
    assert_eq!(server.said(), Vec::<String>::new());
}

#[expect(
    clippy::disallowed_methods,
    reason = "this test program holds no D-Bus connection, so no descriptor can leak into the copy of itself that it starts without XKB files (ADR 0032, 0162)"
)]
fn again(test: &str) -> std::io::Result<std::process::Output> {
    std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", test, "--nocapture"])
        .env(NO_XKB, "1")
        .env("XKB_CONFIG_ROOT", "")
        .env("XKB_CONFIG_EXTRA_PATH", "")
        .env("XKB_CONFIG_VERSIONED_EXTENSIONS_PATH", "")
        .env("XKB_CONFIG_UNVERSIONED_EXTENSIONS_PATH", "")
        .env("XDG_CONFIG_HOME", "/nonexistent-bach-xkb")
        .env("HOME", "/nonexistent-bach-xkb")
        .output()
}

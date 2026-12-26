use rustix::fs::{MemfdFlags, memfd_create};

use super::*;

const ESCAPE: u32 = 1;
const TAB: u32 = 15;
const ENTER: u32 = 28;
const LETTER: u32 = 30;
const SPACE: u32 = 57;
const UP: u32 = 103;
const LEFT: u32 = 105;
const RIGHT: u32 = 106;
const DOWN: u32 = 108;
const BACKSPACE: u32 = 14;
const SHIFT_KEY: u32 = 42;
const HOME: u32 = 102;
const END: u32 = 107;
const DELETE: u32 = 111;
const SHIFT: u32 = 1;
const CONTROL: u32 = 4;
const DELAY: Duration = Duration::from_millis(600);
const EVERY: Duration = Duration::from_millis(40);

fn file(holds: &[u8]) -> OwnedFd {
    let file = memfd_create("keymap", MemfdFlags::CLOEXEC).unwrap();
    assert_eq!(rustix::io::write(&file, holds), Ok(holds.len()));
    file
}

fn keymap() -> Vec<u8> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let flags = xkb::KEYMAP_COMPILE_NO_FLAGS;
    let keymap = Keymap::new_from_names(&context, "", "", "us", "", None, flags).unwrap();
    let mut text = keymap
        .get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
        .into_bytes();
    text.push(0);
    text
}

fn keys() -> Keys {
    let mut keys = Keys::default();
    let text = keymap();
    keys.are(&file(&text), u32::try_from(text.len()).unwrap());
    keys.repeat(25, 600);
    keys
}

#[test]
fn each_key_means_one_thing() {
    let now = Instant::now();
    let mut keys = keys();
    for (code, key) in [
        (ESCAPE, Some(Key::Escape)),
        (TAB, Some(Key::Next)),
        (ENTER, Some(Key::Press)),
        (SPACE, Some(Key::Press)),
        (UP, Some(Key::Up)),
        (DOWN, Some(Key::Down)),
        (LEFT, Some(Key::Left)),
        (RIGHT, Some(Key::Right)),
        (LETTER, None),
        (u32::MAX, None),
    ] {
        assert_eq!(keys.pressed(code, now, false), key, "{code}");
    }
    keys.stand([SHIFT, 0, 0, 0]);
    assert_eq!(keys.pressed(TAB, now, false), Some(Key::Before));
    keys.stand([CONTROL, 0, 0, 0]);
    assert_eq!(keys.pressed(ENTER, now, false), None);
}

#[test]
fn a_held_key_repeats_until_it_or_another_one_changes() {
    let now = Instant::now();
    let mut keys = keys();
    keys.pressed(TAB, now, false);
    assert_eq!(keys.wakes_at(), Some(now + DELAY));
    assert_eq!(keys.repeated(now), None);
    let then = now + DELAY;
    assert_eq!(keys.repeated(then), Some(Key::Next));
    assert_eq!(keys.repeated(then), None);
    assert_eq!(keys.repeated(then + EVERY), Some(Key::Next));
    keys.is_let_go(LETTER);
    assert!(keys.wakes_at().is_some());
    keys.is_let_go(TAB);
    assert_eq!(keys.wakes_at(), None);
    for code in [ENTER, SPACE, ESCAPE, LETTER] {
        keys.pressed(TAB, now, false);
        keys.pressed(code, now, false);
        assert_eq!(keys.wakes_at(), None, "{code}");
    }
    keys.pressed(DOWN, now, false);
    keys.stop();
    assert_eq!(keys.wakes_at(), None);
    keys.pressed(DOWN, now, false);
    keys.repeat(0, 600);
    assert_eq!(keys.wakes_at(), None);
    keys.pressed(DOWN, now, false);
    assert_eq!(keys.wakes_at(), None);
}

#[test]
fn a_keymap_that_cannot_be_read_gives_no_keys() {
    let now = Instant::now();
    let text = keymap();
    for (holds, size) in [
        (&b""[..], 0),
        (b"nonsense", 8),
        (b"\xff\xfe", 2),
        (&text, 100),
        (&text, u32::MAX),
    ] {
        let mut keys = keys();
        keys.are(&file(holds), size);
        assert_eq!(keys.pressed(ENTER, now, false), None);
    }
}

#[test]
fn while_a_name_is_typed_keys_mean_letters() {
    let now = Instant::now();
    let mut keys = keys();
    for (code, key) in [
        (LETTER, Some(Key::Typed('a'))),
        (SPACE, Some(Key::Typed(' '))),
        (LEFT, Some(Key::Left)),
        (RIGHT, Some(Key::Right)),
        (HOME, Some(Key::First)),
        (END, Some(Key::Last)),
        (BACKSPACE, Some(Key::Rub)),
        (DELETE, Some(Key::Erase)),
        (TAB, Some(Key::Next)),
        (ENTER, Some(Key::Press)),
        (ESCAPE, Some(Key::Escape)),
        (SHIFT_KEY, None),
    ] {
        assert_eq!(keys.pressed(code, now, true), key, "{code}");
    }
    for code in [HOME, END, BACKSPACE, DELETE] {
        assert_eq!(keys.pressed(code, now, false), None, "{code}");
    }
    keys.stand([SHIFT, 0, 0, 0]);
    assert_eq!(keys.pressed(LETTER, now, true), Some(Key::Typed('A')));
    assert_eq!(keys.repeated(now + DELAY), Some(Key::Typed('A')));
    keys.stand([CONTROL, 0, 0, 0]);
    assert_eq!(keys.pressed(LETTER, now, true), None);
}

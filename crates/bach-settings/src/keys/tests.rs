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

fn keys() -> Keys {
    bach_kit::keys::trying::keys("us", "", "").unwrap()
}

#[test]
fn each_key_means_one_thing() {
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
        assert_eq!(read(&mut keys, code, false), key, "{code}");
    }
    keys.stand([SHIFT, 0, 0, 0]);
    assert_eq!(read(&mut keys, TAB, false), Some(Key::Before));
    keys.stand([CONTROL, 0, 0, 0]);
    assert_eq!(read(&mut keys, ENTER, false), None);
}

#[test]
fn while_a_name_is_typed_keys_mean_letters() {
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
        assert_eq!(read(&mut keys, code, true), key, "{code}");
    }
    for code in [HOME, END, BACKSPACE, DELETE] {
        assert_eq!(read(&mut keys, code, false), None, "{code}");
    }
    keys.stand([SHIFT, 0, 0, 0]);
    assert_eq!(read(&mut keys, LETTER, true), Some(Key::Typed('A')));
    keys.stand([CONTROL, 0, 0, 0]);
    assert_eq!(read(&mut keys, LETTER, true), None);
}

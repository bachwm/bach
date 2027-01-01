use std::time::Duration;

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

const QUOTE: u32 = 40;
const LETTER_E: u32 = 18;
const DELAY: Duration = Duration::from_millis(600);
const EVERY: Duration = Duration::from_millis(40);

fn hits(kind: &str) -> Hits {
    let mut hits = Hits::default();
    hits.keyboard
        .has_keys(bach_kit::keys::trying::keys("us", kind, ""));
    hits.keyboard.repeats(25, 600);
    hits
}

fn stands(hits: &mut Hits, with: u32) {
    hits.keyboard.keys.as_mut().unwrap().stand([with, 0, 0, 0]);
}

#[test]
fn each_key_means_one_thing() {
    let now = Instant::now();
    let mut hits = hits("");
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
        assert_eq!(hits.hit(code, false, now), Vec::from_iter(key), "{code}");
    }
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(TAB, false, now), [Key::Before]);
    stands(&mut hits, CONTROL);
    assert_eq!(hits.hit(ENTER, false, now), []);
}

#[test]
fn while_a_name_is_typed_keys_mean_letters() {
    let now = Instant::now();
    let mut hits = hits("");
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
        assert_eq!(hits.hit(code, true, now), Vec::from_iter(key), "{code}");
    }
    for code in [HOME, END, BACKSPACE, DELETE] {
        assert_eq!(hits.hit(code, false, now), [], "{code}");
    }
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(LETTER, true, now), [Key::Typed('A')]);
    stands(&mut hits, CONTROL);
    assert_eq!(hits.hit(LETTER, true, now), []);
}

#[test]
fn a_dead_key_makes_letters_only_while_a_name_is_typed() {
    let now = Instant::now();
    let mut hits = hits("intl");
    assert_eq!(hits.hit(QUOTE, true, now), []);
    assert_eq!(hits.hit(LETTER_E, true, now), [Key::Typed('é')]);
    assert_eq!(hits.hit(QUOTE, true, now), []);
    let both = ['a', '\u{301}'].map(Key::Typed);
    assert_eq!(hits.hit(LETTER, true, now), both);
    assert_eq!(hits.hit(QUOTE, false, now), []);
    assert_eq!(hits.hit(SPACE, false, now), [Key::Press]);
}

#[test]
fn only_keys_that_move_or_type_come_again_while_they_are_held() {
    let now = Instant::now();
    for (code, typing, comes) in [
        (TAB, false, true),
        (RIGHT, false, true),
        (LETTER, true, true),
        (SPACE, true, true),
        (BACKSPACE, true, true),
        (ENTER, false, false),
        (ENTER, true, false),
        (SPACE, false, false),
        (ESCAPE, true, false),
        (LETTER, false, false),
    ] {
        let mut hits = hits("");
        let meant = hits.hit(code, typing, now);
        assert_eq!(hits.again(now), [], "{code}");
        let again = hits.again(now + DELAY);
        assert_eq!(again, if comes { meant } else { Vec::new() }, "{code}");
    }
}

#[test]
fn a_held_key_keeps_what_it_meant_when_shift_is_let_go() {
    let now = Instant::now();
    let mut hits = hits("");
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(TAB, false, now), [Key::Before]);
    stands(&mut hits, 0);
    assert_eq!(hits.again(now + DELAY), [Key::Before]);
    assert_eq!(hits.again(now + DELAY + EVERY), [Key::Before]);
}

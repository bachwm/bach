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
        assert_eq!(
            hits.hit(code, Front::Page, now),
            Vec::from_iter(key),
            "{code}"
        );
    }
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(TAB, Front::Page, now), [Key::Before]);
    stands(&mut hits, CONTROL);
    assert_eq!(hits.hit(ENTER, Front::Page, now), []);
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
        assert_eq!(
            hits.hit(code, Front::Name, now),
            Vec::from_iter(key),
            "{code}"
        );
    }
    for code in [HOME, END, BACKSPACE, DELETE] {
        assert_eq!(hits.hit(code, Front::Page, now), [], "{code}");
    }
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(LETTER, Front::Name, now), [Key::Typed('A')]);
    stands(&mut hits, CONTROL);
    assert_eq!(hits.hit(LETTER, Front::Name, now), []);
}

#[test]
fn a_dead_key_makes_letters_only_while_a_name_is_typed() {
    let now = Instant::now();
    let mut hits = hits("intl");
    assert_eq!(hits.hit(QUOTE, Front::Name, now), []);
    assert_eq!(hits.hit(LETTER_E, Front::Name, now), [Key::Typed('é')]);
    assert_eq!(hits.hit(QUOTE, Front::Name, now), []);
    let both = ['a', '\u{301}'].map(Key::Typed);
    assert_eq!(hits.hit(LETTER, Front::Name, now), both);
    assert_eq!(hits.hit(QUOTE, Front::Page, now), []);
    assert_eq!(hits.hit(SPACE, Front::Page, now), [Key::Press]);
}

#[test]
fn only_keys_that_move_or_type_come_again_while_they_are_held() {
    let now = Instant::now();
    for (code, front, comes) in [
        (TAB, Front::Page, true),
        (RIGHT, Front::Page, true),
        (LETTER, Front::Name, true),
        (SPACE, Front::Name, true),
        (BACKSPACE, Front::Name, true),
        (ENTER, Front::Page, false),
        (ENTER, Front::Name, false),
        (SPACE, Front::Page, false),
        (ESCAPE, Front::Name, false),
        (LETTER, Front::Page, false),
    ] {
        let mut hits = hits("");
        let meant = hits.hit(code, front, now);
        assert_eq!(hits.again(front, now), [], "{code}");
        let again = hits.again(front, now + DELAY);
        assert_eq!(again, if comes { meant } else { Vec::new() }, "{code}");
    }
}

#[test]
fn a_held_key_keeps_what_it_meant_when_shift_is_let_go() {
    let now = Instant::now();
    let mut hits = hits("");
    stands(&mut hits, SHIFT);
    assert_eq!(hits.hit(TAB, Front::Page, now), [Key::Before]);
    stands(&mut hits, 0);
    assert_eq!(hits.again(Front::Page, now + DELAY), [Key::Before]);
    assert_eq!(hits.again(Front::Page, now + DELAY + EVERY), [Key::Before]);
}

#[test]
fn a_held_key_ends_where_a_question_begins() {
    let now = Instant::now();
    for (from, to) in [
        (Front::Page, Front::Question),
        (Front::Page, Front::Name),
        (Front::Name, Front::Question),
        (Front::Question, Front::Page),
    ] {
        let mut hits = hits("");
        assert_eq!(hits.hit(DOWN, from, now), [Key::Down]);
        assert_eq!(hits.again(to, now + DELAY), []);
        assert_eq!(hits.again(from, now + DELAY), []);
    }
}

#[test]
fn the_first_keys_in_a_name_count_however_soon_they_come() {
    let now = Instant::now();
    let mut hits = hits("intl");
    assert_eq!(hits.hit(ENTER, Front::Page, now), [Key::Press]);
    assert_eq!(hits.hit(QUOTE, Front::Name, now), []);
    assert_eq!(hits.again(Front::Name, now), []);
    let e = [Key::Typed('é')];
    assert_eq!(hits.hit(LETTER_E, Front::Name, now), e);
    assert_eq!(hits.again(Front::Name, now + DELAY), e);
}

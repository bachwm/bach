use std::ffi::OsString;

use super::*;

const CHRISTMAS_EVE: (i32, u8, u8) = (2026, 12, 24);
const THURSDAY: u8 = 4;

fn only(name: &str) -> impl Fn(&str) -> Option<OsString> {
    move |asked| (asked == "LANG").then(|| name.into())
}

fn told(name: &str, can_be_drawn: impl Fn(&str) -> bool + Copy) -> [String; 3] {
    let dates = Dates::named(only(name));
    let Time { digits, beside } = dates.time(21, 5, can_be_drawn);
    let date = dates.date(CHRISTMAS_EVE, THURSDAY, can_be_drawn);
    [digits, beside, date]
}

#[test]
fn the_clock_and_the_date_are_those_of_the_locale() {
    let all = [
        ("en_US.UTF-8", "9:05", "PM", "Thursday, December 24"),
        ("en_GB.UTF-8", "21:05", "", "Thursday 24 December"),
        ("en_IL", "21:05", "", "Thursday 24 December"),
        ("ru_RU.UTF-8", "21:05", "", "четверг, 24 декабря"),
        ("de_DE@euro", "21:05", "", "Donnerstag, 24. Dezember"),
        ("fr_CA.utf8", "21 h 05", "", "jeudi 24 décembre"),
        ("bg_BG.UTF-8", "21:05", "ч.", "четвъртък, 24 декември"),
        ("sr_RS.UTF-8", "21:05", "", "четвртак 24. децембар"),
        ("sr_RS.UTF-8@latin", "21:05", "", "četvrtak 24. decembar"),
        ("he_IL.UTF-8", "21:05", "", "יום חמישי, 24 בדצמבר"),
    ];
    for (name, digits, beside, date) in all {
        assert_eq!(told(name, |_| true), [digits, beside, date], "{name}");
    }
}

#[test]
fn what_nobody_knows_is_english_with_24_hours() {
    let odd = [
        "",
        "C",
        "C.UTF-8",
        "POSIX",
        "xx_YY.UTF-8",
        "en_US_x",
        "../../etc",
        "русский",
        "ar-u-nu-arab",
        "@",
        "_",
        "_DE.UTF-8",
        "ru_.UTF-8",
        "ru_@latin",
        "@latin",
    ];
    for name in odd {
        assert_eq!(
            told(name, |_| true),
            ["21:05", "", "Thursday, 24 December"],
            "{name}"
        );
        assert_eq!(Numbers::named(only(name)), Numbers::default(), "{name}");
    }
    let long = "a".repeat(1 << 16);
    assert_eq!(told(&long, |_| true)[0], "21:05");
}

#[test]
fn what_the_font_lacks_is_english_with_24_hours() {
    let latin = |text: &str| text.chars().all(|letter| u32::from(letter) < 0x250);
    let plain = ["21:05", "", "Thursday, 24 December"];
    assert_eq!(told("he_IL.UTF-8", latin), plain);
    assert_eq!(told("ar_EG.UTF-8", latin), plain);
    assert_eq!(told("ko_KR.UTF-8", latin), plain);
}

#[test]
fn digits_are_always_those_that_every_font_has() {
    for name in ["ar_EG", "fa_IR", "ne_NP", "my_MM", "bn_BD"] {
        let [digits, ..] = told(name, |_| true);
        assert!(["9:05", "21:05"].contains(&digits.as_str()), "{name}");
    }
}

#[test]
fn a_day_that_no_calendar_has_is_still_said() {
    let dates = Dates::named(only("ru_RU"));
    assert_eq!(dates.date((2026, 13, 40), 9, |_| true), ", 40 ");
    assert_eq!(dates.time(77, 99, |_| true).digits, "77:99");
}

#[test]
fn a_number_has_the_mark_of_the_locale() {
    let written = |name| Numbers::named(only(name)).written("59.94");
    assert_eq!(written("en_US.UTF-8"), "59.94");
    assert_eq!(written("ru_RU.UTF-8"), "59,94");
    assert_eq!(written("de_CH.UTF-8"), "59.94");
    assert_eq!(written("de_DE.UTF-8"), "59,94");
    assert_eq!(written("ar_EG.UTF-8"), "59.94");
}

#[test]
fn the_first_that_the_session_names_counts() {
    let given = |given: [&'static str; 4]| {
        move |asked: &str| {
            let at = ["LC_ALL", "LC_TIME", "LC_NUMERIC", "LANG"];
            let at = at.iter().position(|name| *name == asked)?;
            Some(given[at].into())
        }
    };
    let mixed = given(["", "en_GB", "ru_RU", "en_US"]);
    assert_eq!(named("LC_TIME", mixed), Some("en_GB".into()));
    assert_eq!(named("LC_MESSAGES", mixed), Some("en_US".into()));
    assert_eq!(Numbers::named(mixed).written("1.5"), "1,5");
    let all = given(["C", "en_GB", "ru_RU", "en_US"]);
    assert_eq!(named("LC_TIME", all), Some("C".into()));
    assert_eq!(named("LC_TIME", given([""; 4])), None);
    assert_eq!(named("LC_TIME", |_| None), None);
}

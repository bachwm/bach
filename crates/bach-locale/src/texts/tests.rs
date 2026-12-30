use std::collections::BTreeSet;

use super::*;

fn named(name: &'static str) -> Texts {
    Texts::of_the_lock(move |asked| (asked == "LC_MESSAGES").then(|| name.into()))
}

fn names(texts: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let texts = texts
        .lines()
        .filter(|line| line.starts_with(|first: char| first.is_ascii_lowercase()))
        .filter_map(|line| line.split_once(" = "));
    for (name, _) in texts {
        assert!(names.insert(name), "{name} is there twice");
    }
    names
}

fn values(texts: &str, name: &str) -> BTreeSet<String> {
    let start = format!("\n{name} = ");
    let whole = format!("\n{texts}");
    let text = whole.split_once(&start).map_or("", |(_, rest)| rest);
    let lines = text.lines().enumerate();
    let own = lines.take_while(|(at, line)| *at == 0 || line.starts_with([' ', '}']));
    own.flat_map(|(_, line)| line.split('$').skip(1))
        .map(|rest| rest.split(|end: char| !end.is_alphanumeric()).next())
        .map(|value| value.unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn each_language_has_every_text_with_the_same_values() {
    for language in LANGUAGES {
        for (own, english) in [
            (language.lock, ENGLISH.lock),
            (language.login, ENGLISH.login),
            (language.settings, ENGLISH.settings),
            (language.power, ENGLISH.power),
            (language.overview, ENGLISH.overview),
            (language.screenshot, ENGLISH.screenshot),
            (language.tablet, ENGLISH.tablet),
        ] {
            assert!(FluentResource::try_new(own.to_owned()).is_ok());
            assert_eq!(names(own), names(english), "{}", language.name);
            for name in names(english) {
                assert_eq!(
                    values(own, name),
                    values(english, name),
                    "{name} in {}",
                    language.name
                );
            }
        }
    }
    assert_eq!(
        values(include_str!("../../texts/en/lock.ftl"), "wait"),
        ["seconds".to_owned()].into()
    );
}

#[test]
fn the_login_has_the_texts_of_the_lock_as_well_and_changes_none_of_them() {
    let texts = Texts::of_the_login(|_| Some("ru_RU.UTF-8".into()));
    assert_eq!(texts.text("press-enter"), "Нажмите Enter");
    assert_eq!(texts.text("shut-down"), "Выключить");
    let both = names(ENGLISH.lock)
        .intersection(&names(ENGLISH.login))
        .count();
    assert_eq!(both, 0);
}

#[test]
fn russian_counts_as_russian_does() {
    let texts = named("ru_RU.UTF-8");
    let waits = [
        (1, "Подождите 1 секунду."),
        (2, "Подождите 2 секунды."),
        (5, "Подождите 5 секунд."),
        (11, "Подождите 11 секунд."),
        (21, "Подождите 21 секунду."),
        (86_400, "Подождите 86400 секунд."),
    ];
    for (seconds, text) in waits {
        assert_eq!(texts.with("wait", [("seconds", seconds.into())]), text);
        let after = texts.with("wrong-password-wait", [("seconds", seconds.into())]);
        assert_eq!(after, format!("Неверный пароль. {text}"));
    }
}

#[test]
fn russian_counts_the_windows_that_were_found() {
    let texts =
        Texts::of_the_overview(|variable| (variable == "LANG").then(|| "ru_RU.UTF-8".into()));
    let found = [
        (1, "1 окно"),
        (2, "2 окна"),
        (5, "5 окон"),
        (11, "11 окон"),
        (21, "21 окно"),
    ];
    for (windows, text) in found {
        assert_eq!(texts.with("windows", [("count", windows.into())]), text);
    }
}

#[test]
fn hebrew_runs_leftwards_and_keeps_each_value_in_one_piece() {
    let texts = named("he_IL.UTF-8");
    assert!(texts.run_leftwards() && !named("ru_RU.UTF-8").run_leftwards());
    assert_eq!(texts.text("caps-lock"), "\u{200f}Caps Lock פעיל");
    let waits = [
        (1, "יש להמתין שנייה אחת."),
        (2, "יש להמתין שתי שניות."),
        (11, "יש להמתין \u{2068}11\u{2069} שניות."),
        (20, "יש להמתין \u{2068}20\u{2069} שניות."),
    ];
    for (seconds, text) in waits {
        let after = texts.with("wrong-password-wait", [("seconds", seconds.into())]);
        assert_eq!(after, format!("\u{200f}סיסמה שגויה. {text}"));
    }
}

#[test]
fn a_value_that_runs_leftwards_stays_in_one_piece_in_english_too() {
    for name in ["2 בית", "בית 2"] {
        let asked = Texts::of_the_settings(|_| Some("en_US.UTF-8".into()))
            .with("delete-profile", [("name", name.into())]);
        assert_eq!(asked, format!("Delete \u{2068}{name}\u{2069}?"));
    }
    assert_eq!(piece("Büro 2"), "Büro 2");
}

#[test]
fn a_list_runs_as_its_language_does() {
    let parts = ["Dell".to_owned(), "מסך".to_owned()];
    assert_eq!(
        named("en_US.UTF-8").list(&parts),
        "Dell, \u{2068}מסך\u{2069}"
    );
    let list = named("he_IL.UTF-8").list(&parts);
    assert_eq!(list, "\u{200f}\u{2068}Dell\u{2069}, \u{2068}מסך\u{2069}");
}

#[test]
fn a_language_without_texts_is_english() {
    for name in [
        "",
        "C",
        "de_DE.UTF-8",
        "xx_YY",
        "_RU",
        "ru_.UTF-8",
        "русский",
        "@",
    ] {
        assert_eq!(named(name).text("press-enter"), "Press Enter", "{name}");
    }
    assert_eq!(named("ru").text("press-enter"), "Нажмите Enter");
}

#[test]
fn a_text_that_fails_is_shown_in_english_and_a_lost_one_by_its_name() {
    let mut texts = named("ru_RU.UTF-8");
    texts.own = bundle(
        &LANGUAGES[1],
        &["press-enter = { $lost }\nchecking = Проверка"],
    );
    assert_eq!(texts.text("press-enter"), "Press Enter");
    assert_eq!(texts.text("password"), "Password");
    assert_eq!(texts.text("checking"), "Проверка");
    assert_eq!(texts.text("no-such-text"), "no-such-text");
}

#[test]
fn a_value_is_shown_as_it_is() {
    let why = "{ wait } $seconds\u{202e}";
    let text = named("en_US").with("cannot-check", [("why", why.into())]);
    assert_eq!(text, format!("This computer cannot check passwords: {why}"));
}

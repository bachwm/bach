use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_locale::Texts;

use crate::entry::Entry;
use crate::look::{Field, Ink, Note, Typed};
use bach_kit::keys::Stands;

const TEXTS: usize = 9;
const PAGE: u64 = 6;
const SHORT: u64 = 2;
const LONGEST_WAIT: u64 = 86_400;

pub struct Talk {
    texts: Rc<Texts>,
    asked: bool,
    checking: bool,
    sent: bool,
    refused: bool,
    wrong: u32,
    until: Option<Instant>,
    unable: Option<String>,
    uncovered: bool,
    says: Vec<String>,
    read_from: Instant,
}

impl Talk {
    pub fn new(texts: Rc<Texts>, now: Instant) -> Self {
        Self {
            texts,
            asked: false,
            checking: false,
            sent: false,
            refused: false,
            wrong: 0,
            until: None,
            unable: None,
            uncovered: false,
            says: Vec::new(),
            read_from: now,
        }
    }

    pub fn hears(&mut self, said: &str, now: Instant) {
        let (word, rest) = said.split_once(' ').unwrap_or((said, ""));
        match word {
            "ask" => {
                self.asked = true;
                self.checking = false;
                self.until = None;
            }
            "checking" => self.begins_a_check(now),
            "wrong" => {
                self.checking = false;
                self.refused = self.sent;
                self.wrong = rest.parse().unwrap_or(self.wrong);
            }
            "wait" => {
                self.asked = false;
                self.checking = false;
                let seconds = rest.parse().unwrap_or(0).min(LONGEST_WAIT);
                self.until = Some(now + Duration::from_secs(seconds));
            }
            "says" if self.says.len() < TEXTS => {
                if self.says.is_empty() {
                    self.read_from = now;
                }
                self.says.push(rest.to_string());
            }
            "unable" => {
                self.checking = false;
                self.refused = false;
                self.unable = Some(rest.to_string());
            }
            _ => {}
        }
    }

    fn begins_a_check(&mut self, now: Instant) {
        self.asked = false;
        self.checking = true;
        self.refused = false;
        self.until = None;
        self.unable = None;
        self.says.clear();
        self.read_from = now;
    }

    pub fn is_uncovered(&mut self, uncovered: bool) {
        self.uncovered = uncovered;
    }

    pub fn sends(&mut self, entry: &Entry, now: Instant) -> bool {
        let sends = self.asked && !entry.is_empty();
        if sends {
            self.sent = true;
            self.begins_a_check(now);
        }
        sends
    }

    pub fn begins_to_type(&mut self) {
        self.refused = false;
    }

    pub fn changes_at(&self, now: Instant) -> Instant {
        let turns = self.read_from + Duration::from_secs((self.turn(now) + 1) * PAGE);
        let counts = self.until.zip(self.waits(now)).and_then(|(until, left)| {
            let after = Duration::from_secs(left - 1);
            until.checked_sub(after)
        });
        counts.map_or(turns, |counts| counts.min(turns))
    }

    fn turn(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.read_from).as_secs() / PAGE
    }

    fn waits(&self, now: Instant) -> Option<u64> {
        let left = self.until?.saturating_duration_since(now);
        let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
        (seconds > 0).then_some(seconds)
    }

    pub fn field(&self, entry: &Entry, keys: Option<&Stands>, now: Instant) -> Field {
        let (first, ink) = self.first(entry, now);
        let mut notes = vec![note(first, ink)];
        if self.uncovered {
            notes.push(note(self.texts.text("uncovered"), Ink::Troubled));
        }
        let mut more: Vec<_> = self
            .says
            .iter()
            .map(|text| note(text, Ink::Plain))
            .collect();
        match keys {
            None => notes.push(note(self.texts.text("no-keyboard"), Ink::Troubled)),
            Some(keys) => {
                if keys.caps_lock {
                    notes.push(note(self.texts.text("caps-lock"), Ink::Plain));
                }
                if keys.keypad_off {
                    notes.push(note(self.texts.text("num-lock"), Ink::Plain));
                }
            }
        }
        match self.wrong {
            0 => {}
            1 if self.refused => {}
            count => {
                let text = self.texts.with("wrong-since", [("count", count.into())]);
                more.push(note(text, Ink::Quiet));
            }
        }
        Field {
            prompt: self.texts.text("password"),
            typed: Typed::Dots(entry.letters()),
            layout: keys.map(|keys| keys.layout.clone()).unwrap_or_default(),
            refused: self.refused || entry.is_void(),
            notes,
            more,
            turn: self.turn(now),
            everywhere: self.uncovered,
        }
    }

    fn first(&self, entry: &Entry, now: Instant) -> (String, Ink) {
        let left = self.waits(now);
        let texts = &self.texts;
        let waits = |name, left: u64| texts.with(name, [("seconds", left.into())]);
        if entry.is_void() {
            return (texts.text("too-long"), Ink::Troubled);
        }
        if self.checking {
            return (texts.text("checking"), Ink::Plain);
        }
        if let Some(why) = &self.unable {
            let text = texts.with("cannot-check", [("why", why.as_str().into())]);
            return (text, Ink::Troubled);
        }
        if self.refused {
            let long = left.filter(|left| *left > SHORT);
            let text = long.map_or_else(
                || texts.text("wrong-password"),
                |left| waits("wrong-password-wait", left),
            );
            return (text, Ink::Troubled);
        }
        let text = match left {
            Some(left) => waits("wait", left),
            None if entry.is_empty() => texts.text("type-your-password"),
            None => texts.text("press-enter"),
        };
        (text, Ink::Plain)
    }
}

fn note(text: impl Into<String>, ink: Ink) -> Note {
    Note {
        text: text.into(),
        ink,
    }
}

#[cfg(test)]
mod tests {
    use bach_secret::Secret;

    use super::*;
    use crate::look::{Faces, Scene};

    const LAYOUT: &str = "en";

    struct Told {
        talk: Talk,
        entry: Entry,
        begun: Instant,
        at: Duration,
    }

    impl Told {
        fn new() -> Self {
            Self::named("en_US.UTF-8")
        }

        fn named(name: &'static str) -> Self {
            let texts = Texts::of_the_lock(|_| Some(name.into()));
            let begun = Instant::now();
            Self {
                talk: Talk::new(Rc::new(texts), begun),
                entry: Entry::from(Secret::empty()),
                begun,
                at: Duration::ZERO,
            }
        }

        fn hears(&mut self, said: &str) {
            self.talk.hears(said, self.begun + self.at);
        }

        fn types(&mut self, word: &str) {
            if self.entry.is_empty() {
                self.talk.begins_to_type();
            }
            word.chars().for_each(|letter| self.entry.takes(letter));
        }

        fn sends(&mut self) -> bool {
            let sends = self.talk.sends(&self.entry, self.begun + self.at);
            if sends {
                self.entry.wipes();
            }
            sends
        }

        fn after(&mut self, millis: u64) -> Vec<String> {
            self.at += Duration::from_millis(millis);
            self.shows()
        }

        fn shows(&self) -> Vec<String> {
            let keys = Stands {
                layout: LAYOUT.to_string(),
                ..Stands::default()
            };
            let field = self
                .talk
                .field(&self.entry, Some(&keys), self.begun + self.at);
            assert_eq!(field.layout, LAYOUT);
            let notes = field.notes.into_iter().chain(field.more);
            notes.map(|note| note.text).collect()
        }

        fn is_red(&self) -> bool {
            let now = self.begun + self.at;
            self.talk.field(&self.entry, None, now).refused
        }
    }

    #[test]
    fn a_password_is_sent_once_for_each_question() {
        let mut told = Told::new();
        told.types("hunter2");
        assert!(!told.sends());
        told.hears("ask");
        assert!(told.sends() && !told.sends());
        told.types("hunter2");
        assert!(!told.sends());
        told.hears("checking");
        assert!(!told.sends());
        told.hears("wrong 1");
        assert!(!told.sends());
        told.hears("wait 2");
        assert!(!told.sends());
        assert_eq!(told.entry.typed(), b"hunter2");
        told.hears("ask");
        assert!(told.sends());
        told.hears("ask");
        assert!(!told.sends(), "an empty field");
        told.types("a");
        told.hears("ask");
        assert!(told.sends(), "asked anew after a sleep");
    }

    #[test]
    fn it_says_what_happens_from_the_first_letter_to_the_second_try() {
        let mut told = Told::new();
        assert_eq!(told.shows(), ["Type your password"]);
        told.hears("ask");
        told.types("hunter3");
        assert_eq!(told.shows(), ["Press Enter"]);
        assert!(told.sends());
        assert_eq!(told.shows(), ["Checking"]);
        told.hears("checking");
        told.hears("says The account is locked for 10 minutes.");
        told.hears("wrong 1");
        assert_eq!(
            told.shows(),
            [
                "Wrong password. Try again.",
                "The account is locked for 10 minutes."
            ]
        );
        assert!(told.is_red());
        told.hears("wait 2");
        assert_eq!(told.shows()[0], "Wrong password. Try again.");
        told.types("h");
        assert!(!told.is_red());
        assert_eq!(
            told.shows(),
            [
                "Wait 2 seconds.",
                "The account is locked for 10 minutes.",
                "1 wrong password since the lock"
            ]
        );
        assert_eq!(told.after(1_000)[0], "Wait 1 second.");
        assert_eq!(told.after(1_000)[0], "Press Enter");
        told.hears("ask");
        assert!(told.sends());
        assert_eq!(
            told.shows(),
            ["Checking", "1 wrong password since the lock"]
        );
    }

    #[test]
    fn a_long_wait_counts_down_and_says_when_it_changes() {
        let mut told = Told::new();
        told.hears("ask");
        told.types("hunter3");
        told.sends();
        told.hears("wrong 5");
        told.hears("wait 30");
        assert_eq!(
            told.shows(),
            [
                "Wrong password. Wait 30 seconds.",
                "5 wrong passwords since the lock"
            ]
        );
        let changes = |told: &Told| {
            let now = told.begun + told.at;
            (told.talk.changes_at(now) - now).as_millis()
        };
        assert_eq!(changes(&told), 1_000);
        assert_eq!(told.after(400)[0], "Wrong password. Wait 30 seconds.");
        assert_eq!(changes(&told), 600);
        assert_eq!(told.after(600)[0], "Wrong password. Wait 29 seconds.");
        assert_eq!(told.after(26_000)[0], "Wrong password. Wait 3 seconds.");
        assert_eq!(told.after(1_000)[0], "Wrong password. Try again.");
        assert_eq!(told.after(2_000)[0], "Wrong password. Try again.");
        assert_eq!(changes(&told), 6_000);
        told.hears("wait 18446744073709551615");
        assert!(told.shows()[0].ends_with("Wait 86400 seconds."));
    }

    #[test]
    fn a_program_that_comes_after_wrong_tries_says_so_and_is_not_red() {
        let mut told = Told::new();
        told.hears("wrong 3");
        told.hears("wait 7");
        assert!(!told.is_red());
        assert_eq!(
            told.shows(),
            ["Wait 7 seconds.", "3 wrong passwords since the lock"]
        );
        told.hears("ask");
        assert_eq!(told.shows()[0], "Type your password");
    }

    #[test]
    fn it_says_why_no_password_can_be_checked_until_one_is() {
        let mut told = Told::new();
        told.hears("unable there is no file bach-lock in /etc/pam.d");
        told.hears("ask");
        let why = "This computer cannot check passwords: there is no file bach-lock in /etc/pam.d";
        assert_eq!(told.shows(), [why]);
        told.types("hunter2");
        assert_eq!(told.shows(), [why]);
        assert!(told.sends());
        assert_eq!(told.shows(), ["Checking"]);
    }

    #[test]
    fn it_keeps_all_that_is_said_about_one_password_until_the_next_one() {
        let mut told = Told::new();
        told.hears("ask");
        told.types("hunter3");
        told.sends();
        let texts = (0..TEXTS).map(|number| format!("notice {number}"));
        let texts: Vec<_> = texts.collect();
        told.hears("checking");
        for text in &texts {
            told.hears(&format!("says {text}"));
        }
        told.hears("wrong 2");
        assert_eq!(told.shows()[1..=TEXTS], texts);
        told.hears("says one more than a guard ever says");
        assert_eq!(told.shows()[1..=TEXTS], texts);
        told.hears("ask");
        told.types("hunter2");
        assert_eq!(told.shows()[1..=TEXTS], texts);
        told.sends();
        assert_eq!(told.shows().len(), 2);
    }

    #[test]
    fn the_page_turns_every_six_seconds_from_the_first_text_on() {
        let mut told = Told::new();
        let turns = |told: &Told| {
            let now = told.begun + told.at;
            let field = told.talk.field(&told.entry, None, now);
            (field.turn, (told.talk.changes_at(now) - now).as_millis())
        };
        assert_eq!(turns(&told), (0, 6_000));
        told.after(8_000);
        assert_eq!(turns(&told), (1, 4_000));
        told.hears("says The account is locked.");
        assert_eq!(turns(&told), (0, 6_000));
        told.after(1_500);
        told.hears("says It opens in 10 minutes.");
        assert_eq!(turns(&told), (0, 4_500));
        told.after(4_500);
        assert_eq!(turns(&told), (1, 6_000));
        told.hears("wait 2");
        assert_eq!(turns(&told), (1, 1_000));
        told.after(13_000);
        assert_eq!(turns(&told), (3, 5_000));
        told.hears("checking");
        assert_eq!(turns(&told), (0, 6_000));
    }

    #[test]
    fn an_entry_that_is_too_long_is_red_and_says_so_until_it_is_ended() {
        let mut told = Told::new();
        told.hears("ask");
        told.types(&"x".repeat(600));
        assert!(told.is_red() && !told.sends());
        assert!(told.shows()[0].starts_with("That is longer than a password can be."));
        told.entry.ends();
        assert_eq!(told.shows(), ["Type your password"]);
        assert!(!told.is_red());
    }

    #[test]
    fn it_says_what_is_wrong_with_the_keys() {
        let told = Told::new();
        let shows = |keys: Option<&Stands>| {
            let field = told.talk.field(&told.entry, keys, told.begun);
            assert_eq!(field.more, []);
            let texts: Vec<_> = field.notes.into_iter().map(|note| note.text).collect();
            texts[1..].join(", ")
        };
        let keys = |caps_lock, keypad_off| Stands {
            layout: LAYOUT.to_string(),
            caps_lock,
            keypad_off,
        };
        assert_eq!(shows(None), "The keyboard cannot be read");
        assert_eq!(shows(Some(&keys(false, false))), "");
        assert_eq!(
            shows(Some(&keys(true, true))),
            "Caps Lock is on, Num Lock is off"
        );
    }

    #[test]
    fn it_warns_of_a_monitor_that_is_not_covered_as_long_as_bach_says_so() {
        let warning = "A monitor may still show your windows. Switch it off.";
        let mut told = Told::new();
        told.talk.is_uncovered(true);
        assert_eq!(told.shows(), ["Type your password", warning]);
        told.hears("ask");
        told.types("hunter2");
        assert!(told.sends());
        assert_eq!(told.shows(), ["Checking", warning]);
        told.talk.is_uncovered(false);
        assert_eq!(told.shows(), ["Checking"]);
    }

    #[test]
    fn the_warning_stands_on_every_screen_because_one_of_them_may_not_show_it() {
        let mut told = Told::new();
        let mut on_another_screen = || {
            let field = told.talk.field(&told.entry, None, told.begun);
            let scene = Scene {
                clock: String::new(),
                beside: String::new(),
                date: String::new(),
                login: None,
                field: Some(field),
            };
            told.talk.is_uncovered(true);
            scene.beside_the_pointer().field.is_some()
        };
        assert!(!on_another_screen());
        assert!(on_another_screen());
    }

    #[test]
    fn every_text_of_its_own_is_said_in_russian() {
        let mut told = Told::named("ru_RU.UTF-8");
        let now = told.begun;
        let field = told.talk.field(&told.entry, None, now);
        assert_eq!(field.prompt, "Пароль");
        assert_eq!(field.notes[1].text, "Клавиатура недоступна");
        let keys = Stands {
            caps_lock: true,
            keypad_off: true,
            ..Stands::default()
        };
        let field = told.talk.field(&told.entry, Some(&keys), now);
        let notes = field.notes.into_iter().map(|note| note.text);
        assert_eq!(
            notes.collect::<Vec<_>>(),
            ["Введите пароль", "Caps Lock включён", "Num Lock выключен"]
        );
        told.hears("ask");
        told.types("hunter3");
        assert_eq!(told.shows(), ["Нажмите Enter"]);
        told.sends();
        assert_eq!(told.shows(), ["Проверка"]);
        told.hears("wrong 2");
        assert_eq!(
            told.shows(),
            [
                "Неверный пароль. Попробуйте ещё раз.",
                "2 неверных пароля с момента блокировки"
            ]
        );
        told.hears("wait 30");
        assert_eq!(told.shows()[0], "Неверный пароль. Подождите 30 секунд.");
        told.types("h");
        assert_eq!(told.shows()[0], "Подождите 30 секунд.");
        told.hears("unable no file");
        let why = "Этот компьютер не может проверить пароль: no file";
        assert_eq!(told.shows()[0], why);
        told.types(&"x".repeat(600));
        assert!(told.shows()[0].starts_with("Пароль не может быть таким длинным."));
    }

    #[test]
    fn every_text_of_its_own_is_said_in_hebrew_and_can_be_drawn() {
        let mut told = Told::named("he_IL.UTF-8");
        let plain = |text: &String| {
            let steers = |letter| matches!(letter, '\u{200f}' | '\u{2068}' | '\u{2069}');
            assert!(Faces::built_in().unwrap().medium.draws(text), "{text}");
            assert!(text.starts_with('\u{200f}'), "{text}");
            text.replace(steers, "")
        };
        let keys = Stands {
            caps_lock: true,
            keypad_off: true,
            ..Stands::default()
        };
        let mut said = Vec::new();
        for keys in [None, Some(&keys)] {
            let field = told.talk.field(&told.entry, keys, told.begun);
            said.push(plain(&field.prompt));
            said.extend(field.notes.iter().map(|note| plain(&note.text)));
        }
        told.hears("ask");
        told.types("hunter3");
        said.extend(told.shows().iter().map(plain));
        told.sends();
        said.extend(told.shows().iter().map(plain));
        told.hears("wrong 2");
        said.extend(told.shows().iter().map(plain));
        told.hears("wait 30");
        said.push(plain(&told.shows()[0]));
        told.hears("unable no file");
        said.push(plain(&told.shows()[0]));
        assert_eq!(
            said,
            [
                "סיסמה",
                "יש להקליד סיסמה",
                "אי אפשר לקרוא מהמקלדת",
                "סיסמה",
                "יש להקליד סיסמה",
                "Caps Lock פעיל",
                "Num Lock כבוי",
                "יש להקיש Enter",
                "בבדיקה",
                "סיסמה שגויה. יש לנסות שוב.",
                "שתי סיסמאות שגויות מאז הנעילה",
                "סיסמה שגויה. יש להמתין 30 שניות.",
                "המחשב הזה לא יכול לבדוק סיסמאות: no file",
            ]
        );
    }

    #[test]
    fn a_word_that_it_does_not_know_or_that_is_broken_changes_nothing() {
        let mut told = Told::new();
        told.hears("ask");
        for said in [
            "",
            " ",
            "finger on",
            "finger off",
            "wrong",
            "wrong x",
            "maybe 7",
        ] {
            told.hears(said);
            assert_eq!(told.shows(), ["Type your password"], "{said}");
        }
    }
}

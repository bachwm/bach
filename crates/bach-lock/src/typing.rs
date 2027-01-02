use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_locale::Texts;
use bach_secret::Secret;

use crate::entry::Entry;
use crate::front::Front;
use crate::lines::{Heard, Line};
use crate::look::{Backdrop, Field, Login};
use crate::talk::Talk;
use bach_kit::keyboard::Keyboard;
use bach_kit::keys::Pressed;

const FORGOTTEN_AFTER: Duration = Duration::from_secs(30);
const TOLD_EVERY: Duration = Duration::from_millis(25);

pub struct Typing {
    guard: Line,
    talk: Talk,
    entry: Entry,
    board: Keyboard,
    handled: u32,
    pressed: Instant,
    told: Told,
    failed: Option<String>,
}

struct Told {
    typing: bool,
    empty: Option<u32>,
    from: Instant,
}

impl Typing {
    pub fn new(guard: Line, typed: Secret, texts: Rc<Texts>, now: Instant) -> Self {
        Self {
            guard,
            talk: Talk::new(texts, now),
            entry: Entry::from(typed),
            board: Keyboard::default(),
            handled: 0,
            pressed: now,
            told: Told {
                typing: false,
                empty: Some(0),
                from: now,
            },
            failed: None,
        }
    }

    fn is_empty(&mut self) {
        self.board.stops_repeating();
        self.told.empty = Some(self.handled);
    }

    fn is_said(&mut self, said: Result<(), String>) {
        if let Err(why) = said {
            self.failed.get_or_insert(why);
        }
    }

    fn forgets_at(&self) -> Option<Instant> {
        let forgets = self.board.is_composing() || !self.entry.is_empty();
        forgets.then(|| self.pressed + FORGOTTEN_AFTER)
    }

    fn forgets(&mut self, now: Instant) {
        if self.forgets_at().is_none_or(|at| now < at) {
            return;
        }
        self.board.starts_anew();
        if !self.entry.is_empty() {
            self.entry.wipes();
            self.is_empty();
        }
    }
}

impl Front for Typing {
    fn guard(&self) -> BorrowedFd<'_> {
        self.guard.as_fd()
    }

    fn hears_the_guard(&mut self, now: Instant) -> Result<bool, String> {
        loop {
            match self.guard.hears()? {
                Heard::Nothing => return Ok(true),
                Heard::Closed => return Ok(false),
                Heard::Said(said, _) => self.talk.hears(&said, now),
            }
        }
    }

    fn hears_bach(&mut self, said: &str, _: Vec<OwnedFd>) -> Option<Backdrop> {
        if let Some(uncovered) = said.strip_prefix("uncovered ") {
            self.talk.is_uncovered(uncovered == "1");
        }
        None
    }

    fn board(&mut self) -> &mut Keyboard {
        &mut self.board
    }

    fn is_pressed(&mut self, serial: u32, code: u32, now: Instant) {
        self.forgets(now);
        self.handled = serial;
        self.pressed = now;
        let was_empty = self.entry.is_empty();
        let Self { board, entry, .. } = self;
        match board.pressed(code, |letter| entry.takes(letter)) {
            Pressed::Letters | Pressed::Nothing => {}
            Pressed::Escape => self.entry.ends(),
            Pressed::Backspace => {
                self.entry.loses_the_last_letter();
                self.board.holds(code, now);
            }
            Pressed::Enter if self.entry.is_void() => {
                self.entry.ends();
                self.board.starts_anew();
            }
            Pressed::Enter => {
                if self.talk.sends(&self.entry, now) {
                    let sent = self.guard.says(&[b"password ", self.entry.typed()]);
                    self.entry.wipes();
                    self.board.starts_anew();
                    self.is_said(sent);
                }
            }
        }
        if self.entry.is_empty() {
            self.is_empty();
            return;
        }
        self.told.empty = None;
        if was_empty {
            self.talk.begins_to_type();
        }
        if !self.told.typing {
            self.told.typing = true;
            let said = self.guard.says(&[b"typing"]);
            self.is_said(said);
        }
    }

    fn goes_on(&mut self, now: Instant) -> Result<(), String> {
        self.forgets(now);
        if self.board.again(now) {
            self.pressed = now;
            self.entry.loses_the_last_letter();
            if self.entry.is_empty() {
                self.is_empty();
            }
        }
        if let Some(why) = self.failed.take() {
            return Err(why);
        }
        if now >= self.told.from
            && let Some(serial) = self.told.empty.take()
        {
            self.guard.says(&[format!("empty {serial}").as_bytes()])?;
            self.told.typing = false;
            self.told.from = now + TOLD_EVERY;
        }
        Ok(())
    }

    fn changes_at(&self, now: Instant) -> Instant {
        let next = [
            self.forgets_at(),
            self.board.again_at(),
            self.told.empty.map(|_| self.told.from),
        ];
        let talks = self.talk.changes_at(now);
        next.into_iter().flatten().fold(talks, Instant::min)
    }

    fn shows(&self, now: Instant) -> (Option<Field>, Option<Login>) {
        let stands = self.board.stands();
        let field = self.talk.field(&self.entry, stands.as_ref(), now);
        (Some(field), None)
    }

    fn ends(&mut self) {
        self.entry.wipes();
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::fd::OwnedFd;

    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};

    use super::*;
    use bach_kit::keys::Keys;
    use bach_kit::keys::trying::{
        self, KEY_A, KEY_BACKSPACE, KEY_E, KEY_ENTER, KEY_QUOTE, KEY_SHIFT,
    };

    const KEY_CAPS_LOCK: u32 = 58;
    const AFTER: Duration = Duration::from_millis(600);
    const EVERY: Duration = Duration::from_millis(40);

    fn keys(layouts: &str, variants: &str, options: &str) -> Keys {
        trying::keys(layouts, variants, options).unwrap()
    }

    struct Desk {
        typing: Typing,
        guard: Line,
        begun: Instant,
        at: Duration,
        serial: u32,
    }

    impl Desk {
        fn with(keys: Keys) -> Self {
            let (flags, kind) = (SocketFlags::CLOEXEC, SocketType::SEQPACKET);
            let (guard, ours) = socketpair(AddressFamily::UNIX, kind, flags, None).unwrap();
            let begun = Instant::now();
            let mut typing = Typing::new(
                Line::from(ours),
                Secret::empty(),
                Rc::new(Texts::of_the_lock(|_| None)),
                begun,
            );
            typing.board().has_keys(Some(keys));
            typing.board().repeats(25, 600);
            let mut desk = Self {
                typing,
                guard: Line::from(guard),
                begun,
                at: Duration::ZERO,
                serial: 0,
            };
            assert_eq!(desk.after(Duration::ZERO), ["empty 0"]);
            desk
        }

        fn now(&self) -> Instant {
            self.begun + self.at
        }

        fn after(&mut self, long: Duration) -> Vec<String> {
            self.at += long;
            let now = self.now();
            assert_eq!(self.typing.hears_the_guard(now), Ok(true));
            assert_eq!(self.typing.goes_on(now), Ok(()));
            let mut told = Vec::new();
            while let Ok(Heard::Said(said, _)) = self.guard.hears() {
                told.push(said);
            }
            told
        }

        fn rests(&self) -> Duration {
            self.typing.changes_at(self.now()) - self.now()
        }

        fn presses(&mut self, code: u32) {
            self.serial += 1;
            self.typing.is_pressed(self.serial, code, self.now());
        }

        fn types(&mut self, codes: &[u32]) {
            for code in codes {
                self.presses(*code);
                self.typing.board().is_let_go(*code);
            }
        }

        fn holds(&self) -> &str {
            str::from_utf8(self.typing.entry.typed()).unwrap()
        }
    }

    #[test]
    fn what_stands_in_the_field_is_forgotten_when_nobody_types_for_30_seconds() {
        let mut desk = Desk::with(keys("us", "", ""));
        desk.types(&[KEY_A, KEY_E]);
        assert_eq!(desk.after(FORGOTTEN_AFTER / 2), ["typing"]);
        desk.types(&[KEY_SHIFT]);
        let almost = FORGOTTEN_AFTER - Duration::from_millis(1);
        assert_eq!(desk.after(almost), [""; 0]);
        assert_eq!((desk.holds(), desk.rests().as_millis()), ("ae", 1));
        assert_eq!(desk.after(Duration::from_millis(1)), ["empty 3"]);
        assert_eq!(desk.holds(), "");
        desk.types(&[KEY_A]);
        desk.at += FORGOTTEN_AFTER;
        desk.types(&[KEY_E]);
        assert_eq!(desk.after(Duration::ZERO), ["typing"]);
        assert_eq!(desk.holds(), "e");
    }

    #[test]
    fn an_accent_without_its_letter_is_forgotten_with_the_rest() {
        for (before, waits, holds) in [
            (&[][..], Duration::from_secs(29), "é"),
            (&[], FORGOTTEN_AFTER, "e"),
            (&[KEY_A], Duration::from_secs(29), "aé"),
            (&[KEY_A], FORGOTTEN_AFTER, "e"),
        ] {
            for looks_at_the_time in [true, false] {
                let mut desk = Desk::with(keys("us", "intl", ""));
                desk.types(before);
                desk.types(&[KEY_QUOTE]);
                desk.after(Duration::from_secs(1));
                assert!(desk.rests() <= FORGOTTEN_AFTER - Duration::from_secs(1));
                let mut told = Vec::new();
                if looks_at_the_time {
                    told = desk.after(waits - Duration::from_secs(1));
                } else {
                    desk.at += waits - Duration::from_secs(1);
                }
                let wiped = looks_at_the_time && holds == "e" && !before.is_empty();
                assert_eq!(told.len(), usize::from(wiped), "{told:?}");
                desk.types(&[KEY_E]);
                assert_eq!(desk.holds(), holds, "{before:?} {waits:?}");
            }
        }
    }

    #[test]
    fn an_enter_that_does_nothing_keeps_the_accent_and_one_that_sends_forgets_it() {
        let mut desk = Desk::with(keys("us", "intl", ""));
        desk.types(&[KEY_QUOTE, KEY_ENTER, KEY_E]);
        desk.types(&[KEY_QUOTE, KEY_ENTER, KEY_ENTER, KEY_E]);
        assert_eq!(desk.holds(), "éé");
        assert_eq!(desk.after(TOLD_EVERY), ["typing"]);
        desk.guard.says(&[b"ask"]).unwrap();
        assert_eq!(desk.after(Duration::ZERO), [""; 0]);
        desk.types(&[KEY_QUOTE, KEY_ENTER, KEY_E]);
        assert_eq!(desk.after(Duration::ZERO), ["password éé"]);
        assert_eq!(desk.holds(), "e");
        desk.types(&[KEY_A; 511]);
        desk.types(&[KEY_QUOTE, KEY_ENTER, KEY_E]);
        assert_eq!(desk.holds(), "e");
    }

    #[test]
    fn a_field_that_goes_to_another_screen_keeps_the_accent_and_stops_a_held_key() {
        let mut desk = Desk::with(keys("us", "intl", ""));
        desk.types(&[KEY_A, KEY_A, KEY_QUOTE]);
        desk.typing.board().stops_repeating();
        desk.types(&[KEY_E]);
        assert_eq!(desk.holds(), "aaé");
        desk.presses(KEY_BACKSPACE);
        desk.typing.board().stops_repeating();
        desk.after(AFTER * 5);
        assert_eq!(desk.holds(), "aa");
    }

    #[test]
    fn a_held_backspace_takes_letter_after_letter_and_rests_in_an_empty_field() {
        let mut desk = Desk::with(keys("us", "", ""));
        desk.types(&[KEY_A; 4]);
        assert_eq!(desk.after(Duration::ZERO), ["typing"]);
        desk.presses(KEY_BACKSPACE);
        assert_eq!((desk.holds(), desk.rests()), ("aaa", AFTER));
        desk.after(AFTER);
        assert_eq!((desk.holds(), desk.rests()), ("aa", EVERY));
        desk.after(EVERY);
        assert_eq!(desk.after(EVERY), ["empty 5"]);
        assert!(desk.rests() > Duration::from_secs(1));
        assert_eq!(desk.after(EVERY), [""; 0]);
        desk.types(&[KEY_A, KEY_A, KEY_A]);
        desk.presses(KEY_BACKSPACE);
        desk.typing.board().is_let_go(KEY_A);
        desk.after(AFTER);
        assert_eq!(desk.holds(), "a");
        desk.typing.board().is_let_go(KEY_BACKSPACE);
        desk.after(AFTER);
        assert_eq!(desk.holds(), "a");
    }

    #[test]
    fn new_keys_stop_a_held_backspace_and_do_not_give_it_another_meaning() {
        let mut desk = Desk::with(keys("us", "", "caps:backspace"));
        desk.types(&[KEY_A; 4]);
        desk.presses(KEY_CAPS_LOCK);
        assert_eq!(desk.holds(), "aaa");
        desk.typing
            .board()
            .has_keys(Some(keys("us", "", "caps:escape")));
        desk.after(AFTER);
        desk.after(EVERY);
        assert_eq!(desk.holds(), "aaa");
        desk.presses(KEY_CAPS_LOCK);
        assert_eq!(desk.holds(), "");
    }

    #[test]
    fn a_guard_that_is_gone_is_noticed() {
        let mut desk = Desk::with(keys("us", "", ""));
        let now = desk.now();
        desk.guard = Line::from(OwnedFd::from(File::open("/dev/null").unwrap()));
        assert_eq!(desk.typing.hears_the_guard(now), Ok(false));
        desk.presses(KEY_A);
        assert!(desk.typing.goes_on(now).is_err());
    }
}

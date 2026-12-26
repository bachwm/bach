use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use wayland_client::Connection;

use super::field::{Field, Key, Then};
use super::{BYTES, CHECKING, Heard, Line, Look, QUIET, WELL_EVERY, WIPED_AFTER, WRONG};
use super::{begins, lost, reads, waits};
use crate::locker;

pub const COMMAND: &str = "guarded-login";
pub const CONTRACT: &str = "login 1";
pub const GUARD: &str = "guarded-login: the guard says ";
pub const SENT: &str = "guarded-login: sent ";
const LINE_VARIABLE: &str = "BACH_LOGIN_LINE";
const LONGEST_NAME: usize = 255;
const FAILED: [u8; BYTES] = [0, 72, 96, 0];
const UNSURE: [u8; BYTES] = [0, 96, 96, 0];
const NEXT_SESSION: u32 = 15;
const BUTTONS: [(u32, &str); 3] = [(67, "sleep"), (68, "restart"), (87, "off")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks {
    Name,
    Secret,
    Open,
}

struct Login {
    bach: Line,
    guard: Line,
    asks: Option<(u32, Asks)>,
    last: String,
    sessions: Vec<usize>,
    usual: Option<usize>,
    chosen: Option<usize>,
    field: Field,
    back: [u8; BYTES],
    typed: Instant,
}

impl Login {
    fn new(bach: Line, guard: Line, now: Instant) -> Login {
        Login {
            bach,
            guard,
            asks: None,
            last: String::new(),
            sessions: Vec::new(),
            usual: None,
            chosen: None,
            field: Field::new(),
            back: QUIET,
            typed: now,
        }
    }

    fn hears_the_guard(&mut self) -> Result<bool, String> {
        loop {
            let said = match self.guard.hears()? {
                Heard::Nothing => return Ok(true),
                Heard::Closed => return Ok(false),
                Heard::Said(said, _) => said,
            };
            let (word, rest) = said.split_once(' ').unwrap_or((&said, ""));
            locker::say(&format!("{GUARD}{word}"));
            match word {
                "session" => self.sessions.extend(number(rest)),
                "last" => self.last = rest.to_string(),
                "last-session" => self.usual = number(rest),
                "ask" => self.is_asked(rest)?,
                "checking" => {
                    self.field.asked(false);
                    self.back = CHECKING;
                }
                "wrong" | "unable" => self.back = WRONG,
                _ => {}
            }
        }
    }

    fn hears_bach(&mut self) -> Result<bool, String> {
        loop {
            match self.bach.hears()? {
                Heard::Nothing => return Ok(true),
                Heard::Closed => return Ok(false),
                Heard::Said(said, _) if said.starts_with("power-failed ") => self.back = FAILED,
                Heard::Said(said, _) if said.starts_with("power-unsure ") => self.back = UNSURE,
                Heard::Said(..) => {}
            }
        }
    }

    fn is_asked(&mut self, question: &str) -> Result<(), String> {
        let mut words = question.splitn(3, ' ');
        let (Some(Ok(number)), Some(kind)) = (words.next().map(str::parse), words.next()) else {
            return Ok(());
        };
        self.asks = match kind {
            "name" => {
                self.chosen = self.usual.or(self.sessions.first().copied());
                Some((number, Asks::Name))
            }
            "secret" => Some((number, Asks::Secret)),
            "open" => Some((number, Asks::Open)),
            _ => None,
        };
        self.field.wipes();
        self.field.asked(self.asks.is_some());
        if self.back == CHECKING {
            self.back = QUIET;
        }
        match self.chosen.filter(|_| kind == "session") {
            Some(chosen) => self.tells("choose", number, chosen.to_string().as_bytes()),
            None => Ok(()),
        }
    }

    fn hears_a_key(&mut self, code: u32, now: Instant) -> Result<(), String> {
        self.forgets(now);
        self.typed = now;
        if [FAILED, UNSURE].contains(&self.back) {
            self.back = QUIET;
        }
        if let Some((_, button)) = BUTTONS.iter().find(|(key, _)| *key == code) {
            return self.bach.says(&[b"power ", button.as_bytes()]);
        }
        if code == NEXT_SESSION {
            self.chosen = self.after(self.chosen);
            return Ok(());
        }
        let key = Key::of(code);
        let is_void = self.field.is_void();
        let then = self.field.pressed(key);
        let Some((number, asks)) = self.asks else {
            return Ok(());
        };
        if key == Key::Escape && asks != Asks::Name {
            self.asks = None;
            self.field.asked(false);
            return self.guard.says(&[b"cancel"]);
        }
        if then == Then::Send && asks == Asks::Name && self.field.typed().len() > LONGEST_NAME {
            self.field.wipes();
            self.field.asked(true);
            self.back = WRONG;
            return Ok(());
        }
        let word = if asks == Asks::Name { "name" } else { "answer" };
        let is_empty = key == Key::Enter && then == Then::Empty && !is_void;
        if then == Then::Send {
            self.asks = None;
            self.tells(word, number, self.field.typed())?;
            self.field.wipes();
        } else if is_empty && asks == Asks::Name && !self.last.is_empty() {
            self.asks = None;
            self.tells(word, number, self.last.as_bytes())?;
        } else if is_empty && asks == Asks::Open {
            self.asks = None;
            self.tells(word, number, b"")?;
        }
        Ok(())
    }

    fn tells(&self, word: &str, number: u32, what: &[u8]) -> Result<(), String> {
        locker::say(&format!("{SENT}{word}"));
        self.guard
            .says(&[format!("{word} {number} ").as_bytes(), what])
    }

    fn after(&self, chosen: Option<usize>) -> Option<usize> {
        let mut sessions = self.sessions.iter().copied();
        sessions.by_ref().find(|session| Some(*session) == chosen);
        sessions.next().or(self.sessions.first().copied())
    }

    fn wiped_at(&self) -> Option<Instant> {
        (!self.field.typed().is_empty()).then(|| self.typed + WIPED_AFTER)
    }

    fn forgets(&mut self, now: Instant) {
        if self.wiped_at().is_some_and(|wiped| now >= wiped) {
            self.field.wipes();
        }
    }

    fn rests(&self, well: Instant, now: Instant) -> Duration {
        let until = self.wiped_at().map_or(well, |wiped| wiped.min(well));
        until.saturating_duration_since(now)
    }

    fn look(&self) -> Look {
        Look {
            letters: self.field.typed().len(),
            back: if self.field.is_void() {
                WRONG
            } else {
                self.back
            },
        }
    }
}

fn number(rest: &str) -> Option<usize> {
    rest.split(' ').next()?.parse().ok()
}

pub fn run(words: &[String]) -> Result<(), String> {
    match words {
        [] => {}
        [flag, folder] if flag == locker::IN_A_FOLDER => locker::says_into(Path::new(folder)),
        _ => {
            let flag = locker::IN_A_FOLDER;
            return Err(format!("{COMMAND} takes only {flag} FOLDER"));
        }
    }
    let _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
    let bach = Line::handed(LINE_VARIABLE)?;
    bach.says(&[CONTRACT.as_bytes()])?;
    loop {
        waits(&[bach.0.as_fd()], None)?;
        match bach.hears()? {
            Heard::Nothing => {}
            Heard::Closed => return Ok(()),
            Heard::Said(said, handles) => match said.split_once(' ') {
                None if said == "start" => {
                    let [wayland, guard] = <[OwnedFd; 2]>::try_from(handles)
                        .map_err(|came| format!("two handles were to come, not {}", came.len()))?;
                    return greets(Login::new(bach, Line(guard), Instant::now()), wayland);
                }
                Some(("refused", spoken)) => return Err(format!("Bach speaks only {spoken}")),
                _ => {}
            },
        }
    }
}

fn greets(mut login: Login, wayland: OwnedFd) -> Result<(), String> {
    let connection = Connection::from_socket(UnixStream::from(wayland)).map_err(|e| lost(&e))?;
    let (mut queue, mut shows) = begins(&connection)?;
    let handle = queue.handle();
    let mut well = Instant::now();
    loop {
        queue.dispatch_pending(&mut shows).map_err(|e| lost(&e))?;
        if let Some(why) = shows.failed.take() {
            return Err(why);
        }
        if shows.finished {
            return Ok(());
        }
        let now = Instant::now();
        for (_, code) in std::mem::take(&mut shows.pressed) {
            login.hears_a_key(code, now)?;
        }
        login.forgets(now);
        if !login.hears_the_guard()? || !login.hears_bach()? {
            return Ok(());
        }
        if now >= well {
            login.bach.says(&[b"well"])?;
            well = now + WELL_EVERY;
        }
        shows.looks(login.look(), &handle)?;
        connection.flush().map_err(|e| lost(&e))?;
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        let rests = login.rests(well, Instant::now());
        let lines = [
            read.connection_fd(),
            login.bach.0.as_fd(),
            login.guard.0.as_fd(),
        ];
        waits(&lines, Some(rests))?;
        reads(read)?;
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::MOST;
    use super::super::keys_of;
    use super::super::tests::{pair, told};
    use super::*;

    const ENTER: u32 = 28;
    const ESCAPE: u32 = 1;

    struct Stand {
        login: Login,
        bach: Line,
        guard: Line,
        now: Instant,
    }

    impl Stand {
        fn new(told: &[&str]) -> Stand {
            let ((bach, its_bach), (guard, its_guard)) = (pair(), pair());
            let now = Instant::now();
            let login = Login::new(its_bach, its_guard, now);
            let mut stand = Stand {
                login,
                bach,
                guard,
                now,
            };
            stand.hears(&["session 1 Bach", "session 2 Plasma (Wayland)"]);
            stand.hears(told);
            stand
        }

        fn hears(&mut self, words: &[&str]) {
            for word in words {
                self.guard.says(&[word.as_bytes()]).unwrap();
            }
            assert_eq!(self.login.hears_the_guard(), Ok(true));
        }

        fn types(&mut self, word: &str, ends: &[u32]) -> Vec<String> {
            let keys = keys_of(word).unwrap();
            for code in keys.iter().chain(ends) {
                self.login.hears_a_key(*code, self.now).unwrap();
            }
            told(&self.guard)
        }
    }

    #[test]
    fn the_login_of_the_contract_from_start_to_end() {
        let mut stand = Stand::new(&["last kim", "last-session 1", "ask 1 name"]);
        assert_eq!(stand.types("", &[ENTER]), ["name 1 kim"]);
        stand.hears(&["checking", "ask 2 secret Password:"]);
        assert_eq!(stand.types("hunter3", &[ENTER]), ["answer 2 hunter3"]);
        assert_eq!(stand.types("", &[ENTER]), [""; 0]);
        let wrong = "wrong The name or the password is not right.";
        stand.hears(&["checking", wrong, "ask 3 name"]);
        assert_eq!(stand.login.look().back, WRONG);
        assert_eq!(stand.types("", &[NEXT_SESSION, ENTER]), ["name 3 kim"]);
        stand.hears(&["checking", "ask 4 secret Password:"]);
        assert_eq!(stand.types("hunter2", &[ENTER]), ["answer 4 hunter2"]);
        stand.hears(&["checking", "ask 5 session"]);
        assert_eq!(told(&stand.guard), ["choose 5 2"]);
        stand.hears(&["checking", "starting"]);
        assert_eq!(stand.login.look().letters, 0);
    }

    #[test]
    fn the_next_person_gets_neither_the_letters_nor_the_choice_of_the_one_before() {
        for (last, usual) in [(&["last-session 2"][..], 2), (&[], 1)] {
            let mut stand = Stand::new(last);
            stand.hears(&["ask 1 name"]);
            assert_eq!(stand.types("kim", &[NEXT_SESSION, ENTER]), ["name 1 kim"]);
            assert_ne!(stand.login.chosen, Some(usual));
            stand.hears(&["ask 2 secret Password:"]);
            assert_eq!(stand.types("hunter", &[]), [""; 0]);
            stand.hears(&["ask 3 name"]);
            assert_eq!(stand.login.look().letters, 0);
            assert_eq!(stand.login.chosen, Some(usual));
            assert_eq!(stand.types("", &[ENTER]), [""; 0]);
        }
    }

    #[test]
    fn each_question_is_answered_once_in_its_own_word_or_given_up() {
        let mut stand = Stand::new(&["ask 1 name"]);
        assert_eq!(stand.types("a", &[ESCAPE]), [""; 0]);
        assert_eq!(stand.types("kim", &[ENTER]), ["name 1 kim"]);
        stand.hears(&["ask 2 open One-time code:"]);
        assert_eq!(stand.types("", &[ENTER, ENTER]), ["answer 2 "]);
        stand.hears(&["ask 3 secret Password:"]);
        assert_eq!(stand.types("", &[ENTER]), [""; 0]);
        assert_eq!(stand.types("ab", &[ESCAPE, ENTER, ESCAPE]), ["cancel"]);
        assert_eq!(stand.login.look().letters, 0);
        stand.hears(&["ask 4 secret Password:"]);
        assert_eq!(stand.types(&"x".repeat(MOST + 1), &[ENTER]), [""; 0]);
        assert_eq!(stand.types("ab", &[ENTER]), ["answer 4 ab"]);
        stand.hears(&[
            "ask 5 riddle",
            "ask x name",
            "ask",
            "session",
            "later words",
        ]);
        assert_eq!(stand.types("ab", &[ENTER]), [""; 0]);
    }

    #[test]
    fn what_nobody_sends_within_30_seconds_is_gone() {
        let mut stand = Stand::new(&["ask 1 name"]);
        assert_eq!(stand.types("kim", &[]), [""; 0]);
        assert_eq!(
            stand.login.rests(stand.now + WELL_EVERY, stand.now),
            WELL_EVERY
        );
        stand.now += WIPED_AFTER;
        assert_eq!(stand.types("", &[ENTER]), [""; 0]);
        assert_eq!(stand.login.look().letters, 0);
    }

    #[test]
    fn three_keys_are_the_buttons_and_go_to_bach_alone() {
        let mut stand = Stand::new(&["ask 1 name"]);
        assert_eq!(stand.types("", &[67, 68, 87]), [""; 0]);
        let powers = ["power sleep", "power restart", "power off"];
        assert_eq!(told(&stand.bach), powers);
        for (word, back) in [
            ("power-failed restart", FAILED),
            ("power-unsure off", UNSURE),
        ] {
            stand.bach.says(&[word.as_bytes()]).unwrap();
            assert_eq!(stand.login.hears_bach(), Ok(true));
            assert_eq!(stand.login.look().back, back);
            assert_eq!(stand.types("k", &[]), [""; 0]);
            assert_eq!(stand.login.look().back, QUIET);
        }
    }

    #[test]
    fn a_name_that_is_too_long_is_not_sent_and_the_question_stays() {
        let mut stand = Stand::new(&["last kim", "ask 1 name"]);
        assert_eq!(
            stand.types(&"x".repeat(LONGEST_NAME + 1), &[ENTER]),
            [""; 0]
        );
        let look = stand.login.look();
        assert_eq!((look.letters, look.back), (0, WRONG));
        let longest = "x".repeat(LONGEST_NAME);
        assert_eq!(
            stand.types(&longest, &[ENTER]),
            [format!("name 1 {longest}")]
        );
    }
}

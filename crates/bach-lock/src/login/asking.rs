use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_kit::keys::{Goes, Pressed};
use bach_locale::Texts;
use bach_secret::Secret;

use super::shared;
use crate::board::Board;
use crate::entry::Entry;
use crate::front::Front;
use crate::lines::{Heard, Line};
use crate::look::{Backdrop, Field, Ink, List, Login, Note, Spot, Typed};

const FORGOTTEN_AFTER: Duration = Duration::from_secs(30);
const IN_USE: Duration = Duration::from_secs(30);
const LONGEST_NAME: usize = 255;
const SESSIONS: usize = 64;
const TEXTS: usize = 9;
const PAGE: u64 = 6;
const ROW: f64 = 15.0;
const KNOWN: [(&str, &str); 3] = [
    ("The name or the password is not right.", "not-right"),
    (
        "The password has run out. Change it on another console.",
        "password-expired",
    ),
    ("This account has run out.", "account-expired"),
];
const POWERS: [(Spot, &str, &str, &str); 3] = [
    (Spot::Sleep, "power sleep", "no-sleep", "sleep-unsure"),
    (
        Spot::Restart,
        "power restart",
        "no-restart",
        "restart-unsure",
    ),
    (
        Spot::PowerOff,
        "power off",
        "no-shut-down",
        "shut-down-unsure",
    ),
];

fn undone(said: &str) -> Option<&'static str> {
    let (word, what) = said.split_once(' ')?;
    let mut powers = POWERS.iter();
    let power = powers.find(|power| power.1.strip_prefix("power ") == Some(what))?;
    match word {
        "power-failed" => Some(power.2),
        "power-unsure" => Some(power.3),
        _ => None,
    }
}

enum Stage {
    Quiet,
    Name(u32),
    Begins { sends: bool },
    Asks { number: u32, asked: Asked },
    Checks,
    Chosen,
    Starts,
    Unable(String),
}

enum Asked {
    Password,
    Secret(String),
    Open(String),
}

pub struct Asking {
    guard: Line,
    texts: Rc<Texts>,
    entry: Entry,
    board: Board,
    stage: Stage,
    last: Option<String>,
    who: Option<String>,
    next: Option<Option<String>>,
    sessions: Vec<(u32, String)>,
    usual: usize,
    chosen: usize,
    open: Option<usize>,
    lit: Option<Spot>,
    focus: Option<Spot>,
    refused: Option<String>,
    says: Vec<String>,
    read_from: Instant,
    pressed: Instant,
    used: Instant,
    scrolled: f64,
    power: Option<&'static str>,
    undone: Option<&'static str>,
    failed: Option<String>,
}

impl Asking {
    pub fn new(guard: Line, typed: Secret, texts: Rc<Texts>, now: Instant) -> Self {
        Self {
            guard,
            texts,
            entry: Entry::from(typed),
            board: Board::default(),
            stage: Stage::Quiet,
            last: None,
            who: None,
            next: None,
            sessions: Vec::new(),
            usual: 0,
            chosen: 0,
            open: None,
            lit: None,
            focus: None,
            refused: None,
            says: Vec::new(),
            read_from: now,
            pressed: now,
            used: now,
            scrolled: 0.0,
            power: None,
            undone: None,
            failed: None,
        }
    }

    fn hears(&mut self, said: &str, now: Instant) {
        let (word, rest) = said.split_once(' ').unwrap_or((said, ""));
        match word {
            "session" if self.sessions.len() < SESSIONS => {
                let (number, title) = rest.split_once(' ').unwrap_or((rest, ""));
                if let Ok(number) = number.parse() {
                    self.sessions.push((number, title.to_owned()));
                }
            }
            "last" if !rest.is_empty() => {
                self.last = Some(rest.to_owned());
                self.who.clone_from(&self.last);
            }
            "last-session" => {
                let mut sessions = self.sessions.iter();
                let there = sessions.position(|(number, _)| Ok(*number) == rest.parse());
                self.usual = there.unwrap_or(0);
                self.chosen = self.usual;
            }
            "ask" => self.is_asked(rest, now),
            "wrong" => {
                self.empties();
                self.stage = Stage::Checks;
                self.next = Some(self.who.clone());
                self.refused = Some(rest.to_owned());
            }
            "says" if self.says.len() < TEXTS => {
                if self.says.is_empty() {
                    self.read_from = now;
                }
                self.says.push(rest.to_owned());
            }
            "starting" => {
                self.empties();
                self.stage = Stage::Starts;
            }
            "unable" => {
                self.empties();
                self.open = None;
                self.refused = None;
                self.stage = Stage::Unable(rest.to_owned());
            }
            _ => {}
        }
    }

    fn is_asked(&mut self, asked: &str, now: Instant) {
        let (number, asked) = asked.split_once(' ').unwrap_or((asked, ""));
        let (kind, text) = asked.split_once(' ').unwrap_or((asked, ""));
        let Ok(number) = number.parse() else {
            return;
        };
        match kind {
            "name" => self.is_asked_for_a_name(number, now),
            "secret" | "open" => {
                let asked = match text.trim_end_matches([':', ' ']) {
                    _ if kind == "open" => Asked::Open(text.to_owned()),
                    short if short.eq_ignore_ascii_case("password") => Asked::Password,
                    _ => Asked::Secret(text.to_owned()),
                };
                let before = std::mem::replace(&mut self.stage, Stage::Quiet);
                let typed_for_it =
                    matches!((&before, &asked), (Stage::Begins { .. }, Asked::Password));
                if !typed_for_it {
                    self.empties();
                }
                self.stage = Stage::Asks { number, asked };
                if typed_for_it && matches!(before, Stage::Begins { sends: true }) {
                    self.answers(now);
                }
            }
            "session" => {
                self.empties();
                self.open = None;
                self.stage = Stage::Chosen;
                if let Some((choice, _)) = self.sessions.get(self.chosen) {
                    let said = format!("choose {number} {choice}");
                    self.tells(&[said.as_bytes()]);
                }
            }
            _ => {}
        }
    }

    fn is_asked_for_a_name(&mut self, number: u32, now: Instant) {
        let again = matches!(self.stage, Stage::Name(_));
        self.stage = Stage::Name(number);
        if again && now < self.used + IN_USE {
            return;
        }
        self.empties();
        self.chosen = self.usual;
        self.open = None;
        self.focus = None;
        self.who = match self.next.take() {
            Some(who) => who,
            None => {
                self.refused = None;
                self.says.clear();
                self.last.clone()
            }
        };
    }

    fn empties(&mut self) {
        self.entry.ends();
        self.board.starts_anew();
        self.board.stops_repeating();
    }

    fn tells(&mut self, parts: &[&[u8]]) {
        let said = self.guard.says(parts);
        self.is_said(said);
    }

    fn is_said(&mut self, said: Result<(), String>) {
        if let Err(why) = said {
            self.failed.get_or_insert(why);
        }
    }

    fn sends_the_name(&mut self) {
        let (Stage::Name(number), Some(who)) = (&self.stage, &self.who) else {
            return;
        };
        let word = format!("name {number} ");
        let said = self.guard.says(&[word.as_bytes(), who.as_bytes()]);
        self.stage = Stage::Begins { sends: false };
        self.refused = None;
        self.says.clear();
        self.is_said(said);
    }

    fn answers(&mut self, now: Instant) {
        let Stage::Asks { number, asked } = &self.stage else {
            return;
        };
        if self.entry.is_empty() && !matches!(asked, Asked::Open(_)) {
            return;
        }
        let word = format!("answer {number} ");
        let said = self.guard.says(&[word.as_bytes(), self.entry.typed()]);
        self.empties();
        self.stage = Stage::Checks;
        self.refused = None;
        self.says.clear();
        self.read_from = now;
        self.is_said(said);
    }

    fn enters(&mut self, now: Instant) {
        if self.is_too_long() {
            self.empties();
            return;
        }
        match self.stage {
            Stage::Name(_) if self.who.is_some() => self.sends_the_name(),
            Stage::Name(_) => {
                let typed = String::from_utf8_lossy(self.entry.typed())
                    .trim()
                    .to_owned();
                if !typed.is_empty() {
                    self.empties();
                    self.who = Some(typed);
                    self.sends_the_name();
                }
            }
            Stage::Begins { .. } => {
                let sends = !self.entry.is_empty();
                self.stage = Stage::Begins { sends };
            }
            Stage::Asks { .. } => self.answers(now),
            _ => {}
        }
    }

    fn escapes(&mut self) {
        if self.open.take().is_some() || self.focus.take().is_some() {
            return;
        }
        if !self.entry.is_empty() || self.entry.is_void() {
            self.empties();
            if let Stage::Begins { sends } = &mut self.stage {
                *sends = false;
            }
            return;
        }
        match self.stage {
            Stage::Name(_) => {
                let other = self.who.is_none();
                self.who = self.last.clone().filter(|_| other);
                self.refused = None;
                self.says.clear();
            }
            Stage::Begins { .. } | Stage::Asks { .. } => {
                self.tells(&[b"cancel"]);
                self.stage = Stage::Checks;
                self.next = Some(None);
                self.says.clear();
            }
            _ => {}
        }
    }

    fn takes_letters(&self) -> bool {
        matches!(
            self.stage,
            Stage::Name(_) | Stage::Begins { .. } | Stage::Asks { .. }
        )
    }

    fn is_too_long(&self) -> bool {
        let is_a_name = self.who.is_none() && matches!(self.stage, Stage::Name(_));
        self.entry.is_void() || is_a_name && self.entry.typed().len() > LONGEST_NAME
    }

    fn is_typed(&mut self) {
        self.open = None;
        self.focus = None;
        self.refused = None;
        match &mut self.stage {
            Stage::Name(_) => self.sends_the_name(),
            Stage::Begins { sends } => *sends = false,
            _ => {}
        }
    }

    fn can_choose(&self) -> bool {
        let is_open = match self.stage {
            Stage::Name(_) | Stage::Begins { .. } | Stage::Asks { .. } => true,
            Stage::Checks => self.next.is_none(),
            Stage::Quiet | Stage::Chosen | Stage::Starts | Stage::Unable(_) => false,
        };
        is_open && !self.sessions.is_empty()
    }

    fn opens(&mut self) {
        self.open = self.can_choose().then_some(self.chosen);
        self.scrolled = 0.0;
    }

    fn goes(&mut self, goes: Goes) {
        if let Some(at) = self.open {
            let last = self.sessions.len().saturating_sub(1);
            match goes {
                Goes::Up => self.open = Some(at.saturating_sub(1)),
                Goes::Down => self.open = Some((at + 1).min(last)),
                Goes::On | Goes::Back => self.open = None,
            }
            return;
        }
        let spots = [Spot::Session, Spot::Sleep, Spot::Restart, Spot::PowerOff];
        let from = usize::from(!self.can_choose());
        let spots = spots.get(from..).unwrap_or_default();
        let at = spots.iter().position(|spot| Some(*spot) == self.focus);
        let next = match (goes, at) {
            (Goes::On, None) => Some(0),
            (Goes::On, Some(at)) => Some(at + 1),
            (Goes::Back, None) => spots.len().checked_sub(1),
            (Goes::Back, Some(at)) => at.checked_sub(1),
            (Goes::Up | Goes::Down, _) if self.focus == Some(Spot::Session) => {
                self.opens();
                return;
            }
            (Goes::Up | Goes::Down, _) => return,
        };
        self.focus = next.and_then(|next| spots.get(next)).copied();
    }

    fn presses(&mut self, spot: Spot) {
        match spot {
            Spot::Session if self.open.is_some() => self.open = None,
            Spot::Session => self.opens(),
            Spot::Choice(choice) => {
                if self.can_choose() && choice < self.sessions.len() {
                    self.chosen = choice;
                }
                self.open = None;
                self.focus = None;
            }
            Spot::Sleep | Spot::Restart | Spot::PowerOff => {
                let mut powers = POWERS.iter();
                self.open = None;
                self.focus = None;
                self.power = powers.find(|power| power.0 == spot).map(|power| power.1);
            }
        }
    }

    fn forgets_at(&self) -> Option<Instant> {
        let forgets = self.board.is_composing() || self.who.is_some() && !self.entry.is_empty();
        forgets.then(|| self.pressed + FORGOTTEN_AFTER)
    }

    fn forgets(&mut self, now: Instant) {
        if self.forgets_at().is_some_and(|at| now >= at) {
            self.empties();
            if let Stage::Begins { sends } = &mut self.stage {
                *sends = false;
            }
        }
    }

    fn turn(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.read_from).as_secs() / PAGE
    }

    fn field(&self, now: Instant) -> Field {
        let texts = &self.texts;
        let stands = self.board.stands();
        let undone = self
            .undone
            .map(|name| note(texts.text(name), Ink::Troubled));
        let is_unable = matches!(self.stage, Stage::Unable(_));
        let says_more = undone.is_none() || is_unable || self.refusal().is_some();
        let first = self.first().filter(|_| says_more);
        let mut notes: Vec<_> = first.into_iter().chain(undone).collect();
        let refused = self.refusal();
        let unknown = refused.filter(|why| self.known(why).is_none() && !why.is_empty());
        let mut more: Vec<_> = unknown
            .into_iter()
            .chain(&self.says)
            .map(|text| note(text, Ink::Plain))
            .collect();
        match &stands {
            None => notes.push(note(texts.text("no-keyboard"), Ink::Troubled)),
            Some(keys) => {
                if keys.caps_lock {
                    notes.push(note(texts.text("caps-lock"), Ink::Plain));
                }
                if keys.keypad_off {
                    notes.push(note(texts.text("num-lock"), Ink::Plain));
                }
            }
        }
        more.extend(self.hint().map(|text| note(text, Ink::Quiet)));
        let visible = match self.stage {
            Stage::Name(_) => self.who.is_none(),
            Stage::Asks {
                asked: Asked::Open(_),
                ..
            } => true,
            _ => false,
        };
        let typed = if visible {
            Typed::Letters(String::from_utf8_lossy(self.entry.typed()).into_owned())
        } else {
            Typed::Dots(self.entry.letters())
        };
        Field {
            prompt: match &self.stage {
                Stage::Asks {
                    asked: Asked::Secret(text) | Asked::Open(text),
                    ..
                } => text.clone(),
                _ if self.who.is_none() => texts.text("name"),
                _ => texts.text("password"),
            },
            typed,
            layout: stands.map(|keys| keys.layout).unwrap_or_default(),
            refused: refused.is_some() || self.is_too_long(),
            notes,
            more,
            turn: self.turn(now),
        }
    }

    fn refusal(&self) -> Option<&String> {
        self.refused.as_ref().filter(|_| self.takes_letters())
    }

    fn known(&self, why: &str) -> Option<String> {
        let (_, name) = KNOWN.iter().find(|(known, _)| *known == why)?;
        Some(self.texts.text(name))
    }

    fn first(&self) -> Option<Note> {
        let texts = &self.texts;
        let plain = |name| Some(note(texts.text(name), Ink::Plain));
        if self.is_too_long() {
            let name = if self.who.is_none() {
                "name-too-long"
            } else {
                "too-long"
            };
            return Some(note(texts.text(name), Ink::Troubled));
        }
        if let Some(why) = self.refusal() {
            let text = self.known(why).unwrap_or_else(|| texts.text("not-let-in"));
            return Some(note(text, Ink::Troubled));
        }
        match &self.stage {
            Stage::Quiet => None,
            Stage::Checks | Stage::Chosen | Stage::Begins { sends: true } => plain("checking"),
            Stage::Starts => {
                let session = self.sessions.get(self.chosen);
                let session = session.map(|(_, title)| title.as_str()).unwrap_or_default();
                let text = texts.with("starting", [("session", session.into())]);
                Some(note(text, Ink::Plain))
            }
            Stage::Unable(why) => {
                let text = texts.with("nobody-can-log-in", [("why", why.as_str().into())]);
                Some(note(text, Ink::Troubled))
            }
            Stage::Asks {
                asked: Asked::Secret(text) | Asked::Open(text),
                ..
            } => Some(note(text, Ink::Plain)),
            _ if !self.entry.is_empty() => plain("press-enter"),
            _ if self.who.is_none() => plain("type-your-name"),
            _ => plain("type-your-password"),
        }
    }

    fn hint(&self) -> Option<String> {
        let last = self.last.as_ref();
        match (&self.stage, &self.who) {
            _ if !self.entry.is_empty() => None,
            (Stage::Name(_) | Stage::Begins { .. } | Stage::Asks { .. }, Some(_)) => {
                Some(self.texts.text("another-name"))
            }
            (Stage::Name(_), None) => last.map(|last| {
                let last = [("name", last.as_str().into())];
                self.texts.with("back-to-the-last", last)
            }),
            _ => None,
        }
    }

    fn login(&self) -> Login {
        let texts = &self.texts;
        let session = self.sessions.get(self.chosen).map(|(_, title)| {
            let title = [("name", title.as_str().into())];
            texts.with("session", title)
        });
        let is_ready = !matches!(self.stage, Stage::Quiet);
        let ready = |text: Option<String>| text.filter(|_| is_ready).unwrap_or_default();
        Login {
            name: ready(self.who.clone()),
            session: ready(session),
            list: self.open.map(|at| List {
                titles: self.sessions.iter().map(|it| it.1.clone()).collect(),
                chosen: self.chosen,
                at,
            }),
            powers: ["sleep", "restart", "shut-down"].map(|name| texts.text(name)),
            lit: self.lit,
            focus: self.focus,
        }
    }
}

impl Front for Asking {
    fn guard(&self) -> BorrowedFd<'_> {
        self.guard.as_fd()
    }

    fn hears_the_guard(&mut self, now: Instant) -> Result<bool, String> {
        self.forgets(now);
        loop {
            match self.guard.hears()? {
                Heard::Nothing => return Ok(true),
                Heard::Closed => return Ok(false),
                Heard::Said(said, _) => self.hears(&said, now),
            }
        }
    }

    fn hears_bach(&mut self, said: &str, handles: Vec<OwnedFd>) -> Option<Backdrop> {
        self.undone = undone(said).or(self.undone);
        (said == "picture").then(|| shared(handles)).flatten()
    }

    fn asks_bach(&mut self) -> Option<&'static str> {
        self.power.take()
    }

    fn board(&mut self) -> &mut Board {
        &mut self.board
    }

    fn is_pressed(&mut self, _: u32, code: u32, now: Instant) {
        self.forgets(now);
        (self.pressed, self.used) = (now, now);
        self.undone = None;
        if let Some(goes) = self.board.goes(code) {
            self.board.stops_repeating();
            self.goes(goes);
            return;
        }
        let (takes, on_a_button) = (
            self.takes_letters(),
            self.focus.or(self.open.map(|_| Spot::Session)),
        );
        let (mut typed, mut presses) = (false, false);
        let Self { board, entry, .. } = self;
        let pressed = board.pressed(code, |letter| {
            if on_a_button.is_some() && letter == ' ' && !typed {
                presses = true;
            } else if takes {
                entry.takes(letter);
                typed = true;
            }
        });
        let presses = presses || pressed == Pressed::Enter && on_a_button.is_some();
        match pressed {
            _ if typed => self.is_typed(),
            _ if presses => {
                let choice = self.open.map(Spot::Choice);
                if let Some(spot) = choice.or(on_a_button) {
                    self.presses(spot);
                }
            }
            Pressed::Letters | Pressed::Nothing => {}
            Pressed::Escape => self.escapes(),
            Pressed::Backspace => {
                self.entry.loses_the_last_letter();
                self.board.holds(code, now);
                if let Stage::Begins { sends } = &mut self.stage {
                    *sends = false;
                }
            }
            Pressed::Enter => self.enters(now),
        }
    }

    fn is_under_the_pointer(&mut self, spot: Option<Spot>) {
        self.lit = spot;
    }

    fn is_clicked(&mut self, spot: Option<Spot>, now: Instant) {
        self.used = now;
        self.focus = None;
        self.undone = None;
        match spot {
            Some(spot) => self.presses(spot),
            None => self.open = None,
        }
    }

    fn is_pointed_at(&mut self, spot: Option<Spot>) {
        if let (Some(Spot::Choice(choice)), Some(at)) = (spot, &mut self.open) {
            *at = choice;
        }
    }

    fn is_scrolled(&mut self, by: f64) {
        let Some(at) = self.open else {
            return;
        };
        self.scrolled += by;
        let rows = (self.scrolled / ROW).trunc();
        self.scrolled -= rows * ROW;
        let last = self.sessions.len().saturating_sub(1);
        let at = at.saturating_add_signed(rows as isize);
        self.open = Some(at.min(last));
    }

    fn goes_on(&mut self, now: Instant) -> Result<(), String> {
        self.forgets(now);
        if self.board.is_pressed_again(now) {
            (self.pressed, self.used) = (now, now);
            self.entry.loses_the_last_letter();
            if self.entry.is_empty() {
                self.board.stops_repeating();
            }
        }
        self.failed.take().map_or(Ok(()), Err)
    }

    fn changes_at(&self, now: Instant) -> Instant {
        let turns = self.read_from + Duration::from_secs((self.turn(now) + 1) * PAGE);
        let next = [self.forgets_at(), self.board.again_at()];
        next.into_iter().flatten().fold(turns, Instant::min)
    }

    fn shows(&self, now: Instant) -> (Option<Field>, Option<Login>) {
        let is_ready = !matches!(self.stage, Stage::Quiet);
        (is_ready.then(|| self.field(now)), Some(self.login()))
    }

    fn ends(&mut self) {
        self.entry.wipes();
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
    use bach_kit::keys::trying::{
        self, KEY_A, KEY_BACKSPACE, KEY_DOWN, KEY_E, KEY_ENTER, KEY_ESCAPE, KEY_SHIFT, KEY_SPACE,
        KEY_TAB, KEY_UP,
    };
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};

    use super::*;
    use crate::board::Repeats;

    const RULES: &str = include_str!("../../../bach-guard/src/login/rules.rs");
    const NOT_RIGHT: &str = "wrong The name or the password is not right.";
    const MOMENT: Duration = Duration::from_secs(1);

    struct Desk {
        asking: Asking,
        guard: Line,
        begun: Instant,
        at: Duration,
    }

    impl Desk {
        fn empty() -> Self {
            let (flags, kind) = (SocketFlags::CLOEXEC, SocketType::SEQPACKET);
            let (guard, ours) = socketpair(AddressFamily::UNIX, kind, flags, None).unwrap();
            let texts = Rc::new(Texts::of_the_login(|_| None));
            let begun = Instant::now();
            let mut asking = Asking::new(Line::from(ours), Secret::empty(), texts, begun);
            asking.board().has_keys(trying::keys("us", "", ""));
            asking.board().repeats(Some(Repeats {
                after: MOMENT,
                every: MOMENT,
            }));
            Self {
                asking,
                guard: Line::from(guard),
                begun,
                at: Duration::ZERO,
            }
        }

        fn new(words: &[&str]) -> Self {
            let mut desk = Self::empty();
            desk.hears(&["session 1 Bach", "session 2 Plasma (Wayland)"]);
            desk.hears(words);
            desk.hears(&["ask 1 name"]);
            desk
        }

        fn kim() -> Self {
            Self::new(&["last kim", "last-session 2"])
        }

        fn now(&self) -> Instant {
            self.begun + self.at
        }

        fn hears(&mut self, words: &[&str]) {
            for word in words {
                self.guard.says(&[word.as_bytes()]).unwrap();
            }
            let now = self.now();
            assert_eq!(self.asking.hears_the_guard(now), Ok(true));
        }

        fn passes(&mut self, long: Duration) {
            self.at += long;
            assert_eq!(self.asking.goes_on(self.now()), Ok(()));
        }

        fn told(&mut self) -> Vec<String> {
            self.passes(Duration::ZERO);
            let mut told = Vec::new();
            while let Ok(Heard::Said(said, _)) = self.guard.hears() {
                told.push(said);
            }
            told
        }

        fn types(&mut self, codes: &[u32]) {
            for code in codes {
                self.asking.is_pressed(1, *code, self.now());
                self.asking.board().is_let_go(*code);
            }
        }

        fn clicks(&mut self, spot: Option<Spot>) {
            self.asking.is_clicked(spot, self.now());
        }

        fn field(&self) -> Field {
            self.asking.shows(self.now()).0.unwrap()
        }

        fn login(&self) -> Login {
            self.asking.shows(self.now()).1.unwrap()
        }

        fn first(&self) -> String {
            let notes = self.field().notes;
            notes.first().map(|note| note.text.clone()).unwrap()
        }

        fn shows(&self, name: &str, prompt: &str, typed: Typed) {
            let field = self.field();
            assert_eq!((field.prompt.as_str(), field.typed), (prompt, typed));
            assert_eq!(self.login().name, name);
        }
    }

    fn letters(letters: &str) -> Typed {
        Typed::Letters(letters.to_owned())
    }

    #[test]
    fn the_login_of_the_contract_from_start_to_end() {
        let mut desk = Desk::kim();
        desk.shows("kim", "Password", Typed::Dots(0));
        assert_eq!(desk.first(), "Type your password");
        assert_eq!(desk.login().session, "Session: Plasma (Wayland)");
        assert_eq!(desk.told(), [""; 0]);
        desk.types(&[KEY_A]);
        assert_eq!(desk.told(), ["name 1 kim"]);
        desk.types(&[KEY_E]);
        desk.hears(&["checking"]);
        desk.shows("kim", "Password", Typed::Dots(2));
        assert_eq!(desk.first(), "Press Enter");
        desk.types(&[KEY_ENTER]);
        assert_eq!((desk.first().as_str(), desk.told().len()), ("Checking", 0));
        desk.hears(&["ask 2 secret Password:"]);
        assert_eq!(desk.told(), ["answer 2 ae"]);
        desk.shows("kim", "Password", Typed::Dots(0));
        desk.types(&[KEY_A, KEY_ENTER]);
        desk.hears(&["checking", NOT_RIGHT]);
        assert_eq!(desk.told(), [""; 0]);
        assert_eq!(
            (desk.first().as_str(), desk.field().refused),
            ("Checking", false)
        );
        desk.hears(&["ask 3 name"]);
        assert!(desk.field().refused);
        desk.shows("kim", "Password", Typed::Dots(0));
        assert_eq!(desk.first(), "Wrong name or password. Try again.");
        desk.types(&[KEY_ENTER]);
        assert_eq!(desk.told(), ["name 3 kim"]);
        assert!(!desk.field().refused);
        desk.hears(&["ask 4 secret Password:"]);
        desk.types(&[KEY_ENTER, KEY_E]);
        assert_eq!(desk.told(), [""; 0]);
        desk.types(&[KEY_ENTER]);
        assert_eq!(desk.told(), ["answer 4 e"]);
        desk.hears(&["checking", "ask 5 session"]);
        assert_eq!(desk.told(), ["choose 5 2"]);
        for word in ["checking", "starting"] {
            desk.clicks(Some(Spot::Session));
            desk.types(&[KEY_TAB, KEY_ENTER]);
            assert_eq!(desk.login().list, None);
            desk.clicks(Some(Spot::Choice(0)));
            desk.hears(&[word]);
        }
        assert_eq!(desk.login().session, "Session: Plasma (Wayland)");
        assert_eq!(desk.first(), "Starting Plasma (Wayland)");
    }

    #[test]
    fn there_is_no_field_before_the_first_question() {
        let mut desk = Desk::empty();
        desk.hears(&["session 1 Bach", "session 2 Plasma", "last kim"]);
        let (field, login) = desk.asking.shows(desk.now());
        assert_eq!(field, None);
        let login = login.unwrap();
        assert_eq!([login.name, login.session], ["", ""]);
        desk.types(&[KEY_A, KEY_ENTER, KEY_ESCAPE, KEY_TAB]);
        assert_eq!(desk.login().focus, Some(Spot::Sleep));
        desk.clicks(Some(Spot::Session));
        assert_eq!(desk.login().list, None);
        desk.clicks(Some(Spot::Choice(1)));
        assert_eq!(desk.told(), [""; 0]);
        desk.hears(&["ask 1 name"]);
        desk.shows("kim", "Password", Typed::Dots(0));
        assert_eq!(desk.login().session, "Session: Bach");
    }

    #[test]
    fn the_wheel_goes_through_the_list_and_chooses_nothing() {
        let mut desk = Desk::empty();
        for number in 1..=40 {
            desk.hears(&[&format!("session {number} Session {number}")]);
        }
        desk.hears(&["ask 1 name"]);
        let at = |desk: &Desk| desk.login().list.map(|list| (list.chosen, list.at));
        desk.asking.is_scrolled(ROW);
        assert_eq!(at(&desk), None);
        desk.clicks(Some(Spot::Session));
        for (by, wanted) in [(ROW, 1), (ROW / 2.0, 1), (ROW / 2.0, 2), (-ROW, 1)] {
            desk.asking.is_scrolled(by);
            assert_eq!(at(&desk), Some((0, wanted)));
        }
        desk.asking.is_scrolled(-1e300);
        assert_eq!(at(&desk), Some((0, 0)));
        desk.asking.is_scrolled(1e300);
        assert_eq!(at(&desk), Some((0, 39)));
        assert_eq!(desk.login().session, "Session: Session 1");
        for (spot, wanted) in [
            (Some(Spot::Choice(7)), 7),
            (Some(Spot::Session), 7),
            (None, 7),
        ] {
            desk.asking.is_pointed_at(spot);
            assert_eq!(at(&desk), Some((0, wanted)));
        }
        desk.asking.is_scrolled(ROW);
        desk.types(&[KEY_ENTER]);
        assert_eq!(desk.login().session, "Session: Session 9");
        desk.asking.is_pointed_at(Some(Spot::Choice(3)));
        assert_eq!(at(&desk), None);
    }

    #[test]
    fn a_name_is_typed_in_sight_and_a_password_never() {
        let mut desk = Desk::new(&[]);
        desk.shows("", "Name", letters(""));
        assert_eq!(desk.first(), "Type your name");
        desk.types(&[KEY_ENTER, KEY_SPACE, KEY_ENTER, KEY_A, KEY_E, KEY_SPACE]);
        desk.shows("", "Name", letters(" ae "));
        assert_eq!(desk.told(), [""; 0]);
        desk.types(&[KEY_ENTER, KEY_E]);
        assert_eq!(desk.told(), ["name 1 ae"]);
        desk.shows("ae", "Password", Typed::Dots(1));
        desk.hears(&["ask 2 secret password: "]);
        desk.types(&[KEY_BACKSPACE, KEY_A, KEY_ENTER]);
        assert_eq!(desk.told(), ["answer 2 a"]);
        desk.hears(&[NOT_RIGHT, "ask 3 name"]);
        desk.shows("ae", "Password", Typed::Dots(0));
    }

    #[test]
    fn escape_clears_the_field_and_then_goes_to_another_name() {
        let mut desk = Desk::kim();
        let hint = |desk: &Desk| desk.field().more.pop().map(|note| note.text);
        let other = "Press Esc to log in with another name";
        assert_eq!(hint(&desk).as_deref(), Some(other));
        desk.types(&[KEY_ESCAPE]);
        desk.shows("", "Name", letters(""));
        assert_eq!(hint(&desk).as_deref(), Some("Press Esc to go back to kim"));
        desk.types(&[KEY_ESCAPE]);
        desk.shows("kim", "Password", Typed::Dots(0));
        desk.types(&[KEY_A, KEY_ENTER, KEY_ESCAPE]);
        desk.shows("kim", "Password", Typed::Dots(0));
        assert_eq!(desk.told(), ["name 1 kim"]);
        desk.hears(&["checking", "ask 2 secret Password:"]);
        assert_eq!(desk.told(), [""; 0]);
        desk.types(&[KEY_ESCAPE]);
        assert_eq!(desk.told(), ["cancel"]);
        desk.types(&[KEY_A, KEY_ENTER, KEY_ESCAPE]);
        assert_eq!(desk.told(), [""; 0]);
        desk.hears(&["ask 3 name"]);
        desk.shows("", "Name", letters(""));
    }

    #[test]
    fn what_was_typed_for_the_password_answers_no_other_question() {
        for (question, prompt, first) in [
            (
                "ask 2 secret One-time code:",
                "One-time code:",
                "One-time code:",
            ),
            ("ask 2 open Your token", "Your token", "Your token"),
            ("ask 2 session", "Password", "Checking"),
        ] {
            let mut desk = Desk::kim();
            desk.types(&[KEY_A, KEY_E, KEY_ENTER]);
            desk.hears(&[question]);
            let told = desk.told();
            assert!(!told.iter().any(|said| said.contains("ae")), "{told:?}");
            let empty = if question.contains("open") {
                letters("")
            } else {
                Typed::Dots(0)
            };
            desk.shows("kim", prompt, empty);
            assert_eq!(desk.first(), first);
        }
        let mut desk = Desk::kim();
        desk.types(&[KEY_ENTER]);
        desk.hears(&["ask 2 open Continue?"]);
        desk.types(&[KEY_ENTER]);
        assert_eq!(desk.told(), ["name 1 kim", "answer 2 "]);
    }

    #[test]
    fn a_session_is_chosen_with_keys_or_the_pointer_and_for_one_login_only() {
        let mut desk = Desk::kim();
        let session = |desk: &Desk| desk.login().session;
        let at = |desk: &Desk| desk.login().list.map(|list| (list.chosen, list.at));
        desk.types(&[KEY_TAB]);
        assert_eq!(desk.login().focus, Some(Spot::Session));
        desk.types(&[KEY_ENTER, KEY_DOWN]);
        assert_eq!(at(&desk), Some((1, 1)));
        desk.types(&[KEY_UP, KEY_UP]);
        assert_eq!(at(&desk), Some((1, 0)));
        desk.types(&[KEY_ENTER]);
        assert_eq!((at(&desk), session(&desk)), (None, "Session: Bach".into()));
        assert_eq!(desk.login().focus, None);
        desk.types(&[KEY_A, KEY_ENTER]);
        desk.hears(&["ask 2 secret Password:", NOT_RIGHT, "ask 3 name"]);
        assert_eq!(session(&desk), "Session: Plasma (Wayland)");
        desk.clicks(Some(Spot::Session));
        assert_eq!(at(&desk), Some((1, 1)));
        desk.clicks(None);
        desk.clicks(Some(Spot::Session));
        desk.types(&[KEY_ESCAPE]);
        assert_eq!(at(&desk), None);
        desk.clicks(Some(Spot::Session));
        desk.clicks(Some(Spot::Choice(7)));
        assert_eq!(session(&desk), "Session: Plasma (Wayland)");
        desk.clicks(Some(Spot::Session));
        desk.clicks(Some(Spot::Choice(0)));
        desk.types(&[KEY_A, KEY_ENTER]);
        desk.told();
        desk.hears(&["ask 4 secret Password:", "ask 5 session"]);
        assert_eq!(desk.told(), ["answer 4 a", "choose 5 1"]);
    }

    #[test]
    fn a_name_that_is_asked_for_anew_disturbs_nobody_who_is_there() {
        let mut desk = Desk::kim();
        desk.clicks(Some(Spot::Session));
        desk.clicks(Some(Spot::Choice(0)));
        desk.types(&[KEY_ESCAPE, KEY_A]);
        desk.passes(IN_USE - MOMENT);
        desk.hears(&["ask 2 name"]);
        desk.shows("", "Name", letters("a"));
        assert_eq!(desk.login().session, "Session: Bach");
        desk.clicks(Some(Spot::Session));
        desk.passes(IN_USE - MOMENT);
        desk.asking.is_scrolled(1.0);
        desk.asking.is_pointed_at(Some(Spot::Choice(0)));
        desk.passes(MOMENT);
        desk.hears(&["ask 3 name"]);
        desk.shows("kim", "Password", Typed::Dots(0));
        assert_eq!(desk.login().session, "Session: Plasma (Wayland)");
        desk.types(&[KEY_A]);
        assert_eq!(desk.told(), ["name 3 kim"]);
    }

    #[test]
    fn a_password_is_forgotten_when_nobody_types_for_30_seconds() {
        let mut desk = Desk::kim();
        desk.types(&[KEY_A, KEY_ENTER]);
        assert_eq!(desk.told(), ["name 1 kim"]);
        desk.passes(FORGOTTEN_AFTER);
        desk.shows("kim", "Password", Typed::Dots(0));
        desk.hears(&["ask 2 secret Password:"]);
        desk.types(&[KEY_E]);
        assert_eq!(desk.told(), [""; 0]);
        let rests = desk.asking.changes_at(desk.now()) - desk.now();
        assert!(rests <= FORGOTTEN_AFTER);
        desk.at += FORGOTTEN_AFTER;
        desk.types(&[KEY_A, KEY_ENTER]);
        assert_eq!(desk.told(), ["answer 2 a"]);
        desk.hears(&["ask 3 secret Password:"]);
        desk.types(&[KEY_A]);
        desk.passes(FORGOTTEN_AFTER - MOMENT);
        desk.clicks(None);
        desk.passes(MOMENT);
        desk.shows("kim", "Password", Typed::Dots(0));
    }

    #[test]
    fn a_question_that_comes_too_late_finds_no_password() {
        let mut desk = Desk::kim();
        desk.types(&[KEY_A, KEY_ENTER]);
        desk.at += FORGOTTEN_AFTER;
        desk.hears(&["ask 2 secret Password:"]);
        assert_eq!(desk.told(), ["name 1 kim"]);
        desk.shows("kim", "Password", Typed::Dots(0));
    }

    #[test]
    fn bach_is_asked_for_a_sleep_or_the_end_by_a_click_or_a_key() {
        let mut desk = Desk::kim();
        for (spot, tabs, word) in [
            (Spot::Sleep, 2, "power sleep"),
            (Spot::Restart, 3, "power restart"),
            (Spot::PowerOff, 4, "power off"),
        ] {
            desk.clicks(Some(spot));
            assert_eq!(desk.asking.asks_bach(), Some(word));
            assert_eq!(desk.asking.asks_bach(), None);
            for key in [KEY_ENTER, KEY_SPACE] {
                desk.types(&[KEY_TAB].repeat(tabs));
                assert_eq!(desk.login().focus, Some(spot));
                desk.types(&[key]);
                assert_eq!(desk.asking.asks_bach(), Some(word));
                assert_eq!(desk.login().focus, None);
            }
        }
        desk.types(&[KEY_TAB; 5]);
        assert_eq!(desk.login().focus, None);
        desk.types(&[KEY_TAB, KEY_TAB, KEY_ESCAPE, KEY_ENTER]);
        assert_eq!(desk.asking.asks_bach(), None);
        assert_eq!(desk.told(), ["name 1 kim"]);
        desk.types(&[KEY_TAB, KEY_A]);
        assert_eq!(desk.login().focus, None);
        desk.shows("kim", "Password", Typed::Dots(1));
    }

    #[test]
    fn what_came_of_no_button_is_said_until_somebody_goes_on() {
        let mut desk = Desk::kim();
        let usual = desk.first();
        for (what, says, unsure) in [
            (
                "sleep",
                "The computer did not go to sleep.",
                "will go to sleep.",
            ),
            ("restart", "The computer did not restart.", "will restart."),
            ("off", "The computer did not shut down.", "will shut down."),
        ] {
            let word = format!("power-failed {what}");
            assert!(desk.asking.hears_bach(&word, Vec::new()).is_none());
            assert_eq!(desk.first(), says);
            desk.types(&[KEY_SHIFT]);
            assert_eq!(desk.first(), usual);
            let word = format!("power-unsure {what}");
            desk.asking.hears_bach(&word, Vec::new());
            assert!(desk.first().starts_with("It is not known whether "));
            assert!(desk.first().ends_with(unsure), "{}", desk.first());
            desk.clicks(None);
            assert_eq!(desk.first(), usual);
        }
        let unknown = [
            "power-failed",
            "power-failed on",
            "power-failed power off",
            "power-late off",
        ];
        let failed = "power-failed off";
        for (known, says) in [
            ("", usual.as_str()),
            (failed, "The computer did not shut down."),
        ] {
            desk.asking.hears_bach(known, Vec::new());
            for word in unknown {
                desk.asking.hears_bach(word, Vec::new());
                assert_eq!(desk.first(), says, "{word}");
            }
        }
    }

    #[test]
    fn why_somebody_was_not_let_in_is_said_beside_what_came_of_no_button() {
        for ((sentence, name), refused_first) in KNOWN
            .iter()
            .flat_map(|known| [(known, true), (known, false)])
        {
            let mut desk = Desk::kim();
            desk.types(&[KEY_A, KEY_ENTER]);
            desk.hears(&["ask 2 secret Password:"]);
            let wrong = format!("wrong {sentence}");
            let refused = |desk: &mut Desk| desk.hears(&[&wrong, "ask 3 name"]);
            if refused_first {
                refused(&mut desk);
            }
            desk.asking.hears_bach("power-failed sleep", Vec::new());
            if !refused_first {
                refused(&mut desk);
            }
            let texts = Texts::of_the_login(|_| None);
            let notes = [*name, "no-sleep"].map(|name| note(texts.text(name), Ink::Troubled));
            assert_eq!(desk.field().notes, notes, "{sentence} {refused_first}");
        }
    }

    #[test]
    fn why_nobody_can_log_in_is_said_beside_what_came_of_no_button() {
        for unable_first in [true, false] {
            let mut desk = Desk::empty();
            let unable = |desk: &mut Desk| desk.hears(&["unable no session was found"]);
            if unable_first {
                unable(&mut desk);
            }
            desk.asking.hears_bach("power-failed off", Vec::new());
            if !unable_first {
                unable(&mut desk);
            }
            let notes = desk.field().notes;
            let notes: Vec<_> = notes.iter().map(|note| note.text.as_str()).collect();
            let [why, undone] = notes[..] else {
                panic!("two notes, not {notes:?}");
            };
            assert!(why.ends_with("no session was found"));
            assert_eq!(undone, "The computer did not shut down.");
        }
    }

    #[test]
    fn what_is_too_long_is_refused_whole() {
        let mut desk = Desk::new(&[]);
        desk.types(&[KEY_A; LONGEST_NAME + 1]);
        assert!(desk.field().refused && desk.first().contains("longer than a name"));
        desk.types(&[KEY_ENTER]);
        desk.shows("", "Name", letters(""));
        desk.types(&[KEY_A; LONGEST_NAME]);
        desk.types(&[KEY_ENTER]);
        let name = "a".repeat(LONGEST_NAME);
        assert_eq!(desk.told(), [format!("name 1 {name}")]);
        desk.hears(&["ask 2 secret Password:"]);
        desk.types(&[KEY_E; bach_secret::LONGEST + 1]);
        assert!(desk.field().refused && desk.first().contains("longer than a password"));
        desk.types(&[KEY_ENTER]);
        assert_eq!(desk.told(), [""; 0]);
        desk.types(&[KEY_E, KEY_ENTER]);
        assert_eq!(desk.told(), ["answer 2 e"]);
    }

    #[test]
    fn what_the_guard_says_is_shown_and_its_own_sentences_are_translated() {
        for (sentence, name) in KNOWN {
            assert!(RULES.contains(&format!("\"{sentence}\"")), "{sentence}");
            let mut desk = Desk::kim();
            desk.hears(&[&format!("wrong {sentence}"), "ask 2 name"]);
            let field = desk.field();
            let text = Texts::of_the_login(|_| None).text(name);
            assert_eq!(field.notes, [note(text, Ink::Troubled)]);
            assert_eq!(field.more.len(), 1);
        }
        let mut desk = Desk::kim();
        desk.types(&[KEY_A, KEY_ENTER]);
        desk.hears(&["ask 2 secret Password:"]);
        let says = ["says You have mail", "says and more", "wrong Not today"];
        desk.hears(&says);
        desk.hears(&["ask 3 name"]);
        let field = desk.field();
        assert_eq!(desk.first(), "You were not let in. Try again.");
        let more: Vec<_> = field.more.iter().map(|note| note.text.as_str()).collect();
        assert_eq!(more[..3], ["Not today", "You have mail", "and more"]);
        desk.types(&[KEY_A]);
        let more = desk.field().more;
        assert_eq!(more, []);
    }

    #[test]
    fn where_nobody_can_log_in_nothing_is_taken_and_the_computer_can_be_switched_off() {
        let mut desk = Desk::empty();
        desk.hears(&["ask 1 name", NOT_RIGHT, "unable no session was found"]);
        assert!(desk.first().ends_with("no session was found"));
        desk.types(&[KEY_A, KEY_ENTER, KEY_ESCAPE]);
        assert_eq!(desk.told(), [""; 0]);
        assert_eq!(desk.field().typed, Typed::Dots(0));
        assert_eq!(desk.login().session, "");
        desk.types(&[KEY_TAB]);
        assert_eq!(desk.login().focus, Some(Spot::Sleep));
        desk.clicks(Some(Spot::PowerOff));
        assert_eq!(desk.asking.asks_bach(), Some("power off"));
    }

    #[test]
    fn no_word_of_the_guard_upsets_it() {
        for word in [
            "ask",
            "ask x name",
            "ask 9 riddle",
            "session",
            "session x y",
            "last ",
            "last-session 9",
            "last-session x",
            "later words",
        ] {
            let mut desk = Desk::new(&[]);
            desk.hears(&[word]);
            desk.shows("", "Name", letters(""));
            assert_eq!(desk.login().session, "Session: Bach", "{word}");
        }
        let mut desk = Desk::kim();
        for number in 3..200 {
            desk.hears(&[&format!("session {number} More"), "says More"]);
        }
        desk.clicks(Some(Spot::Session));
        assert_eq!(desk.login().list.unwrap().titles.len(), SESSIONS);
        assert!(desk.field().more.len() <= TEXTS + 1);
        desk.types(&[KEY_SHIFT]);
        assert!(desk.told().is_empty());
    }
}

use std::os::fd::{AsFd, OwnedFd};
use std::time::Instant;

use bach_model::Run;

use super::lines::{Line, Lines, Pace, SILENT_FOR, Said, shown};

const READ_AT_THE_END: usize = 64;
const HERE: &str = "here";
const WELL: &str = "well";
const WRONG_FORM: &str = "sent a message of the wrong form";

pub(super) struct Guard<W> {
    pub(super) run: Run,
    pub(super) id: u64,
    pub(super) ended: bool,
    line: Line,
    reads: fn(&str) -> Option<W>,
    here: bool,
    waits: Option<(u64, OwnedFd)>,
    heard: Instant,
    pace: Pace,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum News<W> {
    Here,
    Says(W),
    Fails(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Word {
    Note(String),
    Yes { lock: u64, sleep: u64 },
    Broken { program: u64, how: String },
}

pub(super) fn line(lines: &Lines) -> Result<(Line, OwnedFd), String> {
    let (line, theirs) = Line::pair()?;
    lines.listens(&line)?;
    Ok((line, theirs))
}

impl<W> Guard<W> {
    pub(super) fn new(
        run: Run,
        id: u64,
        line: Line,
        reads: fn(&str) -> Option<W>,
        now: Instant,
    ) -> Guard<W> {
        Guard {
            run,
            id,
            ended: false,
            line,
            reads,
            here: false,
            waits: None,
            heard: now,
            pace: Pace::new(now),
        }
    }

    pub(super) fn runs(&mut self) {
        self.line.runs();
    }

    pub(super) fn due(&self) -> Instant {
        self.heard + SILENT_FOR
    }

    pub(super) fn begins(&mut self, with: &str) -> bool {
        let told = self.line.says(with, &[]);
        let waits = self.waits.take();
        told && waits.is_none_or(|(number, line)| self.gets(number, line))
    }

    pub(super) fn gets(&mut self, number: u64, line: OwnedFd) -> bool {
        if self.here {
            return self
                .line
                .says(&format!("program {number}"), &[line.as_fd()]);
        }
        self.waits = Some((number, line));
        true
    }

    pub(super) fn forgets(&mut self, number: u64) {
        self.waits.take_if(|(waits, _)| *waits == number);
    }

    pub(super) fn hears(&mut self, now: Instant) -> Option<News<W>> {
        loop {
            let text = match self.line.hears() {
                Said::Nothing if now >= self.due() => return fails("was silent for 15 s"),
                Said::Nothing => return None,
                Said::Text(text) => text,
                Said::Unread => return fails(WRONG_FORM),
                Said::Closed => return fails("closed its line"),
            };
            if !self.pace.keeps(now) {
                return fails("sent too many messages");
            }
            self.heard = now;
            return match (self.here, text.as_str()) {
                (true, WELL) => continue,
                (false, HERE) => {
                    self.here = true;
                    Some(News::Here)
                }
                (true, text) => match (self.reads)(text) {
                    Some(word) => Some(News::Says(word)),
                    None => fails(WRONG_FORM),
                },
                _ => fails(WRONG_FORM),
            };
        }
    }
}

impl Guard<Word> {
    pub(super) fn locks(&mut self, lock: u64, sleep: u64, note: Option<&str>) -> bool {
        let note = note.map(|note| format!(" {note}")).unwrap_or_default();
        self.begins(&format!("lock {lock} {sleep}{note}"))
    }

    pub(super) fn sleeps(&mut self, sleep: u64) -> bool {
        !self.here || self.line.says(&format!("sleeps {sleep}"), &[])
    }

    pub(super) fn last_note(mut self) -> Option<String> {
        let mut last = None;
        let mut left = READ_AT_THE_END;
        while let Said::Text(text) = self.line.hears() {
            if let Some(Word::Note(note)) = read(&text) {
                last = Some(note);
            }
            left = left.saturating_sub(1);
            if left == 0 {
                break;
            }
        }
        last
    }
}

pub(super) fn read(text: &str) -> Option<Word> {
    let word = match text.split_once(' ')? {
        ("note", note) => Word::Note(noted(note)?),
        ("yes", yes) => {
            let (lock, sleep) = yes.strip_prefix("password ")?.split_once(' ')?;
            Word::Yes {
                lock: number(lock)?,
                sleep: number(sleep)?,
            }
        }
        ("broken", broken) => {
            let (program, how) = broke(broken)?;
            Word::Broken { program, how }
        }
        _ => return None,
    };
    Some(word)
}

pub(super) fn broke(said: &str) -> Option<(u64, String)> {
    let (program, how) = said.split_once(' ')?;
    Some((number(program)?, reason(how)?))
}

pub(super) fn reason(said: &str) -> Option<String> {
    let is_text = !said.trim().is_empty() && !said.contains(char::is_control);
    is_text.then(|| shown(said))
}

fn noted(note: &str) -> Option<String> {
    let (wrong, rest) = note.split_once(' ')?;
    let (until, checking) = rest.split_once(' ')?;
    let wrong = u32::try_from(number(wrong)?).ok()?;
    let until = number(until)?;
    let checking = ["checking", "waiting"]
        .into_iter()
        .find(|word| *word == checking)?;
    Some(format!("{wrong} {until} {checking}"))
}

pub(super) fn number(text: &str) -> Option<u64> {
    let number: u64 = text.parse().ok()?;
    (number.to_string() == text).then_some(number)
}

fn fails<W>(how: &str) -> Option<News<W>> {
    Some(News::Fails(how.to_string()))
}

use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use bach_config::Command;
use bach_model::Failure;

use super::Programs;
use super::lines::{Line, Lines, MESSAGES_A_SECOND, Pace, SILENT_FOR, Said, shown};
use crate::starter::{self, GREETD, HandedAs, LOGIN_STAGE, Own, Trouble};

pub(super) struct Contract {
    pub(super) name: &'static str,
    pub(super) told_as: &'static str,
    pub(super) line_as: &'static str,
    pub(super) own: Own,
    pub(super) words: &'static [&'static str],
}

pub(super) const LOCKS: Contract = Contract {
    name: "guarded 1",
    told_as: "BACH_LOCK_CONTRACT",
    line_as: "BACH_LOCK_LINE",
    own: Own::Lock,
    words: &[],
};
const NOT_TOLD: [&str; 6] = [
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "DISPLAY",
    "WAYLAND_DEBUG",
    GREETD,
    LOGIN_STAGE,
];
pub(super) const NAMES_WITHIN: Duration = Duration::from_secs(2);
pub(super) const UNREAD: &str = "sent a message that is too long or no text";
pub(super) const UNKNOWN_WORD: &str = "sent a word that Bach does not know";
const WELL: &str = "well";

pub(super) struct Talk {
    contract: &'static Contract,
    line: Line,
    names_until: Option<Instant>,
    speaks: bool,
    heard: Instant,
    pace: Pace,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum News {
    Speaks,
    Asks(&'static str),
    Fails(Failure, String),
}

impl Talk {
    pub(super) fn new(
        contract: &'static Contract,
        lines: &Lines,
        now: Instant,
    ) -> Result<(Talk, OwnedFd), String> {
        let (line, theirs) = Line::pair()?;
        lines.listens(&line)?;
        let talk = Talk {
            contract,
            line,
            names_until: None,
            speaks: false,
            heard: now,
            pace: Pace::new(now),
        };
        Ok((talk, theirs))
    }

    pub(super) fn runs(&mut self, now: Instant) {
        self.line.runs();
        self.names_until = Some(now + NAMES_WITHIN);
    }

    pub(super) fn starts(&self, word: &str, wayland: &impl AsFd, guard: &impl AsFd) -> bool {
        self.line.says(word, &[wayland.as_fd(), guard.as_fd()])
    }

    pub(super) fn gives(&self, word: &str, handle: &impl AsFd) -> bool {
        self.speaks && self.line.says(word, &[handle.as_fd()])
    }

    pub(super) fn says(&self, word: &str) -> bool {
        self.speaks && self.line.says(word, &[])
    }

    pub(super) fn due(&self) -> Option<Instant> {
        if self.speaks {
            Some(self.heard + SILENT_FOR)
        } else {
            self.names_until
        }
    }

    pub(super) fn hears(&mut self, now: Instant) -> Option<News> {
        loop {
            let text = match self.line.hears() {
                Said::Nothing => return self.late(now),
                Said::Text(text) => text,
                Said::Unread => return fails(UNREAD),
                Said::Closed => return fails("closed its line to Bach"),
            };
            if !self.pace.keeps(now) {
                return Some(News::Fails(
                    Failure::Gone,
                    format!("sent more than {MESSAGES_A_SECOND} messages in a second"),
                ));
            }
            self.heard = now;
            if !self.speaks {
                return Some(match names(self.contract, &self.line, &text) {
                    Ok(()) => {
                        self.speaks = true;
                        News::Speaks
                    }
                    Err(why) => News::Fails(Failure::Misfit, why),
                });
            }
            if text != WELL {
                let mut words = self.contract.words.iter();
                return match words.find(|word| **word == text) {
                    Some(word) => Some(News::Asks(word)),
                    None => fails(UNKNOWN_WORD),
                };
            }
        }
    }

    fn late(&self, now: Instant) -> Option<News> {
        if self.due().is_none_or(|due| now < due) {
            return None;
        }
        if self.speaks {
            return fails("was silent for 15 s");
        }
        Some(News::Fails(Failure::Misfit, says_nothing(self.contract)))
    }
}

fn fails(how: &str) -> Option<News> {
    Some(News::Fails(Failure::Gone, how.to_string()))
}

pub(super) fn names(contract: &Contract, line: &Line, text: &str) -> Result<(), String> {
    let name = contract.name;
    if text == name {
        return Ok(());
    }
    let _ = line.says(&format!("refused {name}"), &[]);
    Err(format!(
        "speaks `{}`, and Bach speaks `{name}`",
        shown(text)
    ))
}

pub(super) fn says_nothing(contract: &Contract) -> String {
    let name = contract.name;
    format!("did not say within 2 s that it speaks `{name}`")
}

pub(super) fn starts(
    contract: &Contract,
    programs: &mut impl Programs,
    named: Option<&Command>,
    control: Option<&str>,
    theirs: &OwnedFd,
) -> Result<u64, Trouble> {
    let mut env = vec![(contract.told_as, contract.name)];
    if let Some(control) = control {
        env.push((starter::CONTROL_SOCKET, control));
    }
    let line = HandedAs::Variable(contract.line_as.to_string());
    let handed = (line, theirs.as_fd());
    let Some(named) = named else {
        return programs.start_own(contract.own, &env, &NOT_TOLD, handed);
    };
    let args: Vec<&str> = named.args.iter().map(String::as_str).collect();
    programs.start_without(&named.program, &args, &env, &NOT_TOLD, handed)
}

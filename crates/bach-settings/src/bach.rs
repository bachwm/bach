use std::collections::VecDeque;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::event::PollFlags;
use rustix::io::Errno;
use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketAddrUnix, SocketFlags, SocketType, connect, recv,
    send, socket_with,
};
use serde_json::Value;

use crate::page::Does;
use crate::told::{Refused, State};

const SPEAKS: &str = "bach-control 1";
const LONGEST_LINE: usize = 1 << 20;
const PIECE: usize = 16 << 10;
const PIECES_AT_ONCE: usize = 16;
const AGAIN_AFTER: Duration = Duration::from_secs(1);
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

pub const NOT_THERE: &str = "lost-no-session";
const SILENT: &str = "lost-silent";
const BUSY: &str = "lost-busy";
const OTHER: &str = "lost-other";
const STRANGE: &str = "lost-strange";
const NO_ANSWER: &str = "no-answer";

#[derive(Debug, PartialEq, Eq)]
pub enum News {
    State(State),
    Lost(&'static str),
    Answered(Option<Refused>),
}

struct Line {
    socket: OwnedFd,
    unsent: Vec<u8>,
    unread: Vec<u8>,
}

struct Watching {
    line: Line,
    run: Option<String>,
    until: Option<Instant>,
}

struct Asking {
    line: Line,
    awaited: u32,
    until: Instant,
}

pub struct Bach {
    path: PathBuf,
    watching: Option<Watching>,
    again: Instant,
    asking: Option<Asking>,
}

impl Line {
    fn to(path: &Path, says: String) -> Result<Self, Errno> {
        let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
        let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
        connect(&socket, &SocketAddrUnix::new(path)?)?;
        Ok(Self {
            socket,
            unsent: says.into_bytes(),
            unread: Vec::new(),
        })
    }

    fn wants(&self) -> PollFlags {
        if self.unsent.is_empty() {
            PollFlags::IN
        } else {
            PollFlags::IN | PollFlags::OUT
        }
    }

    fn sends(&mut self) -> Result<(), Errno> {
        while !self.unsent.is_empty() {
            match send(&self.socket, &self.unsent, SendFlags::NOSIGNAL) {
                Ok(sent) => drop(self.unsent.drain(..sent)),
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn hears(&mut self) -> Result<(VecDeque<Value>, bool), Errno> {
        let mut piece = [0; PIECE];
        let mut open = true;
        for _ in 0..PIECES_AT_ONCE {
            match recv(&self.socket, &mut piece, RecvFlags::empty()) {
                Ok((_, 0)) => {
                    open = false;
                    break;
                }
                Ok((_, read)) => {
                    self.unread
                        .extend_from_slice(piece.get(..read).unwrap_or_default());
                }
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => break,
                Err(Errno::CONNRESET) => {
                    open = false;
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        let mut lines = VecDeque::new();
        while let Some(end) = self.unread.iter().position(|byte| *byte == b'\n') {
            if end > LONGEST_LINE {
                return Err(Errno::MSGSIZE);
            }
            let line: Vec<u8> = self.unread.drain(..=end).collect();
            lines.push_back(serde_json::from_slice(&line).map_err(|_| Errno::PROTO)?);
        }
        if self.unread.len() > LONGEST_LINE {
            return Err(Errno::MSGSIZE);
        }
        Ok((lines, open))
    }
}

fn refusal(told: &Value) -> Option<(&str, &str)> {
    let refused = told.get("refused")?;
    let word = |name: &str| refused.get(name).and_then(Value::as_str);
    Some((word("code")?, word("text").unwrap_or_default()))
}

fn quoted(name: &str) -> String {
    let breaks = |letter: char| letter == '"' || letter.is_control();
    format!("\"{}\"", name.replace(breaks, "'"))
}

impl Watching {
    fn goes_on(&mut self, now: Instant) -> Result<Option<State>, &'static str> {
        self.line.sends().map_err(|_| SILENT)?;
        let (lines, open) = self.line.hears().map_err(|error| match error {
            Errno::PROTO => OTHER,
            Errno::MSGSIZE => STRANGE,
            _ => SILENT,
        })?;
        let mut state = None;
        for told in lines {
            match refusal(&told) {
                Some(("busy", _)) => return Err(BUSY),
                Some(("version", _)) => return Err(OTHER),
                Some(_) => return Err(SILENT),
                None => {}
            }
            if self.run.is_none() {
                let run = told.get("run").and_then(Value::as_str).ok_or(OTHER)?;
                self.run = Some(run.to_owned());
                continue;
            }
            state = Some(State::told(&told).ok_or(STRANGE)?);
            self.until = None;
            self.line.unsent.extend_from_slice(b"next\n");
        }
        if !open || self.until.is_some_and(|until| now >= until) {
            return Err(SILENT);
        }
        self.line.sends().map_err(|_| SILENT)?;
        Ok(state)
    }
}

impl Asking {
    fn goes_on(&mut self, now: Instant) -> Option<Option<Refused>> {
        let failed = || Some(Some(Refused::new(NO_ANSWER, "")));
        if now >= self.until || self.line.sends().is_err() {
            return failed();
        }
        let Ok((lines, open)) = self.line.hears() else {
            return failed();
        };
        for told in lines {
            if let Some((code, text)) = refusal(&told) {
                return Some(Some(Refused::new(code, text)));
            }
            self.awaited = self.awaited.saturating_sub(1);
            if self.awaited == 0 {
                return Some(None);
            }
        }
        if open { None } else { failed() }
    }
}

impl Bach {
    pub fn at(path: PathBuf, now: Instant) -> Self {
        Self {
            path,
            watching: None,
            again: now,
            asking: None,
        }
    }

    pub fn goes_on(&mut self, now: Instant) -> Vec<News> {
        let mut news = Vec::new();
        if self.watching.is_none() && now >= self.again {
            match Line::to(&self.path, format!("{SPEAKS}\nwatch\n")) {
                Ok(line) => {
                    self.watching = Some(Watching {
                        line,
                        run: None,
                        until: Some(now + ANSWERS_WITHIN),
                    });
                }
                Err(_) => self.is_lost(SILENT, now, &mut news),
            }
        }
        let watched = self.watching.as_mut();
        match watched.map(|watching| watching.goes_on(now)) {
            Some(Ok(Some(state))) => news.push(News::State(state)),
            Some(Err(why)) => self.is_lost(why, now, &mut news),
            Some(Ok(None)) | None => {}
        }
        if let Some(answer) = self.asking.as_mut().and_then(|asking| asking.goes_on(now)) {
            self.asking = None;
            news.push(News::Answered(answer));
        }
        news
    }

    fn is_lost(&mut self, why: &'static str, now: Instant, news: &mut Vec<News>) {
        self.watching = None;
        self.asking = None;
        self.again = now + AGAIN_AFTER;
        news.push(News::Lost(why));
    }

    pub fn asks(&mut self, does: &Does, now: Instant) -> Result<(), Refused> {
        let unanswered = || Refused::new(NO_ANSWER, "");
        let run = self
            .watching
            .as_ref()
            .and_then(|watching| watching.run.as_ref())
            .ok_or_else(unanswered)?;
        let request = match does {
            Does::Change(change) => change.written(),
            Does::Keep(trial) => format!("keep {trial}\n"),
            Does::Revert(trial) => format!("revert {trial}\n"),
            Does::Rotate(turn) => format!("tablet turned {}\ntablet keep\n", turn.word()),
            Does::Use { name, trial } => {
                let trial = trial.map_or_else(|| "none".to_owned(), |trial| trial.to_string());
                match name {
                    Some(name) => format!("profile use {trial} {}\n", quoted(name)),
                    None => format!("profile automatic {trial}\n"),
                }
            }
            Does::Save(name) => format!("profile save {}\n", quoted(name)),
            Does::Rename(from, to) => format!("profile rename {} {}\n", quoted(from), quoted(to)),
            Does::Delete(name) => format!("profile delete {}\n", quoted(name)),
        };
        let line = Line::to(&self.path, format!("{SPEAKS} {run}\n{request}"));
        self.asking = Some(Asking {
            line: line.map_err(|_| unanswered())?,
            awaited: if matches!(does, Does::Rotate(_)) {
                3
            } else {
                2
            },
            until: now + ANSWERS_WITHIN,
        });
        Ok(())
    }

    pub fn lines(&self) -> impl Iterator<Item = (BorrowedFd<'_>, PollFlags)> {
        let watching = self.watching.iter().map(|watching| &watching.line);
        let asking = self.asking.iter().map(|asking| &asking.line);
        watching
            .chain(asking)
            .map(|line| (line.socket.as_fd(), line.wants()))
    }

    pub fn wakes_at(&self) -> Option<Instant> {
        let again = self.watching.is_none().then_some(self.again);
        let first = self.watching.as_ref().and_then(|watching| watching.until);
        let until = self.asking.as_ref().map(|asking| asking.until);
        [again, first, until].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests;

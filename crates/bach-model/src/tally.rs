use std::collections::VecDeque;
use std::fmt::Write as _;

use crate::contract::Time;
use crate::rounds::Kind;

pub const KEPT_ROUNDS: usize = 32;
pub const COUNT_EVERY_MS: u64 = 1_000;
pub const COUNTED_LINES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Round(Kind, u64),
    Redraw(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Done {
    kind: Kind,
    number: u64,
    took_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Tally {
    kept: VecDeque<Done>,
    manage: u64,
    render: u64,
    longest: Option<Done>,
    since: Option<Time>,
    lines: VecDeque<String>,
}

impl Tally {
    pub fn finished(&mut self, kind: Kind, number: u64, took_ms: u64, now: Time) {
        let done = Done {
            kind,
            number,
            took_ms,
        };
        if self.kept.len() >= KEPT_ROUNDS {
            self.kept.pop_front();
        }
        self.kept.push_back(done);
        match kind {
            Kind::Manage => self.manage = self.manage.saturating_add(1),
            Kind::Render => self.render = self.render.saturating_add(1),
        }
        if self.longest.is_none_or(|longest| took_ms > longest.took_ms) {
            self.longest = Some(done);
        }
        let since = *self.since.get_or_insert(now);
        if now.0.saturating_sub(since.0) >= COUNT_EVERY_MS {
            self.count();
        }
    }

    pub fn dropped(&mut self, open: Option<Open>) {
        self.count();
        if self.kept.is_empty() && open.is_none() {
            return;
        }
        let mut line = String::from("the window manager's last rounds:");
        for (at, done) in self.kept.iter().enumerate() {
            let _ = write!(
                line,
                "{} {} {} {} ms",
                if at == 0 { "" } else { "," },
                kind_word(done.kind),
                done.number,
                done.took_ms
            );
        }
        if self.kept.is_empty() {
            line.push_str(" none finished");
        }
        match open {
            Some(Open::Round(kind, number)) => {
                let _ = write!(line, "; {} {number} open", kind_word(kind));
            }
            Some(Open::Redraw(number)) => {
                let _ = write!(line, "; apps redrawing after manage {number}");
            }
            None => {}
        }
        self.push(line);
        self.kept.clear();
    }

    pub fn lines(&mut self) -> Vec<String> {
        self.lines.drain(..).collect()
    }

    fn count(&mut self) {
        self.since = None;
        let Some(longest) = self.longest.take() else {
            return;
        };
        let line = format!(
            "window manager rounds: {} manage, {} render, the longest {} {} at {} ms",
            self.manage,
            self.render,
            kind_word(longest.kind),
            longest.number,
            longest.took_ms
        );
        self.manage = 0;
        self.render = 0;
        self.push(line);
    }

    fn push(&mut self, line: String) {
        if self.lines.len() >= COUNTED_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Manage => "manage",
        Kind::Render => "render",
    }
}

#[cfg(test)]
mod tests;

use std::time::Instant;

use bach_model::{Kind, Setting};

use super::json;
use super::profiles;
use super::spoken::{Code, refused_at};
use super::tablets;

pub const LINES_MOST: usize = 256;
const UNCLEAR_LINE: &str = "a line between `change` and `apply` is `monitor ID SETTING`";
const UNCLEAR_MIRROR: &str = "`mirror` takes the `id` of the monitor to copy, or none";
const TWICE: &str = "this monitor is given that setting twice in one change";
const TWO_MAIN: &str = "one change names one main screen, and this is the second";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Setting(Setting),
    Mirror(u64),
}

impl What {
    fn kind(&self) -> Kind {
        match self {
            What::Setting(setting) => setting.kind(),
            What::Mirror(_) => Kind::Mirror,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub monitor: u64,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tried {
    Change {
        saw: Option<u64>,
        asked: Vec<Asked>,
    },
    Keep(u64),
    Revert(u64),
    Profile {
        saw: Option<u64>,
        asked: profiles::Asked,
    },
    Tablet(tablets::Asked),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Changed(Option<u64>),
    Settled,
    Shown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub code: Code,
    pub line: Option<usize>,
    pub text: String,
}

pub fn answer(tried: Result<Done, No>) -> String {
    let done = match tried {
        Ok(done) => done,
        Err(no) => return refused_at(no.code, no.line, &no.text),
    };
    let mut line = String::new();
    json::object(&mut line, |object| {
        object.object("done", |object| match &done {
            Done::Changed(trial) => object.number("trial", *trial),
            Done::Shown(text) => object.text("profile", Some(text)),
            Done::Settled => {}
        });
    });
    line.push('\n');
    line
}

pub struct Changing {
    saw: Option<u64>,
    asked: Vec<Asked>,
    lines: usize,
    wrong: Option<No>,
    pub begun: Instant,
}

pub enum Begins {
    Change(Changing),
    Whole(Tried),
}

pub(super) fn whole(word: &str) -> Option<u64> {
    let digits = !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| word.parse().ok()).flatten()
}

pub fn begins(line: &[u8], begun: Instant) -> Option<Begins> {
    let line = std::str::from_utf8(line).ok()?;
    if let Some(line) = line.strip_prefix("profile ") {
        let (asked, saw) = profiles::asked_of(line)?;
        return Some(Begins::Whole(Tried::Profile { saw, asked }));
    }
    if let Some(line) = line.strip_prefix("tablet ") {
        return Some(Begins::Whole(Tried::Tablet(tablets::asked(line)?)));
    }
    let words: Vec<&str> = line.split(' ').collect();
    let saw = match words.as_slice() {
        ["change", "none"] => None,
        ["change", trial] => Some(whole(trial)?),
        ["keep", trial] => return Some(Begins::Whole(Tried::Keep(whole(trial)?))),
        ["revert", trial] => return Some(Begins::Whole(Tried::Revert(whole(trial)?))),
        _ => return None,
    };
    Some(Begins::Change(Changing {
        saw,
        asked: Vec::new(),
        lines: 0,
        wrong: None,
        begun,
    }))
}

fn asked(line: &[u8]) -> Result<Asked, &'static str> {
    let words: Vec<&str> = std::str::from_utf8(line)
        .map_err(|_| UNCLEAR_LINE)?
        .split(' ')
        .collect();
    let ["monitor", id, setting @ ..] = words.as_slice() else {
        return Err(UNCLEAR_LINE);
    };
    let monitor = whole(id).ok_or(UNCLEAR_LINE)?;
    let what = match setting {
        ["mirror", "none"] => What::Setting(Setting::Mirror(None)),
        ["mirror", copied] => What::Mirror(whole(copied).ok_or(UNCLEAR_MIRROR)?),
        ["mirror", ..] => return Err(UNCLEAR_MIRROR),
        other => What::Setting(super::setting(other)?),
    };
    Ok(Asked { monitor, what })
}

impl Changing {
    pub fn full(&self) -> bool {
        self.lines >= LINES_MOST
    }

    pub fn takes(&mut self, line: &[u8]) {
        self.lines = self.lines.saturating_add(1);
        if self.wrong.is_some() {
            return;
        }
        let taken = asked(line).and_then(|new| {
            let mut alike = self
                .asked
                .iter()
                .filter(|old| old.what.kind() == new.what.kind());
            if new.what.kind() == Kind::Main && alike.next().is_some() {
                return Err(TWO_MAIN);
            }
            if alike.any(|old| old.monitor == new.monitor) {
                return Err(TWICE);
            }
            Ok(new)
        });
        match taken {
            Ok(new) => self.asked.push(new),
            Err(why) => {
                self.wrong = Some(No {
                    code: Code::Setting,
                    line: Some(self.lines),
                    text: why.to_string(),
                });
            }
        }
    }

    pub fn applied(self) -> Result<Tried, No> {
        match self.wrong {
            Some(no) => Err(no),
            None => Ok(Tried::Change {
                saw: self.saw,
                asked: self.asked,
            }),
        }
    }
}

use std::fmt::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::line::{About, Line, OfTheLock, Said};

pub const STARTER_GONE: &str = "Bach can start no program any more, because its starter is gone";

const UNASKED: &str = "config.kdl has no `lock` line, and Bach locks all the same, because the password of this account could open its lock when Bach last found that out; `lock none` there switches that off";

pub const NO_LOCK_BY_ITSELF: &str = "Bach does not lock by itself";

pub const OWN_LOCK: &str = "Bach's own lock";

pub const OWN_GUARD: &str = "Bach's password guard";

pub const BARED: &str = "the machine went to sleep before its screens were dark or showed the lock, so they may have shown the open session for a moment when it woke up";

const NO_APP_HOLDS: &str = "no app can hold it off";

const UNHELD: &str = "Bach cannot make a sleep wait until the session is locked, because logind does not answer or refuses; so it may lock only after the wake-up";

const OPEN_ELSEWHERE: &str =
    "when Bach last looked, these logins of yours did not say that they are locked";

pub(crate) const NO_LOCK_PROGRAM: &str = "the settings named no lock program";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum NoLock {
    NotDecided,
    Because(String),
}

impl NoLock {
    pub fn why(&self) -> &str {
        match self {
            NoLock::NotDecided => {
                "it is still finding out whether your password could open its lock"
            }
            NoLock::Because(why) => why,
        }
    }

    pub fn says(&self) -> String {
        format!("{NO_LOCK_BY_ITSELF}: {}", self.why())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockedBy {
    Bach,
    Program,
    Left,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    #[default]
    Ready,
    Waiting {
        in_ms: u64,
    },
    AfterTheSleep,
    Starting,
    Held,
    GaveUp,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum WayBack {
    #[default]
    Take,
    Own,
    Another,
    NoStarter,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum LockProgram {
    Own,
    StandsInFor(String),
    Named(String),
}

impl LockProgram {
    fn called(&self) -> String {
        match self {
            LockProgram::Own | LockProgram::StandsInFor(_) => OWN_LOCK.to_string(),
            LockProgram::Named(program) => format!("`{program}`"),
        }
    }

    fn named(&self) -> String {
        match self {
            LockProgram::Own => OWN_LOCK.to_string(),
            LockProgram::StandsInFor(program) | LockProgram::Named(program) => {
                format!("`{program}`")
            }
        }
    }

    fn whose(&self) -> String {
        match self {
            LockProgram::Own | LockProgram::StandsInFor(_) => "its own lock".to_string(),
            LockProgram::Named(program) => format!("its lock program `{program}`"),
        }
    }

    fn instead(&self) -> String {
        match self {
            LockProgram::StandsInFor(program) => format!(" and stands in for `{program}`"),
            LockProgram::Own | LockProgram::Named(_) => String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
pub struct LockStatus {
    pub state: LockState,
    pub program: Option<LockProgram>,
    pub by_hand: bool,
    pub process: Option<u32>,
    pub left: usize,
    pub key: Option<String>,
    pub after: Option<Duration>,
    pub no_app_holds: bool,
    pub no_key: Option<String>,
    pub back: WayBack,
    pub misfits: Vec<(LockProgram, String)>,
    pub guard: Option<Prepared>,
    pub next: Option<LockProgram>,
    pub prepared: Option<Prepared>,
    pub stands_in: Option<Prepared>,
    pub unasked: bool,
    pub bared: bool,
    pub unheld: bool,
    pub elsewhere: Vec<Login>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub session: String,
    pub console: Option<u32>,
}

impl Login {
    fn shown(&self) -> String {
        let plain = self.session.chars().all(|c| c.is_ascii_alphanumeric());
        match self.console {
            Some(console) => format!("console {console}"),
            None if plain => format!("session {}", self.session),
            None => "a session".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Prepared {
    Fits(Vec<String>),
    Misfits(String),
}

impl Prepared {
    pub fn misfit(&self) -> Option<&String> {
        match self {
            Prepared::Misfits(how) => Some(how),
            Prepared::Fits(_) => None,
        }
    }

    pub fn is_well(&self) -> bool {
        matches!(self, Prepared::Fits(troubles) if troubles.is_empty())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum OnLogin {
    Shown,
    Lacks(String),
    Stays(String),
}

impl OnLogin {
    pub fn line(&self) -> Line {
        let (part, says) = match self {
            OnLogin::Shown => (
                OfTheLock::Rest,
                "the login screen can show its picture".to_string(),
            ),
            OnLogin::Lacks(why) => (
                OfTheLock::TheLoginLacks,
                format!("the login screen does not get its picture: {why}"),
            ),
            OnLogin::Stays(why) => (
                OfTheLock::TheLoginLacks,
                format!("the login screen may still have an earlier picture: {why}"),
            ),
        };
        of_the_lock(part, Said::well(says))
    }

    pub fn line_on_monitors(&self) -> Option<Line> {
        let says = match self {
            OnLogin::Shown => return None,
            OnLogin::Lacks(why) => {
                format!("the login screen does not get the places of the monitors: {why}")
            }
            OnLogin::Stays(why) => {
                format!("the login screen may still have earlier places of the monitors: {why}")
            }
        };
        Some(of_the_lock(OfTheLock::TheLoginLacks, Said::well(says)))
    }
}

pub(crate) fn of_the_lock(part: OfTheLock, said: Said) -> Line {
    said.line(About::Lock(part), "lock: ")
}

impl LockStatus {
    pub fn line(&self) -> String {
        let lines: Vec<String> = self.lines().iter().map(Line::shown).collect();
        lines.join("\n")
    }

    pub(crate) fn lines(&self) -> Vec<Line> {
        let well = |part, says: &str| of_the_lock(part, Said::well(says));
        let mut lines = vec![of_the_lock(OfTheLock::Stands, self.stands())];
        lines.extend(self.guard_says());
        lines.extend(self.they_say());
        lines.extend(self.could_not_stand_in());
        let comes = self.state == LockState::Ready && self.after.is_some();
        if self.no_app_holds && comes {
            lines.push(well(OfTheLock::NoAppHolds, NO_APP_HOLDS));
        }
        if self.unasked && self.state == LockState::Ready {
            lines.push(well(OfTheLock::Rest, UNASKED));
        }
        if self.bared {
            lines.push(well(OfTheLock::Rest, BARED));
        }
        if self.unheld {
            lines.push(of_the_lock(OfTheLock::Rest, Said::degraded("", UNHELD)));
        }
        if !self.elsewhere.is_empty() {
            let open: Vec<String> = self.elsewhere.iter().map(Login::shown).collect();
            let says = format!("{OPEN_ELSEWHERE}: {}", open.join(", "));
            lines.push(well(OfTheLock::OpenElsewhere, &says));
        }
        lines
    }

    pub fn is_locked(&self) -> bool {
        self.state != LockState::Ready
    }

    fn stands(&self) -> Said {
        let program = self.program.as_ref();
        let whose = program.map_or_else(|| NO_LOCK_PROGRAM.to_string(), LockProgram::whose);
        let instead = program.map(LockProgram::instead).unwrap_or_default();
        let left = match self.left {
            _ if self.back == WayBack::NoStarter => STARTER_GONE.to_string(),
            0 => "no restart is left".to_string(),
            1 => "1 restart is left".to_string(),
            more => format!("{more} restarts are left"),
        };
        let back = match self.back {
            WayBack::Take => {
                "`bachctl lock take` starts it again, and `bachctl lock take PROGRAM` another one"
            }
            WayBack::Own => {
                "`bachctl lock take` starts Bach's own lock, and `bachctl lock take PROGRAM` another one"
            }
            WayBack::Another | WayBack::NoStarter => {
                "`bachctl lock take PROGRAM` brings one in, for example `bachctl lock take swaylock`"
            }
        };
        let follows = match &self.program {
            _ if self.back == WayBack::NoStarter => format!("none follows it, because {left}"),
            Some(_) if self.left == 0 => format!("none follows it, because {left}"),
            Some(program) => format!("{} follows it, {left}", program.called()),
            None => format!("none follows it, because {NO_LOCK_PROGRAM}"),
        };
        let left_alone = self.after.map(|after| match after.as_secs() / 60 {
            1 => "a minute without use".to_string(),
            minutes => format!("{minutes} minutes without use"),
        });
        let mut ways: Vec<String> = left_alone.into_iter().chain(self.key.clone()).collect();
        ways.push("`bachctl lock`".to_string());
        let last = ways.pop().unwrap_or_default();
        let by = match ways.is_empty() {
            true => last,
            false => format!("{} or {last}", ways.join(", ")),
        };
        let lacks = match &self.no_key {
            Some(why) => format!("; {why}"),
            None => String::new(),
        };
        let locked = match self.state {
            LockState::Ready if self.back == WayBack::NoStarter => {
                return Said::degraded(
                    "",
                    format!("open; {by} locks it, but {left}: then {back}{lacks}"),
                );
            }
            LockState::Ready => return self.ready(&by, &lacks),
            LockState::Waiting { in_ms } => {
                let starts = match program {
                    Some(LockProgram::StandsInFor(_)) => "starts",
                    _ => "is started again",
                };
                let seconds = in_ms.div_ceil(1_000);
                format!("locked by Bach; {whose} {starts} in {seconds} s{instead}, {left}")
            }
            LockState::AfterTheSleep if self.by_hand => {
                format!(
                    "locked by Bach; the lock program of `bachctl lock take` gets the lock when the machine wakes up, and {follows}"
                )
            }
            LockState::AfterTheSleep => {
                format!("locked by Bach; {whose} starts when the machine wakes up{instead}, {left}")
            }
            LockState::Starting if self.by_hand => {
                format!(
                    "locked by Bach; the lock program of `bachctl lock take` starts, and {follows}"
                )
            }
            LockState::Held if self.by_hand => {
                format!("locked by the lock program of `bachctl lock take`; {follows}")
            }
            LockState::GaveUp if self.program.is_none() => {
                format!("locked by Bach, and {NO_LOCK_PROGRAM}: {back}")
            }
            LockState::Starting => {
                format!("locked by Bach; {whose} starts{instead}, {left}")
            }
            LockState::Held => match program {
                Some(LockProgram::Own) => format!("locked by {OWN_LOCK}, {left}"),
                Some(LockProgram::StandsInFor(program)) => {
                    format!("locked by {OWN_LOCK}, which stands in for `{program}`, {left}")
                }
                _ => format!("locked by {whose}, {left}"),
            },
            LockState::GaveUp => {
                format!("locked by Bach; {whose} failed and {left}: {back}")
            }
        };
        let instead = !self.by_hand && matches!(program, Some(LockProgram::StandsInFor(_)));
        let failed = !self.misfits.is_empty();
        let nobody = self.state == LockState::GaveUp || self.back == WayBack::NoStarter;
        let mut line = locked;
        if let Some(process) = self.process {
            let _ = write!(line, ", process {process}");
        }
        for (program, how) in &self.misfits {
            let _ = write!(line, "; {} did not fit: it {how}", program.called());
        }
        if let Some(next) = &self.next {
            let _ = write!(line, "; the next lock starts {}", next.called());
        }
        if let Some(key) = &self.key {
            let _ = write!(line, "; its key is {key}");
        }
        line.push_str(&lacks);
        match instead || failed || nobody {
            true => Said::degraded("", line),
            false => Said::well(line),
        }
    }

    fn ready(&self, by: &str, lacks: &str) -> Said {
        let Some(program) = &self.program else {
            return Said::well(format!("open{lacks}"));
        };
        let with = program.called();
        let trouble = match (program, &self.prepared) {
            (LockProgram::StandsInFor(named), Some(Prepared::Misfits(how))) => {
                format!("it with {with}, because its lock program `{named}` would fail: it {how}")
            }
            (LockProgram::StandsInFor(named), _) => {
                format!("it with {with}, which stands in for `{named}`")
            }
            (_, Some(Prepared::Misfits(how))) => {
                format!("it, but {} would fail, because it {how}", program.whose())
            }
            (_, _) => return Said::well(format!("open; {by} locks it with {with}{lacks}")),
        };
        Said::degraded("", format!("open; {by} locks {trouble}{lacks}"))
    }

    fn guard_says(&self) -> Vec<Line> {
        let how = self.guard.as_ref().and_then(Prepared::misfit);
        let fails = how.map(|how| format!("{OWN_GUARD} {how}"));
        let says = fails.into_iter().chain(says(OWN_GUARD, &self.guard));
        says.map(|said| of_the_lock(OfTheLock::Guard, Said::degraded("", said)))
            .collect()
    }

    fn they_say(&self) -> Vec<Line> {
        let program = self.program.as_ref();
        let Some(program) = program.filter(|_| self.state == LockState::Ready) else {
            return Vec::new();
        };
        let mut said = says(&program.named(), &self.prepared);
        said.extend(says(OWN_LOCK, &self.stands_in));
        let said = said.into_iter().map(Said::well);
        said.map(|said| of_the_lock(OfTheLock::ProgramSays, said))
            .collect()
    }

    fn could_not_stand_in(&self) -> Option<Line> {
        let Some(Prepared::Misfits(how)) = &self.stands_in else {
            return None;
        };
        let program = self.program.as_ref();
        let whom =
            program.map_or_else(|| "the one of the settings".to_string(), LockProgram::named);
        let says = format!("{OWN_LOCK} could not stand in for {whom}, because it {how}");
        Some(of_the_lock(OfTheLock::CouldNotStandIn, Said::well(says)))
    }
}

fn says(who: &str, found: &Option<Prepared>) -> Vec<String> {
    let troubles = match found {
        Some(Prepared::Fits(troubles)) => troubles.as_slice(),
        _ => &[],
    };
    let said = troubles.iter();
    said.map(|trouble| format!("{who} says: {trouble}"))
        .collect()
}

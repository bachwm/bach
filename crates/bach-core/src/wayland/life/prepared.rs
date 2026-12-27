use std::collections::VecDeque;
use std::os::fd::{AsFd, OwnedFd};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bach_config::LockContract;

use super::guarded::{self, LOCKS, NAMES_WITHIN};
use super::lines::{Line, Lines, MESSAGES_A_SECOND, Pace, Said, shown_up_to};
use super::lock::{
    ENDED_WITHIN, checks_by_itself, command_of, could_not_start, ours_may_come, ours_may_follow,
};
use super::looks::{Begins, Job, Kind, Leaf, Looks, on_a_thread};
use super::unasked::Password;
use super::{Life, Programs, Server, troubled};
use crate::control::{OWN_GUARD, OWN_LOCK, OnLogin, Prepared};
use crate::starter::{Helper, Trouble};

const PREPARE: &str = "prepare";
const READY: &str = "ready";
const TROUBLE: &str = "trouble ";
const UNABLE: &str = "unable ";
const PASSWORD: &str = "password";
const NO_PASSWORD: &str = "no-password ";
const PASSWORD_UNKNOWN: &str = "password-unknown ";
const READY_WITHIN: Duration = Duration::from_secs(10);
const ASKS_AGAIN_AFTER: Duration = Duration::from_millis(250);
const CHECKS_BY_ITSELF: &str = "the lock program checks the password by itself, so Bach cannot ask it beforehand, and wrong passwords and fingers are its own business";
const OURS_MAY_FOLLOW: &str =
    "if it keeps failing, the settings let Bach's own lock take its place";
const NONE_MAY_FOLLOW: &str = "if it keeps failing, the settings let no other lock take its place";
const NOBODY_GIVES_ONE: &str = "Bach can start no lock program any more";
const TROUBLES_MOST: usize = 8;
const TROUBLE_LETTERS_MOST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Guard,
    Theirs,
    Ours,
}

#[derive(Default)]
pub(super) struct Preparation {
    pub(super) wanted: bool,
    left: VecDeque<Asked>,
    running: Option<Preparing>,
    pub(super) guard: Option<Prepared>,
    pub(super) ours: Option<Prepared>,
    retires: Option<(u64, Instant)>,
    again: Option<Instant>,
}

impl Preparation {
    pub(super) fn goes_on(&self) -> bool {
        self.wanted || !self.left.is_empty()
    }

    pub(super) fn asks(&self) -> bool {
        self.goes_on() || self.running.is_some()
    }

    pub(super) fn ours_works(&mut self) {
        self.ours.take_if(|found| found.misfit().is_some());
    }

    pub(super) fn guard_works(&mut self) {
        self.guard.take_if(|found| found.misfit().is_some());
    }

    pub(super) fn stops(&mut self) {
        self.wanted = false;
        self.left.clear();
        self.running = None;
        self.retires = None;
        self.again = None;
    }

    pub(super) fn answers_by(&self) -> Option<Instant> {
        self.running.as_ref().and_then(Preparing::due)
    }

    pub(super) fn waits_until(&self) -> Option<Instant> {
        self.retires.map(|(_, until)| until).max(self.again)
    }

    fn is_free(&mut self, now: Instant) -> bool {
        self.retires.take_if(|(_, until)| *until <= now);
        self.again.take_if(|at| *at <= now);
        self.retires.is_none() && self.again.is_none() && self.running.is_none()
    }

    pub(super) fn has_ended(&mut self, id: u64) -> bool {
        if let Some(running) = self.running.as_mut().filter(|running| running.id == id) {
            running.ended = true;
        }
        self.retires
            .take_if(|(retires, _)| *retires == id)
            .is_some()
    }
}

struct Preparing {
    id: u64,
    asked: Asked,
    ended: bool,
    line: Line,
    since: Option<Instant>,
    speaks: bool,
    pace: Pace,
    troubles: Vec<String>,
    password: Option<Password>,
}

impl Preparing {
    fn line(lines: &Lines) -> Result<(Line, OwnedFd), String> {
        let (mut line, theirs) = Line::pair()?;
        line.takes_handles();
        lines.listens(&line)?;
        Ok((line, theirs))
    }

    fn new(id: u64, asked: Asked, line: Line, now: Instant) -> Preparing {
        Preparing {
            id,
            asked,
            ended: false,
            line,
            since: None,
            speaks: asked == Asked::Guard,
            pace: Pace::new(now),
            troubles: Vec::new(),
            password: None,
        }
    }

    fn due(&self) -> Option<Instant> {
        let within = if self.speaks {
            READY_WITHIN
        } else {
            NAMES_WITHIN
        };
        self.since.map(|since| since + within)
    }

    fn hears(&mut self, now: Instant) -> Option<Prepared> {
        loop {
            let text = match self.line.hears() {
                Said::Nothing => return self.late(now),
                Said::Text(text) => text,
                Said::Unread => return misfits(guarded::UNREAD),
                Said::Closed => return misfits("closed its line to Bach before it was ready"),
            };
            if !self.pace.keeps(now) {
                return misfits(&format!(
                    "sent more than {MESSAGES_A_SECOND} messages in a second"
                ));
            }
            if !self.speaks {
                if let Err(why) = guarded::names(&LOCKS, &self.line, &text) {
                    return misfits(&why);
                }
                self.speaks = true;
                if !self.line.says(PREPARE, &[]) {
                    return misfits("does not read its line to Bach");
                }
                continue;
            }
            if text == READY {
                return Some(Prepared::Fits(std::mem::take(&mut self.troubles)));
            }
            let says = |word| {
                let said = text.strip_prefix(word)?;
                Some(shown_up_to(said, TROUBLE_LETTERS_MOST)).filter(|said| !said.is_empty())
            };
            if self.asked == Asked::Guard
                && let Some(why) = says(UNABLE)
            {
                return misfits(&format!("cannot check a password: {why}"));
            }
            if self.asked == Asked::Guard
                && let Some(password) = match text.as_str() {
                    PASSWORD => Some(Password::Set),
                    _ => says(NO_PASSWORD)
                        .map(Password::Missing)
                        .or_else(|| says(PASSWORD_UNKNOWN).map(Password::Unknown)),
                }
            {
                self.password = Some(password);
                continue;
            }
            let Some(trouble) = says(TROUBLE) else {
                return misfits(guarded::UNKNOWN_WORD);
            };
            if self.troubles.len() < TROUBLES_MOST {
                self.troubles.push(trouble);
            }
        }
    }

    fn late(&self, now: Instant) -> Option<Prepared> {
        if self.due().is_none_or(|due| now < due) {
            return None;
        }
        if self.speaks {
            misfits("was not ready within 10 s")
        } else {
            misfits(&guarded::says_nothing(&LOCKS))
        }
    }
}

fn called(asked: Asked) -> &'static str {
    match asked {
        Asked::Guard => OWN_GUARD,
        Asked::Theirs => "the lock program",
        Asked::Ours => OWN_LOCK,
    }
}

fn called_by_bach(asked: Asked) -> &'static str {
    match asked {
        Asked::Guard => "its password guard",
        Asked::Theirs => "the lock program",
        Asked::Ours => "its own lock",
    }
}

fn misfits(how: &str) -> Option<Prepared> {
    Some(Prepared::Misfits(how.to_string()))
}

impl<P: Programs> Life<P> {
    pub fn shares_looks(&mut self, at: PathBuf) {
        self.shares_looks_with(at, on_a_thread(), on_a_thread());
    }

    pub(in crate::wayland) fn shares_looks_with(
        &mut self,
        at: PathBuf,
        for_pictures: Begins,
        for_monitors: Begins,
    ) {
        let user = rustix::process::geteuid().as_raw();
        let leaf = |kind| Leaf {
            at: at.clone(),
            user,
            kind,
        };
        self.looks = Some(Looks::new(leaf(Kind::Picture), for_pictures));
        self.monitors = Some(Looks::new(leaf(Kind::Monitors), for_monitors));
    }

    pub fn monitors_stand(&mut self, monitors: String) {
        self.monitors_told = Some(monitors);
        if self.shows_on_login() {
            self.monitors_go();
        }
    }

    pub(super) fn monitors_go_unless_there(&mut self) {
        if !self.shows_on_login() || self.monitors_on_login() != Some(OnLogin::Shown) {
            self.monitors_go();
        }
    }

    fn monitors_go(&mut self) {
        let job = match (self.shows_on_login(), &self.monitors_told) {
            (true, None) => return,
            (true, Some(told)) => Job::Writes(told.clone().into_bytes()),
            (false, _) => Job::TakesBack(None),
        };
        let monitors = self.monitors.as_mut();
        let done = monitors.map(|monitors| monitors.does(job, &self.lock.lines));
        self.looks_did("the places of the monitors for the login screen", done);
    }

    fn shows_on_login(&self) -> bool {
        self.lock.named().is_some_and(|named| named.show_on_login)
    }

    pub(super) fn looks_go_unless_wanted(&mut self, changed: bool) {
        let left = self
            .looks
            .as_ref()
            .is_some_and(|looks| looks.is_busy() || looks.found() == Some(OnLogin::Shown));
        let why = match (self.shows_on_login(), &self.programs) {
            (true, Some(_)) => return,
            (true, None) => Some(NOBODY_GIVES_ONE.to_string()),
            (false, _) if left && !changed && self.who_gives_looks().is_some() => return,
            (false, _) => None,
        };
        self.looks_do(Job::TakesBack(why));
    }

    fn looks_do(&mut self, job: Job) {
        let looks = self.looks.as_mut();
        let done = looks.map(|looks| looks.does(job, &self.lock.lines));
        self.looks_did("the picture for the login screen", done);
    }

    fn looks_did(&mut self, what: &str, done: Option<Result<(), String>>) {
        if let Some(Err(why)) = done {
            self.lock_says(&format!(
                "{what} can be neither written nor removed: cannot start a thread: {why}"
            ));
        }
    }

    pub fn picture_on_login(&self) -> Option<OnLogin> {
        let found = self.looks.as_ref().and_then(Looks::found);
        found.filter(|found| self.shows_on_login() || matches!(found, OnLogin::Stays(_)))
    }

    pub fn monitors_on_login(&self) -> Option<OnLogin> {
        self.monitors.as_ref().and_then(Looks::found)
    }

    pub(super) fn looks_are_busy(&self) -> bool {
        let both = [&self.looks, &self.monitors];
        both.into_iter().flatten().any(Looks::is_busy)
    }

    pub(super) fn looks_failed(&self) -> bool {
        let is_busy = self.looks.as_ref().is_some_and(Looks::is_busy);
        let found = self.picture_on_login();
        !is_busy && found.is_some_and(|found| found != OnLogin::Shown)
    }

    pub(super) fn looks_end(&mut self) {
        if let Some(stays @ OnLogin::Stays(_)) = self.looks.take().and_then(Looks::ends) {
            self.lock_says_named(
                format!("Bach ends, and {}", stays.line().says()),
                "Bach ends, and the login screen may still have an earlier picture".to_string(),
            );
        }
        if let Some(stays @ OnLogin::Stays(_)) = self.monitors.take().and_then(Looks::ends) {
            let says = stays.line_on_monitors().map(|line| line.says());
            self.lock_says_named(
                format!("Bach ends, and {}", says.unwrap_or_default()),
                "Bach ends, and earlier places of the monitors may stay for the login".to_string(),
            );
        }
    }

    fn looks_get(&mut self, asked: Asked, found: &Prepared, picture: Option<OwnedFd>) {
        if self.who_gives_looks() != Some(asked) {
            return;
        }
        let who = called(asked);
        self.looks_do(match (found, picture) {
            (Prepared::Misfits(how), _) => Job::TakesBack(Some(format!("{who} {how}"))),
            (Prepared::Fits(_), None) => Job::TakesBack(Some(format!("{who} gave none"))),
            (Prepared::Fits(_), Some(picture)) if self.shows_on_login() => Job::Shares(picture),
            (Prepared::Fits(_), Some(picture)) => Job::SharesColours(picture),
        });
    }

    fn who_gives_looks(&self) -> Option<Asked> {
        let mut asked = self.who_is_asked_beforehand().into_iter();
        asked.find(|asked| *asked != Asked::Guard)
    }

    pub(super) fn lock_prepares(&mut self, server: &mut Server, now: Instant) {
        if !self.lock.lies_quiet() {
            return;
        }
        if std::mem::take(&mut self.lock.preparation.wanted) {
            self.lock_prepares_no_more(now);
            self.lock.preparation.left = self.who_is_asked_beforehand();
            self.lock.unasked.looks_anew();
        }
        while self.lock.preparation.is_free(now)
            && let Some(asked) = self.lock.preparation.left.pop_front()
        {
            if let Err(why) = self.lock_asks_beforehand(asked, now) {
                self.lock_found(asked, Err(why), server, now);
            }
        }
        self.lock_decides(server, now);
    }

    fn who_is_asked_beforehand(&self) -> VecDeque<Asked> {
        let named = self.lock.asked_about();
        let Some(named) = &named.filter(|_| self.programs.is_some()) else {
            return VecDeque::new();
        };
        let guarded = named.contract == LockContract::Guarded;
        let asked = [
            (ours_may_come(named), Asked::Guard),
            (named.program.is_some() && guarded, Asked::Theirs),
            (ours_may_come(named), Asked::Ours),
        ];
        let asked = asked.into_iter().filter(|(may, _)| *may);
        asked.map(|(_, asked)| asked).collect()
    }

    pub(super) fn who_was_asked(&self) -> String {
        let asked = self.who_is_asked_beforehand();
        let names: Vec<&str> = asked.into_iter().map(called_by_bach).collect();
        let who = match names.split_last() {
            None => "nobody".to_string(),
            Some((last, [])) => last.to_string(),
            Some((last, before)) => format!("{} and {last}", before.join(", ")),
        };
        let told = format!("Bach asked {who} whether the next lock would work");
        match &self.lock.asked_about() {
            Some(named) if checks_by_itself(named) => {
                let then = match ours_may_follow(named) {
                    true => OURS_MAY_FOLLOW,
                    false => NONE_MAY_FOLLOW,
                };
                format!("{told}; {CHECKS_BY_ITSELF}; {then}")
            }
            _ => told,
        }
    }

    fn lock_asks_beforehand(&mut self, asked: Asked, now: Instant) -> Result<(), String> {
        let named = self.lock.named();
        let named = named.and_then(|named| named.program.as_ref());
        let named = named.filter(|_| asked == Asked::Theirs);
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (line, theirs) = Preparing::line(&self.lock.lines)?;
        let started = match asked {
            Asked::Guard => programs.start_helper(Helper::Look, theirs.as_fd()),
            Asked::Theirs | Asked::Ours => {
                guarded::starts(&LOCKS, programs, named, self.control.as_deref(), &theirs)
            }
        };
        let id = match started {
            Ok(id) => id,
            Err(Trouble::Busy) => {
                self.lock.preparation.left.push_front(asked);
                self.lock.preparation.again = Some(now + ASKS_AGAIN_AFTER);
                return Ok(());
            }
            Err(trouble) => return Err(troubled(&trouble)),
        };
        let who = called(asked);
        let shown = named.map_or_else(
            || who.to_string(),
            |named| format!("{who} `{}`", named.shown()),
        );
        self.lock.preparation.running = Some(Preparing::new(id, asked, line, now));
        let whether = match asked {
            Asked::Guard => "whether it can check a password",
            Asked::Theirs | Asked::Ours => "to prepare for the next lock",
        };
        self.lock_says_named(
            format!("asking {shown} {whether}"),
            format!("asking {who} {whether}"),
        );
        Ok(())
    }

    pub(super) fn lock_prepares_no_more(&mut self, now: Instant) {
        self.lock.preparation.left.clear();
        self.lock_asks_no_more(now);
    }

    fn lock_asks_no_more(&mut self, now: Instant) {
        let Some(running) = self.lock.preparation.running.take() else {
            return;
        };
        if !running.ended && self.programs.is_some() {
            self.lock.preparation.retires = Some((running.id, now + ENDED_WITHIN));
        }
        self.end_program(running.id, now);
    }

    pub(super) fn lock_hears_who_prepares(&mut self, server: &mut Server, now: Instant) {
        for looks in [&mut self.looks, &mut self.monitors].into_iter().flatten() {
            looks.hears();
        }
        let Some(running) = self.lock.preparation.running.as_mut() else {
            return;
        };
        if let Some(found) = running.hears(now) {
            let asked = running.asked;
            let picture = running.line.handed();
            if asked == Asked::Guard {
                self.lock.unasked.password = running.password.take();
            }
            self.lock_asks_no_more(now);
            self.lock_found(asked, Ok((found, picture)), server, now);
            self.lock_prepares(server, now);
        }
    }

    pub(super) fn lock_preparing_runs(&mut self, id: u64, now: Instant) -> bool {
        let running = self.lock.preparation.running.as_mut();
        let Some(running) = running.filter(|running| running.id == id) else {
            return false;
        };
        running.line.runs();
        running.since = Some(now);
        true
    }

    pub(super) fn lock_preparing_failed(
        &mut self,
        id: u64,
        why: &str,
        server: &mut Server,
        now: Instant,
    ) -> bool {
        let running = self
            .lock
            .preparation
            .running
            .take_if(|running| running.id == id);
        let Some(Preparing { asked, .. }) = running else {
            return false;
        };
        self.lock_found(asked, Err(why.to_string()), server, now);
        self.lock_prepares(server, now);
        true
    }

    fn lock_found(
        &mut self,
        asked: Asked,
        said: Result<(Prepared, Option<OwnedFd>), String>,
        server: &mut Server,
        now: Instant,
    ) {
        let who = called(asked);
        let ran = said.is_ok();
        let fails = |why: String| (Prepared::Misfits(could_not_start(&why)), None);
        let (found, picture) = said.unwrap_or_else(fails);
        self.looks_get(asked, &found, picture);
        let fits = match &found {
            Prepared::Misfits(how) => {
                let noted = format!("{who} would fail at the next lock");
                let shown = match asked {
                    Asked::Guard => format!("{who} {how}"),
                    Asked::Theirs | Asked::Ours => format!("{noted}: it {how}"),
                };
                self.lock_says_named(shown, noted);
                false
            }
            Prepared::Fits(troubles) => {
                for trouble in troubles {
                    self.lock_says_named(
                        format!("{who} says while it prepares: {trouble}"),
                        format!("{who} told a trouble while it prepared"),
                    );
                }
                self.lock_says(&match asked {
                    Asked::Guard => format!("{who} can check a password"),
                    Asked::Theirs | Asked::Ours => format!("{who} is ready for the next lock"),
                });
                true
            }
        };
        let acts = match (asked, self.lock.named().and_then(command_of)) {
            (Asked::Guard, _) => self.lock.guard_was_looked_at(ran, found),
            (Asked::Theirs, Some(program)) => {
                self.lock.finds(&program, &found);
                self.lock.locker.looked_at(&program, fits)
            }
            (Asked::Theirs, None) => Vec::new(),
            (Asked::Ours, _) => {
                self.lock.preparation.ours = Some(found);
                self.lock.locker.own_is_there(fits)
            }
        };
        self.lock_acts(acts, server, now);
    }
}

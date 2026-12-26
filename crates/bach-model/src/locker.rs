use crate::contract::Time;
use crate::keeper::Run;

pub const ASKS_WITHIN_MS: u64 = 10_000;
pub const KEYS_UP_WITHIN_MS: u64 = 2_000;
pub const LEAVES_WITHIN_MS: u64 = 2_000;
pub const PAUSES_MS: [u64; 5] = [0, 1_000, 2_000, 4_000, 8_000];
pub const RESTARTS: usize = 5;
pub const RESTARTS_MOST: usize = 100;
const FAILS_BEFORE_ANOTHER: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contract {
    Guarded,
    Plain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub command: Vec<String>,
    pub contract: Contract,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub program: Option<Program>,
    pub fallback: bool,
    pub restarts: usize,
}

impl Rules {
    pub fn contract(&self) -> Option<Contract> {
        self.program.as_ref().map(|program| program.contract)
    }

    fn allow_ours(&self) -> bool {
        self.contract() != Some(Contract::Plain) || self.fallback
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Named(Contract),
    Own,
    ByHand(Contract),
}

impl Who {
    pub fn contract(self) -> Contract {
        match self {
            Who::Named(contract) | Who::ByHand(contract) => contract,
            Who::Own => Contract::Guarded,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Gone,
    Misfit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    NotStarted,
    CannotCheck,
    Checks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    StartGuard(Run),
    Start(Run, Who),
    End(Run),
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    First,
    Taken,
    AfterSleep,
    Again,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Open,
    Others,
    Waiting { at: Time, who: Who, start: Start },
    Starting { run: Run, who: Who, since: Time },
    Held { run: Run, who: Who },
    GaveUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yes {
    Program(Run),
    Guard { run: Run, lock: u64, sleep: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTaken {
    Open,
    NobodyToStart,
    NoStarter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Restarts,
    Guard,
    StandIn,
    Choice,
    Opening,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opening {
    yes: Yes,
    until: Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Named {
    rules: Rules,
    fits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locker {
    configured: Option<Named>,
    kept: Option<Named>,
    standing: Standing,
    guard: Option<Run>,
    leaving: Option<(Run, Time)>,
    opening: Option<Opening>,
    own: bool,
    guard_starts: bool,
    guard_checks: bool,
    starts: bool,
    asleep: bool,
    away: bool,
    heard: bool,
    gone: bool,
    used: usize,
    failures: usize,
    locks: u64,
    sleeps: u64,
    last: Run,
}

impl Locker {
    pub fn new(rules: Option<Rules>, own: bool) -> Locker {
        let mut locker = Locker {
            configured: None,
            kept: None,
            standing: Standing::Open,
            guard: None,
            leaving: None,
            opening: None,
            own,
            guard_starts: true,
            guard_checks: true,
            starts: true,
            asleep: false,
            away: false,
            heard: false,
            gone: false,
            used: 0,
            failures: 0,
            locks: 0,
            sleeps: 0,
            last: Run(0),
        };
        locker.configured(rules);
        locker
    }

    pub fn standing(&self) -> Standing {
        self.standing
    }

    pub fn starts_after_the_sleep(&self) -> Option<Who> {
        match self.standing {
            Standing::Waiting { who, start, .. } if self.held_back(who, start) => Some(who),
            _ => None,
        }
    }

    pub fn is_locked(&self) -> bool {
        self.standing != Standing::Open
    }

    pub fn can_lock(&self) -> bool {
        self.configured.is_some()
    }

    pub fn own_works(&self) -> bool {
        self.own && self.guard_works()
    }

    pub fn guard_works(&self) -> bool {
        self.guard_starts && self.guard_checks
    }

    pub fn named_fits(&self) -> bool {
        let named = match self.standing {
            Standing::Open => &self.configured,
            _ => &self.kept,
        };
        named.as_ref().is_none_or(|named| named.fits)
    }

    pub fn next_lock(&self) -> Option<Who> {
        self.configured.as_ref()?;
        let mut next = self.clone();
        next.starts_afresh();
        next.choice(Start::First)
    }

    pub fn follows(&self) -> Option<Who> {
        let (_, who) = self.alive()?;
        let mut after = self.clone();
        after.blame(who, Failure::Gone);
        let next = after.choice(Start::Again);
        next.filter(|who| self.can_start(*who))
    }

    pub fn guard(&self) -> Option<Run> {
        self.guard
    }

    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    pub fn left(&self) -> usize {
        self.restarts().saturating_sub(self.used)
    }

    pub fn lock_number(&self) -> u64 {
        self.locks
    }

    pub fn sleep_number(&self) -> u64 {
        self.sleeps
    }

    pub fn configured(&mut self, rules: Option<Rules>) {
        self.configured = rules.map(|rules| {
            let known = [&self.configured, &self.kept].into_iter().flatten();
            let mut same = known.filter(|known| known.rules.program == rules.program);
            let fits = same.all(|known| known.fits);
            Named { rules, fits }
        });
    }

    pub fn looked_at(&mut self, program: &Program, fits: bool) -> Vec<Act> {
        self.note(program, fits);
        self.reconsider()
    }

    pub fn own_is_there(&mut self, there: bool) -> Vec<Act> {
        self.own = there;
        self.reconsider()
    }

    pub fn guard_looked_at(&mut self, look: Look) -> Vec<Act> {
        self.guard_starts = look != Look::NotStarted;
        if self.guard_starts {
            self.guard_checks = look == Look::Checks;
        }
        self.reconsider()
    }

    pub fn starter_gone(&mut self) -> Vec<Act> {
        self.starts = false;
        match self.standing {
            Standing::Waiting { who, .. } if !self.can_start(who) => self.give_up(),
            _ => Vec::new(),
        }
    }

    pub fn away(&mut self, away: bool) {
        self.away = away;
    }

    pub fn lock(&mut self, now: Time) -> Vec<Act> {
        if self.is_locked() || self.configured.is_none() {
            return Vec::new();
        }
        self.locks = self.locks.wrapping_add(1);
        self.begin(None, Start::First, now)
    }

    pub fn others_locked(&mut self) -> Vec<Act> {
        if self.is_locked() {
            return Vec::new();
        }
        self.standing = Standing::Others;
        self.end_leaving()
    }

    pub fn others_opened(&mut self) {
        if self.standing == Standing::Others {
            self.standing = Standing::Open;
        }
    }

    pub fn launched(&mut self, run: Run, now: Time) {
        if let Standing::Starting {
            run: starting,
            since,
            ..
        } = &mut self.standing
            && *starting == run
        {
            *since = now;
        }
    }

    pub fn asks(&mut self, run: Run, now: Time) -> bool {
        match self.standing {
            Standing::Starting {
                run: alive,
                who,
                since,
            } if alive == run && now < since.after(ASKS_WITHIN_MS) => {
                self.standing = Standing::Held { run, who };
                self.works(who);
                true
            }
            _ => false,
        }
    }

    pub fn keyed(&mut self) {
        self.heard = true;
    }

    pub fn ended(&mut self, run: Run, failure: Failure, now: Time) -> Vec<Act> {
        if self.leaving.is_some_and(|(leaving, _)| leaving == run) {
            return self.end_leaving();
        }
        let Some((alive, who)) = self.alive() else {
            return Vec::new();
        };
        if alive != run || self.gone {
            return Vec::new();
        }
        if self
            .opening
            .is_some_and(|opening| opening.yes == Yes::Program(run))
        {
            self.gone = true;
            return vec![Act::End(run)];
        }
        self.failed(who, failure, now)
    }

    pub fn guard_ended(&mut self, run: Run, now: Time) -> Vec<Act> {
        if self.guard != Some(run) {
            return Vec::new();
        }
        let mut acts = self.end_guard();
        if self.alive().is_some() {
            acts.extend(self.end_program());
            acts.extend(self.follow(false, now));
        }
        acts
    }

    pub fn guard_cannot_start(&mut self, run: Run, now: Time) -> Vec<Act> {
        if self.guard != Some(run) {
            return Vec::new();
        }
        self.guard_starts = false;
        let mut acts = self.guard_ended(run, now);
        acts.extend(self.reconsider());
        acts
    }

    pub fn guard_runs(&mut self, run: Run) -> Vec<Act> {
        if self.guard != Some(run) {
            return Vec::new();
        }
        self.guard_starts = true;
        self.reconsider()
    }

    pub fn emergency(&mut self, now: Time) -> Vec<Act> {
        match self.standing {
            Standing::Waiting { who, start, .. } => {
                self.standing = Standing::Waiting {
                    at: now,
                    who,
                    start,
                };
                self.tick(now)
            }
            Standing::Starting { who, .. } | Standing::Held { who, .. } => {
                if !self.starts || self.choice(Start::Again).is_none() {
                    return Vec::new();
                }
                let mut acts = self.end_program();
                self.blame(who, Failure::Gone);
                acts.extend(self.follow(true, now));
                acts
            }
            Standing::Open | Standing::Others | Standing::GaveUp => Vec::new(),
        }
    }

    pub fn take(&mut self, by_hand: Option<Contract>, now: Time) -> Result<Vec<Act>, NotTaken> {
        if !self.is_locked() {
            return Err(NotTaken::Open);
        }
        if !self.starts && by_hand != Some(Contract::Plain) {
            return Err(NotTaken::NoStarter);
        }
        if by_hand.is_none() && self.configured.is_none() && !self.own_works() {
            return Err(NotTaken::NobodyToStart);
        }
        Ok(self.begin(by_hand, Start::Taken, now))
    }

    pub fn sleeps(&mut self, now: Time) -> Vec<Act> {
        self.asleep = true;
        self.begin_anew_after_a_sleep(now)
    }

    pub fn woke(&mut self, now: Time) -> Vec<Act> {
        let mut acts = self.begin_anew_after_a_sleep(now);
        self.asleep = false;
        acts.extend(self.tick(now));
        acts
    }

    pub fn says_yes(&mut self, yes: Yes, keys_down: bool, now: Time) -> Vec<Act> {
        if self.opening.is_some() {
            return Vec::new();
        }
        self.opening = Some(Opening {
            yes,
            until: now.after(KEYS_UP_WITHIN_MS),
        });
        if keys_down && self.counts(yes) {
            return Vec::new();
        }
        self.keys_up(now)
    }

    pub fn keys_up(&mut self, now: Time) -> Vec<Act> {
        let Some(opening) = self.opening.take() else {
            return Vec::new();
        };
        if self.counts(opening.yes) {
            return self.open(now);
        }
        match (opening.yes, self.alive()) {
            (Yes::Program(run), Some((alive, who))) if run == alive => {
                self.failed(who, Failure::Gone, now)
            }
            _ => Vec::new(),
        }
    }

    pub fn due(&self) -> Option<Time> {
        let standing = match self.standing {
            Standing::Waiting { at, who, start } if !self.held_back(who, start) => Some(at),
            Standing::Starting { since, .. } => Some(since.after(ASKS_WITHIN_MS)),
            _ => None,
        };
        [
            standing,
            self.opening.map(|opening| opening.until),
            self.leaving.map(|(_, until)| until),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn tick(&mut self, now: Time) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.leaving.is_some_and(|(_, until)| now >= until) {
            acts.extend(self.end_leaving());
        }
        if self.opening.is_some_and(|opening| now >= opening.until) {
            acts.extend(self.keys_up(now));
        }
        match self.standing {
            Standing::Waiting { at, who, start } if now >= at && !self.held_back(who, start) => {
                acts.extend(self.start(who, start, now));
            }
            Standing::Starting { run, since, .. } if now >= since.after(ASKS_WITHIN_MS) => {
                acts.extend(self.ended(run, Failure::Gone, now));
            }
            _ => {}
        }
        acts
    }

    pub fn broken(&self) -> Option<Flaw> {
        let alive = self.alive();
        let waits = match self.standing {
            Standing::Waiting { who, start, .. } => Some((who, start)),
            _ => None,
        };
        let who = alive.map(|(_, who)| who).or(waits.map(|(who, _)| who));
        let guarded = who.is_some_and(|who| who.contract() == Contract::Guarded);
        if self.used > self.restarts() {
            return Some(Flaw::Restarts);
        }
        if self.guard.is_some() && !guarded || self.guard.is_none() && guarded && alive.is_some() {
            return Some(Flaw::Guard);
        }
        if who == Some(Who::Own) && !self.ours_may_come() {
            return Some(Flaw::StandIn);
        }
        if waits.is_some_and(|(who, start)| {
            !self.can_start(who)
                || !matches!(who, Who::ByHand(_)) && self.choice(start) != Some(who)
        }) {
            return Some(Flaw::Choice);
        }
        let outlived = self.opening.is_some_and(|opening| match opening.yes {
            Yes::Program(run) => alive.is_none_or(|(alive, _)| alive != run),
            Yes::Guard { run, lock, sleep } => {
                self.guard != Some(run) || lock != self.locks || sleep != self.sleeps
            }
        });
        if outlived || self.gone && self.opening.is_none() {
            return Some(Flaw::Opening);
        }
        if alive.is_some_and(|(run, _)| run != self.last)
            || self.is_locked() && self.leaving.is_some()
            || self.guard.is_some() && self.guard == alive.map(|(run, _)| run)
        {
            return Some(Flaw::Run);
        }
        None
    }

    fn alive(&self) -> Option<(Run, Who)> {
        match self.standing {
            Standing::Starting { run, who, .. } | Standing::Held { run, who } => Some((run, who)),
            _ => None,
        }
    }

    fn restarts(&self) -> usize {
        let kept = self.kept.as_ref();
        kept.map_or(RESTARTS, |kept| kept.rules.restarts.min(RESTARTS_MOST))
    }

    fn held_back(&self, who: Who, start: Start) -> bool {
        self.asleep && (start != Start::First || who.contract() == Contract::Plain)
    }

    fn ours_may_come(&self) -> bool {
        let kept = self.kept.as_ref();
        kept.is_none_or(|kept| kept.rules.allow_ours())
    }

    fn ours_stands_in(&self) -> bool {
        self.own_works() && self.ours_may_come()
    }

    fn nothing_follows(&self, start: Start) -> bool {
        match start {
            Start::First | Start::Taken => false,
            Start::AfterSleep => self.used > 0 && self.left() == 0,
            Start::Again => self.left() == 1,
        }
    }

    fn choice(&self, start: Start) -> Option<Who> {
        if start == Start::Again && self.left() == 0 {
            return None;
        }
        let kept = self.kept.as_ref();
        let ours_is_next = self.failures >= FAILS_BEFORE_ANOTHER
            || self.nothing_follows(start)
            || kept.is_none_or(|kept| !kept.fits);
        if ours_is_next && self.ours_stands_in() {
            return Some(Who::Own);
        }
        kept.map(|kept| kept.rules.contract().map_or(Who::Own, Who::Named))
    }

    fn note(&mut self, program: &Program, fits: bool) {
        for named in [&mut self.configured, &mut self.kept].into_iter().flatten() {
            if named.rules.program.as_ref() == Some(program) {
                named.fits = fits;
            }
        }
    }

    fn note_the_kept(&mut self, fits: bool) {
        let kept = self.kept.as_ref();
        if let Some(program) = kept.and_then(|kept| kept.rules.program.clone()) {
            self.note(&program, fits);
        }
    }

    fn reconsider(&mut self) -> Vec<Act> {
        match self.standing {
            Standing::Waiting {
                at,
                who: Who::Named(_) | Who::Own,
                start,
            } => self.wait(self.choice(start), start, at),
            _ => Vec::new(),
        }
    }

    fn begin(&mut self, by_hand: Option<Contract>, start: Start, now: Time) -> Vec<Act> {
        let mut acts = self.end_program();
        acts.extend(self.end_guard());
        acts.extend(self.end_leaving());
        self.starts_afresh();
        let who = by_hand.map(Who::ByHand).or_else(|| self.choice(start));
        acts.extend(self.wait(who, start, now));
        acts.extend(self.tick(now));
        acts
    }

    fn starts_afresh(&mut self) {
        self.kept.clone_from(&self.configured);
        self.used = 0;
        self.failures = 0;
    }

    fn can_start(&self, who: Who) -> bool {
        self.starts || who == Who::ByHand(Contract::Plain)
    }

    fn wait(&mut self, who: Option<Who>, start: Start, at: Time) -> Vec<Act> {
        let Some(who) = who.filter(|who| self.can_start(*who)) else {
            return self.give_up();
        };
        self.standing = Standing::Waiting { at, who, start };
        match who.contract() {
            Contract::Plain => self.end_guard(),
            Contract::Guarded => Vec::new(),
        }
    }

    fn failed(&mut self, who: Who, failure: Failure, now: Time) -> Vec<Act> {
        let mut acts = self.end_program();
        self.blame(who, failure);
        let at_once = failure == Failure::Misfit && self.ours_stands_in();
        acts.extend(self.follow(at_once, now));
        acts
    }

    fn start(&mut self, who: Who, start: Start, now: Time) -> Vec<Act> {
        if start == Start::Again {
            self.used = self.used.saturating_add(1);
        }
        let mut acts = Vec::new();
        if who.contract() == Contract::Guarded && self.guard.is_none() {
            let guard = self.next_run();
            self.guard = Some(guard);
            acts.push(Act::StartGuard(guard));
        }
        let run = self.next_run();
        self.heard = false;
        self.standing = Standing::Starting {
            run,
            who,
            since: now,
        };
        acts.push(Act::Start(run, who));
        acts
    }

    fn follow(&mut self, at_once: bool, now: Time) -> Vec<Act> {
        let next = self.choice(Start::Again);
        let pause = PAUSES_MS
            .get(self.used)
            .or(PAUSES_MS.last())
            .copied()
            .filter(|_| !at_once)
            .unwrap_or_default();
        let mut acts = self.wait(next, Start::Again, now.after(pause));
        acts.extend(self.tick(now));
        acts
    }

    fn works(&mut self, who: Who) {
        match who {
            Who::Named(_) => self.note_the_kept(true),
            Who::Own => self.own = true,
            Who::ByHand(_) => {}
        }
    }

    fn blame(&mut self, who: Who, failure: Failure) {
        match (who, failure) {
            (Who::Named(_), Failure::Misfit) => self.note_the_kept(false),
            (Who::Named(_), Failure::Gone) => self.failures = self.failures.saturating_add(1),
            (Who::Own, Failure::Misfit) => self.own = false,
            _ => {}
        }
    }

    fn begin_anew_after_a_sleep(&mut self, now: Time) -> Vec<Act> {
        self.sleeps = self.sleeps.wrapping_add(1);
        self.opening = None;
        let Some((_, who)) = self.alive() else {
            return Vec::new();
        };
        if who.contract() == Contract::Guarded && !self.heard {
            return Vec::new();
        }
        let mut acts = self.end_program();
        acts.extend(self.wait(self.choice(Start::AfterSleep), Start::AfterSleep, now));
        acts
    }

    fn counts(&self, yes: Yes) -> bool {
        if self.asleep || self.away {
            return false;
        }
        match yes {
            Yes::Program(run) => matches!(
                self.standing,
                Standing::Held { run: alive, who }
                    if alive == run && who.contract() == Contract::Plain
            ),
            Yes::Guard { run, lock, sleep } => {
                self.guard == Some(run) && lock == self.locks && sleep == self.sleeps
            }
        }
    }

    fn open(&mut self, now: Time) -> Vec<Act> {
        let mut acts = vec![Act::Open];
        acts.extend(self.end_guard());
        if let Some((run, _)) = self.alive()
            && !std::mem::take(&mut self.gone)
        {
            self.leaving = Some((run, now.after(LEAVES_WITHIN_MS)));
        }
        self.standing = Standing::Open;
        self.used = 0;
        self.failures = 0;
        self.own = true;
        self.guard_starts = true;
        self.guard_checks = true;
        self.kept = None;
        let plain = self.configured.as_mut();
        if let Some(plain) = plain.filter(|named| named.rules.contract() == Some(Contract::Plain)) {
            plain.fits = true;
        }
        acts
    }

    fn end_program(&mut self) -> Vec<Act> {
        let gone = std::mem::take(&mut self.gone);
        let Some((run, _)) = self.alive() else {
            return Vec::new();
        };
        self.opening = self
            .opening
            .filter(|opening| opening.yes != Yes::Program(run));
        if gone {
            Vec::new()
        } else {
            vec![Act::End(run)]
        }
    }

    fn end_guard(&mut self) -> Vec<Act> {
        let Some(guard) = self.guard.take() else {
            return Vec::new();
        };
        self.opening = self
            .opening
            .filter(|opening| matches!(opening.yes, Yes::Program(_)));
        vec![Act::End(guard)]
    }

    fn end_leaving(&mut self) -> Vec<Act> {
        self.leaving
            .take()
            .map(|(run, _)| Act::End(run))
            .into_iter()
            .collect()
    }

    fn give_up(&mut self) -> Vec<Act> {
        self.standing = Standing::GaveUp;
        self.end_guard()
    }

    fn next_run(&mut self) -> Run {
        self.last = Run(self.last.0.wrapping_add(1));
        self.last
    }
}

#[cfg(test)]
mod tests;

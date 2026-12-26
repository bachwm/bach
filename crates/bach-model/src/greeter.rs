use crate::contract::Time;
use crate::keeper::{FAILURES, PAUSES_MS, Run};
use crate::locker::Failure;

pub const SHOWS_WITHIN_MS: u64 = 30_000;
pub const REASON_SHOWN_MS: u64 = 10_000;
const FAILS_BEFORE_OURS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greets {
    Named,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginEnd {
    SessionStarts,
    GaveUp,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    StartGuard(Run),
    Start(Run, Greets),
    End(Run),
    Finish(LoginEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glance {
    AllDark,
    Nothing,
    Login,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Waiting { at: Time, who: Greets },
    Runs { run: Run, who: Greets },
    Finished(LoginEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Failures,
    Guard,
    Choice,
    Patience,
    Run,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Named {
    fits: bool,
    failures: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Greeter {
    named: Option<Named>,
    own: bool,
    standing: Standing,
    guard: Option<Run>,
    starts: bool,
    asleep: bool,
    let_go: bool,
    glance: Glance,
    unseen: Option<Time>,
    unable: Option<Time>,
    failures: usize,
    last: Run,
}

impl Greeter {
    pub fn new(is_named: bool, now: Time) -> Greeter {
        Greeter {
            named: is_named.then_some(Named {
                fits: true,
                failures: 0,
            }),
            own: true,
            standing: Standing::Waiting {
                at: now,
                who: if is_named { Greets::Named } else { Greets::Own },
            },
            guard: None,
            starts: true,
            asleep: false,
            let_go: false,
            glance: Glance::AllDark,
            unseen: None,
            unable: None,
            failures: 0,
            last: Run(0),
        }
    }

    pub fn standing(&self) -> Standing {
        self.standing
    }

    pub fn guard(&self) -> Option<Run> {
        self.guard
    }

    pub fn failures(&self) -> usize {
        self.failures
    }

    pub fn starter_gone(&mut self) -> Vec<Act> {
        self.starts = false;
        match self.standing {
            Standing::Waiting { .. } => self.finish(LoginEnd::Failed),
            _ => Vec::new(),
        }
    }

    pub fn launched(&mut self, run: Run, now: Time) {
        if self.runs(run) && self.unseen.is_some() {
            self.unseen = Some(now);
        }
    }

    pub fn glances(&mut self, glance: Glance, now: Time) {
        self.glance = glance;
        self.unseen = match (self.standing, glance) {
            (Standing::Runs { .. }, Glance::Nothing) => self.unseen.or(Some(now)),
            _ => None,
        };
    }

    pub fn ended(&mut self, run: Run, failure: Failure, now: Time) -> Vec<Act> {
        if self.runs(run) {
            self.failed(failure, now)
        } else {
            Vec::new()
        }
    }

    pub fn guard_ended(&mut self, run: Run, now: Time) -> Vec<Act> {
        if self.guard != Some(run) {
            return Vec::new();
        }
        let mut acts = self.end_guard();
        if self.alive().is_some() {
            acts.extend(self.follow(false, now));
        }
        acts
    }

    pub fn guard_let_go(&mut self, run: Run, now: Time) -> Vec<Act> {
        if !self.runs(run) {
            return Vec::new();
        }
        if self.let_go {
            return self.failed(Failure::Gone, now);
        }
        self.let_go = true;
        self.begin_anew(now)
    }

    pub fn session_starts(&mut self, guard: Run) -> Vec<Act> {
        self.guard_finishes(guard, LoginEnd::SessionStarts)
    }

    pub fn service_is_gone(&mut self, guard: Run) -> Vec<Act> {
        self.guard_finishes(guard, LoginEnd::Failed)
    }

    pub fn nobody_can_log_in(&mut self, guard: Run, now: Time) {
        if self.guard == Some(guard) {
            self.unable = self.unable.or(Some(now.after(REASON_SHOWN_MS)));
        }
    }

    pub fn emergency(&mut self) -> Vec<Act> {
        self.finish(LoginEnd::GaveUp)
    }

    pub fn sleeps(&mut self, now: Time) -> Vec<Act> {
        self.asleep = true;
        self.begin_anew(now)
    }

    pub fn woke(&mut self, now: Time) -> Vec<Act> {
        self.asleep = false;
        self.let_go = false;
        let mut acts = self.begin_anew(now);
        acts.extend(self.tick(now));
        acts
    }

    pub fn due(&self) -> Option<Time> {
        let starts = match self.standing {
            Standing::Waiting { at, .. } if !self.asleep => Some(at),
            _ => None,
        };
        let shows = self.unseen.map(|since| since.after(SHOWS_WITHIN_MS));
        [starts, shows, self.unable].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: Time) -> Vec<Act> {
        if self.unable.is_some_and(|until| now >= until) {
            return self.finish(LoginEnd::GaveUp);
        }
        if self
            .unseen
            .is_some_and(|since| now >= since.after(SHOWS_WITHIN_MS))
        {
            return self.failed(Failure::Gone, now);
        }
        match self.standing {
            Standing::Waiting { at, who } if now >= at && !self.asleep => self.start(who, now),
            _ => Vec::new(),
        }
    }

    pub fn broken(&self) -> Option<Flaw> {
        let alive = self.alive();
        let is_over = matches!(self.standing, Standing::Finished(_));
        if self.failures >= FAILURES && !is_over {
            return Some(Flaw::Failures);
        }
        if alive.is_some() && self.guard.is_none() || is_over && self.guard.is_some() {
            return Some(Flaw::Guard);
        }
        if matches!(self.standing, Standing::Waiting { who, .. } if self.choice() != Some(who)) {
            return Some(Flaw::Choice);
        }
        if self.unseen.is_some() != (alive.is_some() && self.glance == Glance::Nothing)
            || is_over && self.due().is_some()
        {
            return Some(Flaw::Patience);
        }
        if alive.is_some_and(|(run, _)| run != self.last || self.guard == Some(run)) {
            return Some(Flaw::Run);
        }
        None
    }

    fn alive(&self) -> Option<(Run, Greets)> {
        match self.standing {
            Standing::Runs { run, who } => Some((run, who)),
            _ => None,
        }
    }

    fn runs(&self, run: Run) -> bool {
        self.alive().is_some_and(|(alive, _)| alive == run)
    }

    fn choice(&self) -> Option<Greets> {
        let ours = self.own.then_some(Greets::Own);
        let Some(named) = self.named.filter(|named| named.fits) else {
            return ours;
        };
        if named.failures >= FAILS_BEFORE_OURS || self.failures + 1 >= FAILURES {
            ours.or(Some(Greets::Named))
        } else {
            Some(Greets::Named)
        }
    }

    fn guard_finishes(&mut self, guard: Run, outcome: LoginEnd) -> Vec<Act> {
        if self.guard == Some(guard) {
            self.finish(outcome)
        } else {
            Vec::new()
        }
    }

    fn finish(&mut self, outcome: LoginEnd) -> Vec<Act> {
        if matches!(self.standing, Standing::Finished(_)) {
            return Vec::new();
        }
        let mut acts = self.end_program();
        acts.extend(self.end_guard());
        self.unable = None;
        self.standing = Standing::Finished(outcome);
        acts.push(Act::Finish(outcome));
        acts
    }

    fn failed(&mut self, failure: Failure, now: Time) -> Vec<Act> {
        let Some((_, who)) = self.alive() else {
            return Vec::new();
        };
        match (who, failure, &mut self.named) {
            (Greets::Named, Failure::Misfit, Some(named)) => named.fits = false,
            (Greets::Named, Failure::Gone, Some(named)) => named.failures += 1,
            (Greets::Own, Failure::Misfit, _) => self.own = false,
            _ => {}
        }
        let another = failure == Failure::Misfit && self.choice() != Some(who);
        self.follow(another, now)
    }

    fn follow(&mut self, at_once: bool, now: Time) -> Vec<Act> {
        let pause = PAUSES_MS.get(self.failures).copied();
        self.failures += 1;
        let Some(pause) = pause else {
            return self.finish(LoginEnd::GaveUp);
        };
        self.waits(now.after(if at_once { 0 } else { pause }), now)
    }

    fn begin_anew(&mut self, now: Time) -> Vec<Act> {
        if self.alive().is_none() {
            return Vec::new();
        }
        self.waits(now, now)
    }

    fn waits(&mut self, at: Time, now: Time) -> Vec<Act> {
        let Some(who) = self.choice() else {
            return self.finish(LoginEnd::GaveUp);
        };
        if !self.starts {
            return self.finish(LoginEnd::Failed);
        }
        let mut acts = self.end_program();
        self.standing = Standing::Waiting { at, who };
        acts.extend(self.tick(now));
        acts
    }

    fn start(&mut self, who: Greets, now: Time) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.guard.is_none() {
            let guard = self.next_run();
            self.guard = Some(guard);
            acts.push(Act::StartGuard(guard));
        }
        let run = self.next_run();
        self.standing = Standing::Runs { run, who };
        if self.glance == Glance::Login {
            self.glance = Glance::Nothing;
        }
        self.glances(self.glance, now);
        acts.push(Act::Start(run, who));
        acts
    }

    fn end_program(&mut self) -> Vec<Act> {
        self.unseen = None;
        self.alive()
            .map(|(run, _)| Act::End(run))
            .into_iter()
            .collect()
    }

    fn end_guard(&mut self) -> Vec<Act> {
        self.guard.take().map(Act::End).into_iter().collect()
    }

    fn next_run(&mut self) -> Run {
        self.last = Run(self.last.0.wrapping_add(1));
        self.last
    }
}

#[cfg(test)]
mod tests;

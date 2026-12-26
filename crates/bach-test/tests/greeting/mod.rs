use bach_model::{
    Failure, Glance, Greeter, GreeterAct, GreeterStanding, Greets, LoginEnd, REASON_SHOWN_MS, Run,
    SHOWS_WITHIN_MS, Time,
};
use proptest::prelude::*;

const FAILURES: usize = 5;
const PAUSES_MS: [u64; 4] = [0, 1_000, 2_000, 4_000];

#[derive(Clone, Copy, Debug)]
pub enum Turn {
    Launched,
    Ends(Failure),
    OldEnds,
    GuardEnds,
    GuardLetsGo,
    SessionStarts,
    ServiceIsGone,
    NobodyCanLogIn,
    OldGuardSpeaks,
    Emergency,
    Sleeps,
    Woke,
    Glances(Glance),
    Wait(u64),
    StarterGone,
}

pub fn turn() -> impl Strategy<Value = Turn> {
    let glance = prop_oneof![
        1 => Just(Glance::AllDark),
        2 => Just(Glance::Nothing),
        2 => Just(Glance::Login)
    ];
    let wait = prop_oneof![0..3_000_u64, 3_000..12_000_u64, 25_000..40_000_u64];
    prop_oneof![
        60 => Just(Turn::Launched),
        60 => Just(Turn::Ends(Failure::Gone)),
        20 => Just(Turn::Ends(Failure::Misfit)),
        20 => Just(Turn::OldEnds),
        30 => Just(Turn::GuardEnds),
        40 => Just(Turn::GuardLetsGo),
        2 => Just(Turn::SessionStarts),
        2 => Just(Turn::ServiceIsGone),
        3 => Just(Turn::NobodyCanLogIn),
        20 => Just(Turn::OldGuardSpeaks),
        2 => Just(Turn::Emergency),
        40 => Just(Turn::Sleeps),
        60 => Just(Turn::Woke),
        90 => glance.prop_map(Turn::Glances),
        90 => wait.prop_map(Turn::Wait),
        2 => Just(Turn::StarterGone),
    ]
}

pub struct World {
    pub greeter: Greeter,
    pub faults: Vec<String>,
    now: Time,
    named: bool,
    named_failures: usize,
    named_fits: bool,
    own_fits: bool,
    starter: bool,
    asleep: bool,
    let_go: bool,
    glance: Glance,
    unseen: Option<Time>,
    unable: Option<Time>,
    failures: usize,
    pause_until: Time,
    program: Option<(Run, Greets)>,
    guard: Option<Run>,
    gone: Vec<Run>,
    over: Option<LoginEnd>,
    wanted_end: Option<LoginEnd>,
}

impl World {
    pub fn new(named: bool) -> World {
        let now = Time(1_000);
        let mut world = World {
            greeter: Greeter::new(named, now),
            faults: Vec::new(),
            now,
            named,
            named_failures: 0,
            named_fits: true,
            own_fits: true,
            starter: true,
            asleep: false,
            let_go: false,
            glance: Glance::AllDark,
            unseen: None,
            unable: None,
            failures: 0,
            pause_until: now,
            program: None,
            guard: None,
            gone: Vec::new(),
            over: None,
            wanted_end: None,
        };
        world.wait(0);
        world.check();
        world
    }

    pub fn turn(&mut self, turn: Turn) {
        match turn {
            Turn::Launched => {
                if let Some((run, _)) = self.program {
                    self.unseen = self.unseen.and(Some(self.now));
                    self.greeter.launched(run, self.now);
                }
            }
            Turn::Ends(failure) => {
                if let Some((run, _)) = self.program {
                    self.fails(failure);
                    let acts = self.greeter.ended(run, failure, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::OldEnds => self.nothing_comes_of(|greeter, run, now| {
                let mut acts = greeter.ended(run, Failure::Gone, now);
                acts.extend(greeter.guard_let_go(run, now));
                greeter.launched(run, now);
                acts
            }),
            Turn::OldGuardSpeaks => self.nothing_comes_of(|greeter, run, now| {
                let mut acts = greeter.guard_ended(run, now);
                acts.extend(greeter.session_starts(run));
                acts.extend(greeter.service_is_gone(run));
                greeter.nobody_can_log_in(run, now);
                acts
            }),
            Turn::GuardEnds => {
                if let Some(guard) = self.guard {
                    if self.program.is_some() {
                        self.counts_one(false);
                    }
                    let acts = self.greeter.guard_ended(guard, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::GuardLetsGo => {
                if let Some((run, _)) = self.program {
                    if self.let_go {
                        self.fails(Failure::Gone);
                    } else {
                        self.goes_without_a_failure();
                    }
                    self.let_go = true;
                    let acts = self.greeter.guard_let_go(run, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::SessionStarts => {
                if let Some(guard) = self.guard {
                    self.wants(LoginEnd::SessionStarts);
                    let acts = self.greeter.session_starts(guard);
                    self.carry_out(acts);
                }
            }
            Turn::ServiceIsGone => {
                if let Some(guard) = self.guard {
                    self.wants(LoginEnd::Failed);
                    let acts = self.greeter.service_is_gone(guard);
                    self.carry_out(acts);
                }
            }
            Turn::NobodyCanLogIn => {
                if let Some(guard) = self.guard {
                    let until = self.now.after(REASON_SHOWN_MS);
                    self.unable = self.unable.or(Some(until));
                    self.greeter.nobody_can_log_in(guard, self.now);
                }
            }
            Turn::Emergency => {
                self.wants(LoginEnd::GaveUp);
                let acts = self.greeter.emergency();
                self.carry_out(acts);
            }
            Turn::Sleeps => {
                self.asleep = true;
                self.goes_without_a_failure();
                let acts = self.greeter.sleeps(self.now);
                self.carry_out(acts);
            }
            Turn::Woke => {
                self.asleep = false;
                self.let_go = false;
                self.goes_without_a_failure();
                let acts = self.greeter.woke(self.now);
                self.carry_out(acts);
            }
            Turn::Glances(glance) => {
                self.glance = glance;
                self.unseen = match glance {
                    Glance::Nothing if self.program.is_some() => self.unseen.or(Some(self.now)),
                    _ => None,
                };
                self.greeter.glances(glance, self.now);
            }
            Turn::Wait(ms) => self.wait(ms),
            Turn::StarterGone => {
                self.starter = false;
                if self.program.is_none() {
                    self.wants(LoginEnd::Failed);
                }
                let acts = self.greeter.starter_gone();
                self.carry_out(acts);
            }
        }
        self.check();
    }

    pub fn a_login_comes_or_it_is_over(&mut self) {
        self.turn(Turn::Woke);
        self.wait(PAUSES_MS[3]);
        self.check();
        if self.over.is_none() && self.program.is_none() {
            self.fault("no login program came".to_string());
        }
    }

    fn nothing_comes_of(&mut self, does: impl Fn(&mut Greeter, Run, Time) -> Vec<GreeterAct>) {
        for run in self.gone.clone().into_iter().rev().take(3) {
            let before = self.greeter.clone();
            let acts = does(&mut self.greeter, run, self.now);
            if !acts.is_empty() || self.greeter != before {
                self.fault(format!("{run:?} is gone and still brought {acts:?}"));
            }
        }
    }

    fn wants(&mut self, end: LoginEnd) {
        if self.over.is_none() {
            self.wanted_end = self.wanted_end.or(Some(end));
        }
    }

    fn fails(&mut self, failure: Failure) {
        let Some((_, who)) = self.program else {
            return;
        };
        match (who, failure) {
            (Greets::Named, Failure::Gone) => self.named_failures += 1,
            (Greets::Named, Failure::Misfit) => self.named_fits = false,
            (Greets::Own, Failure::Misfit) => self.own_fits = false,
            (Greets::Own, Failure::Gone) => {}
        }
        self.counts_one(failure == Failure::Misfit && self.who() != Some(who));
    }

    fn counts_one(&mut self, at_once: bool) {
        let pause = PAUSES_MS.get(self.failures).copied().unwrap_or_default();
        self.failures += 1;
        self.pause_until = self.now.after(if at_once { 0 } else { pause });
        if self.failures == FAILURES {
            self.wants(LoginEnd::GaveUp);
        } else {
            self.something_follows();
        }
    }

    fn goes_without_a_failure(&mut self) {
        if self.program.is_some() {
            self.pause_until = self.now;
            self.something_follows();
        }
    }

    fn something_follows(&mut self) {
        if self.who().is_none() {
            self.wants(LoginEnd::GaveUp);
        } else if !self.starter {
            self.wants(LoginEnd::Failed);
        }
    }

    fn who(&self) -> Option<Greets> {
        let ours = self.own_fits.then_some(Greets::Own);
        let named = (self.named && self.named_fits).then_some(Greets::Named);
        if self.named_failures < 2 && self.failures < FAILURES - 1 {
            named.or(ours)
        } else {
            ours.or(named)
        }
    }

    fn wait(&mut self, ms: u64) {
        let until = self.now.after(ms);
        for _ in 0..100 {
            let Some(due) = self.greeter.due().filter(|due| *due <= until) else {
                self.now = until;
                return;
            };
            self.now = self.now.max(due);
            if self.unable.is_some_and(|unable| self.now >= unable) {
                self.wants(LoginEnd::GaveUp);
            } else if self
                .unseen
                .is_some_and(|since| self.now >= since.after(SHOWS_WITHIN_MS))
            {
                self.fails(Failure::Gone);
            }
            let acts = self.greeter.tick(self.now);
            if acts.is_empty() {
                self.fault(format!("nothing was due at {due:?}"));
                return;
            }
            self.carry_out(acts);
        }
        self.fault("something is due without end".to_string());
    }

    fn carry_out(&mut self, acts: Vec<GreeterAct>) {
        for act in acts {
            if self.over.is_some() {
                self.fault(format!("{act:?} after the end"));
            }
            match act {
                GreeterAct::StartGuard(run) => {
                    if self.guard.replace(run).is_some() || self.gone.contains(&run) {
                        self.fault(format!("a second guard {run:?}"));
                    }
                }
                GreeterAct::Start(run, who) => self.starts(run, who),
                GreeterAct::End(run) => {
                    let program = self.program.take_if(|(alive, _)| *alive == run);
                    let guard = self.guard.take_if(|alive| *alive == run);
                    if program.is_none() && guard.is_none() {
                        self.fault(format!("{run:?} does not run and is ended"));
                    }
                    if program.is_some() {
                        self.unseen = None;
                    }
                    self.gone.push(run);
                }
                GreeterAct::Finish(end) => {
                    if self.wanted_end != Some(end) {
                        self.fault(format!("{end:?} instead of {:?}", self.wanted_end));
                    }
                    self.over = Some(end);
                }
            }
        }
    }

    fn starts(&mut self, run: Run, who: Greets) {
        if self.asleep || !self.starter || self.guard.is_none() || self.now < self.pause_until {
            self.fault(format!("{run:?} started at {:?}", self.now));
        }
        if self.who() != Some(who) {
            self.fault(format!("{who:?} instead of {:?}", self.who()));
        }
        if self.program.replace((run, who)).is_some() || self.gone.contains(&run) {
            self.fault(format!("a second login program {run:?}"));
        }
        self.unseen = (self.glance != Glance::AllDark).then_some(self.now);
        if self.glance == Glance::Login {
            self.glance = Glance::Nothing;
        }
    }

    fn check(&mut self) {
        if let Some(flaw) = self.greeter.broken() {
            self.fault(format!("the rules are broken: {flaw:?}"));
        }
        if self.over != self.wanted_end {
            self.fault(format!("{:?} and not {:?}", self.over, self.wanted_end));
        }
        let standing = match self.greeter.standing() {
            GreeterStanding::Waiting { at, who } => {
                self.program.is_none() && self.who() == Some(who) && at == self.pause_until
            }
            GreeterStanding::Runs { run, who } => self.program == Some((run, who)),
            GreeterStanding::Finished(end) => {
                self.over == Some(end) && self.program.is_none() && self.guard.is_none()
            }
        };
        if !standing || self.greeter.guard() != self.guard {
            self.fault(format!("it says {:?}", self.greeter.standing()));
        }
        if self.greeter.due() != self.is_due() {
            self.fault(format!("it waits for {:?}", self.greeter.due()));
        }
        if self.over.is_none() && self.greeter.failures() != self.failures {
            self.fault(format!("{} failures", self.greeter.failures()));
        }
    }

    fn is_due(&self) -> Option<Time> {
        if self.over.is_some() {
            return None;
        }
        let starts = (self.program.is_none() && !self.asleep).then_some(self.pause_until);
        let shows = self.unseen.map(|since| since.after(SHOWS_WITHIN_MS));
        [starts, shows, self.unable].into_iter().flatten().min()
    }

    fn fault(&mut self, what: String) {
        self.faults.push(what);
    }
}

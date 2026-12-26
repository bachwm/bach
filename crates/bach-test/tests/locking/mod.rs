use bach_model::{
    Contract, Failure, GuardLook, LockAct, LockCommand, LockRules, LockStanding, LockStart, Locker,
    NotTaken, Run, Time, Who, Yes,
};
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
pub enum Said {
    Right,
    OldLock,
    OldSleep,
    OldGuard,
    Program,
    OldProgram,
}

#[derive(Clone, Debug)]
pub enum Turn {
    Lock,
    OthersLock,
    OthersOpen,
    Asks,
    Ends(Failure),
    OldEnds,
    GuardEnds,
    GuardCannotStart,
    GuardRuns,
    Leaves,
    Key,
    Emergency,
    Take(Option<Contract>),
    Sleeps,
    Woke,
    Away(bool),
    Yes(Said, bool),
    KeysUp,
    Wait(u64),
    Configured(Option<LockRules>),
    LookedAt(bool),
    LookedAtTheOneThatRuns(bool),
    OwnIsThere(bool),
    GuardLookedAt(GuardLook),
    StarterGone,
}

fn contract() -> impl Strategy<Value = Contract> {
    prop_oneof![Just(Contract::Guarded), Just(Contract::Plain)]
}

fn command() -> impl Strategy<Value = LockCommand> {
    let name = prop_oneof![Just("one"), Just("two")];
    (name, contract()).prop_map(|(name, contract)| LockCommand {
        command: vec![name.to_string()],
        contract,
    })
}

pub fn rules() -> impl Strategy<Value = LockRules> {
    let restarts = prop_oneof![9 => 0..7usize, 1 => Just(20)];
    let program = proptest::option::weighted(0.75, command());
    (program, any::<bool>(), restarts).prop_map(|(program, fallback, restarts)| LockRules {
        program,
        fallback,
        restarts,
    })
}

pub fn turn() -> impl Strategy<Value = Turn> {
    let said = prop_oneof![
        4 => Just(Said::Right),
        1 => Just(Said::OldLock),
        1 => Just(Said::OldSleep),
        1 => Just(Said::OldGuard),
        3 => Just(Said::Program),
        1 => Just(Said::OldProgram),
    ];
    let look = prop_oneof![
        Just(GuardLook::NotStarted),
        Just(GuardLook::CannotCheck),
        Just(GuardLook::Checks),
    ];
    prop_oneof![
        6 => Just(Turn::Lock),
        1 => Just(Turn::OthersLock),
        1 => Just(Turn::OthersOpen),
        8 => Just(Turn::Asks),
        5 => Just(Turn::Ends(Failure::Gone)),
        1 => Just(Turn::Ends(Failure::Misfit)),
        1 => Just(Turn::OldEnds),
        2 => Just(Turn::GuardEnds),
        1 => Just(Turn::GuardCannotStart),
        2 => Just(Turn::GuardRuns),
        1 => Just(Turn::Leaves),
        3 => Just(Turn::Key),
        2 => Just(Turn::Emergency),
        2 => proptest::option::of(contract()).prop_map(Turn::Take),
        3 => Just(Turn::Sleeps),
        4 => Just(Turn::Woke),
        2 => any::<bool>().prop_map(Turn::Away),
        5 => (said, any::<bool>()).prop_map(|(said, held)| Turn::Yes(said, held)),
        3 => Just(Turn::KeysUp),
        6 => prop_oneof![0..3_000u64, 7_000..12_000u64].prop_map(Turn::Wait),
        2 => proptest::option::weighted(0.8, rules()).prop_map(Turn::Configured),
        2 => any::<bool>().prop_map(Turn::LookedAt),
        1 => any::<bool>().prop_map(Turn::LookedAtTheOneThatRuns),
        2 => any::<bool>().prop_map(Turn::OwnIsThere),
        2 => look.prop_map(Turn::GuardLookedAt),
        1 => prop::bool::weighted(0.1).prop_map(|gone| if gone { Turn::StarterGone } else { Turn::Key }),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    Guard,
    Program(Run, Who),
}

#[derive(Clone, Debug)]
pub struct World {
    pub locker: Locker,
    pub faults: Vec<String>,
    now: Time,
    settings: Option<LockRules>,
    under: Option<LockRules>,
    misfits: Vec<LockCommand>,
    own: bool,
    guard_starts: bool,
    guard_checks: bool,
    starter: bool,
    locked: bool,
    asleep: bool,
    away: bool,
    keyed: bool,
    program: Option<(Run, Who)>,
    guard: Option<Run>,
    leaving: Option<Run>,
    gone: Vec<Run>,
    opens: Option<Opens>,
    start: LockStart,
    taken: Option<Contract>,
    used: usize,
    fails: usize,
    blames: Option<Failure>,
}

impl World {
    pub fn new(rules: Option<LockRules>, own: bool) -> World {
        let mut world = World {
            locker: Locker::new(None, own),
            faults: Vec::new(),
            now: Time(1_000),
            settings: None,
            under: None,
            misfits: Vec::new(),
            own,
            guard_starts: true,
            guard_checks: true,
            starter: true,
            locked: false,
            asleep: false,
            away: false,
            keyed: false,
            program: None,
            guard: None,
            leaving: None,
            gone: Vec::new(),
            opens: None,
            start: LockStart::First,
            taken: None,
            used: 0,
            fails: 0,
            blames: None,
        };
        world.configured(rules);
        world
    }

    pub fn turn(&mut self, turn: Turn) {
        match turn {
            Turn::Lock => self.lock(),
            Turn::OthersLock => {
                let acts = self.locker.others_locked();
                self.locked = true;
                self.carry_out(acts);
            }
            Turn::OthersOpen => {
                if self.locker.standing() == LockStanding::Others {
                    self.locked = false;
                }
                self.locker.others_opened();
            }
            Turn::Asks => self.asks(),
            Turn::Ends(failure) => self.program_ends(failure),
            Turn::OldEnds => {
                for run in self.gone.clone().into_iter().rev().take(3) {
                    let before = self.locker.clone();
                    let mut acts = self.locker.ended(run, Failure::Gone, self.now);
                    acts.extend(self.locker.guard_ended(run, self.now));
                    acts.extend(self.locker.guard_runs(run));
                    if !acts.is_empty() || self.locker != before {
                        self.fault(format!("{run:?} ended twice: {acts:?}"));
                    }
                }
            }
            Turn::GuardEnds => {
                if let Some(guard) = self.guard {
                    let acts = self.locker.guard_ended(guard, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::GuardCannotStart => {
                if let Some(guard) = self.guard {
                    self.guard_starts = false;
                    let acts = self.locker.guard_cannot_start(guard, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::GuardRuns => {
                if let Some(guard) = self.guard {
                    self.guard_starts = true;
                    let acts = self.locker.guard_runs(guard);
                    self.carry_out(acts);
                }
            }
            Turn::Key => {
                self.keyed = true;
                self.locker.keyed();
            }
            Turn::Leaves => {
                if let Some(run) = self.leaving {
                    let acts = self.locker.ended(run, Failure::Gone, self.now);
                    self.carry_out(acts);
                }
            }
            Turn::Emergency => {
                let acts = self.locker.emergency(self.now);
                if !acts.is_empty() {
                    self.a_programs_yes_falls();
                }
                self.blames = Some(Failure::Gone);
                self.carry_out(acts);
            }
            Turn::Take(by_hand) => {
                self.take(by_hand);
            }
            Turn::Sleeps => self.sleep(true),
            Turn::Woke => self.sleep(false),
            Turn::Away(away) => {
                self.away = away;
                self.locker.away(away);
            }
            Turn::Yes(said, held) => self.yes(said, held),
            Turn::KeysUp => self.keys_up(),
            Turn::Wait(ms) => self.wait(ms),
            Turn::Configured(rules) => self.configured(rules),
            Turn::LookedAt(fits) => self.looked_at(program_of(self.settings.as_ref()), fits),
            Turn::LookedAtTheOneThatRuns(fits) => {
                self.looked_at(program_of(self.under.as_ref()), fits);
            }
            Turn::OwnIsThere(there) => {
                self.own = there;
                let acts = self.locker.own_is_there(there);
                self.carry_out(acts);
            }
            Turn::GuardLookedAt(look) => {
                self.guard_starts = look != GuardLook::NotStarted;
                match look {
                    GuardLook::NotStarted => {}
                    GuardLook::CannotCheck => self.guard_checks = false,
                    GuardLook::Checks => self.guard_checks = true,
                }
                let acts = self.locker.guard_looked_at(look);
                self.carry_out(acts);
            }
            Turn::StarterGone => {
                self.starter = false;
                let acts = self.locker.starter_gone();
                self.carry_out(acts);
            }
        }
        self.check();
    }

    pub fn a_person_gets_back_in(&mut self) {
        if self.asleep {
            self.turn(Turn::Woke);
        }
        self.turn(Turn::Away(false));
        if !self.locked {
            return;
        }
        for by_hand in [None, Some(Contract::Guarded), Some(Contract::Plain)] {
            let mut world = self.clone();
            let before = world.program.map(|(run, _)| run);
            if world.take(by_hand) {
                world.check();
                match world.program {
                    Some((run, _)) if Some(run) != before => world.the_program_opens(),
                    program => world.fault(format!("take {by_hand:?} left {program:?}")),
                }
            } else if by_hand == Some(Contract::Plain) {
                world.fault("no way back in".to_string());
            }
            self.faults.extend(world.faults);
        }
        self.turn(Turn::KeysUp);
        self.wait(8_000);
        self.check();
        if self.program.is_some() {
            self.the_program_opens();
        }
    }

    fn the_program_opens(&mut self) {
        self.asks();
        match self.program {
            Some((_, who)) if who.contract() == Contract::Plain => self.yes(Said::Program, false),
            _ => self.yes(Said::Right, false),
        }
        self.check();
        if self.locked {
            self.fault(format!("nobody gets in: {:?}", self.locker.standing()));
        }
    }

    fn configured(&mut self, rules: Option<LockRules>) {
        self.locker.configured(rules.clone());
        self.settings = rules;
        self.forget_who_is_not_named();
    }

    fn looked_at(&mut self, program: Option<LockCommand>, fits: bool) {
        if let Some(program) = program {
            self.note(Some(&program), !fits);
            let acts = self.locker.looked_at(&program, fits);
            self.carry_out(acts);
        }
    }

    fn note(&mut self, program: Option<&LockCommand>, misfit: bool) {
        self.misfits.retain(|known| Some(known) != program);
        self.misfits.extend(program.filter(|_| misfit).cloned());
    }

    fn forget_who_is_not_named(&mut self) {
        let named = [&self.settings, &self.under].map(|rules| program_of(rules.as_ref()));
        self.misfits
            .retain(|known| named.iter().flatten().any(|named| named == known));
    }

    fn fits(&self, rules: Option<&LockRules>) -> bool {
        program_of(rules).is_none_or(|program| !self.misfits.contains(&program))
    }

    fn lock(&mut self) {
        let was = self.locked;
        if !was && self.settings.is_some() {
            self.locked = true;
            self.anew(LockStart::First, None);
        }
        let acts = self.locker.lock(self.now);
        if was && !acts.is_empty() {
            self.fault(format!("locked twice: {acts:?}"));
        }
        self.carry_out(acts);
    }

    fn anew(&mut self, start: LockStart, taken: Option<Contract>) {
        self.under = self.settings.clone();
        self.forget_who_is_not_named();
        self.start = start;
        self.taken = taken;
        self.used = 0;
        self.fails = 0;
        self.opens = None;
    }

    fn asks(&mut self) {
        if let Some((run, who)) = self.program
            && self.locker.asks(run, self.now)
        {
            match who {
                Who::Named(_) => self.note(program_of(self.under.as_ref()).as_ref(), false),
                Who::Own => self.own = true,
                Who::ByHand(_) => {}
            }
        }
    }

    fn guard_works(&self) -> bool {
        self.guard_starts && self.guard_checks
    }

    fn own_works(&self) -> bool {
        self.own && self.guard_works()
    }

    fn program_ends(&mut self, failure: Failure) {
        let Some((run, who)) = self.program else {
            return;
        };
        let expected = self.opens == Some(Opens::Program(run, who));
        let acts = self.locker.ended(run, failure, self.now);
        self.blames = (!expected).then_some(failure);
        self.carry_out(acts);
        if self.program.is_some_and(|(alive, _)| alive == run) {
            self.fault(format!("{run:?} ended and is still there"));
        }
    }

    fn take(&mut self, by_hand: Option<Contract>) -> bool {
        let before = self.locker.clone();
        match self.locker.take(by_hand, self.now) {
            Ok(acts) => {
                if !self.locked {
                    self.fault("an open session was taken".to_string());
                }
                self.anew(LockStart::Taken, by_hand);
                self.carry_out(acts);
                true
            }
            Err(refused) => {
                if self.locker != before {
                    self.fault(format!("a refused take changed something: {refused:?}"));
                }
                let plain = by_hand == Some(Contract::Plain);
                let right = match refused {
                    NotTaken::Open => !self.locked,
                    NotTaken::NoStarter => !self.starter && !plain,
                    NotTaken::NobodyToStart => {
                        by_hand.is_none() && self.settings.is_none() && !self.own_works()
                    }
                };
                if !right {
                    self.fault(format!("take {by_hand:?} was refused: {refused:?}"));
                }
                false
            }
        }
    }

    fn sleep(&mut self, begins: bool) {
        let was = self.program;
        let goes = was.is_some_and(|(_, who)| who.contract() == Contract::Plain || self.keyed)
            || matches!(self.opens, Some(Opens::Program(..)));
        if goes {
            self.start = LockStart::AfterSleep;
        }
        self.opens = None;
        let acts = if begins {
            self.asleep = true;
            self.locker.sleeps(self.now)
        } else {
            let acts = self.locker.woke(self.now);
            self.asleep = false;
            acts
        };
        self.carry_out(acts);
        if goes && was.is_some() && self.program == was {
            self.fault(format!("{was:?} went through a sleep"));
        }
    }

    fn yes(&mut self, said: Said, held: bool) {
        let guard = self.guard.unwrap_or(Run(u64::MAX));
        let (lock, sleep) = (self.locker.lock_number(), self.locker.sleep_number());
        let program = self.program.map(|(run, _)| run);
        let yes = match said {
            Said::Right => Yes::Guard {
                run: guard,
                lock,
                sleep,
            },
            Said::OldLock => Yes::Guard {
                run: guard,
                lock: lock.wrapping_sub(1),
                sleep,
            },
            Said::OldSleep => Yes::Guard {
                run: guard,
                lock,
                sleep: sleep.wrapping_sub(1),
            },
            Said::OldGuard => Yes::Guard {
                run: self.gone.last().copied().unwrap_or(Run(u64::MAX)),
                lock,
                sleep,
            },
            Said::Program => Yes::Program(program.unwrap_or(Run(u64::MAX))),
            Said::OldProgram => Yes::Program(self.gone.last().copied().unwrap_or(Run(u64::MAX))),
        };
        let here = self.locked && !self.asleep && !self.away;
        let holds = matches!(
            self.locker.standing(),
            LockStanding::Held { who, .. } if who.contract() == Contract::Plain
        );
        let opens = match said {
            Said::Right if here => self.guard.map(|_| Opens::Guard),
            Said::Program if here && holds => {
                self.program.map(|(run, who)| Opens::Program(run, who))
            }
            _ => None,
        };
        let waited = self.opens.is_some();
        self.opens = self.opens.or(opens);
        let before = self.locker.clone();
        let acts = self.locker.says_yes(yes, held, self.now);
        if waited {
            if !acts.is_empty() || self.locker != before {
                self.fault(format!("{said:?} pushed a yes that waits aside: {acts:?}"));
            }
            return;
        }
        if opens.is_some() && acts.contains(&LockAct::Open) == held {
            self.fault(format!("{said:?} with keys down {held}: {acts:?}"));
        }
        self.blames = Some(Failure::Gone);
        self.carry_out(acts);
    }

    fn keys_up(&mut self) {
        let acts = self.locker.keys_up(self.now);
        self.the_wait_may_be_over(acts);
    }

    fn wait(&mut self, ms: u64) {
        let until = self.now.after(ms);
        for _ in 0..1_000 {
            let Some(due) = self.locker.due().filter(|due| *due <= until) else {
                self.now = until;
                return;
            };
            self.now = Time(self.now.0.max(due.0));
            let acts = self.locker.tick(self.now);
            self.the_wait_may_be_over(acts);
            if self.locker.due().is_some_and(|due| due <= self.now) {
                self.fault("something is overdue".to_string());
                return;
            }
        }
        self.fault("it never comes to rest".to_string());
    }

    fn the_wait_may_be_over(&mut self, acts: Vec<LockAct>) {
        let gives_up = self.opens == Some(Opens::Guard)
            && self
                .guard
                .is_some_and(|guard| acts.contains(&LockAct::End(guard)));
        let over = self.opens.is_some() && !self.locker.is_opening();
        if over && !gives_up && !acts.contains(&LockAct::Open) {
            if !self.away {
                self.fault("the keys are up and nothing opened".to_string());
            }
            self.a_programs_yes_falls();
            self.opens = None;
        }
        self.blames = Some(Failure::Gone);
        self.carry_out(acts);
    }

    fn a_programs_yes_falls(&mut self) {
        if let Some(Opens::Program(_, who)) = self.opens {
            self.opens = None;
            if self.program.is_none() {
                self.failed(who, Failure::Gone);
            }
        }
    }

    fn failed(&mut self, who: Who, failure: Failure) {
        match (who, failure) {
            (Who::Named(_), Failure::Gone) => self.fails += 1,
            (Who::Named(_), Failure::Misfit) => {
                self.note(program_of(self.under.as_ref()).as_ref(), true);
            }
            (Who::Own, Failure::Misfit) => self.own = false,
            _ => {}
        }
    }

    fn carry_out(&mut self, acts: Vec<LockAct>) {
        for act in acts {
            match act {
                LockAct::StartGuard(run) => {
                    if self.guard.replace(run).is_some() {
                        self.fault("two guards".to_string());
                    }
                }
                LockAct::Start(run, who) => self.started(run, who),
                LockAct::End(run) => self.end(run),
                LockAct::Open => self.open(),
            }
        }
        self.blames = None;
    }

    fn started(&mut self, run: Run, who: Who) {
        if self.program.replace((run, who)).is_some() || self.leaving.is_some() {
            self.fault("two lock programs".to_string());
        }
        if !self.locked {
            self.fault(format!("{who:?} started for an open session"));
        }
        if !self.starter && who != Who::ByHand(Contract::Plain) {
            self.fault(format!("{who:?} started without the starter"));
        }
        let guarded = who.contract() == Contract::Guarded;
        if self.asleep && !(guarded && self.start == LockStart::First) {
            self.fault(format!("{who:?} started before the wake-up"));
        }
        self.choice(who);
        if self.start == LockStart::Again {
            self.used += 1;
        }
        if self.used > self.restarts() {
            self.fault(format!("{} restarts of {}", self.used, self.restarts()));
        }
        self.start = LockStart::Again;
        self.keyed = false;
        if guarded && self.guard.is_none() {
            self.fault("a guarded program without a guard".to_string());
        }
    }

    fn restarts(&self) -> usize {
        self.under.as_ref().map_or(5, |under| under.restarts)
    }

    fn choice(&mut self, who: Who) {
        let under = self.under.as_ref();
        let named = program_of(under).map(|program| program.contract);
        let ours_may = self.own_works()
            && under.is_none_or(|under| named != Some(Contract::Plain) || under.fallback);
        let ours_is_named = under.is_some() && named.is_none();
        let used_after_it = self.used + usize::from(self.start == LockStart::Again);
        let last = used_after_it > 0 && used_after_it == self.restarts();
        let its_turn = last || self.fails >= 2 || under.is_none() || !self.fits(under);
        let by_hand = self.taken.filter(|_| self.start == LockStart::Taken);
        let right = match who {
            Who::ByHand(contract) => by_hand == Some(contract),
            _ if by_hand.is_some() => false,
            Who::Own => ours_is_named || ours_may && its_turn,
            Who::Named(contract) => named == Some(contract) && !(ours_may && its_turn),
        };
        if !right {
            self.fault(format!(
                "{who:?} comes, {:?}, after {} failures and {} restarts",
                self.start, self.fails, self.used
            ));
        }
    }

    fn end(&mut self, run: Run) {
        if self.gone.contains(&run) {
            self.fault(format!("{run:?} was ended twice"));
        }
        self.gone.push(run);
        if self.guard == Some(run) {
            self.guard = None;
            if self.opens == Some(Opens::Guard) {
                self.opens = None;
            }
        } else if self.leaving == Some(run) {
            self.leaving = None;
        } else if let Some((_, who)) = self.program.filter(|(alive, _)| *alive == run) {
            self.program = None;
            if let Some(failure) = self.blames {
                self.failed(who, failure);
            }
        } else {
            self.fault(format!("{run:?} was ended and is unknown"));
        }
    }

    fn open(&mut self) {
        if !self.locked {
            self.fault("an open session was opened".to_string());
        }
        if self.opens.take().is_none() || self.asleep || self.away {
            self.fault("the session opened without a yes that counts".to_string());
        }
        self.locked = false;
        self.leaving = self.program.take().map(|(run, _)| run);
        self.own = true;
        self.guard_starts = true;
        self.guard_checks = true;
        self.under = None;
        self.misfits
            .retain(|known| known.contract != Contract::Plain);
        self.forget_who_is_not_named();
    }

    fn check(&mut self) {
        if let Some(flaw) = self.locker.broken() {
            self.fault(format!("{flaw:?}"));
        }
        if self.locker.is_locked() != self.locked {
            self.fault(format!("locked: {}", self.locked));
        }
        if !self.locked && (self.program.is_some() || self.guard.is_some()) {
            self.fault("something runs for an open session".to_string());
        }
        if self.locked && self.leaving.is_some() {
            self.fault("a program of an earlier lock is still there".to_string());
        }
        let works = (self.locker.own_works(), self.locker.guard_works());
        if works != (self.own_works(), self.guard_works()) {
            self.fault(format!("ours and its guard are thought to work: {works:?}"));
        }
        let named = if self.locked {
            &self.under
        } else {
            &self.settings
        };
        let fits = self.fits(named.as_ref());
        if self.locker.named_fits() != fits {
            self.fault(format!("the program of the settings fits: {fits}"));
        }
        if self.locker.is_opening() != self.opens.is_some() {
            self.fault(format!("a yes that waits: {:?}", self.opens));
        }
        match self.locker.standing() {
            LockStanding::Open | LockStanding::Others => {}
            LockStanding::GaveUp => {
                if self.program.is_some() || self.guard.is_some() {
                    self.fault("something runs after giving up".to_string());
                }
            }
            LockStanding::Waiting { who, start, .. } => {
                if start != self.start {
                    self.fault(format!("{start:?} waits and not {:?}", self.start));
                }
                if !self.asleep && start != LockStart::Again {
                    self.fault(format!("{who:?} waits for nothing"));
                }
                self.choice(who);
                self.left();
            }
            LockStanding::Starting { .. } | LockStanding::Held { .. } => self.left(),
        }
        self.who_comes();
    }

    fn who_comes(&mut self) {
        let comes = |locker: &Locker| match locker.standing() {
            LockStanding::Waiting { who, .. }
            | LockStanding::Starting { who, .. }
            | LockStanding::Held { who, .. } => Some(who),
            LockStanding::Open | LockStanding::Others | LockStanding::GaveUp => None,
        };
        let mut after = self.locker.clone();
        let (said, comes) = match self.program {
            Some((run, who)) if self.opens != Some(Opens::Program(run, who)) => {
                after.ended(run, Failure::Gone, self.now);
                (self.locker.follows(), comes(&after))
            }
            None if !self.locked && self.starter => {
                after.lock(self.now);
                (self.locker.next_lock(), comes(&after))
            }
            _ => return,
        };
        if said != comes {
            self.fault(format!("{said:?} is said to come and not {comes:?}"));
        }
    }

    fn left(&mut self) {
        let left = self.restarts().saturating_sub(self.used);
        if self.locker.left() != left {
            self.fault(format!("{} restarts left, not {left}", self.locker.left()));
        }
    }

    fn fault(&mut self, what: String) {
        self.faults.push(what);
    }
}

fn program_of(rules: Option<&LockRules>) -> Option<LockCommand> {
    rules.and_then(|rules| rules.program.clone())
}

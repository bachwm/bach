use std::collections::{BTreeMap, VecDeque};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use bach_config::{Lock as Named, LockContract, Locking};
use bach_model::{
    Contract, Failure, GuardLook, LockAct, LockCommand, LockRules, LockStanding, Locker, NotTaken,
    RESTARTS, Run, Spot, Time, Who, Yes,
};
use smithay::reexports::wayland_server::backend::ClientId;

use super::elsewhere::{Ask, Elsewhere, Word};
use super::guard::{self, Guard, News, Word as Says};
use super::guarded::{self, LOCKS, Talk};
use super::lines::{self, Lines};
use super::prepared::Preparation;
use super::runner::{Leaving, Runner};
use super::unasked::Unasked;
use super::{Life, Programs, SAID_MOST, ended, told, told_who_is_run_by_hand, troubled};
use crate::control::{
    self, LockChecked, LockProgram, LockState, LockStatus, Login, NoLock, OWN_GUARD, OWN_LOCK,
    Prepared, WayBack,
};
use crate::padlock::{Help, Reached, Take};
use crate::starter::{self, HandedAs, Helper};
use crate::wayland::gripped::LockKey;
use crate::wayland::lock::MayLock;
use crate::wayland::{LockedBy, Server};

pub(super) const ENDED_WITHIN: Duration = Duration::from_secs(3);
const LOCK_AFTER_MINUTES: u64 = 5;
const LINE_MOST: usize = 4096;
const UNCOVERED: &str = "uncovered 1";
const COVERED: &str = "uncovered 0";
const SAME_SLEEP: Duration = Duration::from_secs(10);

pub(super) struct Lock {
    pub(super) locker: Locker,
    says: Locking,
    pub(super) unasked: Unasked,
    settings: Option<Known>,
    kept: Option<Known>,
    pub(super) runs: BTreeMap<Run, Program>,
    pub(super) ending: BTreeMap<u64, Instant>,
    launching: Option<(Run, Who)>,
    pub(super) lines: Lines,
    pub(super) preparation: Preparation,
    guard: Option<Guard<Says>>,
    launching_guard: Option<Run>,
    note: Option<String>,
    starts: u64,
    failed: Failed,
    given: Option<(Run, Result<OwnedFd, String>)>,
    leaving: Option<Leaving>,
    connects: fn() -> Result<(UnixStream, UnixStream), String>,
    seen: LockStanding,
    refused: bool,
    exhausted: bool,
    lost: Option<u64>,
    lost_guard: Option<u64>,
    key: LockKey,
    said_key: LockKey,
    noted: Vec<String>,
    bared: Option<Instant>,
    unheld: bool,
    uncovered: bool,
    again: &'static str,
    pub(super) elsewhere: Elsewhere,
}

#[derive(Clone)]
struct Known {
    named: Named,
    found: Option<Prepared>,
}

#[derive(Default)]
struct Failed {
    ours: Option<String>,
    guard: Option<String>,
}

pub(super) struct Program {
    id: Option<u64>,
    number: u64,
    client: Option<ClientId>,
    talk: Option<Talk>,
    pid: Option<u32>,
    ended: bool,
    runner: Option<Box<dyn Runner>>,
}

impl Program {
    fn waits_for_the_starter(&self) -> bool {
        self.id.is_some() && self.pid.is_none() && !self.ended
    }

    fn process(&self) -> Option<u32> {
        let ended = self.runner.as_ref().is_some_and(|by| by.has_ended());
        self.pid.filter(|_| !ended)
    }
}

pub enum Given {
    NotYet,
    Over(OwnedFd),
    Failed(String),
    Nothing,
}

impl Lock {
    pub(super) fn new(starts: bool) -> Lock {
        let mut locker = Locker::new(None, true);
        if !starts {
            locker.starter_gone();
        }
        Lock {
            seen: locker.standing(),
            locker,
            says: Locking::Never,
            unasked: Unasked::default(),
            settings: None,
            kept: None,
            runs: BTreeMap::new(),
            ending: BTreeMap::new(),
            launching: None,
            lines: Lines::default(),
            preparation: Preparation::default(),
            guard: None,
            launching_guard: None,
            note: None,
            starts: 0,
            failed: Failed::default(),
            given: None,
            leaving: None,
            connects: lock_connection,
            refused: false,
            exhausted: false,
            lost: None,
            lost_guard: None,
            key: LockKey::default(),
            said_key: LockKey::default(),
            noted: Vec::new(),
            bared: None,
            unheld: false,
            uncovered: false,
            again: "`bachctl lock take`",
            elsewhere: Elsewhere::default(),
        }
    }

    pub(super) fn named(&self) -> Option<&Named> {
        self.settings.as_ref().map(|known| &known.named)
    }

    pub(super) fn asked_about(&self) -> Option<Named> {
        match &self.says {
            Locking::Never => None,
            Locking::Unsaid => Some(Named::default()),
            Locking::With(named) => Some(named.clone()),
        }
    }

    fn why_not_by_itself(&self) -> Option<NoLock> {
        match &self.says {
            _ if self.settings.is_some() => None,
            Locking::Unsaid => Some(self.unasked.why_not()),
            Locking::Never | Locking::With(_) => {
                Some(NoLock::Because(control::LOCK_NONE.to_string()))
            }
        }
    }

    fn kept(&self) -> Option<&Named> {
        self.kept.as_ref().map(|known| &known.named)
    }

    pub(super) fn names(&mut self, named: Option<&Named>) {
        self.locker.configured(named.map(rules_of));
        let program = named.and_then(command_of);
        let found =
            program.and_then(|program| self.found(&program).find_map(|found| found.clone()));
        self.settings = named.cloned().map(|named| Known { named, found });
    }

    fn found(&mut self, program: &LockCommand) -> impl Iterator<Item = &mut Option<Prepared>> {
        let known = [&mut self.settings, &mut self.kept].into_iter().flatten();
        known
            .filter(|known| command_of(&known.named).as_ref() == Some(program))
            .map(|known| &mut known.found)
    }

    pub(super) fn finds(&mut self, program: &LockCommand, found: &Prepared) {
        for known in self.found(program) {
            *known = Some(found.clone());
        }
    }

    pub(super) fn guard_was_looked_at(&mut self, ran: bool, found: Prepared) -> Vec<LockAct> {
        let look = match (ran, found.misfit()) {
            (false, _) => GuardLook::NotStarted,
            (true, Some(_)) => GuardLook::CannotCheck,
            (true, None) => GuardLook::Checks,
        };
        self.failed.guard = found.misfit().filter(|_| !ran).cloned();
        if ran {
            self.preparation.guard = Some(found);
        }
        self.locker.guard_looked_at(look)
    }

    pub(super) fn found_of_the_guard(&self) -> Option<Prepared> {
        let failed = self.failed.guard.clone().map(Prepared::Misfits);
        failed.or_else(|| self.preparation.guard.clone())
    }

    fn found_a_trouble(&self) -> bool {
        let theirs = self
            .settings
            .iter()
            .filter_map(|known| known.found.as_ref());
        let ours = [&self.preparation.guard, &self.preparation.ours];
        let mut found = theirs.chain(ours.into_iter().flatten());
        self.failed.guard.is_some() || found.any(|found| !found.is_well())
    }

    pub(super) fn due(&self) -> Option<bach_model::Time> {
        self.locker.due()
    }

    pub(super) fn waits_until(&self) -> Option<Instant> {
        let ends = self.ending.values().max().copied();
        if self.launching.is_some() || self.launching_guard.is_some() {
            return ends;
        }
        let asks = self.preparation.waits_until();
        ends.max(asks.filter(|_| self.lies_quiet()))
            .filter(|_| self.preparation.goes_on())
    }

    pub(super) fn lies_quiet(&self) -> bool {
        self.locker.standing() == LockStanding::Open
            && self.runs.is_empty()
            && self.ending.is_empty()
            && self.leaving.is_none()
    }

    pub(super) fn looks_at(&self) -> Option<Instant> {
        self.leaving.as_ref().map(Leaving::next)
    }

    pub(super) fn hears_by(&self) -> Option<Instant> {
        let guard = self.guard.as_ref().map(Guard::due);
        let talks = self.runs.values().filter_map(|run| run.talk.as_ref());
        let talks = talks.filter_map(Talk::due);
        talks
            .chain(guard)
            .chain(self.preparation.answers_by())
            .min()
    }

    fn running(&self) -> Option<(Run, &Program)> {
        match self.locker.standing() {
            LockStanding::Starting { run, .. } | LockStanding::Held { run, .. } => {
                self.runs.get(&run).map(|program| (run, program))
            }
            _ => None,
        }
    }

    fn who(&self) -> Option<Who> {
        match self.locker.standing() {
            LockStanding::Waiting { who, .. }
            | LockStanding::Starting { who, .. }
            | LockStanding::Held { who, .. } => Some(who),
            _ => None,
        }
    }

    fn does_not_fit(&mut self, run: Run, how: String) {
        if self.running().is_none_or(|(alive, _)| alive != run) {
            return;
        }
        match (self.who(), self.kept().and_then(command_of)) {
            (Some(Who::Named(_)), Some(program)) => {
                self.finds(&program, &Prepared::Misfits(how));
            }
            (Some(Who::Own), _) => self.failed.ours = Some(how),
            _ => {}
        }
    }

    fn works(&mut self) {
        match (self.who(), self.kept().and_then(command_of)) {
            (Some(Who::Named(_)), Some(program)) => {
                for found in self.found(&program) {
                    found.take_if(|found| found.misfit().is_some());
                }
            }
            (Some(Who::Own), _) => {
                self.failed.ours = None;
                self.preparation.ours_works();
            }
            _ => {}
        }
    }

    fn opens(&mut self) {
        self.failed = Failed::default();
        self.preparation.ours_works();
        self.preparation.guard_works();
        self.kept = None;
        let plain = self.settings.as_mut();
        if let Some(plain) = plain.filter(|known| known.named.contract == LockContract::Plain) {
            plain.found = None;
        }
        self.note = None;
        self.starts = 0;
    }

    fn told_misfits(&self) -> Vec<(LockProgram, String)> {
        let kept = self.kept();
        let only_ours = kept.is_none_or(|kept| kept.program.is_none());
        let misfit = |found: &Option<Prepared>| found.as_ref().and_then(Prepared::misfit).cloned();
        let theirs = self.kept.as_ref().and_then(|kept| misfit(&kept.found));
        let found_ours = misfit(&self.preparation.ours).filter(|_| only_ours);
        let ours = self.failed.ours.clone().or(found_ours);
        let ours = ours.filter(|_| kept.is_none_or(ours_may_come));
        let told = [(None, theirs), (Some(Who::Own), ours)];
        told.into_iter()
            .filter_map(|(who, how)| comes(who, kept).zip(how))
            .collect()
    }

    pub(super) fn is_unasked(&self) -> bool {
        self.says == Locking::Unsaid
    }

    pub(super) fn may(&self) -> MayLock {
        match self.locker.standing() {
            LockStanding::Others => MayLock::Anyone,
            LockStanding::Open if !self.locker.can_lock() => MayLock::Anyone,
            LockStanding::Open if self.is_unasked() => MayLock::WhileOpen,
            _ => MayLock::Only(
                self.running()
                    .and_then(|(_, program)| program.client.clone()),
            ),
        }
    }
}

impl<P: Programs> Life<P> {
    pub fn begins_with(&mut self, says: &Locking, slept: bool, server: &mut Server, now: Instant) {
        if slept {
            self.lock.says = says.clone();
            self.lock.names(says.block());
            self.slept(server, now);
        }
        self.locks_with(says, server, now);
    }

    pub fn locks_with(&mut self, says: &Locking, server: &mut Server, now: Instant) {
        self.follow_what_the_lock_heard(server, now);
        let standing = self.lock.locker.standing();
        let ours = !matches!(standing, LockStanding::Open | LockStanding::Others);
        let changed = self.lock.says != *says;
        if ours && changed {
            self.lock_says("the settings' `lock` line changed: that counts from the next lock on");
        }
        if changed {
            self.lock.says = says.clone();
            self.lock.unasked = Unasked::default();
            self.lock.names(says.block());
            self.lock_prepares_no_more(now);
        }
        self.lock.preparation.wanted |=
            changed || self.lock.found_a_trouble() || self.lock.is_unasked() || self.looks_failed();
        self.looks_go_unless_wanted(changed);
        self.monitors_go_unless_there();
        self.lock.refused = false;
        server.may_lock(self.lock.may());
        if !ours {
            self.lock_key_is_named(server);
        }
        self.lock_prepares(server, now);
    }

    pub fn lines(&self) -> Option<BorrowedFd<'_>> {
        self.lock.lines.waits()
    }

    pub fn display_away(&mut self, away: bool) {
        self.lock.locker.away(away);
        self.lock.elsewhere.away(away);
    }

    pub fn display_back(&mut self, server: &mut Server, now: Instant) {
        self.follow(server, now);
        self.display_away(false);
    }

    pub fn lock_noted(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lock.noted)
    }

    pub fn lock_asked(&mut self, server: &mut Server, now: Instant) -> Result<(), String> {
        self.locks_for("`bachctl lock` asked for it", server, now)
    }

    pub fn lock_check_asked(&mut self, server: &mut Server, now: Instant) -> Result<(), String> {
        self.follow_what_the_lock_heard(server, now);
        self.cannot_be_checked().map_or(Ok(()), Err)?;
        self.lock_says("`bachctl lock check` asks whether the next lock would work");
        self.lock.preparation.wanted = true;
        self.lock_prepares(server, now);
        Ok(())
    }

    pub fn lock_looks_changed(&mut self, server: &mut Server, now: Instant) {
        self.lock.preparation.wanted = true;
        self.lock_prepares(server, now);
    }

    pub fn lock_checked(&self) -> LockChecked {
        match self.cannot_be_checked() {
            Some(why) => LockChecked::Not(why),
            None if self.lock.preparation.asks() || self.looks_are_busy() => LockChecked::NotYet,
            None => LockChecked::Asked(self.who_was_asked()),
        }
    }

    fn cannot_be_checked(&self) -> Option<String> {
        match self.lock.locker.standing() {
            LockStanding::Open if self.lock.is_unasked() => None,
            LockStanding::Open => self.no_lock_by_itself(),
            _ => Some(control::LOCK_NOT_CHECKED.to_string()),
        }
    }

    fn no_lock_by_itself(&self) -> Option<String> {
        self.lock.why_not_by_itself().map(|why| why.says())
    }

    pub fn logind_locks(&mut self, server: &mut Server, now: Instant) {
        if let Err(why) = self.locks_for("logind asked for it", server, now)
            && self.lock.elsewhere.says_no(Word::Lock, now)
        {
            self.lock_says(&format!("logind asked to lock the session, but {why}"));
        }
    }

    pub fn logind_unlocks(&mut self, server: &mut Server, now: Instant) {
        if server.locked() && self.lock.elsewhere.says_no(Word::Unlock, now) {
            self.lock_says("logind asked to open the session, which only a lock program can do");
        }
    }

    pub fn asks_elsewhere(&mut self, now: Instant) -> Option<Ask> {
        self.lock.elsewhere.asks(now)
    }

    pub fn asks_elsewhere_at(&self) -> Option<Instant> {
        self.lock.elsewhere.due()
    }

    pub fn failed_elsewhere(&mut self, now: Instant) {
        self.lock.elsewhere.failed(now);
    }

    pub fn open_elsewhere(&mut self, round: u64, open: Vec<Login>) {
        self.lock.elsewhere.found(round, open);
    }

    pub fn locks_after(&self) -> Option<Duration> {
        let named = self.lock.named()?;
        minutes(named.after_minutes.unwrap_or(LOCK_AFTER_MINUTES))
    }

    pub fn apps_hold_the_lock_off(&self) -> bool {
        self.lock.named().is_none_or(Named::apps_hold_it_off)
    }

    pub fn is_unused(
        &mut self,
        unused: Duration,
        shown: Option<&[Spot]>,
        server: &mut Server,
        now: Instant,
    ) -> bool {
        if self.locks_after().is_none_or(|after| unused < after) {
            return false;
        }
        let shown = shown.filter(|_| self.apps_hold_the_lock_off());
        let held = shown.is_some_and(|shown| server.idle_check(now, shown));
        if !held {
            let _ = self.locks_for("nobody used the machine", server, now);
        }
        held
    }

    pub fn goes_dark(&mut self, server: &mut Server, now: Instant) {
        if self.locks_after().is_some() {
            let _ = self.locks_for("the screens go off", server, now);
        }
    }

    pub fn holds_the_lock(&self) -> bool {
        !matches!(
            self.lock.locker.standing(),
            LockStanding::Open | LockStanding::Others
        )
    }

    pub fn goes_to_sleep(&mut self, server: &mut Server, now: Instant) {
        self.locks_at_a_sleep("the machine goes to sleep", server, now);
    }

    pub fn woke(&mut self, server: &mut Server, now: Instant) {
        let acts = self.lock.locker.woke(self.time(now));
        self.lock_counts_a_sleep(acts, server, now);
    }

    pub fn slept(&mut self, server: &mut Server, now: Instant) {
        self.locks_at_a_sleep("the machine slept", server, now);
        self.woke(server, now);
    }

    fn locks_at_a_sleep(&mut self, why: &str, server: &mut Server, now: Instant) {
        self.follow_what_the_lock_heard(server, now);
        self.lock.bared = self
            .lock
            .bared
            .filter(|at| now.saturating_duration_since(*at) < SAME_SLEEP);
        let acts = self.lock.locker.sleeps(self.time(now));
        self.lock_counts_a_sleep(acts, server, now);
        if self.locks_for(why, server, now).is_err() && self.lock.is_unasked() {
            self.lock.unasked.sleeps_unlocked();
        }
    }

    pub fn a_monitor_is_uncovered(&mut self, uncovered: bool) {
        self.lock.uncovered = uncovered;
        let word = if uncovered { UNCOVERED } else { COVERED };
        let handed = |program: &&Program| program.client.is_some();
        for program in self.lock.runs.values().filter(handed) {
            if let Some(talk) = &program.talk {
                talk.says(word);
            }
        }
    }

    pub fn sleeps_wait(&mut self, wait: bool) {
        self.lock.unheld = !wait;
    }

    pub fn sleep_bared(&mut self, now: Instant) {
        if self.holds_the_lock() && self.lock.bared.replace(now).is_none() {
            self.lock_says(control::BARED);
        }
    }

    pub fn waits_for_its_lock(&self, server: &Server) -> bool {
        self.holds_the_lock() && server.locked() && server.lock_shown_since().is_none()
    }

    fn lock_counts_a_sleep(&mut self, acts: Vec<LockAct>, server: &mut Server, now: Instant) {
        self.lock_acts(acts, server, now);
        let sleep = self.lock.locker.sleep_number();
        let guard = self.lock.guard.as_mut();
        if guard.is_some_and(|guard| !guard.sleeps(sleep)) {
            let how = "does not read its line";
            self.guard_fails(how, how, server, now);
        }
    }

    pub(crate) fn locks_for(
        &mut self,
        why: &str,
        server: &mut Server,
        now: Instant,
    ) -> Result<(), String> {
        if server.locked() {
            return Ok(());
        }
        self.follow_what_the_lock_heard(server, now);
        if let Some(why) = self.no_lock_by_itself() {
            return Err(why);
        }
        if server.locks() {
            self.lock_starts(why, server, now);
        }
        Ok(())
    }

    fn lock_starts(&mut self, why: &str, server: &mut Server, now: Instant) {
        self.lock_begins(server, now);
        self.lock.elsewhere.locked(now);
        let acts = self.lock.locker.lock(self.time(now));
        self.lock_says(&format!("the session is locked: {why}"));
        self.lock_acts(acts, server, now);
    }

    fn follow_the_lock_key(&mut self, server: &mut Server) {
        let key = server.lock_key();
        self.lock.key = key;
        if std::mem::replace(&mut self.lock.said_key, key) == key {
            return;
        }
        if let Some(unusable) = key.unusable {
            let instead = key.used.map_or_else(
                || "only `bachctl lock` locks".to_string(),
                |used| format!("{used} locks instead"),
            );
            self.lock_says_named(
                format!("{unusable}: {instead}"),
                "the keyboard gives no usable lock key of the settings".to_string(),
            );
        }
    }

    pub fn lock_take_asked(&mut self, server: &mut Server, now: Instant) -> String {
        let why = "`bachctl lock take` asked for the lock program anew";
        if let Err(no) = self.lock_is_taken(None, why, server, now) {
            return control::unclear(no);
        }
        match self.lock.locker.standing() {
            LockStanding::Starting { who: Who::Own, .. } => {
                control::answered(control::OWN_LOCK_TAKEN)
            }
            LockStanding::Starting { .. } => control::answered(control::LOCK_TAKEN),
            _ if self.lock.locker.starts_after_the_sleep().is_some() => {
                control::answered(control::LOCK_TAKEN_LATER)
            }
            _ => control::failed(control::LOCK_NOT_STARTED),
        }
    }

    pub fn lock_take_by_hand_asked(
        &mut self,
        server: &mut Server,
        now: Instant,
    ) -> Result<(), &'static str> {
        let why = "`bachctl lock take` asks for the lock for a program run by hand";
        self.lock_is_taken(Some(Contract::Plain), why, server, now)
    }

    pub(crate) fn lock_is_taken(
        &mut self,
        by_hand: Option<Contract>,
        why: &str,
        server: &mut Server,
        now: Instant,
    ) -> Result<(), &'static str> {
        self.follow_the_lock(server, now);
        let others = self.lock.locker.standing() == LockStanding::Others;
        let taken = self.lock.locker.take(by_hand, self.time(now));
        let acts = taken.map_err(|no| match no {
            NotTaken::Open => control::NOT_LOCKED,
            NotTaken::NobodyToStart => control::NO_LOCK_TO_TAKE,
            NotTaken::NoStarter => control::NO_STARTER,
        })?;
        self.lock_begins(server, now);
        if others {
            server.takes_the_lock_away();
        }
        self.lock_says(why);
        self.lock_acts(acts, server, now);
        Ok(())
    }

    pub(crate) fn lock_comes_back_with(&mut self, what: &'static str) {
        self.lock.again = what;
    }

    pub(crate) fn kills_the_lock_program(&mut self) -> bool {
        let running = self.lock.running().filter(|(_, program)| !program.ended);
        let id = running.and_then(|(_, program)| program.id);
        id.zip(self.programs.as_mut())
            .is_some_and(|(id, programs)| programs.kill(id).is_ok())
    }

    pub fn lock_given(&mut self) -> Given {
        if let Some((_, theirs)) = self.lock.given.take() {
            return theirs.map_or_else(Given::Failed, Given::Over);
        }
        let launching = self.lock.launching.map(|(_, who)| who);
        let waits = [launching, self.lock.locker.starts_after_the_sleep()];
        if waits.iter().any(|who| matches!(who, Some(Who::ByHand(_)))) {
            return Given::NotYet;
        }
        Given::Nothing
    }

    pub fn lock_went_to(&mut self, runner: Box<dyn Runner>) {
        let process = runner.process();
        let running = self.lock.running().map(|(run, _)| run);
        if let Some(program) = running.and_then(|run| self.lock.runs.get_mut(&run)) {
            program.pid = Some(process);
            program.runner = Some(runner);
        }
        self.lock_says(&format!(
            "the lock was handed to a program run by hand, process {process}"
        ));
    }

    #[cfg(test)]
    pub fn who_works(&self) -> [bool; 3] {
        let locker = &self.lock.locker;
        let by = match locker.standing() {
            LockStanding::Open => self.lock.named(),
            _ => self.lock.kept(),
        };
        let ours_may_come = by.is_none_or(ours_may_come);
        let guard = locker.guard_works() || !ours_may_come;
        let ours = locker.own_works() || !guard || !ours_may_come;
        [locker.named_fits(), ours, guard]
    }

    #[cfg(test)]
    pub fn lock_flaw(&self) -> Option<bach_model::LockFlaw> {
        self.lock.locker.broken()
    }

    #[cfg(test)]
    pub fn lock_lets_a_runner_go_since(&self) -> Option<Instant> {
        self.lock.leaving.as_ref().map(Leaving::since)
    }

    #[cfg(test)]
    pub fn lock_start_that_waits(&self) -> Option<Run> {
        self.lock.launching.map(|(run, _)| run)
    }

    #[cfg(test)]
    pub fn no_connection_can_be_made(&mut self) {
        self.lock.connects = || Err("no room".to_string());
    }

    pub fn told_the_lock(&self) -> Vec<(&'static str, String)> {
        told_who_is_run_by_hand(&self.display, None, self.control.as_deref())
    }

    pub fn lock_help(&self, server: &Server, bachctl_is_heard: bool) -> Option<Help> {
        let nobody = match self.lock.locker.standing() {
            LockStanding::GaveUp => true,
            LockStanding::Others => server.locked_by() == Some(LockedBy::Left),
            _ => false,
        };
        (nobody && bachctl_is_heard).then(|| Help {
            take: match self.way_back() {
                WayBack::Take | WayBack::Own => Take::Again,
                WayBack::Another | WayBack::NoStarter => Take::Another,
            },
            reached: match self.leaves_the_console_keys() {
                true => Reached::OnAConsole,
                false => Reached::OverTheNetwork,
            },
        })
    }

    pub fn leaves_the_console_keys(&self) -> bool {
        let by = self.lock.kept().or(self.lock.named());
        by.is_none_or(Named::leaves_the_console_keys)
    }

    fn way_back(&self) -> WayBack {
        let named = self.lock.named();
        let works = match named.map(|named| (&named.program, named.contract)) {
            None | Some((None, _)) => self.lock.locker.own_works(),
            Some((Some(_), LockContract::Guarded)) => self.lock.locker.guard_works(),
            Some((Some(_), LockContract::Plain)) => true,
        };
        match named {
            _ if self.programs.is_none() => WayBack::NoStarter,
            _ if !works => WayBack::Another,
            Some(_) => WayBack::Take,
            None => WayBack::Own,
        }
    }

    pub fn lock_line(&self) -> String {
        match &self.lock.says {
            Locking::Unsaid => control::NO_LOCK_LINE.to_string(),
            Locking::Never => control::NEVER_LOCKS.to_string(),
            Locking::With(named) => match named.to_string() {
                line if line.len() > LINE_MOST => "too long to be shown here".to_string(),
                line => line,
            },
        }
    }

    pub fn does_not_lock(&self) -> Option<NoLock> {
        let open = self.lock.locker.standing() == LockStanding::Open;
        self.lock.why_not_by_itself().filter(|_| open)
    }

    pub fn lock_status(&self, now: Instant) -> Option<LockStatus> {
        let lock = &self.lock;
        let state = match lock.locker.standing() {
            LockStanding::Others => return None,
            LockStanding::Open if lock.settings.is_none() => return None,
            LockStanding::Open => LockState::Ready,
            LockStanding::Waiting { at, .. }
                if at <= self.time(now) && lock.locker.starts_after_the_sleep().is_some() =>
            {
                LockState::AfterTheSleep
            }
            LockStanding::Waiting { at, .. } => LockState::Waiting {
                in_ms: at.0.saturating_sub(self.time(now).0),
            },
            LockStanding::Starting { .. } => LockState::Starting,
            LockStanding::Held { .. } => LockState::Held,
            LockStanding::GaveUp => LockState::GaveUp,
        };
        let (named, kept) = (lock.named(), lock.kept());
        let known = match state {
            LockState::Ready => &lock.settings,
            _ => &lock.kept,
        };
        let by = known.as_ref().map(|known| &known.named);
        let ours_is_named = by.is_some_and(|by| by.program.is_none());
        let theirs = known.as_ref().and_then(|known| known.found.as_ref());
        let ours = lock.preparation.ours.as_ref();
        let by_hand = matches!(lock.who(), Some(Who::ByHand(_)));
        let program = match state {
            LockState::Ready => comes(lock.locker.next_lock(), named),
            _ if by_hand => comes(lock.locker.follows(), kept),
            _ => comes(lock.who(), kept),
        };
        let guard = lock.found_of_the_guard();
        let guard = guard.filter(|_| by.is_none_or(ours_may_come));
        let ours_comes = matches!(program, Some(LockProgram::StandsInFor(_)));
        let (guard, only_for_ours) = match by {
            Some(by) if checks_by_itself(by) && !ours_comes => (None, guard),
            _ => (guard, None),
        };
        let next = comes(None, named).filter(|_| {
            state != LockState::Ready
                && named.map(|named| &named.program) != kept.map(|kept| &kept.program)
        });
        Some(LockStatus {
            state,
            program,
            misfits: match state {
                LockState::Ready => Vec::new(),
                _ => lock.told_misfits(),
            },
            guard,
            by_hand,
            process: lock.running().and_then(|(_, program)| program.process()),
            left: lock.locker.left(),
            key: lock.key.used.map(|key| key.to_string()),
            after: self.locks_after(),
            no_app_holds: !self.apps_hold_the_lock_off(),
            no_key: lock.key.unusable.map(|key| key.to_string()),
            back: self.way_back(),
            next,
            prepared: if ours_is_named { ours } else { theirs }.cloned(),
            stands_in: with_its_guard(ours.cloned(), only_for_ours)
                .filter(|_| !ours_is_named && by.is_some_and(ours_may_come)),
            unasked: lock.is_unasked(),
            bared: lock.bared.is_some(),
            unheld: lock.unheld,
            elsewhere: lock.elsewhere.open().to_vec(),
        })
    }

    pub(super) fn follow_the_lock(&mut self, server: &mut Server, now: Instant) {
        self.follow_what_the_lock_heard(server, now);
        self.follow_the_lock_key(server);
        if !server.locked() {
            self.lock.elsewhere.opened();
        }
        self.lock_prepares(server, now);
    }

    fn follow_what_the_lock_heard(&mut self, server: &mut Server, now: Instant) {
        self.lock_hears_its_lines(server, now);
        let at = self.time(now);
        let news = server.lock_news();
        match (self.lock.locker.standing(), server.locked()) {
            (LockStanding::Open, true) if news.key && self.lock.locker.can_lock() => {
                self.lock_starts("the lock key was pressed", server, now);
            }
            (LockStanding::Open, true) => {
                self.lock_says("a lock program locked the session");
                self.lock.unasked.owes = false;
                let acts = self.lock.locker.others_locked();
                self.lock_acts(acts, server, now);
            }
            (LockStanding::Others, false) => {
                self.lock_says("the lock program opened the session");
                self.lock.locker.others_opened();
                self.lock.preparation.wanted = true;
            }
            _ => {}
        }
        if news.refused && !std::mem::replace(&mut self.lock.refused, true) {
            self.lock_says("a program asked for the lock and was refused: only the lock program that Bach starts by itself gets it, and `bachctl lock` starts that one");
        }
        if let Some((run, client, guarded)) = self.lock_client() {
            if news.typed.as_ref() == Some(&client) {
                self.lock.locker.keyed();
            }
            let holds = news.holder.as_ref() == Some(&client);
            if holds && self.lock.locker.asks(run, at) {
                self.lock.works();
                self.lock_says("the lock program has the lock");
            }
            let asks_to_open = news.asks_to_open.as_ref() == Some(&client);
            if asks_to_open && guarded {
                let how = "asked to open the session, which only the guard can do";
                self.lock_lost(run, Failure::Gone, how, server, now);
            } else if asks_to_open {
                let down = !server.no_key_is_down();
                let acts = self.lock.locker.says_yes(Yes::Program(run), down, at);
                self.lock_acts(acts, server, now);
            } else if !holds
                && server.connected(&client)
                && matches!(self.lock.locker.standing(), LockStanding::Held { .. })
                && !self.lock.locker.is_opening()
            {
                let how = "gave the lock back without opening";
                self.lock_lost(run, Failure::Gone, how, server, now);
            }
        }
        for run in self.lock_cut_off(server) {
            let how = "closed its connection";
            self.lock_lost(run, Failure::Gone, how, server, now);
        }
        if news.emergency {
            self.lock_emergency(server, now);
        }
        if self.lock.locker.is_opening() && server.no_key_is_down() {
            let acts = self.lock.locker.keys_up(at);
            self.lock_acts(acts, server, now);
        }
        server.may_lock(self.lock.may());
    }

    pub(super) fn tick_the_lock(&mut self, server: &mut Server, now: Instant) {
        self.lock.ending.retain(|_, until| *until > now);
        if self
            .lock
            .leaving
            .as_mut()
            .is_some_and(|leaving| leaving.is_over(now))
        {
            self.lock.leaving = None;
        }
        self.lock_hears_its_lines(server, now);
        self.lock_goes_on(server, now);
        self.lock.preparation.wanted |= self.lock.looks_again(now);
        self.lock_prepares(server, now);
        let starting = match self.lock.locker.standing() {
            LockStanding::Starting { run, .. } => Some(run),
            _ => None,
        };
        let acts = self.lock.locker.tick(self.time(now));
        if starting.is_some_and(|run| acts.contains(&LockAct::End(run))) {
            self.lock_says("the lock program did not ask for the lock within 10 s and is ended");
        }
        self.lock_acts(acts, server, now);
    }

    pub(super) fn lock_runs(&self, id: u64) -> bool {
        self.lock_run(id).is_some() || self.guard_run(id).is_some()
    }

    pub(super) fn lock_started(&mut self, id: u64, pid: u32, server: &mut Server, now: Instant) {
        if self.lock_preparing_runs(id, now) {
            return;
        }
        let mut runs = self.lock.runs.values_mut();
        if let Some(program) = runs.find(|program| program.id == Some(id)) {
            program.pid = Some(pid);
            if let Some(talk) = &mut program.talk {
                talk.runs(now);
            }
            self.lock_says(&format!("the lock program runs as process {pid}"));
        } else if let Some(guard) = self.lock.guard.as_mut().filter(|guard| guard.id == id) {
            guard.runs();
            let run = guard.run;
            self.lock_says(&format!("the guard of the lock runs as process {pid}"));
            self.guard_works(run, server, now);
        }
    }

    pub(super) fn lock_not_started(
        &mut self,
        id: u64,
        why: &str,
        server: &mut Server,
        now: Instant,
    ) {
        if self.lock_preparing_failed(id, why, server, now) {
            return;
        }
        if self.lock.preparation.has_ended(id) {
            self.lock_prepares(server, now);
            return;
        }
        if self.guard_run(id).is_some() {
            self.guard_is_gone(id, server, now);
            let how = could_not_start(why);
            self.lock.failed.guard = Some(how.clone());
            let tells = Locker::guard_cannot_start;
            self.guard_is_lost(tells, [&how, "could not start"], server, now);
            return;
        }
        let run = self.lock_run(id);
        if run.is_none() && !self.lock.ending.contains_key(&id) {
            return;
        }
        if self.lock.lost == Some(id) {
            self.lock.lost = None;
        }
        self.lock_says_named(
            format!("the lock program could not start: {why}"),
            "the lock program could not start".to_string(),
        );
        let Some(run) = run else {
            self.lock_is_rid_of(id, server, now);
            return;
        };
        if let Some(program) = self.lock.runs.get_mut(&run) {
            program.ended = true;
        }
        self.lock.does_not_fit(run, could_not_start(why));
        self.lock_fails(run, Failure::Misfit, server, now);
    }

    pub(super) fn lock_ended(
        &mut self,
        id: u64,
        how: starter::Ending,
        server: &mut Server,
        now: Instant,
    ) {
        self.lock_hears_who_prepares(server, now);
        let how = ended(how);
        if self.guard_run(id).is_some() {
            self.guard_is_gone(id, server, now);
            self.guard_fails("ended", "ended", server, now);
        }
        if self.lock.lost_guard.take_if(|lost| *lost == id).is_some() {
            self.lock_says(&format!("how the guard of the lock ended: {how}"));
        }
        let mut runs = self.lock.runs.values_mut();
        if let Some(program) = runs.find(|program| program.id == Some(id)) {
            program.ended = true;
            program.pid = None;
        }
        if self.lock.lost == Some(id) {
            self.lock.lost = None;
            self.lock_says(&format!("how the lock program ended: {how}"));
        } else if self.lock_runs(id) {
            self.lock_says(&format!(
                "the process that Bach started as the lock program ended ({how}), and another one holds its connection: Bach goes on with that one"
            ));
        }
        self.lock_is_rid_of(id, server, now);
    }

    fn lock_is_rid_of(&mut self, id: u64, server: &mut Server, now: Instant) {
        if self.lock.preparation.has_ended(id) {
            self.lock_prepares(server, now);
        }
        if self.lock.ending.remove(&id).is_some() {
            self.lock_goes_on(server, now);
        }
    }

    fn lock_goes_on(&mut self, server: &mut Server, now: Instant) {
        let acts = self.lock_launches(server, now);
        self.lock_acts(acts, server, now);
    }

    pub(super) fn lock_loses_the_starter(&mut self, server: &mut Server, now: Instant) {
        let acts = self.lock.locker.starter_gone();
        self.lock.ending.clear();
        self.lock.preparation.stops();
        self.looks_go_unless_wanted(true);
        self.lock_acts(acts, server, now);
        self.lock_goes_on(server, now);
        self.lock.unasked.looks_anew();
        self.lock_decides(server, now);
    }

    pub(super) fn lock_stops(&mut self, server: &mut Server) {
        self.lock_prepares_no_more(self.started);
        let guard = self.lock.guard.as_ref().map(|guard| guard.run);
        let runs: Vec<Run> = self.lock.runs.keys().copied().chain(guard).collect();
        for run in runs {
            self.lock_ends(run, server, self.started);
        }
    }

    fn lock_begins(&mut self, server: &mut Server, now: Instant) {
        self.lock_prepares_no_more(now);
        self.lock.preparation.wanted = true;
        self.lock.kept.clone_from(&self.lock.settings);
        self.lock_is_over(server);
    }

    fn lock_is_over(&mut self, server: &mut Server) {
        self.lock.refused = false;
        self.lock.exhausted = false;
        self.lock_key_is_named(server);
    }

    pub(super) fn lock_key_is_named(&mut self, server: &mut Server) {
        server.lock_key_is(self.lock.named().map(|named| named.key));
        self.lock.key = server.lock_key();
    }

    fn lock_client(&self) -> Option<(Run, ClientId, bool)> {
        let (run, program) = self.lock.running()?;
        Some((run, program.client.clone()?, program.talk.is_some()))
    }

    fn lock_run(&self, id: u64) -> Option<Run> {
        let mut runs = self.lock.runs.iter();
        runs.find(|(_, program)| program.id == Some(id))
            .map(|(run, _)| *run)
    }

    fn lock_cut_off(&self, server: &Server) -> Vec<Run> {
        let starting = match self.lock.locker.standing() {
            LockStanding::Starting { run, .. } if self.programs.is_some() => Some(run),
            _ => None,
        };
        let runs = self.lock.runs.iter();
        runs.filter(|(run, program)| {
            let waits = starting == Some(**run) && program.waits_for_the_starter();
            let client = program.client.as_ref();
            !waits && client.is_some_and(|client| !server.connected(client))
        })
        .map(|(run, _)| *run)
        .collect()
    }

    fn lock_lost(
        &mut self,
        run: Run,
        failure: Failure,
        how: &str,
        server: &mut Server,
        now: Instant,
    ) {
        let runs = self.lock.running().is_some_and(|(alive, _)| alive == run);
        if runs && !self.lock.locker.is_opening() {
            self.lock.lost = self.lock.runs.get(&run).and_then(|program| program.id);
            let says = |how: &str| format!("the lock program {how}: the session stays locked");
            let noted = match failure {
                Failure::Misfit => "does not fit its contract",
                Failure::Gone => how,
            };
            self.lock_says_named(says(how), says(noted));
        }
        self.lock_fails(run, failure, server, now);
    }

    fn lock_fails(&mut self, run: Run, failure: Failure, server: &mut Server, now: Instant) {
        let acts = self.lock.locker.ended(run, failure, self.time(now));
        self.lock_acts(acts, server, now);
    }

    fn lock_emergency(&mut self, server: &mut Server, now: Instant) {
        if self.lock.launching.is_some() {
            return;
        }
        let acts = self.lock.locker.emergency(self.time(now));
        if !acts.is_empty() {
            self.lock_says("the emergency key starts the lock program anew");
        } else if server.locked() && !std::mem::replace(&mut self.lock.exhausted, true) {
            self.lock_says("the emergency key does nothing at the lock: no start is left");
        }
        self.lock_acts(acts, server, now);
    }

    pub(super) fn lock_acts(&mut self, acts: Vec<LockAct>, server: &mut Server, now: Instant) {
        let mut queue: VecDeque<LockAct> = acts.into();
        while let Some(act) = queue.pop_front() {
            match act {
                LockAct::End(run) => self.lock_ends(run, server, now),
                LockAct::Start(run, who) => {
                    self.lock.launching = Some((run, who));
                    queue.extend(self.lock_launches(server, now));
                }
                LockAct::StartGuard(run) => self.lock.launching_guard = Some(run),
                LockAct::Open => {
                    server.opens();
                    self.lock_is_over(server);
                    self.lock.opens();
                    self.lock_says(if self.lock.guard.is_some() {
                        "the password was right: the guard opened the session"
                    } else {
                        "the lock program opened the session"
                    });
                }
            }
        }
        server.may_lock(self.lock.may());
        let standing = self.lock.locker.standing();
        if std::mem::replace(&mut self.lock.seen, standing) == standing {
            return;
        }
        match standing {
            LockStanding::Waiting { at, who, .. } if at > self.time(now) => {
                let seconds = at.0.saturating_sub(self.time(now).0).div_ceil(1_000);
                let comes = match who {
                    Who::Own => format!("{OWN_LOCK} starts"),
                    _ => "the lock program is started again".to_string(),
                };
                self.lock_says(&format!("{comes} in {seconds} s"));
            }
            LockStanding::GaveUp => {
                let (lacks, back) = match self.way_back() {
                    WayBack::Take => (
                        "no start of the lock program is left",
                        format!("{} starts it anew", self.lock.again),
                    ),
                    WayBack::Own => (
                        "no start of the lock program is left",
                        "`bachctl lock take` starts Bach's own lock".to_string(),
                    ),
                    WayBack::Another => (
                        "no start of the lock program is left",
                        "`bachctl lock take PROGRAM` brings one in".to_string(),
                    ),
                    WayBack::NoStarter => (
                        "Bach can start no lock program any more",
                        "`bachctl lock take PROGRAM` brings one in".to_string(),
                    ),
                };
                self.lock_says(&format!("{lacks}: the session stays locked until {back}"));
            }
            _ => {}
        }
    }

    fn lock_ends(&mut self, run: Run, server: &mut Server, now: Instant) {
        self.lock.launching = self.lock.launching.filter(|(waits, _)| *waits != run);
        self.lock.launching_guard = self.lock.launching_guard.filter(|waits| *waits != run);
        self.guard_ends(run, now);
        let Some(program) = self.lock.runs.remove(&run) else {
            return;
        };
        if let Some(guard) = &mut self.lock.guard {
            guard.forgets(program.number);
        }
        if let Some(client) = &program.client {
            if server.lock_holder().as_ref() == Some(client) {
                server.takes_the_lock_away();
            }
            server.let_go(client);
        }
        self.lock.given = self.lock.given.take().filter(|(given, _)| *given != run);
        if let Some(runner) = program.runner {
            self.lock.leaving = Leaving::after(runner, now);
        }
        let Some(id) = program.id else {
            return;
        };
        if !program.ended && self.programs.is_some() {
            self.lock.ending.insert(id, now + ENDED_WITHIN);
        }
        self.end_program(id, now);
    }

    fn lock_launches(&mut self, server: &mut Server, now: Instant) -> Vec<LockAct> {
        if !self.lock.ending.is_empty() || self.lock.leaving.is_some() {
            return Vec::new();
        }
        if let Some(run) = self.lock.launching_guard.take()
            && let Err(why) = self.guard_launch(run, now)
        {
            self.lock_says_named(
                format!("cannot start the guard of the lock: {why}"),
                "cannot start the guard of the lock".to_string(),
            );
            self.lock.failed.guard = Some(could_not_start(&why));
            return self.lock.locker.guard_cannot_start(run, self.time(now));
        }
        let Some((run, who)) = self.lock.launching.take() else {
            return Vec::new();
        };
        let due = matches!(
            self.lock.locker.standing(),
            LockStanding::Starting { run: starting, .. } if starting == run
        );
        if !due {
            return Vec::new();
        }
        let at = self.time(now);
        self.lock.starts = self.lock.starts.saturating_add(1);
        let launched = match who {
            Who::ByHand(_) => self.lock_gives(run, server),
            Who::Named(Contract::Plain) => self.lock_launch(server),
            Who::Named(Contract::Guarded) | Who::Own => self.lock_launch_guarded(who, now),
        };
        match launched {
            Ok(program) => {
                self.lock.runs.insert(run, program);
                self.lock.locker.launched(run, at);
                Vec::new()
            }
            Err(why) => {
                self.lock_says_named(
                    format!("cannot start the lock program: {why}"),
                    "cannot start the lock program".to_string(),
                );
                if matches!(who, Who::ByHand(_)) {
                    self.lock.given = Some((run, Err(why)));
                }
                self.lock.locker.ended(run, Failure::Gone, at)
            }
        }
    }

    fn lock_gives(&mut self, run: Run, server: &mut Server) -> Result<Program, String> {
        let (ours, theirs) = (self.lock.connects)()?;
        let client = server.welcome_lock_program(ours)?;
        self.lock.given = Some((run, Ok(theirs.into())));
        Ok(Program {
            id: None,
            number: self.lock.starts,
            client: Some(client),
            talk: None,
            pid: None,
            ended: true,
            runner: None,
        })
    }

    fn lock_launch(&mut self, server: &mut Server) -> Result<Program, String> {
        let command = self
            .lock
            .kept()
            .and_then(|kept| kept.program.clone())
            .ok_or("the settings named no lock program")?;
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (ours, theirs) = (self.lock.connects)()?;
        let client = server.welcome_lock_program(ours)?;
        let args: Vec<&str> = command.args.iter().map(String::as_str).collect();
        let started = programs.start(
            &command.program,
            &args,
            &told(&self.display, None, self.control.as_deref()),
            Some((
                HandedAs::Variable("WAYLAND_SOCKET".to_string()),
                theirs.as_fd(),
            )),
            true,
        );
        match started {
            Ok(id) => {
                self.lock_says_named(
                    format!("starting the lock program `{}`", command.program),
                    "starting the lock program".to_string(),
                );
                Ok(Program {
                    id: Some(id),
                    number: self.lock.starts,
                    client: Some(client),
                    talk: None,
                    pid: None,
                    ended: false,
                    runner: None,
                })
            }
            Err(trouble) => {
                server.let_go(&client);
                Err(troubled(&trouble))
            }
        }
    }

    fn lock_launch_guarded(&mut self, who: Who, now: Instant) -> Result<Program, String> {
        let kept = self.lock.kept();
        let theirs = kept.and_then(|kept| kept.program.as_ref());
        let named = theirs.filter(|_| who != Who::Own);
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (talk, line) = Talk::new(&LOCKS, &self.lock.lines, now)?;
        let started = guarded::starts(&LOCKS, programs, named, self.control.as_deref(), &line);
        let id = started.map_err(|trouble| troubled(&trouble))?;
        let (shown, noted) = match (named, theirs) {
            (Some(named), _) => (
                format!("starting the lock program `{}`", named.program),
                "starting the lock program".to_string(),
            ),
            (None, None) => {
                let says = format!("starting {OWN_LOCK}");
                (says.clone(), says)
            }
            (None, Some(theirs)) => {
                let says = format!("starting {OWN_LOCK}, which stands in for the lock program");
                (format!("{says} `{}`", theirs.program), says)
            }
        };
        self.lock_says_named(shown, noted);
        Ok(Program {
            id: Some(id),
            number: self.lock.starts,
            client: None,
            talk: Some(talk),
            pid: None,
            ended: false,
            runner: None,
        })
    }

    fn lock_hears_its_lines(&mut self, server: &mut Server, now: Instant) {
        self.lock_hears_the_guard(server, now);
        self.lock_hears_who_prepares(server, now);
        let runs: Vec<Run> = self.lock.runs.keys().copied().collect();
        for run in runs {
            loop {
                let program = self.lock.runs.get_mut(&run);
                let talk = program.and_then(|program| program.talk.as_mut());
                match talk.and_then(|talk| talk.hears(now)) {
                    None => break,
                    Some(guarded::News::Speaks) => {
                        if let Err(why) = self.lock_is_handed_over(run, server) {
                            let how = format!("could not be given the lock: {why}");
                            self.lock_lost(run, Failure::Gone, &how, server, now);
                        }
                    }
                    Some(guarded::News::Asks(_)) => {
                        let how = guarded::UNKNOWN_WORD;
                        self.lock_lost(run, Failure::Gone, how, server, now);
                        self.lock_ends(run, server, now);
                        break;
                    }
                    Some(guarded::News::Fails(failure, how)) => {
                        if failure == Failure::Misfit {
                            self.lock.does_not_fit(run, how.clone());
                        }
                        self.lock_lost(run, failure, &how, server, now);
                        self.lock_ends(run, server, now);
                        break;
                    }
                }
            }
        }
    }

    fn lock_is_handed_over(&mut self, run: Run, server: &mut Server) -> Result<(), String> {
        let (ours, theirs) = (self.lock.connects)()?;
        let (for_guard, for_program) = lines::pair()?;
        let program = self.lock.runs.get_mut(&run).ok_or("it is gone")?;
        let talk = program.talk.as_ref().ok_or("it has no line")?;
        let client = server.welcome_lock_program(ours)?;
        program.client = Some(client);
        let word = format!("lock {}", program.number);
        if !talk.starts(&word, &theirs, &for_program) {
            return Err("its line is full".to_string());
        }
        if self.lock.uncovered {
            talk.says(UNCOVERED);
        }
        let guard = self.lock.guard.as_mut().ok_or("the guard is gone")?;
        if !guard.gets(program.number, for_guard) {
            return Err("the guard's line is full".to_string());
        }
        server.may_lock(self.lock.may());
        Ok(())
    }

    fn lock_hears_the_guard(&mut self, server: &mut Server, now: Instant) {
        while let Some((run, news)) = self.guard_news(now) {
            match news {
                News::Here => {
                    self.guard_works(run, server, now);
                    let locker = &self.lock.locker;
                    let (lock, sleep) = (locker.lock_number(), locker.sleep_number());
                    let note = self.lock.note.as_deref();
                    let guard = self.lock.guard.as_mut();
                    if !guard.is_some_and(|guard| guard.locks(lock, sleep, note)) {
                        let how = "does not read its line";
                        self.guard_fails(how, how, server, now);
                    }
                }
                News::Says(Says::Note(note)) => self.lock.note = Some(note),
                News::Says(Says::Yes { lock, sleep }) => {
                    let down = !server.no_key_is_down();
                    let yes = Yes::Guard { run, lock, sleep };
                    let acts = self.lock.locker.says_yes(yes, down, self.time(now));
                    if acts.is_empty() && !self.lock.locker.is_opening() {
                        self.lock_says("the password was right, but the display was not Bach's own or the machine had slept meanwhile: the session stays locked");
                    }
                    self.lock_acts(acts, server, now);
                }
                News::Says(Says::Broken { program, how }) => {
                    let running = self.lock.running();
                    let broke = running.filter(|(_, running)| running.number == program);
                    if let Some(run) = broke.map(|(run, _)| run) {
                        let how = format!("broke its contract with the guard ({how})");
                        self.lock_lost(run, Failure::Gone, &how, server, now);
                    }
                }
                News::Fails(how) => self.guard_fails(&how, &how, server, now),
            }
        }
    }

    fn guard_news(&mut self, now: Instant) -> Option<(Run, News<Says>)> {
        let guard = self.lock.guard.as_mut()?;
        guard.hears(now).map(|news| (guard.run, news))
    }

    fn guard_run(&self, id: u64) -> Option<Run> {
        let guard = self.lock.guard.as_ref();
        guard.filter(|guard| guard.id == id).map(|guard| guard.run)
    }

    fn guard_launch(&mut self, run: Run, now: Instant) -> Result<(), String> {
        if self.lock.locker.guard() != Some(run) {
            return Ok(());
        }
        let programs = self.programs.as_mut().ok_or("the starter is not running")?;
        let (line, theirs) = guard::line(&self.lock.lines)?;
        let started = programs.start_helper(Helper::Guard, theirs.as_fd());
        let id = started.map_err(|trouble| troubled(&trouble))?;
        self.lock.guard = Some(Guard::new(run, id, line, guard::read, now));
        Ok(())
    }

    fn guard_works(&mut self, run: Run, server: &mut Server, now: Instant) {
        self.lock.failed.guard = None;
        let acts = self.lock.locker.guard_runs(run);
        self.lock_acts(acts, server, now);
    }

    fn guard_is_gone(&mut self, id: u64, server: &mut Server, now: Instant) {
        self.lock_hears_the_guard(server, now);
        if let Some(guard) = self.lock.guard.as_mut().filter(|guard| guard.id == id) {
            guard.ended = true;
        }
    }

    fn guard_fails(&mut self, shown: &str, noted: &str, server: &mut Server, now: Instant) {
        self.guard_is_lost(Locker::guard_ended, [shown, noted], server, now);
    }

    fn guard_is_lost(
        &mut self,
        tells: fn(&mut Locker, Run, Time) -> Vec<LockAct>,
        [shown, noted]: [&str; 2],
        server: &mut Server,
        now: Instant,
    ) {
        let Some(guard) = self.lock.guard.as_ref() else {
            return;
        };
        let run = guard.run;
        self.lock.lost_guard = Some(guard.id);
        let says = |how: &str| format!("the guard of the lock {how}: the session stays locked");
        self.lock_says_named(says(shown), says(noted));
        let at = self.time(now);
        let acts = tells(&mut self.lock.locker, run, at);
        self.lock_acts(acts, server, now);
        self.guard_ends(run, now);
    }

    fn guard_ends(&mut self, run: Run, now: Instant) {
        let Some(guard) = self.lock.guard.take_if(|guard| guard.run == run) else {
            return;
        };
        let id = guard.id;
        if !guard.ended && self.programs.is_some() {
            self.lock.ending.insert(id, now + ENDED_WITHIN);
        }
        if let Some(note) = guard.last_note()
            && self.lock.locker.is_locked()
        {
            self.lock.note = Some(note);
        }
        self.end_program(id, now);
    }

    pub(super) fn lock_says(&mut self, text: &str) {
        self.lock_says_named(text.to_string(), text.to_string());
    }

    pub(super) fn lock_says_named(&mut self, shown: String, noted: String) {
        if self.said.len() < SAID_MOST {
            self.said.push(shown);
        }
        if self.lock.noted.len() < SAID_MOST {
            self.lock.noted.push(noted);
        }
    }
}

fn comes(who: Option<Who>, named: Option<&Named>) -> Option<LockProgram> {
    match (who, named.map(|named| named.program.as_ref())) {
        (_, Some(None)) | (Some(Who::Own), None) => Some(LockProgram::Own),
        (Some(Who::Own), Some(Some(theirs))) => Some(LockProgram::StandsInFor(theirs.shown())),
        (_, Some(Some(theirs))) => Some(LockProgram::Named(theirs.shown())),
        (_, None) => None,
    }
}

pub(super) fn command_of(named: &Named) -> Option<LockCommand> {
    let program = named.program.as_ref()?;
    let words = std::iter::once(&program.program).chain(&program.args);
    Some(LockCommand {
        command: words.cloned().collect(),
        contract: match named.contract {
            LockContract::Plain => Contract::Plain,
            LockContract::Guarded => Contract::Guarded,
        },
    })
}

pub(super) fn could_not_start(why: &str) -> String {
    format!("could not start: {why}")
}

fn with_its_guard(ours: Option<Prepared>, guard: Option<Prepared>) -> Option<Prepared> {
    match (ours, guard) {
        (_, Some(Prepared::Misfits(how))) => {
            let how = format!("needs {OWN_GUARD}, which {how}");
            Some(Prepared::Misfits(how))
        }
        (Some(Prepared::Fits(mut troubles)), Some(Prepared::Fits(more))) => {
            troubles.extend(more);
            Some(Prepared::Fits(troubles))
        }
        (ours, _) => ours,
    }
}

pub(super) fn checks_by_itself(named: &Named) -> bool {
    named.program.is_some() && named.contract == LockContract::Plain
}

pub(super) fn ours_may_come(named: &Named) -> bool {
    named.program.is_none() || named.contract == LockContract::Guarded || named.fallback
}

pub(super) fn ours_may_follow(named: &Named) -> bool {
    ours_may_come(named) && named.restarts != Some(0)
}

fn minutes(minutes: u64) -> Option<Duration> {
    (minutes > 0).then(|| Duration::from_secs(minutes.saturating_mul(60)))
}

fn rules_of(named: &Named) -> LockRules {
    LockRules {
        program: command_of(named),
        fallback: named.fallback,
        restarts: named
            .restarts
            .and_then(|restarts| usize::try_from(restarts).ok())
            .unwrap_or(RESTARTS),
    }
}

fn lock_connection() -> Result<(UnixStream, UnixStream), String> {
    UnixStream::pair()
        .map_err(|error| format!("cannot make the lock program's connection: {error}"))
}

#[cfg(test)]
mod tests {
    use bach_config::{HeldOffBy, LOCK_KEY};

    use super::*;

    #[test]
    fn the_template_of_the_settings_file_shows_the_lock_as_it_is_without_its_lines() {
        let shown = crate::settings::template().lock;
        let shown = shown.block().unwrap();
        assert_eq!(shown.key, LOCK_KEY);
        assert_eq!(shown.after_minutes, Some(LOCK_AFTER_MINUTES));
        assert_eq!(shown.held_off_by, Some(HeldOffBy::AnyApp));
        assert_eq!(shown.restarts, u64::try_from(RESTARTS).ok());
        assert_eq!(shown.console_keys, Some(true));
    }
}

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_config::wm::{ALT, Chord, SUPER};
use bach_config::{Command, Keyboard, LOCK_KEY, Lock, Locking};
use bach_model::DeviceId;

use super::guards::{End, comes, guard, joins, line as line_to, own, prepares, program};
use super::hands::Hand;
use super::life::runner::Runner;
use super::life::{Given, Life};
use super::lives::{Fake, line};
use super::lock::LockedBy;
use super::locking::{FINISHED, KEY, LOCKED, Locker, keys_heard, locking, spot};
use super::wire::hears_all;
use super::*;
use crate::control::{self, LockProgram, LockState, LockStatus, NoLock, Prepared, WayBack};
use crate::padlock::{Help, Reached, Take};
use crate::starter::{Ending as Exit, GUARD, HandedAs, Heard as Told};

pub(super) const ENTER: u32 = 28;
pub(super) const EMERGENCY: [u32; 4] = [29, 56, 42, ENTER];
const L: u32 = 38;
pub(super) const LOCKS: [u32; 4] = [29, 56, 42, L];
const PAUSE: u32 = 119;
const AGAIN: Help = Help {
    take: Take::Again,
    reached: Reached::OnAConsole,
};
const ANOTHER: Help = Help {
    take: Take::Another,
    ..AGAIN
};

pub(super) fn block(program: &str, restarts: Option<u64>) -> Lock {
    Lock {
        program: line(program),
        key: LOCK_KEY,
        after_minutes: None,
        held_off_by: None,
        restarts,
        console_keys: None,
        show_on_login: false,
    }
}

#[derive(Clone, Default)]
pub(super) struct Hired(Rc<RefCell<(bool, Vec<&'static str>)>>);

impl Hired {
    pub(super) fn ends(&self) {
        self.0.borrow_mut().0 = true;
    }

    pub(super) fn heard(&self) -> Vec<&'static str> {
        self.0.borrow().1.clone()
    }
}

impl Runner for Hired {
    fn process(&self) -> u32 {
        77
    }

    fn has_ended(&self) -> bool {
        self.0.borrow().0
    }

    fn is_to_end(&self) {
        self.0.borrow_mut().1.push("TERM");
    }

    fn is_killed(&self) {
        self.0.borrow_mut().1.push("KILL");
    }
}

pub(super) struct Bench {
    pub(super) server: Server,
    pub(super) life: Life<Fake>,
    pub(super) fake: Fake,
    at: Instant,
    pub(super) app: Hand,
    said: Vec<String>,
    noted: Vec<String>,
    lingers: fn(&str) -> bool,
    seen_ending: BTreeSet<u64>,
    guard: Option<End>,
    number: String,
}

pub(super) struct Shown {
    locker: Locker,
    talk: End,
}

impl Deref for Shown {
    type Target = Locker;

    fn deref(&self) -> &Locker {
        &self.locker
    }
}

impl DerefMut for Shown {
    fn deref_mut(&mut self) -> &mut Locker {
        &mut self.locker
    }
}

pub(super) fn no_lock() -> String {
    NoLock::Because(control::LOCK_NONE.to_string()).says()
}

pub(super) fn says(lock: Option<Lock>) -> Locking {
    lock.map_or(Locking::Never, Locking::With)
}

impl Bench {
    pub(super) fn new(lock: Option<Lock>) -> Bench {
        let named = |lock: &Lock| usize::from(lock.program.is_some());
        let asked = lock.as_ref().map_or(0, |lock| 1 + named(lock));
        let mut bench = Bench::fresh(lock);
        for index in 0..asked {
            prepares(&mut bench, index, 0);
        }
        bench.forgets();
        bench
    }

    pub(super) fn without_ours(lock: Option<Lock>) -> Bench {
        let mut bench = Bench::fresh(Some(own(None)));
        let why = "no such file".to_string();
        bench.told(Told::Failed { id: 1, why }, 0);
        let named = lock.is_some();
        bench.settings(lock, 0);
        if named {
            prepares(&mut bench, 1, 0);
            let why = "no such file".to_string();
            bench.told(Told::Failed { id: 3, why }, 0);
        }
        bench.forgets();
        bench
    }

    pub(super) fn forgets(&mut self) {
        self.fake.forgets();
        self.seen_ending.clear();
        self.said.clear();
        self.noted.clear();
    }

    pub(super) fn fresh(lock: Option<Lock>) -> Bench {
        Bench::begins(&says(lock), None, false)
    }

    pub(super) fn begins(says: &Locking, looked: Option<&str>, slept: bool) -> Bench {
        let mut server = locking();
        server.keyboard(None);
        let mut app = Hand::new(&mut server, "lockers-app");
        app.shows(&mut server, 300, 200);
        let fake = Fake::default();
        let at = Instant::now();
        let mut life = Life::new(Some(fake.clone()), None, None, "wayland-9".to_string(), at);
        fake.0.borrow_mut().look_says = looked.map(str::to_string);
        life.begins_with(says, slept, &mut server, at);
        life.tick(&mut server, at);
        let mut bench = Bench {
            server,
            life,
            fake,
            at,
            app,
            said: Vec::new(),
            noted: Vec::new(),
            lingers: |_| false,
            seen_ending: BTreeSet::new(),
            guard: None,
            number: String::new(),
        };
        bench.heard(at);
        bench
    }

    pub(super) fn whose_programs_linger(lock: Lock) -> Bench {
        Bench {
            lingers: |_| true,
            ..Bench::fresh(Some(lock))
        }
    }

    fn whose_locks_linger(lock: Lock) -> Bench {
        Bench {
            lingers: |program| program != GUARD,
            ..Bench::new(Some(lock))
        }
    }

    pub(super) fn later(&self, ms: u64) -> Instant {
        self.at + Duration::from_millis(ms)
    }

    fn somebody_ends(&mut self) -> bool {
        let goes = |id: &u64| !(self.lingers)(&program(self, *id as usize - 1));
        let ended = self.ended().into_iter().filter(goes);
        let mut ended = ended.filter(|id| !self.seen_ending.contains(id));
        let Some(id) = ended.next() else {
            return false;
        };
        self.seen_ending.insert(id);
        let how = Exit::Signal(15);
        self.fake.tells(Told::Ended { id, how });
        true
    }

    fn heard(&mut self, now: Instant) {
        while self.fake.a_look_is_answered() || self.somebody_ends() {
            self.life.heard(&mut self.server, now);
        }
        self.said.extend(self.life.said());
        self.noted.extend(self.life.lock_noted());
    }

    pub(super) fn follow(&mut self, ms: u64) {
        let now = self.later(ms);
        hears_all(&mut self.server);
        self.life.follow(&mut self.server, now);
        self.heard(now);
    }

    pub(super) fn tick(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.tick(&mut self.server, now);
        self.heard(now);
    }

    pub(super) fn told(&mut self, told: Told, ms: u64) {
        let now = self.later(ms);
        if let Told::Ended { id, .. } | Told::Failed { id, .. } = told {
            self.seen_ending.insert(id);
        }
        self.fake.tells(told);
        self.life.heard(&mut self.server, now);
        self.heard(now);
    }

    pub(super) fn asks(&mut self, ms: u64) -> Result<(), String> {
        let now = self.later(ms);
        let asked = self.life.lock_asked(&mut self.server, now);
        self.heard(now);
        asked
    }

    pub(super) fn settings(&mut self, lock: Option<Lock>, ms: u64) {
        self.reads(&says(lock), ms);
    }

    pub(super) fn reads(&mut self, says: &Locking, ms: u64) {
        let now = self.later(ms);
        self.life.locks_with(says, &mut self.server, now);
        self.heard(now);
    }

    pub(super) fn takes(&mut self, ms: u64) -> String {
        let now = self.later(ms);
        let answer = self.life.lock_take_asked(&mut self.server, now);
        self.heard(now);
        answer
    }

    pub(super) fn by_hand(&mut self, ms: u64) -> Result<(), &'static str> {
        let now = self.later(ms);
        let taken = self.life.lock_take_by_hand_asked(&mut self.server, now);
        self.heard(now);
        taken
    }

    pub(super) fn waits_for_the_lock(&mut self) -> bool {
        matches!(self.life.lock_given(), Given::NotYet)
    }

    pub(super) fn gives_nothing(&mut self) -> bool {
        matches!(self.life.lock_given(), Given::Nothing)
    }

    pub(super) fn holds_by_hand(&mut self, ms: u64) -> Locker {
        let hired = Hired::default();
        let locker = self.holds_as(hired.clone(), ms);
        assert_eq!(self.stands(ms).process, Some(77));
        hired.ends();
        assert_eq!(self.stands(ms).process, None);
        assert_eq!(self.state(ms), LockState::Held);
        locker
    }

    pub(super) fn holds_as(&mut self, hired: Hired, ms: u64) -> Locker {
        let Given::Over(stream) = self.life.lock_given() else {
            panic!("no connection was given");
        };
        self.life.lock_went_to(Box::new(hired));
        assert!(self.gives_nothing());
        assert!(self.stands(ms).by_hand);
        assert_eq!(self.state(ms), LockState::Starting);
        let mut locker = Locker::over(&mut self.server, stream.into(), "lockers-by-hand");
        self.follow(ms);
        self.server.lock_shown();
        assert_eq!(locker.told(&mut self.server), [LOCKED]);
        locker.shows(&mut self.server);
        assert_eq!(self.state(ms), LockState::Held);
        assert!(self.stands(ms).by_hand);
        locker
    }

    pub(super) fn opened_by(&mut self, mut locker: Locker, ms: u64) {
        assert!(self.server.locked());
        locker.unlocks(&mut self.server);
        self.follow(ms);
        assert!(!self.server.locked());
        if let Some(stands) = self.life.lock_status(self.later(ms)) {
            assert_eq!((stands.state, stands.by_hand), (LockState::Ready, false));
        }
    }

    pub(super) fn has_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    pub(super) fn started(&self) -> usize {
        self.fake.0.borrow().started.len()
    }

    pub(super) fn ended(&self) -> Vec<u64> {
        self.fake.0.borrow().ended.clone()
    }

    pub(super) fn still_run(&self) -> Vec<usize> {
        let ended = self.ended();
        let is_over = |id: &u64| ended.contains(id) || self.seen_ending.contains(id);
        let all = (0..self.started()).zip(1..);
        all.filter(|(_, id)| !is_over(id))
            .map(|(index, _)| index)
            .collect()
    }

    fn locks(&self) -> Vec<usize> {
        let all = 0..self.started();
        all.filter(|index| program(self, *index) != GUARD).collect()
    }

    pub(super) fn came(&self) -> Vec<String> {
        let locks = self.locks().into_iter();
        locks.map(|index| program(self, index)).collect()
    }

    pub(super) fn id(&self, nth: usize) -> u64 {
        self.locks()[nth] as u64 + 1
    }

    pub(super) fn gone(&self) -> Vec<usize> {
        let ended = self.ended();
        let nth = 0..self.came().len();
        nth.filter(|nth| ended.contains(&self.id(*nth))).collect()
    }

    fn cuts(&mut self, nth: usize) {
        drop(line_to(self, self.locks()[nth]));
    }

    fn guard_listens(&mut self, ms: u64) {
        let last = (0..self.started()).rfind(|index| program(self, *index) == GUARD);
        let waits = |index: &usize| self.fake.0.borrow().started[*index].handed.is_some();
        if let Some(index) = last.filter(waits) {
            self.guard = Some(guard(self, index, ms));
        }
        let told = self.guard.as_ref().map(End::told).unwrap_or_default();
        for number in told.iter().filter_map(|said| said.strip_prefix("lock ")) {
            self.number = number.to_string();
        }
    }

    pub(super) fn guard_says_yes(&mut self, ms: u64) {
        self.guard_listens(ms);
        let yes = format!("yes password {}", self.number);
        self.guard.as_ref().unwrap().says(yes);
    }

    pub(super) fn holds(&mut self, nth: usize, ms: u64) -> Shown {
        self.guard_listens(ms);
        let guard = self.guard.take().unwrap();
        let pair = joins(self, guard, self.locks()[nth], ms);
        self.guard = Some(pair.guard);
        Shown {
            locker: pair.locker,
            talk: pair.talk,
        }
    }

    pub(super) fn crashes(&mut self, nth: usize, shown: Shown, ms: u64) {
        let id = self.id(nth);
        self.told(Told::Started { id, pid: 9 }, ms);
        drop(shown.talk);
        self.follow(ms);
    }

    pub(super) fn opened(&mut self, ms: u64) {
        assert!(self.server.locked());
        self.guard_says_yes(ms);
        self.follow(ms);
        assert!(!self.server.locked());
        if let Some(stands) = self.life.lock_status(self.later(ms)) {
            assert_eq!((stands.state, stands.by_hand), (LockState::Ready, false));
        }
    }

    pub(super) fn stands(&self, ms: u64) -> LockStatus {
        let stands = self.life.lock_status(self.later(ms)).unwrap();
        let help = match (stands.state, stands.back) {
            (LockState::GaveUp, WayBack::Take | WayBack::Own) => Some(AGAIN),
            (LockState::GaveUp, _) => Some(ANOTHER),
            _ => None,
        };
        assert_eq!(self.life.lock_help(&self.server, true), help, "{ms}");
        assert_eq!(self.life.lock_help(&self.server, false), None, "{ms}");
        let failed = |found: &Option<Prepared>| matches!(found, Some(Prepared::Misfits(_)));
        let named = |who: &LockProgram| matches!(who, LockProgram::Named(_));
        let (theirs, ours): (Vec<_>, Vec<_>) =
            stands.misfits.iter().partition(|(who, _)| named(who));
        let [theirs_fits, ours_fits, guard_works] = self.life.who_works();
        let found = stands.state == LockState::Ready && failed(&stands.prepared);
        let told = !theirs.is_empty() || found;
        assert!(theirs_fits || told, "nobody says why: {ms} {stands:?}");
        let told = !ours.is_empty() || failed(&stands.stands_in) || found;
        assert!(ours_fits || told, "nobody says why: {ms} {stands:?}");
        assert_eq!(guard_works, !failed(&stands.guard), "{ms} {stands:?}");
        stands
    }

    pub(super) fn state(&self, ms: u64) -> LockState {
        self.stands(ms).state
    }

    pub(super) fn says(&self, part: &str) -> usize {
        self.said.iter().filter(|line| line.contains(part)).count()
    }

    pub(super) fn notes(&self, part: &str) -> usize {
        self.noted.iter().filter(|line| line.contains(part)).count()
    }

    pub(super) fn presses(&mut self, codes: &[u32]) {
        for code in codes {
            self.server.key(*code, true);
        }
        for code in codes.iter().rev() {
            self.server.key(*code, false);
        }
    }

    pub(super) fn app_hears_keys(&mut self) -> bool {
        self.app.heard(&mut self.server);
        keys_heard(&mut self.app, &mut self.server) > 0
    }

    fn shows_nothing(&self) -> bool {
        self.server.shown_on(spot()).is_empty()
    }
}

#[test]
fn bachctl_lock_locks_at_once_and_the_program_of_the_settings_takes_the_lock_over() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let follows = bench.server.lock_followed();
    assert_eq!(bench.came().len(), 0);
    assert_eq!(bench.state(0), LockState::Ready);
    assert!(bench.app_hears_keys());
    assert_eq!(bench.asks(100), Ok(()));
    assert_eq!(follows.number(), Some(1));
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(bench.shows_nothing());
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.state(100), LockState::Starting);
    {
        let seen = bench.fake.0.borrow();
        let started = &seen.started[1];
        assert_eq!((started.program.as_str(), started.bound), ("my-lock", true));
        assert_eq!(started.args, ["--quick"]);
        assert_eq!(
            started.handed.as_ref().unwrap().0,
            HandedAs::Variable("BACH_LOCK_LINE".to_string())
        );
    }
    assert_eq!(bench.asks(110), Ok(()));
    assert_eq!(bench.came().len(), 1);
    bench.told(
        Told::Started {
            id: bench.id(0),
            pid: 77,
        },
        120,
    );
    let mut locker = bench.holds(0, 200);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Program));
    assert_eq!(bench.stands(200).process, Some(77));
    assert_eq!(keys_heard(&mut locker.hand, &mut bench.server), 2);
    assert!(!bench.app_hears_keys());
    bench.guard_says_yes(0);
    assert!(bench.server.locked());
    assert_eq!(follows.number(), Some(1));
    bench.follow(300);
    assert!(!bench.server.locked());
    assert_eq!(follows.number(), None);
    assert!(bench.app_hears_keys());
    assert!(!bench.shows_nothing());
    assert_eq!(bench.state(300), LockState::Ready);
    assert!(bench.gone().is_empty());
    assert_eq!(bench.life.due(), Some(bench.later(2_300)));
    bench.tick(2_300);
    assert_eq!(bench.gone(), [0]);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(bench.says("opened the session"), 1);
    for line in &bench.noted {
        assert!(!line.contains("my-lock"), "{line}");
    }
    assert!(
        bench
            .noted
            .contains(&"starting the lock program".to_string())
    );
}

pub(super) fn keyed(layout: &str, options: Option<&str>) -> Keyboard {
    Keyboard {
        layout: Some(layout.to_string()),
        options: options.map(str::to_string),
        ..Keyboard::default()
    }
}

fn with_the_key(keysym: u32) -> Lock {
    let key = Chord {
        keysym,
        modifiers: 0,
        with_mod: false,
    };
    Lock {
        key,
        ..block("my-lock", None)
    }
}

#[test]
fn the_lock_key_locks_at_once_and_no_app_hears_it() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.follow(0);
    assert_eq!(bench.stands(0).key.as_deref(), Some("Ctrl+Alt+Shift+l"));
    bench.app.heard(&mut bench.server);
    for code in LOCKS {
        assert!(!bench.server.locked());
        bench.server.key(code, true);
    }
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(bench.shows_nothing());
    assert_eq!(bench.came().len(), 0);
    bench.server.key(L, true);
    for code in LOCKS {
        bench.server.key(code, false);
    }
    let heard = bench.app.heard(&mut bench.server);
    let keys = bench.app.keyboard_heard(&heard, KEY);
    assert!(keys.iter().all(|key| super::wire::word(key, 8) != L));
    bench.follow(10);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(
        bench.says("the session is locked: the lock key was pressed"),
        1
    );
    let mut locker = bench.holds(0, 20);
    locker.hand.heard(&mut bench.server);
    bench.presses(&LOCKS);
    let heard = locker.hand.heard(&mut bench.server);
    let keys = locker.hand.keyboard_heard(&heard, KEY);
    assert_eq!(keys.len(), 6);
    assert!(keys.iter().all(|key| super::wire::word(key, 8) != L));
    bench.follow(30);
    assert_eq!((bench.came().len(), bench.gone()), (1, vec![]));
    assert_eq!(bench.state(30), LockState::Held);
    bench.guard_says_yes(0);
    bench.follow(40);
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
    bench.presses(&LOCKS);
    assert!(bench.server.locked());
    bench.follow(50);
    assert_eq!(bench.came().len(), 2);
}

#[test]
fn the_lock_key_starts_the_lock_that_bachctl_would_start_when_both_come_together() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.presses(&LOCKS);
    assert_eq!(bench.asks(0), Ok(()));
    assert_eq!(bench.came().len(), 0);
    assert!(bench.takes(0).starts_with(control::LOCK_TAKEN));
    bench.follow(10);
    assert_eq!(bench.state(10), LockState::Starting);
    assert_eq!(bench.stands(10).left, 5);
    let running = bench.came().len() - bench.gone().len();
    assert_eq!(running, 1);
}

#[test]
fn a_lock_key_starts_the_program_of_its_moment_when_the_block_changes_right_after_it() {
    for after in [None, Some(block("new-lock", Some(1)))] {
        let mut bench = Bench::new(Some(block("old-lock", Some(3))));
        bench.presses(&LOCKS);
        bench.settings(after.clone(), 0);
        bench.follow(10);
        assert_eq!(bench.came().len(), 1);
        assert_eq!(bench.came()[0], "old-lock");
        assert_eq!(bench.stands(10).left, 3);
        let _locker = bench.holds(0, 20);
        bench.guard_says_yes(0);
        bench.follow(30);
        assert!(!bench.server.locked());
        assert!(bench.app_hears_keys());
        bench.presses(&LOCKS);
        bench.follow(40);
        assert_eq!(bench.server.locked(), after.is_some());
        assert_eq!(bench.came().len(), if after.is_some() { 2 } else { 1 });
        let seen = bench.fake.0.borrow();
        assert_eq!(
            seen.started.last().unwrap().program == "new-lock",
            after.is_some()
        );
    }
}

#[test]
fn the_key_of_a_lock_stays_the_key_until_the_session_opens_or_another_program_takes_over() {
    const PRINT: u32 = 99;
    let printed = || Lock {
        program: line("new-lock"),
        ..with_the_key(0xff61)
    };
    let heard_by = |bench: &mut Bench, locker: &mut Locker, code: u32| {
        locker.hand.heard(&mut bench.server);
        bench.presses(&[code]);
        let heard = locker.hand.heard(&mut bench.server);
        locker.hand.keyboard_heard(&heard, KEY).len()
    };
    for after in [None, Some(printed())] {
        let mut bench = Bench::new(Some(with_the_key(0xff13)));
        bench.presses(&[PAUSE]);
        bench.follow(0);
        let mut locker = bench.holds(0, 10);
        bench.settings(after.clone(), 20);
        bench.follow(20);
        assert_eq!(bench.stands(20).key.as_deref(), Some("Pause"));
        assert_eq!(heard_by(&mut bench, &mut locker, PAUSE), 0);
        assert_eq!(heard_by(&mut bench, &mut locker, PRINT), 2);
        bench.guard_says_yes(0);
        bench.follow(30);
        assert!(!bench.server.locked());
        let printed = after.as_ref().map(|_| "Print".to_string());
        assert_eq!(
            bench.life.lock_status(bench.at).and_then(|told| told.key),
            printed
        );
        bench.presses(&[PAUSE]);
        assert!(!bench.server.locked());
        bench.presses(&[PRINT]);
        assert_eq!(bench.server.locked(), after.is_some());
    }
    let mut bench = Bench::new(Some(with_the_key(0xff13)));
    bench.presses(&[PAUSE]);
    bench.follow(0);
    let _old = bench.holds(0, 10);
    bench.settings(Some(printed()), 20);
    assert!(bench.takes(30).starts_with(control::LOCK_TAKEN));
    assert_eq!(bench.stands(30).key.as_deref(), Some("Print"));
    let mut locker = bench.holds(1, 40);
    assert_eq!(heard_by(&mut bench, &mut locker, PRINT), 0);
    assert_eq!(heard_by(&mut bench, &mut locker, PAUSE), 2);
}

#[test]
fn the_session_opens_only_once_a_lock_key_that_is_held_down_is_let_go_or_after_two_seconds() {
    for (codes, held, let_go) in [
        (&[PAUSE][..], with_the_key(0xff13), true),
        (&[PAUSE][..], with_the_key(0xff13), false),
        (&LOCKS[..], block("my-lock", None), true),
    ] {
        let mut bench = Bench::new(Some(held));
        bench.asks(0).unwrap();
        let _locker = bench.holds(0, 10);
        for code in codes {
            bench.server.key(*code, true);
        }
        let (last, others) = codes.split_last().unwrap();
        for code in others {
            bench.server.key(*code, false);
        }
        bench.guard_says_yes(0);
        bench.follow(20);
        assert!(bench.server.locked());
        bench.tick(2_019);
        assert!(bench.server.locked());
        if let_go {
            bench.server.key(*last, false);
            bench.follow(2_019);
        } else {
            bench.tick(2_020);
        }
        assert!(!bench.server.locked());
        bench.app.heard(&mut bench.server);
        bench.server.key(*last, false);
        let heard = bench.app.heard(&mut bench.server);
        assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 0);
    }
}

#[test]
fn the_lock_key_works_in_every_layout_and_with_the_keys_that_change_it() {
    for (layout, options) in [
        ("us", None),
        ("us,ru,il", Some("grp:alt_shift_toggle")),
        ("ru,il", Some("grp:ctrl_shift_toggle")),
        ("il", Some("grp:alt_shift_toggle")),
        ("us,ru", Some("grp:ctrl_alt_toggle")),
        ("us", Some("lv3:alt_switch")),
    ] {
        for order in [[29, 56, 42], [42, 56, 29], [56, 42, 29], [97, 56, 54]] {
            let mut bench = Bench::new(Some(block("my-lock", None)));
            bench.server.keyboard(Some(&keyed(layout, options)));
            bench.presses(&[order[0], order[1], order[2], L]);
            assert!(bench.server.locked(), "{layout} {options:?} {order:?}");
            let mut bench = Bench::new(None);
            bench.server.keyboard(Some(&keyed(layout, options)));
            bench.presses(&[order[0], order[1], order[2], ENTER]);
            bench.follow(0);
            assert_eq!(bench.came().len(), 1, "{layout} {options:?} {order:?}");
        }
    }
}

#[test]
fn the_lock_key_counts_over_two_keyboards_and_not_with_keys_from_before_a_console_switch() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let (left, right) = (DeviceId(2), DeviceId(3));
    for code in [29, 56, 42] {
        bench.server.key_from(left, code, true);
    }
    bench.server.hands_away();
    bench.server.key_from(left, L, true);
    bench.server.key_from(left, L, false);
    assert!(!bench.server.locked());
    for code in [29, 56] {
        bench.server.key_from(left, code, true);
    }
    bench.server.key_from(right, 42, true);
    bench.server.device_gone(right);
    bench.server.key_from(left, L, true);
    bench.server.key_from(left, L, false);
    assert!(!bench.server.locked());
    bench.server.key_from(right, 42, true);
    bench.server.key_from(left, L, true);
    assert!(bench.server.locked());
}

#[test]
fn another_lock_key_takes_the_place_of_the_usual_one() {
    let mut bench = Bench::new(Some(with_the_key(0xff13)));
    bench.follow(0);
    assert_eq!(bench.stands(0).key.as_deref(), Some("Pause"));
    assert_eq!(bench.stands(0).no_key, None);
    bench.app.heard(&mut bench.server);
    bench.presses(&LOCKS);
    assert!(!bench.server.locked());
    let heard = bench.app.heard(&mut bench.server);
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 8);
    bench.presses(&[42, PAUSE]);
    assert!(!bench.server.locked());
    bench.presses(&[PAUSE]);
    assert!(bench.server.locked());
}

#[test]
fn a_lock_key_that_the_keyboard_lacks_is_told_and_the_usual_one_locks() {
    const BRACKET: u32 = 0x5b;
    let mut bench = Bench::new(Some(with_the_key(BRACKET)));
    bench.server.keyboard(Some(&keyed("ru", None)));
    bench.follow(0);
    bench.follow(10);
    assert_eq!(bench.says("the keyboard has no `bracketleft`"), 1);
    assert_eq!(bench.says("Ctrl+Alt+Shift+l locks instead"), 1);
    assert_eq!(bench.stands(10).key.as_deref(), Some("Ctrl+Alt+Shift+l"));
    assert_eq!(
        bench.stands(10).no_key.as_deref(),
        Some("the keyboard has no `bracketleft`, which the settings name")
    );
    bench.server.keyboard(Some(&keyed("ru,us", None)));
    bench.follow(20);
    assert_eq!(bench.stands(20).key.as_deref(), Some("bracketleft"));
    assert_eq!(bench.stands(20).no_key, None);
    bench.server.keyboard(Some(&keyed("ru", None)));
    bench.follow(30);
    assert_eq!(bench.says("the keyboard has no `bracketleft`"), 2);
    bench.presses(&LOCKS);
    assert!(bench.server.locked());
}

#[test]
fn a_keyboard_and_a_lock_block_that_change_together_are_judged_together() {
    let named = |keysym, modifiers| {
        let mut lock = block("my-lock", None);
        lock.key = Chord {
            keysym,
            modifiers,
            with_mod: false,
        };
        Some(lock)
    };
    let (alt_l, super_l) = (named(0x6c, ALT), named(0x6c, SUPER));
    let mut bench = Bench::new(alt_l.clone());
    let unusable = "which the settings name, needs a modifier";
    let turns = [
        (Some("lv3:alt_switch"), super_l.clone(), 0, "Super+l"),
        (None, alt_l.clone(), 0, "Alt+l"),
        (Some("lv3:alt_switch"), alt_l.clone(), 1, "Ctrl+Alt+Shift+l"),
        (None, super_l, 1, "Super+l"),
    ];
    for ((options, lock, said, key), at) in turns.into_iter().zip([10, 20, 30, 40]) {
        bench.server.keyboard(Some(&keyed("us", options)));
        bench.settings(lock, at);
        bench.follow(at);
        assert_eq!(bench.says(unusable), said, "{key}");
        assert_eq!(bench.stands(at).key.as_deref(), Some(key));
    }
    bench.server.keyboard(Some(&keyed("us", None)));
    for (yes_first, from) in [(true, 50), (false, 100)] {
        bench.server.keyboard(Some(&keyed("us", None)));
        bench.settings(alt_l.clone(), from);
        bench.asks(from + 10).unwrap();
        let _locker = bench.holds(bench.came().len() - 1, from + 20);
        if yes_first {
            bench.guard_says_yes(from + 20);
        }
        bench
            .server
            .keyboard(Some(&keyed("us", Some("lv3:alt_switch"))));
        bench.settings(named(0x6c, SUPER), from + 30);
        assert_eq!(bench.server.locked(), !yes_first);
        if !yes_first {
            bench.guard_says_yes(from + 40);
            bench.follow(from + 40);
        }
        assert!(!bench.server.locked());
        assert_eq!(bench.says(unusable), 1, "{yes_first}");
        assert_eq!(bench.stands(from + 40).no_key, None);
        assert_eq!(bench.stands(from + 40).key.as_deref(), Some("Super+l"));
    }
}

#[test]
fn with_lock_none_bach_locks_nothing_and_any_lock_program_may_lock() {
    let mut bench = Bench::new(None);
    assert_eq!(bench.asks(0), Err(no_lock()));
    bench.app.heard(&mut bench.server);
    bench.presses(&LOCKS);
    let heard = bench.app.heard(&mut bench.server);
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 8);
    assert!(!bench.server.locked());
    assert_eq!(bench.life.lock_status(bench.at), None);
    let mut locker = Locker::new(&mut bench.server, "lockers-any");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(locker.told(&mut bench.server), [LOCKED]);
    locker.shows(&mut bench.server);
    assert_eq!(bench.asks(20), Ok(()));
    assert_eq!(bench.life.lock_status(bench.at), None);
    bench.presses(&EMERGENCY);
    let heard = locker.hand.heard(&mut bench.server);
    assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 8);
    locker.unlocks(&mut bench.server);
    assert!(!bench.server.locked());
    bench.follow(30);
    assert_eq!(bench.came().len(), 0);
    assert_eq!(bench.asks(40), Err(no_lock()));
}

#[test]
fn the_screens_say_what_to_do_once_the_program_of_a_lock_that_nobody_started_is_gone() {
    let mut bench = Bench::without_ours(None);
    let help = |bench: &Bench| bench.life.lock_help(&bench.server, true);
    assert_eq!(help(&bench), None);
    let mut locker = Locker::new(&mut bench.server, "lockers-goes");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(locker.told(&mut bench.server), [LOCKED]);
    assert_eq!(help(&bench), None);
    drop(locker);
    bench.follow(20);
    assert!(bench.server.locked());
    assert_eq!(help(&bench), Some(ANOTHER));
    assert_eq!(bench.life.lock_help(&bench.server, false), None);
    bench.settings(Some(block("my-lock", None)), 30);
    assert_eq!(help(&bench), Some(AGAIN));
    bench.settings(None, 40);
    assert_eq!(help(&bench), Some(ANOTHER));
    let mut next = Locker::new(&mut bench.server, "lockers-comes");
    bench.follow(50);
    assert_eq!(help(&bench), None);
    bench.server.lock_shown();
    assert_eq!(next.told(&mut bench.server), [LOCKED]);
    next.unlocks(&mut bench.server);
    bench.follow(60);
    assert!(!bench.server.locked());
    assert_eq!(help(&bench), None);
}

#[test]
fn with_a_lock_block_only_the_program_that_bach_started_gets_the_lock() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let mut early = Locker::new(&mut bench.server, "lockers-early");
    bench.follow(10);
    assert_eq!(early.told(&mut bench.server), [FINISHED]);
    assert!(!bench.server.locked());
    let mut second = Locker::new(&mut bench.server, "lockers-second");
    bench.follow(20);
    assert_eq!(second.told(&mut bench.server), [FINISHED]);
    assert_eq!(bench.says("was refused"), 1);
    assert_eq!(bench.asks(30), Ok(()));
    let mut third = Locker::new(&mut bench.server, "lockers-third");
    bench.follow(40);
    assert_eq!(third.told(&mut bench.server), [FINISHED]);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert_eq!(bench.says("was refused"), 2);
    let mut locker = bench.holds(0, 50);
    let mut fourth = Locker::new(&mut bench.server, "lockers-fourth");
    bench.follow(60);
    assert_eq!(fourth.told(&mut bench.server), [FINISHED]);
    assert_eq!(bench.says("was refused"), 2);
    assert_eq!(keys_heard(&mut locker.hand, &mut bench.server), 2);
}

#[test]
fn a_lock_program_that_crashes_comes_back_after_pauses_that_grow_and_is_given_up_after_the_last() {
    let mut bench = Bench::without_ours(Some(block("crashing-lock", Some(3))));
    bench.asks(0).unwrap();
    let mut now = 100;
    for (index, pause) in [(0, 0), (1, 1_000), (2, 2_000)] {
        let locker = bench.holds(index, now);
        assert_eq!(bench.stands(now).left, 3 - index);
        now += 100;
        bench.crashes(index, locker, now);
        assert!(bench.server.locked());
        assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
        assert!(bench.shows_nothing());
        assert!(!bench.app_hears_keys());
        if pause > 0 {
            assert_eq!(bench.state(now), LockState::Waiting { in_ms: pause });
            assert_eq!(bench.came().len(), index + 1);
            bench.tick(now + pause - 1);
            assert_eq!(bench.came().len(), index + 1);
            now += pause;
            bench.tick(now);
        }
        assert_eq!(bench.came().len(), index + 2);
        assert_eq!(bench.state(now), LockState::Starting);
    }
    let locker = bench.holds(3, now);
    assert_eq!(bench.stands(now).left, 0);
    bench.crashes(3, locker, now + 100);
    assert_eq!(bench.state(now + 100), LockState::GaveUp);
    assert_eq!(bench.life.due(), None);
    bench.tick(now + 100_000);
    assert_eq!(bench.came().len(), 4);
    assert!(bench.server.locked() && bench.shows_nothing());
    assert_eq!(bench.says("closed its line"), 4);
    assert_eq!(bench.says("started again in 1 s"), 1);
    assert_eq!(bench.says("started again in 2 s"), 1);
    assert_eq!(bench.says("no start of the lock program is left"), 1);
    let mut outsider = Locker::new(&mut bench.server, "lockers-outsider");
    bench.follow(now + 100_100);
    assert_eq!(outsider.told(&mut bench.server), [FINISHED]);
    assert!(bench.takes(now + 100_200).starts_with(control::LOCK_TAKEN));
    assert_eq!(bench.came().len(), 5);
    assert_eq!(bench.stands(now + 100_200).left, 3);
    let _locker = bench.holds(4, now + 100_300);
    bench.guard_says_yes(0);
    bench.follow(now + 100_400);
    assert!(!bench.server.locked());
}

#[test]
fn a_crashed_lock_program_has_ended_before_the_next_one_starts_and_how_is_said() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.crashes(0, locker, 20);
    assert_eq!((bench.came().len(), bench.gone()), (1, vec![0]));
    assert_eq!(bench.state(20), LockState::Starting);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert_eq!(bench.life.due(), Some(bench.later(3_020)));
    let how = Exit::Signal(11);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        30,
    );
    assert_eq!(
        bench.says("how the lock program ended: it was ended by signal 11"),
        1
    );
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.state(30), LockState::Starting);
    assert_eq!(bench.life.due(), Some(bench.later(10_030)));
}

#[test]
fn a_lock_program_that_does_not_end_is_waited_for_three_seconds_and_costs_one_restart() {
    let mut bench = Bench::whose_locks_linger(block("frozen-lock", None));
    bench.asks(0).unwrap();
    let _frozen = bench.holds(0, 10);
    for ms in [20, 30, 1_000] {
        bench.presses(&EMERGENCY);
        bench.follow(ms);
        assert_eq!((bench.came().len(), bench.gone()), (1, vec![0]));
        assert_eq!(bench.stands(ms).left, 4);
        assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    }
    assert_eq!(bench.says("the emergency key"), 1);
    bench.tick(3_019);
    assert_eq!(bench.came().len(), 1);
    bench.tick(3_020);
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.life.due(), Some(bench.later(13_020)));
    let _locker = bench.holds(1, 3_100);
    bench.guard_says_yes(0);
    bench.follow(3_200);
    assert!(!bench.server.locked());
}

#[test]
fn a_loop_that_comes_late_still_gives_the_next_lock_program_its_time() {
    let mut bench = Bench::whose_locks_linger(block("frozen-lock", Some(1)));
    bench.asks(0).unwrap();
    let _frozen = bench.holds(0, 10);
    bench.presses(&EMERGENCY);
    bench.follow(20);
    bench.tick(14_000);
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.state(14_000), LockState::Starting);
    bench.guard.as_ref().unwrap().says("well");
    bench.follow(14_000);
    assert_eq!(bench.life.due(), Some(bench.later(24_000)));
    bench.tick(23_999);
    assert_eq!(bench.state(23_999), LockState::Starting);
    bench.holds(1, 23_999);
}

#[test]
fn a_lock_taken_twice_while_the_program_before_still_ends_starts_one_program() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let _slow = bench.holds(0, 10);
    for ms in [20, 30] {
        assert!(bench.takes(ms).starts_with(control::LOCK_TAKEN));
        assert_eq!((bench.came().len(), bench.gone()), (1, vec![0]));
    }
    let how = Exit::Code(0);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        40,
    );
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.stands(40).left, 5);
    bench.holds(1, 50);
}

#[test]
fn the_starter_that_goes_while_a_program_still_ends_leaves_nothing_to_wait_for() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let _slow = bench.holds(0, 10);
    assert!(bench.takes(20).starts_with(control::LOCK_TAKEN));
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(30);
    bench.life.heard(&mut bench.server, now);
    assert_eq!(bench.state(30), LockState::GaveUp);
    assert_eq!(bench.life.due(), None);
    assert_eq!(bench.came().len(), 1);
    assert!(bench.server.locked());
}

#[test]
fn the_starter_that_goes_during_a_pause_ends_the_wait_at_once() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    for (index, at) in [(0, 10), (1, 30)] {
        let locker = bench.holds(index, at);
        bench.crashes(index, locker, at + 10);
    }
    assert_eq!(bench.state(40), LockState::Waiting { in_ms: 1_000 });
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(50);
    bench.life.heard(&mut bench.server, now);
    bench.follow(50);
    let line = bench.stands(50).line();
    assert!(line.starts_with("lock: degraded: locked by Bach"), "{line}");
    assert!(line.contains(": `bachctl lock take PROGRAM` brings one in, for example"));
    assert_eq!(bench.says("until `bachctl lock take PROGRAM` brings"), 1);
    assert_eq!(bench.life.due(), None);
    assert!(bench.server.locked());
}

#[test]
fn with_no_restarts_the_first_crash_is_final() {
    let mut bench = Bench::new(Some(block("my-lock", Some(0))));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.crashes(0, locker, 20);
    assert_eq!(bench.state(20), LockState::GaveUp);
    assert_eq!(bench.came().len(), 1);
    assert!(bench.server.locked());
    bench.presses(&EMERGENCY);
    bench.presses(&EMERGENCY);
    bench.follow(30);
    bench.presses(&EMERGENCY);
    bench.follow(40);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(bench.says("the emergency key does nothing"), 1);
}

#[test]
fn a_lock_program_that_never_asks_for_the_lock_is_ended_after_ten_seconds() {
    let mut bench = Bench::new(Some(block("slow-lock", None)));
    bench.asks(0).unwrap();
    assert_eq!(bench.life.due(), Some(bench.later(10_000)));
    bench.tick(9_999);
    assert_eq!((bench.came().len(), bench.gone()), (1, vec![]));
    bench.tick(10_000);
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    assert_eq!(bench.says("did not ask for the lock within 10 s"), 1);
    assert_eq!(bench.stands(10_000).left, 4);
    assert!(bench.server.locked());
}

#[test]
fn a_lock_program_that_cannot_start_leaves_the_session_locked_and_is_tried_again() {
    let mut bench = Bench::whose_locks_linger(block("no-lock", Some(1)));
    bench.asks(0).unwrap();
    let why = "No such file or directory".to_string();
    bench.told(
        Told::Failed {
            id: bench.id(0),
            why: why.clone(),
        },
        10,
    );
    assert_eq!(bench.came().len(), 2);
    bench.told(
        Told::Failed {
            id: bench.id(1),
            why,
        },
        20,
    );
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.state(20), LockState::GaveUp);
    assert!(bench.server.locked() && bench.shows_nothing());
    assert_eq!(bench.says("could not start: No such file"), 2);
    let noted = "the lock program could not start".to_string();
    assert!(bench.noted.contains(&noted), "{:?}", bench.noted);
}

#[test]
fn why_a_lock_program_could_not_start_is_said_also_when_its_connection_closes_first() {
    let mut bench = Bench::whose_locks_linger(block("no-lock", Some(1)));
    bench.asks(0).unwrap();
    for id in [1, 2] {
        let ms = id * 100;
        bench.cuts(id as usize - 1);
        bench.follow(ms);
        assert_eq!(bench.came().len() as u64, id);
        let why = "No such file or directory".to_string();
        let program = bench.id(id as usize - 1);
        bench.told(Told::Failed { id: program, why }, ms + 10);
        assert_eq!(
            bench.says("could not start: No such file or directory") as u64,
            id
        );
    }
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.state(300), LockState::GaveUp);
    assert_eq!(bench.life.due(), None);
    assert_eq!(bench.says("how the lock program ended"), 0);
}

#[test]
fn a_connection_that_closes_before_the_starter_answered_counts_once_it_did_or_is_gone() {
    for answers in [true, false] {
        let mut bench = Bench::new(Some(block("my-lock", None)));
        bench.asks(0).unwrap();
        bench.cuts(0);
        bench.follow(10);
        bench.tick(9_990);
        assert_eq!(bench.says("closed its line"), 0);
        assert_eq!((bench.came().len(), bench.stands(9_990).left), (1, 5));
        if answers {
            bench.told(
                Told::Started {
                    id: bench.id(0),
                    pid: 9,
                },
                9_991,
            );
        } else {
            bench.fake.0.borrow_mut().gone = true;
            let now = bench.later(9_991);
            bench.life.heard(&mut bench.server, now);
        }
        bench.follow(9_992);
        bench.tick(10_000);
        let lost = ["did not ask for the lock within 10 s", "closed its line"];
        assert_eq!(bench.says(lost[usize::from(answers)]), 1);
        assert_eq!(bench.came().len(), 1 + usize::from(answers));
        assert!(bench.server.locked());
    }
}

#[test]
fn a_starter_that_never_answers_for_a_closed_connection_costs_a_restart_after_ten_seconds() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    bench.cuts(0);
    bench.follow(10);
    bench.tick(9_999);
    assert_eq!((bench.came().len(), bench.gone()), (1, vec![]));
    bench.tick(10_000);
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    assert_eq!(bench.stands(10_000).left, 4);
}

#[test]
fn a_starter_that_refuses_costs_a_restart_each_time_and_never_the_lock() {
    let mut bench = Bench::new(Some(block("my-lock", Some(2))));
    bench.fake.0.borrow_mut().refuse = true;
    bench.asks(0).unwrap();
    assert_eq!(bench.state(0), LockState::Waiting { in_ms: 1_000 });
    bench.tick(1_000);
    assert_eq!(bench.state(1_000), LockState::GaveUp);
    assert_eq!(bench.says("cannot start the guard of the lock"), 3);
    assert!(bench.server.locked());
    assert_eq!(
        bench.takes(1_100),
        control::failed(control::LOCK_NOT_STARTED)
    );
    bench.fake.0.borrow_mut().refuse = false;
    bench.tick(3_000);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(bench.state(3_000), LockState::Starting);
}

#[test]
fn the_emergency_key_starts_the_lock_program_anew_and_is_heard_by_nobody() {
    let mut bench = Bench::new(Some(block("frozen-lock", Some(1))));
    bench.asks(0).unwrap();
    let mut locker = bench.holds(0, 10);
    locker.hand.heard(&mut bench.server);
    bench.presses(&EMERGENCY);
    let heard = locker.hand.heard(&mut bench.server);
    let keys = locker.hand.keyboard_heard(&heard, KEY);
    assert_eq!(keys.len(), 6);
    assert!(keys.iter().all(|key| super::wire::word(key, 8) != ENTER));
    assert!(bench.gone().is_empty());
    bench.follow(20);
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(bench.shows_nothing());
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.stands(20).left, 0);
    let mut next = bench.holds(1, 30);
    bench.presses(&EMERGENCY);
    bench.follow(40);
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    assert_eq!(bench.state(40), LockState::Held);
    assert_eq!(bench.says("the emergency key does nothing"), 1);
    next.hand.heard(&mut bench.server);
    assert_eq!(keys_heard(&mut next.hand, &mut bench.server), 2);
    bench.guard_says_yes(0);
    bench.follow(50);
    assert!(!bench.server.locked());
    assert!(bench.server.manager_life().is_empty());
}

#[test]
fn the_emergency_key_ends_a_pause_and_opens_a_terminal_only_while_the_session_is_open() {
    let mut bench = Bench::without_ours(Some(block("my-lock", None)));
    bench.presses(&EMERGENCY);
    bench.follow(0);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(bench.came()[0], "foot");
    bench.asks(10).unwrap();
    for index in [1, 2] {
        let locker = bench.holds(index, 20);
        bench.crashes(index, locker, 30);
    }
    assert_eq!(bench.came().len(), 3);
    assert_eq!(bench.state(30), LockState::Waiting { in_ms: 1_000 });
    bench.presses(&EMERGENCY);
    bench.follow(40);
    assert_eq!(bench.came().len(), 4);
    assert_eq!(bench.came()[3], "my-lock");
    assert_eq!(bench.state(40), LockState::Starting);
}

#[test]
fn the_session_opens_only_once_no_key_is_down_and_no_app_hears_the_rest_of_it() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let mut locker = bench.holds(0, 10);
    locker.hand.heard(&mut bench.server);
    bench.server.key(ENTER, true);
    bench.guard_says_yes(0);
    bench.follow(20);
    locker.hand.heard(&mut bench.server);
    assert!(bench.server.locked());
    assert_eq!(bench.life.due(), Some(bench.later(2_020)));
    bench.server.key(30, true);
    bench.server.key(30, false);
    let heard = locker.hand.heard(&mut bench.server);
    assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 2);
    bench.server.key(ENTER, false);
    let heard = locker.hand.heard(&mut bench.server);
    assert_eq!(locker.hand.keyboard_heard(&heard, KEY).len(), 1);
    bench.follow(30);
    assert!(!bench.server.locked());
    let heard = bench.app.heard(&mut bench.server);
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 0);
    assert!(bench.app_hears_keys());
}

#[test]
fn a_key_held_for_longer_than_two_seconds_does_not_keep_the_session_shut_and_reaches_no_app() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.server.key(ENTER, true);
    bench.guard_says_yes(0);
    bench.follow(20);
    bench.tick(2_019);
    assert!(bench.server.locked());
    bench.tick(2_020);
    assert!(!bench.server.locked());
    let heard = bench.app.heard(&mut bench.server);
    let entered = bench.app.keyboard_heard(&heard, 1);
    assert!(!entered.is_empty());
    assert!(
        entered
            .iter()
            .all(|body| super::wire::word(body, body.len() - 4) != ENTER)
    );
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 0);
    bench.server.key(ENTER, false);
    let heard = bench.app.heard(&mut bench.server);
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 0);
    bench.server.key(ENTER, true);
    bench.server.key(ENTER, false);
    let heard = bench.app.heard(&mut bench.server);
    assert_eq!(bench.app.keyboard_heard(&heard, KEY).len(), 2);
}

#[test]
fn a_yes_by_hand_that_waits_for_a_key_opens_nothing_once_the_display_was_away() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    bench.by_hand(5).unwrap();
    let mut locker = bench.holds_by_hand(10);
    bench.server.key(ENTER, true);
    locker.unlocks(&mut bench.server);
    bench.follow(20);
    assert_eq!(bench.life.due(), Some(bench.later(2_020)));
    bench.life.display_away(true);
    bench.server.key(ENTER, false);
    bench.follow(30);
    assert!(bench.server.locked());
    bench.life.display_away(false);
    bench.follow(40);
    bench.tick(3_000);
    assert!(bench.server.locked());
    assert_eq!(bench.says("opened the session"), 0);
    let _next = bench.holds(1, 3_010);
    bench.opened(3_020);
}

#[test]
fn a_lock_program_opens_nothing_while_the_display_is_away() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.life.display_away(true);
    bench.guard_says_yes(0);
    bench.follow(20);
    bench.tick(3_000);
    assert!(bench.server.locked());
    assert_eq!(bench.says("opened the session"), 0);
    bench.life.display_away(false);
    bench.follow(3_010);
    assert!(bench.server.locked());
}

#[test]
fn a_yes_said_while_the_display_was_away_is_void_when_it_returns() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.life.display_away(true);
    bench.guard_says_yes(0);
    let now = bench.later(20);
    bench.life.display_back(&mut bench.server, now);
    bench.follow(20);
    bench.tick(3_000);
    assert!(bench.server.locked());
    assert_eq!(bench.says("opened the session"), 0);
    bench.opened(3_010);
}

#[test]
fn a_program_that_asks_to_open_and_is_replaced_before_the_keys_are_up_opens_nothing() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.server.key(ENTER, true);
    bench.guard_says_yes(0);
    bench.follow(20);
    assert!(bench.takes(30).starts_with(control::LOCK_TAKEN));
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    bench.server.key(ENTER, false);
    bench.follow(40);
    bench.tick(3_000);
    assert!(bench.server.locked());
    let mut next = bench.holds(1, 3_010);
    assert_eq!(keys_heard(&mut next.hand, &mut bench.server), 2);
}

#[test]
fn a_lock_program_that_opens_and_ends_at_once_opens_the_session() {
    for held in [false, true] {
        let mut bench = Bench::new(Some(block("my-lock", None)));
        bench.asks(0).unwrap();
        let locker = bench.holds(0, 10);
        if held {
            bench.server.key(ENTER, true);
        }
        bench.guard_says_yes(0);
        drop(locker);
        let how = Exit::Code(0);
        bench.told(
            Told::Ended {
                id: bench.id(0),
                how,
            },
            20,
        );
        assert_eq!(bench.server.locked(), held);
        if held {
            assert!(bench.shows_nothing());
            bench.server.key(ENTER, false);
            bench.follow(30);
        }
        assert!(!bench.server.locked());
        assert_eq!(bench.came().len(), 1 + usize::from(held));
        assert_eq!(bench.says("the session stays locked"), 0);
    }
}

#[test]
fn a_lock_program_whose_first_process_ends_keeps_the_lock_through_another() {
    let mut bench = Bench::whose_locks_linger(block("forking-lock", None));
    bench.asks(0).unwrap();
    bench.told(
        Told::Started {
            id: bench.id(0),
            pid: 77,
        },
        5,
    );
    let locker = bench.holds(0, 10);
    assert_eq!(bench.stands(10).process, Some(77));
    let how = Exit::Code(0);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        20,
    );
    assert_eq!(bench.state(20), LockState::Held);
    assert_eq!(bench.stands(20).process, None);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(bench.says("another one holds its connection"), 1);
    assert!(bench.takes(30).starts_with(control::LOCK_TAKEN));
    assert_eq!(bench.came().len(), 2);
    drop(locker);
    let _locker = bench.holds(1, 50);
    bench.guard_says_yes(0);
    bench.follow(60);
    assert!(!bench.server.locked());
}

#[test]
fn a_lock_program_that_gives_the_lock_back_before_it_is_shown_is_started_anew() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    bench.guard_listens(10);
    let guard = bench.guard.take().unwrap();
    let mut pair = comes(&mut bench, guard, 1, 10);
    assert_eq!(bench.state(10), LockState::Held);
    pair.locker.gives_the_lock_back();
    bench.follow(20);
    assert!(bench.server.locked());
    assert_eq!((bench.came().len(), bench.gone()), (2, vec![0]));
    assert_eq!(bench.says("gave the lock back"), 1);
}

#[test]
fn a_lock_from_before_the_settings_named_a_program_is_replaced_and_opens_nothing_any_more() {
    let mut bench = Bench::without_ours(None);
    let mut other = Locker::new(&mut bench.server, "lockers-other");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(other.told(&mut bench.server), [LOCKED]);
    let (surface, _) = other.shows(&mut bench.server);
    assert!(!bench.shows_nothing());
    let refused = bench.takes(20);
    assert_eq!(refused, control::unclear(control::NO_LOCK_TO_TAKE));
    assert_eq!(bench.life.lock_status(bench.at), None);
    bench.settings(Some(block("my-lock", None)), 30);
    bench.follow(30);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Program));
    assert!(bench.takes(40).starts_with(control::LOCK_TAKEN));
    assert_eq!(other.told(&mut bench.server), [FINISHED]);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(bench.shows_nothing());
    other.draws_again(&mut bench.server, surface);
    bench.follow(50);
    assert!(bench.shows_nothing());
    assert_eq!(keys_heard(&mut other.hand, &mut bench.server), 0);
    other.asks_to_open();
    bench.follow(60);
    assert!(bench.server.locked());
    let _locker = bench.holds(0, 70);
    assert_eq!(bench.server.shown_on(spot()).len(), 1);
    bench.guard_says_yes(0);
    bench.follow(80);
    assert!(!bench.server.locked());
}

#[test]
fn a_lock_block_of_many_thousand_letters_is_not_shown_in_the_status() {
    let fits = Bench::new(Some(block(&"x".repeat(4000), None)));
    assert!(fits.life.lock_line().contains(&"x".repeat(4000)));
    let too_long = Bench::new(Some(block(&"x".repeat(5000), None)));
    assert_eq!(too_long.life.lock_line(), "too long to be shown here");
}

#[test]
fn a_change_of_the_settings_while_locked_counts_from_the_next_lock_on() {
    let mut bench = Bench::new(Some(block("old-lock", Some(2))));
    let told = |bench: &Bench| bench.life.lock_line();
    let old = r#"lock { program "old-lock" "--quick"; contract "guarded 1"; restarts 2 }"#;
    assert_eq!(told(&bench), old);
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.settings(None, 20);
    bench.follow(20);
    assert!(bench.server.locked());
    assert_eq!(bench.says("counts from the next lock on"), 1);
    assert_eq!(told(&bench), control::NEVER_LOCKS);
    let mut outsider = Locker::new(&mut bench.server, "lockers-outsider");
    bench.follow(30);
    assert_eq!(outsider.told(&mut bench.server), [FINISHED]);
    bench.crashes(0, locker, 40);
    assert_eq!(bench.came().len(), 2);
    assert_eq!(bench.came()[1], "old-lock");
    assert_eq!(bench.stands(40).next, None);
    assert_eq!(bench.stands(40).back, WayBack::Own);
    bench.settings(Some(block("new-lock", None)), 40);
    let new = LockProgram::Named("new-lock --quick".to_string());
    assert_eq!(bench.stands(40).next, Some(new));
    let new = r#"lock { program "new-lock" "--quick"; contract "guarded 1" }"#;
    assert_eq!(told(&bench), new);
    let _locker = bench.holds(1, 50);
    bench.guard_says_yes(0);
    bench.follow(60);
    assert!(!bench.server.locked());
    bench.asks(70).unwrap();
    assert_eq!(bench.came().len(), 3);
    assert_eq!(bench.came()[2], "new-lock");
    assert_eq!(bench.stands(70).left, 5);
    assert_eq!(bench.gone(), [0, 1]);
}

#[test]
fn the_block_that_locked_says_whether_a_console_can_be_reached_until_a_take_or_the_opening() {
    let closed = || Lock {
        console_keys: Some(false),
        ..block("my-lock", Some(0))
    };
    let mut bench = Bench::new(Some(closed()));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    for (lock, ms) in [(Some(block("my-lock", None)), 20), (None, 30)] {
        bench.settings(lock, ms);
        assert!(!bench.life.leaves_the_console_keys());
    }
    bench.settings(Some(block("my-lock", None)), 40);
    bench.crashes(0, locker, 50);
    let far = Help {
        reached: Reached::OverTheNetwork,
        ..AGAIN
    };
    assert_eq!(bench.life.lock_help(&bench.server, true), Some(far));
    assert!(!bench.life.leaves_the_console_keys());
    bench.takes(60);
    assert!(bench.life.leaves_the_console_keys());
    bench.settings(Some(closed()), 65);
    assert!(bench.life.leaves_the_console_keys());
    bench.takes(70);
    assert!(!bench.life.leaves_the_console_keys());
    bench.settings(Some(block("my-lock", None)), 75);
    let _locker = bench.holds(2, 77);
    assert!(!bench.life.leaves_the_console_keys());
    bench.opened(80);
    assert!(bench.life.leaves_the_console_keys());

    let mut bench = Bench::new(Some(Lock {
        restarts: Some(2),
        ..closed()
    }));
    bench.asks(0).unwrap();
    let _hangs = bench.holds(0, 10);
    bench.settings(Some(block("another-lock", None)), 20);
    bench.presses(&EMERGENCY);
    bench.follow(30);
    let _hangs = bench.holds(1, 40);
    assert!(!bench.life.leaves_the_console_keys());
    bench.takes(50);
    assert!(bench.life.leaves_the_console_keys());
    let _locker = bench.holds(2, 60);
    assert_eq!(bench.came(), ["my-lock", "my-lock", "another-lock"]);
    bench.opened(70);
    bench.settings(Some(block("my-lock", None)), 80);
    bench.asks(90).unwrap();
    let _locker = bench.holds(3, 100);
    bench.settings(Some(closed()), 110);
    assert!(bench.life.leaves_the_console_keys());
    bench.opened(120);
    bench.asks(130).unwrap();
    assert!(!bench.life.leaves_the_console_keys());

    let mut bench = Bench::new(None);
    assert!(bench.life.leaves_the_console_keys());
    bench.settings(Some(closed()), 10);
    assert!(!bench.life.leaves_the_console_keys());
}

#[test]
fn without_the_starter_the_lock_program_keeps_the_lock_and_its_end_is_final() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(20);
    assert!(!bench.life.heard(&mut bench.server, now));
    bench.follow(30);
    assert_eq!(bench.state(30), LockState::Held);
    assert_eq!(bench.stands(30).back, WayBack::NoStarter);
    bench.crashes(0, locker, 40);
    assert_eq!(bench.state(40), LockState::GaveUp);
    assert!(bench.server.locked());
    assert_eq!(bench.says("until `bachctl lock take PROGRAM` brings"), 1);
    assert_eq!(bench.says("`bachctl lock take`"), 0);
    assert_eq!(bench.takes(50), control::unclear(control::NO_STARTER));
    bench.by_hand(60).unwrap();
    let first = bench.holds_by_hand(70);
    drop(first);
    bench.follow(80);
    assert_eq!(bench.state(80), LockState::GaveUp);
    assert!(!bench.stands(80).by_hand);
    bench.by_hand(90).unwrap();
    let second = bench.holds_by_hand(100);
    bench.opened_by(second, 110);
    bench.asks(120).unwrap();
    assert_eq!(bench.state(120), LockState::GaveUp);
    bench.by_hand(130).unwrap();
    let third = bench.holds_by_hand(140);
    bench.opened_by(third, 150);
    assert_eq!(bench.came().len(), 1);
}

#[test]
fn only_the_lock_program_that_runs_can_be_killed_and_whoever_does_it_says_how_it_comes_back() {
    let mut bench = Bench::new(Some(block("my-lock", Some(1))));
    let killed = |bench: &Bench| bench.fake.0.borrow().killed.clone();
    bench.life.lock_comes_back_with("F4");
    assert!(!bench.life.kills_the_lock_program());
    bench.asks(0).unwrap();
    assert!(bench.life.kills_the_lock_program());
    assert_eq!(killed(&bench), [bench.id(0)]);
    let locker = bench.holds(0, 10);
    let how = Exit::Signal(9);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        20,
    );
    assert!(!bench.life.kills_the_lock_program());
    bench.crashes(0, locker, 20);
    let locker = bench.holds(1, 30);
    assert!(bench.life.kills_the_lock_program());
    assert_eq!(killed(&bench), [bench.id(0), bench.id(1)]);
    bench.crashes(1, locker, 40);
    assert_eq!(bench.state(40), LockState::GaveUp);
    assert!(!bench.life.kills_the_lock_program());
    assert_eq!(bench.says("stays locked until F4 starts it anew"), 1);
    assert_eq!(killed(&bench), [bench.id(0), bench.id(1)]);
}

#[test]
fn a_lock_program_given_up_after_its_block_was_removed_asks_for_the_name_of_one() {
    let mut bench = Bench::without_ours(Some(block("my-lock", Some(0))));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.settings(None, 20);
    bench.crashes(0, locker, 20);
    assert_eq!(bench.state(20), LockState::GaveUp);
    assert_eq!(bench.stands(20).back, WayBack::Another);
    assert_eq!(
        bench.says("until `bachctl lock take PROGRAM` brings one in"),
        1
    );
    let refused = bench.takes(30);
    assert_eq!(refused, control::unclear(control::NO_LOCK_TO_TAKE));
    bench.settings(Some(block("my-lock", None)), 40);
    assert_eq!(bench.stands(40).back, WayBack::Take);
    assert!(bench.takes(50).starts_with(control::LOCK_TAKEN));
    bench.holds(1, 60);
}

#[test]
fn a_session_that_is_open_has_no_lock_to_take() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    assert_eq!(bench.takes(0), control::unclear(control::NOT_LOCKED));
    assert_eq!(bench.by_hand(0), Err(control::NOT_LOCKED));
    assert!(bench.gives_nothing());
    assert!(!bench.server.locked());
    assert_eq!(bench.came().len(), 0);
}

#[test]
fn a_lock_program_run_by_hand_gets_the_lock_that_bach_gave_up_on_and_opens_the_session() {
    let mut bench = Bench::new(Some(block("my-lock", Some(0))));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.crashes(0, locker, 20);
    assert_eq!(bench.state(20), LockState::GaveUp);
    bench.by_hand(30).unwrap();
    let first = bench.holds_by_hand(40);
    assert_eq!(bench.server.shown_on(spot()).len(), 1);
    drop(first);
    bench.follow(50);
    assert!(bench.shows_nothing());
    assert_eq!(bench.state(50), LockState::GaveUp);
    bench.by_hand(60).unwrap();
    let second = bench.holds_by_hand(70);
    bench.opened_by(second, 80);
    assert_eq!(bench.came().len(), 1);
    assert_eq!(
        bench.says("the lock was handed to a program run by hand, process 77"),
        2
    );
    bench.follow(90);
    assert_eq!(bench.life.due(), None);
}

#[test]
fn a_lock_program_run_by_hand_waits_until_the_one_before_it_has_ended() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let mut slow = bench.holds(0, 10);
    slow.asks_to_open();
    bench.by_hand(20).unwrap();
    assert_eq!(bench.gone(), [0]);
    assert!(bench.waits_for_the_lock());
    assert!(bench.shows_nothing());
    bench.follow(30);
    assert!(bench.server.locked());
    assert!(bench.waits_for_the_lock());
    let how = Exit::Code(0);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        40,
    );
    let locker = bench.holds_by_hand(50);
    bench.opened_by(locker, 60);
    assert_eq!(bench.came().len(), 1);
}

#[test]
fn a_program_run_by_hand_is_told_to_end_and_then_killed_before_the_next_one_gets_the_lock() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let hired = Hired::default();
    bench.by_hand(10).unwrap();
    let _hangs = bench.holds_as(hired.clone(), 20);
    bench.by_hand(100).unwrap();
    assert!(bench.shows_nothing());
    assert!(bench.life.due().is_some_and(|at| at <= bench.later(150)));
    for (ms, heard) in [
        (599, &[][..]),
        (600, &["TERM"]),
        (1_599, &["TERM"]),
        (1_600, &["TERM", "KILL"]),
        (1_700, &["TERM", "KILL"]),
    ] {
        bench.tick(ms);
        assert_eq!(hired.heard(), heard, "{ms}");
        assert!(bench.waits_for_the_lock(), "{ms}");
    }
    hired.0.borrow_mut().0 = true;
    bench.tick(1_750);
    let second = Hired::default();
    let hangs = bench.holds_as(second.clone(), 1_760);
    bench.by_hand(2_000).unwrap();
    for ms in [2_500, 3_500, 4_999] {
        bench.tick(ms);
        assert!(bench.waits_for_the_lock(), "{ms}");
    }
    bench.tick(5_000);
    let third = bench.holds_by_hand(5_010);
    assert_eq!(second.heard(), ["TERM", "KILL"]);
    drop(hangs);
    bench.opened_by(third, 5_020);
}

#[test]
fn a_program_run_by_hand_has_a_whole_second_after_it_was_told_to_end() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let hired = Hired::default();
    bench.by_hand(10).unwrap();
    let _hangs = bench.holds_as(hired.clone(), 20);
    bench.by_hand(100).unwrap();
    for (ms, heard) in [
        (1_550, &["TERM"][..]),
        (1_600, &["TERM"]),
        (2_549, &["TERM"]),
        (2_550, &["TERM", "KILL"]),
    ] {
        bench.tick(ms);
        assert_eq!(hired.heard(), heard, "{ms}");
        assert!(bench.waits_for_the_lock(), "{ms}");
    }
}

#[test]
fn a_program_run_by_hand_is_killed_also_when_bach_stood_still_until_its_time_was_up() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    for (taken, looks, heard) in [
        (100, &[3_100][..], &["KILL"][..]),
        (4_000, &[4_700, 7_000], &["TERM", "KILL"]),
        (8_000, &[8_700, 9_700, 11_000], &["TERM", "KILL"]),
    ] {
        bench.by_hand(taken - 50).unwrap();
        let hired = Hired::default();
        let hangs = bench.holds_as(hired.clone(), taken - 40);
        bench.by_hand(taken).unwrap();
        for ms in looks {
            assert!(bench.waits_for_the_lock(), "{ms}");
            bench.tick(*ms);
        }
        assert_eq!(hired.heard(), heard, "{taken}");
        drop(bench.holds_by_hand(taken + 3_010));
        drop(hangs);
        bench.follow(taken + 3_020);
    }
}

#[test]
fn the_emergency_key_ends_a_program_run_by_hand_that_hangs_and_then_starts_the_one_of_the_settings()
{
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let before = bench.holds(0, 5);
    bench.by_hand(10).unwrap();
    drop(before);
    let hired = Hired::default();
    let _hangs = bench.holds_as(hired.clone(), 20);
    bench.presses(&EMERGENCY);
    bench.follow(100);
    bench.tick(700);
    assert_eq!((hired.heard(), bench.came().len()), (vec!["TERM"], 1));
    hired.0.borrow_mut().0 = true;
    bench.tick(750);
    assert_eq!(bench.came().len(), 2);
    let _locker = bench.holds(1, 760);
    bench.opened(770);
}

#[test]
fn a_program_run_by_hand_that_opened_the_session_and_stays_is_ended_too() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let hired = Hired::default();
    bench.by_hand(10).unwrap();
    let mut stays = bench.holds_as(hired.clone(), 20);
    stays.asks_to_open();
    bench.follow(100);
    assert!(!bench.server.locked());
    bench.tick(2_100);
    bench.tick(2_599);
    assert!(hired.heard().is_empty());
    bench.tick(2_600);
    assert_eq!(hired.heard(), ["TERM"]);
    hired.0.borrow_mut().0 = true;
    bench.tick(2_650);
    assert_eq!(bench.life.due(), None);
    bench.asks(2_700).unwrap();
    assert_eq!(bench.came(), ["my-lock"; 3]);
}

#[test]
fn a_program_run_by_hand_that_opened_the_session_and_hangs_is_waited_for_at_the_next_lock() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let hired = Hired::default();
    bench.by_hand(10).unwrap();
    let mut stays = bench.holds_as(hired.clone(), 20);
    stays.asks_to_open();
    bench.follow(100);
    bench.tick(2_100);
    bench.asks(2_700).unwrap();
    for ms in [3_100, 3_600, 5_099] {
        bench.tick(ms);
        assert_eq!(bench.came().len(), 1, "{ms}");
    }
    assert_eq!(hired.heard(), ["TERM", "KILL"]);
    bench.tick(5_100);
    assert_eq!(bench.came().len(), 2);
    drop(bench.holds(1, 5_110));
}

#[test]
fn whoever_wants_the_lock_hears_why_bach_could_not_make_the_connection() {
    let mut bench = Bench::without_ours(None);
    let other = Locker::new(&mut bench.server, "lockers-other");
    bench.follow(10);
    bench.life.no_connection_can_be_made();
    bench.by_hand(20).unwrap();
    let Given::Failed(why) = bench.life.lock_given() else {
        panic!("the failure is not told");
    };
    assert_eq!(why, "no room");
    assert!(bench.gives_nothing());
    assert!(bench.server.locked());
    assert_eq!(bench.state(20), LockState::GaveUp);
    drop(other);
}

#[test]
fn a_yes_that_waits_for_a_key_to_go_up_opens_nothing_once_the_lock_is_taken_by_hand() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _before = bench.holds(0, 10);
    bench.server.key(KEY, true);
    bench.guard_says_yes(0);
    bench.follow(20);
    assert!(bench.server.locked());
    bench.by_hand(30).unwrap();
    bench.server.key(KEY, false);
    bench.follow(40);
    assert!(bench.server.locked());
    let locker = bench.holds_by_hand(50);
    bench.follow(2_100);
    assert_eq!(bench.state(2_100), LockState::Held);
    bench.opened_by(locker, 2_110);
}

#[test]
fn a_program_that_does_not_end_keeps_the_one_run_by_hand_waiting_for_three_seconds_at_most() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let _slow = bench.holds(0, 10);
    bench.by_hand(20).unwrap();
    assert!(bench.life.due().is_some_and(|at| at <= bench.later(3_020)));
    bench.tick(3_019);
    assert!(bench.waits_for_the_lock());
    bench.tick(3_020);
    let locker = bench.holds_by_hand(3_030);
    bench.opened_by(locker, 3_040);
}

#[test]
fn what_takes_the_lock_last_gets_it_when_several_wait_for_the_program_before() {
    let mut bench = Bench::whose_locks_linger(block("my-lock", None));
    bench.asks(0).unwrap();
    let _slow = bench.holds(0, 10);
    bench.by_hand(20).unwrap();
    assert!(bench.waits_for_the_lock());
    assert!(bench.takes(30).starts_with(control::LOCK_TAKEN));
    assert!(bench.gives_nothing());
    bench.by_hand(40).unwrap();
    bench.by_hand(50).unwrap();
    assert!(bench.waits_for_the_lock());
    let how = Exit::Code(0);
    bench.told(
        Told::Ended {
            id: bench.id(0),
            how,
        },
        60,
    );
    let first = bench.holds_by_hand(70);
    bench.by_hand(80).unwrap();
    assert!(bench.shows_nothing());
    let second = bench.holds_by_hand(90);
    drop(first);
    bench.follow(100);
    assert_eq!(bench.state(100), LockState::Held);
    bench.opened_by(second, 110);
    assert_eq!(bench.came().len(), 1);
}

#[test]
fn the_program_of_the_settings_follows_one_run_by_hand_that_ends_or_never_asks_for_the_lock() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.crashes(0, locker, 20);
    let locker = bench.holds(1, 30);
    bench.crashes(1, locker, 40);
    assert_eq!(bench.state(40), LockState::Waiting { in_ms: 1_000 });
    bench.by_hand(50).unwrap();
    let by_hand = bench.holds_by_hand(60);
    assert_eq!(bench.stands(60).left, 5);
    drop(by_hand);
    bench.follow(70);
    assert_eq!((bench.came().len(), bench.stands(70).left), (3, 4));
    assert!(!bench.stands(70).by_hand);
    let _third = bench.holds(2, 80);
    bench.by_hand(90).unwrap();
    assert!(matches!(bench.life.lock_given(), Given::Over(_)));
    bench.follow(100);
    assert_eq!((bench.came().len(), bench.stands(100).left), (4, 4));
    let _fourth = bench.holds(3, 110);
    bench.by_hand(120).unwrap();
    let Given::Over(silent) = bench.life.lock_given() else {
        panic!("no connection was given");
    };
    bench.tick(10_119);
    assert!(bench.stands(10_119).by_hand);
    bench.tick(10_120);
    assert_eq!(bench.says("did not ask for the lock within 10 s"), 1);
    assert_eq!(bench.came().len(), 5);
    drop(silent);
    let _last = bench.holds(4, 10_130);
    bench.opened(10_140);
}

#[test]
fn a_connection_that_nobody_fetched_is_worth_nothing_once_the_lock_is_taken_again() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.by_hand(20).unwrap();
    assert!(bench.takes(30).starts_with(control::LOCK_TAKEN));
    assert!(bench.gives_nothing());
    let _locker = bench.holds(1, 40);
    bench.opened(50);
}

#[test]
fn the_emergency_key_ends_a_lock_program_run_by_hand_and_starts_the_one_of_the_settings() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    bench.by_hand(20).unwrap();
    let _by_hand = bench.holds_by_hand(30);
    bench.presses(&EMERGENCY);
    bench.follow(40);
    assert_eq!((bench.came().len(), bench.stands(40).left), (2, 4));
    assert!(bench.shows_nothing());
    assert!(!bench.stands(40).by_hand);
    let _locker = bench.holds(1, 60);
    bench.opened(70);
}

#[test]
fn a_program_run_by_hand_takes_a_lock_that_bach_did_not_start_with_no_lock_block_at_all() {
    let mut bench = Bench::without_ours(None);
    let mut other = Locker::new(&mut bench.server, "lockers-other");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(other.told(&mut bench.server), [LOCKED]);
    other.shows(&mut bench.server);
    bench.by_hand(20).unwrap();
    assert_eq!(other.told(&mut bench.server), [FINISHED]);
    assert!(bench.shows_nothing());
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    let first = bench.holds_by_hand(30);
    other.asks_to_open();
    bench.follow(40);
    assert!(bench.server.locked());
    drop(first);
    bench.follow(50);
    assert_eq!(bench.state(50), LockState::GaveUp);
    assert_eq!(bench.stands(50).program, None);
    bench.by_hand(60).unwrap();
    let second = bench.holds_by_hand(70);
    bench.opened_by(second, 80);
    assert_eq!(bench.life.lock_status(bench.at), None);
    let mut free = Locker::new(&mut bench.server, "lockers-free");
    bench.follow(90);
    bench.server.lock_shown();
    assert_eq!(free.told(&mut bench.server), [LOCKED]);
    assert_eq!(bench.came().len(), 0);
}

#[test]
fn a_lock_program_run_by_hand_opens_nothing_while_another_console_is_shown() {
    let mut bench = Bench::new(Some(block("my-lock", Some(0))));
    bench.asks(0).unwrap();
    bench.life.display_away(true);
    bench.by_hand(10).unwrap();
    let mut early = bench.holds_by_hand(20);
    early.asks_to_open();
    bench.follow(30);
    assert!(bench.server.locked());
    bench.by_hand(40).unwrap();
    let locker = bench.holds_by_hand(50);
    bench.life.display_away(false);
    bench.opened_by(locker, 60);
}

#[test]
fn the_lock_program_has_a_place_when_every_other_is_taken() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let mut kept = Vec::new();
    while bench.server.clients() < CLIENTS {
        let (ours, theirs) = UnixStream::pair().unwrap();
        bench.server.welcome(ours).unwrap();
        kept.push(theirs);
    }
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_err());
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    assert_eq!(bench.server.clients(), CLIENTS + 1);
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_err());
    bench.by_hand(20).unwrap();
    let mut locker = bench.holds_by_hand(20);
    assert_eq!(bench.server.clients(), CLIENTS + 1);
    locker.unlocks(&mut bench.server);
    bench.follow(20);
    assert!(!bench.server.locked());
}

#[test]
fn a_lock_program_takes_no_place_from_the_others() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    let mut kept = Vec::new();
    while bench.server.clients() < CLIENTS {
        let (ours, theirs) = UnixStream::pair().unwrap();
        bench.server.welcome(ours).unwrap();
        kept.push(theirs);
    }
    let (ours, last) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_ok());
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_err());
    bench.crashes(0, locker, 20);
    let _next = bench.holds(1, 30);
    assert_eq!(bench.server.clients(), CLIENTS + 1);
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_err());
    drop(last);
    bench.follow(40);
    let (ours, _theirs) = UnixStream::pair().unwrap();
    assert!(bench.server.welcome(ours).is_ok());
}

#[test]
fn a_lock_program_that_breaks_a_rule_is_called_the_lock_program_when_it_is_let_go() {
    let mut bench = Bench::new(Some(block("rude-lock", None)));
    bench.asks(0).unwrap();
    let mut locker = bench.holds(0, 10);
    locker.hand.app.easel.desk.wire.send(999, 0, &[]);
    bench.follow(20);
    super::lifecycle::said_goodbye_to(
        &mut bench.server,
        "the lock program",
        "it sent something that is no valid request",
    );
    assert_eq!(bench.came().len(), 2);
    assert!(bench.server.locked());
}

#[test]
fn the_lock_program_ends_with_bach() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.asks(0).unwrap();
    let _locker = bench.holds(0, 10);
    assert!(bench.life.stop(&mut bench.server).is_some());
    assert_eq!(bench.gone(), [0]);
}

#[test]
fn a_command_is_shown_with_its_arguments_in_the_status() {
    let mut bench = Bench::new(Some(Lock {
        program: Some(Command {
            program: "my lock".to_string(),
            args: vec!["--big".to_string()],
        }),
        ..block("my-lock", None)
    }));
    bench.asks(0).unwrap();
    let shown = LockProgram::Named("\"my lock\" --big".to_string());
    assert_eq!(bench.stands(0).program, Some(shown));
}

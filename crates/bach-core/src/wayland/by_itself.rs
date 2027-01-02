use std::time::Duration;

use bach_config::{HeldOffBy, Lock};

use super::hands::Hand;
use super::idling::{SHOWN, held};
use super::lockers::{Bench, block};
use super::locking::Locker;
use super::{AskOthers, LockedBy};
use crate::control::{LockState, Login};

const MINUTE: Duration = Duration::from_secs(60);

fn after(minutes: Option<u64>) -> Option<Lock> {
    Some(Lock {
        after_minutes: minutes,
        ..block("my-lock", None)
    })
}

fn nothing_holds_it_off(minutes: u64) -> Option<Lock> {
    after(Some(minutes)).map(|lock| Lock {
        held_off_by: Some(HeldOffBy::Nothing),
        ..lock
    })
}

impl Bench {
    pub(super) fn is_unused(&mut self, unused: Duration, ms: u64) {
        let now = self.later(ms);
        self.life.is_unused(unused, None, &mut self.server, now);
        self.follow(ms);
    }

    fn is_unused_in_front(&mut self, unused: Duration, ms: u64) -> bool {
        let now = self.later(ms);
        let held = self
            .life
            .is_unused(unused, Some(&SHOWN), &mut self.server, now);
        self.follow(ms);
        held
    }

    pub(super) fn goes_dark(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.goes_dark(&mut self.server, now);
        self.follow(ms);
    }
}

#[test]
fn the_session_locks_after_five_minutes_without_use_or_as_many_as_the_settings_say() {
    for (written, minutes) in [(None, 5), (Some(1), 1), (Some(1_440), 1_440)] {
        let mut bench = Bench::new(after(written));
        let last = minutes * MINUTE;
        assert_eq!(bench.life.locks_after(), Some(last));
        assert_eq!(bench.stands(0).after, Some(last));
        bench.is_unused(last - Duration::from_millis(1), 10);
        assert!(!bench.server.locked(), "{minutes}");
        assert!(bench.app_hears_keys());
        bench.is_unused(last, 20);
        assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
        assert!(!bench.app_hears_keys());
        assert_eq!(bench.state(20), LockState::Starting);
        assert_eq!(
            bench.says("the session is locked: nobody used the machine"),
            1
        );
        bench.is_unused(10 * last, 30);
        assert_eq!(
            bench.came().len(),
            1,
            "a locked session is not locked again"
        );
    }
}

#[test]
fn nothing_locks_by_time_or_before_dark_with_zero_minutes_or_without_a_lock_block() {
    for lock in [after(Some(0)), None] {
        let mut bench = Bench::new(lock);
        assert_eq!(bench.life.locks_after(), None);
        bench.is_unused(1_000_000 * MINUTE, 10);
        bench.goes_dark(20);
        assert!(!bench.server.locked());
        assert_eq!(bench.started(), 0);
        assert!(bench.app_hears_keys());
    }
}

#[test]
fn the_session_locks_before_the_screens_go_dark() {
    let mut bench = Bench::new(after(Some(60)));
    bench.goes_dark(10);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.says("the session is locked: the screens go off"), 1);
    bench.goes_dark(20);
    assert_eq!(bench.came().len(), 1);
}

#[test]
fn the_minutes_of_a_new_settings_file_count_at_once() {
    let mut bench = Bench::new(after(Some(0)));
    bench.is_unused(9 * MINUTE, 10);
    assert!(!bench.server.locked());
    bench.settings(after(Some(10)), 20);
    bench.is_unused(9 * MINUTE, 30);
    assert!(!bench.server.locked());
    bench.settings(after(None), 40);
    bench.is_unused(9 * MINUTE, 50);
    assert!(bench.server.locked());
}

#[test]
fn a_window_that_holds_the_screens_on_holds_the_lock_off_although_no_clock_saw_it_yet() {
    let mut bench = Bench::new(after(None));
    bench.server.offers_idle();
    let mut film = Hand::new(&mut bench.server, "by-itself-film");
    let window = film.shows(&mut bench.server, 300, 200);
    let inhibitor = held(&mut film, &mut bench.server, window.surface);
    assert!(!bench.is_unused_in_front(5 * MINUTE - Duration::from_millis(1), 10));
    assert!(bench.is_unused_in_front(5 * MINUTE, 20));
    assert!(!bench.server.locked());
    film.app.easel.destroy(inhibitor);
    film.heard(&mut bench.server);
    assert!(bench.is_unused_in_front(5 * MINUTE, 30));
    assert!(!bench.server.locked(), "it held until a moment ago");
    assert!(!bench.is_unused_in_front(5 * MINUTE, 40));
    assert!(bench.server.locked());
}

#[test]
fn no_window_holds_the_lock_off_when_the_settings_say_that_nothing_does() {
    let mut bench = Bench::new(after(Some(2)));
    bench.server.offers_idle();
    let mut film = Hand::new(&mut bench.server, "by-itself-strict");
    let window = film.shows(&mut bench.server, 300, 200);
    held(&mut film, &mut bench.server, window.surface);
    assert!(bench.life.apps_hold_the_lock_off());
    assert!(!bench.stands(10).no_app_holds);
    assert!(bench.is_unused_in_front(2 * MINUTE, 10));
    assert!(!bench.server.locked());
    bench.settings(nothing_holds_it_off(2), 20);
    assert!(!bench.life.apps_hold_the_lock_off());
    assert!(bench.stands(20).no_app_holds);
    assert!(!bench.is_unused_in_front(2 * MINUTE - Duration::from_millis(1), 30));
    assert!(!bench.server.locked());
    assert!(!bench.is_unused_in_front(2 * MINUTE, 40));
    assert!(bench.server.locked());
    assert!(
        Bench::new(None).life.apps_hold_the_lock_off(),
        "without a `lock` block"
    );
}

#[test]
fn a_window_holds_nothing_off_behind_another_console_or_when_the_time_ran_out_in_a_sleep() {
    let mut bench = Bench::new(after(None));
    bench.server.offers_idle();
    let mut film = Hand::new(&mut bench.server, "by-itself-behind");
    let window = film.shows(&mut bench.server, 300, 200);
    held(&mut film, &mut bench.server, window.surface);
    assert!(bench.is_unused_in_front(5 * MINUTE, 10));
    bench.is_unused(5 * MINUTE + Duration::from_secs(1), 20);
    assert!(bench.server.locked());
}

#[test]
fn bach_holds_the_lock_from_its_start_until_the_opening() {
    let mut bench = Bench::new(after(None));
    assert!(!bench.life.holds_the_lock());
    bench.is_unused(5 * MINUTE, 10);
    assert!(bench.life.holds_the_lock());
    let _locker = bench.holds(0, 20);
    assert!(bench.life.holds_the_lock());
    bench.opened(30);
    assert!(!bench.life.holds_the_lock());
}

#[test]
fn a_lock_of_another_program_without_a_lock_block_leaves_the_screens_as_they_are() {
    let mut bench = Bench::new(None);
    let _other = Locker::new(&mut bench.server, "by-itself-other");
    bench.follow(10);
    assert!(bench.server.locked());
    assert!(!bench.life.holds_the_lock());
}

enum Word {
    Lock,
    Unlock,
}

impl Bench {
    fn logind_says(&mut self, word: Word, ms: u64) {
        let now = self.later(ms);
        match word {
            Word::Lock => self.life.logind_locks(&mut self.server, now),
            Word::Unlock => self.life.logind_unlocks(&mut self.server, now),
        }
        self.follow(ms);
    }

    fn asks_others(&mut self, ms: u64) -> Vec<AskOthers> {
        let now = self.later(ms);
        std::iter::from_fn(|| self.life.asks_elsewhere(now)).collect()
    }
}

#[test]
fn loginds_word_locks_and_its_other_word_opens_nothing() {
    let mut bench = Bench::new(after(Some(0)));
    bench.logind_says(Word::Unlock, 5);
    assert_eq!(bench.says("logind asked to open the session"), 0);
    bench.logind_says(Word::Lock, 10);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert_eq!(bench.says("the session is locked: logind asked for it"), 1);
    bench.logind_says(Word::Lock, 20);
    assert_eq!(bench.came().len(), 1);
    for ms in [30, 40, 50] {
        bench.logind_says(Word::Unlock, ms);
        assert!(bench.server.locked());
        assert!(!bench.app_hears_keys());
    }
    let refused = "logind asked to open the session, which only a lock program can do";
    assert_eq!(bench.says(refused), 1);
    bench.logind_says(Word::Unlock, 60_100);
    assert_eq!(bench.says(refused), 2);
    assert!(bench.server.locked());
}

#[test]
fn loginds_word_to_lock_is_refused_without_a_lock_block_and_that_is_said_once_a_minute() {
    let mut bench = Bench::new(None);
    for ms in [10, 20, 59_000] {
        bench.logind_says(Word::Lock, ms);
        assert!(!bench.server.locked());
    }
    assert_eq!(bench.says("logind asked to lock the session, but "), 1);
    bench.logind_says(Word::Lock, 60_010);
    assert_eq!(bench.says("logind asked to lock the session, but "), 2);
    assert_eq!(bench.asks_others(100_000), []);
}

#[test]
fn a_lock_in_front_asks_the_other_logins_to_lock_and_one_behind_another_console_asks_nobody() {
    for away in [false, true] {
        let mut bench = Bench::new(after(None));
        bench.life.display_away(away);
        assert_eq!(bench.asks_others(5), []);
        bench.logind_says(Word::Lock, 10);
        let asked: &[AskOthers] = if away { &[] } else { &[AskOthers::Lock(1)] };
        assert_eq!(bench.asks_others(10), asked);
        bench.logind_says(Word::Lock, 20);
        assert_eq!(bench.asks_others(20), []);
        let due = bench.life.asks_elsewhere_at();
        assert_eq!(due, Some(bench.later(3_010)));
        assert_eq!(bench.asks_others(3_010), [AskOthers::Look(1)]);
        assert_eq!(bench.asks_others(3_020), []);
        assert_eq!(bench.asks_others(63_010), [AskOthers::Look(1)]);
    }
}

#[test]
fn the_status_names_the_logins_that_stayed_open_until_the_next_lock() {
    let mut bench = Bench::new(after(None));
    bench.logind_says(Word::Lock, 10);
    let open = |session: &str, console| Login {
        session: session.to_string(),
        console,
    };
    let found = vec![
        open("7", Some(3)),
        open("c4", None),
        open("8\nlock: open", None),
    ];
    bench.life.open_elsewhere(1, found);
    let line = bench.stands(20).line();
    assert_eq!(
        line.lines().last(),
        Some(
            "lock: when Bach last looked, these logins of yours did not say that they are locked: console 3, session c4, a session"
        )
    );
    bench.life.open_elsewhere(1, Vec::new());
    assert!(!bench.stands(20).line().contains("these logins"));
}

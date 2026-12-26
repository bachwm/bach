use bach_config::{Lock, Locking};

use super::LockedBy;
use super::guards::{Pair, guard, guarded, joins, locked, program};
use super::lockers::{Bench, block, says};
use super::locking::{Locker, keys_heard};
use crate::control::{self, BARED, LockState};

fn never_by_time(lock: Lock) -> Option<Lock> {
    Some(Lock {
        after_minutes: Some(0),
        held_off_by: None,
        ..lock
    })
}

impl Bench {
    fn goes_to_sleep(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.goes_to_sleep(&mut self.server, now);
        self.follow(ms);
    }

    fn woke(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.woke(&mut self.server, now);
        self.follow(ms);
    }

    fn slept(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.slept(&mut self.server, now);
        self.follow(ms);
    }

    fn finds_the_session_bared(&mut self, ms: u64) {
        let now = self.later(ms);
        self.life.sleep_bared(now);
    }

    fn bared(&self) -> bool {
        self.stands(100).line().contains(BARED)
    }

    fn types(&mut self, pair: &mut Pair) {
        assert_eq!(keys_heard(&mut pair.locker.hand, &mut self.server), 2);
    }
}

#[test]
fn bach_locks_before_a_sleep_and_a_plain_program_starts_only_after_the_wake_up() {
    let mut bench = Bench::new(never_by_time(block("my-lock", None)));
    bench.goes_to_sleep(10);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(!bench.app_hears_keys());
    assert_eq!(
        bench.says("the session is locked: the machine goes to sleep"),
        1
    );
    bench.tick(60_000);
    assert_eq!(bench.started(), 0);
    bench.woke(60_010);
    assert_eq!(bench.started(), 1);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    let locker = bench.holds(0, 60_020);
    bench.opened_by(locker, 60_030);
}

#[test]
fn a_guarded_program_is_shown_while_the_machine_goes_to_sleep() {
    let mut bench = Bench::new(never_by_time(guarded(None)));
    bench.goes_to_sleep(10);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    let guard = guard(&mut bench, 0, 20);
    assert_eq!(guard.told(), ["lock 1 1"]);
    let pair = joins(&mut bench, guard, 1, 30);
    bench.woke(1_000);
    assert_eq!(pair.guard.told(), ["sleeps 2"]);
    assert_eq!(bench.state(1_000), LockState::Held);
    pair.guard.says("yes password 1 2");
    bench.follow(1_010);
    assert!(!bench.server.locked());
}

#[test]
fn a_sleep_that_nobody_announced_locks_as_soon_as_it_is_found() {
    let mut bench = Bench::new(never_by_time(block("my-lock", None)));
    bench.slept(10);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.says("the session is locked: the machine slept"), 1);
    assert_eq!(bench.started(), 1);
    let locker = bench.holds(0, 20);
    bench.opened_by(locker, 30);
}

#[test]
fn a_start_after_a_sleep_locks_before_anybody_is_asked_about_the_next_lock() {
    let mut bench = Bench::begins(&says(never_by_time(guarded(None))), None, true);
    assert_eq!(bench.server.locked_by(), Some(LockedBy::Bach));
    assert!(!bench.app_hears_keys());
    assert_eq!(bench.says("the session is locked: the machine slept"), 1);
    let guard = guard(&mut bench, 0, 10);
    assert_eq!(guard.told(), ["lock 1 2"]);
    let pair = joins(&mut bench, guard, 1, 20);
    assert_eq!(bench.started(), 2);
    pair.guard.says("yes password 1 2");
    bench.follow(30);
    assert!(!bench.server.locked());

    let bench = Bench::begins(&Locking::Never, None, true);
    assert!(!bench.server.locked());
    assert_eq!(bench.started(), 0);
}

#[test]
fn nothing_locks_at_a_sleep_without_a_lock_block() {
    let mut bench = Bench::new(None);
    bench.goes_to_sleep(10);
    bench.woke(20);
    bench.slept(30);
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
    assert_eq!(bench.started(), 0);
}

#[test]
fn a_plain_program_from_before_a_sleep_is_ended_and_another_one_follows_without_a_restart() {
    for announced in [true, false] {
        let mut bench = Bench::new(Some(block("my-lock", Some(0))));
        bench.asks(0).unwrap();
        let _before = bench.holds(0, 10);
        if announced {
            bench.goes_to_sleep(20);
            bench.tick(1_000);
            assert_eq!(bench.started(), 1);
            bench.woke(1_100);
        } else {
            bench.slept(20);
        }
        bench.tick(1_100);
        assert!(bench.server.locked(), "{announced}");
        assert_eq!(bench.ended(), [1], "{announced}");
        assert_eq!(bench.started(), 2, "{announced}");
        assert_eq!(bench.stands(1_100).left, 0, "{announced}");
        let after = bench.holds(1, 1_200);
        bench.opened_by(after, 1_300);
    }
}

#[test]
fn a_program_asked_for_by_hand_between_the_notices_gets_the_lock_after_the_wake_up() {
    let mut bench = Bench::new(never_by_time(block("my-lock", None)));
    bench.goes_to_sleep(10);
    for ms in [20, 30] {
        bench.by_hand(ms).unwrap();
        assert!(bench.waits_for_the_lock(), "{ms}");
        assert_eq!(bench.state(ms), LockState::AfterTheSleep);
        let says = "the lock program of `bachctl lock take` gets the lock when the machine wakes up, and `my-lock --quick` follows it";
        let line = bench.stands(ms).line();
        assert!(line.contains(says), "{line}");
    }
    bench.tick(5_000);
    assert!(bench.waits_for_the_lock());
    bench.woke(5_010);
    let locker = bench.holds_by_hand(5_020);
    assert_eq!(bench.started(), 0);
    bench.opened_by(locker, 5_030);
}

#[test]
fn a_program_of_the_settings_asked_for_between_the_notices_starts_once_after_the_wake_up() {
    let mut bench = Bench::new(never_by_time(block("my-lock", None)));
    bench.goes_to_sleep(10);
    for ms in [20, 30] {
        let answer = control::answered(control::LOCK_TAKEN_LATER);
        assert_eq!(bench.takes(ms), answer);
        let says = "its lock program `my-lock --quick` starts when the machine wakes up";
        let line = bench.stands(ms).line();
        assert!(line.contains(says), "{line}");
    }
    bench.tick(5_000);
    assert_eq!(bench.started(), 0);
    assert!(bench.gives_nothing());
    bench.woke(5_010);
    assert_eq!(bench.started(), 1);
    let locker = bench.holds(0, 5_020);
    bench.opened_by(locker, 5_030);
}

#[test]
fn a_pause_before_a_restart_goes_on_when_a_sleep_is_called_off() {
    let mut bench = Bench::new(never_by_time(block("crashing-lock", None)));
    bench.asks(0).unwrap();
    for (index, ms) in [(0, 10), (1, 30)] {
        let locker = bench.holds(index, ms);
        bench.crashes(index, locker, ms + 10);
    }
    assert_eq!(bench.state(40), LockState::Waiting { in_ms: 1_000 });
    bench.goes_to_sleep(100);
    assert_eq!(bench.state(100), LockState::Waiting { in_ms: 940 });
    bench.woke(200);
    assert_eq!(bench.state(200), LockState::Waiting { in_ms: 840 });
    assert_eq!(bench.started(), 2);
    bench.goes_to_sleep(300);
    bench.tick(1_100);
    assert_eq!(bench.state(1_100), LockState::AfterTheSleep);
    assert_eq!(bench.started(), 2);
    bench.woke(1_200);
    assert_eq!(bench.started(), 3);
}

#[test]
fn a_session_that_was_opened_just_before_a_sleep_is_locked_again_for_it() {
    for announced in [true, false] {
        let mut bench = Bench::new(Some(block("my-lock", None)));
        bench.asks(0).unwrap();
        let mut locker = bench.holds(0, 10);
        locker.unlocks(&mut bench.server);
        if announced {
            bench.goes_to_sleep(20);
        } else {
            bench.slept(20);
        }
        assert_eq!(bench.says("opened the session"), 1, "{announced}");
        assert_eq!(
            bench.server.locked_by(),
            Some(LockedBy::Bach),
            "{announced}"
        );
        assert!(!bench.app_hears_keys(), "{announced}");
    }
}

#[test]
fn a_yes_from_before_a_sleep_or_during_one_opens_nothing_after_it() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    pair.guard.says("yes password 1 0");
    bench.slept(20);
    assert!(bench.server.locked());
    assert!(!bench.app_hears_keys());
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    bench.goes_to_sleep(20);
    assert_eq!(pair.guard.told(), ["sleeps 1"]);
    for (yes, ms) in [("yes password 1 0", 30), ("yes password 1 1", 40)] {
        pair.guard.says(yes);
        bench.follow(ms);
        assert!(bench.server.locked(), "{yes}");
    }
    bench.woke(1_000);
    assert_eq!(pair.guard.told(), ["sleeps 2"]);
    for yes in ["yes password 1 0", "yes password 1 1"] {
        pair.guard.says(yes);
        bench.follow(1_010);
        assert!(bench.server.locked(), "{yes}");
    }
    pair.guard.says("yes password 1 2");
    bench.follow(1_020);
    assert!(!bench.server.locked());
}

#[test]
fn a_guarded_program_that_heard_a_key_is_started_anew_after_a_sleep_and_another_one_stays() {
    for typed in [false, true] {
        let mut bench = Bench::new(Some(guarded(Some(0))));
        let mut pair = locked(&mut bench);
        if typed {
            bench.types(&mut pair);
        }
        bench.goes_to_sleep(20);
        bench.tick(5_000);
        assert_eq!(bench.started(), 2, "{typed}");
        assert_eq!(bench.ended(), if typed { vec![2] } else { vec![] });
        assert!(bench.server.locked());
        bench.woke(5_010);
        bench.tick(5_010);
        assert_eq!(bench.started(), if typed { 3 } else { 2 });
        assert!(bench.server.locked());
        if typed {
            assert_eq!(program(&bench, 2), "my-lock");
            assert_eq!(pair.guard.told(), ["sleeps 1", "sleeps 2"]);
            let pair = joins(&mut bench, pair.guard, 2, 5_020);
            pair.guard.says("yes password 1 2");
        } else {
            assert_eq!(bench.state(5_010), LockState::Held);
            pair.guard.says("yes password 1 2");
        }
        bench.follow(5_030);
        assert!(!bench.server.locked(), "{typed}");
    }
}

#[test]
fn a_guard_that_reads_nothing_any_more_is_replaced_at_a_sleep() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    let mut ms = 20;
    while bench.says("does not read its line") == 0 {
        assert!(ms < 20_000);
        bench.goes_to_sleep(ms);
        ms += 1;
    }
    assert!(bench.server.locked());
    assert_eq!(bench.ended(), [1, 2]);
    drop(pair);
    bench.woke(20_000);
    bench.tick(21_000);
    assert_eq!(bench.started(), 4);
    let guard = guard(&mut bench, 2, 21_010);
    assert!(guard.told()[0].starts_with("lock 1 "));
}

#[test]
fn the_status_says_when_a_sleep_does_not_wait_for_the_lock() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let said = |bench: &Bench| {
        let line = bench.stands(0).line();
        line.contains("\nlock: degraded: Bach cannot make a sleep wait")
    };
    assert!(!said(&bench));
    bench.life.sleeps_wait(false);
    assert!(said(&bench));
    bench.life.sleeps_wait(true);
    assert!(!said(&bench));
}

#[test]
fn a_sleep_that_began_with_the_open_session_on_the_screens_is_said_until_the_next_one() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.goes_to_sleep(10);
    assert!(!bench.bared());
    bench.finds_the_session_bared(15);
    bench.finds_the_session_bared(16);
    bench.woke(20);
    assert!(bench.bared());
    assert_eq!((bench.says(BARED), bench.notes(BARED)), (1, 1));
    let locker = bench.holds(0, 30);
    bench.opened_by(locker, 40);
    assert!(bench.bared());
    bench.goes_to_sleep(20_000);
    assert!(!bench.bared());
    bench.finds_the_session_bared(20_010);
    bench.slept(40_000);
    assert!(!bench.bared());
}

#[test]
fn a_notice_that_comes_only_after_its_sleep_keeps_what_was_said_about_that_sleep() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    bench.slept(10);
    bench.finds_the_session_bared(10);
    assert!(bench.bared());
    bench.goes_to_sleep(15);
    assert!(bench.bared());
    bench.woke(20);
    assert!(bench.bared());
    assert_eq!((bench.says(BARED), bench.notes(BARED)), (1, 1));
    let locker = bench.holds(bench.started() - 1, 30);
    bench.opened_by(locker, 40);
}

#[test]
fn a_sleep_waits_only_for_a_lock_of_bach_that_no_screen_has_shown_yet() {
    let mut bench = Bench::new(Some(block("my-lock", None)));
    let waits = |bench: &Bench| bench.life.waits_for_its_lock(&bench.server);
    assert!(!waits(&bench));
    bench.server.lock_shown();
    let now = bench.later(10);
    bench.life.goes_to_sleep(&mut bench.server, now);
    assert!(waits(&bench));
    bench.server.lock_shown();
    assert!(!waits(&bench));

    let mut without = Bench::new(None);
    let _other = Locker::new(&mut without.server, "asleep-other");
    without.follow(10);
    assert!(without.server.locked() && without.server.lock_shown_since().is_none());
    assert!(!waits(&without));
}

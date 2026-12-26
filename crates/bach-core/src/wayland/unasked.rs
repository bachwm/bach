use std::time::Duration;

use bach_config::{Lock, Locking};

use super::guards::{checks, guard, is_own, joins, line, locked, own, prepares};
use super::lockers::{Bench, LOCKS, no_lock};
use super::locking::{FINISHED, LOCKED, Locker};
use crate::control::{self, LockChecked, LockProgram, LockState, NoLock};
use crate::starter::Heard;

const CAN: &str = "password\nready";
const FIVE_MINUTES: Duration = Duration::from_secs(300);

type Way = fn(&mut Bench);

fn unasked(looked: &str) -> Bench {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(looked), false);
    prepares(&mut bench, 0, 0);
    bench.forgets();
    bench
}

fn why_not(bench: &mut Bench, ms: u64) -> String {
    let why = bench.asks(ms).unwrap_err();
    assert!(!bench.server.locked());
    let told = bench.life.does_not_lock().unwrap();
    assert_eq!(told.says(), why);
    assert_eq!(bench.life.lock_status(bench.later(ms)), None);
    why
}

fn finds(bench: &Bench, looked: &str) {
    bench.fake.0.borrow_mut().look_says = Some(looked.to_string());
}

fn check(bench: &mut Bench, ms: u64) {
    let now = bench.later(ms);
    let asked = bench.life.lock_check_asked(&mut bench.server, now);
    assert_eq!(asked, Ok(()));
    bench.tick(ms);
    let index = bench.started() - 1;
    assert!(is_own(bench, index));
    prepares(bench, index, ms);
    let who = "Bach asked its password guard and its own lock whether the next lock would work";
    let asked = LockChecked::Asked(who.to_string());
    assert_eq!(bench.life.lock_checked(), asked);
}

fn nothing_locks(bench: &mut Bench, ms: u64) {
    let now = bench.later(ms);
    assert_eq!(bench.life.locks_after(), None);
    bench.is_unused(100 * FIVE_MINUTES, ms);
    bench.goes_dark(ms);
    bench.life.goes_to_sleep(&mut bench.server, now);
    bench.life.woke(&mut bench.server, now);
    bench.life.logind_locks(&mut bench.server, now);
    bench.app_hears_keys();
    bench.presses(&LOCKS);
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
}

#[test]
fn without_a_lock_line_bach_locks_by_itself_once_it_knows_that_the_password_opens_its_lock() {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    let not_yet = NoLock::NotDecided.says();
    assert_eq!(why_not(&mut bench, 0), not_yet);
    nothing_locks(&mut bench, 0);

    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    assert_eq!(bench.started(), 1);
    assert!(is_own(&bench, 0));
    prepares(&mut bench, 0, 10);
    bench.forgets();
    assert_eq!(bench.life.does_not_lock(), None);
    assert_eq!(bench.life.lock_line(), control::NO_LOCK_LINE);
    assert_eq!(bench.life.locks_after(), Some(FIVE_MINUTES));
    assert!(bench.life.apps_hold_the_lock_off());
    assert!(bench.life.leaves_the_console_keys());
    let stands = bench.stands(10);
    assert_eq!(stands.state, LockState::Ready);
    assert_eq!(stands.program, Some(LockProgram::Own));
    assert_eq!(stands.key.as_deref(), Some("Ctrl+Alt+Shift+l"));
    assert_eq!((stands.guard, stands.prepared), (checks(), checks()));
    assert!(stands.unasked);

    let mut pair = locked(&mut bench);
    assert_eq!(bench.state(20), LockState::Held);
    pair.guard.says("yes password 1 0");
    bench.follow(30);
    assert!(!bench.server.locked());
    assert_eq!(pair.locker.told(&mut bench.server), [FINISHED]);
    assert_eq!(bench.state(30), LockState::Ready);
}

#[test]
fn a_lock_that_nobody_asked_for_comes_on_every_way_that_a_lock_block_gives() {
    let ways: [(&str, Way); 6] = [
        ("time", |bench| {
            bench.is_unused(FIVE_MINUTES, 10);
        }),
        ("dark screens", |bench| {
            bench.goes_dark(10);
        }),
        ("a sleep", |bench| {
            let now = bench.later(10);
            bench.life.goes_to_sleep(&mut bench.server, now);
        }),
        ("a sleep that nobody announced", |bench| {
            let now = bench.later(10);
            bench.life.slept(&mut bench.server, now);
        }),
        ("logind", |bench| {
            let now = bench.later(10);
            bench.life.logind_locks(&mut bench.server, now);
        }),
        ("the key", |bench| {
            bench.presses(&LOCKS);
            bench.follow(10);
        }),
    ];
    for (way, locks) in ways {
        let mut bench = unasked(CAN);
        locks(&mut bench);
        assert!(bench.server.locked(), "{way}");
        assert!(bench.life.holds_the_lock(), "{way}");
        assert!(!bench.app_hears_keys(), "{way}");
    }
}

#[test]
fn without_a_lock_line_bach_locks_nothing_when_it_is_not_sure_that_the_password_opens_its_lock() {
    let all_the_same = "; a `lock` block in config.kdl locks all the same";
    for (looked, why) in [
        (
            "no-password this account has no password on this computer\nready",
            format!("this account has no password on this computer{all_the_same}"),
        ),
        (
            "ready",
            format!(
                "it is not known whether this account has a password on this computer{all_the_same}"
            ),
        ),
        (
            "password-unknown nobody answers\nready",
            format!("nobody answers{all_the_same}"),
        ),
        (
            "trouble a module is missing\npassword\nready",
            "Bach's password guard says: a module is missing".to_string(),
        ),
        (
            "unable no service file",
            "Bach's password guard cannot check a password: no service file".to_string(),
        ),
        (
            "password\nwhatever\nready",
            "Bach's password guard sent a word that Bach does not know".to_string(),
        ),
    ] {
        let mut bench = unasked(looked);
        let why = NoLock::Because(why).says();
        assert_eq!(why_not(&mut bench, 10), why);
        nothing_locks(&mut bench, 20);
        assert_eq!(bench.started(), 0, "{why}");
        assert_eq!(bench.life.lock_line(), control::NO_LOCK_LINE);
        let mut locker = Locker::new(&mut bench.server, "unasked-any");
        bench.follow(30);
        bench.server.lock_shown();
        assert_eq!(locker.told(&mut bench.server), [LOCKED]);
        locker.unlocks(&mut bench.server);
        assert!(!bench.server.locked());
    }
}

#[test]
fn without_a_lock_line_bach_locks_nothing_when_its_own_lock_would_fail() {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    line(&bench, 0).says("guarded 2");
    bench.follow(10);
    let why = why_not(&mut bench, 10);
    let begins = "Bach does not lock by itself: Bach's own lock would fail, because it speaks";
    assert!(why.starts_with(begins), "{why}");
    nothing_locks(&mut bench, 20);

    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    let missing = "no such file".to_string();
    bench.told(
        Heard::Failed {
            id: 1,
            why: missing,
        },
        10,
    );
    assert_eq!(
        why_not(&mut bench, 10),
        "Bach does not lock by itself: Bach's own lock would fail, because it could not start: no such file"
    );
}

#[test]
fn another_lock_program_may_lock_an_unasked_session_only_until_bach_locks_it() {
    let mut bench = unasked(CAN);
    let mut locker = Locker::new(&mut bench.server, "unasked-theirs");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(locker.told(&mut bench.server), [LOCKED]);
    assert_eq!(bench.asks(20), Ok(()));
    assert_eq!(bench.started(), 0);
    locker.unlocks(&mut bench.server);
    assert!(!bench.server.locked());
    bench.follow(30);
    assert_eq!(bench.state(30), LockState::Ready);

    bench.presses(&LOCKS);
    assert!(bench.server.locked());
    let mut late = Locker::new(&mut bench.server, "unasked-late");
    assert_eq!(late.told(&mut bench.server), [FINISHED]);
    bench.follow(40);
    let from = bench.started() - 2;
    let guard = guard(&mut bench, from, 50);
    assert_eq!(guard.told(), ["lock 1 0"]);
    let mut pair = joins(&mut bench, guard, from + 1, 50);
    late = Locker::new(&mut bench.server, "unasked-later");
    assert_eq!(late.told(&mut bench.server), [FINISHED]);
    pair.guard.says("yes password 1 0");
    bench.follow(60);
    assert!(!bench.server.locked());
    assert_eq!(pair.locker.told(&mut bench.server), [FINISHED]);
}

#[test]
fn bach_looks_and_locks_anew_right_after_another_lock_program_opened() {
    let mut bench = unasked("no-password it has none\nready");
    let opens = |bench: &mut Bench, name: &str, ms: u64| {
        let mut locker = Locker::new(&mut bench.server, name);
        bench.follow(ms);
        bench.server.lock_shown();
        assert_eq!(locker.told(&mut bench.server), [LOCKED]);
        locker.unlocks(&mut bench.server);
        assert!(!bench.server.locked());
    };
    finds(&bench, CAN);
    opens(&mut bench, "unasked-before", 10);
    bench.follow(20);
    let index = bench.started() - 1;
    prepares(&mut bench, index, 30);
    assert_eq!(bench.state(30), LockState::Ready);

    opens(&mut bench, "unasked-just-now", 40);
    let now = bench.later(50);
    bench.life.logind_locks(&mut bench.server, now);
    bench.follow(50);
    assert!(bench.server.locked());
    assert_eq!(bench.state(50), LockState::Starting);
}

#[test]
fn bach_decides_anew_after_each_look_and_never_while_the_session_is_locked() {
    let mut bench = unasked(CAN);
    assert_eq!(bench.says("the settings have no `lock` line"), 0);
    finds(&bench, "no-password it is gone\nready");
    check(&mut bench, 10);
    let why = why_not(&mut bench, 20);
    assert!(why.contains("it is gone"), "{why}");
    assert_eq!(bench.says("it is gone"), 1);
    assert_eq!(bench.notes("it is gone"), 0);
    assert_eq!(bench.notes(control::NO_LOCK_BY_ITSELF), 1);
    finds(&bench, CAN);
    let started = bench.started();
    bench.reads(&Locking::Unsaid, 30);
    assert_eq!(why_not(&mut bench, 30), why, "the last answer counts");
    prepares(&mut bench, started, 40);
    assert_eq!(bench.state(40), LockState::Ready);
    assert_eq!(bench.says(control::LOCKS_UNASKED), 1);
    check(&mut bench, 50);
    assert_eq!(bench.says(control::LOCKS_UNASKED), 1);
    finds(&bench, "no-password it is gone\nready");
    let started = bench.started();
    bench.reads(&Locking::Unsaid, 52);
    prepares(&mut bench, started, 54);
    assert_eq!(why_not(&mut bench, 54), why, "the file was saved");
    finds(&bench, CAN);
    check(&mut bench, 56);

    bench.forgets();
    let pair = locked(&mut bench);
    finds(&bench, "no-password it is gone\nready");
    bench.tick(60);
    assert_eq!(bench.started(), 2);
    assert_eq!(bench.state(60), LockState::Held);
    pair.guard.says("yes password 1 0");
    bench.follow(70);
    assert_eq!(bench.state(70), LockState::Ready, "the last answer counts");
    bench.tick(5_000);
    bench.follow(5_010);
    prepares(&mut bench, 2, 5_020);
    assert_eq!(why_not(&mut bench, 5_030), why);
}

#[test]
fn a_lock_line_that_comes_or_goes_changes_who_locks_at_once() {
    let mut bench = unasked(CAN);
    bench.reads(&Locking::Never, 10);
    assert_eq!(why_not(&mut bench, 10), no_lock());
    assert_eq!(bench.life.lock_line(), control::NEVER_LOCKS);
    nothing_locks(&mut bench, 20);
    assert_eq!(bench.started(), 0, "nobody is asked beforehand");
    assert!(bench.fake.0.borrow().looks.is_empty());

    bench.reads(&Locking::With(Lock::default()), 30);
    assert_eq!(bench.life.lock_line(), "lock { }");
    assert!(!bench.stands(30).unasked);
    prepares(&mut bench, 0, 40);
    let mut any = Locker::new(&mut bench.server, "unasked-not-any-more");
    assert_eq!(any.told(&mut bench.server), [FINISHED]);

    bench.reads(&Locking::Unsaid, 50);
    let not_yet = NoLock::NotDecided.says();
    assert_eq!(why_not(&mut bench, 50), not_yet);
    prepares(&mut bench, 1, 60);
    assert!(bench.stands(60).unasked);
}

#[test]
fn a_lock_line_that_goes_while_the_session_is_locked_leaves_that_lock_as_it_is() {
    let mut bench = Bench::new(Some(own(None)));
    let mut pair = locked(&mut bench);
    bench.reads(&Locking::Unsaid, 20);
    bench.tick(30);
    assert_eq!(bench.state(30), LockState::Held);
    assert_eq!(bench.started(), 2);
    let mut any = Locker::new(&mut bench.server, "unasked-during");
    assert_eq!(any.told(&mut bench.server), [FINISHED]);
    pair.guard.says("yes password 1 0");
    bench.follow(40);
    assert_eq!(pair.locker.told(&mut bench.server), [FINISHED]);
    assert!(!bench.server.locked());
    bench.tick(5_000);
    bench.follow(5_010);
    prepares(&mut bench, 2, 5_020);
    assert!(bench.stands(5_030).unasked);
}

#[test]
fn bach_locks_no_more_by_itself_once_it_can_start_no_program() {
    let mut bench = unasked(CAN);
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(10);
    bench.life.heard(&mut bench.server, now);
    let why = NoLock::Because(control::STARTER_GONE.to_string()).says();
    assert_eq!(why_not(&mut bench, 20), why);
    nothing_locks(&mut bench, 30);
}

const MINUTE: u64 = 60_000;

fn looks_again(bench: &mut Bench, at: u64) {
    assert_eq!(bench.life.due(), Some(bench.later(at)));
    bench.tick(at - 1);
    assert_eq!(bench.started(), 0, "{at}");
    for _ in 0..2 {
        bench.tick(at);
        assert_eq!(bench.started(), 1, "{at}");
    }
    prepares(bench, 0, at);
    bench.forgets();
}

#[test]
fn a_look_that_finds_nothing_out_is_repeated_five_times_a_minute_apart() {
    let mut bench = unasked("password-unknown nobody answers\nready");
    let why = why_not(&mut bench, 0);
    for minute in 1..=5 {
        looks_again(&mut bench, minute * MINUTE);
        assert_eq!(why_not(&mut bench, minute * MINUTE), why);
    }
    assert_eq!(bench.life.due(), None);
    assert_eq!(bench.says("nobody answers"), 0, "it was said before");

    let mut bench = unasked("password-unknown nobody answers\nready");
    why_not(&mut bench, 0);
    finds(&bench, CAN);
    looks_again(&mut bench, MINUTE);
    assert_eq!(bench.state(MINUTE), LockState::Ready);
    assert_eq!(bench.life.due(), None);

    let mut bench = unasked("no-password it has none\nready");
    why_not(&mut bench, 0);
    assert_eq!(bench.life.due(), None, "a sure answer is not asked again");
}

#[test]
fn a_look_that_finds_nothing_out_changes_nothing_until_five_more_find_nothing_either() {
    let ours = "guarded 2";
    for looked in [
        "password-unknown nobody answers\nready",
        "ready",
        "unable no service file",
        "trouble a module is missing\npassword\nready",
        ours,
    ] {
        let looks = |bench: &mut Bench, ms: u64| {
            bench.tick(ms);
            let index = bench.started() - 1;
            if looked == ours {
                line(bench, index).says(ours);
                bench.follow(ms);
            } else {
                prepares(bench, index, ms);
            }
        };
        let doubts = || {
            let mut bench = unasked(CAN);
            finds(&bench, if looked == ours { CAN } else { looked });
            let now = bench.later(0);
            assert_eq!(bench.life.lock_check_asked(&mut bench.server, now), Ok(()));
            looks(&mut bench, 0);
            assert_eq!(bench.life.does_not_lock(), None, "{looked}");
            assert_eq!(bench.life.locks_after(), Some(FIVE_MINUTES), "{looked}");
            bench
        };
        let mut bench = doubts();
        for minute in 1..=5 {
            assert_eq!(bench.life.does_not_lock(), None, "{looked}");
            looks(&mut bench, minute * MINUTE);
        }
        why_not(&mut bench, 5 * MINUTE);
        assert_eq!(bench.life.due(), None, "{looked}");

        let mut bench = doubts();
        bench.presses(&LOCKS);
        bench.follow(20);
        assert!(bench.server.locked(), "{looked}");
        assert!(bench.life.holds_the_lock(), "{looked}");
        bench.tick(MINUTE);
        assert_ne!(bench.life.due(), Some(bench.later(MINUTE)), "{looked}");
        assert!(bench.server.locked(), "{looked}");

        let mut bench = doubts();
        finds(&bench, CAN);
        bench.tick(MINUTE);
        let index = bench.started() - 1;
        prepares(&mut bench, index, MINUTE);
        assert_eq!(bench.life.due(), None, "{looked}");
        assert_eq!(bench.life.does_not_lock(), None, "{looked}");
    }
}

#[test]
fn an_account_without_a_password_counts_at_once() {
    for more in ["", "trouble a module is missing\n"] {
        let mut bench = unasked(CAN);
        finds(&bench, &format!("{more}no-password it has none\nready"));
        check(&mut bench, 10);
        let why = why_not(&mut bench, 10);
        assert!(why.contains("it has none"), "{why}");
        assert_eq!(bench.life.due(), None);
    }
}

#[test]
fn an_account_without_a_password_does_not_count_for_the_next_look_when_nobody_can_be_asked() {
    let mut bench = unasked("no-password it has none\nready");
    finds(&bench, CAN);
    bench.fake.0.borrow_mut().refuse = true;
    bench.reads(&Locking::Unsaid, 10);
    bench.tick(10);
    bench.fake.0.borrow_mut().refuse = false;
    assert_eq!(bench.life.due(), Some(bench.later(MINUTE + 10)));
    bench.tick(MINUTE + 10);
    prepares(&mut bench, 0, MINUTE + 10);
    assert_eq!(bench.life.does_not_lock(), None);
}

#[test]
fn a_key_right_after_the_look_locks_and_a_look_that_ends_right_after_the_key_changes_nothing() {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    let talk = line(&bench, 0);
    talk.says("guarded 1");
    talk.says("ready");
    bench.tick(10);
    bench.presses(&LOCKS);
    assert!(bench.server.locked());

    let mut bench = unasked(CAN);
    finds(&bench, "no-password it has none\nready");
    let now = bench.later(10);
    let asked = bench.life.lock_check_asked(&mut bench.server, now);
    assert_eq!(asked, Ok(()));
    bench.tick(10);
    let talk = line(&bench, 0);
    talk.says("guarded 1");
    talk.says("ready");
    bench.presses(&LOCKS);
    bench.tick(20);
    bench.follow(20);
    assert!(bench.server.locked());
    assert_eq!(bench.state(20), LockState::Starting);
}

fn sleeps(bench: &mut Bench, ms: u64) {
    let now = bench.later(ms);
    bench.life.goes_to_sleep(&mut bench.server, now);
    bench.life.woke(&mut bench.server, now);
    bench.follow(ms);
}

const MADE_UP_FOR: &str = "the session is locked: the machine slept before Bach knew";

#[test]
fn a_sleep_before_bach_knows_that_the_password_opens_its_lock_locks_once_it_knows() {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), true);
    assert!(!bench.server.locked());
    assert!(is_own(&bench, 0));
    prepares(&mut bench, 0, 10);
    assert!(bench.server.locked());
    assert_eq!(bench.says(MADE_UP_FOR), 1);
    let guard = guard(&mut bench, 1, 20);
    assert_eq!(guard.told(), ["lock 1 2"]);
    let pair = joins(&mut bench, guard, 2, 30);
    pair.guard.says("yes password 1 2");
    bench.follow(40);
    assert!(!bench.server.locked());

    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), false);
    sleeps(&mut bench, 5);
    assert!(!bench.server.locked());
    prepares(&mut bench, 0, 10);
    assert!(bench.server.locked());

    for before_the_look in [true, false] {
        let silent = "password-unknown nobody answers\nready";
        let mut bench = Bench::begins(&Locking::Unsaid, Some(silent), before_the_look);
        prepares(&mut bench, 0, 0);
        bench.forgets();
        if !before_the_look {
            sleeps(&mut bench, 5);
        }
        assert!(!bench.server.locked());
        finds(&bench, CAN);
        bench.tick(MINUTE);
        prepares(&mut bench, 0, MINUTE);
        assert!(bench.server.locked(), "{before_the_look}");
    }
}

#[test]
fn a_wish_to_lock_that_comes_with_the_answer_after_a_sleep_locks_once() {
    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), true);
    let talk = line(&bench, 0);
    talk.says("guarded 1");
    bench.follow(5);
    talk.says("ready");
    let now = bench.later(10);
    bench.life.logind_locks(&mut bench.server, now);
    assert!(bench.server.locked());
    bench.follow(10);
    assert_eq!(bench.says(MADE_UP_FOR), 1);
    assert_eq!(bench.says("the session is locked: "), 1);
}

#[test]
fn a_sleep_is_not_made_up_for_after_a_sure_no_the_last_look_or_another_lock() {
    let mut bench = Bench::begins(
        &Locking::Unsaid,
        Some("no-password it has none\nready"),
        true,
    );
    prepares(&mut bench, 0, 10);
    sleeps(&mut bench, 20);
    finds(&bench, CAN);
    check(&mut bench, 30);
    assert_eq!(bench.life.does_not_lock(), None);
    assert!(!bench.server.locked());

    let mut bench = Bench::begins(&Locking::Unsaid, Some(CAN), true);
    let mut other = Locker::new(&mut bench.server, "unasked-between");
    bench.follow(5);
    bench.server.lock_shown();
    assert_eq!(other.told(&mut bench.server), [LOCKED]);
    other.unlocks(&mut bench.server);
    bench.follow(10);
    assert!(!bench.server.locked());
    let index = bench.started() - 1;
    prepares(&mut bench, index, 20);
    assert_eq!(bench.life.does_not_lock(), None);
    assert!(!bench.server.locked());

    let mut bench = unasked("password-unknown nobody answers\nready");
    sleeps(&mut bench, 10);
    for minute in 1..=5 {
        looks_again(&mut bench, minute * MINUTE);
    }
    finds(&bench, CAN);
    check(&mut bench, 6 * MINUTE);
    assert_eq!(bench.life.does_not_lock(), None);
    assert!(!bench.server.locked(), "it gave up on finding out");
}

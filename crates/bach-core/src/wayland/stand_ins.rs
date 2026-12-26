use bach_config::Lock;

use super::guards::{
    Pair, checks, guard, guarded, is_own, joins, line, locked, own, prepares, program,
};
use super::lockers::{Bench, EMERGENCY, block, no_lock};
use super::locking::{FINISHED, LOCKED, Locker};
use crate::control::{self, LockProgram, LockState, Prepared, WayBack};
use crate::starter::{GUARD, Heard};

const NAMED: &str = "my-lock --quick";

fn plain(fallback: bool, restarts: Option<u64>) -> Lock {
    Lock {
        fallback,
        ..block("my-lock", restarts)
    }
}

fn sooner(restarts: Option<u64>) -> Lock {
    Lock {
        after_minutes: Some(1),
        held_off_by: None,
        ..guarded(restarts)
    }
}

fn failed(id: usize) -> Heard {
    Heard::Failed {
        id: id as u64,
        why: "no such file".to_string(),
    }
}

fn stands_in() -> Option<LockProgram> {
    Some(LockProgram::StandsInFor(NAMED.to_string()))
}

fn started(bench: &Bench) -> Vec<String> {
    (0..bench.started())
        .map(|index| {
            let program = program(bench, index);
            assert_eq!(is_own(bench, index), program == "bach-lock");
            program
        })
        .collect()
}

fn crashes_as_named(bench: &mut Bench, lock: &Lock, index: usize, ms: u64) {
    assert_eq!(program(bench, index), "my-lock");
    if lock.contract == bach_config::LockContract::Plain {
        let locker = bench.holds(index, ms);
        return bench.crashes(index, locker, ms);
    }
    drop(line(bench, index));
    let id = index as u64 + 1;
    bench.told(Heard::Started { id, pid: 9 }, ms);
    bench.follow(ms);
}

#[test]
fn the_lock_of_the_settings_can_be_bachs_own_and_its_guard_opens() {
    let mut bench = Bench::new(Some(own(None)));
    assert_eq!(bench.stands(0).program, Some(LockProgram::Own));
    let pair = locked(&mut bench);
    assert_eq!(started(&bench), [GUARD, "bach-lock"]);
    assert_eq!(bench.says("starting Bach's own lock"), 1);
    assert_eq!(bench.notes("starting Bach's own lock"), 1);
    assert_eq!(bench.stands(10).program, Some(LockProgram::Own));
    assert_eq!(bench.stands(10).next, None);
    pair.guard.says("yes password 1 0");
    bench.follow(20);
    assert!(!bench.server.locked());
}

#[test]
fn from_the_second_failure_on_bachs_own_lock_stands_in_until_the_session_opens() {
    for lock in [guarded(None), plain(true, None)] {
        let mut bench = Bench::new(Some(lock.clone()));
        let with_guard = usize::from(lock == guarded(None));
        bench.asks(0).unwrap();
        crashes_as_named(&mut bench, &lock, with_guard, 10);
        assert_eq!(bench.started(), with_guard + 2, "the same program at once");
        crashes_as_named(&mut bench, &lock, with_guard + 1, 20);
        assert_eq!(bench.state(20), LockState::Waiting { in_ms: 1_000 });
        assert_eq!(bench.stands(20).program, stands_in());
        assert_eq!(bench.says("Bach's own lock starts in 1 s"), 1);
        assert!(!started(&bench).contains(&"bach-lock".to_string()));
        bench.tick(1_020);
        assert_eq!(started(&bench).last().unwrap(), "bach-lock");
        assert_eq!(bench.started(), 4);
        let says = "starting Bach's own lock, which stands in for the lock program";
        assert_eq!(bench.says(&format!("{says} `my-lock`")), 1);
        assert_eq!((bench.notes(says), bench.notes("my-lock")), (1, 0));
        let guards = if with_guard == 1 { 0 } else { 2 };
        let first = guard(&mut bench, guards, 1_030);
        assert_eq!(first.told(), ["lock 1 0"]);
        let pair = joins(&mut bench, first, 3, 1_030);
        assert_eq!(bench.stands(1_030).program, stands_in());
        drop(pair.talk);
        bench.follow(1_040);
        assert_eq!(bench.stands(1_040).program, stands_in());
        bench.tick(3_040);
        assert_eq!(started(&bench).last().unwrap(), "bach-lock");
        assert_eq!((bench.started(), bench.stands(3_040).left), (5, 2));
        let next = joins(&mut bench, pair.guard, 4, 3_050);
        next.guard.says("yes password 1 0");
        bench.follow(3_060);
        assert!(!bench.server.locked());
        let named = LockProgram::Named(NAMED.to_string());
        assert_eq!(bench.stands(3_060).program, Some(named));
        bench.asks(3_070).unwrap();
        assert_eq!(started(&bench).last().unwrap(), "my-lock");
    }
}

#[test]
fn the_last_start_that_is_left_is_bachs_own_lock_where_it_may_stand_in() {
    for (lock, instead) in [
        (guarded(Some(1)), true),
        (plain(true, Some(1)), true),
        (plain(false, Some(1)), false),
    ] {
        let mut bench = Bench::new(Some(lock.clone()));
        bench.asks(0).unwrap();
        let named = bench.started() - 1;
        crashes_as_named(&mut bench, &lock, named, 10);
        let comes = if instead { "bach-lock" } else { "my-lock" };
        assert_eq!(started(&bench).last().unwrap(), comes);
        assert_eq!(bench.stands(10).left, 0);
    }
    for lock in [guarded(Some(0)), plain(true, Some(0))] {
        let mut bench = Bench::new(Some(lock.clone()));
        bench.asks(0).unwrap();
        let named = bench.started() - 1;
        crashes_as_named(&mut bench, &lock, named, 10);
        assert_eq!(bench.state(10), LockState::GaveUp);
        assert!(!started(&bench).contains(&"bach-lock".to_string()));
    }
}

#[test]
fn a_plain_program_never_gives_way_when_the_settings_do_not_allow_it() {
    let lock = plain(false, None);
    let mut bench = Bench::new(Some(lock.clone()));
    bench.asks(0).unwrap();
    let mut now = 10;
    for index in 0..6 {
        crashes_as_named(&mut bench, &lock, index, now);
        if let LockState::Waiting { in_ms } = bench.state(now) {
            now += in_ms;
            bench.tick(now);
        }
    }
    assert_eq!(bench.state(now), LockState::GaveUp);
    assert_eq!(started(&bench), ["my-lock"; 6]);
    assert!(bench.takes(now).starts_with(control::LOCK_TAKEN));
    assert_eq!(started(&bench), ["my-lock"; 7]);
}

#[test]
fn a_program_that_is_missing_gives_way_at_once_where_bachs_own_lock_may_stand_in() {
    for (lock, closes_first, stood) in [false, true].into_iter().flat_map(|closes_first| {
        [
            (guarded(None), &[GUARD, "my-lock", "bach-lock"][..]),
            (plain(true, None), &["my-lock", GUARD, "bach-lock"]),
            (plain(false, None), &["my-lock", "my-lock"]),
        ]
        .map(|(lock, stood)| (lock, closes_first, stood))
    }) {
        let mut bench = Bench::new(Some(lock));
        bench.asks(0).unwrap();
        let missing = bench.started();
        if closes_first {
            bench.fake.0.borrow_mut().started[missing - 1].handed = None;
            bench.follow(5);
            bench.tick(6);
            assert_eq!((bench.started(), bench.ended()), (missing, vec![]));
        }
        bench.told(failed(missing), 10);
        assert_eq!(started(&bench), stood);
        let named = LockProgram::Named(NAMED.to_string());
        let misfit = "could not start: no such file".to_string();
        assert_eq!(bench.stands(10).misfits, [(named.clone(), misfit)]);
        assert_eq!(bench.notes("no such file") + bench.notes("my-lock"), 0);
        let instead = stood.contains(&"bach-lock");
        let shown = if instead { stands_in() } else { Some(named) };
        assert_eq!(bench.stands(10).program, shown);
        assert_eq!(bench.stands(10).left, 4);
    }
}

#[test]
fn bachs_own_lock_that_cannot_start_leaves_every_restart_to_the_other_program() {
    for lock in [guarded(None), plain(true, None)] {
        for asked_before in [true, false] {
            let mut bench = if asked_before {
                let mut bench = Bench::fresh(Some(lock.clone()));
                if lock == guarded(None) {
                    prepares(&mut bench, 0, 0);
                }
                let ours = bench.started();
                bench.told(failed(ours), 0);
                let found = "could not start: no such file".to_string();
                assert_eq!(bench.stands(0).stands_in, Some(Prepared::Misfits(found)));
                bench.forgets();
                bench
            } else {
                Bench::new(Some(lock.clone()))
            };
            bench.asks(0).unwrap();
            let mut now = 10;
            for _ in 0..2 {
                let named = bench.started() - 1;
                crashes_as_named(&mut bench, &lock, named, now);
                now += 1_000;
                bench.tick(now);
            }
            if !asked_before {
                let ours = bench.started();
                assert_eq!(program(&bench, ours - 1), "bach-lock");
                bench.told(failed(ours), now);
                let misfit = "could not start: no such file".to_string();
                assert_eq!(bench.stands(now).misfits, [(stands_in().unwrap(), misfit)]);
                now += 2_000;
                bench.tick(now);
            }
            let ours = usize::from(!asked_before);
            while bench.state(now) != LockState::GaveUp {
                assert_eq!(started(&bench).last().unwrap(), "my-lock");
                let named = bench.started() - 1;
                crashes_as_named(&mut bench, &lock, named, now);
                now += 8_000;
                bench.tick(now);
            }
            let names = started(&bench);
            let times = |name: &str| names.iter().filter(|started| *started == name).count();
            assert_eq!((times("my-lock"), times("bach-lock")), (6 - ours, ours));
            assert_eq!(bench.stands(now).back, WayBack::Take);
        }
    }
}

#[test]
fn without_a_guard_bachs_own_lock_does_not_stand_in_for_a_plain_program() {
    let lock = plain(true, None);
    let mut bench = Bench::new(Some(lock.clone()));
    bench.asks(0).unwrap();
    crashes_as_named(&mut bench, &lock, 0, 10);
    crashes_as_named(&mut bench, &lock, 1, 20);
    bench.tick(1_020);
    assert_eq!(started(&bench), ["my-lock", "my-lock", GUARD, "bach-lock"]);
    bench.told(failed(3), 1_030);
    assert_eq!(bench.says("the guard of the lock could not start"), 1);
    assert_eq!(bench.ended(), [1, 2, 3, 4]);
    bench.tick(3_030);
    assert_eq!(started(&bench)[4..], ["my-lock"]);
    crashes_as_named(&mut bench, &lock, 4, 3_040);
    bench.tick(7_040);
    assert_eq!(started(&bench)[5..], ["my-lock"]);
    crashes_as_named(&mut bench, &lock, 5, 7_050);
    bench.tick(15_050);
    crashes_as_named(&mut bench, &lock, 6, 15_060);
    assert_eq!(bench.state(15_060), LockState::GaveUp);
    assert_eq!(bench.stands(15_060).back, WayBack::Take);
}

#[test]
fn bachs_own_lock_of_the_settings_that_cannot_start_is_tried_as_often_as_they_say() {
    let mut bench = Bench::new(Some(own(Some(2))));
    bench.asks(0).unwrap();
    bench.told(failed(2), 10);
    assert_eq!(bench.stands(10).back, WayBack::Another);
    bench.tick(10);
    let misfit = (
        LockProgram::Own,
        "could not start: no such file".to_string(),
    );
    assert_eq!(bench.stands(10).misfits, [misfit]);
    for (ours, ms) in [(3, 1_010), (4, 3_010)] {
        bench.tick(ms);
        assert_eq!(bench.started(), ours);
        bench.told(failed(ours), ms);
    }
    bench.tick(60_000);
    assert_eq!(bench.state(60_000), LockState::GaveUp);
    assert_eq!(
        started(&bench),
        [GUARD, "bach-lock", "bach-lock", "bach-lock"]
    );
    assert!(bench.server.locked());
    assert!(bench.takes(60_010).starts_with(control::OWN_LOCK_TAKEN));
}

fn gone(who: LockProgram) -> (LockProgram, String) {
    (who, "could not start: no such file".to_string())
}

fn named() -> LockProgram {
    LockProgram::Named(NAMED.to_string())
}

fn would_fail() -> Option<Prepared> {
    Some(Prepared::Misfits(gone(LockProgram::Own).1))
}

fn locked_without_theirs(asked_before: bool) -> Bench {
    let mut bench = Bench::fresh(Some(guarded(None)));
    if asked_before {
        bench.told(failed(1), 0);
    } else {
        prepares(&mut bench, 0, 0);
    }
    prepares(&mut bench, 1, 0);
    bench.forgets();
    bench.asks(0).unwrap();
    if !asked_before {
        bench.told(failed(2), 0);
    }
    assert_eq!(started(&bench).last().unwrap(), "bach-lock");
    assert_eq!(bench.stands(0).misfits, [gone(named())]);
    bench
}

fn the_last_one_joins(bench: &mut Bench, ms: u64) -> Pair {
    let guards: Vec<usize> = (0..bench.started())
        .filter(|index| program(bench, *index) == GUARD)
        .collect();
    let first = guard(bench, *guards.last().unwrap(), ms);
    first.told();
    joins(bench, first, bench.started() - 1, ms)
}

fn opens(bench: &mut Bench, pair: Pair, ms: u64) {
    pair.guard.says("yes password 1 0");
    bench.follow(ms);
    assert!(!bench.server.locked());
}

#[test]
fn what_could_not_start_is_told_also_while_a_program_run_by_hand_has_the_lock() {
    let mut ours = Bench::fresh(Some(own(Some(0))));
    ours.told(failed(1), 0);
    ours.forgets();
    ours.asks(0).unwrap();
    ours.told(failed(2), 10);
    assert_eq!(ours.state(10), LockState::GaveUp);

    let mut theirs = Bench::fresh(Some(guarded(None)));
    theirs.told(failed(1), 0);
    prepares(&mut theirs, 1, 0);
    theirs.forgets();
    theirs.asks(0).unwrap();
    assert_eq!(theirs.stands(10).program, stands_in());

    for (mut bench, who, after) in [
        (ours, LockProgram::Own, None),
        (theirs, named(), would_fail()),
    ] {
        let told = [gone(who)];
        assert_eq!(bench.stands(10).misfits, told);
        bench.by_hand(20).unwrap();
        let locker = bench.holds_by_hand(30);
        assert_eq!(bench.stands(30).misfits, told);
        drop(locker);
        bench.follow(40);
        assert_eq!(bench.stands(40).misfits, told);
        bench.by_hand(50).unwrap();
        let locker = bench.holds_by_hand(60);
        bench.opened_by(locker, 70);
        assert_eq!(bench.stands(70).misfits, []);
        assert_eq!(bench.stands(70).prepared, after);
    }
}

#[test]
fn bachs_own_lock_that_holds_the_lock_after_all_is_no_longer_said_not_to_fit() {
    for asked_before in [true, false] {
        let mut bench = Bench::fresh(Some(own(Some(1))));
        if asked_before {
            bench.told(failed(1), 0);
        } else {
            prepares(&mut bench, 0, 0);
        }
        bench.forgets();
        bench.asks(0).unwrap();
        assert_eq!(bench.stands(0).misfits.is_empty(), !asked_before);
        bench.told(failed(2), 10);
        assert_eq!(started(&bench), [GUARD, "bach-lock", "bach-lock"]);
        assert_eq!(bench.stands(10).misfits, [gone(LockProgram::Own)]);
        assert_eq!(bench.stands(10).back, WayBack::Another);
        let pair = the_last_one_joins(&mut bench, 20);
        assert_eq!(bench.stands(20).misfits, []);
        assert_eq!(bench.stands(20).prepared.is_none(), asked_before);
        drop(pair.talk);
        bench.follow(30);
        assert_eq!(bench.state(30), LockState::GaveUp);
        assert_eq!(bench.stands(30).misfits, []);
        assert_eq!(bench.stands(30).back, WayBack::Take);
        assert_eq!(bench.says("until `bachctl lock take` starts it anew"), 1);
        assert!(bench.takes(40).starts_with(control::OWN_LOCK_TAKEN));
        assert_eq!(started(&bench)[3..], [GUARD, "bach-lock"]);
    }
}

#[test]
fn a_program_of_the_settings_that_holds_the_lock_after_all_is_no_longer_said_not_to_fit() {
    for asked_before in [true, false] {
        let mut bench = locked_without_theirs(asked_before);
        let ours = bench.started();
        bench.told(failed(ours), 10);
        let ours = gone(stands_in().unwrap());
        assert_eq!(bench.stands(10).misfits, [gone(named()), ours.clone()]);
        bench.tick(1_010);
        assert_eq!(started(&bench).last().unwrap(), "my-lock");
        let pair = the_last_one_joins(&mut bench, 1_020);
        assert_eq!(bench.stands(1_020).misfits, [ours]);
        opens(&mut bench, pair, 1_030);
        assert_eq!(bench.stands(1_030).prepared, None);
        assert_eq!(bench.stands(1_030).program, Some(named()));
    }
}

#[test]
fn settings_saved_during_a_lock_take_no_reason_away() {
    for asked_before in [true, false] {
        for (then, prepared) in [
            (Some(sooner(None)), would_fail()),
            (Some(plain(false, None)), None),
            (None, None),
        ] {
            let mut bench = locked_without_theirs(asked_before);
            for settings in [then.clone(), Some(guarded(None)), then] {
                bench.settings(settings, 10);
                assert_eq!(bench.stands(10).misfits, [gone(named())]);
            }
            let pair = the_last_one_joins(&mut bench, 20);
            assert_eq!(bench.stands(20).misfits, [gone(named())]);
            opens(&mut bench, pair, 30);
            let stands = bench.life.lock_status(bench.later(30));
            assert_eq!(stands.and_then(|stands| stands.prepared), prepared);
        }
    }
}

#[test]
fn a_program_that_the_settings_name_again_is_still_known_not_to_fit() {
    for asked_before in [true, false] {
        for between in [
            None,
            Some(None),
            Some(Some(plain(false, None))),
            Some(Some(own(None))),
        ] {
            let mut bench = locked_without_theirs(asked_before);
            let before = started(&bench);
            if let Some(settings) = between {
                bench.settings(settings, 10);
            }
            bench.settings(Some(sooner(Some(0))), 20);
            assert_eq!(bench.stands(20).misfits, [gone(named())]);
            assert_eq!(started(&bench), before);
            assert!(bench.takes(30).starts_with(control::OWN_LOCK_TAKEN));
            assert_eq!(started(&bench).last().unwrap(), "bach-lock");
            assert_eq!(bench.state(30), LockState::Starting);
            assert_eq!(bench.stands(30).misfits, [gone(named())]);
            let pair = the_last_one_joins(&mut bench, 40);
            assert_eq!(
                (bench.state(40), bench.stands(40).left),
                (LockState::Held, 0)
            );
            opens(&mut bench, pair, 50);
            assert_eq!(bench.stands(50).prepared, would_fail());
            bench.asks(60).unwrap();
            assert_eq!(started(&bench).last().unwrap(), "bach-lock");
        }
    }
}

#[test]
fn another_program_of_the_settings_is_not_blamed_for_the_one_before() {
    for asked_before in [true, false] {
        let mut bench = locked_without_theirs(asked_before);
        let another = Lock {
            contract: bach_config::LockContract::Guarded,
            ..block("another-lock", Some(0))
        };
        bench.settings(Some(another), 10);
        assert_eq!(bench.stands(10).misfits, [gone(named())]);
        assert!(bench.takes(20).starts_with(control::LOCK_TAKEN));
        assert_eq!(started(&bench).last().unwrap(), "another-lock");
        assert_eq!(bench.stands(20).misfits, []);
    }
}

#[test]
fn a_program_that_the_settings_did_not_name_at_the_opening_is_a_new_one() {
    for asked_before in [true, false] {
        for between in [None, Some(own(None))] {
            let mut bench = locked_without_theirs(asked_before);
            bench.settings(between, 10);
            assert_eq!(bench.stands(10).misfits, [gone(named())]);
            let pair = the_last_one_joins(&mut bench, 20);
            opens(&mut bench, pair, 30);
            bench.settings(Some(guarded(None)), 40);
            assert_eq!(bench.stands(40).prepared, None);
            assert_eq!(bench.stands(40).program, Some(named()));
        }
    }
}

#[test]
fn a_lost_starter_does_not_take_away_why_the_program_did_not_fit() {
    for asked_before in [true, false] {
        let mut bench = locked_without_theirs(asked_before);
        bench.fake.0.borrow_mut().gone = true;
        let now = bench.later(10);
        assert!(!bench.life.heard(&mut bench.server, now));
        bench.follow(10);
        assert_eq!(bench.stands(10).misfits, [gone(named())]);
        assert_eq!(bench.stands(10).prepared, would_fail());
        assert_eq!(bench.stands(10).back, WayBack::NoStarter);
    }
}

#[test]
fn what_a_guarded_program_failed_with_at_a_lock_is_told_until_it_is_asked_again() {
    for asked_before in [true, false] {
        let mut bench = locked_without_theirs(asked_before);
        let pair = the_last_one_joins(&mut bench, 10);
        opens(&mut bench, pair, 20);
        assert_eq!(bench.state(20), LockState::Ready);
        assert_eq!(bench.stands(20).prepared, would_fail());
        assert_eq!(bench.stands(20).program, stands_in());
        bench.tick(2_020);
        bench.follow(2_020);
        let asked = bench.started() - 1;
        assert_eq!(program(&bench, asked), "my-lock");
        assert_eq!(bench.stands(2_020).prepared, would_fail());
        prepares(&mut bench, asked, 2_030);
        assert_eq!(bench.stands(2_030).prepared, Some(Prepared::Fits(vec![])));
        assert_eq!(bench.stands(2_030).program, Some(named()));
    }
}

#[test]
fn what_a_plain_program_failed_with_at_a_lock_is_forgotten_when_it_opens() {
    let mut bench = Bench::new(Some(plain(true, None)));
    bench.asks(0).unwrap();
    bench.told(failed(1), 0);
    let pair = the_last_one_joins(&mut bench, 10);
    assert_eq!(bench.stands(10).misfits, [gone(named())]);
    opens(&mut bench, pair, 20);
    assert_eq!(bench.stands(20).prepared, None);
    assert_eq!(bench.stands(20).program, Some(named()));
}

#[test]
fn why_bachs_own_lock_cannot_stand_in_is_told_through_the_whole_lock() {
    let mut bench = Bench::fresh(Some(guarded(None)));
    prepares(&mut bench, 0, 0);
    bench.told(failed(2), 0);
    bench.forgets();
    bench.asks(0).unwrap();
    assert_eq!(bench.stands(0).stands_in, would_fail());
    for settings in [Some(sooner(None)), Some(plain(false, None)), None] {
        bench.settings(settings, 10);
        assert_eq!(bench.stands(10).stands_in, would_fail());
    }
    let pair = the_last_one_joins(&mut bench, 20);
    bench.settings(Some(guarded(None)), 30);
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(40);
    assert!(!bench.life.heard(&mut bench.server, now));
    bench.follow(40);
    assert_eq!(bench.stands(40).stands_in, would_fail());
    assert_eq!(bench.stands(40).back, WayBack::NoStarter);
    opens(&mut bench, pair, 50);
    assert_eq!(bench.stands(50).stands_in, None);
}

#[test]
fn a_guard_that_runs_after_all_lets_bachs_own_lock_stand_in() {
    for speaks in [true, false] {
        let lock = guarded(None);
        let mut bench = Bench::new(Some(lock.clone()));
        bench.asks(0).unwrap();
        bench.told(failed(1), 10);
        assert_eq!(started(&bench), [GUARD, "my-lock", GUARD, "my-lock"]);
        let stands = bench.stands(10);
        let gone = "could not start: no such file".to_string();
        assert_eq!(stands.guard, Some(Prepared::Misfits(gone)));
        assert_eq!(stands.back, WayBack::Another);
        let _guard = if speaks {
            guard(&mut bench, 2, 20)
        } else {
            bench.told(Heard::Started { id: 3, pid: 7 }, 20);
            line(&bench, 2)
        };
        let stands = bench.stands(20);
        assert_eq!((stands.guard, stands.back), (checks(), WayBack::Take));
        crashes_as_named(&mut bench, &lock, 3, 30);
        bench.tick(1_030);
        crashes_as_named(&mut bench, &lock, 4, 1_040);
        assert_eq!(bench.stands(1_040).program, stands_in());
        bench.tick(3_040);
        assert_eq!(started(&bench)[5..], ["bach-lock"]);
    }
}

#[test]
fn bachs_own_lock_that_failed_is_told_of_only_where_the_settings_let_it_come() {
    let mut bench = locked_without_theirs(false);
    bench.told(failed(3), 10);
    let ours = gone(stands_in().unwrap());
    let both = [gone(named()), ours.clone()];
    bench.settings(Some(plain(false, None)), 20);
    assert_eq!(bench.stands(20).misfits, both);
    for (settings, taken, misfits) in [
        (plain(false, None), control::LOCK_TAKEN, vec![]),
        (plain(true, None), control::LOCK_TAKEN, vec![ours]),
        (
            own(None),
            control::OWN_LOCK_TAKEN,
            vec![gone(LockProgram::Own)],
        ),
    ] {
        bench.settings(Some(settings), 30);
        assert!(bench.takes(40).starts_with(taken));
        assert_eq!(bench.stands(40).misfits, misfits);
    }
}

#[test]
fn without_a_lock_block_the_status_says_why_bachs_own_lock_does_not_come() {
    let mut bench = Bench::new(None);
    let _other = Locker::new(&mut bench.server, "stand-ins-nobody");
    bench.follow(0);
    assert!(bench.takes(10).starts_with(control::OWN_LOCK_TAKEN));
    bench.told(failed(2), 20);
    let stands = bench.stands(20);
    assert_eq!(stands.state, LockState::GaveUp);
    assert_eq!(stands.misfits, [gone(LockProgram::Own)]);
    assert_eq!(stands.back, WayBack::Another);
    assert_eq!(bench.takes(30), control::unclear(control::NO_LOCK_TO_TAKE));
}

#[test]
fn what_did_not_fit_is_forgotten_with_the_program_of_the_settings() {
    for asked_before in [true, false] {
        let mut bench = locked_without_theirs(asked_before);
        let told = [gone(named())];
        for (settings, misfits) in [(sooner(None), &told[..]), (plain(false, None), &[])] {
            bench.settings(Some(settings), 20);
            assert_eq!(bench.stands(20).misfits, told);
            bench.by_hand(30).unwrap();
            let _locker = bench.holds_by_hand(40);
            assert_eq!(bench.stands(40).misfits, misfits);
        }
    }
}

#[test]
fn the_emergency_key_counts_as_a_failure_and_brings_bachs_own_lock_the_second_time() {
    let mut bench = Bench::new(Some(guarded(None)));
    let pair = locked(&mut bench);
    for (index, comes) in [(2, "my-lock"), (3, "bach-lock"), (4, "bach-lock")] {
        bench.presses(&EMERGENCY);
        bench.follow(index);
        assert_eq!(
            (bench.started(), started(&bench).last().unwrap().as_str()),
            (index as usize + 1, comes)
        );
    }
    assert!(pair.guard.told().is_empty());
    assert!(bench.server.locked());
}

#[test]
fn a_lock_that_nobody_started_can_be_taken_with_bachs_own_lock_also_without_a_lock_block() {
    let mut bench = Bench::new(None);
    let mut other = Locker::new(&mut bench.server, "stand-ins-other");
    bench.follow(10);
    bench.server.lock_shown();
    assert_eq!(other.told(&mut bench.server), [LOCKED]);
    assert!(bench.takes(20).starts_with(control::OWN_LOCK_TAKEN));
    assert_eq!(other.told(&mut bench.server), [FINISHED]);
    assert_eq!(started(&bench), [GUARD, "bach-lock"]);
    assert_eq!(bench.stands(20).program, Some(LockProgram::Own));
    let first = guard(&mut bench, 0, 30);
    assert_eq!(first.told(), ["lock 0 0"]);
    let pair = joins(&mut bench, first, 1, 30);
    other.asks_to_open();
    bench.follow(40);
    assert!(bench.server.locked());
    pair.guard.says("yes password 0 0");
    bench.follow(50);
    assert!(!bench.server.locked());
    bench.tick(10_000);
    assert_eq!(bench.started(), 2, "nobody is asked to prepare");
    assert_eq!(bench.life.lock_status(bench.later(10_000)), None);
    assert_eq!(bench.asks(10_000), Err(no_lock()));
    let mut free = Locker::new(&mut bench.server, "stand-ins-free");
    bench.follow(10_010);
    bench.server.lock_shown();
    assert_eq!(free.told(&mut bench.server), [LOCKED]);
}

#[test]
fn bachs_own_lock_follows_a_program_run_by_hand_when_the_settings_name_no_other() {
    for (lock, comes) in [
        (None, "bach-lock"),
        (Some(own(None)), "bach-lock"),
        (Some(guarded(None)), "my-lock"),
        (Some(plain(false, None)), "my-lock"),
    ] {
        let mut bench = Bench::new(lock.clone());
        let _before = Locker::new(&mut bench.server, "stand-ins-before");
        if lock.is_none() {
            bench.follow(0);
        } else {
            bench.asks(0).unwrap();
        }
        bench.by_hand(10).unwrap();
        bench.follow(10);
        let by_hand = bench.holds_by_hand(20);
        let follows = match comes {
            "bach-lock" => LockProgram::Own,
            _ => LockProgram::Named(NAMED.to_string()),
        };
        assert_eq!(bench.stands(20).program, Some(follows));
        drop(by_hand);
        bench.follow(30);
        assert_eq!(started(&bench).last().unwrap(), comes, "{lock:?}");
        assert!(bench.server.locked());
    }
}

#[test]
fn a_lock_that_was_given_up_says_that_bachs_own_can_come_once_the_block_is_gone() {
    let mut bench = Bench::new(Some(plain(false, Some(0))));
    bench.asks(0).unwrap();
    let locker = bench.holds(0, 10);
    bench.settings(None, 20);
    bench.crashes(0, locker, 20);
    assert_eq!(bench.state(20), LockState::GaveUp);
    assert_eq!(bench.stands(20).back, WayBack::Own);
    let says = "until `bachctl lock take` starts Bach's own lock";
    assert_eq!(bench.says(says), 1);
    assert!(bench.takes(30).starts_with(control::OWN_LOCK_TAKEN));
    assert_eq!(started(&bench), ["my-lock", GUARD, "bach-lock"]);
}

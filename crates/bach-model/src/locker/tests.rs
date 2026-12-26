use super::*;

const AT: Time = Time(1_000);
const LATER: Time = Time(100_000);

fn command(words: &[&str], contract: Contract) -> Program {
    Program {
        command: words.iter().map(|word| (*word).to_string()).collect(),
        contract,
    }
}

fn named(program: &Program, fallback: bool, restarts: usize) -> Option<Rules> {
    Some(Rules {
        program: Some(program.clone()),
        fallback,
        restarts,
    })
}

fn rules(contract: Contract, fallback: bool, restarts: usize) -> Option<Rules> {
    named(&command(&["my-lock"], contract), fallback, restarts)
}

fn named_by(locker: &Locker) -> Program {
    let rules = locker.configured.as_ref().map(|named| &named.rules);
    let program = rules.and_then(|rules| rules.program.clone());
    program.expect("the settings name no lock program")
}

fn ours(restarts: usize) -> Option<Rules> {
    Some(Rules {
        program: None,
        fallback: false,
        restarts,
    })
}

fn guarded(restarts: usize) -> Locker {
    Locker::new(rules(Contract::Guarded, false, restarts), true)
}

fn plain(fallback: bool, restarts: usize) -> Locker {
    Locker::new(rules(Contract::Plain, fallback, restarts), true)
}

fn started(acts: &[Act]) -> Option<(Run, Who)> {
    acts.iter().find_map(|act| match act {
        Act::Start(run, who) => Some((*run, *who)),
        _ => None,
    })
}

fn program(locker: &Locker) -> (Run, Who) {
    locker.alive().expect("no lock program runs")
}

fn held(locker: &mut Locker, now: Time) -> (Run, Who) {
    let (run, who) = program(locker);
    assert!(locker.asks(run, now), "{run:?} did not get the lock");
    (run, who)
}

fn does_not_fit(locker: &mut Locker) {
    let acts = locker.looked_at(&named_by(locker), false);
    assert!(acts.is_empty(), "{acts:?}");
}

fn waits_for(locker: &Locker) -> Option<(Time, Who, Start)> {
    match locker.standing() {
        Standing::Waiting { at, who, start } => Some((at, who, start)),
        _ => None,
    }
}

fn guards_yes(locker: &Locker) -> Yes {
    Yes::Guard {
        run: locker.guard().expect("no guard runs"),
        lock: locker.lock_number(),
        sleep: locker.sleep_number(),
    }
}

fn who_comes(mut locker: Locker, failure: Failure) -> Vec<Who> {
    let mut now = AT;
    let mut came = Vec::new();
    let mut acts = locker.lock(now);
    while let Some((run, who)) = started(&acts) {
        came.push(who);
        assert_eq!(locker.broken(), None);
        now = now.after(1);
        let failure = if matches!(who, Who::Named(_)) {
            failure
        } else {
            Failure::Gone
        };
        acts = locker.ended(run, failure, now);
        if started(&acts).is_none()
            && let Some(due) = locker.due()
        {
            now = due;
            acts = locker.tick(now);
        }
    }
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert_eq!(locker.guard(), None);
    assert!(locker.is_locked());
    came
}

#[test]
fn without_a_lock_block_nothing_locks() {
    let mut locker = Locker::new(None, true);
    assert!(!locker.can_lock());
    assert!(locker.lock(AT).is_empty());
    assert_eq!(locker.standing(), Standing::Open);
    assert_eq!(locker.lock_number(), 0);
    assert_eq!(locker.take(None, AT), Err(NotTaken::Open));
}

#[test]
fn a_guarded_program_comes_with_a_guard_and_the_guards_yes_opens() {
    let mut locker = guarded(5);
    let acts = locker.lock(AT);
    let [
        Act::StartGuard(guard),
        Act::Start(run, Who::Named(Contract::Guarded)),
    ] = acts[..]
    else {
        panic!("{acts:?}");
    };
    assert_ne!(guard, run);
    assert!(locker.asks(run, AT.after(5)));
    assert!(!locker.asks(run, AT.after(6)), "it got the lock twice");
    assert_eq!(locker.due(), None);
    let yes = guards_yes(&locker);
    assert_eq!(
        locker.says_yes(yes, false, LATER),
        [Act::Open, Act::End(guard)]
    );
    assert!(!locker.is_locked());
    assert_eq!(locker.due(), Some(LATER.after(LEAVES_WITHIN_MS)));
    assert!(locker.tick(LATER.after(LEAVES_WITHIN_MS - 1)).is_empty());
    assert_eq!(
        locker.tick(LATER.after(LEAVES_WITHIN_MS)),
        [Act::End(run)],
        "a program that does not leave is not ended"
    );
    assert_eq!(locker.due(), None);
}

#[test]
fn a_plain_program_comes_without_a_guard_and_opens_by_itself() {
    let mut locker = plain(false, 5);
    let acts = locker.lock(AT);
    let [Act::Start(run, Who::Named(Contract::Plain))] = acts[..] else {
        panic!("{acts:?}");
    };
    assert!(
        locker.says_yes(Yes::Program(Run(99)), false, AT).is_empty(),
        "a program that does not hold the lock opened"
    );
    assert!(locker.is_locked());
    held(&mut locker, AT);
    assert_eq!(
        locker.says_yes(Yes::Program(run), false, LATER),
        [Act::Open]
    );
    assert_eq!(
        locker.ended(run, Failure::Gone, LATER.after(5)),
        [Act::End(run)]
    );
    assert_eq!(locker.due(), None);
    assert!(!locker.is_locked());
}

#[test]
fn a_program_that_ends_opens_nothing_and_a_guarded_one_cannot_open() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let acts = locker.says_yes(Yes::Program(run), false, AT);
    assert!(!acts.contains(&Act::Open), "{acts:?}");
    assert!(locker.is_locked());
    let (run, _) = held(&mut locker, AT);
    let acts = locker.ended(run, Failure::Gone, AT);
    assert!(!acts.contains(&Act::Open), "{acts:?}");
    assert!(locker.is_locked());
}

#[test]
fn the_same_program_comes_once_more_and_then_ours_where_it_may_stand_in() {
    let named = Who::Named(Contract::Guarded);
    let cases = [
        (
            5,
            vec![named, named, Who::Own, Who::Own, Who::Own, Who::Own],
        ),
        (2, vec![named, named, Who::Own]),
        (1, vec![named, Who::Own]),
        (0, vec![named]),
    ];
    for (restarts, expected) in cases {
        assert_eq!(who_comes(guarded(restarts), Failure::Gone), expected);
        let expected: Vec<Who> = expected
            .into_iter()
            .map(|who| match who {
                Who::Named(_) => Who::Named(Contract::Plain),
                who => who,
            })
            .collect();
        assert_eq!(who_comes(plain(true, restarts), Failure::Gone), expected);
    }
}

#[test]
fn ours_never_stands_in_for_a_plain_program_that_the_settings_do_not_allow_it_for() {
    for restarts in [0, 1, 2, 5, 20] {
        for failure in [Failure::Gone, Failure::Misfit] {
            assert_eq!(
                who_comes(plain(false, restarts), failure),
                vec![Who::Named(Contract::Plain); restarts + 1]
            );
        }
        let mut locker = plain(false, restarts);
        does_not_fit(&mut locker);
        assert_eq!(
            who_comes(locker, Failure::Gone),
            vec![Who::Named(Contract::Plain); restarts + 1]
        );
    }
}

#[test]
fn the_named_program_gets_every_restart_when_ours_is_not_there() {
    for restarts in [0, 1, 5, 20] {
        let mut locker = guarded(restarts);
        locker.own_is_there(false);
        assert_eq!(
            who_comes(locker, Failure::Gone),
            vec![Who::Named(Contract::Guarded); restarts + 1]
        );
    }
}

#[test]
fn ours_that_does_not_fit_leaves_the_rest_to_the_named_program() {
    let mut locker = guarded(4);
    does_not_fit(&mut locker);
    let acts = locker.lock(AT);
    let (run, who) = started(&acts).expect("nothing started");
    assert_eq!(who, Who::Own);
    let acts = locker.ended(run, Failure::Misfit, AT);
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Guarded))
    );
}

#[test]
fn a_program_that_does_not_fit_is_not_tried_twice() {
    let named = Who::Named(Contract::Guarded);
    assert_eq!(
        who_comes(guarded(3), Failure::Misfit),
        [named, Who::Own, Who::Own, Who::Own]
    );
    assert_eq!(who_comes(guarded(0), Failure::Misfit), [named]);
    let mut known = guarded(2);
    does_not_fit(&mut known);
    assert_eq!(
        who_comes(known.clone(), Failure::Gone),
        [Who::Own, Who::Own, Who::Own]
    );
    known.configured(rules(Contract::Guarded, false, 0));
    assert_eq!(who_comes(known, Failure::Gone), [Who::Own]);
}

#[test]
fn ours_comes_without_a_pause_for_a_program_that_does_not_fit() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, AT);
    let (run, _) = program(&locker);
    let acts = locker.ended(run, Failure::Misfit, AT);
    assert_eq!(started(&acts).map(|(_, who)| who), Some(Who::Own));
}

#[test]
fn a_new_try_waits_longer_each_time_up_to_eight_seconds() {
    let mut locker = guarded(8);
    locker.lock(AT);
    let mut now = AT;
    for pause in [0, 1_000, 2_000, 4_000, 8_000, 8_000, 8_000, 8_000] {
        let (run, _) = held(&mut locker, now);
        now = now.after(700_000);
        let acts = locker.ended(run, Failure::Gone, now);
        assert_eq!(acts.first(), Some(&Act::End(run)));
        if pause > 0 {
            assert_eq!(started(&acts), None, "no pause of {pause}");
            assert_eq!(locker.due(), Some(now.after(pause)));
            assert!(locker.tick(now.after(pause - 1)).is_empty());
            now = now.after(pause);
            assert!(started(&locker.tick(now)).is_some());
        } else {
            assert!(started(&acts).is_some(), "the first try waits");
        }
        assert_eq!(locker.broken(), None);
    }
    assert_eq!(locker.left(), 0);
}

#[test]
fn a_program_that_does_not_ask_for_the_lock_in_ten_seconds_is_ended() {
    let mut locker = plain(false, 1);
    locker.lock(AT);
    let (run, _) = program(&locker);
    let due = AT.after(ASKS_WITHIN_MS);
    assert_eq!(locker.due(), Some(due));
    assert!(locker.tick(AT.after(ASKS_WITHIN_MS - 1)).is_empty());
    assert!(!locker.asks(run, due), "it got the lock too late");
    let acts = locker.tick(due);
    assert_eq!(acts.first(), Some(&Act::End(run)));
    assert!(started(&acts).is_some());
    assert_eq!(locker.left(), 0);
}

#[test]
fn the_ten_seconds_count_from_when_the_program_really_started() {
    let mut locker = plain(false, 1);
    locker.lock(AT);
    let (run, _) = program(&locker);
    let real = AT.after(3_000);
    locker.launched(run, real);
    let due = real.after(ASKS_WITHIN_MS);
    assert_eq!(locker.due(), Some(due));
    assert!(locker.tick(AT.after(ASKS_WITHIN_MS)).is_empty());
    locker.launched(Run(run.0 + 1), due);
    assert_eq!(locker.due(), Some(due));
    assert!(locker.asks(run, real.after(ASKS_WITHIN_MS - 1)));
    let before = locker.clone();
    locker.launched(run, due);
    assert_eq!(locker, before);
}

#[test]
fn giving_up_is_one_step_and_only_a_person_goes_on_from_there() {
    let mut locker = guarded(0);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let late = guards_yes(&locker);
    let guard = locker.guard().expect("no guard");
    assert_eq!(
        locker.ended(run, Failure::Gone, AT),
        [Act::End(run), Act::End(guard)]
    );
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert!(locker.says_yes(late, false, AT).is_empty());
    assert!(locker.emergency(AT).is_empty());
    assert!(locker.lock(AT).is_empty());
    assert!(locker.sleeps(AT).is_empty());
    assert!(locker.woke(LATER).is_empty());
    assert!(locker.tick(LATER.after(3_600_000)).is_empty());
    assert_eq!(locker.due(), None);
    assert!(locker.is_locked());
    let acts = locker.take(None, LATER).expect("not taken");
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Guarded))
    );
    assert!(locker.is_locked());
    assert_eq!(locker.lock_number(), 1);
}

#[test]
fn taking_the_lock_gives_the_restarts_again() {
    let mut locker = plain(false, 2);
    locker.lock(AT);
    for _ in 0..2 {
        let mut now = AT;
        for _ in 0..3 {
            let (run, _) = program(&locker);
            locker.ended(run, Failure::Gone, now);
            now = locker
                .due()
                .filter(|_| locker.alive().is_none())
                .unwrap_or(now);
            locker.tick(now);
        }
        assert_eq!(locker.standing(), Standing::GaveUp);
        locker.take(None, AT).expect("not taken");
        assert_eq!(locker.left(), 2);
    }
}

#[test]
fn a_guard_that_dies_takes_the_program_along_and_the_pair_uses_one_restart() {
    let mut locker = guarded(3);
    locker.lock(AT);
    let (run, who) = held(&mut locker, AT);
    let guard = locker.guard().expect("no guard");
    let acts = locker.guard_ended(guard, AT);
    assert_eq!(acts[..2], [Act::End(guard), Act::End(run)]);
    assert!(matches!(acts[2], Act::StartGuard(next) if next != guard));
    assert_eq!(started(&acts).map(|(_, who)| who), Some(who));
    assert_eq!(locker.left(), 2);
    assert!(
        locker.guard_ended(guard, AT).is_empty(),
        "the old guard ended twice"
    );
    let guard = locker.guard().expect("no guard");
    let acts = locker.guard_ended(guard, AT);
    assert_eq!(started(&acts), None, "no pause");
    let acts = locker.tick(AT.after(1_000));
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(who),
        "the program was blamed for the guard"
    );
    let guard = locker.guard().expect("no guard");
    locker.guard_ended(guard, LATER);
    let acts = locker.tick(LATER.after(2_000));
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Own),
        "the last start is not ours"
    );
    let (run, _) = program(&locker);
    let guard = locker.guard().expect("no guard");
    assert_eq!(
        locker.guard_ended(guard, LATER),
        [Act::End(guard), Act::End(run)]
    );
    assert_eq!(locker.standing(), Standing::GaveUp);
}

#[test]
fn a_guard_that_dies_during_a_pause_comes_back_with_the_start_that_waits() {
    let mut locker = guarded(5);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
    }
    let before = locker.standing();
    assert_eq!(
        before,
        Standing::Waiting {
            at: AT.after(1_000),
            who: Who::Own,
            start: Start::Again
        }
    );
    let guard = locker.guard().expect("the guard went with the program");
    assert_eq!(locker.guard_ended(guard, AT), [Act::End(guard)]);
    assert_eq!(locker.standing(), before);
    let acts = locker.tick(LATER);
    assert!(matches!(acts[..], [Act::StartGuard(_), Act::Start(..)]));
    assert_eq!(locker.left(), 3);
}

#[test]
fn the_emergency_key_starts_the_next_one_at_once_and_leaves_the_guard_alone() {
    let mut locker = guarded(3);
    locker.lock(AT);
    let guard = locker.guard();
    let mut came = Vec::new();
    for _ in 0..10 {
        let before = program(&locker);
        let acts = locker.emergency(AT);
        let Some((run, who)) = started(&acts) else {
            assert!(acts.is_empty(), "{acts:?}");
            assert_eq!(program(&locker), before);
            continue;
        };
        assert_eq!(acts, [Act::End(before.0), Act::Start(run, who)]);
        came.push(who);
        assert_eq!(locker.broken(), None);
    }
    assert_eq!(
        came,
        [Who::Named(Contract::Guarded), Who::Own, Who::Own],
        "each press is not one restart"
    );
    assert_eq!(locker.guard(), guard);
}

#[test]
fn the_emergency_key_does_nothing_without_a_restart() {
    let mut locker = guarded(0);
    assert!(locker.emergency(AT).is_empty());
    locker.lock(AT);
    let before = locker.clone();
    assert!(locker.emergency(AT).is_empty());
    assert_eq!(locker, before);
}

#[test]
fn the_emergency_key_ends_a_pause_and_uses_only_the_restart_that_waits() {
    let mut locker = plain(false, 3);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
    }
    assert_eq!(locker.left(), 2);
    assert!(started(&locker.emergency(AT)).is_some());
    assert_eq!(locker.left(), 1);
}

#[test]
fn a_plain_program_starts_anew_after_each_sleep_without_using_a_restart() {
    let mut locker = plain(false, 0);
    locker.lock(AT);
    for _ in 0..5 {
        let (run, _) = held(&mut locker, AT);
        assert_eq!(locker.sleeps(AT), [Act::End(run)]);
        assert!(locker.tick(LATER).is_empty(), "it starts before the sleep");
        assert_eq!(locker.due(), None);
        assert!(
            locker.says_yes(Yes::Program(run), false, AT).is_empty(),
            "the program from before the sleep opened"
        );
        let acts = locker.woke(AT);
        assert_eq!(
            started(&acts).map(|(_, who)| who),
            Some(Who::Named(Contract::Plain))
        );
        assert_eq!(locker.broken(), None);
    }
}

#[test]
fn a_guarded_program_that_heard_a_key_goes_at_the_notice_and_comes_back_after_the_sleep() {
    let mut locker = guarded(0);
    locker.lock(AT);
    let (run, who) = held(&mut locker, AT);
    let guard = locker.guard();
    assert!(locker.sleeps(AT).is_empty());
    assert!(locker.woke(AT).is_empty());
    assert_eq!(
        program(&locker).0,
        run,
        "it went without having heard a key"
    );

    locker.keyed();
    assert_eq!(locker.sleeps(AT), [Act::End(run)]);
    assert_eq!(waits_for(&locker), Some((AT, who, Start::AfterSleep)));
    assert_eq!(locker.due(), None);
    assert!(locker.tick(LATER).is_empty(), "it starts before the sleep");
    assert_eq!(locker.guard(), guard, "the guard was replaced");
    let acts = locker.woke(LATER);
    let (next, _) = started(&acts).expect("no new program");
    assert_eq!(acts, [Act::Start(next, who)]);
    assert_eq!(
        locker.due(),
        Some(LATER.after(ASKS_WITHIN_MS)),
        "its ten seconds do not start with it"
    );
    assert_eq!(locker.guard(), guard, "the guard was replaced");
    assert_eq!(locker.broken(), None);

    held(&mut locker, LATER);
    assert!(locker.sleeps(LATER).is_empty());
    locker.keyed();
    let acts = locker.woke(LATER);
    assert_eq!(
        acts.first(),
        Some(&Act::End(next)),
        "a key between the notice and the wake-up was forgotten"
    );
    assert!(started(&acts).is_some());
    assert!(locker.sleeps(LATER).is_empty());
    assert!(locker.woke(LATER).is_empty());
}

#[test]
fn only_the_first_start_of_a_guarded_lock_happens_while_the_machine_goes_to_sleep() {
    let mut locker = plain(false, 5);
    locker.sleeps(AT);
    assert!(locker.lock(AT).is_empty());
    assert!(locker.is_locked());
    assert_eq!(locker.due(), None);
    assert!(started(&locker.woke(LATER)).is_some());

    let mut locker = guarded(5);
    locker.sleeps(AT);
    let (run, _) = started(&locker.lock(AT)).expect("nothing covers the screens before the sleep");
    assert_eq!(locker.ended(run, Failure::Gone, AT), [Act::End(run)]);
    assert_eq!(locker.due(), None);
    assert!(locker.tick(LATER).is_empty());
    assert!(locker.emergency(LATER).is_empty());
    assert_eq!(locker.left(), 5);
    assert!(started(&locker.woke(LATER)).is_some());
    assert_eq!(locker.left(), 4);
    assert!(locker.sleeps(LATER).is_empty());
    assert!(locker.woke(LATER).is_empty());
}

#[test]
fn a_lock_taken_twice_before_the_wake_up_is_one_start_after_it() {
    for (first, last) in [
        (Some(Contract::Plain), Some(Contract::Guarded)),
        (Some(Contract::Guarded), Some(Contract::Plain)),
        (Some(Contract::Guarded), None),
        (None, Some(Contract::Guarded)),
    ] {
        let mut locker = guarded(5);
        locker.lock(AT);
        let (run, _) = held(&mut locker, AT);
        let guard = locker.guard().expect("no guard");
        locker.sleeps(AT);
        assert_eq!(
            locker.take(first, AT),
            Ok(vec![Act::End(run), Act::End(guard)])
        );
        assert_eq!(locker.take(last, AT), Ok(Vec::new()), "{first:?}, {last:?}");
        assert!(locker.tick(LATER).is_empty(), "it starts before the sleep");
        assert!(locker.emergency(LATER).is_empty());
        assert_eq!(locker.due(), None);
        let acts = locker.woke(LATER);
        let (next, who) = started(&acts).expect("the lock that was taken got no program");
        assert_eq!(
            who,
            last.map_or(Who::Named(Contract::Guarded), Who::ByHand),
            "not the one asked for last"
        );
        assert_eq!(
            acts.iter()
                .filter(|act| matches!(act, Act::Start(..)))
                .count(),
            1
        );
        assert_eq!(program(&locker).0, next);
        assert_eq!(
            locker.due(),
            Some(LATER.after(ASKS_WITHIN_MS)),
            "its ten seconds do not start with it"
        );
        assert_eq!(locker.left(), 5);
        assert_eq!(locker.broken(), None);
    }
}

#[test]
fn ours_that_came_for_the_last_start_comes_again_after_a_sleep() {
    for mut locker in [guarded(1), plain(true, 1)] {
        locker.lock(AT);
        let (run, named) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
        let (_, who) = held(&mut locker, AT);
        assert_eq!((who, locker.left()), (Who::Own, 0));
        for _ in 0..3 {
            locker.keyed();
            locker.sleeps(AT);
            let acts = locker.woke(AT);
            assert_eq!(
                started(&acts).map(|(_, who)| who),
                Some(Who::Own),
                "the program that crashed comes for the start after which nothing follows"
            );
            assert_eq!(locker.broken(), None);
            held(&mut locker, AT);
        }

        locker.keyed();
        locker.sleeps(AT);
        locker.own_is_there(false);
        let acts = locker.woke(AT);
        assert_eq!(started(&acts).map(|(_, who)| who), Some(named));
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
        assert_eq!(locker.standing(), Standing::GaveUp);
    }
}

#[test]
fn without_restarts_the_same_program_comes_back_after_a_sleep() {
    for mut locker in [guarded(0), plain(true, 0)] {
        locker.lock(AT);
        let (_, named) = held(&mut locker, AT);
        locker.keyed();
        locker.sleeps(AT);
        let acts = locker.woke(AT);
        assert_eq!(started(&acts).map(|(_, who)| who), Some(named));
    }
}

#[test]
fn a_guard_goes_as_soon_as_no_guarded_program_is_to_come() {
    let mut locker = plain(false, 5);
    locker.lock(AT);
    locker.take(Some(Contract::Guarded), AT).expect("not taken");
    let (run, _) = held(&mut locker, AT);
    let guard = locker.guard().expect("no guard");
    locker.keyed();
    assert_eq!(locker.sleeps(AT), [Act::End(run), Act::End(guard)]);
    assert_eq!(locker.guard(), None);
    assert!(started(&locker.woke(AT)).is_some());
    assert_eq!(locker.guard(), None);
}

#[test]
fn a_yes_from_an_older_lock_sleep_or_guard_opens_nothing() {
    let mut locker = guarded(5);
    locker.sleeps(AT);
    locker.woke(AT);
    locker.lock(AT);
    let first = guards_yes(&locker);
    let Yes::Guard { run, lock, sleep } = first else {
        unreachable!()
    };
    let yes = |run: u64, lock: u64, sleep: u64| Yes::Guard {
        run: Run(run),
        lock,
        sleep,
    };
    for bad in [
        yes(run.0, lock - 1, sleep),
        yes(run.0, lock + 1, sleep),
        yes(run.0, lock, sleep - 1),
        yes(run.0, lock, sleep + 1),
        yes(run.0 - 1, lock, sleep),
        yes(run.0 + 1, lock, sleep),
    ] {
        assert!(locker.says_yes(bad, false, AT).is_empty(), "{bad:?}");
    }
    locker.sleeps(AT);
    assert!(locker.says_yes(first, false, AT).is_empty());
    let during = guards_yes(&locker);
    assert!(locker.says_yes(during, false, AT).is_empty());
    locker.woke(AT);
    assert!(locker.says_yes(first, false, AT).is_empty());
    assert!(
        locker.says_yes(during, false, AT).is_empty(),
        "a yes from before the wake-up opened"
    );
    let now = guards_yes(&locker);
    locker.away(true);
    assert!(locker.says_yes(now, false, AT).is_empty());
    locker.away(false);
    let guard = locker.guard().expect("no guard");
    locker.guard_ended(guard, AT);
    assert!(locker.says_yes(now, false, AT).is_empty());
    assert!(locker.is_locked());
    let yes = guards_yes(&locker);
    assert_eq!(
        locker.says_yes(yes, false, AT).first(),
        Some(&Act::Open),
        "the right yes does not open"
    );
    locker.lock(AT);
    assert!(locker.says_yes(yes, false, AT).is_empty());
}

#[test]
fn a_held_key_puts_the_opening_off_for_two_seconds_at_most() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let yes = guards_yes(&locker);
    assert!(locker.says_yes(yes, true, AT).is_empty());
    assert!(locker.is_locked() && locker.is_opening());
    assert_eq!(locker.keys_up(AT.after(300)).first(), Some(&Act::Open));
    assert!(!locker.is_opening());

    locker.lock(LATER);
    let yes = guards_yes(&locker);
    assert!(locker.says_yes(yes, true, LATER).is_empty());
    assert_eq!(locker.due(), Some(LATER.after(KEYS_UP_WITHIN_MS)));
    assert!(locker.tick(LATER.after(KEYS_UP_WITHIN_MS - 1)).is_empty());
    let again = locker.says_yes(yes, true, LATER.after(1_000));
    assert!(again.is_empty());
    assert_eq!(
        locker.tick(LATER.after(KEYS_UP_WITHIN_MS)).first(),
        Some(&Act::Open),
        "a second yes put the opening off"
    );
    assert!(locker.keys_up(LATER).is_empty());
}

#[test]
fn what_happens_while_keys_are_held_can_still_keep_the_session_locked() {
    type Between = fn(&mut Locker);
    let between: [(&str, Between); 5] = [
        ("a sleep", |locker| {
            locker.sleeps(AT);
            locker.woke(AT);
        }),
        ("a new guard", |locker| {
            let guard = locker.guard().expect("no guard");
            locker.guard_ended(guard, AT);
        }),
        ("a take", |locker| {
            locker.take(None, AT).expect("not taken");
        }),
        ("giving up", |locker| {
            for _ in 0..3 {
                locker.tick(LATER);
                if let Some((run, _)) = locker.alive() {
                    locker.ended(run, Failure::Gone, LATER);
                }
            }
            assert_eq!(locker.standing(), Standing::GaveUp);
        }),
        ("another console", |locker| locker.away(true)),
    ];
    for (what, between) in between {
        let mut locker = guarded(1);
        locker.lock(AT);
        let yes = guards_yes(&locker);
        assert!(locker.says_yes(yes, true, AT).is_empty());
        if what == "giving up" {
            locker.opening = locker.opening.map(|opening| Opening {
                until: Time(u64::MAX),
                ..opening
            });
        }
        between(&mut locker);
        assert_eq!(locker.broken(), None, "{what}");
        assert_eq!(
            locker.is_opening(),
            what == "another console",
            "{what}: the wait for the keys"
        );
        let acts = locker.keys_up(LATER);
        assert!(!acts.contains(&Act::Open), "{what}: {acts:?}");
        assert!(locker.is_locked(), "{what}");
    }
}

#[test]
fn the_guards_yes_holds_when_only_the_program_goes() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let yes = guards_yes(&locker);
    assert!(locker.says_yes(yes, true, AT).is_empty());
    locker.ended(run, Failure::Gone, AT);
    assert_eq!(locker.keys_up(AT).first(), Some(&Act::Open));
}

#[test]
fn a_plain_program_may_end_while_its_opening_waits_for_the_keys() {
    let mut locker = plain(false, 0);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    assert!(locker.says_yes(Yes::Program(run), true, AT).is_empty());
    assert_eq!(locker.ended(run, Failure::Gone, AT), [Act::End(run)]);
    assert!(locker.ended(run, Failure::Gone, AT).is_empty());
    assert_eq!(locker.broken(), None);
    assert_eq!(locker.keys_up(AT), [Act::Open]);
    assert_eq!(locker.due(), None, "a program that is gone still leaves");
}

#[test]
fn a_plain_program_whose_opening_is_not_carried_out_is_replaced() {
    for ends_first in [false, true] {
        let mut locker = plain(false, 1);
        locker.lock(AT);
        let (run, _) = held(&mut locker, AT);
        locker.says_yes(Yes::Program(run), true, AT);
        let mut acts = Vec::new();
        if ends_first {
            acts.extend(locker.ended(run, Failure::Gone, AT));
        }
        locker.away(true);
        acts.extend(locker.keys_up(AT));
        let next = started(&acts).map(|(run, _)| run);
        assert!(next.is_some_and(|next| next != run), "{acts:?}");
        assert_eq!(
            acts.iter().filter(|act| **act == Act::End(run)).count(),
            1,
            "{acts:?}"
        );
        assert_eq!(locker.left(), 0);
        assert_eq!(locker.broken(), None);
    }
}

#[test]
fn a_program_taken_by_hand_hands_back_to_the_one_of_the_settings() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let guard = locker.guard().expect("no guard");
    let acts = locker.take(Some(Contract::Plain), AT).expect("not taken");
    let (hand, _) = program(&locker);
    assert_eq!(
        acts,
        [
            Act::End(run),
            Act::End(guard),
            Act::Start(hand, Who::ByHand(Contract::Plain))
        ]
    );
    held(&mut locker, AT);
    let acts = locker.ended(hand, Failure::Gone, AT);
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Guarded))
    );
    assert_eq!(locker.left(), 4);
    let acts = locker.take(Some(Contract::Guarded), AT).expect("not taken");
    assert!(acts.iter().any(|act| matches!(act, Act::StartGuard(_))));
    let (hand, _) = held(&mut locker, AT);
    locker.keyed();
    assert_eq!(locker.sleeps(AT), [Act::End(hand)]);
    assert_eq!(
        started(&locker.woke(AT)).map(|(_, who)| who),
        Some(Who::Named(Contract::Guarded)),
        "Bach cannot start again what a person started"
    );
    assert_eq!(locker.left(), 5, "a start after a sleep was counted");
}

#[test]
fn a_session_that_an_app_locked_can_be_taken_but_is_not_touched_otherwise() {
    let mut locker = Locker::new(None, true);
    locker.others_locked();
    assert!(locker.is_locked());
    assert!(locker.emergency(AT).is_empty());
    assert!(locker.sleeps(AT).is_empty());
    assert!(locker.woke(AT).is_empty());
    assert_eq!(locker.due(), None);
    locker.configured(rules(Contract::Plain, false, 5));
    assert!(locker.lock(AT).is_empty());
    assert_eq!(locker.standing(), Standing::Others);
    locker.configured(None);
    let acts = locker.take(None, AT).expect("not taken");
    assert_eq!(started(&acts).map(|(_, who)| who), Some(Who::Own));
    locker.others_opened();
    assert!(locker.is_locked(), "an app opened what it had lost");
    let mut without = Locker::new(None, false);
    without.others_locked();
    assert_eq!(without.take(None, AT), Err(NotTaken::NobodyToStart));
    assert_eq!(without.standing(), Standing::Others);
    let hand = without.take(Some(Contract::Plain), AT).expect("not taken");
    let (run, _) = started(&hand).expect("nothing started");
    without.ended(run, Failure::Gone, AT);
    assert_eq!(without.standing(), Standing::GaveUp);
    let mut opened = Locker::new(None, true);
    assert!(opened.others_locked().is_empty());
    opened.others_opened();
    assert!(!opened.is_locked());
}

#[test]
fn without_the_starter_the_lock_goes_on_until_the_next_start() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    assert!(locker.starter_gone().is_empty());
    let before = locker.clone();
    assert!(locker.emergency(AT).is_empty());
    assert_eq!(locker, before);
    assert_eq!(locker.take(None, AT), Err(NotTaken::NoStarter));
    assert_eq!(
        locker.take(Some(Contract::Guarded), AT),
        Err(NotTaken::NoStarter)
    );
    assert_eq!(locker, before);
    let guard = locker.guard().expect("no guard");
    assert_eq!(
        locker.ended(run, Failure::Gone, AT),
        [Act::End(run), Act::End(guard)]
    );
    assert_eq!(locker.standing(), Standing::GaveUp);
    let acts = locker.take(Some(Contract::Plain), AT).expect("not taken");
    assert!(matches!(
        acts[..],
        [Act::Start(_, Who::ByHand(Contract::Plain))]
    ));
    let mut fresh = guarded(5);
    assert!(fresh.starter_gone().is_empty());
    assert!(fresh.lock(AT).is_empty());
    assert_eq!(fresh.standing(), Standing::GaveUp);
}

#[test]
fn a_starter_that_goes_during_a_pause_leaves_no_start_to_wait_for() {
    let mut locker = guarded(5);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, _) = held(&mut locker, AT);
        locker.ended(run, Failure::Gone, AT);
    }
    assert!(waits_for(&locker).is_some());
    let guard = locker.guard().expect("no guard");
    assert_eq!(locker.starter_gone(), [Act::End(guard)]);
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert_eq!(locker.due(), None);
    assert!(locker.is_locked());
}

#[test]
fn new_settings_count_from_the_next_lock_on() {
    let mut locker = guarded(2);
    locker.lock(AT);
    locker.configured(rules(Contract::Plain, false, 9));
    assert_eq!(locker.left(), 2);
    let (run, _) = program(&locker);
    let acts = locker.ended(run, Failure::Gone, AT);
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Guarded))
    );
    locker.configured(None);
    assert!(locker.is_locked());
    assert_eq!(locker.left(), 1);
    locker.configured(rules(Contract::Plain, false, 0));
    let yes = guards_yes(&locker);
    locker.says_yes(yes, false, AT);
    assert!(!locker.is_locked());
    let acts = locker.lock(AT);
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Plain))
    );
    assert_eq!(locker.left(), 0);
}

#[test]
fn the_restarts_start_anew_with_each_opening() {
    let mut locker = guarded(1);
    for _ in 0..3 {
        locker.lock(AT);
        assert_eq!(locker.left(), 1);
        let (run, who) = program(&locker);
        assert_eq!(who, Who::Named(Contract::Guarded));
        locker.ended(run, Failure::Gone, AT);
        assert_eq!(locker.left(), 0);
        let yes = guards_yes(&locker);
        assert_eq!(locker.says_yes(yes, false, AT).first(), Some(&Act::Open));
    }
}

#[test]
fn a_new_lock_ends_a_program_that_has_not_left_yet() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let yes = guards_yes(&locker);
    locker.says_yes(yes, false, AT);
    let acts = locker.lock(AT.after(100));
    assert_eq!(acts.first(), Some(&Act::End(run)));
    assert!(started(&acts).is_some());
    assert_eq!(locker.broken(), None);
    assert!(locker.ended(run, Failure::Gone, AT.after(200)).is_empty());
}

#[test]
fn an_app_that_locks_ends_a_program_that_has_not_left_yet() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = held(&mut locker, AT);
    let yes = guards_yes(&locker);
    locker.says_yes(yes, false, AT);
    locker.configured(None);
    assert_eq!(locker.others_locked(), [Act::End(run)]);
    assert_eq!(locker.standing(), Standing::Others);
    assert_eq!(locker.due(), None);
    assert!(locker.ended(run, Failure::Gone, AT.after(200)).is_empty());
    assert!(locker.tick(LATER).is_empty());
    assert!(locker.others_locked().is_empty());
}

#[test]
fn nothing_pushes_aside_a_yes_that_waits_for_the_keys() {
    for restarts in [0, 1] {
        let mut locker = plain(false, restarts);
        locker.lock(AT);
        let (run, _) = held(&mut locker, AT);
        locker.says_yes(Yes::Program(run), true, AT);
        locker.away(true);
        assert_eq!(locker.ended(run, Failure::Gone, AT), [Act::End(run)]);
        let before = locker.clone();
        for other in [
            Yes::Program(run),
            Yes::Program(Run(run.0 + 1)),
            Yes::Guard {
                run: Run(u64::MAX),
                lock: locker.lock_number(),
                sleep: locker.sleep_number(),
            },
        ] {
            for keys_down in [false, true] {
                assert!(locker.says_yes(other, keys_down, LATER).is_empty());
                assert_eq!(locker, before, "{other:?} did something");
            }
        }
        let due = AT.after(KEYS_UP_WITHIN_MS);
        assert_eq!(locker.due(), Some(due));
        let acts = locker.tick(due);
        assert_eq!(locker.broken(), None);
        if restarts == 0 {
            assert!(acts.is_empty(), "{acts:?}");
            assert_eq!(locker.standing(), Standing::GaveUp);
        } else {
            assert!(matches!(acts[..], [Act::Start(next, _)] if next != run));
        }
    }
}

#[test]
fn a_wait_for_the_keys_ends_with_its_guard() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let yes = guards_yes(&locker);
    locker.says_yes(yes, true, AT);
    let guard = locker.guard().expect("no guard");
    assert!(started(&locker.guard_ended(guard, AT)).is_some());
    assert!(!locker.is_opening());
    assert_eq!(locker.due(), Some(AT.after(ASKS_WITHIN_MS)));

    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, AT);
    let yes = guards_yes(&locker);
    locker.says_yes(yes, true, AT);
    let guard = locker.guard().expect("no guard");
    assert_eq!(locker.guard_ended(guard, AT), [Act::End(guard)]);
    assert!(!locker.is_opening());
    assert_eq!(locker.due(), Some(AT.after(1_000)));

    let mut locker = plain(false, 5);
    locker.lock(AT);
    locker.take(Some(Contract::Guarded), AT).expect("not taken");
    let (run, _) = program(&locker);
    let yes = guards_yes(&locker);
    locker.says_yes(yes, true, AT);
    let acts = locker.ended(run, Failure::Gone, AT);
    assert_eq!(
        started(&acts).map(|(_, who)| who),
        Some(Who::Named(Contract::Plain))
    );
    assert!(!locker.is_opening());
    assert_eq!(locker.due(), Some(AT.after(ASKS_WITHIN_MS)));
}

#[test]
fn whether_a_program_fits_is_known_for_each_program_apart() {
    let [ours, others] = [&["a"], &["b"]].map(|words| command(words, Contract::Guarded));
    let mut locker = Locker::new(named(&ours, false, 5), true);
    locker.lock(AT);
    locker.configured(named(&others, false, 5));
    locker.looked_at(&others, false);
    let (run, _) = program(&locker);
    assert_eq!(
        first(&locker.ended(run, Failure::Gone, AT)),
        Some(Who::Named(Contract::Guarded)),
        "the new program's misfit was held against the one that runs"
    );
    opens(&mut locker);
    assert_eq!(first(&locker.lock(AT)), Some(Who::Own));

    for another in [
        command(&["b"], Contract::Guarded),
        command(&["a", "--big"], Contract::Guarded),
        command(&["a"], Contract::Plain),
    ] {
        let mut locker = Locker::new(named(&ours, false, 5), true);
        locker.lock(AT);
        locker.configured(named(&another, true, 5));
        let (run, _) = program(&locker);
        assert_eq!(
            first(&locker.ended(run, Failure::Misfit, AT)),
            Some(Who::Own)
        );
        assert_eq!(
            first(&locker.take(None, AT).expect("not taken")),
            Some(Who::Named(another.contract)),
            "the old program's misfit was held against {another:?}"
        );
        assert_eq!(locker.left(), 5);
    }
}

#[test]
fn what_is_known_of_a_program_outlives_settings_that_name_it_again() {
    let names = Who::Named(Contract::Guarded);
    let the_same = || rules(Contract::Guarded, false, 0);
    let another = || named(&command(&["b"], Contract::Guarded), false, 0);
    let ways = [
        vec![the_same()],
        vec![rules(Contract::Guarded, true, 4), the_same()],
        vec![another(), the_same()],
        vec![None, the_same()],
    ];
    for saved in ways {
        for found_beforehand in [true, false] {
            let mut locker = guarded(1);
            if found_beforehand {
                does_not_fit(&mut locker);
            }
            locker.lock(AT);
            for rules in saved.clone() {
                locker.configured(rules);
            }
            if !found_beforehand {
                let (run, _) = program(&locker);
                locker.ended(run, Failure::Misfit, AT);
            }
            let told = format!("{saved:?}, found beforehand: {found_beforehand}");
            assert_eq!(locker.next_lock(), Some(Who::Own), "{told}");
            let taken = locker.take(None, AT).expect("not taken");
            assert_eq!(first(&taken), Some(Who::Own), "{told}");
            assert_eq!(locker.left(), 0, "{told}");
            held(&mut locker, AT);
            locker.looked_at(&named_by(&locker), true);
            let taken = locker.take(None, AT).expect("not taken");
            assert_eq!(first(&taken), Some(names), "{told}");
        }
    }

    let mut locker = guarded(1);
    does_not_fit(&mut locker);
    locker.configured(the_same());
    assert_eq!(locker.next_lock(), Some(Who::Own), "nobody asked it again");
    locker.looked_at(&named_by(&locker), true);
    assert_eq!(locker.next_lock(), Some(names));
    does_not_fit(&mut locker);
    locker.configured(another());
    assert_eq!(locker.next_lock(), Some(names), "nobody asked the new one");
}

#[test]
fn who_comes_is_decided_by_what_is_known_when_the_pause_ends() {
    let named = Who::Named(Contract::Guarded);
    let mut locker = guarded(2);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
    }
    let at = AT.after(1_000);
    let guard = locker.guard();
    assert_eq!(waits_for(&locker), Some((at, Who::Own, Start::Again)));
    for (there, who) in [(false, named), (true, Who::Own), (false, named)] {
        assert!(locker.own_is_there(there).is_empty());
        assert_eq!(waits_for(&locker), Some((at, who, Start::Again)));
        assert_eq!(locker.left(), 1);
    }
    let acts = locker.tick(at);
    assert_eq!(started(&acts).map(|(_, who)| who), Some(named));
    assert_eq!(locker.guard(), guard);
    assert_eq!(locker.left(), 0);

    let mut locker = guarded(5);
    locker.lock(AT);
    let guard = locker.guard().expect("no guard");
    locker.guard_ended(guard, AT);
    let guard = locker.guard().expect("no guard");
    locker.guard_ended(guard, AT);
    assert_eq!(waits_for(&locker), Some((at, named, Start::Again)));
    does_not_fit(&mut locker);
    assert_eq!(waits_for(&locker), Some((at, Who::Own, Start::Again)));
}

#[test]
fn a_guard_goes_when_its_lock_is_replaced_during_the_pause() {
    let mut locker = plain(true, 5);
    does_not_fit(&mut locker);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, who) = program(&locker);
        assert_eq!(who, Who::Own);
        locker.ended(run, Failure::Gone, AT);
    }
    let guard = locker.guard().expect("no guard");
    assert_eq!(locker.own_is_there(false), [Act::End(guard)]);
    assert_eq!(
        waits_for(&locker),
        Some((AT.after(1_000), Who::Named(Contract::Plain), Start::Again))
    );

    let mut locker = Locker::new(None, true);
    locker.others_locked();
    locker.take(None, AT).expect("not taken");
    for _ in 0..2 {
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
    }
    let guard = locker.guard().expect("no guard");
    assert_eq!(locker.own_is_there(false), [Act::End(guard)]);
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert_eq!(locker.due(), None);
}

#[test]
fn no_lock_gets_more_than_a_hundred_restarts() {
    for (asked, given) in [(99, 99), (100, 100), (101, 100), (usize::MAX, 100)] {
        let mut locker = plain(false, asked);
        locker.lock(AT);
        assert_eq!(locker.left(), given);
        assert_eq!(
            who_comes(plain(false, asked), Failure::Gone).len(),
            given + 1
        );
    }
}

#[test]
fn twenty_restarts_are_twenty_however_long_each_program_held_the_lock() {
    for mut locker in [guarded(20), plain(false, 20), plain(true, 20)] {
        let mut now = AT;
        locker.lock(now);
        for round in 0..2 {
            for start in 0..=20 {
                let (run, _) = held(&mut locker, now);
                assert_eq!(locker.left(), 20 - start, "round {round}");
                now = now.after(if start % 3 == 0 { 40_000_000 } else { 700 });
                let acts = locker.ended(run, Failure::Gone, now);
                assert_eq!(acts.first(), Some(&Act::End(run)));
                if let Some((at, _, _)) = waits_for(&locker) {
                    now = at;
                    assert!(started(&locker.tick(now)).is_some());
                }
                assert_eq!(locker.broken(), None);
            }
            assert_eq!(locker.standing(), Standing::GaveUp);
            assert!(locker.tick(now.after(40_000_000)).is_empty());
            assert!(locker.is_locked());
            assert!(started(&locker.take(None, now).expect("not taken")).is_some());
            assert_eq!(locker.left(), 20);
        }
    }
}

fn opens(locker: &mut Locker) {
    let yes = match program(locker) {
        (run, who) if who.contract() == Contract::Plain => {
            held(locker, AT);
            Yes::Program(run)
        }
        _ => guards_yes(locker),
    };
    let acts = locker.says_yes(yes, false, AT);
    assert_eq!(acts.first(), Some(&Act::Open));
    assert!(!locker.is_locked());
}

fn first(acts: &[Act]) -> Option<Who> {
    started(acts).map(|(_, who)| who)
}

#[test]
fn what_a_lock_showed_of_ours_and_of_a_plain_program_counts_until_the_opening() {
    let named = Who::Named(Contract::Plain);
    let mut locker = plain(true, 5);
    locker.lock(AT);
    let (run, _) = program(&locker);
    assert_eq!(
        first(&locker.ended(run, Failure::Misfit, AT)),
        Some(Who::Own)
    );
    assert_eq!(
        first(&locker.take(None, AT).expect("not taken")),
        Some(Who::Own),
        "Bach forgot under the lock that the program is not there"
    );
    opens(&mut locker);
    assert_eq!(
        first(&locker.lock(AT)),
        Some(named),
        "nobody looks at a plain program before the lock, so it never came back"
    );
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Misfit, AT);
    let (run, who) = program(&locker);
    assert_eq!(who, Who::Own);
    locker.ended(run, Failure::Misfit, AT);
    let (at, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, named);
    locker.tick(at);
    opens(&mut locker);
    locker.lock(AT);
    let (run, _) = program(&locker);
    assert_eq!(
        first(&locker.ended(run, Failure::Misfit, AT)),
        Some(Who::Own),
        "ours never stands in again after it failed once"
    );
}

#[test]
fn a_guarded_program_that_did_not_fit_comes_back_only_once_it_was_asked_again() {
    let mut locker = guarded(5);
    locker.lock(AT);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Misfit, AT);
    opens(&mut locker);
    assert_eq!(locker.next_lock(), Some(Who::Own));
    locker.looked_at(&named_by(&locker), true);
    assert_eq!(locker.next_lock(), Some(Who::Named(Contract::Guarded)));
}

#[test]
fn a_guard_that_cannot_start_leaves_the_restarts_to_the_plain_program() {
    let named = Who::Named(Contract::Plain);
    let mut locker = plain(true, 5);
    locker.lock(AT);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Misfit, AT);
    let (_, who) = program(&locker);
    assert_eq!(who, Who::Own);
    let guard = locker.guard().expect("no guard");
    locker.guard_cannot_start(guard, AT);
    let (at, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, named, "ours comes again, and it needs the guard");
    assert_eq!(locker.guard(), None);
    locker.tick(at);
    for _ in 0..4 {
        let (run, who) = program(&locker);
        assert_eq!(who, named);
        locker.ended(run, Failure::Gone, at);
        locker.tick(at.after(PAUSES_MS[4]));
    }
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert!(!locker.own_works(), "ours is still thought to work");

    let mut locker = guarded(5);
    locker.lock(AT);
    let guard = locker.guard().expect("no guard");
    let old = Run(guard.0.wrapping_sub(1));
    assert!(locker.guard_cannot_start(old, AT).is_empty());
    let (run, _) = program(&locker);
    assert_eq!(
        first(&locker.ended(run, Failure::Misfit, AT)),
        Some(Who::Own),
        "a guard that is not the one of this lock told something of ours"
    );
}

#[test]
fn a_guard_that_cannot_start_while_ours_waits_puts_somebody_else_in_its_place() {
    let named = Who::Named(Contract::Guarded);
    let mut locker = guarded(5);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, who) = program(&locker);
        assert_eq!(who, named);
        locker.ended(run, Failure::Gone, AT);
    }
    let (at, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, Who::Own);
    let guard = locker.guard().expect("no guard");
    locker.guard_cannot_start(guard, AT);
    let waits = waits_for(&locker).map(|(at, who, _)| (at, who));
    assert_eq!(
        waits,
        Some((at, named)),
        "ours waits, and it needs the guard"
    );
    assert_eq!(locker.broken(), None);

    let mut locker = Locker::new(rules(Contract::Guarded, false, 5), true);
    locker.lock(AT);
    locker.configured(None);
    locker.take(None, AT).expect("ours was refused");
    for _ in 0..2 {
        let (run, who) = program(&locker);
        assert_eq!(who, Who::Own);
        locker.ended(run, Failure::Gone, AT);
    }
    assert!(waits_for(&locker).is_some(), "nobody waits");
    let guard = locker.guard().expect("no guard");
    locker.guard_cannot_start(guard, AT);
    assert_eq!(locker.standing(), Standing::GaveUp, "nobody can come");
}

#[test]
fn ours_that_the_settings_name_comes_for_every_start() {
    for own in [true, false] {
        for (restarts, starts) in [(0, 1), (1, 2), (5, 6)] {
            for failure in [Failure::Gone, Failure::Misfit] {
                let mut locker = Locker::new(ours(restarts), own);
                assert_eq!(locker.next_lock(), Some(Who::Own));
                let mut acts = locker.lock(AT);
                let mut now = AT;
                for start in 1..=starts {
                    let told = format!("{own} {restarts} {failure:?} start {start}");
                    let (run, who) = started(&acts).expect(&told);
                    assert_eq!(who, Who::Own, "{told}");
                    assert_eq!(locker.broken(), None, "{told}");
                    acts = locker.ended(run, failure, now);
                    let Some((at, who, _)) = waits_for(&locker) else {
                        continue;
                    };
                    let pause = PAUSES_MS.get(start - 1).copied().expect(&told);
                    assert_eq!((at, who), (now.after(pause), Who::Own), "{told}");
                    now = at;
                    acts = locker.tick(now);
                }
                assert_eq!(locker.standing(), Standing::GaveUp);
                assert_eq!(locker.own_works(), own && failure == Failure::Gone);
            }
        }
    }
}

#[test]
fn whoever_has_the_lock_after_all_works() {
    let mut locker = Locker::new(ours(1), true);
    locker.lock(AT);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Misfit, AT);
    assert!(!locker.own_works(), "ours did not start");
    let (run, who) = held(&mut locker, AT);
    assert_eq!(who, Who::Own);
    assert!(locker.own_works(), "ours has the lock");
    locker.ended(run, Failure::Gone, AT);
    assert_eq!(locker.standing(), Standing::GaveUp);
    assert!(locker.own_works(), "ours had the lock and can come again");

    let named = Who::Named(Contract::Guarded);
    let mut locker = Locker::new(rules(Contract::Guarded, false, 5), false);
    does_not_fit(&mut locker);
    locker.lock(AT);
    let (run, who) = held(&mut locker, AT);
    assert_eq!(who, named);
    locker.own_is_there(true);
    let acts = locker.ended(run, Failure::Gone, AT);
    assert_eq!(first(&acts), Some(named), "it had the lock, so it fits");
    assert_eq!(locker.next_lock(), Some(named));

    let mut locker = Locker::new(rules(Contract::Guarded, false, 5), false);
    does_not_fit(&mut locker);
    locker.others_locked();
    locker.take(Some(Contract::Guarded), AT).expect("not taken");
    held(&mut locker, AT);
    assert!(!locker.own_works(), "a program run by hand is not ours");
    locker.own_is_there(true);
    assert_eq!(
        locker.next_lock(),
        Some(Who::Own),
        "a program run by hand is not the one of the settings"
    );
}

#[test]
fn a_guard_that_runs_after_all_lets_ours_stand_in_again() {
    let named = Who::Named(Contract::Guarded);
    let mut locker = guarded(5);
    locker.lock(AT);
    let gone = locker.guard().expect("no guard");
    let acts = locker.guard_cannot_start(gone, AT);
    assert_eq!(first(&acts), Some(named));
    assert_eq!((locker.guard_works(), locker.own_works()), (false, false));
    assert!(locker.guard_runs(gone).is_empty());
    assert!(!locker.guard_works(), "a guard that is gone was heard");
    let guard = locker.guard().expect("no guard");
    assert!(locker.guard_runs(guard).is_empty());
    assert_eq!((locker.guard_works(), locker.own_works()), (true, true));
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, AT);
    let (at, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, named);
    locker.tick(at);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, at);
    let (_, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, Who::Own, "the guard runs, and ours does not stand in");
}

#[test]
fn a_guard_that_runs_during_the_pause_puts_ours_in_the_place_of_who_waits() {
    let named = Who::Named(Contract::Guarded);
    let mut locker = guarded(5);
    locker.lock(AT);
    let gone = locker.guard().expect("no guard");
    locker.guard_cannot_start(gone, AT);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, AT);
    let (at, _, _) = waits_for(&locker).expect("nobody waits");
    locker.tick(at);
    let (run, _) = program(&locker);
    locker.ended(run, Failure::Gone, at);
    let (at, who, _) = waits_for(&locker).expect("nobody waits");
    assert_eq!(who, named, "ours comes without its guard");
    let guard = locker.guard().expect("no guard");
    assert!(locker.guard_runs(guard).is_empty());
    let waits = waits_for(&locker).map(|(at, who, _)| (at, who));
    assert_eq!(waits, Some((at, Who::Own)));
    assert_eq!(locker.broken(), None);
}

#[test]
fn a_look_of_the_guard_tells_whether_ours_may_stand_in() {
    let works = |locker: &Locker| (locker.guard_works(), locker.own_works());
    let mut locker = plain(true, 5);
    for (look, before) in [
        (Look::CannotCheck, true),
        (Look::NotStarted, false),
        (Look::CannotCheck, false),
        (Look::Checks, false),
        (Look::NotStarted, true),
        (Look::Checks, false),
    ] {
        assert_eq!(works(&locker), (before, before), "before {look:?}");
        assert!(locker.guard_looked_at(look).is_empty());
        let now = look == Look::Checks;
        assert_eq!(works(&locker), (now, now), "after {look:?}");
        does_not_fit(&mut locker);
        let who = if now {
            Who::Own
        } else {
            Who::Named(Contract::Plain)
        };
        assert_eq!(locker.next_lock(), Some(who), "after {look:?}");
        assert_eq!(first(&locker.clone().lock(AT)), Some(who));
    }
    assert!(locker.own_is_there(false).is_empty());
    assert_eq!(works(&locker), (true, false));

    let mut ours = Locker::new(ours(5), true);
    ours.guard_looked_at(Look::CannotCheck);
    assert_eq!(ours.next_lock(), Some(Who::Own), "the settings name ours");
}

#[test]
fn a_guard_that_cannot_check_a_password_is_known_until_the_opening_or_the_next_look() {
    let mut locker = guarded(5);
    locker.guard_looked_at(Look::CannotCheck);
    locker.lock(AT);
    let guard = locker.guard().expect("no guard");
    assert!(locker.guard_runs(guard).is_empty());
    assert!(!locker.guard_works(), "it runs, and it cannot check");
    let mut now = AT;
    for _ in 0..3 {
        let (run, who) = program(&locker);
        assert_eq!(who, Who::Named(Contract::Guarded), "ours stands in");
        locker.ended(run, Failure::Gone, now);
        if let Some((at, ..)) = waits_for(&locker) {
            now = at;
            locker.tick(now);
        }
    }
    locker.guard_looked_at(Look::NotStarted);
    let guard = locker.guard().expect("no guard");
    locker.guard_runs(guard);
    assert!(!locker.guard_works(), "a start tells nothing of checking");
    opens(&mut locker);
    assert!(locker.guard_works(), "it opened the session");

    locker.guard_looked_at(Look::NotStarted);
    locker.lock(AT);
    let guard = locker.guard().expect("no guard");
    locker.guard_runs(guard);
    assert!(locker.guard_works(), "it runs after all");
}

#[test]
fn a_look_during_a_pause_puts_the_right_one_in_the_place_of_who_waits() {
    let mut locker = guarded(5);
    locker.lock(AT);
    for _ in 0..2 {
        let (run, _) = program(&locker);
        locker.ended(run, Failure::Gone, AT);
    }
    let who = |locker: &Locker| waits_for(locker).map(|(_, who, _)| who);
    assert_eq!(who(&locker), Some(Who::Own));
    let named = Some(Who::Named(Contract::Guarded));
    for (look, comes) in [
        (Look::CannotCheck, named),
        (Look::Checks, Some(Who::Own)),
        (Look::NotStarted, named),
    ] {
        assert!(locker.guard_looked_at(look).is_empty());
        assert_eq!(who(&locker), comes, "{look:?}");
        assert_eq!(locker.broken(), None);
    }
}

#[test]
fn a_lock_can_be_taken_while_somebody_can_be_started() {
    let settings = [
        None,
        ours(5),
        rules(Contract::Plain, false, 5),
        rules(Contract::Guarded, false, 5),
    ];
    for (rules, own) in settings
        .iter()
        .flat_map(|rules| [(rules, true), (rules, false)])
    {
        let mut locker = Locker::new(rules.clone(), own);
        assert_eq!(locker.own_works(), own);
        locker.others_locked();
        let can = rules.is_some() || own;
        assert_eq!(locker.take(None, AT).is_ok(), can, "{rules:?} {own}");
    }
}

#[test]
fn who_the_next_lock_starts_and_who_follows_is_known_before() {
    let contracts = [Contract::Plain, Contract::Guarded];
    let ways = contracts.map(|contract| [false, true].map(|fallback| (Some(contract), fallback)));
    for (contract, fallback) in ways.into_iter().flatten().chain([(None, false)]) {
        for (fits, own) in [(true, true), (true, false), (false, true), (false, false)] {
            for restarts in [0, 1, 5] {
                let told = format!("{contract:?} {fallback} {fits} {own} {restarts}");
                let named = contract.map_or(ours(restarts), |contract| {
                    rules(contract, fallback, restarts)
                });
                let mut locker = Locker::new(named, own);
                if contract.is_some() {
                    locker.looked_at(&named_by(&locker), fits);
                }
                let next = locker.next_lock();
                assert_eq!(first(&locker.lock(AT)), next, "{told}");
                loop {
                    let follows = locker.follows();
                    let (run, _) = program(&locker);
                    let acts = locker.ended(run, Failure::Gone, AT);
                    let who = first(&acts).or(waits_for(&locker).map(|(_, who, _)| who));
                    assert_eq!(who, follows, "{told}");
                    assert_eq!(
                        locker.next_lock(),
                        next,
                        "{told}: this lock's failures count"
                    );
                    let Some((at, _, _)) = waits_for(&locker) else {
                        if locker.standing() == Standing::GaveUp {
                            break;
                        }
                        continue;
                    };
                    locker.tick(at);
                }
                locker.take(None, AT).expect("not taken");
                assert_eq!(locker.next_lock(), next, "{told}");
            }
        }
    }
    let mut locker = Locker::new(None, true);
    assert_eq!((locker.next_lock(), locker.follows()), (None, None));
    locker.others_locked();
    locker.take(Some(Contract::Plain), AT).expect("not taken");
    assert_eq!(locker.follows(), Some(Who::Own));
    locker.starter_gone();
    assert_eq!(locker.follows(), None);
}

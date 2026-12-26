use super::*;

const AT: Time = Time(1_000);

fn started(keeper: &mut Keeper, now: Time) -> Run {
    match keeper.tick(now).as_slice() {
        [Act::Start(run)] => *run,
        other => panic!("no start at {now:?}: {other:?}"),
    }
}

fn in_control(now: Time) -> (Keeper, Run) {
    let mut keeper = Keeper::new(true, now);
    let run = started(&mut keeper, now);
    keeper.took_control(run, now);
    (keeper, run)
}

#[test]
fn a_configured_window_manager_starts_at_once_and_none_starts_without_one() {
    let mut keeper = Keeper::new(true, AT);
    assert_eq!(keeper.keeping(), Keeping::Waiting { at: AT });
    let run = started(&mut keeper, AT);
    assert_eq!(keeper.keeping(), Keeping::Starting { run, since: AT });
    assert!(keeper.tick(AT.after(5)).is_empty());
    keeper.took_control(run, AT.after(5));
    assert_eq!(keeper.keeping(), Keeping::InControl { run, since: AT });
    assert_eq!(keeper.broken(), None);
    let mut none = Keeper::new(false, AT);
    assert!(none.tick(AT.after(60_000)).is_empty());
    assert_eq!(none.keeping(), Keeping::Unconfigured);
}

#[test]
fn a_window_manager_that_takes_no_control_in_ten_seconds_is_ended_and_started_again() {
    let mut keeper = Keeper::new(true, AT);
    let run = started(&mut keeper, AT);
    assert_eq!(keeper.due(), Some(AT.after(TAKE_CONTROL_MS)));
    assert!(keeper.tick(AT.after(TAKE_CONTROL_MS - 1)).is_empty());
    let acts = keeper.tick(AT.after(TAKE_CONTROL_MS));
    assert_eq!(acts.first(), Some(&Act::End(run)));
    assert!(matches!(acts.get(1), Some(Act::Start(next)) if *next != run));
    assert_eq!(keeper.failures(), 1);
}

#[test]
fn failures_wait_longer_each_time_and_five_short_ones_give_up() {
    let (mut keeper, mut run) = in_control(AT);
    let mut now = AT;
    for failure in 0..FAILURES {
        let pause = &PAUSES_MS.get(failure).copied().unwrap_or(0);
        now = now.after(100);
        let acts = keeper.ended(run, Ending::Crashed, now);
        assert_eq!(acts.first(), Some(&Act::End(run)));
        assert_eq!(keeper.failures(), failure + 1);
        if failure + 1 == FAILURES {
            assert_eq!(acts.len(), 1);
            assert_eq!(keeper.keeping(), Keeping::GaveUp);
            break;
        }
        if *pause == 0 {
            assert_eq!(acts.len(), 2);
            run = match acts[1] {
                Act::Start(next) => next,
                Act::End(_) => panic!("{acts:?}"),
            };
        } else {
            assert_eq!(acts.len(), 1);
            assert_eq!(
                keeper.keeping(),
                Keeping::Waiting {
                    at: now.after(*pause)
                }
            );
            assert!(keeper.tick(now.after(pause - 1)).is_empty());
            now = now.after(*pause);
            run = started(&mut keeper, now);
        }
        keeper.took_control(run, now);
        assert_eq!(keeper.broken(), None);
    }
    assert!(keeper.tick(now.after(3_600_000)).is_empty());
    assert_eq!(keeper.broken(), None);
    let acts = keeper.restart(now.after(10));
    assert!(matches!(acts.as_slice(), [Act::Start(_)]));
    assert_eq!(keeper.failures(), 0);
}

#[test]
fn a_window_manager_that_ran_a_minute_starts_its_count_again() {
    let (mut keeper, run) = in_control(AT);
    let acts = keeper.ended(run, Ending::Broke, AT.after(100));
    let run = match acts.as_slice() {
        [Act::End(_), Act::Start(next)] => *next,
        other => panic!("{other:?}"),
    };
    keeper.took_control(run, AT.after(100));
    keeper.ended(run, Ending::Crashed, AT.after(100 + SHORT_MS));
    assert_eq!(keeper.failures(), 1);
}

#[test]
fn a_window_manager_that_stops_is_not_started_again() {
    let (mut keeper, run) = in_control(AT);
    assert_eq!(
        keeper.ended(run, Ending::Stopped, AT.after(5)),
        [Act::End(run)]
    );
    assert_eq!(keeper.keeping(), Keeping::Stopped);
    assert!(keeper.tick(AT.after(60_000)).is_empty());
    assert!(matches!(
        keeper.restart(AT.after(60_000)).as_slice(),
        [Act::Start(_)]
    ));
}

#[test]
fn an_ending_of_a_run_that_is_over_changes_nothing() {
    let (mut keeper, run) = in_control(AT);
    let acts = keeper.ended(run, Ending::Crashed, AT.after(1));
    assert_eq!(acts.len(), 2);
    let before = keeper.clone();
    assert!(keeper.ended(run, Ending::Crashed, AT.after(2)).is_empty());
    keeper.took_control(run, AT.after(2));
    assert_eq!(keeper, before);
}

#[test]
fn the_emergency_key_ends_the_window_manager_for_good_until_a_restart() {
    let (mut keeper, run) = in_control(AT);
    assert_eq!(keeper.emergency(), [Act::End(run)]);
    assert_eq!(keeper.keeping(), Keeping::Dropped);
    assert!(keeper.ended(run, Ending::Crashed, AT.after(1)).is_empty());
    assert!(keeper.tick(AT.after(60_000)).is_empty());
    let acts = keeper.restart(AT.after(60_000));
    assert!(matches!(acts.as_slice(), [Act::Start(next)] if *next != run));
}

#[test]
fn a_restart_ends_the_running_window_manager_and_starts_a_new_one_at_once() {
    let (mut keeper, run) = in_control(AT);
    let acts = keeper.restart(AT.after(1));
    assert_eq!(acts.first(), Some(&Act::End(run)));
    assert!(matches!(acts.get(1), Some(Act::Start(next)) if *next != run));
    assert_eq!(keeper.failures(), 0);
}

#[test]
fn a_window_manager_taken_by_hand_hands_back_to_the_configured_one_only_while_in_control() {
    let (mut keeper, run) = in_control(AT);
    assert_eq!(keeper.take(), [Act::End(run)]);
    assert_eq!(keeper.keeping(), Keeping::Taken);
    assert!(keeper.ended(run, Ending::Crashed, AT.after(1)).is_empty());
    assert!(keeper.tick(AT.after(60_000)).is_empty());
    assert!(matches!(
        keeper.taken_ended(true, AT.after(60_000)).as_slice(),
        [Act::Start(_)]
    ));
    let (mut dropped, _) = in_control(AT);
    dropped.take();
    dropped.taken_dropped();
    assert_eq!(dropped.keeping(), Keeping::Dropped);
    assert!(dropped.taken_ended(true, AT.after(1)).is_empty());
    let (mut quiet, _) = in_control(AT);
    quiet.take();
    assert!(quiet.taken_ended(false, AT.after(1)).is_empty());
    assert_eq!(quiet.keeping(), Keeping::Dropped);
}

#[test]
fn a_window_manager_line_added_starts_one_and_one_taken_away_starts_no_more() {
    let mut keeper = Keeper::new(false, AT);
    assert!(matches!(
        keeper.configured(true, AT.after(1)).as_slice(),
        [Act::Start(_)]
    ));
    let (mut running, run) = in_control(AT);
    assert!(running.configured(false, AT.after(1)).is_empty());
    assert_eq!(running.alive(), Some(run));
    assert_eq!(
        running.ended(run, Ending::Crashed, AT.after(2)),
        [Act::End(run)]
    );
    assert_eq!(running.keeping(), Keeping::Unconfigured);
    assert_eq!(running.failures(), 0);
    let mut waiting = Keeper::new(true, AT);
    assert!(waiting.configured(false, AT).is_empty());
    assert!(waiting.tick(AT).is_empty());
    assert_eq!(waiting.broken(), None);
}

#[test]
fn a_first_round_that_ends_after_the_ten_seconds_takes_no_control() {
    let mut keeper = Keeper::new(true, AT);
    let run = started(&mut keeper, AT);
    keeper.took_control(run, AT.after(TAKE_CONTROL_MS));
    assert_eq!(keeper.keeping(), Keeping::Starting { run, since: AT });
    let acts = keeper.tick(AT.after(TAKE_CONTROL_MS));
    assert_eq!(acts.first(), Some(&Act::End(run)));
    let mut quick = Keeper::new(true, AT);
    let run = started(&mut quick, AT);
    quick.took_control(run, AT.after(TAKE_CONTROL_MS - 1));
    assert_eq!(quick.keeping(), Keeping::InControl { run, since: AT });
}

#[test]
fn the_minute_that_starts_the_count_again_is_counted_from_the_start_of_the_run() {
    let (mut keeper, run) = in_control(AT);
    let acts = keeper.ended(run, Ending::Crashed, AT.after(100));
    let run = match acts.as_slice() {
        [Act::End(_), Act::Start(next)] => *next,
        other => panic!("{other:?}"),
    };
    keeper.took_control(run, AT.after(8_100));
    keeper.ended(run, Ending::Crashed, AT.after(100 + SHORT_MS));
    assert_eq!(keeper.failures(), 1);
}

#[test]
fn a_stopped_window_manager_stays_stopped_until_its_line_is_taken_away_and_written_again() {
    let (mut keeper, run) = in_control(AT);
    keeper.ended(run, Ending::Stopped, AT.after(5));
    assert!(keeper.configured(true, AT.after(10)).is_empty());
    assert_eq!(keeper.keeping(), Keeping::Stopped);
    assert!(keeper.configured(false, AT.after(20)).is_empty());
    assert_eq!(keeper.keeping(), Keeping::Unconfigured);
    assert!(matches!(
        keeper.configured(true, AT.after(30)).as_slice(),
        [Act::Start(_)]
    ));
    let (mut unwritten, run) = in_control(AT);
    unwritten.configured(false, AT.after(1));
    assert_eq!(
        unwritten.ended(run, Ending::Stopped, AT.after(2)),
        [Act::End(run)]
    );
    assert_eq!(unwritten.keeping(), Keeping::Unconfigured);
    assert!(matches!(
        unwritten.configured(true, AT.after(3)).as_slice(),
        [Act::Start(_)]
    ));
    let (mut given_up, mut run) = in_control(AT);
    let mut now = AT;
    for _ in 0..FAILURES {
        now = now.after(1);
        given_up.ended(run, Ending::Crashed, now);
        if let Some(due) = given_up.due().filter(|_| given_up.alive().is_none()) {
            now = due;
            given_up.tick(now);
        }
        if let Some(next) = given_up.alive() {
            run = next;
        }
    }
    assert_eq!(given_up.keeping(), Keeping::GaveUp);
    given_up.configured(false, now.after(1));
    assert_eq!(given_up.keeping(), Keeping::Unconfigured);
    assert_eq!(given_up.broken(), None);
}

#[test]
fn the_emergency_key_without_a_window_manager_line_lets_a_line_written_later_start_one() {
    let mut keeper = Keeper::new(false, AT);
    assert!(keeper.emergency().is_empty());
    assert_eq!(keeper.keeping(), Keeping::Unconfigured);
    assert!(matches!(
        keeper.configured(true, AT.after(1)).as_slice(),
        [Act::Start(_)]
    ));
}

#[test]
fn a_window_manager_is_expected_until_none_runs_and_none_will_start_by_itself() {
    assert!(!Keeper::new(false, AT).expects_one());
    let mut keeper = Keeper::new(true, AT);
    assert!(keeper.expects_one());
    let mut run = started(&mut keeper, AT);
    assert!(keeper.expects_one());
    keeper.took_control(run, AT);
    assert!(keeper.expects_one());
    let mut now = AT;
    for failure in 1..=FAILURES {
        keeper.ended(run, Ending::Crashed, now);
        assert_eq!(keeper.expects_one(), failure < FAILURES);
        if let Keeping::Waiting { at } = keeper.keeping() {
            now = at;
            keeper.tick(now);
        }
        run = keeper.alive().unwrap_or(run);
    }
    assert_eq!(keeper.keeping(), Keeping::GaveUp);
    keeper.restart(now);
    assert!(keeper.expects_one());
    keeper.emergency();
    assert!(!keeper.expects_one());
    keeper.take();
    assert!(keeper.expects_one());
    keeper.taken_ended(false, now);
    assert!(!keeper.expects_one());
    let (mut stopped, run) = in_control(AT);
    stopped.ended(run, Ending::Stopped, AT);
    assert!(!stopped.expects_one());
}

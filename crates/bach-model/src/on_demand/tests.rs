use super::*;

const AT: Time = Time(1_000);

fn fails(demand: &mut OnDemand, now: Time) {
    let run = demand.asked(now).unwrap();
    assert_eq!(demand.ended(run, now), Some(Askers::Refused));
}

#[test]
fn it_starts_when_someone_asks_and_only_once() {
    let mut demand = OnDemand::default();
    assert_eq!((demand.standby(), demand.due()), (Standby::Waiting, None));
    let run = demand.asked(AT).unwrap();
    assert_eq!(demand.standby(), Standby::Running { run, since: None });
    assert_eq!(demand.asked(AT.after(1)), None);
    assert_eq!(demand.due(), None);
}

#[test]
fn after_a_long_run_whoever_asks_meanwhile_starts_it_again() {
    let mut demand = OnDemand::default();
    fails(&mut demand, AT);
    let run = demand.asked(AT).unwrap();
    demand.started(run, AT);
    let end = AT.after(SHORT_MS);
    assert_eq!(demand.ended(run, end), Some(Askers::Kept));
    assert_eq!((demand.standby(), demand.failures()), (Standby::Waiting, 0));
    let again = demand.asked(end).unwrap();
    assert_ne!(again, run);
    assert_eq!(demand.ended(run, end), None);
    assert_eq!(
        demand.standby(),
        Standby::Running {
            run: again,
            since: None
        }
    );
}

#[test]
fn a_run_that_ends_early_refuses_who_asked_and_rests_longer_each_time() {
    let mut demand = OnDemand::default();
    let mut now = AT;
    let rests = [0, 1_000, 2_000, 4_000, 8_000, 8_000, 8_000];
    for (failed, rest) in rests.into_iter().enumerate() {
        assert_eq!(demand.failures(), failed);
        let run = demand.asked(now).unwrap();
        demand.started(run, now);
        now = now.after(SHORT_MS - 1);
        assert_eq!(demand.ended(run, now), Some(Askers::Refused));
        if rest == 0 {
            assert_eq!(demand.standby(), Standby::Waiting);
            continue;
        }
        let until = now.after(rest);
        assert_eq!(demand.standby(), Standby::Resting { until });
        assert_eq!(demand.due(), Some(until));
        assert_eq!(demand.asked(now.after(rest - 1)), None);
        now = until;
    }
}

#[test]
fn only_the_time_it_ran_counts_and_not_the_wait_for_its_start() {
    let late = AT.after(SHORT_MS);
    let mut demand = OnDemand::default();
    let run = demand.asked(AT).unwrap();
    assert_eq!(demand.ended(run, late), Some(Askers::Refused));
    assert_eq!(demand.failures(), 1);

    let run = demand.asked(late).unwrap();
    let start = late.after(SHORT_MS);
    demand.started(run, start);
    let since = Some(start);
    assert_eq!(demand.standby(), Standby::Running { run, since });
    demand.started(run, start.after(1));
    demand.started(Run(0), start.after(1));
    assert_eq!(demand.standby(), Standby::Running { run, since });
    let end = start.after(SHORT_MS - 1);
    assert_eq!(demand.ended(run, end), Some(Askers::Refused));
    assert_eq!(demand.failures(), 2);
}

#[test]
fn a_rest_ends_by_itself() {
    let mut demand = OnDemand::default();
    fails(&mut demand, AT);
    fails(&mut demand, AT);
    demand.tick(AT.after(999));
    assert_ne!(demand.standby(), Standby::Waiting);
    demand.tick(AT.after(1_000));
    assert_eq!((demand.standby(), demand.due()), (Standby::Waiting, None));
}

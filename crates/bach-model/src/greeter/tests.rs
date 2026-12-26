use super::*;

const AT: Time = Time(1_000);
const GUARD: Run = Run(1);
const FIRST: Run = Run(2);
const ON: Time = Time(1_000_000);

fn begun(is_named: bool) -> Greeter {
    let mut greeter = Greeter::new(is_named, AT);
    let who = if is_named { Greets::Named } else { Greets::Own };
    let begins = [Act::StartGuard(GUARD), Act::Start(FIRST, who)];
    assert_eq!(greeter.tick(AT), begins);
    greeter
}

fn running(greeter: &Greeter) -> Run {
    greeter.alive().expect("no login program runs").0
}

fn dies(greeter: &mut Greeter, now: Time) -> Vec<Act> {
    let run = running(greeter);
    let mut acts = greeter.ended(run, Failure::Gone, now);
    assert_eq!(acts.remove(0), Act::End(run));
    acts
}

fn waits(greeter: &Greeter) -> Option<(Time, Greets)> {
    match greeter.standing() {
        Standing::Waiting { at, who } => Some((at, who)),
        _ => None,
    }
}

fn is_over(acts: &[Act], greeter: &Greeter, outcome: LoginEnd) {
    assert_eq!(acts.last(), Some(&Act::Finish(outcome)), "{acts:?}");
    assert_eq!(greeter.standing(), Standing::Finished(outcome));
    assert_eq!((greeter.guard(), greeter.due()), (None, None));
}

#[test]
fn the_guard_comes_first_and_then_the_login_program() {
    let mut greeter = Greeter::new(true, AT);
    assert_eq!(greeter.due(), Some(AT));
    assert_eq!(greeter.tick(Time(999)), []);
    assert_eq!(
        greeter.tick(AT),
        [Act::StartGuard(GUARD), Act::Start(FIRST, Greets::Named)]
    );
    assert_eq!((greeter.guard(), greeter.due()), (Some(GUARD), None));
}

#[test]
fn a_named_program_gets_a_second_try_then_ours_comes_until_five_failed() {
    let mut greeter = begun(true);
    let mut now = AT;
    let next = [
        (0, Greets::Named),
        (1_000, Greets::Own),
        (2_000, Greets::Own),
        (4_000, Greets::Own),
    ];
    for ((pause, who), run) in next.into_iter().zip(3..) {
        let acts = dies(&mut greeter, now);
        let starts = [Act::Start(Run(run), who)];
        if pause > 0 {
            assert_eq!(acts, []);
            let at = now.after(pause);
            assert_eq!(
                (waits(&greeter), greeter.due()),
                (Some((at, who)), Some(at))
            );
            assert_eq!(greeter.tick(Time(at.0 - 1)), []);
            assert_eq!(greeter.tick(at), starts);
            now = at;
        } else {
            assert_eq!(acts, starts);
        }
        assert_eq!(greeter.guard(), Some(GUARD));
        now = now.after(55_000);
    }
    let acts = dies(&mut greeter, now);
    assert_eq!(acts[0], Act::End(GUARD));
    is_over(&acts, &greeter, LoginEnd::GaveUp);
    assert_eq!(greeter.failures(), FAILURES);
}

#[test]
fn a_program_that_does_not_fit_makes_room_for_ours_at_once() {
    let mut greeter = begun(true);
    let acts = greeter.ended(FIRST, Failure::Misfit, AT);
    assert_eq!(acts, [Act::End(FIRST), Act::Start(Run(3), Greets::Own)]);
    assert_eq!(greeter.failures(), 1);
}

#[test]
fn where_ours_is_missing_a_named_program_that_fits_gets_every_start() {
    let mut greeter = begun(true);
    dies(&mut greeter, AT);
    dies(&mut greeter, AT);
    let mut now = AT.after(1_000);
    greeter.tick(now);
    let acts = greeter.ended(running(&greeter), Failure::Misfit, now);
    assert_eq!(acts, [Act::End(Run(4)), Act::Start(Run(5), Greets::Named)]);
    assert_eq!(dies(&mut greeter, now), []);
    now = now.after(4_000);
    assert_eq!(waits(&greeter), Some((now, Greets::Named)));
    greeter.tick(now);
    let acts = dies(&mut greeter, now);
    is_over(&acts, &greeter, LoginEnd::GaveUp);
}

#[test]
fn the_last_start_goes_to_ours_whatever_failed_before() {
    let mut greeter = begun(true);
    let mut now = AT;
    for failures in 1..FAILURES {
        let runs = Standing::Runs {
            run: running(&greeter),
            who: Greets::Named,
        };
        assert_eq!(
            (greeter.standing(), greeter.failures()),
            (runs, failures - 1)
        );
        greeter.guard_ended(greeter.guard().unwrap(), now);
        now = now.after(10_000);
        greeter.tick(now);
    }
    assert_eq!(greeter.alive().map(|(_, who)| who), Some(Greets::Own));
}

#[test]
fn without_any_program_that_fits_bach_gives_up_at_once() {
    let mut greeter = begun(false);
    let acts = greeter.ended(FIRST, Failure::Misfit, AT);
    assert_eq!(acts[..2], [Act::End(FIRST), Act::End(GUARD)]);
    is_over(&acts, &greeter, LoginEnd::GaveUp);
    let mut greeter = begun(true);
    greeter.ended(FIRST, Failure::Misfit, AT);
    let acts = greeter.ended(Run(3), Failure::Misfit, AT);
    is_over(&acts, &greeter, LoginEnd::GaveUp);
}

#[test]
fn a_guard_that_dies_takes_the_program_along_and_that_is_one_failure() {
    let mut greeter = begun(true);
    let acts = greeter.guard_ended(GUARD, AT);
    let anew = [Act::StartGuard(Run(3)), Act::Start(Run(4), Greets::Named)];
    assert_eq!(
        acts,
        [&[Act::End(GUARD), Act::End(FIRST)], &anew[..]].concat()
    );
    assert_eq!(greeter.ended(FIRST, Failure::Gone, AT), []);
    assert_eq!(greeter.guard_ended(GUARD, AT), []);
    assert_eq!(greeter.failures(), 1);
    dies(&mut greeter, AT);
    assert_eq!(waits(&greeter), Some((AT.after(1_000), Greets::Named)));
    assert_eq!(greeter.guard_ended(Run(3), AT), [Act::End(Run(3))]);
    assert_eq!((greeter.failures(), greeter.guard()), (2, None));
    let acts = greeter.tick(AT.after(1_000));
    let anew = [Act::StartGuard(Run(5)), Act::Start(Run(6), Greets::Named)];
    assert_eq!(acts, anew);
}

#[test]
fn a_guard_that_always_dies_ends_the_login_too() {
    let mut greeter = begun(false);
    let mut now = AT;
    for _ in 1..FAILURES {
        greeter.guard_ended(greeter.guard().unwrap(), now);
        now = now.after(10_000);
        greeter.tick(now);
    }
    let acts = greeter.guard_ended(greeter.guard().unwrap(), now);
    is_over(&acts, &greeter, LoginEnd::GaveUp);
}

#[test]
fn a_program_that_shows_nothing_on_a_lit_screen_for_30_seconds_has_failed() {
    let mut greeter = begun(false);
    assert_eq!(greeter.tick(ON), []);
    greeter.glances(Glance::Nothing, ON);
    greeter.glances(Glance::Nothing, ON.after(29_000));
    assert_eq!(greeter.due(), Some(ON.after(SHOWS_WITHIN_MS)));
    assert_eq!(greeter.tick(ON.after(29_999)), []);
    let acts = greeter.tick(ON.after(30_000));
    assert_eq!(acts, [Act::End(FIRST), Act::Start(Run(3), Greets::Own)]);
    assert_eq!(greeter.due(), Some(ON.after(60_000)));
    greeter.launched(Run(3), ON.after(35_000));
    assert_eq!(greeter.due(), Some(ON.after(65_000)));
    greeter.glances(Glance::Login, ON.after(36_000));
    assert_eq!(greeter.due(), None);
}

#[test]
fn a_dark_machine_waits_and_a_new_screen_begins_the_30_seconds_anew() {
    let mut greeter = begun(false);
    greeter.glances(Glance::Nothing, ON);
    greeter.glances(Glance::AllDark, ON.after(20_000));
    assert_eq!(greeter.due(), None);
    greeter.glances(Glance::Nothing, ON.after(90_000));
    assert_eq!(greeter.due(), Some(ON.after(120_000)));
    greeter.glances(Glance::Login, ON.after(91_000));
    greeter.glances(Glance::Nothing, ON.after(95_000));
    assert_eq!(greeter.due(), Some(ON.after(125_000)));
}

#[test]
fn what_the_last_program_showed_does_not_count_for_the_next() {
    let mut greeter = begun(false);
    greeter.glances(Glance::Login, ON);
    dies(&mut greeter, ON);
    assert_eq!(greeter.due(), Some(ON.after(SHOWS_WITHIN_MS)));
}

#[test]
fn a_session_that_starts_ends_it_well_and_a_service_that_is_gone_does_not() {
    type Says = fn(&mut Greeter, Run) -> Vec<Act>;
    let words: [(Says, LoginEnd); 2] = [
        (Greeter::session_starts, LoginEnd::SessionStarts),
        (Greeter::service_is_gone, LoginEnd::Failed),
    ];
    for (says, outcome) in words {
        let mut greeter = begun(true);
        assert_eq!(says(&mut greeter, Run(9)), []);
        let acts = says(&mut greeter, GUARD);
        assert_eq!(acts[..2], [Act::End(FIRST), Act::End(GUARD)]);
        is_over(&acts, &greeter, outcome);
        assert_eq!(says(&mut greeter, GUARD), []);
        assert_eq!(greeter.emergency(), []);
        let mut greeter = begun(true);
        dies(&mut greeter, AT);
        dies(&mut greeter, AT);
        assert!(waits(&greeter).is_some());
        assert_eq!(
            says(&mut greeter, GUARD),
            [Act::End(GUARD), Act::Finish(outcome)]
        );
    }
}

#[test]
fn why_nobody_can_log_in_is_shown_for_10_seconds_and_then_bach_gives_up() {
    let mut greeter = begun(false);
    greeter.nobody_can_log_in(Run(9), AT);
    assert_eq!(greeter.due(), None);
    greeter.nobody_can_log_in(GUARD, ON);
    greeter.nobody_can_log_in(GUARD, ON.after(5_000));
    assert_eq!(greeter.due(), Some(ON.after(REASON_SHOWN_MS)));
    let acts = dies(&mut greeter, ON.after(9_000));
    assert_eq!(acts, [Act::Start(Run(3), Greets::Own)]);
    assert_eq!(greeter.tick(ON.after(9_999)), []);
    let acts = greeter.tick(ON.after(10_000));
    is_over(&acts, &greeter, LoginEnd::GaveUp);
}

#[test]
fn the_emergency_key_gives_up_at_once() {
    let mut greeter = begun(true);
    let acts = greeter.emergency();
    is_over(&acts, &greeter, LoginEnd::GaveUp);
    let mut greeter = Greeter::new(true, AT);
    assert_eq!(greeter.emergency(), [Act::Finish(LoginEnd::GaveUp)]);
}

#[test]
fn a_sleep_ends_the_program_and_the_next_comes_after_it_without_a_failure() {
    let mut greeter = begun(true);
    assert_eq!(greeter.sleeps(AT), [Act::End(FIRST)]);
    assert_eq!((greeter.due(), greeter.guard()), (None, Some(GUARD)));
    assert_eq!(greeter.tick(ON), []);
    assert_eq!(greeter.sleeps(ON), []);
    assert_eq!(greeter.woke(ON), [Act::Start(Run(3), Greets::Named)]);
    let found = greeter.woke(ON);
    assert_eq!(found, [Act::End(Run(3)), Act::Start(Run(4), Greets::Named)]);
    assert_eq!(greeter.failures(), 0);
}

#[test]
fn a_pause_that_a_sleep_interrupts_is_not_cut_short() {
    let mut greeter = begun(true);
    dies(&mut greeter, AT);
    dies(&mut greeter, AT);
    greeter.sleeps(AT);
    assert_eq!(greeter.woke(AT.after(500)), []);
    let acts = greeter.tick(AT.after(1_000));
    assert_eq!(acts, [Act::Start(Run(4), Greets::Own)]);
}

#[test]
fn a_guard_may_let_a_program_go_once_for_a_sleep_that_bach_has_not_seen() {
    let mut greeter = begun(true);
    assert_eq!(greeter.guard_let_go(Run(9), AT), []);
    let acts = greeter.guard_let_go(FIRST, AT);
    assert_eq!(acts, [Act::End(FIRST), Act::Start(Run(3), Greets::Named)]);
    assert_eq!(greeter.failures(), 0);
    greeter.guard_let_go(Run(3), AT);
    assert_eq!(greeter.failures(), 1);
    greeter.woke(AT);
    greeter.guard_let_go(running(&greeter), AT);
    assert_eq!(greeter.failures(), 1);
}

#[test]
fn without_a_starter_the_next_start_is_a_failure_of_bach() {
    let mut greeter = begun(true);
    assert_eq!(greeter.starter_gone(), []);
    assert_eq!(greeter.tick(ON), []);
    let acts = dies(&mut greeter, ON);
    is_over(&acts, &greeter, LoginEnd::Failed);
    let mut greeter = begun(true);
    dies(&mut greeter, AT);
    dies(&mut greeter, AT);
    let acts = greeter.starter_gone();
    is_over(&acts, &greeter, LoginEnd::Failed);
}

#[test]
fn bach_gives_up_without_a_starter_too_when_no_program_fits() {
    let mut greeter = begun(false);
    greeter.starter_gone();
    let acts = greeter.ended(FIRST, Failure::Misfit, AT);
    is_over(&acts, &greeter, LoginEnd::GaveUp);
    let mut greeter = begun(true);
    greeter.starter_gone();
    let acts = greeter.ended(FIRST, Failure::Misfit, AT);
    is_over(&acts, &greeter, LoginEnd::Failed);
}

#[test]
fn a_start_that_never_happens_counts_as_failed_after_30_seconds_as_well() {
    let mut greeter = begun(false);
    greeter.glances(Glance::Nothing, ON);
    greeter.launched(FIRST, ON.after(29_000));
    assert_eq!(greeter.tick(ON.after(58_999)), []);
    greeter.tick(ON.after(59_000));
    assert_eq!(greeter.failures(), 1);
    greeter.tick(ON.after(88_999));
    assert_eq!(greeter.failures(), 1);
    greeter.tick(ON.after(89_000));
    assert_eq!(greeter.failures(), 2);
}

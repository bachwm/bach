use super::*;

fn mode(width: u32, height: u32) -> Setting {
    Setting::Mode(Wanted {
        width,
        height,
        refresh_mhz: None,
    })
}

fn at(millis: u64) -> Time {
    Time(millis)
}

#[test]
fn nothing_is_commanded_at_first() {
    let commanded = Commanded::default();
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert_eq!(commanded.left(at(0)), None);
}

#[test]
fn a_change_starts_a_trial_of_fifteen_seconds() {
    let mut commanded = Commanded::default();
    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(1_000)),
        Ok(())
    );
    assert!(commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), Some(&mode(1920, 1080)));
    assert_eq!(commanded.left(at(1_000)), Some(TRIAL_MS));
    assert_eq!(commanded.left(at(5_000)), Some(TRIAL_MS - 4_000));
}

#[test]
fn a_kept_change_stays_and_the_trial_ends() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(commanded.keep(at(0)));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), Some(&mode(1920, 1080)));
    assert!(!commanded.ran_out(at(TRIAL_MS * 2)));
    assert_eq!(commanded.get("dell", Kind::Mode), Some(&mode(1920, 1080)));
    assert!(!commanded.keep(at(0)));
}

#[test]
fn a_reverted_change_is_gone() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(commanded.revert());
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert!(!commanded.revert());
}

#[test]
fn a_change_that_runs_out_is_put_back() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(!commanded.ran_out(at(TRIAL_MS - 1)));
    assert!(commanded.on_trial());
    assert!(commanded.ran_out(at(TRIAL_MS)));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert!(!commanded.ran_out(at(TRIAL_MS + 1)));
}

#[test]
fn revert_goes_back_to_before_the_first_change_of_the_trial() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1280, 720), at(0)), Ok(()));
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(1_000)),
        Ok(())
    );
    assert_eq!(
        commanded.change("dell", Setting::Turn(Turn::Right), at(2_000)),
        Ok(())
    );
    assert_eq!(
        commanded.change("lg", Setting::Scale(Scale::MOST), at(3_000)),
        Ok(())
    );
    assert_eq!(
        commanded.change("dell", mode(2560, 1440), at(4_000)),
        Ok(())
    );
    assert!(commanded.revert());
    assert_eq!(commanded.get("dell", Kind::Mode), Some(&mode(1280, 720)));
    assert_eq!(commanded.get("dell", Kind::Turn), None);
    assert_eq!(commanded.get("lg", Kind::Scale), None);
}

#[test]
fn a_change_joins_the_trial_and_starts_its_clock_again() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert_eq!(
        commanded.change("dell", Setting::Off(true), at(10_000)),
        Ok(())
    );
    assert_eq!(commanded.left(at(10_000)), Some(TRIAL_MS));
    assert!(!commanded.ran_out(at(TRIAL_MS)));
    assert!(commanded.ran_out(at(10_000 + TRIAL_MS)));
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert_eq!(commanded.get("dell", Kind::Screen), None);
}

#[test]
fn a_stopped_clock_does_not_run_out() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    commanded.stop(at(5_000));
    assert_eq!(commanded.left(at(60_000)), Some(TRIAL_MS - 5_000));
    assert!(!commanded.ran_out(at(60_000)));
    commanded.go_on(at(100_000));
    assert_eq!(commanded.left(at(100_000)), Some(TRIAL_MS - 5_000));
    assert!(!commanded.ran_out(at(100_000 + TRIAL_MS - 5_001)));
    assert!(commanded.ran_out(at(100_000 + TRIAL_MS - 5_000)));
}

#[test]
fn a_change_while_the_clock_is_stopped_waits_with_a_whole_trial() {
    let mut commanded = Commanded::default();
    commanded.stop(at(0));
    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(1_000)),
        Ok(())
    );
    assert_eq!(commanded.left(at(90_000)), Some(TRIAL_MS));
    assert!(!commanded.ran_out(at(90_000)));
    commanded.go_on(at(100_000));
    assert!(commanded.ran_out(at(100_000 + TRIAL_MS)));
}

#[test]
fn stopping_and_going_on_without_a_trial_changes_nothing() {
    let mut commanded = Commanded::default();
    commanded.stop(at(0));
    commanded.go_on(at(1_000));
    assert!(!commanded.on_trial());
    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(2_000)),
        Ok(())
    );
    assert!(commanded.ran_out(at(2_000 + TRIAL_MS)));
}

#[test]
fn an_unplugged_monitor_leaves_the_trial_unkept() {
    let mut commanded = Commanded::default();
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::MOST), at(0)),
        Ok(())
    );
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::ONE), at(1_000)),
        Ok(())
    );
    assert_eq!(
        commanded.change("lg", Setting::Turn(Turn::Left), at(2_000)),
        Ok(())
    );
    assert!(commanded.gone("dell"));
    assert_eq!(
        commanded.get("dell", Kind::Scale),
        Some(&Setting::Scale(Scale::MOST))
    );
    assert!(commanded.on_trial());
    assert_eq!(
        commanded.get("lg", Kind::Turn),
        Some(&Setting::Turn(Turn::Left))
    );
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.get("lg", Kind::Turn),
        Some(&Setting::Turn(Turn::Left))
    );
}

#[test]
fn the_trial_ends_when_its_only_monitor_is_unplugged() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(commanded.gone("dell"));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
}

#[test]
fn a_monitor_outside_the_trial_that_goes_changes_nothing() {
    let mut commanded = Commanded::default();
    assert!(!commanded.gone("dell"));
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(!commanded.gone("lg"));
    assert!(commanded.on_trial());
}

#[test]
fn an_exchange_ends_the_trial_and_hands_out_what_was_kept_before() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert_eq!(
        commanded.change("dell", Setting::Turn(Turn::Right), at(0)),
        Ok(())
    );
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("lg", Setting::Position(Point { x: 0, y: 0 }), at(1_000)),
        Ok(())
    );
    let number = commanded.trial(at(1_000)).unwrap().number;
    let kept = vec![("dell".to_string(), Setting::Off(true))];
    assert_eq!(
        commanded.exchange(kept.clone()),
        (
            true,
            vec![
                ("dell".to_string(), mode(1920, 1080)),
                ("dell".to_string(), Setting::Turn(Turn::Right)),
            ]
        )
    );
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert_eq!(
        commanded.get("dell", Kind::Screen),
        Some(&Setting::Off(true))
    );
    assert_eq!(commanded.get("lg", Kind::Position), None);
    assert_eq!(commanded.exchange(Vec::new()), (false, kept));
    assert_eq!(commanded.all().count(), 0);
    assert_eq!(
        commanded.change("dell", Setting::Off(false), at(2_000)),
        Ok(())
    );
    assert!(commanded.trial(at(2_000)).unwrap().number > number);
}

#[test]
fn a_monitor_past_the_limit_is_refused() {
    let mut commanded = Commanded::default();
    for n in 0..COMMANDED {
        assert_eq!(
            commanded.change(&format!("m{n}"), Setting::Off(false), at(0)),
            Ok(())
        );
    }
    assert_eq!(
        commanded.change("one more", Setting::Off(false), at(0)),
        Err(Refused::TooManyMonitors)
    );
    assert_eq!(commanded.get("one more", Kind::Screen), None);
    assert_eq!(
        commanded.change("m0", Setting::Mirror(Some("m1".to_owned())), at(0)),
        Ok(())
    );
}

#[test]
fn a_refused_change_starts_no_trial() {
    let mut commanded = Commanded::default();
    for n in 0..COMMANDED {
        assert_eq!(
            commanded.change(&format!("m{n}"), Setting::Off(false), at(0)),
            Ok(())
        );
    }
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("one more", Setting::Off(false), at(0)),
        Err(Refused::TooManyMonitors)
    );
    assert!(!commanded.on_trial());
}

#[test]
fn of_lists_one_monitors_settings() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert_eq!(
        commanded.change("lg", Setting::Turn(Turn::Right), at(0)),
        Ok(())
    );
    assert_eq!(
        commanded.change("dell", Setting::Mirror(None), at(0)),
        Ok(())
    );
    let dell: Vec<&Setting> = commanded.of("dell").collect();
    assert_eq!(dell, vec![&mode(1920, 1080), &Setting::Mirror(None)]);
}

#[test]
fn the_limit_counts_monitors_and_not_their_settings() {
    let mut commanded = Commanded::default();
    for n in 0..COMMANDED - 1 {
        let name = format!("m{n}");
        assert_eq!(commanded.change(&name, Setting::Off(false), at(0)), Ok(()));
        assert_eq!(
            commanded.change(&name, Setting::Turn(Turn::Left), at(0)),
            Ok(())
        );
    }
    assert_eq!(commanded.change("last", Setting::Off(false), at(0)), Ok(()));
}

#[test]
fn a_command_at_the_end_of_the_trial_starts_a_new_one() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert_eq!(
        commanded.change("lg", Setting::Turn(Turn::Right), at(TRIAL_MS)),
        Ok(())
    );
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert!(commanded.keep(at(TRIAL_MS)));
    assert_eq!(commanded.get("dell", Kind::Mode), None);
    assert_eq!(
        commanded.get("lg", Kind::Turn),
        Some(&Setting::Turn(Turn::Right))
    );
}

#[test]
fn a_trial_that_ran_out_cannot_be_kept() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    assert!(!commanded.keep(at(TRIAL_MS)));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
}

#[test]
fn a_trial_that_ran_out_is_not_stopped() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    commanded.stop(at(TRIAL_MS));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.get("dell", Kind::Mode), None);
}

#[test]
fn a_change_undone_by_another_command_ends_the_trial() {
    let mut commanded = Commanded::default();
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::ONE), at(0)),
        Ok(())
    );
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::MOST), at(1_000)),
        Ok(())
    );
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::ONE), at(2_000)),
        Ok(())
    );
    assert!(!commanded.on_trial());
    assert!(!commanded.keep(at(2_000)));
    assert!(!commanded.gone("dell"));
    assert_eq!(
        commanded.get("dell", Kind::Scale),
        Some(&Setting::Scale(Scale::ONE))
    );
}

#[test]
fn an_undone_change_leaves_the_trial_open_for_another_monitor() {
    let mut commanded = Commanded::default();
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::ONE), at(0)),
        Ok(())
    );
    assert!(commanded.keep(at(0)));
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::MOST), at(0)),
        Ok(())
    );
    assert_eq!(
        commanded.change("lg", Setting::Turn(Turn::Left), at(0)),
        Ok(())
    );
    assert_eq!(
        commanded.change("dell", Setting::Scale(Scale::ONE), at(1_000)),
        Ok(())
    );
    assert!(commanded.on_trial());
    assert!(commanded.revert());
    assert_eq!(commanded.get("lg", Kind::Turn), None);
}

#[test]
fn all_lists_every_monitors_settings() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("lg", Setting::Off(true), at(0)), Ok(()));
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    let all: Vec<(&str, &Setting)> = commanded.all().collect();
    assert_eq!(
        all,
        vec![("dell", &mode(1920, 1080)), ("lg", &Setting::Off(true))]
    );
}

#[test]
fn remembered_settings_come_back_kept_and_bounded() {
    let mut kept: Vec<(String, Setting)> = (0..COMMANDED + 3)
        .map(|n| (format!("m{n:03}"), Setting::Off(true)))
        .collect();
    kept.push(("m000".to_string(), mode(800, 600)));
    let mut commanded = Commanded::remembered(kept);
    assert!(!commanded.on_trial());
    assert_eq!(commanded.now.monitors(), COMMANDED);
    assert_eq!(commanded.get("m000", Kind::Mode), Some(&mode(800, 600)));
    assert_eq!(
        commanded.get(&format!("m{COMMANDED:03}"), Kind::Screen),
        None
    );
    assert_eq!(commanded.kept().count(), COMMANDED + 1);
    assert!(commanded.change("m001", mode(1024, 768), at(0)).is_ok());
    assert_eq!(
        commanded.kept().count(),
        COMMANDED + 1,
        "a change on trial is not kept"
    );
    assert!(commanded.keep(at(1)));
    assert_eq!(commanded.kept().count(), COMMANDED + 2);
}

#[test]
fn a_trial_gets_a_new_number_whenever_what_is_on_trial_changes() {
    let mut commanded = Commanded::default();
    let number = |commanded: &Commanded, now: u64| commanded.trial(at(now)).map(|it| it.number);
    assert_eq!(number(&commanded, 0), None);
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    let first = number(&commanded, 0).unwrap();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(5)), Ok(()));
    assert_eq!(
        number(&commanded, 5),
        Some(first),
        "nothing else is on trial"
    );
    assert_eq!(commanded.change("hp", Setting::Off(true), at(10)), Ok(()));
    let second = number(&commanded, 10).unwrap();
    assert!(second > first);
    let left = commanded.left(at(400));
    assert!(commanded.gone("hp"));
    let third = number(&commanded, 400).unwrap();
    assert!(third > second, "a part of the trial is gone");
    assert_eq!(commanded.left(at(400)), left);
    assert!(!commanded.gone("hp"));
    assert_eq!(number(&commanded, 400), Some(third));
    assert!(commanded.revert());
    assert_eq!(number(&commanded, 400), None);
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(500)), Ok(()));
    assert!(number(&commanded, 500).unwrap() > third);
}

#[test]
fn the_clock_of_a_trial_gets_a_new_number_when_it_stops_goes_on_or_starts_again() {
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    let first = commanded.trial(at(1_000)).unwrap();
    assert_eq!((first.left, first.stands), (TRIAL_MS - 1_000, false));
    commanded.go_on(at(1_000));
    assert_eq!(commanded.trial(at(1_000)), Some(first), "it ran already");
    commanded.stop(at(1_000));
    let stopped = commanded.trial(at(9_000)).unwrap();
    assert!(stopped.stands && stopped.clock > first.clock);
    assert_eq!(stopped.left, TRIAL_MS - 1_000);
    commanded.stop(at(9_000));
    assert_eq!(commanded.trial(at(9_000)), Some(stopped));
    commanded.go_on(at(9_000));
    let again = commanded.trial(at(9_000)).unwrap();
    assert!(!again.stands && again.clock > stopped.clock);
    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(9_500)),
        Ok(())
    );
    let anew = commanded.trial(at(9_500)).unwrap();
    assert!(anew.clock > again.clock);
    assert_eq!((anew.number, anew.left), (first.number, TRIAL_MS));
}

#[test]
fn a_switch_is_a_trial_of_its_own_until_it_is_kept_or_put_back() {
    let number = |commanded: &Commanded, now| commanded.trial(at(now)).unwrap().number;
    let mut commanded = Commanded::default();
    assert_eq!(commanded.change("dell", mode(1920, 1080), at(0)), Ok(()));
    let first = number(&commanded, 0);
    commanded.switch(at(1_000));
    assert_eq!(commanded.all().count(), 0, "the change before is put back");
    let switched = number(&commanded, 1_000);
    assert!(switched > first);
    assert_eq!(commanded.left(at(2_000)), Some(TRIAL_MS - 1_000));

    assert_eq!(
        commanded.change("dell", mode(1920, 1080), at(3_000)),
        Ok(())
    );
    assert!(commanded.gone("dell"));
    assert!(commanded.on_trial(), "the switch is still on trial");
    assert!(!commanded.ran_out(at(3_000 + TRIAL_MS - 1)));
    assert!(commanded.ran_out(at(3_000 + TRIAL_MS)));
    assert!(!commanded.on_trial());

    commanded.switch(at(40_000));
    assert!(commanded.keep(at(41_000)));
    commanded.stop(at(50_000));
    commanded.switch(at(50_000));
    assert!(!commanded.ran_out(at(500_000)), "nobody sees it");
}

fn mains(commanded: &Commanded) -> Vec<&str> {
    commanded
        .all()
        .filter(|(_, setting)| **setting == Setting::Main)
        .map(|(name, _)| name)
        .collect()
}

fn chosen_before(names: &[&str]) -> Commanded {
    Commanded::remembered(names.iter().map(|name| (name.to_string(), Setting::Main)))
}

#[test]
fn the_last_chosen_main_screen_comes_first_and_the_others_stay_behind_it() {
    let mut commanded = chosen_before(&["dell", "lg", "dell"]);
    assert_eq!(mains(&commanded), ["dell", "lg"]);
    assert_eq!(commanded.main_on_trial(), None);
    assert_eq!(commanded.change("lg", Setting::Main, at(0)), Ok(()));
    assert_eq!(mains(&commanded), ["lg", "dell"]);
    assert_eq!(commanded.main_on_trial(), Some("lg"));
    assert!(commanded.keep(at(1)));
    assert_eq!(mains(&commanded), ["lg", "dell"]);
    assert_eq!(commanded.main_on_trial(), None);
    let kept: Vec<_> = commanded
        .kept()
        .map(|(name, setting)| (name.to_string(), setting.clone()))
        .collect();
    assert_eq!(Commanded::remembered(kept).now, commanded.now);
}

#[test]
fn a_main_screen_chosen_later_in_a_trial_takes_the_place_of_the_earlier_one() {
    let mut commanded = chosen_before(&["dell"]);
    assert_eq!(commanded.change("lg", Setting::Main, at(0)), Ok(()));
    let first = commanded.trial(at(0)).unwrap().number;
    assert_eq!(commanded.change("hp", Setting::Main, at(1)), Ok(()));
    assert!(commanded.trial(at(1)).unwrap().number > first);
    assert_eq!(mains(&commanded), ["hp", "dell"], "lg leaves no trace");
    assert_eq!(commanded.get("lg", Kind::Main), None);
    assert!(commanded.revert());
    assert_eq!(mains(&commanded), ["dell"]);
}

#[test]
fn choosing_the_main_screen_that_was_kept_puts_nothing_on_trial() {
    let mut commanded = chosen_before(&["dell", "lg"]);
    assert_eq!(commanded.change("dell", Setting::Main, at(0)), Ok(()));
    assert!(!commanded.on_trial());
    assert_eq!(commanded.change("lg", Setting::Main, at(0)), Ok(()));
    assert!(commanded.on_trial());
    assert_eq!(commanded.change("dell", Setting::Main, at(1)), Ok(()));
    assert!(!commanded.on_trial());
    assert_eq!(mains(&commanded), ["dell", "lg"]);
}

#[test]
fn a_chosen_main_screen_that_is_unplugged_during_the_trial_is_put_back() {
    let mut commanded = chosen_before(&["dell", "lg"]);
    assert_eq!(commanded.change("hp", Setting::Flip(true), at(0)), Ok(()));
    assert_eq!(commanded.change("lg", Setting::Main, at(0)), Ok(()));
    assert!(!commanded.gone("dell"), "its own choice is not on trial");
    assert_eq!(mains(&commanded), ["lg", "dell"]);
    assert!(commanded.gone("hp"));
    assert_eq!(mains(&commanded), ["lg", "dell"]);
    assert!(commanded.gone("lg"));
    assert_eq!(mains(&commanded), ["dell", "lg"]);
    assert!(!commanded.on_trial());
}

#[test]
fn chosen_main_screens_count_against_the_limit_of_monitors() {
    let names: Vec<String> = (0..=COMMANDED).map(|number| number.to_string()).collect();
    let mut commanded =
        Commanded::remembered(names.iter().map(|name| (name.clone(), Setting::Main)));
    assert_eq!(mains(&commanded).len(), COMMANDED);
    assert_eq!(
        commanded.change("one more", Setting::Main, at(0)),
        Err(Refused::TooManyMonitors)
    );
    assert_eq!(commanded.change("7", Setting::Flip(true), at(0)), Ok(()));
}

#[test]
fn a_choice_that_takes_the_place_of_another_on_trial_leaves_its_room_free() {
    let kept = (1..COMMANDED).map(|number| (number.to_string(), Setting::Flip(true)));
    let mut commanded = Commanded::remembered(kept);
    assert_eq!(commanded.change("dell", Setting::Main, at(0)), Ok(()));
    assert_eq!(commanded.change("lg", Setting::Main, at(10)), Ok(()));
    assert_eq!(mains(&commanded), ["lg"]);
    let before = commanded.clone();
    assert_eq!(
        commanded.change("hp", Setting::Flip(true), at(20)),
        Err(Refused::TooManyMonitors)
    );
    assert_eq!(commanded, before);
}

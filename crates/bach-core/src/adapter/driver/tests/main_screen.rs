use super::profiles::{NINE, THREE, gone_for_good, keep, profile, using, using_kept};
use super::saving::{saves, shows};
use super::*;

fn named(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

fn wanted(bench: &Bench) -> Vec<u64> {
    let places = bench.driver.main_wanted();
    places.iter().map(|place| place.0).collect()
}

fn shown(bench: &Bench) -> Vec<String> {
    let mut lines = bench.driver.settings_shown();
    lines.retain(|line| line.starts_with("main screen") || line.starts_with("  \""));
    lines
}

fn desk(main: &[&str], saved: bool) -> Profile {
    Profile {
        main: named(main),
        saved,
        ..profile("Desk", vec![plain(PANEL), plain(EIGHT), plain(NINE)])
    }
}

#[test]
fn the_line_of_the_profile_in_use_comes_before_that_of_the_file() {
    let mut bench = using(vec![], vec![desk(&[NINE], false)], &THREE);
    bench.driver.names_main(named(&["not here", EIGHT, NINE]));
    assert_eq!(wanted(&bench), [3, 2]);

    let mut bench = using(vec![], vec![desk(&[NINE], true)], &THREE);
    bench.driver.names_main(named(&[EIGHT]));
    assert_eq!(wanted(&bench), [3]);

    let mut bench = using(vec![], vec![desk(&[NINE], false)], &BOTH);
    bench.driver.names_main(named(&[EIGHT, PANEL]));
    assert_eq!(wanted(&bench), [2, 1]);
}

#[test]
fn a_given_name_stands_for_all_its_monitors_the_lowest_place_first() {
    let mut bench = using(vec![], vec![], &THREE);
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: named(&[NINE, "not here", EIGHT]),
    }]);
    bench.driver.names_main(named(&["big"]));
    assert_eq!(wanted(&bench), [2, 3]);
}

#[test]
fn bach_says_which_screen_is_the_main_one_and_why() {
    let mut bench = using(vec![], vec![], &THREE);
    assert_eq!(shown(&bench), Vec::<String>::new());
    bench.driver.main_is(Some(PlaceId(1)));
    assert_eq!(
        shown(&bench),
        [format!(
            "main screen: place 1 \"{PANEL}\" (nobody named one that is there, so it is the one that has been there longest)"
        )]
    );
    bench.driver.names_main(named(&["LG", NINE, EIGHT]));
    bench.driver.main_is(Some(PlaceId(2)));
    assert_eq!(
        shown(&bench),
        [
            format!("main screen: place 2 \"{EIGHT}\" (from the settings)"),
            "  \"LG\" (from the settings) is not here".to_string(),
            format!("  \"{NINE}\" (from the settings) has no screen of its own on the desktop now"),
        ]
    );
    bench.driver.main_is(None);
    assert_eq!(
        shown(&bench)[0],
        "main screen: none, because no screen is there"
    );
}

#[test]
fn a_profile_is_shown_with_its_main_screens() {
    let mut bench = using(vec![], vec![desk(&[NINE, EIGHT], false)], &THREE);
    let said = shows(&mut bench, "Desk");
    assert!(
        said.contains(&format!(
            "profile \"Desk\" {{\n    main-screen \"{NINE}\" \"{EIGHT}\"\n"
        )),
        "{said}"
    );
}

fn chooses(bench: &mut Bench, place: u64) -> String {
    command(bench, place, Setting::Main)
}

fn command(bench: &mut Bench, place: u64, setting: Setting) -> String {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    let who = control::Who::Place(place);
    let said = bench.driver.command(&mut bench.fake, now, &who, setting);
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, &THREE);
        bench.settle();
    }
    said
}

fn mains_of(changes: &[(String, Setting)]) -> Vec<&str> {
    changes
        .iter()
        .filter(|(_, setting)| *setting == Setting::Main)
        .map(|(name, _)| name.as_str())
        .collect()
}

fn origins(bench: &Bench) -> Vec<(u64, Origin)> {
    let told = bench.driver.monitors_told();
    told.iter()
        .flat_map(|monitor| {
            let main = monitor.settings.iter();
            main.filter(|(setting, _)| *setting == Setting::Main)
                .filter_map(|(_, origin)| Some((monitor.place?, *origin)))
        })
        .collect()
}

#[test]
fn a_main_screen_chosen_by_hand_is_a_trial_and_comes_before_the_file_once_kept() {
    let mut bench = using(vec![], vec![], &THREE);
    bench.driver.names_main(named(&[EIGHT]));
    let said = chooses(&mut bench, 3);
    assert!(said.contains("main yes; it is put back in 15 s"), "{said}");
    assert_eq!(wanted(&bench), [3, 2]);
    assert_eq!(origins(&bench), [(2, Origin::File), (3, Origin::Trial)]);
    keep(&mut bench);
    assert_eq!(origins(&bench), [(2, Origin::File), (3, Origin::Kept)]);
    let kept = bench.driver.all_kept();
    assert_eq!(mains_of(&kept.without), [NINE]);

    chooses(&mut bench, 1);
    assert_eq!(wanted(&bench), [1, 3, 2]);
    bench.later(TRIAL_MS + 100);
    tick(&mut bench);
    assert_eq!(wanted(&bench), [3, 2]);
    assert!(chooses(&mut bench, 3).contains(NOTHING_ON_TRIAL));
}

#[test]
fn a_kept_main_screen_comes_back_after_a_restart_unless_the_file_names_one() {
    let mut bench = using(vec![], vec![], &THREE);
    for place in [3, 2] {
        chooses(&mut bench, place);
        keep(&mut bench);
    }
    let kept = bench.driver.all_kept();
    assert_eq!(mains_of(&kept.without), [EIGHT, NINE]);
    let mut again = using_kept(vec![], vec![], kept, &THREE);
    assert_eq!(wanted(&again), [2, 3]);

    let now = again.now();
    again.driver.names_main(named(&[PANEL]));
    assert_eq!(wanted(&again), [2, 3, 1]);
    again
        .driver
        .settings_changed(&mut again.fake, vec![], Grace::Usual, now);
    assert_eq!(wanted(&again), [1]);
    assert!(mains_of(&again.driver.all_kept().without).is_empty());
}

#[test]
fn a_main_screen_kept_under_a_profile_of_the_file_counts_only_there() {
    let mut bench = using(vec![], vec![desk(&[], false)], &THREE);
    chooses(&mut bench, 3);
    keep(&mut bench);
    let kept = bench.driver.all_kept();
    assert_eq!(mains_of(&kept.within["Desk"]), [NINE]);
    assert!(kept.without.is_empty());
    let mut both = kept.clone();
    both.without = vec![(EIGHT.to_string(), Setting::Main)];

    let same = using_kept(vec![], vec![desk(&[], false)], both.clone(), &THREE);
    assert_eq!(wanted(&same), [3, 2]);
    let elsewhere = using_kept(vec![], vec![desk(&[], false)], both.clone(), &BOTH);
    assert_eq!(wanted(&elsewhere), [2]);
    let named_since = using_kept(vec![], vec![desk(&[PANEL], false)], both, &THREE);
    assert_eq!(wanted(&named_since), [1, 2]);
}

#[test]
fn keeping_a_main_screen_writes_it_into_the_saved_profile_and_nothing_else_does() {
    let mut bench = using(vec![], vec![], &THREE);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert!(bench.driver.all_kept().saved[0].main.is_empty());
    command(&mut bench, 2, Setting::Turn(Turn::Right));
    keep(&mut bench);
    assert!(bench.driver.all_kept().saved[0].main.is_empty());

    for (place, line) in [(3, vec![NINE]), (2, vec![EIGHT, NINE])] {
        chooses(&mut bench, place);
        assert_eq!(wanted(&bench)[0], place);
        keep(&mut bench);
        assert_eq!(bench.driver.all_kept().saved[0].main, line);
        assert_eq!(wanted(&bench)[0], place);
    }
    command(&mut bench, 2, Setting::Turn(Turn::Upright));
    keep(&mut bench);
    let kept = bench.driver.all_kept();
    assert_eq!(kept.saved[0].main, [EIGHT, NINE]);
    assert!(kept.within.is_empty() && mains_of(&kept.without).is_empty());
    assert_eq!(
        origins(&bench),
        [(2, Origin::Profile), (3, Origin::Profile)]
    );
}

#[test]
fn a_new_saved_profile_gets_the_main_screens_that_were_named_in_their_order() {
    let mut bench = using(vec![], vec![], &THREE);
    bench.driver.names_main(named(&["not here", PANEL, NINE]));
    chooses(&mut bench, 2);
    keep(&mut bench);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert_eq!(bench.driver.all_kept().saved[0].main, [EIGHT, PANEL, NINE]);
    assert_eq!(wanted(&bench), [2, 1, 3]);
    assert!(
        bench
            .driver
            .settings_shown()
            .iter()
            .any(|line| line.contains("main yes (from the screen profile)"))
    );
}

#[test]
fn a_monitor_that_could_not_be_the_main_screen_is_refused_by_hand() {
    let mut bench = using(vec![off(EIGHT), mirror(NINE, PANEL, None)], vec![], &THREE);
    let refused = chooses(&mut bench, 2);
    assert!(refused.contains("is switched off"), "{refused}");
    let refused = chooses(&mut bench, 3);
    assert!(
        refused.contains("shows the picture of another"),
        "{refused}"
    );
    lid(&mut bench, true);
    assert!(wanted(&bench).is_empty());

    let mut bench = using(vec![], vec![], &THREE);
    lid(&mut bench, true);
    let refused = chooses(&mut bench, 1);
    assert!(refused.contains("the lid is closed"), "{refused}");
    assert!(!bench.driver.commanded.on_trial());
}

#[test]
fn a_monitor_that_stays_on_although_the_settings_switch_it_off_can_be_the_main_screen() {
    let mut bench = using(vec![off(PANEL)], vec![], &PANEL_ALONE);
    let said = chooses(&mut bench, 1);
    assert!(said.contains("main yes; it is put back"), "{said}");
}

#[test]
fn a_change_is_judged_with_all_that_it_asks() {
    let mut bench = using(vec![off(EIGHT)], vec![], &THREE);
    let number = |bench: &Bench, place| bench.driver.number_of(place).unwrap();
    let (panel, eight) = (number(&bench, 1), number(&bench, 2));
    let asked = [sets(eight, Setting::Main), sets(eight, Setting::Off(false))];
    let trial = changes(&mut bench, None, &asked).unwrap();
    assert_eq!(wanted(&bench), [2]);
    let Done::Changed(trial) = trial else {
        panic!("{trial:?}");
    };
    let asked = [sets(panel, Setting::Off(true)), sets(panel, Setting::Main)];
    assert_eq!(
        changes(&mut bench, trial, &asked),
        Err((Code::Setting, Some(2)))
    );
    assert_eq!(wanted(&bench), [2]);
}

#[test]
fn a_mirror_is_judged_by_what_it_shows_once_all_is_changed() {
    let settings = vec![off(PANEL), mirror(NINE, PANEL, None)];
    let mut bench = using(settings, vec![], &THREE);
    let number = |bench: &Bench, place| bench.driver.number_of(place).unwrap();
    let (panel, nine) = (number(&bench, 1), number(&bench, 3));
    assert!(chooses(&mut bench, 3).contains("main yes; it is put back"));
    let now = bench.now();
    bench.driver.revert_trial(&mut bench.fake, now);
    let asked = [sets(panel, Setting::Off(false)), sets(nine, Setting::Main)];
    assert_eq!(
        changes(&mut bench, None, &asked),
        Err((Code::Setting, Some(2)))
    );

    let mut bench = using(vec![mirror(NINE, PANEL, None)], vec![], &THREE);
    let (panel, nine) = (number(&bench, 1), number(&bench, 3));
    let asked = [sets(nine, Setting::Main), sets(panel, Setting::Off(true))];
    changes(&mut bench, None, &asked).unwrap();
    assert_eq!(wanted(&bench), [3]);
}

#[test]
fn a_chosen_main_screen_that_goes_during_the_trial_is_put_back() {
    let mut bench = using(vec![], vec![], &THREE);
    chooses(&mut bench, 3);
    bench.later(GRACE);
    gone_for_good(&mut bench, &BOTH);
    assert!(wanted(&bench).is_empty());
    assert!(!bench.driver.commanded.on_trial());
}

#[test]
fn a_main_screen_counts_as_chosen_only_when_it_is_the_first_one_named() {
    let mut bench = using(vec![], vec![], &THREE);
    let is = |bench: &mut Bench, place| {
        bench.driver.main_is(place);
        bench.driver.main_chosen()
    };
    assert!(!is(&mut bench, Some(PlaceId(1))), "nobody named one");
    bench.driver.names_main(named(&[NINE, EIGHT]));
    assert!(is(&mut bench, Some(PlaceId(3))));
    assert!(!is(&mut bench, Some(PlaceId(2))), "it stands in");
    assert!(!is(&mut bench, None));
    bench.driver.names_main(named(&["not here", EIGHT]));
    assert!(!is(&mut bench, Some(PlaceId(2))), "it stands in here too");
    bench.driver.give_names(vec![bach_config::Name {
        name: "big".to_string(),
        monitors: named(&[EIGHT, NINE]),
    }]);
    bench.driver.names_main(named(&["big", PANEL]));
    assert!(is(&mut bench, Some(PlaceId(2))));
    assert!(is(&mut bench, Some(PlaceId(3))), "place 2 is dark");
    assert!(!is(&mut bench, Some(PlaceId(1))));
}

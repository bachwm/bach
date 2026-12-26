use super::*;

pub(super) const NINE: &str = "port:HDMI-A-9";
pub(super) const THREE: [(u32, Option<(u32, u32)>); 3] =
    [(7, Some(FULL_HD)), (8, Some(HD)), (9, Some(HD))];

pub(super) fn profile(name: &str, wishes: Vec<Wish>) -> Profile {
    Profile {
        name: name.to_string(),
        called: wishes.iter().map(|wish| wish.name.clone()).collect(),
        monitors: wishes.iter().map(|wish| vec![wish.name.clone()]).collect(),
        wishes,
        main: Vec::new(),
        saved: false,
    }
}

pub(super) fn scaled(name: &str, scale: u32) -> Wish {
    wish(name, Some(scale), None)
}

pub(super) fn using(
    file: Vec<Wish>,
    profiles: Vec<Profile>,
    ports: &[(u32, Option<(u32, u32)>)],
) -> Bench {
    using_kept(file, profiles, Kept::default(), ports)
}

pub(super) fn using_kept(
    file: Vec<Wish>,
    profiles: Vec<Profile>,
    kept: Kept,
    ports: &[(u32, Option<(u32, u32)>)],
) -> Bench {
    let mut bench = Bench::new();
    bench.kinds = BTreeMap::from([(7, 14)]);
    bench.driver.give_profiles(profiles);
    bench.driver.wish(file);
    bench.driver.restore(&mut bench.fake, kept);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
    bench
}

pub(super) fn in_use(bench: &Bench) -> Option<&str> {
    bench.driver.using.as_deref()
}

pub(super) fn gone_for_good(bench: &mut Bench, ports: &[(u32, Option<(u32, u32)>)]) {
    rescan(bench, 100, ports);
    bench.later(GRACE);
    tick(bench);
    bench.settle();
    let request = bench.last_look();
    bench.answer(&request, ports);
    bench.settle();
}

pub(super) fn keep(bench: &mut Bench) {
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
}

fn desk() -> Profile {
    profile("Desk", vec![off(PANEL), scaled(EIGHT, 240), plain(NINE)])
}

#[test]
fn a_dock_whose_monitors_come_one_by_one_gets_its_profile_once_all_are_there() {
    let mut bench = using(vec![], vec![desk()], &PANEL_ALONE);
    assert_eq!(in_use(&bench), None);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), None);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(told_about(&bench, "screen profile"), Vec::<String>::new());

    rescan(&mut bench, 100, &THREE);
    assert_eq!(in_use(&bench), Some("Desk"));
    assert_eq!(sizes(&bench), vec![(2, 640, 360), (3, 1280, 720)]);
    assert_eq!(
        told_about(&bench, "screen profile"),
        ["the screen profile \"Desk\" is in use; it is for the monitors that are here"]
    );
}

#[test]
fn a_monitor_that_is_away_for_a_moment_leaves_its_profile_in_use() {
    let mut bench = using(vec![], vec![desk()], &THREE);
    let before = sizes(&bench);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), Some("Desk"));
    rescan(&mut bench, 1_000, &THREE);
    assert_eq!(in_use(&bench), Some("Desk"));
    assert_eq!(sizes(&bench), before);
    assert_eq!(told_about(&bench, "screen profile").len(), 1);

    gone_for_good(&mut bench, &BOTH);
    assert_eq!(in_use(&bench), None);
    let mut left = sizes(&bench);
    left.sort_unstable();
    assert_eq!(left, vec![(1, 1920, 1080), (2, 1280, 720)]);
    assert_eq!(told_about(&bench, "no screen profile").len(), 1);
}

#[test]
fn the_panel_a_profile_switches_off_comes_on_at_once_when_all_others_go() {
    let mut bench = using(vec![], vec![desk()], &THREE);
    assert!(!lights(&bench).contains(&(7, FULL_HD)));
    rescan(&mut bench, 100, &PANEL_ALONE);
    assert_eq!(in_use(&bench), Some("Desk"), "the others are only held");
    assert_eq!(lights(&bench).last(), Some(&(7, FULL_HD)));

    rescan(&mut bench, 100, &THREE);
    assert_eq!(sizes(&bench), vec![(2, 640, 360), (3, 1280, 720)]);
}

#[test]
fn a_closed_lid_leaves_its_profile_in_use_and_the_panel_dark() {
    let pair = profile("Pair", vec![plain(PANEL), scaled(EIGHT, 240)]);
    let mut bench = using(vec![], vec![pair], &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 640, 360)]);
    lid(&mut bench, true);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), Some("Pair"));
    assert_eq!(sizes(&bench), vec![(2, 640, 360)]);
}

#[test]
fn the_first_of_several_profiles_that_fit_is_taken() {
    let bench = using(
        vec![],
        vec![
            profile("Alone", vec![scaled(PANEL, 180)]),
            profile("One", vec![scaled(PANEL, 240), plain(EIGHT)]),
            profile("Other", vec![scaled(PANEL, 120), plain(EIGHT)]),
        ],
        &BOTH,
    );
    assert_eq!(in_use(&bench), Some("One"));
    assert_eq!(sizes(&bench), vec![(1, 960, 540), (2, 1280, 720)]);
}

#[test]
fn a_profile_wins_over_the_blocks_and_these_give_what_it_leaves_out() {
    let file = vec![
        wish(EIGHT, Some(240), Some(Turn::Right)),
        mirror(PANEL, EIGHT, None),
    ];
    let bench = using(
        file.clone(),
        vec![profile(
            "Pair",
            vec![placed_at(PANEL, 0, 0), scaled(EIGHT, 120)],
        )],
        &BOTH,
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 720, 1280)]);
    assert_eq!(bench.fake.copies, vec![], "a spot takes the mirror away");
    assert_eq!(
        bench.driver.settings_shown(),
        [
            "screen profile: \"Pair\"".to_string(),
            format!(
                "place 1 \"{PANEL}\": scale 1 (Bach's guess), position x=0 y=0 (from the screen profile)"
            ),
            format!(
                "place 2 \"{EIGHT}\": scale 1 (from the screen profile), turned right (from the settings)"
            ),
        ]
    );

    let bench = using(
        file,
        vec![profile(
            "Copy",
            vec![plain(PANEL), mirror(EIGHT, PANEL, None)],
        )],
        &PANEL_ALONE,
    );
    assert_eq!(in_use(&bench), None);
    assert_eq!(
        bench.driver.settings_shown()[0],
        "screen profile: none fits"
    );
}

#[test]
fn what_is_kept_in_a_profile_holds_in_that_profile_only() {
    let pair = profile("Pair", vec![plain(PANEL), scaled(EIGHT, 240)]);
    let mut bench = using(vec![], vec![pair.clone()], &PANEL_ALONE);
    let now = bench.now();
    let left = Setting::Turn(Turn::Left);
    bench
        .driver
        .command(&mut bench.fake, now, &control::Who::Place(1), left);
    keep(&mut bench);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), Some("Pair"));
    assert_eq!(
        sizes(&bench),
        vec![(1, 1080, 1920), (2, 640, 360)],
        "what was kept without a profile lies under it"
    );

    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Upright),
    );
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Scale(Scale::new(120).unwrap()),
    );
    assert!(bench.fake.kept_within.last().unwrap().is_empty());
    keep(&mut bench);
    let within = vec![
        (PANEL.to_string(), Setting::Turn(Turn::Upright)),
        (EIGHT.to_string(), Setting::Scale(Scale::new(120).unwrap())),
    ];
    let mut kept = bench.fake.kept_within.last().unwrap()["Pair"].clone();
    kept.sort_by_key(|(name, _)| name != PANEL);
    assert_eq!(kept, within);
    assert_eq!(
        bench.fake.kept.last().unwrap(),
        &vec![(PANEL.to_string(), Setting::Turn(Turn::Left))]
    );
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);

    gone_for_good(&mut bench, &PANEL_ALONE);
    assert_eq!(in_use(&bench), None);
    assert_eq!(sizes(&bench), vec![(1, 1080, 1920)]);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (3, 1280, 720)]);

    let again = using_kept(vec![], vec![pair], bench.driver.all_kept(), &BOTH);
    assert_eq!(
        sizes(&again),
        vec![(1, 1920, 1080), (2, 640, 360)],
        "after a start the file wins for what it gives"
    );
}

#[test]
fn a_trial_ends_when_another_profile_is_taken_and_not_when_a_monitor_only_comes() {
    let mut bench = using(vec![], vec![desk()], &PANEL_ALONE);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Left),
    );
    rescan(&mut bench, 100, &BOTH);
    let first = trial_now(&bench).unwrap().0;
    rescan(&mut bench, 100, &THREE);
    assert_eq!(in_use(&bench), Some("Desk"));
    assert_eq!(trial_now(&bench), None);
    assert_eq!(told_about(&bench, TRIAL_ENDED_BY_A_PROFILE).len(), 1);
    assert_eq!(bench.driver.commanded(bench.now()).settings, vec![]);

    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Left),
    );
    assert!(
        trial_now(&bench).unwrap().0 > first,
        "no number comes twice"
    );
}

#[test]
fn a_save_takes_profiles_changes_them_and_drops_what_was_kept_in_a_removed_one() {
    let pair = |scale: u32| profile("Pair", vec![plain(PANEL), scaled(EIGHT, scale)]);
    let mut bench = using(vec![], vec![], &BOTH);
    bench.driver.give_profiles(vec![pair(240)]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(in_use(&bench), Some("Pair"));
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 640, 360)]);

    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Left),
    );
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Scale(Scale::new(120).unwrap()),
    );
    keep(&mut bench);
    bench.driver.give_profiles(vec![pair(180)]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(sizes(&bench)[1].1, 853, "the file wins for what it gives");
    assert_eq!(
        bench.fake.kept_within.last().unwrap()["Pair"],
        vec![(PANEL.to_string(), Setting::Turn(Turn::Left))]
    );

    bench.driver.give_profiles(vec![]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(in_use(&bench), None);
    assert!(bench.fake.kept_within.last().unwrap().is_empty());
    assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
}

#[test]
fn a_kept_change_of_an_absent_monitor_is_told_also_while_a_profile_is_in_use() {
    let kept = without(vec![(NINE.to_string(), Setting::Off(true))]);
    let pair = profile("Pair", vec![plain(PANEL), plain(EIGHT)]);
    let bench = using_kept(vec![], vec![pair], kept, &BOTH);
    let told = bench.driver.monitors_told();
    let away = told.iter().find(|monitor| monitor.name == NINE).unwrap();
    assert_eq!(away.settings, vec![(Setting::Off(true), Origin::Kept)]);
}

#[test]
fn the_black_box_hears_which_profile_is_in_use_without_its_name() {
    let memory = crate::blackbox::Memory::default();
    let journal =
        crate::blackbox::start(memory.clone(), crate::blackbox::FILE_CAP, Instant::now()).unwrap();
    let alone = profile("Alone", vec![plain(PANEL)]);
    let mut bench = using(vec![], vec![alone, desk()], &PANEL_ALONE);
    bench.driver.keep(journal);
    rescan(&mut bench, 100, &BOTH);
    rescan(&mut bench, 100, &THREE);
    bench.driver.give_profiles(vec![desk()]);
    settings_change(&mut bench, vec![], &THREE);
    settings_change(&mut bench, vec![], &THREE);
    bench.driver.write_down("end", "");
    let written: Vec<String> = memory
        .until("end")
        .records
        .into_iter()
        .filter(|record| record.kind == "profile")
        .map(|record| record.text)
        .collect();
    assert_eq!(
        written,
        ["none is in use", "2 of 2 is in use", "1 of 1 is in use"]
    );
    assert_eq!(told_about(&bench, "\"Desk\" is in use").len(), 1);
}

#[test]
fn a_mirror_kept_without_a_profile_still_means_that_monitor_under_a_profile() {
    let pair = profile("Pair", vec![plain(EIGHT), plain(NINE)]);
    let mirror = || {
        without(vec![(
            EIGHT.to_string(),
            Setting::Mirror(Some(PANEL.to_string())),
        )])
    };
    let pair_here = [(8, Some(HD)), (9, Some(HD))];
    let mut bench = using_kept(vec![], vec![pair], mirror(), &pair_here);
    bench.driver.give_names(vec![bach_config::Name {
        name: PANEL.to_string(),
        monitors: vec![NINE.to_string()],
    }]);
    settings_change(&mut bench, vec![], &pair_here);
    assert_eq!(in_use(&bench), Some("Pair"));
    assert_eq!(bench.driver.mirrored, vec![]);

    let trio = profile("Trio", vec![plain(PANEL), plain(EIGHT), plain(NINE)]);
    let bench = using_kept(vec![], vec![trio], mirror(), &THREE);
    assert_eq!(bench.driver.mirrored.len(), 1);
}

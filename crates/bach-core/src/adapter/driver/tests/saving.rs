use super::profiles::{
    NINE, THREE, gone_for_good, in_use, keep, profile, scaled, using, using_kept,
};
use super::*;
use crate::control::changing::Tried;
use crate::control::profiles::Asked as Of;
use crate::control::spoken::Code;

type Ports<'a> = &'a [(u32, Option<(u32, u32)>)];

fn settled(bench: &mut Bench, looks: usize, ports: Ports<'_>) {
    bench.settle();
    if let Some(request) = bench.fake.looks().get(looks).cloned() {
        bench.answer(&request, ports);
        bench.settle();
    }
}

fn asks(bench: &mut Bench, ports: Ports<'_>, asked: Of) -> Result<Done, Code> {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    let done = bench.driver.profile_asked(&mut bench.fake, now, asked);
    settled(bench, looks, ports);
    done.map_err(|no| no.code)
}

fn uses(bench: &mut Bench, ports: Ports<'_>, name: &str) -> Result<Done, Code> {
    asks(bench, ports, Of::Use(Some(name.to_string())))
}

pub(super) fn saves(bench: &mut Bench, ports: Ports<'_>, name: &str) -> Result<Done, Code> {
    asks(bench, ports, Of::Save(name.to_string()))
}

fn reverts(bench: &mut Bench, ports: Ports<'_>) {
    bench.later(100);
    let now = bench.now();
    let looks = bench.fake.looks().len();
    bench.driver.revert_trial(&mut bench.fake, now);
    settled(bench, looks, ports);
}

fn runs_out(bench: &mut Bench, ports: Ports<'_>) {
    bench.later(TRIAL_MS + 100);
    let looks = bench.fake.looks().len();
    tick(bench);
    settled(bench, looks, ports);
}

fn on_trial(bench: &Bench) -> bool {
    bench.driver.trial(bench.now()).is_some()
}

fn scale(scale: u32) -> Setting {
    Setting::Scale(Scale::new(scale).unwrap())
}

fn two() -> Vec<Profile> {
    vec![
        profile("Small", vec![scaled(PANEL, 180), plain(EIGHT)]),
        profile("Big", vec![scaled(PANEL, 240), plain(EIGHT)]),
    ]
}

fn picks(bench: &Bench) -> Vec<Option<String>> {
    let kept = bench.driver.all_kept();
    kept.picks.into_iter().map(|pick| pick.profile).collect()
}

pub(super) fn shows(bench: &mut Bench, name: &str) -> String {
    match asks(bench, &BOTH, Of::Show(name.to_string())) {
        Ok(Done::Shown(text)) => text,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_profile_picked_by_hand_is_on_trial_and_kept_for_these_monitors() {
    let mut bench = using(vec![], two(), &BOTH);
    assert_eq!(in_use(&bench), Some("Small"));
    let done = uses(&mut bench, &BOTH, "Big").unwrap();
    assert!(matches!(done, Done::Changed(Some(_))));
    assert_eq!(in_use(&bench), Some("Big"));
    assert_eq!(bench.driver.switches(), Some(Some("Small")));
    assert_eq!(sizes(&bench)[0], (1, 960, 540));
    assert!(picks(&bench).is_empty(), "nothing is remembered yet");

    keep(&mut bench);
    assert!(!on_trial(&bench));
    assert_eq!(bench.driver.switches(), None);
    assert_eq!(picks(&bench), [Some("Big".to_string())]);
    gone_for_good(&mut bench, &PANEL_ALONE);
    assert_eq!(in_use(&bench), None);
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), Some("Big"));

    let again = using_kept(vec![], two(), bench.driver.all_kept(), &BOTH);
    assert_eq!(in_use(&again), Some("Big"), "also after a restart");
}

#[test]
fn a_profile_that_nobody_keeps_gives_way_to_the_one_before() {
    for by_hand in [true, false] {
        let mut bench = using(vec![], two(), &BOTH);
        order(&mut bench, control::Who::Place(1), scale(120));
        keep(&mut bench);
        uses(&mut bench, &BOTH, "Big").unwrap();
        order(
            &mut bench,
            control::Who::Place(2),
            Setting::Turn(Turn::Left),
        );
        assert_eq!(sizes(&bench), vec![(1, 960, 540), (2, 720, 1280)]);
        assert_eq!(bench.driver.switches(), Some(Some("Small")));
        match by_hand {
            true => reverts(&mut bench, &BOTH),
            false => runs_out(&mut bench, &BOTH),
        }
        assert_eq!(in_use(&bench), Some("Small"));
        assert!(!on_trial(&bench));
        assert_eq!(sizes(&bench), vec![(1, 1920, 1080), (2, 1280, 720)]);
        let kept = bench.driver.all_kept();
        assert!(kept.picks.is_empty());
        assert_eq!(kept.within.len(), 1, "{kept:?}");
    }
}

#[test]
fn keeping_a_switch_keeps_what_was_changed_with_it() {
    let mut bench = using(vec![], two(), &BOTH);
    uses(&mut bench, &BOTH, "Big").unwrap();
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Left),
    );
    keep(&mut bench);
    let kept = bench.driver.all_kept();
    assert_eq!(
        kept.within["Big"],
        vec![(EIGHT.to_string(), Setting::Turn(Turn::Left))]
    );
    assert_eq!(picks(&bench), [Some("Big".to_string())]);
}

#[test]
fn switching_back_ends_the_trial_and_another_switch_keeps_where_it_came_from() {
    let mut three = two();
    three.push(profile("Third", vec![scaled(PANEL, 120), plain(EIGHT)]));
    let mut bench = using(vec![], three, &BOTH);
    uses(&mut bench, &BOTH, "Big").unwrap();
    uses(&mut bench, &BOTH, "Third").unwrap();
    assert_eq!(bench.driver.switches(), Some(Some("Small")));
    assert_eq!(
        uses(&mut bench, &BOTH, "Small"),
        Ok(Done::Changed(None)),
        "that is where it began"
    );
    assert_eq!(in_use(&bench), Some("Small"));
    assert_eq!(bench.driver.switches(), None);
}

#[test]
fn a_switch_puts_another_trial_back_first() {
    let mut bench = using(vec![], two(), &BOTH);
    order(&mut bench, control::Who::Place(1), scale(120));
    uses(&mut bench, &BOTH, "Big").unwrap();
    keep(&mut bench);
    assert!(bench.driver.all_kept().within.is_empty());
    assert_eq!(sizes(&bench)[0], (1, 960, 540));
}

#[test]
fn automatic_arranges_the_monitors_as_without_a_profile_until_one_is_picked() {
    let mut bench = using(vec![], two(), &BOTH);
    let done = asks(&mut bench, &BOTH, Of::Use(None)).unwrap();
    assert!(matches!(done, Done::Changed(Some(_))));
    assert_eq!(in_use(&bench), None);
    keep(&mut bench);
    assert!(bench.driver.profiles_told().automatic);
    assert_eq!(
        bench.driver.settings_shown()[0],
        "screen profile: none, as chosen with --automatic"
    );
    gone_for_good(&mut bench, &PANEL_ALONE);
    assert!(!bench.driver.profiles_told().automatic, "none fits here");
    rescan(&mut bench, 100, &BOTH);
    assert_eq!(in_use(&bench), None);
    uses(&mut bench, &BOTH, "Small").unwrap();
    keep(&mut bench);
    assert_eq!(picks(&bench), [Some("Small".to_string())]);
}

#[test]
fn a_switch_ends_when_the_monitors_change_even_if_the_same_profile_would_follow() {
    let mut bench = using(vec![], two(), &BOTH);
    asks(&mut bench, &BOTH, Of::Use(None)).unwrap();
    rescan(&mut bench, 100, &THREE);
    assert_eq!(in_use(&bench), None);
    assert!(!on_trial(&bench));
    assert_eq!(bench.driver.switches(), None);
    assert_eq!(told_about(&bench, TRIAL_ENDED_BY_A_PROFILE).len(), 1);
    gone_for_good(&mut bench, &BOTH);
    assert_eq!(in_use(&bench), Some("Small"));
}

#[test]
fn a_saved_profile_holds_the_screens_as_they_were() {
    let file = vec![placed_at(EIGHT, 0, 0), placed_at(PANEL, 1280, 0)];
    let mut bench = using(file.clone(), vec![], &BOTH);
    order(&mut bench, control::Who::Place(2), scale(240));
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Left),
    );
    keep(&mut bench);
    let before = desktop(&bench);
    assert_eq!(saves(&mut bench, &BOTH, "At home"), Ok(Done::Settled));
    assert_eq!(in_use(&bench), Some("At home"));
    assert!(!on_trial(&bench));
    assert_eq!(desktop(&bench), before);

    asks(&mut bench, &BOTH, Of::Use(None)).unwrap();
    keep(&mut bench);
    order(
        &mut bench,
        control::Who::Place(1),
        Setting::Turn(Turn::Upright),
    );
    keep(&mut bench);
    settings_change(&mut bench, vec![scaled(PANEL, 180)], &BOTH);
    assert_ne!(desktop(&bench), before);
    uses(&mut bench, &BOTH, "At home").unwrap();
    assert_eq!(
        desktop(&bench),
        before,
        "nothing from beneath comes through"
    );

    let again = using_kept(file, vec![], bench.driver.all_kept(), &BOTH);
    assert_eq!(in_use(&again), None, "the trial was never kept");
    assert_eq!(again.driver.profiles_told().all.len(), 1);
}

#[test]
fn a_dark_screen_and_a_mirror_are_saved_as_such() {
    let mut bench = using(vec![mirror(EIGHT, PANEL, None), off(NINE)], vec![], &THREE);
    stand_still(&mut bench, GRACE);
    assert_eq!(saves(&mut bench, &THREE, "Talk"), Ok(Done::Settled));
    let saved = bench.driver.all_kept().saved;
    let of = |name: &str| {
        let wish = saved[0].wishes.iter().find(|wish| wish.name == name);
        wish.unwrap().clone()
    };
    assert_eq!(of(EIGHT).mirror.as_deref(), Some(PANEL));
    assert_eq!((of(EIGHT).scale, of(EIGHT).position), (None, None));
    assert_eq!(of(NINE).off, Some(true));
    assert!(of(PANEL).position.is_some());
    assert_eq!(bench.driver.mirrored.len(), 1);
    assert_eq!(sizes(&bench).len(), 1);
}

#[test]
fn keeping_a_change_in_a_saved_profile_changes_the_profile() {
    let mut bench = using(vec![], vec![], &BOTH);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    order(&mut bench, control::Who::Place(2), scale(240));
    let before = shows(&mut bench, "Desk");
    keep(&mut bench);
    assert_ne!(shows(&mut bench, "Desk"), before);
    let kept = bench.driver.all_kept();
    assert!(kept.within.is_empty());
    let eight = kept.saved[0].wishes.iter().find(|wish| wish.name == EIGHT);
    assert_eq!(eight.unwrap().scale, Scale::new(240));
    assert_eq!(sizes(&bench)[1], (2, 640, 360));

    let again = using_kept(vec![scaled(EIGHT, 180)], vec![], kept, &BOTH);
    assert_eq!(in_use(&again), Some("Desk"));
    assert_eq!(sizes(&again)[1], (2, 640, 360));
}

#[test]
fn a_saved_profile_gets_another_name_and_goes() {
    let mut bench = using(vec![], two(), &BOTH);
    saves(&mut bench, &BOTH, "Mine").unwrap();
    let rename = Of::Rename("Mine".to_string(), "Ours".to_string());
    assert_eq!(asks(&mut bench, &BOTH, rename), Ok(Done::Settled));
    assert_eq!(in_use(&bench), Some("Ours"));
    assert_eq!(picks(&bench), [Some("Ours".to_string())]);
    let delete = Of::Delete("Ours".to_string());
    assert_eq!(asks(&mut bench, &BOTH, delete), Ok(Done::Settled));
    assert_eq!(in_use(&bench), Some("Small"));
    assert!(picks(&bench).is_empty());
    assert_eq!(bench.driver.profiles_told().all.len(), 2);
}

#[test]
fn what_cannot_be_done_is_refused_and_changes_nothing() {
    let mut profiles = two();
    profiles.push(profile("Alone", vec![plain(PANEL)]));
    let mut bench = using(vec![], profiles, &BOTH);
    saves(&mut bench, &BOTH, "Mine").unwrap();
    let kept = bench.driver.all_kept();
    let own = str::to_string;
    for (asked, code) in [
        (Of::Use(Some(own("None"))), Code::Profile),
        (Of::Use(Some(own("Alone"))), Code::Fits),
        (Of::Save(own("Big")), Code::Taken),
        (Of::Save(own("Mine")), Code::Taken),
        (Of::Save(own("-x")), Code::Name),
        (Of::Save(own("")), Code::Name),
        (Of::Rename(own("Big"), own("New")), Code::File),
        (Of::Rename(own("Mine"), own("Big")), Code::Taken),
        (Of::Rename(own("Mine"), own("a/b")), Code::Name),
        (Of::Rename(own("None"), own("New")), Code::Profile),
        (Of::Delete(own("Big")), Code::File),
        (Of::Delete(own("None")), Code::Profile),
        (Of::Show(own("None")), Code::Profile),
    ] {
        assert_eq!(
            asks(&mut bench, &BOTH, asked.clone()),
            Err(code),
            "{asked:?}"
        );
    }
    assert_eq!(bench.driver.all_kept(), kept);

    uses(&mut bench, &BOTH, "Big").unwrap();
    for asked in [
        Of::Save(own("New")),
        Of::Rename(own("Mine"), own("New")),
        Of::Delete(own("Mine")),
    ] {
        assert_eq!(asks(&mut bench, &BOTH, asked), Err(Code::Trial));
    }
    assert!(shows(&mut bench, "Mine").starts_with("profile \"Mine\" {"));
    let now = bench.now();
    let asked = Of::Use(Some(own("Small")));
    let tried = Tried::Profile { saw: None, asked };
    let refused = bench.driver.tried(&mut bench.fake, now, tried);
    assert_eq!(refused.map_err(|no| no.code), Err(Code::Trial));
    assert_eq!(in_use(&bench), Some("Big"));
}

#[test]
fn no_monitor_or_two_of_one_name_cannot_be_saved() {
    let mut bench = using(vec![], vec![], &[]);
    assert_eq!(saves(&mut bench, &[], "Desk"), Err(Code::Monitor));

    let mut bench = using(vec![], vec![], &BOTH);
    let twin = bench.driver.names[0].1.clone();
    bench.driver.names[1].1 = twin;
    assert_eq!(saves(&mut bench, &BOTH, "Desk"), Err(Code::Ambiguous));
}

#[test]
fn at_most_32_profiles_are_saved() {
    let mut bench = using(vec![], vec![], &BOTH);
    for n in 0..32 {
        saves(&mut bench, &BOTH, &format!("P{n}")).unwrap();
    }
    assert_eq!(saves(&mut bench, &BOTH, "One more"), Err(Code::Full));
}

#[test]
fn the_text_of_a_profile_is_what_the_settings_file_takes() {
    let file = vec![
        Wish {
            position: Some(bach_model::Point { x: -640, y: 0 }),
            turn: Some(Turn::Left),
            flipped: Some(true),
            ..sized(EIGHT, HD, Some(60))
        },
        placed_at(PANEL, 80, 0),
        off(NINE),
    ];
    let mut bench = using(file, vec![], &THREE);
    saves(&mut bench, &THREE, "Desk").unwrap();
    let text = shows(&mut bench, "Desk");
    let settings = bach_config::read(format!("version 1\n{text}").as_bytes()).unwrap();
    let read = crate::settings::profiles(&settings);
    let saved = &bench.driver.all_kept().saved[0];
    assert_eq!(read.len(), 1, "{text}");
    assert_eq!(read[0].name, "Desk");
    let by_name = |mut wishes: Vec<Wish>| {
        wishes.sort_by(|a, b| a.name.cmp(&b.name));
        wishes
    };
    assert_eq!(
        by_name(read[0].wishes.clone()),
        by_name(saved.wishes.clone())
    );

    let mut bench = using(vec![mirror(EIGHT, PANEL, None)], vec![], &BOTH);
    saves(&mut bench, &BOTH, "Copy").unwrap();
    let text = shows(&mut bench, "Copy");
    assert!(text.contains(&format!("mirror \"{PANEL}\"")), "{text}");
    bach_config::read(format!("version 1\n{text}").as_bytes()).unwrap();
}

#[test]
fn a_profile_of_the_file_hides_a_saved_one_of_the_same_name_until_it_goes() {
    let mut bench = using(vec![], vec![], &BOTH);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    let theirs = profile("Desk", vec![scaled(PANEL, 240), plain(EIGHT)]);
    bench.driver.give_profiles(vec![theirs]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(sizes(&bench)[0], (1, 960, 540));
    assert_eq!(bench.driver.profiles_told().all.len(), 1);
    bench.driver.give_profiles(vec![]);
    settings_change(&mut bench, vec![], &BOTH);
    assert_eq!(in_use(&bench), Some("Desk"));
    assert_eq!(sizes(&bench)[0], (1, 1920, 1080));
}

#[test]
fn bachctl_is_answered_in_words() {
    let mut bench = using(vec![], two(), &BOTH);
    let now = bench.now();
    let mut says = |asked| {
        bench
            .driver
            .profile_command(&mut bench.fake, now, asked)
            .replace("end of answer\n", "")
    };
    assert_eq!(
        says(Of::Use(Some("Big".to_string()))),
        "the screen profile \"Big\" is in use; this is put back in 15 s unless `bachctl keep` keeps it\n"
    );
    assert!(says(Of::Save("New".to_string())).starts_with("refused: "));
    let listed = bench.driver.profiles_listed();
    assert!(
        listed.contains(&format!(
            "\"Big\": on trial, from the settings, for {PANEL}, {EIGHT}\n"
        )),
        "{listed}"
    );
    assert!(
        listed.contains("\"Small\": fits, from the settings"),
        "{listed}"
    );
    assert_eq!(
        bench.driver.commanded(now).switches.as_deref(),
        Some("\"Big\"")
    );
}

fn spot(bench: &Bench, name: &str) -> Option<(i32, i32)> {
    let saved = bench.driver.all_kept().saved;
    let wish = saved[0].wishes.iter().find(|wish| wish.name == name);
    wish.unwrap().position.map(|at| (at.x, at.y))
}

#[test]
fn positions_that_do_not_fit_together_are_never_saved() {
    let file = vec![placed_at(PANEL, 0, 0), placed_at(EIGHT, 0, 0)];
    let mut bench = using(file, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    let before = desktop(&bench);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    assert_eq!(desktop(&bench), before);
    let (panel, eight) = (spot(&bench, PANEL), spot(&bench, EIGHT));
    assert_eq!((panel, eight), (Some((0, 0)), Some((1920, 0))));
    assert_eq!(bench.driver.layouts.unsound(), None);
}

#[test]
fn a_profile_saved_while_the_screens_change_gets_their_spots_once_they_stand_still() {
    let file = vec![placed_at(PANEL, 0, 0), placed_at(EIGHT, 1920, 0)];
    let mut bench = using(file, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    let now = bench.now();
    let who = control::Who::Place(1);
    bench.driver.command(&mut bench.fake, now, &who, scale(240));
    bench.driver.keep_trial(&mut bench.fake, now);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    assert_eq!(spot(&bench, EIGHT), Some((1920, 0)), "as the file says");
    let rename = Of::Rename("Desk".to_string(), "Work".to_string());
    asks(&mut bench, &BOTH, rename).unwrap();
    stand_still(&mut bench, GRACE);
    assert_eq!(spot(&bench, EIGHT), Some((960, 0)));
    let request = bench.last_look();
    bench.answer(&request, &BOTH);
    bench.settle();
    assert_eq!(desktop(&bench), vec![(1, 0, 960), (2, 960, 1280)]);
    let written = bench.fake.kept_all.last().unwrap().saved[0].clone();
    assert_eq!(written, bench.driver.all_kept().saved[0]);

    order(&mut bench, control::Who::Place(1), scale(120));
    keep(&mut bench);
    stand_still(&mut bench, GRACE);
    assert_eq!(spot(&bench, EIGHT), Some((1920, 0)), "a kept change too");
}

#[test]
fn a_dark_monitor_keeps_its_spot_only_when_the_positions_counted() {
    let dark = |x: i32| Wish {
        off: Some(true),
        ..placed_at(NINE, x, 100)
    };
    let file = vec![
        placed_at(PANEL, 1000, 100),
        placed_at(EIGHT, 2920, 100),
        dark(4200),
    ];
    let mut bench = using(file, vec![], &THREE);
    stand_still(&mut bench, GRACE);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert_eq!(spot(&bench, NINE), Some((3200, 0)));
    assert_eq!(spot(&bench, EIGHT), Some((1920, 0)));

    let file = vec![placed_at(PANEL, 0, 0), placed_at(EIGHT, 0, 0), dark(0)];
    let mut bench = using(file, vec![], &THREE);
    stand_still(&mut bench, GRACE);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert_eq!(spot(&bench, NINE), None);
}

#[test]
fn a_spot_that_the_file_could_not_hold_is_left_out() {
    let dark = Wish {
        off: Some(true),
        ..placed_at(NINE, -1_000_000, 0)
    };
    let file = vec![placed_at(PANEL, 1000, 0), placed_at(EIGHT, 2920, 0), dark];
    let mut bench = using(file, vec![], &THREE);
    stand_still(&mut bench, GRACE);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert_eq!(spot(&bench, NINE), None);
    assert_eq!(spot(&bench, EIGHT), Some((1920, 0)));
    let kept = bench.driver.all_kept();
    assert_eq!(crate::kept::decode(&crate::kept::encode(&kept)), Some(kept));
}

#[test]
fn a_saved_profile_behind_one_of_the_file_does_not_get_that_ones_settings() {
    let mut bench = using(vec![], vec![], &BOTH);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    assert!(bench.driver.spots_due.contains("Desk"));
    let before = bench.driver.all_kept().saved;
    let theirs = profile("Desk", vec![scaled(PANEL, 240), plain(EIGHT)]);
    bench.driver.give_profiles(vec![theirs]);
    settings_change(&mut bench, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    assert_eq!(bench.driver.all_kept().saved, before);
    bench.driver.give_profiles(vec![]);
    settings_change(&mut bench, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    assert_eq!(sizes(&bench)[0], (1, 1920, 1080));
    assert_eq!(spot(&bench, EIGHT), Some((1920, 0)), "its own spots come");
}

#[test]
fn picking_the_profile_in_use_puts_a_change_on_trial_back() {
    let mut bench = using(vec![], two(), &BOTH);
    order(&mut bench, control::Who::Place(1), scale(120));
    assert!(on_trial(&bench));
    assert_eq!(uses(&mut bench, &BOTH, "Small"), Ok(Done::Changed(None)));
    assert!(!on_trial(&bench));
    assert_eq!(sizes(&bench)[0], (1, 1280, 720));
    assert_eq!(picks(&bench), [Some("Small".to_string())]);

    uses(&mut bench, &BOTH, "Big").unwrap();
    order(&mut bench, control::Who::Place(1), scale(120));
    let again = uses(&mut bench, &BOTH, "Big").unwrap();
    assert!(matches!(again, Done::Changed(Some(_))));
    assert_eq!(sizes(&bench)[0], (1, 960, 540), "only the switch is left");
    assert_eq!(bench.driver.switches(), Some(Some("Small")));
}

#[test]
fn a_mirror_of_the_file_is_saved_as_the_monitor_it_really_copies() {
    let mut bench = using(vec![], vec![], &THREE);
    bench.driver.give_names(vec![bach_config::Name {
        name: PANEL.to_string(),
        monitors: vec![EIGHT.to_string()],
    }]);
    settings_change(&mut bench, vec![mirror(NINE, PANEL, None)], &THREE);
    stand_still(&mut bench, GRACE);
    let before = bench.driver.mirrored.clone();
    assert_eq!(before.len(), 1);
    saves(&mut bench, &THREE, "Desk").unwrap();
    assert_eq!(bench.driver.mirrored, before);
    let saved = bench.driver.all_kept().saved;
    let nine = saved[0].wishes.iter().find(|wish| wish.name == NINE);
    assert_eq!(nine.unwrap().mirror.as_deref(), Some(EIGHT));
}

#[test]
fn monitors_that_mirror_each_other_are_saved_as_they_show_themselves() {
    let mut bench = using(vec![], vec![], &BOTH);
    for (place, copied) in [(1, EIGHT), (2, PANEL)] {
        order(
            &mut bench,
            control::Who::Place(place),
            Setting::Mirror(Some(copied.to_string())),
        );
    }
    keep(&mut bench);
    stand_still(&mut bench, GRACE);
    assert_eq!(bench.driver.mirrored, vec![]);
    let before = desktop(&bench);
    assert_eq!(before.len(), 2);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    assert_eq!(desktop(&bench), before);
    let text = shows(&mut bench, "Desk");
    assert!(!text.contains("mirror"), "{text}");
    assert!(text.contains("scale"), "{text}");
    bach_config::read(format!("version 1\n{text}").as_bytes()).unwrap();
}

#[test]
fn what_is_kept_without_a_profile_is_still_written_when_a_switch_is_called_off() {
    let mut bench = using(vec![], two(), &BOTH);
    asks(&mut bench, &BOTH, Of::Use(None)).unwrap();
    keep(&mut bench);
    order(&mut bench, control::Who::Place(1), scale(240));
    keep(&mut bench);
    uses(&mut bench, &BOTH, "Small").unwrap();
    assert_eq!(
        asks(&mut bench, &BOTH, Of::Use(None)),
        Ok(Done::Changed(None))
    );
    assert_eq!(sizes(&bench)[0], (1, 960, 540));
    let written = bench.fake.kept_all.last().unwrap().clone();
    assert_eq!(written, bench.driver.all_kept());
    let again = using_kept(vec![], two(), written, &BOTH);
    assert_eq!(in_use(&again), None);
    assert_eq!(sizes(&again)[0], (1, 960, 540));
}

#[test]
fn two_profiles_saved_while_the_screens_change_both_get_their_spots() {
    let file = vec![placed_at(PANEL, 0, 0), placed_at(EIGHT, 1920, 0)];
    let mut bench = using(file, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    let now = bench.now();
    let who = control::Who::Place(1);
    bench.driver.command(&mut bench.fake, now, &who, scale(240));
    bench.driver.keep_trial(&mut bench.fake, now);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    saves(&mut bench, &BOTH, "Work").unwrap();
    order(
        &mut bench,
        control::Who::Place(2),
        Setting::Turn(Turn::Left),
    );
    keep(&mut bench);
    saves(&mut bench, &BOTH, "Third").unwrap();
    let work = |bench: &Bench, n: usize| {
        let saved = bench.fake.kept_all.last().unwrap().saved[n].clone();
        let at = |name: &str| {
            let wish = saved.wishes.iter().find(|wish| wish.name == name);
            wish.unwrap().position.map(|at| at.x)
        };
        (saved.name.clone(), at(EIGHT))
    };
    stand_still(&mut bench, GRACE);
    assert_eq!(work(&bench, 0), ("Desk".to_string(), Some(1920)));
    assert_eq!(work(&bench, 1), ("Work".to_string(), Some(960)));
    assert_eq!(work(&bench, 2), ("Third".to_string(), Some(960)));
    assert!(bench.driver.spots_due.contains("Desk"));

    let kept = bench.driver.all_kept();
    let due = bench.driver.spots_due.clone();
    for before in [true, false] {
        let mut bench = using_kept(vec![], vec![], kept.clone(), &BOTH);
        stand_still(&mut bench, GRACE);
        bench.driver.spots_due.clone_from(&due);
        uses(&mut bench, &BOTH, "Desk").unwrap();
        if before {
            keep(&mut bench);
        }
        stand_still(&mut bench, GRACE);
        if !before {
            assert!(on_trial(&bench));
            keep(&mut bench);
            assert!(bench.driver.due(bench.now()));
        }
        stand_still(&mut bench, 100);
        assert_eq!(work(&bench, 0), ("Desk".to_string(), Some(960)), "{before}");
        assert!(bench.driver.spots_due.is_empty());
    }
}

#[test]
fn a_profile_saved_while_a_screen_changes_its_mode_waits_for_the_new_spots() {
    let mut bench = wishing_more(vec![], &[(7, &[HD])], &BOTH);
    stand_still(&mut bench, GRACE);
    let now = bench.now();
    let who = control::Who::Place(1);
    let mode = Setting::Mode(hd_wanted());
    bench.driver.command(&mut bench.fake, now, &who, mode);
    bench.driver.keep_trial(&mut bench.fake, now);
    saves(&mut bench, &BOTH, "Desk").unwrap();
    stand_still(&mut bench, GRACE);
    assert_eq!(desktop(&bench), vec![(1, 0, 1280), (2, 1280, 1280)]);
    assert_eq!(spot(&bench, EIGHT), Some((1280, 0)));
    assert!(bench.driver.spots_due.is_empty());
}

fn at_the_login(told: &str, ports: Ports<'_>) -> Bench {
    let settings = bach_config::login::left_by_a_person(told.as_bytes()).unwrap();
    let mut login = using(vec![], vec![], ports);
    login.driver.names_main(settings.main_screen.clone());
    settings_change(&mut login, crate::settings::wishes(&settings), ports);
    login
}

#[test]
fn the_login_gets_the_screens_as_they_stand_once_they_stand_still() {
    let file = vec![
        Wish {
            position: Some(bach_model::Point { x: -640, y: 0 }),
            turn: Some(Turn::Left),
            flipped: Some(true),
            ..sized(EIGHT, HD, Some(60))
        },
        placed_at(PANEL, 80, 0),
    ];
    let mut bench = using(file, vec![], &BOTH);
    bench.driver.names_main(vec![EIGHT.to_string()]);
    stand_still(&mut bench, GRACE - 1);
    assert!(bench.fake.for_the_login.is_empty());
    stand_still(&mut bench, 1);
    let told = bench.fake.for_the_login.clone();
    assert_eq!(told.len(), 1);
    assert!(!told[0].contains("mode"), "{told:?}");
    let login = at_the_login(&told[0], &BOTH);
    assert_eq!(desktop(&login), desktop(&bench));
    assert_eq!(sizes(&login), sizes(&bench));
    assert_eq!(login.driver.main_wanted(), [PlaceId(2)]);

    order(&mut bench, control::Who::Place(1), scale(240));
    stand_still(&mut bench, GRACE);
    assert_eq!(bench.fake.for_the_login, told, "it is only on trial");
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    bench.settle();
    assert_eq!(bench.now(), now);
    let told = bench.fake.for_the_login.last().unwrap().clone();
    let login = at_the_login(&told, &BOTH);
    assert_eq!(sizes(&login), sizes(&bench));
    stand_still(&mut bench, 10 * GRACE);
    assert_eq!(bench.fake.for_the_login.len(), 2);
}

#[test]
fn a_dark_screen_and_a_mirror_are_ordinary_screens_at_the_login() {
    for hidden in [off(EIGHT), mirror(EIGHT, PANEL, None)] {
        let mut bench = using(vec![scaled(PANEL, 180), hidden], vec![], &BOTH);
        stand_still(&mut bench, GRACE);
        assert_eq!(desktop(&bench).len(), 1);
        let told = bench.fake.for_the_login.last().unwrap();
        let login = at_the_login(told, &BOTH);
        assert_eq!(desktop(&login).len(), 2, "{told}");
        assert_eq!(sizes(&login)[0], sizes(&bench)[0]);
    }
}

#[test]
fn a_main_screen_that_is_kept_reaches_the_login_at_once() {
    let mut bench = using(vec![], vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    order(&mut bench, control::Who::Place(2), Setting::Main);
    stand_still(&mut bench, GRACE);
    assert_eq!(bench.fake.for_the_login.len(), 1);
    let now = bench.now();
    bench.driver.keep_trial(&mut bench.fake, now);
    bench.settle();
    let told = bench.fake.for_the_login.last().unwrap();
    assert!(told.contains(&format!("main-screen \"{EIGHT}\"")), "{told}");
}

#[test]
fn monitors_that_cannot_be_told_apart_leave_the_login_nothing_that_is_out_of_date() {
    let mut bench = using(vec![scaled(PANEL, 180)], vec![], &BOTH);
    bench.driver.names_main(vec![PANEL.to_string()]);
    stand_still(&mut bench, GRACE);
    let apart = bench.driver.names.clone();
    for (_, name) in &mut bench.driver.names {
        *name = PANEL.to_string();
    }
    bench.driver.requested = true;
    bench.settle();
    assert_eq!(bench.fake.for_the_login.last().unwrap(), "version 1\n");
    bench.driver.names = apart;
    bench.driver.requested = true;
    bench.settle();
    let told = &bench.fake.for_the_login;
    assert_eq!((told.len(), &told[2]), (3, &told[0]));
}

#[test]
fn spots_that_do_not_fit_the_resolution_at_the_login_leave_the_usual_order_and_the_rest() {
    let file = vec![
        Wish {
            position: Some(bach_model::Point { x: 0, y: 0 }),
            turn: Some(Turn::Upright),
            ..sized(EIGHT, HD, Some(60))
        },
        Wish {
            scale: Some(Scale::new(180).unwrap()),
            ..placed_at(PANEL, 1280, 0)
        },
    ];
    let ports: Ports<'_> = &[(7, Some(FULL_HD)), (8, Some(FULL_HD))];
    let mut bench = using(file, vec![], &BOTH);
    stand_still(&mut bench, GRACE);
    assert_eq!(desktop(&bench), [(2, 0, 1280), (1, 1280, 1280)]);
    let told = bench.fake.for_the_login.last().unwrap();
    let login = at_the_login(told, ports);
    assert_eq!(desktop(&login), [(1, 0, 1280), (2, 1280, 1920)]);
}

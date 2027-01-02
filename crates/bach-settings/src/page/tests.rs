use serde_json::{Value, json};

use bach_theme::BUILT_IN;

use super::*;
use crate::power::tests::{LAPTOP, power};
use crate::power::{BUTTON, ON_BATTERY};
use crate::told::tests::{big, intuos, lap, read, side, told, with_profiles, with_tablets};

fn page(told: &Value) -> (Page, Instant) {
    let now = Instant::now();
    let mut page = Page::default();
    page.hears(read(told), now);
    (page, now)
}

fn asked(does: Option<Does>) -> Vec<String> {
    match does {
        Some(Does::Change(change)) => change.lines,
        other => panic!("no change was asked for: {other:?}"),
    }
}

fn drafted(page: &Page) -> Vec<String> {
    let draft = page.draft.as_ref();
    draft.map(|draft| draft.lines.clone()).unwrap_or_default()
}

fn tried(number: u64, left_ms: u64) -> Value {
    let mut told = told(vec![big(), side()]);
    told["state"]["trial"] =
        json!({"number": number, "left_ms": left_ms, "clock": 1, "stands": false});
    told
}

#[test]
fn the_first_screen_that_shows_something_is_chosen_and_stays_so_until_it_goes() {
    let mut dark = big();
    dark["shows"] = Value::Null;
    dark["standing"] = json!("switched off");
    let (mut page, now) = page(&told(vec![dark, side(), lap()]));
    assert_eq!(page.chosen, Some(5));
    page.press(Spot::Screen(1), now);
    page.hears(read(&told(vec![lap(), side()])), now);
    assert_eq!(page.chosen, Some(1));
    page.press(Spot::Opens(List::Percents), now);
    page.hears(read(&told(vec![side()])), now);
    assert_eq!((page.chosen, page.open), (Some(5), None));
}

#[test]
fn a_size_from_the_list_waits_for_apply_and_nothing_more_is_asked_until_bach_answered() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.press(Spot::Opens(List::Sizes), now);
    let rows = page.rows(List::Sizes);
    let labels: Vec<_> = rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["3840 × 2160", "2560 × 1440", "1920 × 1080"]);
    assert_eq!(
        (rows[0].tag.as_str(), rows[0].on, rows[1].on),
        ("Best", true, false)
    );
    assert_eq!(page.press(Spot::Row(1), now), None);
    let wanted = ["monitor 3 mode 2560x1440@59.951"];
    assert_eq!(
        (page.open, drafted(&page)),
        (None, wanted.map(str::to_owned).to_vec())
    );
    let shows = page.monitor().unwrap().shows.unwrap();
    assert_eq!(shows.mode.size(), (2560, 1440));
    assert_eq!(asked(page.press(Spot::Apply, now)), wanted);
    page.press(Spot::Turn(Turn::Left), now);
    assert_eq!(drafted(&page), wanted);
    assert_eq!(page.press(Spot::Apply, now), None);
    page.is_answered(Some(Refused::new("setting", "no such mode")), now);
    assert_eq!(
        page.trouble.as_deref(),
        Some("Bach refuses this: no such mode")
    );
    assert_eq!(drafted(&page), wanted);
    page.press(Spot::Turn(Turn::Left), now);
    assert_eq!((drafted(&page).len(), page.trouble.as_ref()), (2, None));
    assert_eq!(asked(page.press(Spot::Apply, now)).len(), 2);
    let later = now + ANSWERED_WITHIN;
    assert_eq!(asked(page.press(Spot::Apply, later)).len(), 2);
}

#[test]
fn a_draft_stays_until_it_is_discarded_or_the_screens_the_profile_or_a_trial_change() {
    let same = profiled(Some("Desk"));
    let mut dark = same.clone();
    for at in [0, 1] {
        dark["state"]["monitors"][at]["shows"] = Value::Null;
        dark["state"]["monitors"][at]["standing"] = json!("screens off");
    }
    let mut trial = same.clone();
    trial["state"]["trial"] = json!({"number": 7, "left_ms": 9, "clock": 1, "stands": false});
    let mut moved = same.clone();
    moved["state"]["monitors"][1]["shows"]["x"] = json!(2000);
    let mut off = same.clone();
    off["state"]["monitors"][1]["shows"] = Value::Null;
    off["state"]["monitors"][1]["standing"] = json!("switched off");
    let mut shut = off.clone();
    shut["state"]["monitors"][1]["standing"] = json!("lid closed");
    let mut copies = same.clone();
    copies["state"]["monitors"][1]["shows"]["mirrors"] = json!(3);
    let fewer = told(vec![big()]);
    let other = profiled(Some("Presentation"));
    for (comes, stays) in [
        (&same, true),
        (&dark, true),
        (&trial, false),
        (&moved, false),
        (&off, false),
        (&shut, false),
        (&copies, false),
        (&fewer, false),
        (&other, false),
    ] {
        let (mut page, now) = page(&same);
        page.press(Spot::Turn(Turn::Left), now);
        page.hears(read(comes), now);
        assert_eq!(page.draft.is_some(), stays);
        assert!(stays || page.state == Some(read(comes)));
        page.hears(read(&same), now);
        let turn = page.monitor().unwrap().shows.unwrap().turn;
        assert_eq!(turn == Turn::Left, stays);
        page.focus = Some(Spot::Discard);
        page.press(Spot::Discard, now);
        assert_eq!(
            (&page.draft, page.state.clone()),
            (&None, Some(read(&same)))
        );
        assert_eq!(page.press(Spot::Apply, now), None);
    }
}

#[test]
fn what_is_so_already_or_cannot_be_is_not_asked_for() {
    let (mut page, now) = page(&told(vec![big()]));
    assert!(!page.can(Spot::Lit(false)) && !page.can(Spot::Move(Way::Left)));
    assert!(!page.can(Spot::Opens(List::Mirrors)));
    assert_eq!(page.press(Spot::Lit(false), now), None);
    page.press(Spot::Opens(List::Percents), now);
    assert_eq!(page.press(Spot::Row(4), now), None);
    assert_eq!(page.open, None);
}

#[test]
fn the_question_comes_with_the_safe_answer_in_focus_and_its_clock_runs() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.press(Spot::Opens(List::Sizes), now);
    page.hears(read(&tried(7, 14_300)), now);
    assert_eq!((page.open, page.focus), (None, Some(Spot::Back)));
    let second = Duration::from_secs(1);
    assert_eq!(page.left(now + second), Some(Duration::from_millis(13_300)));
    assert_eq!(page.wakes_in(now), Some(Duration::from_millis(300)));
    assert_eq!(page.wakes_in(now + 15 * second), None);
    let spots = [Spot::Keep, Spot::Back];
    let does = page.key(Key::Press, &spots, now);
    assert_eq!(does, Some(Does::Revert(7)));
    page.key(Key::Next, &spots, now);
    assert_eq!(page.key(Key::Press, &spots, now), Some(Does::Keep(7)));
    assert_eq!(page.key(Key::Escape, &spots, now), Some(Does::Revert(7)));
    page.hears(read(&tried(7, 9_000)), now);
    assert_eq!(page.focus, Some(Spot::Keep));
    page.hears(read(&tried(8, 15_000)), now);
    assert_eq!(page.focus, Some(Spot::Back));
    page.hears(read(&told(vec![big()])), now);
    assert_eq!((page.focus, page.wakes_in(now)), (None, None));
}

#[test]
fn the_keys_go_through_a_list_and_bring_its_rows_into_view() {
    let mut many = big();
    many["modes"] = (0..20)
        .map(|at| json!({"width": 4000 - at * 100, "height": 1000, "mhz": 60000}))
        .collect();
    let (mut page, now) = page(&told(vec![many]));
    let spots = [Spot::Opens(List::Sizes)];
    page.key(Key::Next, &spots, now);
    page.key(Key::Press, &spots, now);
    assert_eq!((page.focus, page.scrolled), (Some(Spot::Row(0)), 0));
    page.key(Key::Up, &spots, now);
    assert_eq!((page.focus, page.scrolled), (Some(Spot::Row(19)), 12));
    page.scrolls(-5);
    assert_eq!(page.scrolled, 7);
    page.scrolls(50);
    assert_eq!(page.scrolled, 12);
    page.key(Key::Down, &spots, now);
    assert_eq!((page.focus, page.scrolled), (Some(Spot::Row(0)), 0));
    page.key(Key::Escape, &spots, now);
    assert_eq!((page.focus, page.open), (Some(spots[0]), None));
}

#[test]
fn a_screen_is_dragged_past_a_small_distance_and_stands_where_it_lands() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.grabs(5, (500.0, 100.0), now);
    page.drags((503.0, 100.0));
    page.drops(0.1, now);
    assert_eq!(page.draft, None);
    page.grabs(5, (500.0, 100.0), now);
    page.drags((100.0, 104.0));
    let landed = page.lands(0.1).unwrap();
    page.drops(0.1, now);
    assert_eq!(page.desk(), landed);
    assert_eq!(
        drafted(&page),
        [
            "monitor 3 position x=1920 y=0",
            "monitor 5 position x=0 y=0"
        ]
    );
    page.hears(read(&told(vec![big(), side()])), now);
    assert_eq!(page.desk(), landed);
}

#[test]
fn a_drag_ends_when_the_screens_change_under_it_and_with_escape() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.grabs(5, (500.0, 100.0), now);
    page.hears(read(&told(vec![big(), side()])), now);
    assert!(page.drag.is_some());
    page.hears(read(&told(vec![big(), side(), lap()])), now);
    assert_eq!(page.drag, None);
    page.grabs(5, (500.0, 100.0), now);
    page.key(Key::Escape, &[], now);
    assert_eq!(page.drag, None);
}

#[test]
fn when_bach_is_gone_nothing_of_the_state_is_left() {
    let (mut page, now) = page(&tried(7, 9_000));
    page.speech = Rc::new(Speech::named(|_| Some("ru_RU.UTF-8".into())));
    page.is_lost("lost-silent");
    let why = "Bach не отвечает. Пробую снова.".to_owned();
    assert_eq!(page.line, Line::Lost(why));
    assert_eq!((page.trial(), page.chosen, page.focus), (None, None, None));
    assert_eq!(page.press(Spot::Keep, now), None);
    assert_eq!(page.press(Spot::Lit(false), now), None);
}

#[test]
fn a_drop_moves_the_screen_that_was_dragged_also_when_another_one_was_chosen_meanwhile() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.grabs(5, (500.0, 100.0), now);
    page.drags((-500.0, 100.0));
    page.press(Spot::Screen(3), now);
    let landed = page.lands(0.1).unwrap();
    let wanted: Vec<_> = landed
        .iter()
        .map(|one| format!("monitor {} position x={} y={}", one.id, one.x, one.y))
        .collect();
    page.drops(0.1, now);
    assert_eq!(asked(page.press(Spot::Apply, now)), wanted);
    page.grabs(5, (500.0, 100.0), now);
    assert_eq!(page.drag, None);
}

#[test]
fn an_open_list_closes_when_what_it_offers_changes() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.press(Spot::Opens(List::Percents), now);
    page.hears(read(&told(vec![big(), side()])), now);
    assert_eq!(page.open, Some(List::Percents));
    let mut copies = big();
    copies["shows"]["mirrors"] = json!(5);
    page.hears(read(&told(vec![copies, side()])), now);
    assert_eq!((page.chosen, page.open), (Some(3), None));
    page.hears(read(&told(vec![big(), side()])), now);
    page.press(Spot::Opens(List::Sizes), now);
    let mut fewer = big();
    fewer["modes"].as_array_mut().unwrap().truncate(1);
    page.hears(read(&told(vec![fewer, side()])), now);
    assert_eq!(page.open, None);
    page.hears(read(&told(vec![big(), side(), lap()])), now);
    page.press(Spot::Opens(List::Mirrors), now);
    let mut dark = side();
    dark["shows"] = Value::Null;
    dark["standing"] = json!("switched off");
    page.hears(read(&told(vec![big(), dark, lap()])), now);
    assert!(page.can(Spot::Opens(List::Mirrors)));
    assert_eq!(page.open, None);
}

#[test]
fn the_keys_pass_over_a_row_that_cannot_be_chosen() {
    let mut dark = side();
    dark["shows"] = Value::Null;
    dark["standing"] = json!("switched off");
    let (mut page, now) = page(&told(vec![big(), dark, lap()]));
    page.press(Spot::Opens(List::Mirrors), now);
    let can: Vec<_> = page.rows(List::Mirrors).iter().map(|row| row.can).collect();
    assert_eq!(can, [true, false, true]);
    page.focus = Some(Spot::Row(0));
    for key in [Key::Down, Key::Down, Key::Up] {
        page.key(key, &[], now);
    }
    assert_eq!(page.focus, Some(Spot::Row(2)));
}

#[test]
fn a_click_counts_only_for_what_stood_there_when_the_button_went_down() {
    let (mut page, now) = page(&tried(7, 9_000));
    page.holds(Spot::Keep);
    page.hears(read(&tried(7, 8_000)), now);
    assert_eq!(page.lets_go(Some(Spot::Keep), now), Some(Does::Keep(7)));
    assert_eq!(page.lets_go(Some(Spot::Keep), now), None);
    page.holds(Spot::Keep);
    assert_eq!(page.lets_go(Some(Spot::Back), now), None);
    page.holds(Spot::Keep);
    page.hears(read(&tried(8, 15_000)), now);
    assert_eq!(page.lets_go(Some(Spot::Keep), now), None);
    page.holds(Spot::Keep);
    page.is_lost("lost-silent");
    page.hears(read(&tried(8, 15_000)), now);
    assert_eq!(page.lets_go(Some(Spot::Keep), now), None);
    page.hears(read(&told(vec![big(), side()])), now);
    page.holds(Spot::Turn(Turn::UpsideDown));
    page.hears(read(&told(vec![side()])), now);
    assert_eq!(page.lets_go(Some(Spot::Turn(Turn::UpsideDown)), now), None);
}

fn profiled(in_use: Option<&str>) -> Value {
    with_profiles(told(vec![big(), side()]), in_use)
}

fn picks(page: &mut Page, label: &str, now: Instant) -> Option<Does> {
    page.press(Spot::Opens(List::Profiles), now);
    let rows = page.rows(List::Profiles);
    let at = rows.iter().position(|row| row.label == label).unwrap();
    page.press(Spot::Row(at), now)
}

fn types(page: &mut Page, text: &str, now: Instant) {
    for letter in text.chars() {
        assert_eq!(page.key(Key::Typed(letter), &[], now), None);
    }
}

#[test]
fn a_question_or_a_name_is_in_front_of_the_page() {
    let now = Instant::now();
    let front = |label| {
        let (mut page, _) = page(&profiled(Some("Desk")));
        assert_eq!(page.front(), Front::Page);
        assert_eq!(picks(&mut page, label, now), None);
        page.front()
    };
    assert_eq!(front("Delete Desk…"), Front::Question);
    assert_eq!(front("Rename Desk…"), Front::Name);
    let mut tried = profiled(None);
    tried["state"]["trial"] = json!({"number": 7, "left_ms": 9, "clock": 1, "stands": false});
    assert_eq!(page(&tried).0.front(), Front::Question);
}

#[test]
fn the_profiles_that_fit_come_first_and_only_a_saved_one_in_use_is_renamed_or_deleted() {
    let labels = |in_use| -> Vec<String> {
        let (page, _) = page(&profiled(in_use));
        let rows = page.rows(List::Profiles).into_iter();
        rows.map(|row| row.label).collect()
    };
    let always = [
        "Presentation",
        "Desk",
        "Automatic",
        "On the go",
        "Save as new profile…",
    ];
    assert_eq!(labels(None), always);
    assert_eq!(labels(Some("Presentation")), always);
    let saved = labels(Some("Desk"));
    assert_eq!(saved[..5], always);
    assert_eq!(saved[5..], ["Rename Desk…", "Delete Desk…"]);
    let (page, _) = page(&profiled(Some("Desk")));
    let rows = page.rows(List::Profiles);
    let on: Vec<bool> = rows.iter().map(|row| row.on).collect();
    assert_eq!(on, [false, true, false, false, false, false, false]);
    assert!(!rows[3].can && rows[2].can);
}

#[test]
fn a_bach_without_profiles_offers_none() {
    let (mut page, now) = page(&told(vec![big()]));
    assert!(!page.can(Spot::Opens(List::Profiles)));
    page.press(Spot::Opens(List::Profiles), now);
    assert_eq!(page.open, None);
}

#[test]
fn a_profile_from_the_list_is_asked_for_by_its_name() {
    let (mut page, now) = page(&profiled(Some("Desk")));
    assert_eq!(picks(&mut page, "Desk", now), None);
    assert_eq!(picks(&mut page, "On the go", now), None);
    let does = picks(&mut page, "Presentation", now);
    let name = Some("Presentation".to_owned());
    assert_eq!(does, Some(Does::Use { name, trial: None }));
    assert_eq!(page.open, None);
    assert_eq!(picks(&mut page, "Automatic", now), None);
    let later = now + ANSWERED_WITHIN;
    let does = picks(&mut page, "Automatic", later);
    let none = Does::Use {
        name: None,
        trial: None,
    };
    assert_eq!(does, Some(none));
}

#[test]
fn a_name_is_typed_changed_and_asked_for_and_a_refusal_leaves_it_there() {
    let (mut page, now) = page(&profiled(None));
    assert_eq!(picks(&mut page, "Save as new profile…", now), None);
    assert!(page.is_typing() && !page.can(Spot::Yes));
    types(&mut page, "  ", now);
    assert_eq!(page.key(Key::Press, &[], now), None);
    types(&mut page, "Büroo", now);
    for key in [Key::Left, Key::Rub, Key::Right, Key::Rub, Key::First] {
        page.key(key, &[], now);
    }
    page.key(Key::Erase, &[], now);
    page.key(Key::Last, &[], now);
    types(&mut page, "o 2", now);
    assert_eq!(page.dialog.as_ref().unwrap().text, " Büro 2");
    let save = Some(Does::Save(" Büro 2".to_owned()));
    assert_eq!(page.key(Key::Press, &[], now), save);
    types(&mut page, "x", now);
    page.hears(read(&profiled(None)), now);
    assert!(!page.can(Spot::Yes));
    assert_eq!(page.key(Key::Press, &[], now), None);
    page.is_answered(Some(Refused::new("taken", "")), now);
    let dialog = page.dialog.as_ref().unwrap();
    assert_eq!(
        dialog.refused.as_deref(),
        Some("There is a profile of that name already.")
    );
    assert_eq!(
        (dialog.text.as_str(), page.trouble.as_ref()),
        (" Büro 2", None)
    );
    page.key(Key::Rub, &[], now);
    assert_eq!(page.dialog.as_ref().unwrap().refused, None);
    let save = Some(Does::Save(" Büro ".to_owned()));
    assert_eq!(page.press(Spot::Yes, now), save);
    page.is_answered(None, now);
    assert_eq!((&page.dialog, page.is_typing()), (&None, false));
}

#[test]
fn a_name_has_an_end() {
    let (mut page, now) = page(&profiled(None));
    picks(&mut page, "Save as new profile…", now);
    types(&mut page, &"ä".repeat(500), now);
    let dialog = page.dialog.as_ref().unwrap();
    assert_eq!((dialog.text.chars().count(), dialog.caret), (64, 64));
}

#[test]
fn renaming_starts_with_the_name_and_deleting_with_the_safe_answer() {
    let (mut page, now) = page(&profiled(Some("Desk")));
    page.focus = Some(Spot::Opens(List::Profiles));
    picks(&mut page, "Rename Desk…", now);
    assert!(page.is_typing() && !page.can(Spot::Yes));
    types(&mut page, "s", now);
    let does = Does::Rename("Desk".to_owned(), "Desks".to_owned());
    assert_eq!(page.dialog.as_ref().unwrap().does(), Some(does));
    page.key(Key::Escape, &[], now);
    assert_eq!(page.dialog, None);
    assert_eq!(page.focus, Some(Spot::Opens(List::Profiles)));
    picks(&mut page, "Delete Desk…", now);
    assert_eq!((page.focus, page.is_typing()), (Some(Spot::No), false));
    let spots = [Spot::Yes, Spot::No];
    page.key(Key::Press, &spots, now);
    assert_eq!(page.dialog, None);
    picks(&mut page, "Delete Desk…", now);
    page.key(Key::Next, &spots, now);
    let does = Some(Does::Delete("Desk".to_owned()));
    assert_eq!(page.key(Key::Press, &spots, now), does);
}

#[test]
fn a_question_about_a_profile_goes_when_another_one_or_other_screens_come() {
    let three = with_profiles(told(vec![big(), side(), lap()]), Some("Desk"));
    let mut trial = profiled(Some("Desk"));
    trial["state"]["trial"] = json!({"number": 7, "left_ms": 9, "clock": 1, "stands": false});
    for (comes, goes) in [
        (profiled(Some("Desk")), false),
        (profiled(Some("Presentation")), true),
        (profiled(None), true),
        (three, true),
        (trial, true),
    ] {
        for act in ["Save as new profile…", "Rename Desk…", "Delete Desk…"] {
            let (mut page, now) = page(&profiled(Some("Desk")));
            picks(&mut page, act, now);
            page.holds(Spot::Yes);
            page.hears(read(&comes), now);
            assert_eq!(page.dialog.is_none(), goes, "{act}");
            assert!(!goes || page.lets_go(Some(Spot::Yes), now).is_none());
        }
    }
}

#[test]
fn many_profiles_scroll_and_what_can_be_done_with_them_stays_in_sight() {
    let mut told = profiled(Some("Desk"));
    let all = told["state"]["profiles"]["all"].as_array_mut().unwrap();
    for at in 0..20 {
        all.push(json!({"name": format!("P{at}"), "from": "saved", "fits": true, "monitors": []}));
    }
    let (mut page, now) = page(&told);
    page.press(Spot::Opens(List::Profiles), now);
    page.scrolls(100);
    assert_eq!(page.scrolled, 24 - PROFILES_SHOWN);
    page.focus = Some(Spot::Row(0));
    page.key(Key::Up, &[], now);
    assert_eq!((page.focus, page.scrolled), (Some(Spot::Row(26)), 17));
}

#[test]
fn the_arrows_go_where_they_point_in_each_direction() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    let spots = [Spot::Lit(true), Spot::Lit(false)];
    page.focus = Some(spots[0]);
    page.key(Key::Right, &spots, now);
    assert_eq!(page.focus, Some(spots[1]));
    page.key(Key::Left, &spots, now);
    assert_eq!(page.focus, Some(spots[0]));
    page.speech = Rc::new(Speech::named(|_| Some("he_IL.UTF-8".into())));
    page.key(Key::Left, &spots, now);
    assert_eq!(page.focus, Some(spots[1]));
    page.key(Key::Right, &spots, now);
    assert_eq!(page.focus, Some(spots[0]));
}

#[test]
fn keys_for_a_question_that_is_over_answer_that_one_and_the_next_ones_ask_anew() {
    let (mut page, now) = page(&tried(4, 9_000));
    let answers = [Spot::Keep, Spot::Back];
    page.key(Key::Left, &answers, now);
    assert_eq!(page.key(Key::Press, &answers, now), Some(Does::Keep(4)));
    page.hears(read(&told(vec![big(), side()])), now);
    page.is_answered(Some(Refused::new("trial", "")), now);
    let spots = [Spot::Turn(Turn::Upright), Spot::Turn(Turn::Left)];
    page.key(Key::Left, &spots, now);
    assert_eq!(page.key(Key::Press, &spots, now), None);
    assert_eq!(drafted(&page), ["monitor 3 turned left"]);
    page.key(Key::Escape, &spots, now);
    page.key(Key::Left, &[spots[0], Spot::Apply], now);
    asked(page.key(Key::Press, &[spots[0], Spot::Apply], now));
}

#[test]
fn a_theme_or_a_mode_is_picked_with_what_the_other_is_now() {
    let (mut page, now) = page(&told(vec![big()]));
    page.press(Spot::Tab(Tab::Colours), now);
    page.worn = Worn {
        themes: vec![("aurora", BUILT_IN), ("gilt", BUILT_IN)],
        name: "sand".to_owned(),
        mode: Shade::Light,
    };
    page.holds(Spot::Theme("gilt"));
    page.worn.themes.remove(0);
    assert_eq!(page.lets_go(Some(Spot::Theme("gilt")), now), None);
    let gilt = Some(("gilt".to_owned(), Shade::Light));
    assert_eq!(page.picked.take(), gilt);
    page.press(Spot::Mode(Shade::Dark), now);
    let sand = Some(("sand".to_owned(), Shade::Dark));
    assert_eq!(page.picked.take(), sand);
    page.holds(Spot::Theme("aurora"));
    page.lets_go(Some(Spot::Theme("gilt")), now);
    assert_eq!(page.picked, None);
}

#[test]
fn the_colours_stay_when_bach_is_gone_and_make_way_for_a_question() {
    let (mut page, now) = page(&told(vec![big()]));
    page.press(Spot::Tab(Tab::Colours), now);
    page.worn.name = "gilt".to_owned();
    page.focus = Some(Spot::Mode(Shade::Dark));
    page.is_lost("lost-silent");
    assert_eq!((page.tab, page.worn.name.as_str()), (Tab::Colours, "gilt"));
    assert_eq!(page.focus, Some(Spot::Mode(Shade::Dark)));
    page.hears(read(&tried(7, 9_000)), now);
    assert_eq!((page.tab, page.focus), (Tab::Displays, Some(Spot::Back)));
}

#[test]
fn a_value_of_the_power_page_is_picked_and_a_grey_one_is_not() {
    let (mut page, now) = page(&told(vec![big()]));
    page.press(Spot::Tab(Tab::Power), now);
    page.power = power(LAPTOP);
    let opens = Spot::Opens(List::Power(&BUTTON));
    page.press(opens, now);
    let on = |page: &Page| {
        let rows = page.rows(List::Power(&BUTTON));
        rows.iter().position(|row| row.on)
    };
    assert_eq!(on(&page), Some(0));
    page.power = power(&LAPTOP.replace("button bach", "button system"));
    assert_eq!(on(&page), None);
    assert_eq!(page.press(Spot::Row(2), now), None);
    assert_eq!(
        (page.sets.take(), page.open),
        (Some((&BUTTON, "screens-off")), None)
    );
    page.press(Spot::Manage(false), now);
    assert_eq!(page.sets.take(), Some((&MANAGE, "no")));
    page.power = power(&LAPTOP.replace("sleep yes", "sleep no unsupported"));
    page.press(opens, now);
    page.press(Spot::Row(1), now);
    assert_eq!((page.sets, page.open), (None, Some(List::Power(&BUTTON))));
    page.shuts();
    page.press(Spot::Opens(List::Power(&ON_BATTERY)), now);
    assert_eq!(page.open, None);
}

#[test]
fn the_power_page_and_its_open_list_stay_when_bach_is_gone() {
    let (mut page, now) = page(&told(vec![big()]));
    page.press(Spot::Tab(Tab::Power), now);
    page.power = power(LAPTOP);
    page.focus = Some(Spot::Opens(List::Power(&BUTTON)));
    page.press(Spot::Opens(List::Power(&BUTTON)), now);
    page.is_lost("lost-silent");
    assert_eq!(
        (page.tab, page.open),
        (Tab::Power, Some(List::Power(&BUTTON)))
    );
    assert_eq!(
        (page.focus, &page.power),
        (Some(Spot::Row(0)), &power(LAPTOP))
    );
}

#[test]
fn the_tablet_page_turns_the_tablet_and_opens_the_picker_only_when_a_tablet_is_there() {
    let bare = told(vec![big()]);
    let none = with_tablets(bare.clone(), &[], Value::Null);
    let one = with_tablets(bare.clone(), &[intuos()], Value::Null);
    for (told, can) in [(bare, false), (none, false), (one, true)] {
        let (mut page, now) = page(&told);
        page.press(Spot::Tab(Tab::Tablet), now);
        page.trouble = Some("the picker failed before".to_owned());
        assert_eq!(page.press(Spot::Select, now), None);
        assert_eq!(page.trouble, None);
        assert_eq!((page.selects, page.can(Spot::Select)), (can, can));
        let (spot, does) = (Spot::Rotate(Turn::Left), Does::Rotate(Turn::Left));
        assert_eq!(page.can(spot), can);
        assert_eq!(page.press(spot, now), can.then_some(does));
    }
}

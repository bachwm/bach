use std::rc::Rc;

use serde_json::{Value, json};

use super::*;
use bach_theme::BUILT_IN;

use crate::page::{Key, Worn};
use crate::power::all;
use crate::power::tests::{DESKTOP, LAPTOP, power};
use crate::told::tests::{
    big, intuos, lap, part_of, read, side, told, with_main, with_profiles, with_tablets,
};

const EACH: [Tab; 4] = [Tab::Displays, Tab::Colours, Tab::Power, Tab::Tablet];

fn faces() -> Faces {
    Faces::built_in().unwrap()
}

fn page(told: &Value) -> (Page, Instant) {
    let now = Instant::now();
    let mut page = Page::default();
    page.hears(read(told), now);
    (page, now)
}

fn says(plan: &Plan, wanted: &str) -> bool {
    plan.shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Text { text, .. } if text.contains(wanted)))
}

fn on_trial(lines: usize) -> Value {
    let mut told = told(vec![big(), side()]);
    told["state"]["trial"] = json!({"number": 7, "left_ms": 11_200, "clock": 1, "stands": false});
    told["state"]["monitors"][0]["settings"] = (0..lines)
        .map(|at| {
            json!({"setting": format!("some-new-setting-number-{at}"), "value": "x", "from": "trial"})
        })
        .collect();
    told
}

#[test]
fn a_window_of_any_size_gets_the_board_that_is_shown_larger() {
    let boards = [
        (WIDE, WIDE, 1.0),
        ((2000.0, 1400.0), WIDE, 1.0),
        (NARROW, NARROW, 1.0),
        ((658.0, 396.0), WIDE, 0.5),
        ((10.0, 10.0), NARROW, 10.0 / 1026.0),
    ];
    for (window, board, zoom) in boards {
        let fitted = Fitted::new(window);
        assert_eq!((fitted.board, fitted.zoom), (board, zoom), "{window:?}");
    }
    let fitted = Fitted::new((WIDE.0 + 1100.0, WIDE.1));
    assert_eq!(fitted.on_the_board((560.0, 20.0)), (10.0, 20.0));
    for window in [(80.0, 200.0), (300.0, 40.0), (1.0, 1.0)] {
        let Fitted {
            board,
            zoom,
            left,
            top,
        } = Fitted::new(window);
        let ends = (left + board.0 * zoom, top + board.1 * zoom);
        assert!(ends.0 <= window.0 + 0.01 && ends.1 <= window.1 + 0.01);
    }
}

#[test]
fn a_dropped_screen_stays_in_the_picture_until_it_is_discarded() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    page.press(Spot::Screen(5), now);
    let faces = faces();
    let spots = |page: &Page, now| plan(page, &faces, WIDE, now).spots;
    let before = spots(&page, now);
    page.grabs(5, (500.0, 100.0), now);
    page.drags((-500.0, 100.0));
    page.drops(0.1, now);
    assert_ne!(spots(&page, now), before);
    page.press(Spot::Discard, now);
    assert_eq!(spots(&page, now), before);
}

#[test]
fn in_every_language_apply_and_cancel_stand_in_place_of_the_profile_and_fit() {
    let told = with_profiles(told(vec![big(), side()]), Some("Desk"));
    in_each_language_and_layout(|speech, board| {
        let (mut page, now) = page(&told);
        page.speech = Rc::clone(speech);
        page.press(Spot::Turn(Turn::Left), now);
        let faces = faces();
        let plan = plan(&page, &faces, board, now);
        fits(&plan, &faces, board);
        all_apart(&plan, board);
        for name in ["apply", "cancel", "not-yet"] {
            assert!(says(&plan, &speech.text(name)), "{name}");
        }
        assert_eq!(plan.order().last(), Some(&Spot::Apply));
        assert_eq!(plan.area(Spot::Opens(List::Profiles)), None);
    });
}

fn all_apart(plan: &Plan, board: (f32, f32)) {
    for (at, (spot, area)) in plan.spots.iter().enumerate() {
        assert!(
            area.x >= 0.0 && area.right() <= board.0,
            "{spot:?} {area:?}"
        );
        assert!(
            area.y >= 0.0 && area.bottom() <= board.1,
            "{spot:?} {area:?}"
        );
        for (other, there) in plan.spots.iter().skip(at + 1) {
            let (area, there) = (area.inset(0.01), there.inset(0.01));
            let apart = area.right() <= there.x
                || there.right() <= area.x
                || area.bottom() <= there.y
                || there.bottom() <= area.y;
            assert!(apart, "{spot:?} {other:?}");
        }
        assert_eq!(plan.at(area.middle()), Some(*spot));
    }
}

#[test]
fn everything_stands_on_the_board_and_no_two_spots_lie_over_each_other() {
    let faces = faces();
    for board in [WIDE, NARROW] {
        for monitors in [vec![big()], vec![big(), side()], vec![big(), side(), lap()]] {
            let (page, now) = page(&with_main(told(monitors), 5, true));
            all_apart(&plan(&page, &faces, board, now), board);
        }
    }
}

#[test]
fn an_open_list_takes_every_click_but_the_one_that_closes_and_shows_eight_rows() {
    let faces = faces();
    let mut many = big();
    many["modes"] = (0..20)
        .map(|at| json!({"width": 4000 - at * 100, "height": 1000, "mhz": 60000}))
        .collect();
    for board in [WIDE, NARROW] {
        for list in [List::Sizes, List::Percents, List::Rates, List::Mirrors] {
            let (mut page, now) = page(&told(vec![many.clone(), side(), lap()]));
            page.press(Spot::Opens(list), now);
            if page.open.is_none() {
                continue;
            }
            let plan = plan(&page, &faces, board, now);
            let sheet = plan.sheet.unwrap();
            assert!(sheet.y > 0.0 && sheet.bottom() < board.1, "{sheet:?}");
            let rows = plan.order();
            assert!(rows.len() <= ROWS_SHOWN && !rows.is_empty());
            assert_eq!(plan.spots.len(), rows.len() + 1);
            for spot in rows {
                let area = plan.area(spot).unwrap();
                assert!(matches!(spot, Spot::Row(_)) && sheet.holds(area.middle()));
            }
        }
    }
}

#[test]
fn the_question_names_what_is_tried_and_offers_both_answers() {
    let (page, now) = page(&on_trial(2));
    let plan = plan(&page, &faces(), WIDE, now);
    assert_eq!(plan.order(), [Spot::Keep, Spot::Back]);
    assert!(says(&plan, "some-new-setting-number-1") && says(&plan, "12"));
}

#[test]
fn what_does_not_fit_into_the_question_cannot_be_kept() {
    let (page, now) = page(&on_trial(200));
    let plan = plan(&page, &faces(), WIDE, now);
    assert_eq!(plan.order(), [Spot::Back]);
    assert!(says(&plan, "more on trial than fits"));
    let sheet = plan.sheet.unwrap();
    assert!(sheet.y > 0.0 && sheet.bottom() < WIDE.1);
}

#[test]
fn a_screen_that_is_off_or_shows_another_stands_beside_the_picture() {
    let (mut mirror, mut off) = (side(), lap());
    mirror["shows"]["mirrors"] = json!(3);
    off["shows"] = Value::Null;
    off["standing"] = json!("switched off");
    let (page, now) = page(&told(vec![big(), mirror, off]));
    let plan = plan(&page, &faces(), WIDE, now);
    assert!(says(&plan, "Dell P2414H shows Dell S3221QS"));
    assert!(says(&plan, "Built-in screen is off"));
    assert!(plan.area(Spot::Screen(5)).is_some() && plan.area(Spot::Screen(1)).is_some());
    assert_eq!(plan.area(Spot::Lit(false)), None);
}

#[test]
fn a_dragged_screen_goes_with_the_pointer_and_its_landing_is_shown() {
    let (mut page, now) = page(&told(vec![big(), side()]));
    let faces = faces();
    let before = plan(&page, &faces, WIDE, now);
    page.grabs(5, (500.0, 100.0), now);
    page.drags((440.0, 180.0));
    let after = plan(&page, &faces, WIDE, now);
    let (was, is) = (
        before.area(Spot::Screen(5)).unwrap(),
        after.area(Spot::Screen(5)).unwrap(),
    );
    assert!((is.x - was.x + 60.0).abs() < 0.01 && (is.y - was.y - 80.0).abs() < 0.01);
    assert_eq!(before.area(Spot::Screen(3)), after.area(Spot::Screen(3)));
    let ghosts = after
        .shapes
        .iter()
        .filter(|shape| matches!(shape, Shape::Screen { ghost: true, .. }));
    assert_eq!(ghosts.count(), 1);
}

#[test]
fn without_bach_or_without_a_screen_the_window_says_so() {
    let mut page = Page::default();
    let now = Instant::now();
    page.is_lost("lost-no-session");
    assert!(says(
        &plan(&page, &faces(), WIDE, now),
        "None is running here"
    ));
    page.hears(read(&told(vec![])), now);
    let plan = plan(&page, &faces(), WIDE, now);
    assert!(says(&plan, "No screen is plugged in"));
    let [displays, colours, power, tablet] = EACH.map(Spot::Tab);
    let close = Spot::Close;
    assert_eq!(plan.order(), [displays, colours, power, tablet, close]);
}

#[test]
fn the_window_can_be_closed_over_a_question_but_the_keys_answer_that_first() {
    for board in [WIDE, NARROW] {
        let (page, now) = page(&on_trial(200));
        let plan = plan(&page, &faces(), board, now);
        let close = plan.area(Spot::Close).unwrap();
        assert!(close.x > plan.sheet.unwrap().right());
        assert_eq!(plan.at(close.middle()), Some(Spot::Close));
        assert!(!plan.order().contains(&Spot::Close));
    }
    let (page, now) = page(&with_profiles(told(vec![big(), side()]), None));
    let order = |board| plan(&page, &faces(), board, now).order();
    let [displays, colours, power, tablet] = EACH.map(Spot::Tab);
    let (profiles, close) = (Spot::Opens(List::Profiles), Spot::Close);
    let wide = [displays, colours, power, tablet, profiles, close];
    assert_eq!(order(WIDE)[..6], wide);
    let narrow = [profiles, displays, colours, power, tablet, close];
    assert_eq!(order(NARROW)[..6], narrow);
}

fn on_the_board(plan: &Plan, board: (f32, f32)) {
    let sheet = plan.sheet.unwrap();
    assert!(sheet.y > 0.0 && sheet.bottom() < board.1, "{sheet:?}");
    let close = plan.area(Spot::Close).unwrap();
    assert!(close.x >= sheet.right() || close.right() <= sheet.x || close.bottom() <= sheet.y);
    for (spot, area) in &plan.spots {
        if *spot == Spot::Close {
            continue;
        }
        let inside = sheet.holds((area.x, area.y)) && sheet.holds((area.right(), area.bottom()));
        assert!(inside, "{spot:?} {area:?}");
    }
}

#[test]
fn the_list_of_profiles_and_its_questions_stand_on_every_board() {
    let faces = faces();
    let long = "Wide name of a profile at a desk";
    let mut many = with_profiles(told(vec![big(), side()]), Some(long));
    let all = many["state"]["profiles"]["all"].as_array_mut().unwrap();
    all[2]["name"] = json!(long);
    for at in 0..20 {
        all.push(json!({"name": format!("P{at}"), "from": "saved", "fits": true, "monitors": []}));
    }
    for board in [WIDE, NARROW] {
        let (mut page, now) = page(&many);
        assert!(says(&plan(&page, &faces, board, now), "Wide name of a"));
        page.press(Spot::Opens(List::Profiles), now);
        let open = plan(&page, &faces, board, now);
        on_the_board(&open, board);
        assert_eq!(open.order().len(), PROFILES_SHOWN + 3);
        let acts = scrolling(&page.rows(List::Profiles));
        for act in 0..3 {
            page.press(Spot::Opens(List::Profiles), now);
            page.press(Spot::Row(acts + act), now);
            on_the_board(&plan(&page, &faces, board, now), board);
            page.press(Spot::No, now);
        }
    }
}

#[test]
fn a_long_name_is_shown_around_its_caret() {
    let told = with_profiles(told(vec![big(), side()]), None);
    let (mut page, now) = page(&told);
    page.press(Spot::Opens(List::Profiles), now);
    page.press(Spot::Row(scrolling(&page.rows(List::Profiles))), now);
    let faces = faces();
    assert_eq!(plan(&page, &faces, WIDE, now).area(Spot::Yes), None);
    for letter in "A".chars().chain(std::iter::repeat_n('W', 40)).chain(['Z']) {
        page.key(Key::Typed(letter), &[], now);
    }
    let end = plan(&page, &faces, WIDE, now);
    assert!(says(&end, "WWZ") && !says(&end, "AWW"));
    assert!(end.area(Spot::Yes).is_some());
    page.key(Key::First, &[], now);
    let start = plan(&page, &faces, WIDE, now);
    assert!(says(&start, "AWW") && !says(&start, "WWZ"));
}

#[test]
fn the_question_before_deleting_shows_the_whole_name_as_it_is() {
    let faces = faces();
    let wide = "W".repeat(31);
    let names = [
        "Desk 2".to_owned(),
        "Desk  2".to_owned(),
        "The very  long name of my desk 2".to_owned(),
        format!("{wide}A"),
        format!("{wide}B"),
    ];
    for name in names {
        let mut told = with_profiles(told(vec![big(), side()]), Some(&name));
        told["state"]["profiles"]["all"][2]["name"] = json!(name);
        let (mut page, now) = page(&told);
        assert!(name.len() > 7 || says(&plan(&page, &faces, WIDE, now), &name));
        page.press(Spot::Opens(List::Profiles), now);
        let rows = page.rows(List::Profiles).len();
        page.press(Spot::Row(rows - 1), now);
        let asked = plan(&page, &faces, WIDE, now);
        on_the_board(&asked, WIDE);
        let title: String = asked
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, high, at, .. }
                    if *high == 26.0 && asked.sheet.unwrap().holds(*at) =>
                {
                    assert!(faces.medium.width(text.trim_end(), 26.0) <= DIALOG - 2.0 * DIALOG_PAD);
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(title, format!("Delete {name}?"));
    }
}

fn fits(plan: &Plan, faces: &Faces, board: (f32, f32)) {
    let card = |shape: &Shape| {
        matches!(
            shape,
            Shape::Plate {
                fill: Fill::Card,
                ..
            }
        )
    };
    let first = plan.shapes.iter().position(card).unwrap_or_default();
    let around = plan.sheet.unwrap_or(Area::new(0.0, 0.0, board.0, board.1));
    let shapes = &plan.shapes[first..];
    let plates: Vec<Area> = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Plate { area, .. } => Some(*area),
            _ => None,
        })
        .chain([around])
        .collect();
    let mut texts: Vec<(Area, &str)> = Vec::new();
    for shape in shapes {
        let Shape::Text {
            text,
            at: (x, y),
            high,
            side,
            ..
        } = shape
        else {
            continue;
        };
        assert!(faces.medium.draws(text), "{text}");
        let width = faces.medium.width(text, *high);
        let x = match side {
            Side::Left => *x,
            Side::Middle => x - width / 2.0,
            Side::Right => x - width,
        };
        let one = Area::new(x, y - high / 2.0, width, *high);
        let apart = |other: &Area| {
            one.right() <= other.x
                || other.right() <= one.x
                || one.bottom() <= other.y
                || other.bottom() <= one.y
        };
        for plate in plates.iter().filter(|plate| !apart(plate)) {
            assert!(one.x >= plate.x && one.right() <= plate.right(), "{text}");
            assert!(one.y >= plate.y && one.bottom() <= plate.bottom(), "{text}");
        }
        assert!(around.holds(one.middle()), "{text}");
        for (other, beside) in &texts {
            assert!(apart(other), "{text} and {beside}");
        }
        texts.push((one, text));
    }
    assert!(!texts.is_empty());
}

fn in_each_language_and_layout(checks: impl Fn(&Rc<Speech>, (f32, f32))) {
    for language in ["en_US.UTF-8", "ru_RU.UTF-8", "he_IL.UTF-8"] {
        let speech = Rc::new(Speech::named(|_| Some(language.into())));
        for board in [WIDE, NARROW] {
            checks(&speech, board);
        }
    }
}

#[test]
fn in_every_language_all_words_are_there_can_be_drawn_and_fit() {
    let faces = faces();
    let mut known = with_profiles(told(vec![big(), side(), lap()]), Some("Desk"));
    known["state"]["settings"]["trouble"] = json!("mistakes");
    known["state"]["settings"]["mistakes"] = json!(5);
    let states = [(3, true), (3, false), (5, true)].map(|(id, chosen)| {
        let mut known = with_main(known.clone(), id, chosen);
        let line = json!([{"setting": "main", "value": "yes", "from": "file"}]);
        known["state"]["monitors"][0]["settings"] = line;
        known
    });
    in_each_language_and_layout(|speech, board| {
        let now = Instant::now();
        let mut page = Page::with(Rc::clone(speech));
        for known in [&known].into_iter().chain(&states) {
            page.hears(read(known), now);
            page.chosen = Some(3);
            fits(&plan(&page, &faces, board, now), &faces, board);
        }
    });
}

#[test]
fn in_every_language_the_lists_and_the_questions_fit() {
    let faces = faces();
    let known = with_profiles(told(vec![big(), side()]), Some("Desk"));
    let mut tried = on_trial(0);
    tried["state"]["monitors"][0]["settings"] = json!([
        {"setting": "mode", "value": "1920x1080", "from": "trial"},
        {"setting": "scale", "value": "1.5", "from": "trial"},
        {"setting": "turned", "value": "left", "from": "trial"},
        {"setting": "position", "value": "x=0 y=0", "from": "trial"},
    ]);
    let mut main = with_main(with_profiles(on_trial(0), Some("Desk")), 3, true);
    main["state"]["monitors"][0]["settings"] =
        json!([{"setting": "main", "value": "yes", "from": "trial"}]);
    let filed = with_profiles(main.clone(), Some("Presentation"));
    in_each_language_and_layout(|speech, board| {
        let now = Instant::now();
        let mut page = Page::with(Rc::clone(speech));
        page.hears(read(&known), now);
        let checks = |page: &Page| {
            let plan = plan(page, &faces, board, now);
            assert!(plan.sheet.is_some());
            fits(&plan, &faces, board);
        };
        let lists = [List::Sizes, List::Percents, List::Rates, List::Mirrors];
        for list in lists {
            page.press(Spot::Opens(list), now);
            checks(&page);
            page.shuts();
        }
        let acts = scrolling(&page.rows(List::Profiles));
        for act in 0..3 {
            page.press(Spot::Opens(List::Profiles), now);
            checks(&page);
            page.press(Spot::Row(acts + act), now);
            assert!(page.dialog.is_some());
            checks(&page);
            page.press(Spot::No, now);
        }
        page.hears(read(&tried), now);
        checks(&page);
        for main in [&main, &filed] {
            page.hears(read(main), now);
            checks(&page);
            assert!(plan(&page, &faces, board, now).area(Spot::Keep).is_some());
        }
    });
}

#[test]
fn in_every_language_the_page_of_the_colours_offers_every_theme_and_fits() {
    let faces = faces();
    let themes: Vec<_> = bach_theme::BROUGHT.map(|name| (name, BUILT_IN)).into();
    in_each_language_and_layout(|speech, board| {
        let now = Instant::now();
        let mut page = Page::with(Rc::clone(speech));
        page.press(Spot::Tab(Tab::Colours), now);
        page.worn = Worn {
            themes: themes.clone(),
            name: "gilt".to_owned(),
            mode: Shade::Light,
        };
        for saved in [
            None,
            Some(Ok("theme.kdl")),
            Some(Err("theme.kdl:2 ".repeat(40))),
        ] {
            page.saved = saved;
            let plan = plan(&page, &faces, board, now);
            fits(&plan, &faces, board);
            all_apart(&plan, board);
            let shown = bach_theme::BROUGHT.into_iter().map(Spot::Theme);
            let modes = [Shade::Dark, Shade::Light].map(Spot::Mode);
            for spot in shown.chain(modes).chain([Spot::Close]) {
                assert!(plan.area(spot).is_some(), "{spot:?}");
            }
            let chosen: Vec<bool> = plan
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Desk {
                        chosen, colours, ..
                    } => {
                        assert_eq!(*colours, BUILT_IN.light);
                        Some(*chosen)
                    }
                    _ => None,
                })
                .collect();
            let gilt = bach_theme::BROUGHT.map(|name| name == "gilt");
            assert_eq!(chosen, gilt);
        }
    });
}

#[test]
fn in_every_language_the_page_of_the_power_fits_and_offers_what_can_work() {
    let faces = faces();
    let cannot_sleep = LAPTOP.replace("sleep yes", "sleep no unsupported");
    let kept = LAPTOP.replace(" bach", " system");
    let stopped = LAPTOP.replace("runs yes", "runs no");
    let on_the_charger = LAPTOP.replace("charger no", "charger yes");
    let no_profiles = LAPTOP.replace("power-saver balanced", "none");
    let no_upower = LAPTOP.replace("limit off", "limit no upower");
    let computers = [
        (LAPTOP, 15),
        (&on_the_charger, 15),
        (&kept, 15),
        (&cannot_sleep, 12),
        (&no_profiles, 13),
        (&no_upower, 14),
        (&stopped, 6),
        (DESKTOP, 3),
        ("", 2),
    ];
    in_each_language_and_layout(|speech, board| {
        for (told, offered) in computers {
            let now = Instant::now();
            let mut page = Page::with(Rc::clone(speech));
            page.press(Spot::Tab(Tab::Power), now);
            page.power = power(told);
            let mistake = Some("power.kdl:2 ".repeat(40));
            for (set, trouble) in [(false, None), (true, None), (true, mistake)] {
                if set {
                    let lid = ("lid-closed-on-charger", "sleep".to_owned());
                    let button = ("power-button", "screens-off".to_owned());
                    page.power.set.extend([lid, button]);
                }
                page.power.trouble = trouble;
                let plan = plan(&page, &faces, board, now);
                fits(&plan, &faces, board);
                all_apart(&plan, board);
                let opens = |spot: &Spot| matches!(spot, Spot::Opens(_));
                assert_eq!(plan.order().into_iter().filter(opens).count(), offered);
                for spot in [Spot::Manage(true), Spot::Manage(false)] {
                    assert_eq!(plan.area(spot).is_some(), !told.is_empty(), "{spot:?}");
                }
                assert!(plan.area(Spot::Close).is_some());
            }
        }
    });
}

#[test]
fn in_every_language_the_lists_of_the_power_page_cover_their_field_and_fit() {
    let faces = faces();
    in_each_language_and_layout(|speech, board| {
        let now = Instant::now();
        let mut page = Page::with(Rc::clone(speech));
        page.press(Spot::Tab(Tab::Power), now);
        page.power = power(&LAPTOP.replace("saver balanced", "saver balanced performance"));
        for setting in all() {
            let opens = Spot::Opens(List::Power(setting));
            let field = plan(&page, &faces, board, now).area(opens).unwrap();
            page.press(opens, now);
            let open = plan(&page, &faces, board, now);
            on_the_board(&open, board);
            fits(&open, &faces, board);
            assert!(open.sheet.unwrap().holds(field.middle()));
            assert_eq!(open.order().len(), setting.offers.len());
            page.shuts();
            for offer in setting.offers {
                page.power.set.insert(setting.name, (*offer).to_owned());
                let whole = page.power.says(speech, setting, offer);
                assert!(says(&plan(&page, &faces, board, now), &whole), "{whole}");
            }
        }
    });
}

#[test]
fn the_power_page_names_what_does_not_work_and_who_helps() {
    let faces = faces();
    let now = Instant::now();
    let mut page = Page::default();
    page.press(Spot::Tab(Tab::Power), now);
    page.power = power(LAPTOP);
    let shown = |page: &Page| plan(page, &faces, WIDE, now);
    let fine = shown(&page);
    assert!(says(&fine, "On battery now") && says(&fine, "The system decides"));
    assert!(says(&fine, "Ask what to do") && !says(&fine, "bachctl doctor"));
    for plugged in ["no other", "another"] {
        let when = format!("When {plugged} screen is plugged in");
        assert!(says(&fine, &when), "{when}");
    }
    page.power = power(&LAPTOP.replace("sleep yes", "sleep no forbidden"));
    let lacks = shown(&page);
    assert!(says(&lacks, "forbids sleep") && says(&lacks, "bachctl doctor"));
    let lids = ["lid-closed-on-battery", "lid-closed-on-charger"];
    for [sleeps, stays] in [lids, [lids[1], lids[0]]] {
        let mut page = Page::default();
        page.press(Spot::Tab(Tab::Power), now);
        page.power = power(&LAPTOP.replace("sleep yes", "sleep no forbidden"));
        let set = [("manage", "no"), (sleeps, "sleep"), (stays, "stay-awake")];
        page.power.set = set.map(|(name, value)| (name, value.to_owned())).into();
        assert!(says(&shown(&page), "forbids sleep"), "{sleeps}");
    }
    page.power.trouble = Some("power.kdl:2:8: a mistake".to_owned());
    assert!(says(&shown(&page), "a mistake"));
    page.saved = Some(Ok("power.kdl"));
    let saved = shown(&page);
    assert!(says(&saved, "Saved in power.kdl.") && !says(&saved, "a mistake"));
}

fn at_the_tablet(told: &Value, speech: &Rc<Speech>) -> (Page, Instant) {
    let now = Instant::now();
    let mut page = Page::with(Rc::clone(speech));
    page.hears(read(told), now);
    page.press(Spot::Tab(Tab::Tablet), now);
    (page, now)
}

#[test]
fn in_every_language_the_page_of_the_tablet_fits_and_offers_what_can_be_done() {
    let faces = faces();
    let two = told(vec![big(), side()]);
    let long = "A Drawing Tablet With an Unusually Long Name, Pen and Touch";
    let long = json!({"name": long, "width_um": null, "height_um": null});
    let part = part_of(Some(3), "DEL-S3221QS-ABC1");
    let away = part_of(None, "GSM-LG-ULTRAGEAR-WITH-A-VERY-LONG-NAME-0042");
    let states = [
        (two.clone(), false),
        (with_tablets(two.clone(), &[], Value::Null), false),
        (with_tablets(two.clone(), &[intuos()], part), true),
        (with_tablets(two, &[intuos(), long], away), true),
    ];
    in_each_language_and_layout(|speech, board| {
        for (told, can) in &states {
            let (mut page, now) = at_the_tablet(told, speech);
            for trouble in [None, Some("bach-tablet: no ".repeat(40))] {
                page.trouble = trouble;
                let plan = plan(&page, &faces, board, now);
                fits(&plan, &faces, board);
                all_apart(&plan, board);
                assert_eq!(plan.area(Spot::Select).is_some(), *can);
                let mut turns = Turn::ALL.map(Spot::Rotate).into_iter();
                assert!(turns.all(|spot| plan.area(spot).is_some() == *can));
            }
        }
    });
}

#[test]
fn the_tablet_is_drawn_in_its_own_proportions_as_it_lies_and_named() {
    let faces = faces();
    let english = Rc::new(Speech::named(|_| None));
    let sizes = [
        (json!(152_000), json!(95_000), 1.6, "15.2 by 9.5 cm"),
        (json!(100_000), json!(125_000), 0.8, "10.0 by 12.5 cm"),
        (json!(0), json!(95_000), 0.5, "0.0 by 9.5 cm"),
        (Value::Null, Value::Null, 1.6, "Wacom"),
    ];
    for ((width, height, wanted, said), turn) in sizes.iter().zip(Turn::ALL) {
        let one = json!({"name": "Wacom Intuos S Pen", "width_um": width, "height_um": height});
        let mut told = with_tablets(told(vec![big()]), &[one], Value::Null);
        for turn in [Turn::Upright, turn] {
            told["state"]["tablets"]["turned"] = json!(turn.word());
            let (page, now) = at_the_tablet(&told, &english);
            let plan = plan(&page, &faces, WIDE, now);
            let mut shapes = plan.shapes.iter();
            let feels = shapes.find_map(|shape| match shape {
                Shape::Plate { area, edge, .. } if *edge == Edge::Glow(2.0) => Some(*area),
                _ => None,
            });
            let feels = feels.unwrap();
            let ratio = feels.width / feels.height;
            let wanted = if turn.lies() { 1.0 / wanted } else { *wanted };
            assert!((ratio - wanted).abs() < 0.001, "{ratio} {wanted}");
            assert!(says(&plan, "Wacom Intuos S Pen") && says(&plan, said));
            assert!(feels.width <= BODY.0 && feels.height <= BODY.1);
            let points = Shape::Arrow {
                middle: feels.middle(),
                turn,
            };
            assert!(plan.shapes.contains(&points), "{turn:?}");
        }
    }
}

#[test]
fn the_tablet_page_says_why_nothing_can_be_chosen() {
    let faces = faces();
    let bare = told(vec![big()]);
    let none = with_tablets(bare.clone(), &[], Value::Null);
    let english = Rc::new(Speech::named(|_| None));
    let said = |page: &Page, wanted| says(&plan(page, &faces, WIDE, Instant::now()), wanted);
    let (older, _) = at_the_tablet(&bare, &english);
    assert!(said(&older, "Bach was updated") && said(&older, "Log out once"));
    let (mut none, _) = at_the_tablet(&none, &english);
    assert!(said(&none, "No drawing tablet is plugged in"));
    assert!(said(&none, "Is yours plugged in?"));
    none.trouble = Some("bach-tablet: not there".to_owned());
    assert!(said(&none, "bach-tablet: not there"));
    none.is_lost("lost-no-session");
    assert!(said(&none, "None is running here"));
}

#[test]
fn in_every_language_a_refusal_below_the_settings_is_shown_whole() {
    let faces = faces();
    in_each_language_and_layout(|speech, board| {
        for code in words::REFUSALS.iter().filter(|code| **code != "name") {
            let now = Instant::now();
            let mut page = Page::with(Rc::clone(speech));
            page.hears(read(&told(vec![big(), side()])), now);
            page.trouble = Some(speech.text(&format!("refused-{code}")));
            let said = page.trouble.clone().unwrap();
            assert!(says(&plan(&page, &faces, board, now), &said), "{said}");
        }
    });
}

fn hebrew(told: &Value) -> (Page, Instant) {
    let (mut page, now) = page(told);
    page.speech = Rc::new(Speech::named(|_| Some("he_IL.UTF-8".into())));
    (page, now)
}

#[test]
fn a_leftwards_window_is_mirrored_and_the_picture_of_the_screens_is_not() {
    let faces = faces();
    let told = with_profiles(told(vec![big(), side()]), None);
    for board in [WIDE, NARROW] {
        let (english, now) = page(&told);
        let english = plan(&english, &faces, board, now);
        let (page, now) = hebrew(&told);
        let hebrew = plan(&page, &faces, board, now);
        let shift = if board == WIDE { PAGES } else { 0.0 };
        for screen in [Spot::Screen(3), Spot::Screen(5)] {
            let there = hebrew.area(screen).unwrap();
            let there = Area {
                x: there.x + shift,
                ..there
            };
            assert_eq!(Some(there), english.area(screen));
        }
        for spot in [Spot::Opens(List::Sizes), Spot::Opens(List::Percents)] {
            let (there, here) = (english.area(spot).unwrap(), hebrew.area(spot).unwrap());
            assert!((here.x - (board.0 - there.right())).abs() < 0.1, "{spot:?}");
        }
        let at = |step| hebrew.area(Spot::Move(step)).unwrap().x;
        assert!(at(crate::desk::Way::Right) < at(crate::desk::Way::Down));
    }
}

#[test]
fn the_caret_follows_what_is_typed_in_each_direction() {
    let told = with_profiles(told(vec![big(), side()]), None);
    let faces = faces();
    for (leftwards, letters, first, last) in [
        (false, "Desk", 0.0, 1.0),
        (false, "שולחן", 1.0, 0.0),
        (true, "Desk", 0.0, 1.0),
        (true, "שולחן", 1.0, 0.0),
    ] {
        let (mut page, now) = if leftwards {
            hebrew(&told)
        } else {
            page(&told)
        };
        page.press(Spot::Opens(List::Profiles), now);
        page.press(Spot::Row(scrolling(&page.rows(List::Profiles))), now);
        for letter in letters.chars() {
            page.key(Key::Typed(letter), &[], now);
        }
        let caret = |page: &Page| {
            let shapes = plan(page, &faces, WIDE, now).shapes;
            let mut carets = shapes.iter().filter_map(|shape| match shape {
                Shape::Plate { area, .. } if area.width == 2.0 => Some(area.x),
                _ => None,
            });
            let mut texts = shapes.iter().filter_map(|shape| match shape {
                Shape::Text { text, at, side, .. } if text == letters => Some((at.0, *side)),
                _ => None,
            });
            let (x, side) = texts.next_back().unwrap();
            let width = faces.medium.width(letters, 17.0);
            let left = if side == Side::Right { x - width } else { x };
            assert_eq!(side == Side::Right, leftwards);
            (carets.next_back().unwrap() - left) / width
        };
        let near = |one: f32, other: f32| assert!((one - other).abs() < 0.03, "{one} {other}");
        near(caret(&page), last);
        let back = if last > first { Key::Left } else { Key::Right };
        for _ in letters.chars() {
            page.key(back, &[], now);
        }
        near(caret(&page), first);
    }
}

#[test]
fn an_arrow_goes_to_the_monitor_it_points_at_in_each_direction() {
    let faces = faces();
    let told = told(vec![side(), big()]);
    for (page, now) in [page(&told), hebrew(&told)] {
        let mut page = page;
        let plan = plan(&page, &faces, WIDE, now);
        let mut screens = [Spot::Screen(3), Spot::Screen(5)];
        screens.sort_by(|one, other| {
            let [one, other] = [one, other].map(|spot| plan.area(*spot).unwrap().x);
            one.total_cmp(&other)
        });
        let [left, right] = screens;
        page.focus = Some(left);
        page.key(Key::Right, &plan.order(), now);
        assert_eq!(page.focus, Some(right));
        page.key(Key::Left, &plan.order(), now);
        assert_eq!(page.focus, Some(left));
        page.key(Key::Left, &plan.order(), now);
        assert!(!screens.map(Some).contains(&page.focus));
    }
}

#[test]
fn the_main_screen_is_named_marked_and_offered_to_the_others() {
    let faces = faces();
    let two = told(vec![big(), side()]);
    let shown = |told: &Value, id: u64, board: (f32, f32)| {
        let (mut page, now) = page(told);
        page.press(Spot::Screen(id), now);
        plan(&page, &faces, board, now)
    };
    let marked = |plan: &Plan, id: u64| {
        let screen = plan.area(Spot::Screen(id)).unwrap();
        plan.shapes.iter().any(|shape| {
            matches!(shape, Shape::Text { text, at, .. } if text == "Main" && screen.holds(*at))
        })
    };
    for board in [WIDE, NARROW] {
        let chosen = with_main(two.clone(), 3, true);
        let this = shown(&chosen, 3, board);
        assert!(says(&this, "This one") && !says(&this, "for now"));
        assert_eq!(this.area(Spot::Main), None);
        assert!(marked(&this, 3) && !marked(&this, 5));
        let other = shown(&chosen, 5, board);
        assert!(says(&other, "Now: Dell S3221QS"));
        assert!(other.area(Spot::Main).is_some());
        assert_eq!(other.order().last(), Some(&Spot::Main));

        let stands_in = shown(&with_main(two.clone(), 3, false), 3, board);
        assert!(says(&stands_in, "This one, for now"));
        assert!(stands_in.area(Spot::Main).is_some());

        let mut written = chosen.clone();
        written["state"]["monitors"][0]["settings"] =
            json!([{"setting": "main", "value": "yes", "from": "file"}]);
        assert!(says(&shown(&written, 3, board), "From your settings file"));
        assert!(!says(&shown(&written, 5, board), "From your settings file"));
    }
}

#[test]
fn the_main_screen_is_left_out_where_there_is_no_choice() {
    let faces = faces();
    let mut copy = side();
    copy["shows"]["mirrors"] = json!(3);
    let states = [
        (told(vec![big(), side()]), 3),
        (with_main(told(vec![big()]), 3, false), 3),
        (with_main(told(vec![big(), copy.clone()]), 3, true), 3),
        (with_main(told(vec![big(), copy, lap()]), 3, true), 5),
    ];
    for (told, id) in states {
        let (mut page, now) = page(&told);
        page.chosen = Some(id);
        for board in [WIDE, NARROW] {
            let plan = plan(&page, &faces, board, now);
            assert!(!says(&plan, "Main screen"));
            assert_eq!(plan.area(Spot::Main), None);
        }
    }
}

#[test]
fn the_mark_of_the_main_screen_never_leaves_its_screen() {
    let faces = faces();
    let mut upright = side();
    upright["shows"]["turned"] = json!("left");
    upright["shows"]["x"] = json!(0);
    let mut below = big();
    below["shows"]["scale_percent"] = json!(100);
    below["shows"]["y"] = json!(1920);
    let told = with_main(told(vec![below, upright]), 5, true);
    in_each_language_and_layout(|speech, board| {
        let now = Instant::now();
        let mut page = Page::with(Rc::clone(speech));
        page.hears(read(&told), now);
        let plan = plan(&page, &faces, board, now);
        let screen = plan.area(Spot::Screen(5)).unwrap();
        assert!(screen.height >= 84.0 && screen.width < 60.0, "{screen:?}");
        assert!(!plan.shapes.iter().any(
            |shape| matches!(shape, Shape::Text { text, .. } if *text == speech.text("main"))
        ));
    });
}

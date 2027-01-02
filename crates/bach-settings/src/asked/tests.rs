use serde_json::{Value, json};

use super::*;
use crate::told::tests::{big, lap, read, side, told, with_main};

fn three() -> Value {
    told(vec![big(), side(), lap()])
}

fn placed(mut told: Value) -> Value {
    told["state"]["monitors"][0]["settings"] =
        json!([{"setting": "position", "value": "x=0 y=0", "from": "kept"}]);
    told
}

fn lines(told: &Value, id: u64, wish: Wish) -> Vec<String> {
    change(&read(told), id, wish).unwrap().lines
}

fn nothing(told: &Value, id: u64, wish: Wish) {
    assert_eq!(change(&read(told), id, wish), None, "{wish:?}");
}

const fn mode(width: u32, height: u32, mhz: u32) -> Mode {
    Mode { width, height, mhz }
}

fn off(mut monitor: Value) -> Value {
    monitor["shows"] = Value::Null;
    monitor["standing"] = json!("switched off");
    monitor
}

fn copying(mut monitor: Value, copied: u64) -> Value {
    monitor["shows"]["mirrors"] = json!(copied);
    monitor
}

#[test]
fn each_setting_is_asked_for_in_the_words_of_the_interface() {
    let wishes = [
        (Wish::Mode(mode(2560, 1440, 59951)), "mode 2560x1440@59.951"),
        (Wish::Mode(mode(1920, 1080, 60000)), "mode 1920x1080@60"),
        (
            Wish::Mode(mode(1920, 1080, 119_880)),
            "mode 1920x1080@119.88",
        ),
        (Wish::Percent(100), "scale 1"),
        (Wish::Percent(125), "scale 1.25"),
        (Wish::Percent(150), "scale 1.5"),
        (Wish::Turn(Turn::UpsideDown), "turned upside-down"),
        (Wish::Mirror(Some(5)), "mirror 5"),
        (Wish::Lit(false), "screen off"),
    ];
    for (wish, words) in wishes {
        assert_eq!(lines(&three(), 3, wish), [format!("monitor 3 {words}")]);
    }
    let copies = told(vec![big(), copying(side(), 3)]);
    assert_eq!(
        lines(&copies, 5, Wish::Mirror(None)),
        ["monitor 5 mirror none"]
    );
    let dark = told(vec![big(), off(side())]);
    assert_eq!(lines(&dark, 5, Wish::Lit(true)), ["monitor 5 screen on"]);
    assert_eq!(
        lines(&dark, 5, Wish::Mirror(Some(3))),
        ["monitor 5 screen on", "monitor 5 mirror 3"]
    );
}

#[test]
fn a_change_names_the_trial_that_was_seen() {
    let lines = lines(&three(), 5, Wish::Percent(125));
    let written = |saw| {
        let lines = lines.clone();
        Change { saw, lines }.written()
    };
    assert_eq!(written(None), "change none\nmonitor 5 scale 1.25\napply\n");
    assert_eq!(written(Some(7)), "change 7\nmonitor 5 scale 1.25\napply\n");
}

fn drafted(told: &Value, wishes: &[(u64, Wish)]) -> (Option<Draft>, State) {
    let told = read(told);
    let mut draft: Option<Draft> = None;
    let mut state = told.clone();
    for (id, wish) in wishes {
        let step = change(&state, *id, *wish).unwrap();
        draft = draft.unwrap_or_default().with(step, &told);
        state = draft
            .as_ref()
            .map_or_else(|| told.clone(), |draft| draft.over(&told));
    }
    (draft, state)
}

#[test]
fn wishes_gather_in_a_draft_that_says_each_setting_once() {
    let moves = Wish::Move(Way::Left);
    let wishes = [
        (3, Wish::Percent(100)),
        (5, moves),
        (3, Wish::Percent(150)),
        (1, Wish::Turn(Turn::Left)),
    ];
    let (draft, state) = drafted(&three(), &wishes);
    let lines = draft.unwrap().lines;
    assert_eq!(
        lines,
        [
            "monitor 3 scale 1.5",
            "monitor 1 turned left",
            "monitor 3 position x=1920 y=0",
            "monitor 5 position x=0 y=0",
            "monitor 1 position x=4480 y=0",
        ]
    );
    let shows = |id: u64| state.monitor(id).unwrap().shows.unwrap();
    assert_eq!((shows(3).percent, shows(3).x), (150, 1920));
    assert_eq!((shows(1).turn, shows(1).x), (Turn::Left, 4480));
    assert!(desk::is_sound(&desk(&state)));
}

#[test]
fn a_draft_that_changes_nothing_any_more_is_gone() {
    let ways = [
        [Wish::Move(Way::Right), Wish::Move(Way::Left)],
        [Wish::Percent(100), Wish::Percent(200)],
        [Wish::Lit(false), Wish::Lit(true)],
        [Wish::Mirror(Some(5)), Wish::Mirror(None)],
        [Wish::Turn(Turn::Left), Wish::Turn(Turn::Upright)],
    ];
    for [there, back] in ways {
        let told = three();
        assert!(drafted(&told, &[(3, there)]).0.is_some(), "{there:?}");
        let (draft, state) = drafted(&told, &[(3, there), (3, back)]);
        assert_eq!((draft, state), (None, read(&told)), "{there:?}");
    }
    let told = with_main(three(), 3, true);
    let (draft, state) = drafted(&told, &[(5, Wish::Main)]);
    assert_eq!(draft.unwrap().lines, ["monitor 5 main yes"]);
    assert_eq!(state.main.unwrap().id, 5);
    let wishes = [(5, Wish::Main), (1, Wish::Main), (3, Wish::Main)];
    assert_eq!(drafted(&told, &wishes).0, None);
}

#[test]
fn a_draft_forgets_what_the_later_wishes_undid() {
    let told = with_main(three(), 3, true);
    for leaves in [Wish::Lit(false), Wish::Mirror(Some(3))] {
        let (draft, state) = drafted(&told, &[(5, Wish::Main), (5, leaves)]);
        assert_eq!(draft.unwrap().lines.len(), 1, "{leaves:?}");
        assert_eq!(state.main.unwrap().id, 3);
    }
    let moves = [Way::Left, Way::Right].map(|way| (5, Wish::Move(way)));
    let (draft, _) = drafted(&told, &[(5, Wish::Main), moves[0], moves[1]]);
    assert_eq!(draft.unwrap().lines, ["monitor 5 main yes"]);
    let two = self::told(vec![big(), side()]);
    let wishes = [(5, Wish::Percent(125)), moves[0], moves[1]];
    let (draft, _) = drafted(&two, &wishes);
    assert_eq!(draft.unwrap().lines, ["monitor 5 scale 1.25"]);
    let clash = |mut monitor: Value, x: i64| {
        let place = format!("x={x} y=0");
        monitor["settings"] = json!([{"setting": "position", "value": place, "from": "kept"}]);
        monitor
    };
    let clash = self::told(vec![clash(big(), 1280), clash(side(), 0)]);
    let (draft, _) = drafted(&clash, &[(5, Wish::Percent(150))]);
    assert_eq!(draft.unwrap().lines.len(), 3);
    let mut dark = off(side());
    dark["settings"] = json!([{"setting": "turned", "value": "upright", "from": "file"}]);
    let dark = self::told(vec![big(), dark]);
    let wishes = [
        Wish::Lit(true),
        Wish::Turn(Turn::Left),
        Wish::Turn(Turn::Upright),
        Wish::Lit(false),
    ];
    assert_eq!(drafted(&dark, &wishes.map(|wish| (5, wish))).0, None);
}

#[test]
fn a_screen_that_would_copy_one_that_is_switched_on_can_be_told_not_to() {
    let waits = asking_to_copy(side(), &big());
    let told = told(vec![off(big()), waits]);
    let wishes = [(3, Wish::Lit(true)), (5, Wish::Mirror(None))];
    let (draft, state) = drafted(&told, &wishes);
    let lines = draft.unwrap().lines;
    assert_eq!(lines, ["monitor 3 screen on", "monitor 5 mirror none"]);
    assert_eq!(desk(&state).len(), 2);
}

#[test]
fn a_draft_shows_dark_screens_and_copies_as_bach_will() {
    let told = told(vec![big(), copying(side(), 3), off(lap())]);
    let wishes = [
        (5, Wish::Mirror(None)),
        (1, Wish::Lit(true)),
        (3, Wish::Mirror(Some(5))),
    ];
    let (draft, state) = drafted(&told, &wishes);
    assert_eq!(
        draft.unwrap().lines,
        [
            "monitor 5 mirror none",
            "monitor 1 screen on",
            "monitor 3 mirror 5"
        ]
    );
    let copies = |id: u64| state.monitor(id).unwrap().shows.unwrap().mirrors;
    assert_eq!((copies(3), copies(5), copies(1)), (Some(5), None, None));
    assert!(!state.monitor(1).unwrap().is_off());
    assert!(!may_go_dark(&state, 5) && may_go_dark(&state, 1));
    let stands = desk(&state);
    assert_eq!(stands.len(), 2);
    assert!(desk::is_sound(&stands), "{stands:?}");
}

#[test]
fn many_wishes_in_any_order_leave_a_desk_that_bach_takes() {
    let mut seed = 7_u64;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    for start in [three(), placed(three())] {
        for _ in 0..200 {
            let told = read(&start);
            let (mut draft, mut state) = (None::<Draft>, told.clone());
            for _ in 0..12 {
                let id = [1, 3, 5][next(3) as usize];
                let other = [1, 3, 5][next(3) as usize];
                let wish = match next(7) {
                    0 => Wish::Percent(PERCENTS[next(9) as usize]),
                    1 => Wish::Turn(Turn::ALL[next(4) as usize]),
                    2 => Wish::Mirror(None),
                    3 => Wish::Mirror(Some(other)),
                    4 => Wish::Lit(next(2) == 0),
                    5 => Wish::Move(Way::Left),
                    _ => Wish::Move(Way::Down),
                };
                let Some(step) = change(&state, id, wish) else {
                    continue;
                };
                let wanted = desk::in_the_corner(step.desk.clone());
                draft = draft.unwrap_or_default().with(step, &told);
                state = draft
                    .as_ref()
                    .map_or_else(|| told.clone(), |draft| draft.over(&told));
                let Some(draft) = &draft else {
                    assert_eq!(state, told);
                    continue;
                };
                let by_number = |mut stands: Vec<Stand>| {
                    stands.sort_by_key(|one| one.id);
                    stands
                };
                let stands = by_number(desk(&state));
                assert_eq!(stands, by_number(wanted), "{wish:?} {draft:?}");
                assert!(desk::is_sound(&stands), "{wish:?} {draft:?}");
                let lines = draft.lines.iter();
                let mut names: Vec<_> = lines
                    .map(|line| parts(line).map(|(id, kind, _)| (id, kind)))
                    .collect();
                let all = names.len();
                names.sort_unstable();
                names.dedup();
                assert_eq!(names.len(), all);
            }
        }
    }
}

#[test]
fn what_is_so_already_or_cannot_be_is_not_asked_for() {
    let three = three();
    nothing(&three, 3, Wish::Mode(mode(3840, 2160, 59997)));
    nothing(&three, 3, Wish::Mode(mode(800, 600, 60000)));
    nothing(&three, 3, Wish::Percent(200));
    nothing(&three, 3, Wish::Percent(133));
    nothing(&three, 3, Wish::Turn(Turn::Upright));
    nothing(&three, 3, Wish::Mirror(None));
    nothing(&three, 3, Wish::Mirror(Some(3)));
    nothing(&three, 3, Wish::Mirror(Some(99)));
    nothing(&three, 3, Wish::Lit(true));
    nothing(&three, 3, Wish::Move(Way::Left));
    nothing(&three, 99, Wish::Lit(false));
    let still = Wish::Drop {
        x: 10,
        y: 10,
        snap: 40,
    };
    nothing(&three, 3, still);
}

#[test]
fn the_last_screen_and_one_that_is_copied_stay_on() {
    nothing(&told(vec![big()]), 3, Wish::Lit(false));
    nothing(&told(vec![big(), off(side())]), 3, Wish::Lit(false));
    let copied = told(vec![big(), copying(side(), 3), lap()]);
    nothing(&copied, 3, Wish::Lit(false));
    nothing(&copied, 3, Wish::Mirror(Some(1)));
    nothing(&copied, 1, Wish::Mirror(Some(5)));
    assert_eq!(
        lines(&copied, 5, Wish::Lit(false)),
        ["monitor 5 screen off"]
    );
}

#[test]
fn a_new_size_moves_the_others_only_when_places_were_asked_for() {
    assert_eq!(
        lines(&three(), 3, Wish::Percent(100)),
        ["monitor 3 scale 1"]
    );
    assert_eq!(
        lines(&placed(three()), 3, Wish::Percent(100)),
        [
            "monitor 3 scale 1",
            "monitor 3 position x=0 y=0",
            "monitor 5 position x=3840 y=0",
            "monitor 1 position x=5760 y=0",
        ]
    );
    assert_eq!(
        lines(&placed(three()), 5, Wish::Lit(false)),
        [
            "monitor 5 screen off",
            "monitor 3 position x=0 y=0",
            "monitor 1 position x=1920 y=0",
            "monitor 5 position x=1920 y=0",
        ]
    );
}

#[test]
fn moving_a_screen_gives_every_screen_its_place() {
    assert_eq!(
        lines(&three(), 5, Wish::Move(Way::Left)),
        [
            "monitor 3 position x=1920 y=0",
            "monitor 5 position x=0 y=0",
            "monitor 1 position x=3840 y=0",
        ]
    );
    let above = Wish::Drop {
        x: 10,
        y: -900,
        snap: 40,
    };
    assert_eq!(
        lines(&three(), 1, above),
        [
            "monitor 3 position x=0 y=800",
            "monitor 5 position x=1920 y=800",
            "monitor 1 position x=0 y=0",
        ]
    );
}

#[test]
fn a_dark_screen_can_be_given_a_mode_that_fits() {
    let mut dark = big();
    dark["shows"] = Value::Null;
    dark["standing"] = json!("no room");
    let told = placed(told(vec![dark, side()]));
    assert_eq!(
        lines(&told, 3, Wish::Mode(mode(1920, 1080, 60000))),
        ["monitor 3 mode 1920x1080@60"]
    );
}

#[test]
fn sizes_begin_with_the_best_and_go_down() {
    let state = read(&three());
    let modes = &state.monitor(3).unwrap().modes;
    assert_eq!(sizes(modes), [(3840, 2160), (2560, 1440), (1920, 1080)]);
    let all: Vec<u32> = rates(modes, (1920, 1080)).iter().map(|m| m.mhz).collect();
    assert_eq!(all, [119_880, 60000]);
    assert_eq!(best_of(modes, (3840, 2160)).unwrap().mhz, 59997);
    assert_eq!(best_of(modes, (1920, 1080)).unwrap().mhz, 119_880);
    assert_eq!(best_of(modes, (1, 1)), None);
    assert!(sizes(&[]).is_empty());
}

fn carried_out(told: &Value, change: &Step) -> Value {
    let mut told = told.clone();
    for monitor in told["state"]["monitors"].as_array_mut().unwrap() {
        let of = format!("monitor {} ", monitor["id"]);
        for line in &change.lines {
            let Some((kind, value)) = line.strip_prefix(&of).and_then(|line| line.split_once(' '))
            else {
                continue;
            };
            let settings = monitor["settings"].as_array_mut().unwrap();
            settings.retain(|setting| setting["setting"] != kind);
            settings.push(json!({"setting": kind, "value": value, "from": "kept"}));
            if (kind, value) == ("screen", "off") {
                monitor["was"] = monitor["shows"].take();
                monitor["standing"] = json!("switched off");
            }
            if (kind, value) == ("screen", "on") {
                monitor["shows"] = monitor["was"].take();
                monitor["standing"] = json!("lit");
            }
        }
    }
    let state = read(&told);
    let asked: Vec<(u64, (i64, i64))> = desk(&state)
        .iter()
        .map(|one| {
            let asked = asked_place(state.monitor(one.id).unwrap());
            (one.id, asked.unwrap())
        })
        .collect();
    let left = asked.iter().map(|(_, (x, _))| *x).min().unwrap();
    let top = asked.iter().map(|(_, (_, y))| *y).min().unwrap();
    for monitor in told["state"]["monitors"].as_array_mut().unwrap() {
        if let Some((_, (x, y))) = asked.iter().find(|(id, _)| monitor["id"] == *id) {
            monitor["shows"]["x"] = json!(x - left);
            monitor["shows"]["y"] = json!(y - top);
        }
    }
    assert!(desk::is_sound(&desk(&read(&told))), "{change:?}");
    told
}

fn spots(told: &Value) -> Vec<(u64, i64, i64)> {
    let state = read(told);
    desk(&state)
        .iter()
        .map(|one| (one.id, one.x, one.y))
        .collect()
}

fn after(told: &Value, id: u64, wish: Wish) -> Value {
    carried_out(told, &change(&read(told), id, wish).unwrap())
}

#[test]
fn a_screen_that_was_off_comes_back_where_it_was() {
    let mut row = three();
    for monitor in row["state"]["monitors"].as_array_mut().unwrap() {
        let shows = &monitor["shows"];
        let place = format!("x={} y={}", shows["x"], shows["y"]);
        let percent = shows["scale_percent"].as_u64().unwrap();
        let scale = scale_written(u32::try_from(percent).unwrap());
        monitor["settings"] = json!([
            {"setting": "position", "value": place, "from": "kept"},
            {"setting": "scale", "value": scale, "from": "kept"},
        ]);
    }
    let above = Wish::Drop {
        x: 10,
        y: -900,
        snap: 40,
    };
    let stacked = after(&row, 1, above);
    for (desk, joins) in [(row, None), (stacked, Some(3))] {
        for id in [1, 3, 5] {
            let mut dark = after(&desk, id, Wish::Lit(false));
            assert_eq!(spots(&dark).len(), 2);
            let back = spots(&after(&dark, id, Wish::Lit(true)));
            assert_eq!(back.len(), 3);
            assert!(back == spots(&desk) || joins == Some(id), "{id} {back:?}");
            if joins == Some(id) {
                continue;
            }
            for monitor in dark["state"]["monitors"].as_array_mut().unwrap() {
                let settings = monitor["settings"].as_array_mut().unwrap();
                settings.retain(|setting| setting["setting"] != "scale");
            }
            let back = after(&dark, id, Wish::Lit(true));
            assert_eq!(spots(&back).len(), 3);
        }
    }
}

#[test]
fn places_that_clash_from_before_are_told_apart_when_a_screen_comes_back() {
    let place = |mut monitor: Value, x: i64| {
        let place = format!("x={x} y=0");
        monitor["settings"] = json!([
            {"setting": "position", "value": place, "from": "kept"},
            {"setting": "scale", "value": "2", "from": "file"},
        ]);
        monitor
    };
    let (mut side, mut lap) = (place(side(), 0), place(lap(), 1920));
    side["shows"]["x"] = json!(0);
    lap["shows"]["x"] = json!(1920);
    let told = told(vec![off(place(big(), 0)), side, lap]);
    assert_eq!(
        lines(&told, 3, Wish::Lit(true)),
        [
            "monitor 3 screen on",
            "monitor 5 position x=1920 y=0",
            "monitor 1 position x=3840 y=0",
            "monitor 3 position x=0 y=0",
        ]
    );
}

#[test]
fn a_copy_that_shows_its_own_picture_again_gets_a_spot() {
    let told = placed(told(vec![big(), copying(side(), 3)]));
    assert_eq!(
        lines(&told, 5, Wish::Mirror(None)),
        [
            "monitor 5 mirror none",
            "monitor 3 position x=0 y=0",
            "monitor 5 position x=1920 y=0",
        ]
    );
}

fn asking_to_copy(mut monitor: Value, copied: &Value) -> Value {
    let copied = copied["name"].clone();
    monitor["settings"] = json!([{"setting": "mirror", "value": copied, "from": "kept"}]);
    monitor
}

#[test]
fn a_dark_copy_that_is_switched_on_leaves_the_others_where_they_are() {
    let copy = off(asking_to_copy(side(), &big()));
    let there = placed(told(vec![big(), copy.clone(), lap()]));
    assert_eq!(lines(&there, 5, Wish::Lit(true)), ["monitor 5 screen on"]);
    let gone = placed(told(vec![lap(), copy, off(big())]));
    assert_eq!(lines(&gone, 5, Wish::Lit(true)).len(), 3);
}

#[test]
fn a_screen_that_another_waits_to_copy_takes_that_one_off_the_desk() {
    let copy = asking_to_copy(side(), &big());
    let mut there = placed(told(vec![lap(), copy, off(big())]));
    there["state"]["monitors"][2]["settings"] = json!([
        {"setting": "scale", "value": "2", "from": "file"},
        {"setting": "position", "value": "x=0 y=0", "from": "kept"},
    ]);
    there["state"]["monitors"][0]["shows"]["x"] = json!(1920);
    there["state"]["monitors"][1]["shows"]["x"] = json!(0);
    there["state"]["monitors"][1]["shows"]["y"] = json!(0);
    there["state"]["monitors"][0]["shows"]["y"] = json!(0);
    let lines = lines(&there, 3, Wish::Lit(true));
    assert_eq!(lines.len(), 4, "{lines:?}");
    let place = |id: u64| {
        let of = format!("monitor {id} position x=");
        let line = lines.iter().find_map(|line| line.strip_prefix(&of));
        line.unwrap()
            .split_once(' ')
            .unwrap()
            .0
            .parse::<i64>()
            .unwrap()
    };
    assert_eq!((place(1) - place(3)).abs(), 1920, "{lines:?}");
}

#[test]
fn a_screen_that_asks_to_copy_one_that_is_not_there_is_copied_by_nobody() {
    let waiting = asking_to_copy(side(), &big());
    let back = off(asking_to_copy(big(), &json!({"name": "somewhere else"})));
    let mut there = told(vec![waiting, back]);
    there["state"]["monitors"][0]["settings"]
        .as_array_mut()
        .unwrap()
        .push(json!({"setting": "position", "value": "x=0 y=0", "from": "kept"}));
    there["state"]["monitors"][0]["shows"]["x"] = json!(0);
    there["state"]["monitors"][0]["shows"]["y"] = json!(0);
    assert_eq!(
        lines(&there, 3, Wish::Lit(true)),
        [
            "monitor 3 screen on",
            "monitor 5 position x=0 y=0",
            "monitor 3 position x=1920 y=0",
        ]
    );
}

#[test]
fn a_screen_on_the_desk_can_be_made_the_main_one_until_it_is_chosen() {
    let three = three();
    let main = ["monitor 5 main yes"];
    nothing(&three, 5, Wish::Main);
    assert_eq!(
        lines(&with_main(three.clone(), 3, true), 5, Wish::Main),
        main
    );
    assert_eq!(
        lines(&with_main(three.clone(), 5, false), 5, Wish::Main),
        main
    );
    nothing(&with_main(three, 5, true), 5, Wish::Main);
    let dark = with_main(told(vec![big(), off(side())]), 3, true);
    nothing(&dark, 5, Wish::Main);
    let copies = with_main(told(vec![big(), copying(side(), 3)]), 3, true);
    nothing(&copies, 5, Wish::Main);
}

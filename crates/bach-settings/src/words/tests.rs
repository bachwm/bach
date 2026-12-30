use serde_json::{Value, json};

use super::*;
use crate::told::tests::{big, lap, part_of, read, side, told, with_profiles, with_tablets};

fn english() -> Speech {
    Speech::named(|_| None)
}

fn russian() -> Speech {
    Speech::named(|_| Some("ru_RU.UTF-8".into()))
}

fn titles(told: &Value) -> Vec<String> {
    let state = read(told);
    let monitors = state.monitors.iter();
    monitors
        .map(|monitor| title(&english(), &state, monitor))
        .collect()
}

fn named(name: &str) -> Value {
    let mut monitor = big();
    monitor["name"] = json!(name);
    monitor
}

#[test]
fn a_monitor_is_called_by_what_a_person_knows_it_by() {
    let names = [
        ("DEL-S3221QS-ABC1", "Dell S3221QS"),
        ("GSM-LG-ULTRAGEAR-0042", "LG ULTRAGEAR"),
        ("GSM-LG-ULTRAGEAR", "LG ULTRAGEAR"),
        ("SAM-Odyssey-G9", "Samsung Odyssey G9"),
        ("BNQ-0A1B", "BenQ 0A1B"),
        ("QQQ-X1-2345", "QQQ-X1-2345"),
        ("port:HDMI-A-1", "port:HDMI-A-1"),
        ("DEL-Ünï-é", "Dell Ünï é"),
    ];
    for (name, wanted) in names {
        assert_eq!(titles(&told(vec![named(name)])), [wanted]);
    }
    assert_eq!(titles(&told(vec![lap()])), ["Built-in screen"]);
    let mut given = big();
    given["given"] = json!("desk");
    assert_eq!(titles(&told(vec![given])), ["desk"]);
}

#[test]
fn two_of_a_kind_are_told_apart() {
    let mut twin = big();
    twin["name"] = json!("DEL-S3221QS-QQ77");
    twin["port"] = json!("DP-7");
    assert_eq!(
        titles(&told(vec![big(), side(), twin])),
        ["Dell S3221QS (DP-1)", "Dell P2414H", "Dell S3221QS (DP-7)"]
    );
}

#[test]
fn the_details_say_what_the_title_leaves_out() {
    let state = read(&told(vec![big(), named("port:DP-1")]));
    assert_eq!(
        details(&english(), &state, &state.monitors[0]),
        "DEL-S3221QS-ABC1 · DP-1"
    );
    assert_eq!(details(&english(), &state, &state.monitors[1]), "DP-1");
}

#[test]
fn rates_that_look_alike_are_written_in_full() {
    let mode = |mhz| Mode {
        width: 1,
        height: 1,
        mhz,
    };
    let all = [mode(60000), mode(59940), mode(143_998)];
    let written: Vec<String> = all.iter().map(|one| rate(*one, &all, &english())).collect();
    assert_eq!(written, ["60.00 Hz", "59.94 Hz", "144 Hz"]);
    let close = [mode(59940), mode(59949), mode(60000)];
    let written: Vec<String> = close
        .iter()
        .map(|one| rate(*one, &close, &russian()))
        .collect();
    assert_eq!(written, ["59,940 Гц", "59,949 Гц", "60,00 Гц"]);
}

#[test]
fn everything_on_trial_is_named_also_what_this_program_does_not_know() {
    let setting = |kind: &str, value: &str, from: &str| json!({"setting": kind, "value": value, "from": from});
    let (mut one, mut other) = (big(), side());
    one["settings"] = json!([
        setting("mode", "1920x1080@59.94", "trial"),
        setting("scale", "1.25", "trial"),
        setting("turned", "left", "file"),
        setting("position", "x=0 y=0", "trial"),
        setting("glow", "very", "trial"),
    ]);
    other["settings"] = json!([
        setting("scale", "1.5", "trial"),
        setting("turned", "upside-down", "trial"),
        setting("flipped", "yes", "trial"),
        setting("screen", "on", "trial"),
        setting("mirror", "DEL-S3221QS-ABC1", "trial"),
    ]);
    other["plugged"] = json!(false);
    let state = read(&told(vec![one, other, lap()]));
    assert_eq!(
        on_trial(&state, &russian()),
        [
            "Dell S3221QS: 1920 × 1080, 59,94 Гц, 125%, положение 0, 0, glow very",
            "Dell P2414H: 150%, вверх дном, отражён, включён, дублирует Dell S3221QS",
        ]
    );
    assert_eq!(
        on_trial(&state, &english()),
        [
            "Dell S3221QS: 1920 × 1080 at 59.94 Hz, 125%, position 0, 0, glow very",
            "Dell P2414H: 150%, upside down, flipped, on, shows Dell S3221QS",
        ]
    );
}

#[test]
fn a_screen_that_is_not_on_the_desk_says_why() {
    let mut copies = side();
    copies["shows"]["mirrors"] = json!(3);
    let mut dark = lap();
    dark["shows"] = Value::Null;
    dark["standing"] = json!("switched off");
    let state = read(&told(vec![big(), copies, dark]));
    assert_eq!(
        aside(&english(), &state, &state.monitors[1]),
        "Dell P2414H shows Dell S3221QS"
    );
    assert_eq!(
        aside(&english(), &state, &state.monitors[2]),
        "Built-in screen is off"
    );
    let mut closed = lap();
    closed["shows"] = Value::Null;
    closed["standing"] = json!("lid closed");
    let state = read(&told(vec![big(), closed]));
    assert_eq!(
        aside(&english(), &state, &state.monitors[1]),
        "Built-in screen is dark, the lid is closed"
    );
}

#[test]
fn trouble_with_the_settings_file_is_said() {
    let mut told = told(vec![big()]);
    assert_eq!(trouble(&english(), &read(&told)), None);
    told["state"]["settings"]["trouble"] = json!("mistakes");
    told["state"]["settings"]["mistakes"] = json!(2);
    assert!(
        trouble(&english(), &read(&told))
            .unwrap()
            .contains("2 mistakes")
    );
    told["state"]["settings"]["trouble"] = json!("something new");
    assert!(trouble(&english(), &read(&told)).is_some());
}

#[test]
fn the_question_says_what_keep_would_change() {
    let ask = |in_use: Option<&str>, switches: Value, tried: Value| {
        let mut one = big();
        one["settings"] = tried;
        let mut told = with_profiles(told(vec![side(), one]), in_use);
        told["state"]["trial"] = json!({
            "number": 1, "left_ms": 9, "clock": 1, "stands": false, "switches": switches
        });
        let state = read(&told);
        (question(&english(), &state), at_stake(&state, &english()))
    };
    let scale = json!([{"setting": "scale", "value": "1.25", "from": "trial"}]);
    let tried = "Dell S3221QS: 125%";
    let now = "Now on: Dell S3221QS, Dell P2414H.";
    let from = json!({"from": null});
    assert_eq!(
        ask(None, Value::Null, scale.clone()),
        ("Keep these settings?".to_owned(), vec![tried.to_owned()])
    );
    assert_eq!(
        ask(Some("Desk"), Value::Null, scale.clone()),
        ("Keep this in Desk?".to_owned(), vec![tried.to_owned()])
    );
    let (title, lines) = ask(Some("Presentation"), Value::Null, scale.clone());
    assert_eq!((title.as_str(), lines.len()), ("Keep these settings?", 2));
    assert!(lines[1].starts_with("Presentation is in your settings file"));
    assert_eq!(
        ask(Some("Desk"), from.clone(), json!([])),
        ("Use Desk?".to_owned(), vec![now.to_owned()])
    );
    assert_eq!(ask(None, from.clone(), json!([])).0, "Use Automatic?");
    let (_, lines) = ask(Some("Desk"), from, scale);
    assert_eq!(lines, [now, "Keep also puts this into Desk:", tried]);
}

#[test]
fn a_profile_says_which_screens_it_is_for() {
    let state = read(&with_profiles(told(vec![big(), side()]), None));
    let said = |at: usize| {
        needs(
            &english(),
            &state,
            &state.profiles.as_ref().unwrap().all[at],
        )
    };
    assert_eq!(said(0), "Dell S3221QS, Dell P2414H");
    assert_eq!(said(1), "Waits for CMN-1417 alone");
}

#[test]
fn deleting_says_who_arranges_the_screens_afterwards() {
    let state = read(&with_profiles(told(vec![big(), side()]), Some("Desk")));
    let after = |state: &State| explained(&english(), state, &About::Delete("Desk".to_owned()));
    assert!(after(&state).contains("another profile"));
    let mut alone = state;
    alone.profiles.as_mut().unwrap().all.remove(0);
    assert!(after(&alone).contains("by itself"));
}

#[test]
fn what_bach_refuses_is_said_in_the_language_of_the_session() {
    let taken = Refused::new("taken", "there is a screen profile \"ä\" already");
    assert_eq!(
        english().refused(&taken),
        "There is a profile of that name already."
    );
    assert_eq!(
        russian().refused(&taken),
        "Профиль с таким именем уже есть."
    );
    for code in REFUSALS {
        let said = russian().refused(&Refused::new(code, "why"));
        assert!(
            !said.contains("why") && !said.starts_with("refused"),
            "{said}"
        );
    }
    let new = Refused::new("something new", "it is { odd }");
    assert_eq!(russian().refused(&new), "Bach отказался: it is { odd }");
}

#[test]
fn a_profile_is_told_from_automatic_in_russian_too() {
    let mut told = with_profiles(told(vec![big(), side()]), None);
    assert_eq!(automatic(&russian(), &read(&told)), "Автоматически");
    told["state"]["profiles"]["all"][2]["name"] = json!("АВТОМАТИЧЕСКИ");
    let known = automatic(&russian(), &read(&told));
    assert_eq!(known, "Автоматически (без профиля)");
}

#[test]
fn a_profile_named_automatic_is_told_from_none() {
    let ask = |in_use: Option<&str>| {
        let mut told = with_profiles(told(vec![big(), side()]), in_use);
        told["state"]["profiles"]["all"][2]["name"] = json!("Automatic");
        told["state"]["trial"] = json!({
            "number": 1, "left_ms": 9, "clock": 1, "stands": false, "switches": {"from": null}
        });
        question(&english(), &read(&told))
    };
    assert_eq!(ask(Some("Automatic")), "Use Automatic?");
    assert_eq!(ask(None), "Use Automatic (no profile)?");
}

#[test]
fn hebrew_keeps_the_order_of_a_list_and_knows_its_own_automatic() {
    let hebrew = Speech::named(|_| Some("he_IL.UTF-8".into()));
    let mut told = with_profiles(told(vec![big(), side()]), None);
    let state = read(&told);
    let profile = state
        .profiles
        .as_ref()
        .unwrap()
        .all
        .iter()
        .find(|one| one.fits);
    let needs = needs(&hebrew, &state, profile.unwrap());
    assert!(needs.starts_with('\u{200f}'), "{needs:?}");
    assert_eq!(automatic(&hebrew, &state), "\u{200f}אוטומטי");
    told["state"]["profiles"]["all"][2]["name"] = json!("אוטומטי");
    let known = automatic(&hebrew, &read(&told));
    assert_eq!(known, "\u{200f}אוטומטי (ללא פרופיל)");
}

#[test]
fn the_question_about_the_main_screen_says_what_it_does() {
    let main = json!({"setting": "main", "value": "yes", "from": "trial"});
    let scale = json!({"setting": "scale", "value": "1.25", "from": "trial"});
    let ask = |in_use: Option<&str>, switches: Value, tried: Value| {
        let mut one = big();
        one["settings"] = tried;
        let mut told = with_profiles(told(vec![one, side()]), in_use);
        told["state"]["trial"] = json!({
            "number": 1, "left_ms": 9, "clock": 1, "stands": false, "switches": switches
        });
        let state = read(&told);
        (question(&english(), &state), at_stake(&state, &english()))
    };
    let does = "When you unplug a screen, its workspaces move to the main one.";
    let title = "Use Dell S3221QS as the main screen?";
    assert_eq!(
        ask(None, Value::Null, json!([main])),
        (title.to_owned(), vec![does.to_owned()])
    );
    let (said, lines) = ask(Some("Desk"), Value::Null, json!([main]));
    assert_eq!(said, title);
    assert_eq!(lines, [does, "Keep saves this in the profile Desk."]);
    let (said, lines) = ask(None, Value::Null, json!([scale, main]));
    assert_eq!(said, "Keep these settings?");
    assert_eq!(lines, ["Dell S3221QS: 125%, the main screen"]);

    let (said, lines) = ask(Some("Presentation"), Value::Null, json!([main]));
    assert_eq!((said.as_str(), lines.len()), (title, 2));
    assert_eq!(lines[0], does);
    assert!(lines[1].starts_with("Presentation is in your settings file"));

    let (said, lines) = ask(Some("Desk"), json!({"from": null}), json!([main]));
    assert_eq!(said, "Use Desk?");
    let named = "Dell S3221QS: the main screen".to_owned();
    assert!(lines.contains(&named), "{lines:?}");

    let other = json!({"setting": "main", "value": "auto", "from": "trial"});
    let (said, lines) = ask(None, Value::Null, json!([other]));
    assert_eq!(said, "Keep these settings?");
    assert_eq!(lines, ["Dell S3221QS: main auto"]);
}

#[test]
fn the_drawing_area_is_named_by_its_monitor_and_says_what_counts_while_that_is_away() {
    let mut off = side();
    off["shows"] = Value::Null;
    let two = told(vec![big(), off]);
    let whole = json!({"monitor": 3, "name": "DEL-S3221QS-ABC1", "part": null});
    for (area, wanted) in [
        (Value::Null, "Active monitor"),
        (whole, "Dell S3221QS"),
        (part_of(Some(3), "DEL-S3221QS-ABC1"), "Part of Dell S3221QS"),
        (
            part_of(Some(5), "DEL-P2414H-42XY"),
            "Active monitor, until Dell P2414H is back",
        ),
        (
            part_of(None, "GSM-LG-ULTRAGEAR-0042"),
            "Active monitor, until LG ULTRAGEAR is back",
        ),
    ] {
        let state = read(&with_tablets(two.clone(), &[], area));
        assert_eq!(drawing_area(&english(), &state), wanted);
    }
    assert_eq!(drawing_area(&english(), &read(&two)), "Active monitor");
}

#[test]
fn a_tablet_is_measured_in_centimetres_as_each_language_writes_them() {
    let size = (177_849, 101_950);
    assert_eq!(centimetres(&english(), size), "17.8 by 10.2 cm");
    assert_eq!(centimetres(&russian(), size), "17,8 на 10,2 см");
}

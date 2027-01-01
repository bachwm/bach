use serde_json::{Value, json};

use super::*;

const PAGE: &str = include_str!("../../../../docs/interfaces.md");

pub fn big() -> Value {
    json!({
        "id": 3, "place": 1, "name": "DEL-S3221QS-ABC1", "given": null, "port": "DP-1",
        "plugged": true, "standing": "lit", "why": null,
        "shows": {
            "mode": {"width": 3840, "height": 2160, "mhz": 59997}, "scale_percent": 200,
            "turned": "upright", "flipped": false, "x": 0, "y": 0, "mirrors": null
        },
        "modes": [
            {"width": 3840, "height": 2160, "mhz": 59997},
            {"width": 1920, "height": 1080, "mhz": 60000},
            {"width": 1920, "height": 1080, "mhz": 119_880},
            {"width": 2560, "height": 1440, "mhz": 59951},
            {"width": 3840, "height": 2160, "mhz": 30000}
        ],
        "more_modes": 0, "settings": []
    })
}

pub fn side() -> Value {
    json!({
        "id": 5, "place": 2, "name": "DEL-P2414H-42XY", "given": null, "port": "DP-2",
        "plugged": true, "standing": "lit", "why": null,
        "shows": {
            "mode": {"width": 1920, "height": 1080, "mhz": 60000}, "scale_percent": 100,
            "turned": "upright", "flipped": false, "x": 1920, "y": 0, "mirrors": null
        },
        "modes": [
            {"width": 1920, "height": 1080, "mhz": 60000},
            {"width": 1280, "height": 720, "mhz": 60000}
        ],
        "more_modes": 0, "settings": []
    })
}

pub fn lap() -> Value {
    json!({
        "id": 1, "place": 3, "name": "CMN-1417", "given": null, "port": "eDP-1",
        "plugged": true, "standing": "lit", "why": null,
        "shows": {
            "mode": {"width": 1920, "height": 1200, "mhz": 60000}, "scale_percent": 150,
            "turned": "upright", "flipped": false, "x": 3840, "y": 0, "mirrors": null
        },
        "modes": [{"width": 1920, "height": 1200, "mhz": 60000}],
        "more_modes": 0, "settings": []
    })
}

pub fn told(monitors: Vec<Value>) -> Value {
    json!({"state": {
        "monitors": monitors, "more_monitors": 0, "trial": null, "screens": "on",
        "settings": {"source": "file", "safe_mode": false, "trouble": null, "mistakes": 0},
        "session": {"locked": false}, "captured": [], "captured_windows": 0,
        "window_manager": "in control"
    }})
}

pub fn with_main(mut told: Value, id: u64, chosen: bool) -> Value {
    told["state"]["main"] = json!({"id": id, "chosen": chosen});
    told
}

pub fn read(told: &Value) -> State {
    State::read(&told.to_string()).unwrap()
}

#[test]
fn the_state_that_the_interface_page_shows_is_read() {
    let from = PAGE.find("{\"state\":{").unwrap();
    let shown = &PAGE[from..];
    let state = State::read(&shown[..shown.find("```").unwrap()]).unwrap();
    let monitor = state.monitor(3).unwrap();
    assert_eq!(monitor.given.as_deref(), Some("big"));
    assert_eq!(monitor.shows.unwrap().size(), (2560, 1440));
    assert_eq!(monitor.setting("scale").unwrap().from, From::Trial);
    assert_eq!(state.trial.unwrap().number, 7);
}

#[test]
fn what_bach_cannot_say_and_what_a_later_bach_adds_does_no_harm() {
    let mut told = told(vec![big(), side()]);
    let monitor = &mut told["state"]["monitors"][0];
    monitor["shows"] = Value::Null;
    monitor["standing"] = json!("on the moon");
    monitor["glows"] = json!([1, 2]);
    monitor["settings"] = json!([{"setting": "glow", "value": "very", "from": "elsewhere"}]);
    told["state"]["trial"] = json!({"number": 1, "left_ms": 5, "clock": 2, "stands": true, "x": 1});
    let state = read(&told);
    assert_eq!(state.monitor(3).unwrap().shows, None);
    assert_eq!(
        state.monitor(3).unwrap().setting("glow").unwrap().from,
        From::Unknown
    );
    assert!(state.trial.unwrap().stands);
}

#[test]
fn what_is_no_state_is_not_read() {
    for line in [
        "",
        "status",
        "{}",
        r#"{"refused":{"code":"busy","text":"x"}}"#,
    ] {
        assert_eq!(State::read(line), None);
    }
    let mut told = told(vec![big()]);
    told["state"]["monitors"][0]["shows"]["mode"]["width"] = json!(-1);
    assert_eq!(State::read(&told.to_string()), None);
}

#[test]
fn a_state_that_lacks_a_promised_name_is_not_read_and_null_is_no_lack() {
    let whole = told(vec![big()]);
    let monitor = "/state/monitors/0";
    let lacks = [
        (
            "/state",
            vec!["monitors", "more_monitors", "trial", "settings", "session"],
        ),
        ("/state/settings", vec!["trouble", "mistakes"]),
        ("/state/session", vec!["locked"]),
        (
            monitor,
            vec![
                "id", "place", "name", "given", "port", "plugged", "standing", "why", "shows",
                "modes", "settings",
            ],
        ),
        (
            "/state/monitors/0/shows",
            vec!["mode", "scale_percent", "turned", "x", "y", "mirrors"],
        ),
    ];
    for (at, names) in lacks {
        for name in names {
            let mut told = whole.clone();
            let there = told.pointer_mut(at).unwrap().as_object_mut().unwrap();
            assert!(there.remove(name).is_some(), "{at} {name}");
            assert_eq!(State::read(&told.to_string()), None, "{at} {name}");
        }
    }
    let mut told = whole;
    for name in ["id", "given", "port", "why", "shows"] {
        told["state"]["monitors"][0][name] = Value::Null;
    }
    assert!(State::read(&told.to_string()).is_some());
    told["state"]["monitors"][0]["plugged"] = json!("yes");
    assert_eq!(State::read(&told.to_string()), None);
}

#[test]
fn only_what_is_plugged_in_and_has_a_number_can_be_chosen() {
    let mut told = told(vec![big(), side(), lap()]);
    told["state"]["monitors"][0]["plugged"] = json!(false);
    told["state"]["monitors"][2]["id"] = Value::Null;
    let state = read(&told);
    let ids: Vec<u64> = state.plugged().map(|(id, _)| id).collect();
    assert_eq!(ids, [5]);
    assert_eq!(state.monitor(3), None);
}

#[test]
fn the_size_on_the_desk_follows_the_scale_and_the_turn() {
    let mode = |width, height| Mode {
        width,
        height,
        mhz: 60000,
    };
    let sizes = [
        (mode(3840, 2160), 150, Turn::Upright, (2560, 1440)),
        (mode(3840, 2160), 175, Turn::Upright, (2194, 1234)),
        (mode(1366, 768), 125, Turn::Right, (614, 1093)),
        (mode(1920, 1080), 100, Turn::Left, (1080, 1920)),
        (mode(1920, 1080), 200, Turn::UpsideDown, (960, 540)),
        (mode(1, 1), 300, Turn::Upright, (1, 1)),
    ];
    for (mode, percent, turn, size) in sizes {
        assert_eq!(on_the_desk(mode, percent, turn), size);
    }
}

pub fn with_profiles(mut told: Value, in_use: Option<&str>) -> Value {
    let one = |name: &str, from: &str, fits: bool, monitors: &[&str]| json!({"name": name, "from": from, "fits": fits, "monitors": monitors});
    let both = ["DEL-S3221QS-ABC1", "DEL-P2414H-42XY"];
    told["state"]["profiles"] = json!({"in_use": in_use, "automatic": in_use.is_none(), "all": [
        one("Presentation", "file", true, &both),
        one("On the go", "saved", false, &["CMN-1417"]),
        one("Desk", "saved", true, &both),
    ]});
    told
}

#[test]
fn the_profiles_are_read_and_an_older_bach_need_not_tell_them() {
    let from = PAGE.find("{\"state\":{").unwrap();
    let shown = &PAGE[from..];
    let state = State::read(&shown[..shown.find("```").unwrap()]).unwrap();
    assert_eq!(state.profiles.unwrap().in_use.as_deref(), Some("Desk"));
    assert_eq!(read(&told(vec![big()])).profiles, None);
    let whole = with_profiles(told(vec![big()]), Some("Desk"));
    let profiles = read(&whole).profiles.unwrap();
    assert!(profiles.used().is_some_and(|used| used.saved && used.fits));
    for at in ["in_use", "all"] {
        let mut told = whole.clone();
        let there = told["state"]["profiles"].as_object_mut().unwrap();
        there.remove(at);
        assert_eq!(State::read(&told.to_string()), None, "{at}");
    }
}

#[test]
fn a_trial_says_whether_it_switches_the_profile() {
    for (switches, wanted) in [
        (None, false),
        (Some(Value::Null), false),
        (Some(json!({"from": null})), true),
        (Some(json!({"from": "Desk"})), true),
    ] {
        let mut told = told(vec![big()]);
        told["state"]["trial"] = json!({"number": 1, "left_ms": 5, "clock": 2, "stands": true});
        if let Some(switches) = switches {
            told["state"]["trial"]["switches"] = switches;
        }
        assert_eq!(read(&told).trial.unwrap().switches, wanted);
    }
}

#[test]
fn the_main_screen_is_read_and_an_older_bach_need_not_tell_it() {
    let two = told(vec![big(), side()]);
    assert_eq!(read(&two).main, None);
    let main = Main {
        id: 5,
        chosen: false,
    };
    let mut told = with_main(two, 5, false);
    assert_eq!(read(&told).main, Some(main));
    told["state"]["main"] = Value::Null;
    assert_eq!(read(&told).main, None);
    told["state"]["main"] = json!({"id": 5});
    assert_eq!(State::read(&told.to_string()), None);
}

pub fn with_tablets(mut told: Value, all: &[Value], area: Value) -> Value {
    told["state"]["tablets"] = json!({"all": all, "area": area, "kept": true});
    told
}

pub fn intuos() -> Value {
    json!({"name": "Wacom Intuos S Pen", "width_um": 152_000, "height_um": 95_000})
}

pub fn part_of(monitor: Option<u64>, name: &str) -> Value {
    let part = json!({"x": 320, "y": 180, "width": 640, "height": 400});
    json!({"monitor": monitor, "name": name, "part": part})
}

#[test]
fn the_tablets_are_read_and_an_older_bach_need_not_tell_them() {
    let from = PAGE.find("{\"state\":{").unwrap();
    let shown = &PAGE[from..];
    let state = State::read(&shown[..shown.find("```").unwrap()]).unwrap();
    assert_eq!(state.tablets.unwrap().all.len(), 1);
    let two = told(vec![big(), side()]);
    assert_eq!(read(&two).tablets, None);
    let mut bare = intuos();
    bare["height_um"] = Value::Null;
    let area = part_of(Some(5), "DEL-P2414H-42XY");
    let mut whole = with_tablets(two, &[intuos(), bare], area);
    let tablet = |size| Tablet {
        name: "Wacom Intuos S Pen".to_owned(),
        size,
    };
    let area = DrawsOn {
        monitor: Some(5),
        name: "DEL-P2414H-42XY".to_owned(),
        part: true,
    };
    let wanted = Tablets {
        all: vec![tablet(Some((152_000, 95_000))), tablet(None)],
        turn: Turn::Upright,
        area: Some(area),
    };
    assert_eq!(read(&whole).tablets, Some(wanted));
    whole["state"]["tablets"]["turned"] = json!("upside-down");
    assert_eq!(read(&whole).tablets.unwrap().turn, Turn::UpsideDown);
    for (at, name) in [
        ("", "all"),
        ("", "area"),
        ("/all/0", "name"),
        ("/area", "part"),
    ] {
        let mut told = whole.clone();
        let there = told.pointer_mut(&format!("/state/tablets{at}")).unwrap();
        there.as_object_mut().unwrap().remove(name);
        assert_eq!(State::read(&told.to_string()), None, "{at}/{name}");
    }
}

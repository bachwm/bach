use crate::autoname::{self, Autoname, Icon};
use crate::lock::{CONTRACTS, HOLDERS, Lock, NEVER};
use crate::login::{self, LOGIN_CONTRACT, Login};
use crate::look::{self, Look};
use crate::power::{self, PROFILES, Power};
use crate::theme::{self, Choice, PARTS, SHADES, Shade};
use crate::{
    DrawingCard, FLIPS, Keyboard, LID_CLOSED_PANELS, LIDS_CLOSED, Manager, Mode, Mouse, NO_MANAGER,
    Name, Output, POWER_BUTTONS, Profile, SCALES, SCROLLS, SWITCHES, Settings, TURNS, Tablet,
    Touchpad, UNDER_LOADS, X11_APPS, read,
};

const CONFIG: &str = include_str!("../../../share/bach/templates/config.kdl");
const LOGIN: &str = include_str!("../../../share/bach/templates/login.kdl");
const LOCK: &str = include_str!("../../../share/bach/templates/lock.kdl");
const POWER: &str = include_str!("../../../share/bach/templates/power.kdl");
const THEME: &str = include_str!("../../../share/bach/templates/theme.kdl");
const AUTONAME: &str = include_str!("../../../share/bach/templates/autoname.kdl");

pub fn all_on(template: &str) -> String {
    template.replace("/-", "")
}

pub fn shows(settings: &[(&str, bool)]) {
    let missing: Vec<&str> = settings
        .iter()
        .filter(|(_, shown)| !shown)
        .map(|(name, _)| *name)
        .collect();
    assert!(missing.is_empty(), "the template lacks {missing:?}");
}

pub fn says<'a>(template: &str, words: impl IntoIterator<Item = &'a str>) {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let missing: Vec<&str> = words
        .into_iter()
        .filter(|word| {
            !template.match_indices(word).any(|(at, _)| {
                let before = template.get(..at).and_then(|text| text.chars().next_back());
                let after = template
                    .get(at + word.len()..)
                    .and_then(|text| text.chars().next());
                !before.is_some_and(part) && !after.is_some_and(part)
            })
        })
        .collect();
    assert!(missing.is_empty(), "the template never says {missing:?}");
}

#[test]
fn a_word_counts_only_when_it_stands_alone() {
    says("a two-finger b", ["two-finger"]);
    for text in ["two-fingers", "x-two-finger", "finger"] {
        assert!(std::panic::catch_unwind(|| says(text, ["two-finger"])).is_err());
    }
}

#[test]
fn the_template_of_config_kdl_copied_as_it_is_changes_nothing() {
    let copied = read(CONFIG.as_bytes()).unwrap();
    assert_eq!(copied, Settings::default());
}

#[test]
fn the_template_of_config_kdl_shows_every_setting() {
    let Settings {
        grace_period_ms,
        screens_off_after_minutes,
        screens_off_on_battery_after_minutes,
        names,
        outputs,
        main_screen,
        drawing_card,
        profiles,
        keyboard,
        touchpad,
        mouse,
        tablet,
        x11_apps,
        lid_closed_panel,
        lid_closed_on_battery,
        lid_closed_on_charger,
        lid_closed_with_monitors,
        power_button,
        under_load,
        window_manager,
        emergency_terminal,
        lock,
    } = read(all_on(CONFIG).as_bytes()).unwrap();
    shows(&[
        ("grace-period-ms", grace_period_ms.is_some()),
        (
            "screens-off-after-minutes",
            screens_off_after_minutes.is_some(),
        ),
        (
            "screens-off-on-battery-after-minutes",
            screens_off_on_battery_after_minutes.is_some(),
        ),
        ("name", !names.is_empty()),
        ("output", !outputs.is_empty()),
        ("main-screen", main_screen.len() > 1),
        ("drawing-card", drawing_card == Some(DrawingCard::Auto)),
        ("profile", !profiles.is_empty()),
        ("x11-apps", x11_apps.is_some()),
        ("lid-closed-panel", lid_closed_panel.is_some()),
        ("lid-closed-on-battery", lid_closed_on_battery.is_some()),
        ("lid-closed-on-charger", lid_closed_on_charger.is_some()),
        (
            "lid-closed-with-monitors",
            lid_closed_with_monitors.is_some(),
        ),
        ("power-button", power_button.is_some()),
        ("under-load", under_load.is_some()),
        ("window-manager", window_manager != Manager::Usual),
        ("emergency-terminal", emergency_terminal.is_some()),
    ]);
    let manager = CONFIG.split_once("\n// The window manager:").unwrap().1;
    says(
        manager.split_once("\n/-window-manager").unwrap().0,
        [NO_MANAGER],
    );
    let locking = CONFIG.split_once("\n//  LOCK\n").unwrap().1;
    says(locking.split_once("\n/-lock ").unwrap().0, [NEVER]);

    for Name { name, monitors } in names {
        shows(&[("name", !name.is_empty() && monitors.len() > 1)]);
    }
    let mut seen = [false; 8];
    for Output {
        name,
        scale_120,
        turned,
        mirror,
        mode,
        position,
        screen,
        flipped,
    } in outputs
    {
        let here = [
            !name.is_empty(),
            scale_120.is_some(),
            turned.is_some(),
            mirror.is_some(),
            matches!(
                mode,
                Some(Mode {
                    width: _,
                    height: _,
                    refresh_mhz: Some(_)
                })
            ),
            position.is_some(),
            screen.is_some(),
            flipped.is_some(),
        ];
        seen = std::array::from_fn(|at| seen[at] || here[at]);
    }
    let [name, scale, turned, mirror, mode, position, screen, flipped] = seen;
    shows(&[
        ("output's name", name),
        ("scale", scale),
        ("turned", turned),
        ("mirror", mirror),
        ("mode", mode),
        ("position", position),
        ("screen", screen),
        ("flipped", flipped),
    ]);
    for Profile {
        name,
        outputs,
        main_screen,
    } in profiles
    {
        shows(&[
            ("profile", !name.is_empty() && !outputs.is_empty()),
            ("the profile's main-screen", !main_screen.is_empty()),
        ]);
    }

    let Keyboard {
        layout,
        variant,
        options,
        model,
        repeat_delay_ms,
        repeat_rate,
    } = keyboard.unwrap();
    shows(&[
        ("layout", layout.is_some()),
        ("variant", variant.is_some()),
        ("options", options.is_some()),
        ("model", model.is_some()),
        ("repeat-delay-ms", repeat_delay_ms.is_some()),
        ("repeat-rate", repeat_rate.is_some()),
    ]);
    let Touchpad {
        tap,
        natural_scroll,
        scroll,
        off_while_typing,
        speed,
    } = touchpad.unwrap();
    shows(&[
        ("tap", tap.is_some()),
        ("natural-scroll", natural_scroll.is_some()),
        ("scroll", scroll.is_some()),
        ("off-while-typing", off_while_typing.is_some()),
        ("speed", speed.is_some()),
    ]);
    let Mouse {
        speed,
        acceleration,
        left_handed,
        natural_scroll,
    } = mouse.unwrap();
    shows(&[
        ("the mouse's speed", speed.is_some()),
        ("acceleration", acceleration.is_some()),
        ("left-handed", left_handed.is_some()),
        ("the mouse's natural-scroll", natural_scroll.is_some()),
    ]);
    let Tablet { buttons } = tablet.unwrap();
    let alone = |with_a_key: bool| {
        buttons
            .values()
            .any(|keys| keys.keysym.is_some() == with_a_key)
    };
    shows(&[
        ("button", alone(true)),
        ("a button with modifiers alone", alone(false)),
    ]);

    let Lock {
        program,
        contract: _,
        fallback,
        key: _,
        after_minutes,
        held_off_by,
        restarts,
        console_keys,
        show_on_login,
    } = lock.block().unwrap();
    shows(&[
        ("program", program.is_some()),
        ("contract", all_on(CONFIG).contains("\n    contract \"")),
        ("fallback", *fallback),
        ("key", all_on(CONFIG).contains("\n    key \"")),
        ("after-minutes", after_minutes.is_some()),
        ("held-off-by", held_off_by.is_some()),
        ("restarts", restarts.is_some()),
        ("console-keys", console_keys.is_some()),
        ("show-on-login", *show_on_login),
    ]);
}

#[test]
fn the_template_of_config_kdl_says_every_word_a_setting_can_have() {
    says(CONFIG, X11_APPS.map(|(word, _)| word));
    says(CONFIG, LID_CLOSED_PANELS.map(|(word, _)| word));
    says(CONFIG, LIDS_CLOSED.map(|(word, _)| word));
    says(CONFIG, POWER_BUTTONS.map(|(word, _)| word));
    says(CONFIG, UNDER_LOADS.map(|(word, _)| word));
    says(CONFIG, SCROLLS.map(|(word, _)| word));
    says(CONFIG, SCALES.map(|(word, _)| word));
    says(CONFIG, TURNS.map(|(word, _)| word));
    says(CONFIG, SWITCHES.map(|(word, _)| word));
    says(CONFIG, FLIPS.map(|(word, _)| word));
    says(CONFIG, CONTRACTS.map(|(word, _)| word));
    says(CONFIG, HOLDERS.map(|(word, _)| word));
}

#[test]
fn the_template_of_lock_kdl_shows_every_setting_and_copied_as_it_is_none() {
    assert_eq!(
        look::read(LOCK.as_bytes()).unwrap(),
        look::read(b"version 1\n").unwrap()
    );
    let Look { background } = look::read(all_on(LOCK).as_bytes()).unwrap();
    shows(&[("background", background.is_some())]);
}

#[test]
fn the_template_of_theme_kdl_shows_every_setting_with_the_values_that_are_built_in() {
    assert_eq!(theme::read_choice(THEME.as_bytes()), Ok(Choice::default()));
    let Choice {
        theme,
        mode,
        accent,
        always,
    } = theme::read_choice(all_on(THEME).as_bytes()).unwrap();
    assert_eq!(
        (theme.as_str(), mode),
        (theme::USUAL, Choice::default().mode)
    );
    let usual = SHADES.iter().find(|(_, shade)| *shade == mode).unwrap().0;
    shows(&[
        ("theme", THEME.contains("\n/-theme \"aurora\"\n")),
        ("mode", THEME.contains(&format!("\n/-mode {usual}\n"))),
        ("accent", accent.is_some()),
        (
            "always-dark",
            always.values().any(|shade| *shade == Shade::Dark),
        ),
        (
            "always-light",
            always.values().any(|shade| *shade == Shade::Light),
        ),
    ]);
    says(THEME, PARTS.map(|(name, _)| name));
    says(THEME, SHADES.map(|(word, _)| word));
}

#[test]
fn the_template_of_login_kdl_shows_every_setting_with_the_values_of_config_kdl() {
    assert_eq!(login::read(LOGIN.as_bytes()), (Login::default(), vec![]));
    let on = all_on(LOGIN);
    let (login, errors) = login::read(on.as_bytes());
    assert_eq!(errors, []);
    let Login {
        program,
        shows_last_name,
        settings,
    } = login;
    shows(&[
        ("program", program.is_some()),
        (
            "contract",
            on.contains(&format!("\n    contract \"{LOGIN_CONTRACT}\"\n")),
        ),
        ("show-last-name", on.contains("\n    show-last-name yes\n")),
    ]);
    assert_eq!(shows_last_name, Login::default().shows_last_name);

    let without_options = |settings: &Settings| Keyboard {
        options: None,
        ..settings.keyboard.clone().unwrap()
    };
    let usual = read(all_on(CONFIG).as_bytes()).unwrap();
    assert!(settings.keyboard.as_ref().unwrap().options.is_some());
    assert_eq!(without_options(&settings), without_options(&usual));
    assert_eq!(settings.touchpad, usual.touchpad);
    assert_eq!(settings.mouse, usual.mouse);
    assert_eq!(settings.lid_closed_panel, usual.lid_closed_panel);
    assert_eq!(
        settings.screens_off_after_minutes,
        usual.screens_off_after_minutes
    );
    assert_eq!(settings.names, usual.names);
    assert_eq!(settings.main_screen, usual.main_screen);
    let without_the_laptop = usual
        .outputs
        .iter()
        .filter(|output| output.name != "BOE-0A1B");
    assert!(settings.outputs.iter().eq(without_the_laptop));
    for words in [
        LID_CLOSED_PANELS.map(|(word, _)| word).as_slice(),
        &SCROLLS.map(|(word, _)| word),
        &SCALES.map(|(word, _)| word),
        &TURNS.map(|(word, _)| word),
        &SWITCHES.map(|(word, _)| word),
        &FLIPS.map(|(word, _)| word),
    ] {
        says(LOGIN, words.iter().copied());
    }
}

#[test]
fn the_template_of_power_kdl_shows_every_setting_as_it_is_without_the_file() {
    assert_eq!(power::read(POWER.as_bytes()).unwrap(), Power::default());
    let on = all_on(POWER);
    let shown = power::read(on.as_bytes()).unwrap();
    let Power {
        profile_on_battery,
        profile_on_the_charger,
        charge_limit,
        ..
    } = shown;
    shows(&[
        ("profile-on-battery", profile_on_battery.is_some()),
        ("profile-on-charger", profile_on_the_charger.is_some()),
        ("charge-limit", charge_limit.is_some()),
    ]);
    says(POWER, PROFILES.map(|(word, _)| word));
    let without_the_examples = Power {
        profile_on_battery: None,
        profile_on_the_charger: None,
        charge_limit: None,
        ..shown
    };
    assert_eq!(without_the_examples, Power::default());
    let Power {
        manage,
        profile_on_battery: None,
        profile_on_the_charger: None,
        charge_limit: None,
        dims_to,
        on_battery_after_minutes,
        on_the_charger_after_minutes,
        low,
        very_low,
        sleeps_at,
    } = Power::default()
    else {
        panic!("without the file bach-power leaves the profile and the charge alone");
    };
    shows(&[("manage", manage && on.contains("\nmanage yes\n"))]);
    for (name, value) in [
        ("dim-on-battery-to", dims_to),
        ("sleep-on-battery-after-minutes", on_battery_after_minutes),
        (
            "sleep-on-charger-after-minutes",
            on_the_charger_after_minutes,
        ),
        ("battery-low", low),
        ("battery-very-low", very_low),
        ("sleep-at-battery", sleeps_at),
    ] {
        shows(&[(name, on.contains(&format!("\n{name} {value}\n")))]);
    }
}

#[test]
fn the_template_of_autoname_kdl_shows_every_setting_as_it_is_without_the_file() {
    assert_eq!(
        autoname::read(AUTONAME.as_bytes()).unwrap(),
        Autoname::default()
    );
    let on = all_on(AUTONAME);
    let Autoname {
        workspace,
        empty,
        window,
        focused,
        fullscreen,
        separator,
        more,
        most_icons,
        same_once,
        other,
        icons,
    } = autoname::read(on.as_bytes()).unwrap();
    let usual = Autoname::default();
    let text = |text: &str| format!("\"{text}\"");
    for (name, is, value) in [
        ("workspace", workspace == usual.workspace, text(&workspace)),
        ("empty", empty == usual.empty, text(&empty)),
        ("window", window == usual.window, text(&window)),
        ("focused-window", focused == usual.focused, text(&focused)),
        (
            "fullscreen-window",
            fullscreen == usual.fullscreen,
            text(&fullscreen),
        ),
        ("separator", separator == usual.separator, text(&separator)),
        ("more", more == usual.more, text(&more)),
        (
            "most-icons",
            most_icons == usual.most_icons,
            most_icons.to_string(),
        ),
        (
            "same-once",
            same_once == usual.same_once,
            if same_once { "yes" } else { "no" }.to_string(),
        ),
        ("other-icon", other == usual.other, text(&other)),
    ] {
        assert!(is, "{name} is not what the program does by itself");
        shows(&[(name, on.contains(&format!("\n{name} {value}\n")))]);
    }
    let mut seen = [false; 3];
    for Icon {
        text,
        app_id,
        title,
    } in icons
    {
        let here = [!text.is_empty(), app_id.is_some(), title.is_some()];
        seen = std::array::from_fn(|at| seen[at] || here[at]);
    }
    let [text, app_id, title] = seen;
    shows(&[("icon", text), ("app-id", app_id), ("title", title)]);
}

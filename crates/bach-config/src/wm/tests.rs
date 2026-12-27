use super::*;

fn ok(text: &str) -> WmSettings {
    match read(text.as_bytes()) {
        Ok(settings) => settings,
        Err(errors) => panic!("{errors:?}"),
    }
}

fn refused(text: &str) -> Vec<String> {
    match read(text.as_bytes()) {
        Ok(settings) => panic!("read {settings:?}"),
        Err(errors) => errors.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn an_empty_file_with_its_version_changes_nothing() {
    assert_eq!(ok("version 1\n"), WmSettings::default());
}

#[test]
fn every_setting_is_read() {
    let settings = ok(r##"version 1
modifier alt
terminal "foot" "--server"
gaps inner=3 outer=0
border width=3 focused="#ff8800" focused-to="#0088ff" other="#000000" other-to="#111111" angle=359
corners radius=12
focus click
no-default-keys
keys {
    bind "Mod+h" focus left
    bind "Mod+Shift+Return" run "kitty" "--single-instance"
    bind "Mod+3" workspace 3
    bind "XF86AudioMute" run "pamixer" "-t"
    unbind "Mod+e"
}
mode "move" {
    bind "h" move left repeat=yes
    bind "Escape" mode "default"
}
"##);
    assert_eq!(settings.modifier, Some(Modifier::Alt));
    assert_eq!(
        settings.terminal,
        Some(vec!["foot".to_string(), "--server".to_string()])
    );
    assert_eq!(
        settings.gaps,
        Some(Gaps {
            inner: Some(3),
            outer: Some(0)
        })
    );
    assert_eq!(
        settings.looks.border,
        Some(BorderSetting {
            width: Some(3),
            focused: Some(0xffff_8800),
            focused_to: Some(0xff00_88ff),
            other: Some(0xff00_0000),
            other_to: Some(0xff11_1111),
            angle: Some(359),
        })
    );
    assert_eq!(settings.looks.corners, Some(12));
    assert_eq!(settings.focus, Some(Focus::Click));
    assert!(settings.no_default_keys);
    let default = &settings.modes[0];
    assert_eq!(default.name, "default");
    assert_eq!(
        default.lines[0].key,
        KeyLine::Bind {
            chord: Chord {
                keysym: u32::from('h'),
                modifiers: 0,
                with_mod: true
            },
            action: Action::Focus(Dir::Left),
            repeat: false
        }
    );
    assert_eq!(
        default.lines[1].key,
        KeyLine::Bind {
            chord: Chord {
                keysym: 0xff0d,
                modifiers: SHIFT,
                with_mod: true
            },
            action: Action::Run(vec!["kitty".to_string(), "--single-instance".to_string()]),
            repeat: false
        }
    );
    assert!(matches!(
        default.lines[2].key,
        KeyLine::Bind {
            action: Action::Workspace(3),
            ..
        }
    ));
    assert!(matches!(
        default.lines[3].key,
        KeyLine::Bind {
            chord: Chord {
                keysym: 0x1008_ff12,
                modifiers: 0,
                with_mod: false
            },
            ..
        }
    ));
    assert_eq!(
        default.lines[4].key,
        KeyLine::Unbind(Chord {
            keysym: u32::from('e'),
            modifiers: 0,
            with_mod: true
        })
    );
    let moving = &settings.modes[1];
    assert_eq!(moving.name, "move");
    assert_eq!(
        moving.lines[0].key,
        KeyLine::Bind {
            chord: Chord {
                keysym: u32::from('h'),
                modifiers: 0,
                with_mod: false
            },
            action: Action::Move(Dir::Left),
            repeat: true
        }
    );
}

#[test]
fn a_workspace_moves_to_another_screen_in_one_direction() {
    let settings = ok("version 1\nkeys {\n    bind \"Mod+x\" move-workspace up\n}\n");
    assert!(matches!(
        settings.modes[0].lines[0].key,
        KeyLine::Bind {
            action: Action::MoveWorkspace(Dir::Up),
            repeat: false,
            ..
        }
    ));
    for wrong in ["move-workspace", "move-workspace 3"] {
        let errors = refused(&format!(
            "version 1\nkeys {{\n    bind \"Mod+x\" {wrong}\n}}\n"
        ));
        assert_eq!(errors.len(), 1, "{errors:?}");
    }
}

#[test]
fn a_key_for_sound_or_brightness_can_run_a_program_while_locked() {
    let settings = ok(r#"version 1
keys {
    bind "XF86AudioRaiseVolume" run "louder" repeat=yes while-locked=yes
    bind "Shift+XF86MonBrightnessUp" run "brighter" while-locked=yes
    bind "XF86KbdBrightnessDown" run "darker" while-locked=no
    bind "Mod+x" close while-locked=no
}
"#);
    let found: Vec<(bool, bool)> = settings.modes[0]
        .lines
        .iter()
        .filter_map(|line| match &line.key {
            KeyLine::Bind { repeat, action, .. } => {
                Some((*repeat, matches!(action, Action::RunWhileLocked(_))))
            }
            KeyLine::Unbind(_) => None,
        })
        .collect();
    let wanted = [(true, true), (false, true), (false, false), (false, false)];
    assert_eq!(found, wanted);
    for name in WHILE_LOCKED {
        let line = format!("bind \"{name}\" run \"a\" while-locked=yes");
        ok(&format!("version 1\nkeys {{\n    {line}\n}}\n"));
    }
}

#[test]
fn no_other_key_and_no_other_action_works_while_locked() {
    for (line, wanted) in [
        ("\"Mod+x\" run \"a\" while-locked=yes", WHILE_LOCKED_KEYS),
        ("\"Print\" run \"a\" while-locked=yes", WHILE_LOCKED_KEYS),
        (
            "\"XF86Display\" run \"a\" while-locked=yes",
            WHILE_LOCKED_KEYS,
        ),
        (
            "\"XF86AudioMute\" close while-locked=yes",
            WHILE_LOCKED_RUNS,
        ),
        (
            "\"XF86AudioMute\" run \"a\" while-locked=\"yes\"",
            "`while-locked` takes one of the words `yes` and `no`, without quotes",
        ),
    ] {
        let errors = refused(&format!("version 1\nkeys {{\n    bind {line}\n}}\n"));
        assert_eq!(errors.len(), 1, "{line}: {errors:?}");
        assert!(errors[0].starts_with("3:"), "{errors:?}");
        assert!(errors[0].ends_with(wanted), "{errors:?}");
    }
    let twice = "\"XF86AudioMute\" run \"a\" while-locked=yes while-locked=no";
    let errors = refused(&format!("version 1\nkeys {{\n    bind {twice}\n}}\n"));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("`while-locked` is given twice"));
}

#[test]
fn workspaces_are_given_a_monitor_by_its_name() {
    let settings = ok(r#"version 1
workspaces 1 2 256 monitor="big"
workspaces monitor="DEL-U2720Q-1234" 9
back-and-forth yes
mouse-follows-focus no
keys {
    bind "Mod+x" previous-workspace
}
"#);
    let ties: Vec<(u32, &str)> = settings
        .ties
        .iter()
        .map(|(number, name)| (*number, name.as_str()))
        .collect();
    assert_eq!(
        ties,
        [(1, "big"), (2, "big"), (9, "DEL-U2720Q-1234"), (256, "big")]
    );
    assert_eq!(settings.back_and_forth, Some(true));
    assert_eq!(settings.mouse_follows_focus, Some(false));
    assert!(matches!(
        settings.modes[0].lines[0].key,
        KeyLine::Bind {
            action: Action::PreviousWorkspace,
            ..
        }
    ));
}

#[test]
fn a_swipe_takes_three_or_four_fingers_or_none() {
    for (written, wanted) in [
        ("3", Swipe::Fingers(3)),
        ("4", Swipe::Fingers(4)),
        ("off", Swipe::Off),
    ] {
        let settings = ok(&format!("version 1\nworkspace-swipe {written}\n"));
        assert_eq!(settings.workspace_swipe, Some(wanted));
        let settings = ok(&format!("version 1\noverview-swipe {written}\n"));
        assert_eq!(settings.overview_swipe, Some(wanted));
    }
    for wrong in ["", "2", "5", "3.0", "+3", "no", "\"3\"", "3 4"] {
        for name in ["workspace-swipe", "overview-swipe"] {
            let errors = refused(&format!("version 1\n{name} {wrong}\n"));
            assert_eq!(errors.len(), 1, "{name} {wrong}: {errors:?}");
        }
    }
}

#[test]
fn what_tells_the_layout_takes_its_words_and_nothing_else() {
    for (written, wanted) in [
        ("both", CardLayouts::Shown(Showing::Both)),
        ("picture", CardLayouts::Shown(Showing::Picture)),
        ("name", CardLayouts::Shown(Showing::Name)),
        ("off", CardLayouts::Off),
    ] {
        let settings = ok(&format!("version 1\noverview-layouts {written}\n"));
        assert_eq!(settings.overview_layouts, Some(wanted));
    }
    let toast = |written: &str| ok(&format!("version 1\nlayout-toast {written}\n")).layout_toast;
    let off = ToastSetting {
        off: true,
        ..ToastSetting::default()
    };
    assert_eq!(toast("off"), Some(off));
    let all = ToastSetting {
        off: false,
        show: Some(Showing::Picture),
        all: Some(true),
        at: Some(ToastPlace::BottomRight),
        ms: Some(200),
    };
    let written = "ms=200 at=bottom-right all=yes show=picture";
    assert_eq!(toast(written), Some(all));
    for wrong in [
        "overview-layouts",
        "overview-layouts yes",
        "overview-layouts \"both\"",
        "layout-toast",
        "layout-toast on",
        "layout-toast show=off",
        "layout-toast at=top",
        "layout-toast ms=199",
        "layout-toast ms=10001",
        "layout-toast ms=300 ms=400",
        "layout-toast off ms=300",
        "layout-toast all=yes { }",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
    }
}

#[test]
fn the_two_swipes_need_different_fingers() {
    for (one, other, fine) in [
        ("3", "4", true),
        ("4", "3", true),
        ("off", "off", true),
        ("3", "off", true),
        ("3", "3", false),
        ("4", "4", false),
    ] {
        let text = format!("version 1\nworkspace-swipe {one}\noverview-swipe {other}\n");
        if fine {
            ok(&text);
        } else {
            let errors = refused(&text);
            assert_eq!(errors.len(), 1, "{one} {other}: {errors:?}");
            assert!(errors[0].starts_with("3:"), "{errors:?}");
        }
    }
}

#[test]
fn a_wrong_workspaces_line_is_one_error_and_a_number_stands_once_in_the_file() {
    let long = format!("workspaces 1 monitor=\"{}\"", "m".repeat(129));
    for wrong in [
        "workspaces",
        "workspaces 1",
        "workspaces monitor=\"big\"",
        "workspaces 0 monitor=\"big\"",
        "workspaces 257 monitor=\"big\"",
        "workspaces \"1\" monitor=\"big\"",
        "workspaces 1 monitor=big",
        "workspaces 1 monitor=\"\"",
        "workspaces 1 monitor=\"big\" monitor=\"small\"",
        "workspaces 1 screen=\"big\"",
        "workspaces layout=master",
        "workspaces 1 layout=tabbed",
        "workspaces 1 layout=\"master\"",
        "workspaces 1 layout=master layout=dwindle",
        "workspaces 1 layout=master {\n}",
        "workspaces 1 monitor=\"big\" {\n}",
        "back-and-forth",
        "back-and-forth \"yes\"",
        "mouse-follows-focus",
        "mouse-follows-focus \"no\"",
        "mouse-follows-focus no yes",
        long.as_str(),
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
    }
    for second in ["monitor=\"b\"", "layout=scrolling"] {
        let twice = refused(&format!(
            "version 1\nworkspaces 1 2 monitor=\"a\"\nworkspaces 3 2 {second}\n"
        ));
        assert_eq!(twice.len(), 1, "{twice:?}");
        let says = "workspace 2 is named twice in `workspaces` lines; the first time is on line 2";
        assert!(twice[0].contains(says), "{twice:?}");
    }
}

#[test]
fn key_names_follow_xkb() {
    assert_eq!(chord("F12").map(|c| c.keysym), Some(0xffc9));
    assert_eq!(
        chord("Ctrl+Alt+Delete").map(|c| c.modifiers),
        Some(CTRL | ALT)
    );
    assert_eq!(
        chord("Super+space").map(|c| (c.keysym, c.modifiers)),
        Some((0x20, SUPER))
    );
    for wrong in [
        "H",
        "Mod+Mod+h",
        "mod+h",
        "Mod+",
        "F0",
        "F25",
        "F01",
        "Hyper+h",
        "Mod+;",
        "",
    ] {
        assert_eq!(chord(wrong), None, "{wrong}");
    }
}

#[test]
fn mod_takes_the_modifier_setting() {
    let chord = chord("Mod+Shift+q");
    assert_eq!(
        chord.map(|c| c.modifiers_with(Modifier::Super)),
        Some(SHIFT | SUPER)
    );
    assert_eq!(
        chord.map(|c| c.modifiers_with(Modifier::Alt)),
        Some(SHIFT | ALT)
    );
}

#[test]
fn the_version_comes_first() {
    let errors = refused("modifier super\n");
    assert!(errors[0].contains("version 1"), "{errors:?}");
}

#[test]
fn mistakes_name_their_line() {
    let errors = refused(
        "version 1\nmodifier hyper\ngaps inner=500\nfocus sometimes\nlayout spiral\nkeys {\n  bind \"Mod+H\" focus left\n  bind \"Mod+h\" jump left\n  bind \"Mod+j\" focus sideways\n  bind \"Mod+1\" workspace 0\n  bind \"Mod+k\" close now\n  bind \"Mod+l\" focus up repeat=maybe\n}\n",
    );
    let lines: Vec<&str> = errors
        .iter()
        .map(|error| error.split(':').next().unwrap_or_default())
        .collect();
    assert_eq!(
        lines,
        ["2", "3", "4", "5", "7", "8", "9", "10", "11", "12"],
        "{errors:?}"
    );
    assert!(
        errors[3].contains("`dwindle`, `master` and `scrolling`"),
        "{errors:?}"
    );
    assert!(errors[5].contains("no action `jump`"), "{errors:?}");
}

#[test]
fn a_key_twice_in_one_block_is_refused() {
    let errors = refused("version 1\nkeys {\n  bind \"Mod+h\" close\n  unbind \"Mod+h\"\n}\n");
    assert!(
        errors[0].starts_with("4:") && errors[0].contains("line 3"),
        "{errors:?}"
    );
}

#[test]
fn a_key_written_with_mod_and_with_the_modifier_is_the_same_key() {
    let errors =
        refused("version 1\nkeys {\n  bind \"Mod+h\" focus left\n  bind \"Super+h\" close\n}\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("4:") && errors[0].contains("line 3"),
        "{errors:?}"
    );
    let errors = refused(
        "version 1\nkeys {\n  bind \"Mod+h\" focus left\n  unbind \"Alt+h\"\n}\nmodifier alt\n",
    );
    assert!(errors[0].starts_with("4:"), "{errors:?}");
    ok(
        "version 1\nkeys {\n  bind \"Mod+h\" focus left\n  bind \"Super+h\" close\n}\nmodifier alt\n",
    );
}

#[test]
fn repeat_is_given_once() {
    let errors = refused("version 1\nkeys {\n  bind \"Mod+t\" close repeat=no repeat=no\n}\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("3:32:") && errors[0].contains("twice"),
        "{errors:?}"
    );
}

#[test]
fn the_same_key_may_stand_in_two_modes() {
    let settings = ok(
        "version 1\nkeys { bind \"Mod+h\" close; }\nmode \"x\" { bind \"Mod+h\" mode \"default\"; }\n",
    );
    assert_eq!(settings.modes.len(), 2);
}

#[test]
fn modes_are_named_once_and_never_default() {
    let errors = refused(
        "version 1\nmode \"a\" { bind \"q\" mode \"default\"; }\nmode \"a\" { bind \"q\" close; }\nmode \"default\" { bind \"q\" close; }\nmode \"b c\" { }\nmode \"d\"\n",
    );
    assert_eq!(errors.len(), 4, "{errors:?}");
    assert!(errors[0].contains("given twice"), "{errors:?}");
}

#[test]
fn settings_given_twice_are_refused() {
    let errors = refused("version 1\nfocus click\nfocus click\nkeys { }\nkeys { }\n");
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn too_many_key_lines_are_refused() {
    let mut text = String::from("version 1\n");
    for mode in 0..22 {
        text.push_str(&format!("mode \"m{mode}\" {{\n"));
        for key in 1..=24 {
            text.push_str(&format!("  bind \"F{key}\" workspace {key}\n"));
        }
        text.push_str("}\n");
    }
    let errors = refused(&text);
    assert!(
        errors.iter().any(|error| error.contains("more than 400")),
        "{errors:?}"
    );
}

#[test]
fn run_and_mode_take_quoted_words() {
    let errors = refused(
        "version 1\nkeys {\n  bind \"Mod+a\" run\n  bind \"Mod+b\" run kitty\n  bind \"Mod+c\" mode resize\n  bind \"Mod+d\" mode \"\"\n}\n",
    );
    assert_eq!(errors.len(), 4, "{errors:?}");
}

#[test]
fn the_reader_agrees_with_kdl() {
    let text = "version 1\nmodifier super\ngaps inner=5 outer=10\nkeys {\n  bind \"Mod+h\" focus left repeat=no\n}\nmode \"resize\" {\n  bind \"Escape\" mode \"default\"\n}\n";
    ok(text);
    assert!(text.parse::<kdl::KdlDocument>().is_ok());
}

#[test]
fn keys_bach_keeps_cannot_be_bound() {
    let errors = refused(
        "version 1\nmodifier alt\nkeys {\n  bind \"Ctrl+Mod+BackSpace\" close\n  bind \"Ctrl+Alt+F12\" close\n  bind \"Ctrl+Alt+Shift+r\" close\n  bind \"Ctrl+Alt+Shift+Return\" close\n}\n",
    );
    assert_eq!(errors.len(), 4, "{errors:?}");
    assert!(errors.iter().all(|error| error.contains("Bach keeps")));
    ok(
        "version 1\nkeys {\n  bind \"Ctrl+Alt+Super+Shift+r\" close\n  bind \"Ctrl+F1\" close\n  unbind \"Mod+e\"\n}\n",
    );
}

#[test]
fn a_workspaces_line_gives_a_monitor_a_layout_or_both() {
    let settings = ok(
        "version 1\nlayout scrolling\nworkspaces 17 18 monitor=\"laptop\" layout=scrolling\nworkspaces 1 monitor=\"big\"\nworkspaces 2 layout=master\nkeys { bind \"Mod+x\" next-width; }\n",
    );
    let (laptop, big) = ("laptop".to_string(), "big".to_string());
    let ties = [(1, big), (17, laptop.clone()), (18, laptop)];
    assert_eq!(settings.ties, ties.into());
    let scrolls = Layout::Scrolling;
    let layouts = [(2, Layout::Master), (17, scrolls), (18, scrolls)];
    assert_eq!(settings.layouts, layouts.into());
    assert_eq!(settings.layout, Some(scrolls));
    assert!(matches!(
        settings.modes[0].lines[0].key,
        KeyLine::Bind {
            action: Action::NextWidth,
            ..
        }
    ));
}

#[test]
fn layout_is_a_setting_and_an_action() {
    let settings = ok(
        "version 1\nlayout master\nkeys {\n  bind \"Mod+m\" layout master\n  bind \"Mod+Shift+m\" swap-master\n}\n",
    );
    assert_eq!(settings.layout, Some(Layout::Master));
    assert!(matches!(
        settings.modes[0].lines[0].key,
        KeyLine::Bind {
            action: Action::Layout(Layout::Master),
            ..
        }
    ));
    assert!(matches!(
        settings.modes[0].lines[1].key,
        KeyLine::Bind {
            action: Action::SwapMaster,
            ..
        }
    ));
    let errors = refused(
        "version 1\nlayout tabbed\nkeys { bind \"Mod+m\" layout; bind \"Mod+n\" swap-master now; }\n",
    );
    assert_eq!(errors.len(), 3, "{errors:?}");
}

#[test]
fn a_border_takes_a_width_to_32_and_colours_written_with_six_digits() {
    assert_eq!(
        ok("version 1\nborder width=0\n").looks.border,
        Some(BorderSetting {
            width: Some(0),
            ..BorderSetting::default()
        })
    );
    for wrong in [
        "border width=33",
        "border width=-1",
        "border focused=\"ff8800\"",
        "border focused=\"#ff880\"",
        "border other=\"#ff8800aa\"",
        "border other=\"#gg0000\"",
        "border width=2 width=3",
        "border angle=360",
        "border angle=45 angle=45",
        "border focused-to=45",
        "border colour=\"#ffffff\"",
        "border",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(
            errors[0].starts_with("2:") && errors[0].contains("0 to 32"),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn corners_take_a_radius_to_64() {
    assert_eq!(ok("version 1\ncorners radius=0\n").looks.corners, Some(0));
    assert_eq!(ok("version 1\ncorners radius=64\n").looks.corners, Some(64));
    for wrong in [
        "corners radius=65",
        "corners radius=-1",
        "corners radius=\"8\"",
        "corners 8",
        "corners",
        "corners radius=8 radius=9",
        "corners radius=8 { }",
        "corners size=8",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(
            errors.len() == 1 && errors[0].starts_with("2:") && errors[0].contains("0 to 64"),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn the_window_state_actions_take_no_value() {
    let settings = ok(
        "version 1\nkeys {\n  bind \"Mod+a\" maximize\n  bind \"Mod+b\" fake-fullscreen\n  bind \"Mod+c\" pin\n  bind \"Mod+d\" focus-urgent\n}\n",
    );
    let actions: Vec<Action> = settings.modes[0]
        .lines
        .iter()
        .filter_map(|line| match &line.key {
            KeyLine::Bind { action, .. } => Some(action.clone()),
            KeyLine::Unbind { .. } => None,
        })
        .collect();
    assert_eq!(
        actions,
        [
            Action::Maximize,
            Action::FakeFullscreen,
            Action::Pin,
            Action::FocusUrgent
        ]
    );
    let errors = refused("version 1\nkeys {\n  bind \"Mod+a\" maximize now\n}\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[test]
fn a_scratchpad_has_a_name_or_none() {
    let settings = ok(
        "version 1\nkeys {\n  bind \"Mod+a\" scratchpad\n  bind \"Mod+b\" scratchpad \"music\"\n  bind \"Mod+c\" send-to-scratchpad\n  bind \"Mod+d\" send-to-scratchpad \"2\"\n}\n",
    );
    let actions: Vec<Action> = settings.modes[0]
        .lines
        .iter()
        .filter_map(|line| match &line.key {
            KeyLine::Bind { action, .. } => Some(action.clone()),
            KeyLine::Unbind { .. } => None,
        })
        .collect();
    assert_eq!(
        actions,
        [
            Action::Scratchpad(String::new()),
            Action::Scratchpad("music".to_string()),
            Action::SendToScratchpad(String::new()),
            Action::SendToScratchpad("2".to_string()),
        ]
    );
    for wrong in [
        "music",
        "2",
        "\"\"",
        "\"two words\"",
        "\"a\" \"b\"",
        &format!("\"{}\"", "n".repeat(MAX_MODE_NAME_BYTES + 1)),
    ] {
        let errors = refused(&format!(
            "version 1\nkeys {{\n  bind \"Mod+a\" scratchpad {wrong}\n}}\n"
        ));
        assert!(
            errors.len() == 1 && errors[0].contains("the name of a scratchpad"),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn a_scratchpad_can_have_a_program_that_starts_when_it_is_empty() {
    let rule = "rule {\n  match app-id=\"pad\"\n  scratchpad \"term\"\n}\n";
    let settings = ok(&format!(
        "version 1\nscratchpad \"term\" \"kitty\" \"--class\" \"pad\"\n{rule}"
    ));
    let program = ["kitty", "--class", "pad"].map(str::to_string).to_vec();
    assert_eq!(
        settings.scratchpads,
        BTreeMap::from([("term".to_string(), program)])
    );
    assert_eq!(
        settings.rules[0].wanted.place,
        Some(Place::Scratchpad("term".to_string()))
    );
    for wrong in [
        "",
        " \"term\"",
        " \"two words\" \"kitty\"",
        " \"\" \"kitty\"",
        " \"term\" \"\"",
        " \"term\" 3",
        " \"term\" program=\"kitty\"",
        " \"term\" \"kitty\" {\n}",
    ] {
        let errors = refused(&format!("version 1\n{rule}scratchpad{wrong}\n"));
        assert!(
            errors.len() == 1 && errors[0].contains("and the program that starts"),
            "{wrong}: {errors:?}"
        );
    }
    let twice = refused(&format!(
        "version 1\n{rule}scratchpad \"term\" \"a\"\nscratchpad \"term\" \"b\"\n"
    ));
    assert!(twice[0].contains("given twice; the first time is on line 6"));
    let unused = refused("version 1\nscratchpad \"term\" \"kitty\"\n");
    assert!(
        unused.len() == 1 && unused[0].contains("no rule leaves a window that is no dialog in"),
        "{unused:?}"
    );
    let many: String = (0..=MAX_SCRATCHPADS)
        .map(|n| format!("scratchpad \"s{n}\" \"kitty\"\nrule {{\n  match app-id=\"s{n}\"\n  scratchpad \"s{n}\"\n}}\n"))
        .collect();
    let errors = refused(&format!("version 1\n{many}"));
    assert!(errors.len() == 1 && errors[0].contains("more than 64"));
}

#[test]
fn a_rule_puts_a_window_into_one_scratchpad_or_on_one_workspace() {
    let place = |line: &str| rules(line)[0].wanted.place.clone();
    assert_eq!(place("scratchpad"), Some(Place::Scratchpad(String::new())));
    assert_eq!(
        place("scratchpad \"music\""),
        Some(Place::Scratchpad("music".to_string()))
    );
    for wrong in ["\"\"", "3", "\"a\" \"b\"", "name=\"a\"", "\"a\" {\n}"] {
        let errors = rule_refused(&format!("scratchpad {wrong}"));
        assert!(
            errors.len() == 1 && errors[0].contains("`scratchpad` takes nothing, or the name"),
            "{wrong}: {errors:?}"
        );
    }
    for two in ["workspace 3", "monitor \"big\""] {
        let errors = rule_refused(&format!("scratchpad\n{two}"));
        assert!(
            errors.len() == 1 && errors[0].contains("a rule gives one place"),
            "{two}: {errors:?}"
        );
    }
}

fn rules(lines: &str) -> Vec<Rule> {
    ok(&format!("version 1\nrule {{\n{lines}\n}}\n")).rules
}

fn rule_refused(lines: &str) -> Vec<String> {
    refused(&format!("version 1\nrule {{\n{lines}\n}}\n"))
}

#[test]
fn a_rule_is_read_with_everything_it_can_say() {
    let found = rules(
        "match app-id=\"mpv\" title=\"*Picture*\" window=main\nmatch app-id=\"pip\"\nexclude window=dialog\nfloat yes\nsize width=800 height=\"50%\"\nposition right=20 bottom=0\nworkspace 3\nfullscreen no\nmaximize no\npin yes\nfocus no\nremember yes\nswallow yes\nswallowed no",
    );
    let wanted = Rule {
        line: 2,
        matches: vec![
            Match {
                app_id: Some("mpv".to_string()),
                title: Some("*Picture*".to_string()),
                dialog: Some(false),
                x11: None,
                at_startup: None,
            },
            Match {
                app_id: Some("pip".to_string()),
                ..Match::default()
            },
        ],
        excludes: vec![Match {
            dialog: Some(true),
            ..Match::default()
        }],
        wanted: Wanted {
            float: Some(true),
            size: Some((Length::Units(800), Length::Percent(50))),
            position: Some((Edge::End(20), Edge::End(0))),
            place: Some(Place::Workspace(3)),
            fullscreen: Some(false),
            maximize: Some(false),
            pin: Some(true),
            focus: Some(false),
            remember: Some(true),
            swallow: Some(true),
            swallowed: Some(false),
        },
        ..Rule::default()
    };
    assert_eq!(found, [wanted]);
}

#[test]
fn a_rule_says_how_a_window_looks_in_the_words_of_the_whole_file() {
    let looks = "border width=4 focused=\"#ff0000\" focused-to=\"#00ff00\" angle=90\ncorners radius=0\nshadow size=30 x=-2\nglow color=\"#102030\" strength=80\nopacity unfocused=80\ndim unfocused=0\nblur size=20";
    let file = ok(&format!("version 1\n{looks}\nrule {{\n{looks}\n}}\n"));
    let (rule, file) = (file.rules[0].looks, file.looks);
    let border = BorderSetting {
        width: Some(4),
        focused: Some(0xffff_0000),
        focused_to: Some(0xff00_ff00),
        angle: Some(90),
        ..BorderSetting::default()
    };
    assert_eq!((rule.border, file.border), (Some(border), Some(border)));
    assert_eq!((rule.corners, file.corners), (Some(0), Some(0)));
    let shadow = rule.shadow.unwrap();
    assert_eq!(
        (shadow.size, shadow.x, shadow.y),
        (Some(30), Some(-2), None)
    );
    assert_eq!(rule.shadow, file.shadow);
    let glow = rule.glow.unwrap();
    assert_eq!((glow.size, glow.strength), (None, Some(80)));
    assert_eq!(rule.glow, file.glow);
    assert_eq!(rule.opacity.unwrap().unfocused, Some(80));
    assert_eq!(rule.opacity, file.opacity);
    assert_eq!((rule.dim, file.dim), (Some(0), Some(0)));
    assert_eq!(rule.blur.unwrap().size, Some(20));
    assert_eq!(rule.blur, file.blur);
}

#[test]
fn a_look_in_a_rule_is_refused_as_it_is_in_the_whole_file() {
    for wrong in [
        "border",
        "border width=33",
        "border color=\"#ff0000\"",
        "corners 8",
        "shadow size=101",
        "glow x=1",
        "opacity unfocused=9",
        "dim focused=10",
        "dim unfocused=91",
        "blur size=65",
        "blur behind=windows",
    ] {
        let in_the_file = refused(&format!("version 1\n\n{wrong}\n"));
        let in_a_rule = rule_refused(wrong);
        assert_eq!(in_a_rule, in_the_file, "{wrong}");
    }
    let twice = rule_refused("dim unfocused=10\ndim unfocused=20");
    assert_eq!(twice.len(), 1, "{twice:?}");
}

#[test]
fn a_rule_may_name_a_monitor_and_put_a_window_in_the_middle_or_at_one_edge() {
    let found = rules("monitor \"big\"\nposition center");
    assert_eq!(
        found[0].wanted.place,
        Some(Place::Monitor("big".to_string()))
    );
    assert_eq!(found[0].wanted.position, Some((Edge::Middle, Edge::Middle)));
    let found = rules("position top=5");
    assert_eq!(
        found[0].wanted.position,
        Some((Edge::Middle, Edge::Start(5)))
    );
}

#[test]
fn a_match_line_can_ask_for_the_time_after_login() {
    let found = rules("match app-id=\"a\" at-startup=yes\nexclude at-startup=no\npin yes");
    assert_eq!(found[0].matches[0].at_startup, Some(true));
    assert_eq!(found[0].excludes[0].at_startup, Some(false));
    for wrong in [
        "at-startup=on",
        "at-startup=1",
        "at-startup=yes at-startup=yes",
    ] {
        let errors = rule_refused(&format!("match {wrong}\npin yes"));
        assert!(errors[0].contains("`at-startup=`"), "{errors:?}");
    }
}

#[test]
fn a_match_line_can_ask_for_x11_apps() {
    let found = rules("match title=\"a\" x11=yes\nexclude x11=no\npin yes");
    assert_eq!(found[0].matches[0].x11, Some(true));
    assert_eq!(found[0].excludes[0].x11, Some(false));
    for wrong in ["x11=on", "x11=\"*\"", "x11=yes x11=yes"] {
        let errors = rule_refused(&format!("match {wrong}\npin yes"));
        assert!(errors[0].contains("`x11=`"), "{errors:?}");
    }
}

#[test]
fn programs_to_start_are_read_in_their_order_with_their_arguments() {
    let settings = ok(
        "version 1\nautostart \"waybar\"\nautostart-always \"sh\" \"-c\" \"a b\"\nautostart \"foot\" \"--server\"\n",
    );
    assert_eq!(
        settings.autostart,
        [vec!["waybar"], vec!["foot", "--server"]]
    );
    assert_eq!(settings.autostart_always, [vec!["sh", "-c", "a b"]]);
    for (line, part) in [
        ("autostart", "`autostart` takes a program"),
        ("autostart waybar", "`autostart` takes a program"),
        (
            "autostart-always \"\"",
            "`autostart-always` takes a program",
        ),
        ("autostart \"a\" { }", "takes no block"),
        ("autostart \"a\" once=yes", "has no property `once`"),
    ] {
        let errors = refused(&format!("version 1\n{line}\n"));
        assert!(errors[0].contains(part), "{line}: {errors:?}");
        assert!(errors[0].contains("2:"), "{line}: {errors:?}");
    }
    let many = |count: usize| {
        let half = "autostart \"a\"\nautostart-always \"b\"\n".repeat(count / 2);
        let odd = "autostart \"c\"\n".repeat(count % 2);
        format!("version 1\n{half}{odd}")
    };
    assert_eq!(ok(&many(MAX_AUTOSTART)).autostart.len(), MAX_AUTOSTART / 2);
    let errors = refused(&many(MAX_AUTOSTART + 1));
    assert!(errors[0].contains("more than 64 programs"), "{errors:?}");
}

#[test]
fn rules_stand_in_the_order_of_the_file() {
    let settings = ok("version 1\nrule { float yes; }\nfocus click\nrule { pin yes; }\n");
    let pins: Vec<Option<bool>> = settings.rules.iter().map(|rule| rule.wanted.pin).collect();
    assert_eq!(pins, [None, Some(true)]);
}

#[test]
fn a_rule_with_a_mistake_is_refused_on_its_line() {
    for (lines, line, part) in [
        ("match", 3, "`match` and `exclude` take"),
        (
            "match app-id=mpv\nfloat yes",
            3,
            "`match` and `exclude` take",
        ),
        (
            "match class=\"mpv\"\nfloat yes",
            3,
            "`match` and `exclude` take",
        ),
        (
            "float yes\nexclude app-id=\"a\" app-id=\"b\"",
            4,
            "`match` and `exclude` take",
        ),
        (
            "float yes\nmatch window=popup",
            4,
            "`match` and `exclude` take",
        ),
        ("float maybe", 3, "`float` in a rule takes"),
        ("float yes\nfloat no", 4, "the first time is on line 3"),
        ("size width=800", 3, "`size` takes"),
        ("size width=800 height=\"0%\"", 3, "`size` takes"),
        ("size width=800 height=\"101%\"", 3, "`size` takes"),
        ("size width=800 height=\"+5%\"", 3, "`size` takes"),
        ("size width=0 height=10", 3, "`size` takes"),
        ("size width=1 width=2 height=10", 3, "`size` takes"),
        ("position", 3, "`position` takes"),
        ("position middle", 3, "`position` takes"),
        ("position left=1 right=1", 3, "`position` takes"),
        ("position left=-1", 3, "`position` takes"),
        ("position center left=1", 3, "`position` takes"),
        ("workspace 0", 3, "`workspace` takes"),
        ("workspace 257", 3, "`workspace` takes"),
        ("monitor big", 3, "`monitor` takes"),
        ("workspace 1\nmonitor \"big\"", 4, "a rule gives one place"),
        ("terminal \"foot\"", 3, "not `terminal`"),
        ("match app-id=\"a\"", 2, "says nothing about its windows"),
    ] {
        let errors = rule_refused(lines);
        assert!(
            errors
                .iter()
                .any(|error| error.starts_with(&format!("{line}:")) && error.contains(part)),
            "{lines:?} gave {errors:?}"
        );
    }
    let errors = refused("version 1\nrule \"mpv\" { float yes; }\nrule\n");
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn rules_and_their_lines_are_bounded() {
    let many = |count: usize| format!("version 1\n{}", "rule { float yes; }\n".repeat(count));
    assert_eq!(ok(&many(MAX_RULES)).rules.len(), MAX_RULES);
    assert!(refused(&many(MAX_RULES + 1))[0].contains("more than 256 rules"));
    let lines = |count: usize| format!("float yes\n{}", "match app-id=\"a\"\n".repeat(count));
    assert_eq!(rules(&lines(MAX_RULE_LINES))[0].matches.len(), 32);
    assert!(rule_refused(&lines(MAX_RULE_LINES + 1))[0].contains("more than 32"));
    let long = |bytes: usize| format!("float yes\nmatch title=\"{}\"", "a".repeat(bytes));
    assert_eq!(rules(&long(MAX_PATTERN_BYTES)).len(), 1);
    assert_eq!(rule_refused(&long(MAX_PATTERN_BYTES + 1)).len(), 1);
}

#[test]
fn a_command_is_written_like_the_action_of_a_bind_line() {
    let read = |line: &str| {
        let words: Vec<String> = line.split(' ').map(ToString::to_string).collect();
        action_written(&words)
    };
    for (line, action) in [
        ("workspace 3", Action::Workspace(3)),
        ("workspace next", Action::StepWorkspace(Way::Next)),
        ("workspace previous", Action::StepWorkspace(Way::Previous)),
        ("switch-window next", Action::SwitchWindow(Way::Next)),
        (
            "switch-window previous",
            Action::SwitchWindow(Way::Previous),
        ),
        ("send-to-workspace 256", Action::SendToWorkspace(256)),
        ("focus left", Action::Focus(Dir::Left)),
        ("layout master", Action::Layout(Layout::Master)),
        ("layout scrolling", Action::Layout(Layout::Scrolling)),
        ("next-width", Action::NextWidth),
        ("center-window", Action::CenterWindow),
        ("overview", Action::Overview),
        ("search", Action::Search(None)),
        ("search next", Action::Search(Some(Way::Next))),
        ("search previous", Action::Search(Some(Way::Previous))),
        ("focus-window 12", Action::FocusWindow(12)),
        ("close", Action::Close),
        ("unswallow", Action::Unswallow),
        ("name-workspace", Action::NameWorkspace(String::new())),
        ("name-workspace 5", Action::NameWorkspace("5".to_string())),
        ("mode resize", Action::Mode("resize".to_string())),
        ("mode 2", Action::Mode("2".to_string())),
        ("scratchpad", Action::Scratchpad(String::new())),
        ("scratchpad 2", Action::Scratchpad("2".to_string())),
        (
            "send-to-scratchpad music",
            Action::SendToScratchpad("music".to_string()),
        ),
        (
            "run foot -e 3",
            Action::Run(vec!["foot".to_string(), "-e".to_string(), "3".to_string()]),
        ),
    ] {
        assert_eq!(read(line), Ok(action), "{line}");
    }
    for (line, why) in [
        (
            "focus-window",
            "`focus-window` takes the number of a window",
        ),
        ("focus-window left", "`focus-window` takes the number"),
        ("focus-window -1", "`focus-window` takes the number"),
        ("focus-window 1 2", "`focus-window` takes the number"),
        ("workspace", "`workspace` takes one workspace number"),
        ("workspace 0", "`workspace` takes one workspace number"),
        ("workspace 03", "`workspace` takes one workspace number"),
        ("workspace 3 4", "`workspace` takes one workspace number"),
        ("switch-window", "`switch-window` takes one of the words"),
        (
            "switch-window left",
            "`switch-window` takes one of the words",
        ),
        ("focus north", "`focus` takes one of the words"),
        ("close now", "`close` takes nothing after it"),
        (
            &format!("name-workspace {}", "é".repeat(33)),
            "`name-workspace` takes a name, 1 to 64",
        ),
        (
            "name-workspace a b",
            "`name-workspace` takes a name, 1 to 64",
        ),
        ("scratchpad a b", "`scratchpad` takes nothing, or the name"),
        (
            "layout",
            "`layout` takes one of the words `dwindle`, `master` and `scrolling`",
        ),
        (
            "mode",
            "`mode` takes the name of a mode, as in `mode resize`",
        ),
        ("mode overview", "`mode` does not open the overview"),
        ("search left", "`search` takes nothing, or one of the words"),
        (
            "search next 2",
            "`search` takes nothing, or one of the words",
        ),
        ("run", "`run` takes a program and its arguments, 1 to 64"),
        (
            "dance",
            "bach-wm has no action `dance`; the actions are `run`",
        ),
        ("", "bach-wm has no action ``"),
    ] {
        let said = read(line).unwrap_err();
        assert!(said.starts_with(why), "{line}: {said}");
        assert!(!said.contains("quotes"), "{line}: {said}");
    }
    assert!(
        action_written(&[])
            .unwrap_err()
            .starts_with("an action is one of")
    );
    let long = |bytes| vec!["run".to_string(), "x".repeat(bytes)];
    assert!(action_written(&long(crate::MAX_COMMAND_WORD_BYTES)).is_ok());
    assert!(action_written(&long(crate::MAX_COMMAND_WORD_BYTES + 1)).is_err());
}

#[test]
fn a_shadow_and_a_glow_take_a_size_a_colour_and_a_strength_and_only_a_shadow_moves() {
    let settings =
        ok("version 1\nshadow size=100 color=\"#102030\" strength=0 x=-100 y=100\nglow size=0\n");
    assert_eq!(
        settings.looks.shadow,
        Some(HaloSetting {
            size: Some(100),
            color: Some(0xff10_2030),
            strength: Some(0),
            x: Some(-100),
            y: Some(100),
        })
    );
    assert_eq!(
        settings.looks.glow,
        Some(HaloSetting {
            size: Some(0),
            ..HaloSetting::default()
        })
    );
    for wrong in [
        "shadow",
        "shadow size=101",
        "shadow size=-1",
        "shadow size=2 size=3",
        "shadow x=-101",
        "shadow y=1.5",
        "shadow strength=101",
        "shadow color=\"black\"",
        "glow",
        "glow x=1",
        "glow width=3",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(
            errors[0].starts_with("2:") && errors[0].contains("strength="),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn opacity_and_dim_take_percentages_that_keep_the_window_in_sight() {
    let settings = ok("version 1\nopacity unfocused=10 focused=100\ndim unfocused=90\n");
    assert_eq!(
        settings.looks.opacity,
        Some(OpacitySetting {
            focused: Some(100),
            unfocused: Some(10),
        })
    );
    assert_eq!(settings.looks.dim, Some(90));
    assert_eq!(ok("version 1\ndim unfocused=0\n").looks.dim, Some(0));
    for wrong in [
        "opacity",
        "opacity 90",
        "opacity focused=9",
        "opacity unfocused=101",
        "opacity focused=90 focused=80",
        "opacity other=90",
        "opacity focused=90 { }",
        "dim",
        "dim 15",
        "dim focused=15",
        "dim unfocused=91",
        "dim unfocused=1.5",
        "dim unfocused=1 unfocused=2",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(
            errors[0].starts_with("2:") && errors[0].contains("unfocused="),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn blur_takes_what_lies_behind_and_a_size() {
    let blur = |line: &str| ok(&format!("version 1\n{line}\n")).looks.blur;
    let told = |behind, size| Some(BlurSetting { behind, size });
    assert_eq!(
        blur("blur size=64 behind=wallpaper"),
        told(Some(Behind::Wallpaper), Some(64))
    );
    assert_eq!(
        blur("blur behind=nothing"),
        told(Some(Behind::Nothing), None)
    );
    assert_eq!(
        blur("blur behind=everything size=12"),
        told(Some(Behind::Everything), Some(12))
    );
    assert_eq!(blur("blur size=1"), told(None, Some(1)));
    for wrong in [
        "blur",
        "blur 8",
        "blur wallpaper",
        "blur behind=\"wallpaper\"",
        "blur behind=windows",
        "blur size=0",
        "blur size=65",
        "blur size=8 size=9",
        "blur behind=nothing { }",
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(
            errors[0].starts_with("2:") && errors[0].contains("behind="),
            "{wrong}: {errors:?}"
        );
    }
}

#[test]
fn motion_is_full_reduced_or_off() {
    let motion = |word: &str| ok(&format!("version 1\nmotion {word}\n")).motion;
    assert_eq!(motion("full"), Some(Motion::Full));
    assert_eq!(motion("reduced"), Some(Motion::Reduced));
    assert_eq!(motion("off"), Some(Motion::Off));
    for wrong in ["motion", "motion \"off\"", "motion slow", "motion off { }"] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(errors[0].starts_with("2:"), "{wrong}: {errors:?}");
    }
}

#[test]
fn an_animation_is_a_spring_a_curve_or_off() {
    let moves = |line: &str| {
        ok(&format!("version 1\nanimations {{\n{line}\n}}\n"))
            .animations
            .unwrap()
            .moves
    };
    let spring = |ms, bounce| Some(PaceSetting::Spring { ms, bounce });
    let curve = |ms, ease| Some(PaceSetting::Curve { ms, ease });
    assert_eq!(moves(""), None);
    assert_eq!(moves("move off"), Some(PaceSetting::Off));
    assert_eq!(moves("move spring"), spring(None, None));
    assert_eq!(
        moves("move spring bounce=50 ms=1"),
        spring(Some(1), Some(50))
    );
    assert_eq!(moves("move curve ms=2000"), curve(Some(2000), None));
    for (text, ease) in [
        ("0.05 0.9 0.1 1.05", [50, 900, 100, 1050]),
        ("0 -1 1 2", [0, -1000, 1000, 2000]),
        ("0.001 -0.5 1.000 1.999", [1, -500, 1000, 1999]),
    ] {
        let line = format!("move curve ease=\"{text}\"");
        assert_eq!(moves(&line), curve(None, Some(ease)), "{text}");
    }
}

#[test]
fn an_opening_takes_a_style_and_the_share_it_starts_at() {
    let all = |line: &str| {
        let text = format!("version 1\nanimations {{\n{line}\n}}\n");
        ok(&text).animations.unwrap()
    };
    let spring = Some(PaceSetting::Spring {
        ms: None,
        bounce: None,
    });
    for (line, style, from) in [
        ("open spring", None, None),
        ("open spring style=fade", Some(PopStyle::Fade), None),
        ("open spring from=0", None, Some(0)),
        (
            "open spring from=100 style=pop-in",
            Some(PopStyle::Pop),
            Some(100),
        ),
    ] {
        let open = StyledSetting {
            pace: spring,
            style,
            share: from,
        };
        assert_eq!(all(line).open, open, "{line}");
    }
    let close = StyledSetting {
        pace: spring,
        style: Some(PopStyle::Pop),
        share: Some(7),
    };
    assert_eq!(all("close spring to=7 style=pop-out").close, close);
    assert_eq!(all("close off").close.pace, Some(PaceSetting::Off));
    for wrong in [
        "close spring style=pop-in",
        "close spring from=5",
        "close spring to=101",
        "close spring style=fade to=5",
        "close off style=fade",
    ] {
        let errors = refused(&format!("version 1\nanimations {{\n{wrong}\n}}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
    }
    let errors = refused("version 1\nanimations { close spring style=pop-in; }\n");
    assert!(errors[0].contains("style=pop-out to=80"), "{errors:?}");
    assert_eq!(all("open off").open.pace, Some(PaceSetting::Off));
    assert_eq!(all("fade off").fade, Some(PaceSetting::Off));
    assert_eq!(all("border-color spring").border_color, spring);
    for wrong in [
        "open spring style=wobble",
        "open spring style=\"fade\"",
        "open spring from=101",
        "open spring from=5 from=6",
        "open spring style=fade style=fade",
        "open spring style=fade from=5",
        "open spring from=5 style=fade",
        "open off style=fade",
        "open off from=5",
    ] {
        let errors = refused(&format!("version 1\nanimations {{\n{wrong}\n}}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
        assert!(errors[0].contains("also takes `style=`"), "{errors:?}");
    }
    for wrong in [
        "open",
        "open style=fade spring",
        "open spring style=fade ms=0",
        "fade spring style=fade",
    ] {
        let errors = refused(&format!("version 1\nanimations {{\n{wrong}\n}}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
        assert!(errors[0].contains("move spring ms=300"), "{errors:?}");
    }
}

#[test]
fn a_workspace_slides_or_fades_at_its_own_pace() {
    let all = |text: &str| {
        let text = format!("version 1\nanimations {{\n{text}\n}}\n");
        let settings = read(text.as_bytes()).unwrap();
        settings.animations.unwrap().workspace
    };
    let spring = Some(PaceSetting::Spring {
        ms: Some(400),
        bounce: None,
    });
    for (text, style) in [
        ("workspace spring ms=400", None),
        (
            "workspace spring ms=400 style=slide",
            Some(PassStyle::Slide),
        ),
        ("workspace spring style=fade ms=400", Some(PassStyle::Fade)),
    ] {
        let pace = spring;
        assert_eq!(all(text), PassSetting { pace, style }, "{text}");
    }
    assert_eq!(all("workspace off").pace, Some(PaceSetting::Off));
    for (wrong, says) in [
        ("workspace spring style=pop-in", "style=slide"),
        ("workspace spring style=\"slide\"", "style=slide"),
        ("workspace spring style=fade style=fade", "style=slide"),
        ("workspace off style=fade", "style=slide"),
        ("workspace", "move spring ms=300"),
        ("workspace spring from=5", "move spring ms=300"),
    ] {
        let errors = refused(&format!("version 1\nanimations {{\n{wrong}\n}}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
        assert!(errors[0].contains(says), "{wrong}: {errors:?}");
    }
}

#[test]
fn an_animation_that_is_not_right_is_refused() {
    let mut wrong: Vec<String> = [
        "move",
        "move 300",
        "move \"spring\"",
        "move wobble",
        "move ms=300 spring",
        "move spring curve",
        "move spring ms=0",
        "move spring ms=2001",
        "move spring ms=5 ms=6",
        "move spring bounce=51",
        "move spring ease=\"0 0 1 1\"",
        "move curve bounce=5",
        "move curve ease=0",
        "move off ms=300",
        "move spring { }",
    ]
    .map(String::from)
    .to_vec();
    for ease in [
        "",
        "0 0 1",
        "0 0 1 1 1",
        "0  0 1 1",
        " 0 0 1 1",
        "-0.1 0 1 1",
        "0 0 1.001 1",
        "0 -1.001 1 1",
        "0 0 1 2.001",
        "0 0 1 1.0001",
        "0 0 1 1.",
        "0 0 1 .5",
        "0 0 1 +1",
        "0 0 1 10",
        "a b c d",
    ] {
        wrong.push(format!("move curve ease=\"{ease}\""));
    }
    for wrong in wrong {
        let errors = refused(&format!("version 1\nanimations {{\n{wrong}\n}}\n"));
        assert_eq!(errors.len(), 1, "{wrong}: {errors:?}");
        assert!(
            errors[0].starts_with("3:") && errors[0].contains("move spring ms=300"),
            "{wrong}: {errors:?}"
        );
    }
    for (wrong, says) in [
        ("animations", "takes a block"),
        ("animations 1 { }", "takes a block"),
        (
            "animations { wobble off; }",
            "holds `move`, `open`, `close`, `fade`, `border-color` and `workspace`, not `wobble`",
        ),
        ("animations { move off; move off; }", "`move` is set twice"),
        (
            "animations { }\nanimations { }",
            "`animations` is set twice",
        ),
    ] {
        let errors = refused(&format!("version 1\n{wrong}\n"));
        assert!(errors[0].contains(says), "{wrong}: {errors:?}");
    }
}

#[test]
fn every_scratchpad_program_without_a_rule_is_told_in_the_order_of_the_lines() {
    let errors =
        refused("version 1\nscratchpad \"z\" \"kitty\"\nscratchpad \"a\" \"kitty\"\ngaps 3\n");
    assert_eq!(errors.len(), 3, "{errors:?}");
    for name in ["`z`", "`a`"] {
        assert!(
            errors.iter().any(|error| error.contains(name)),
            "{errors:?}"
        );
    }
    let place = |name| errors.iter().position(|error| error.contains(name));
    assert!(place("`z`") < place("`a`"));
}

#[test]
fn a_scratchpad_program_needs_a_rule_that_a_main_window_can_fit() {
    let with = |rule: &str| {
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  {rule}\n  scratchpad \"term\"\n}}\n"
        )
    };
    for never in [
        "match window=dialog",
        "match app-id=\"a\" window=dialog\n  match title=\"b\" window=dialog",
        "match app-id=\"a\"\n  exclude window=main",
        "match app-id=\"a\"\n  exclude title=\"*\"",
        "match app-id=\"a\"\n  exclude app-id=\"a\" window=main",
        "match app-id=\"a\"\n  match window=dialog\n  exclude app-id=\"a\"",
    ] {
        let errors = refused(&with(never));
        assert!(
            errors.len() == 1 && errors[0].contains("no rule leaves a window"),
            "{never}: {errors:?}"
        );
    }
    for fits in [
        "match app-id=\"a\"",
        "match window=dialog\n  match window=main",
        "match app-id=\"a\"\n  exclude window=dialog",
        "match app-id=\"a\"\n  exclude app-id=\"\"",
        "match app-id=\"a\"\n  match app-id=\"b\"\n  exclude app-id=\"a\"",
        "match app-id=\"a\"\n  exclude title=\"b*\"",
    ] {
        ok(&with(fits));
    }
}

#[test]
fn a_later_rule_that_always_wins_leaves_nothing_in_the_scratchpad() {
    let with = |rule: &str, later: &str| {
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  {rule}\n  scratchpad \"term\"\n}}\nrule {{\n  {later}\n}}\n"
        )
    };
    let pad = "match app-id=\"a\"";
    for wins in [
        "workspace 4",
        "scratchpad",
        "match app-id=\"*\"\n  workspace 4",
        "match app-id=\"a\"\n  workspace 4",
        "exclude window=dialog\n  workspace 4",
    ] {
        let errors = refused(&with(pad, wins));
        assert!(
            errors.len() == 1 && errors[0].contains("no rule leaves a window"),
            "{wins}: {errors:?}"
        );
    }
    for leaves in [
        "pin yes",
        "match window=dialog\n  workspace 4",
        "match app-id=\"b\"\n  workspace 4",
        "match title=\"b\"\n  workspace 4",
        "exclude app-id=\"a\"\n  workspace 4",
    ] {
        ok(&with(pad, leaves));
    }
}

#[test]
fn an_exclusion_that_no_window_of_the_scratchpad_meets_saves_nothing() {
    let with = |rule: &str, later: &str| {
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  {rule}\n  scratchpad \"term\"\n}}\nrule {{\n  {later}\n  workspace 4\n}}\n"
        )
    };
    let native = "match app-id=\"a\" x11=no";
    let but_x11 = "match app-id=\"a\"\n  exclude x11=yes";
    let skipped = "match app-id=\"a\"\n  exclude app-id=\"a\" title=\"skip\"";
    for (rule, later) in [
        (native, "match app-id=\"a\"\n  exclude x11=yes"),
        (native, "match app-id=\"a\"\n  exclude app-id=\"b\""),
        (but_x11, native),
        (but_x11, "exclude x11=yes at-startup=yes"),
        ("match app-id=\"a\" at-startup=yes", "exclude at-startup=no"),
        (skipped, "match app-id=\"a\"\n  exclude title=\"skip\""),
        (skipped, "exclude title=\"skip\""),
        (
            skipped,
            "match app-id=\"a\"\n  exclude title=\"skip\" x11=yes",
        ),
    ] {
        let errors = refused(&with(rule, later));
        assert!(
            errors.len() == 1 && errors[0].contains("no rule leaves a window"),
            "{rule} / {later}: {errors:?}"
        );
    }
    for (rule, later) in [
        (native, "match app-id=\"a\"\n  exclude x11=no"),
        (native, "match app-id=\"a\"\n  exclude app-id=\"a*\""),
        (native, "match app-id=\"a\"\n  exclude title=\"b\""),
        ("match app-id=\"a\"", native),
        (but_x11, "match app-id=\"a\" x11=yes"),
        ("match app-id=\"a\"\n  exclude title=\"b\" x11=yes", native),
        (skipped, "match app-id=\"a\"\n  exclude title=\"other\""),
        (skipped, "match app-id=\"a\"\n  exclude title=\"skip*\""),
        (
            "match app-id=\"a\"\n  exclude title=\"skip\" x11=yes",
            "exclude title=\"skip\"",
        ),
    ] {
        ok(&with(rule, later));
    }
}

#[test]
fn later_rules_that_take_all_windows_together_leave_nothing_in_the_scratchpad() {
    let with = |later: &[&str]| {
        let later: Vec<String> = later
            .iter()
            .map(|rule| format!("rule {{\n  {rule}\n  workspace 4\n}}\n"))
            .collect();
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  match app-id=\"a\"\n  scratchpad \"term\"\n}}\n{}",
            later.concat()
        )
    };
    let special = "match app-id=\"a\" title=\"special\"";
    let others = "match app-id=\"a\"\n  exclude title=\"special\"";
    let native = "match x11=no";
    let x11 = "match app-id=\"a\" x11=yes";
    for later in [
        vec![special, others],
        vec![others, special],
        vec![native, x11],
        vec![others, "match title=\"special\" x11=yes", native],
    ] {
        let errors = refused(&with(&later));
        assert!(
            errors.len() == 1 && errors[0].contains("no rule leaves a window"),
            "{later:?}: {errors:?}"
        );
    }
    for later in [
        vec![others],
        vec![others, "match app-id=\"a\" title=\"other\""],
        vec![others, "match title=\"special\" x11=yes"],
        vec![x11, "match x11=no at-startup=yes"],
    ] {
        ok(&with(&later));
    }
}

#[test]
fn the_search_for_a_window_that_stays_in_the_scratchpad_has_an_end() {
    let with = |rules: usize| {
        let later: String = (0..rules)
            .map(|n| {
                format!(
                    "rule {{\n  match app-id=\"a{n}*\" title=\"b{n}*\"\n  exclude app-id=\"c{n}*\"\n  workspace 4\n}}\n"
                )
            })
            .collect();
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  match app-id=\"a\"\n  scratchpad \"term\"\n}}\n{later}rule {{\n  workspace 5\n}}\n"
        )
    };
    assert_eq!(refused(&with(3)).len(), 1);
    ok(&with(8));
    ok(&with(200));
}

#[test]
fn exclusions_that_leave_no_kind_of_window_count_in_any_order() {
    let lines = [
        "exclude x11=yes at-startup=yes",
        "exclude x11=yes at-startup=no",
        "exclude x11=no",
    ];
    let with = |order: &[usize]| {
        let not: Vec<&str> = order.iter().map(|at| lines[*at]).collect();
        format!(
            "version 1\nscratchpad \"term\" \"kitty\"\nrule {{\n  match app-id=\"pad\"\n  {}\n  scratchpad \"term\"\n}}\n",
            not.join("\n  ")
        )
    };
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let errors = refused(&with(&order));
        assert!(errors.len() == 1 && errors[0].contains("no rule leaves a window"));
    }
    for order in [[0, 1], [1, 2], [0, 2]] {
        ok(&with(&order));
    }
}

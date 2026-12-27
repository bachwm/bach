use super::*;

use bach_config::wm::{
    Action, Dir, Edge, Layout, Length, Looks, Match, PassStyle, Place, Rule, Wanted,
};
use bach_wm_model::keys::{Act, Drag, LOGO, SHIFT};
use bach_wm_model::{Border, Halo, Opacity, Shade, ToastPlace};

fn terminal() -> Vec<String> {
    vec!["kitty".to_string()]
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bach-wm-config-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn loaded(file: &Path, usual: Option<&Usual>, terminal: Vec<String>) -> (Settings, Standing) {
    load(Some((file, &bach_file::read(file))), usual, terminal)
}

fn from(text: &str) -> Result<Settings, Vec<String>> {
    from_bytes(text.as_bytes(), terminal())
        .map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

fn action(settings: &Settings, mode: &str, keysym: u32, modifiers: u32) -> Option<Action> {
    settings
        .bindings
        .keys()
        .find(|(_, at, key)| *at == mode && key.keysym == keysym && key.modifiers == modifiers)
        .and_then(|(_, _, key)| match &key.action {
            Act::Named(action) => Some(action.clone()),
            _ => None,
        })
}

fn refused_at_start(standing: Standing) -> Vec<String> {
    match standing.how {
        How::Refused {
            kept: false,
            problems,
        } => problems,
        how => vec![format!("not refused at the start: {how:?}")],
    }
}

#[test]
fn no_file_means_the_built_in_settings() {
    let dir = scratch("none");
    let file = dir.join("wm.kdl");
    let (settings, standing) = loaded(&file, None, terminal());
    assert_eq!(standing.how, How::BuiltIn);
    assert_eq!(standing.file, Some(file));
    assert_eq!(settings, Settings::i3(terminal()));
}

#[test]
fn what_tells_the_layout_reaches_the_model_and_can_be_switched_off() {
    let given = |written: &str| {
        let settings = from(&format!("version 1\n{written}")).unwrap();
        (settings.overview_layouts, settings.toast)
    };
    let usual = (Some(Showing::Both), Some(Toast::USUAL));
    assert_eq!(given(""), usual);
    assert_eq!(
        given("overview-layouts off\nlayout-toast off\n"),
        (None, None)
    );
    let toast = Toast {
        show: Showing::Name,
        all: true,
        at: ToastPlace::Center,
        ms: 800,
    };
    assert_eq!(
        given("overview-layouts picture\nlayout-toast show=name all=yes at=center ms=800\n"),
        (Some(Showing::Picture), Some(toast))
    );
    let longer = Toast {
        ms: 2000,
        ..Toast::USUAL
    };
    assert_eq!(given("layout-toast ms=2000\n"), (usual.0, Some(longer)));
}

#[test]
fn the_fingers_of_the_swipes_reach_the_model() {
    for (written, wanted) in [
        ("", [Some(3), Some(4)]),
        ("workspace-swipe 4\n", [Some(4), Some(3)]),
        ("workspace-swipe off\n", [None, Some(4)]),
        ("overview-swipe 3\n", [Some(4), Some(3)]),
        ("overview-swipe off\n", [Some(3), None]),
        ("workspace-swipe 4\noverview-swipe 3\n", [Some(4), Some(3)]),
        ("workspace-swipe off\noverview-swipe off\n", [None, None]),
    ] {
        let settings = from(&format!("version 1\n{written}")).unwrap();
        assert_eq!(
            [settings.workspace_swipe, settings.overview_swipe],
            wanted,
            "{written}"
        );
    }
}

#[test]
fn the_layout_of_a_workspace_and_the_width_key_reach_the_model() {
    let settings = from(
        "version 1\nlayout master\nworkspaces 17 18 monitor=\"laptop\" layout=scrolling\nworkspaces 3 layout=dwindle\nkeys { bind \"Mod+x\" next-width; }\n",
    )
    .unwrap();
    let layouts = [
        (3, Layout::Dwindle),
        (17, Layout::Scrolling),
        (18, Layout::Scrolling),
    ];
    assert_eq!(settings.layouts, layouts.into());
    assert_eq!(settings.layout, Layout::Master);
    assert_eq!(settings.ties.len(), 2);
    assert_eq!(
        action(&settings, "default", u32::from('x'), LOGO),
        Some(Action::NextWidth)
    );
}

#[test]
fn ties_and_the_way_back_reach_the_model() {
    let settings = from(
        "version 1\nworkspaces 1 2 monitor=\"big\"\nback-and-forth yes\nkeys {\n  bind \"Mod+b\" previous-workspace\n}\n",
    )
    .unwrap();
    let big = "big".to_string();
    assert_eq!(settings.ties, [(1, big.clone()), (2, big)].into());
    assert!(settings.back_and_forth);
    for key in [u32::from('b'), bach_wm_model::keys::KEY_TAB] {
        assert_eq!(
            action(&settings, "default", key, LOGO),
            Some(Action::PreviousWorkspace)
        );
    }
}

#[test]
fn a_scratchpad_with_a_name_reaches_the_model() {
    let settings = from(
        "version 1\nkeys {\n  bind \"Mod+b\" scratchpad \"music\"\n  bind \"Mod+n\" send-to-scratchpad \"music\"\n}\n",
    )
    .unwrap();
    let music = "music".to_string();
    assert_eq!(
        action(&settings, "default", u32::from('b'), LOGO),
        Some(Action::Scratchpad(music.clone()))
    );
    assert_eq!(
        action(&settings, "default", u32::from('n'), LOGO),
        Some(Action::SendToScratchpad(music))
    );
}

#[test]
fn keys_change_the_defaults_with_mod_as_the_modifier() {
    let settings = from(
        "version 1\nmodifier alt\nkeys {\n  bind \"Mod+h\" focus left\n  bind \"Mod+j\" focus down\n  unbind \"Mod+e\"\n}\n",
    );
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => panic!("{problems:?}"),
    };
    let alt = bach_config::wm::ALT;
    assert_eq!(
        action(&settings, "default", u32::from('h'), alt),
        Some(Action::Focus(Dir::Left))
    );
    assert_eq!(
        action(&settings, "default", u32::from('j'), alt),
        Some(Action::Focus(Dir::Down))
    );
    assert_eq!(action(&settings, "default", u32::from('e'), alt), None);
    assert_eq!(
        action(&settings, "default", u32::from('q'), alt | SHIFT),
        Some(Action::Close)
    );
    assert_eq!(
        action(&settings, "default", u32::from('q'), LOGO | SHIFT),
        None
    );
    assert!(
        settings
            .bindings
            .buttons()
            .iter()
            .all(|button| button.drag == Drag::Pick || button.modifiers == alt)
    );
}

#[test]
fn no_default_keys_leaves_only_the_file_s() {
    let settings = from(
        "version 1\nno-default-keys\nterminal \"foot\"\nkeys { bind \"Super+Return\" run \"foot\"; }\n",
    );
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => panic!("{problems:?}"),
    };
    let bindings = &settings.bindings;
    let ours = bindings
        .keys()
        .filter(|(id, ..)| !bindings.is_of_overview(*id));
    assert_eq!(ours.count(), 1);
}

#[test]
fn gaps_and_focus_are_taken() {
    let settings = from("version 1\ngaps outer=0\nfocus click\n");
    assert!(matches!(
        settings,
        Ok(Settings {
            gaps_inner: 5,
            gaps_outer: 0,
            focus_follows_mouse: false,
            ..
        })
    ));
}

#[test]
fn a_border_takes_what_the_file_gives_and_i3_s_for_the_rest() {
    let settings = from("version 1\nborder width=4 other=\"#102030\"\n");
    assert_eq!(
        settings.map(|settings| settings.look.border),
        Ok(Border {
            width: 4,
            focused: Shade::plain(0xff4c_7899),
            other: Shade::plain(0xff10_2030),
            angle: 45,
        })
    );
}

#[test]
fn a_border_fades_to_the_second_colour_the_file_gives() {
    let settings = from(
        "version 1\nborder focused=\"#102030\" focused-to=\"#405060\" other-to=\"#708090\" angle=90\n",
    );
    assert_eq!(
        settings.map(|settings| settings.look.border),
        Ok(Border {
            width: 2,
            focused: Shade {
                from: 0xff10_2030,
                to: 0xff40_5060,
            },
            other: Shade {
                from: 0xff33_3333,
                to: 0xff70_8090,
            },
            angle: 90,
        })
    );
}

#[test]
fn corners_take_what_the_file_gives_and_a_radius_of_8_without_it() {
    let radius = |text: &str| from(text).map(|settings| settings.look.corners);
    assert_eq!(radius("version 1\n"), Ok(8));
    assert_eq!(radius("version 1\ncorners radius=0\n"), Ok(0));
    assert_eq!(radius("version 1\ncorners radius=20\n"), Ok(20));
}

#[test]
fn the_terminal_setting_is_the_terminal_key_s() {
    let settings = from("version 1\nterminal \"foot\" \"-e\" \"fish\"\n");
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => panic!("{problems:?}"),
    };
    assert_eq!(
        action(&settings, "default", 0xff0d, LOGO),
        Some(Action::Run(vec![
            "foot".to_string(),
            "-e".to_string(),
            "fish".to_string()
        ]))
    );
}

#[test]
fn a_mode_with_no_way_back_and_an_unknown_unbind_are_refused_where_they_stand() {
    let problems =
        from("version 1\nmode \"move\" { bind \"h\" move left; }\nkeys { unbind \"Mod+F5\"; }\n")
            .err()
            .unwrap_or_default();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].starts_with("2:1:") && problems[0].contains("`move`"),
        "{problems:?}"
    );
    assert!(
        problems[1].starts_with("3:8:") && problems[1].contains("unbind"),
        "{problems:?}"
    );
}

#[test]
fn an_empty_mode_block_makes_a_mode_that_must_lead_back() {
    let problems = from("version 1\nmode \"move\" {}\n")
        .err()
        .unwrap_or_default();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("2:1:"), "{problems:?}");
    let settings = from("version 1\nmode \"resize\" { bind \"q\" mode \"default\"; }\n");
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => panic!("{problems:?}"),
    };
    assert_eq!(
        action(&settings, "resize", 0xff1b, 0),
        Some(Action::Mode("default".to_string()))
    );
}

#[test]
fn keys_to_missing_modes_are_all_told_at_their_lines() {
    let problems = from(
        "version 1\nkeys {\n  bind \"Mod+F1\" mode \"one\"\n  bind \"Mod+F2\" mode \"two\"\n}\n",
    )
    .err()
    .unwrap_or_default();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].starts_with("3:3:") && problems[0].contains("`one`"),
        "{problems:?}"
    );
    assert!(
        problems[1].starts_with("4:3:") && problems[1].contains("`two`"),
        "{problems:?}"
    );
}

#[test]
fn at_most_32_problems_are_told() {
    let mut text = String::from("version 1\nno-default-keys\nkeys {\n");
    for n in 1..=24 {
        text.push_str(&format!(
            "  unbind \"Mod+F{n}\"\n  unbind \"Mod+Shift+F{n}\"\n"
        ));
    }
    text.push_str("}\n");
    let problems = from(&text).err().unwrap_or_default();
    assert_eq!(problems.len(), bach_config::MAX_ERRORS, "{problems:?}");
}

#[test]
fn a_broken_file_starts_bach_wm_with_the_built_in_settings_and_says_where() {
    let dir = scratch("broken");
    let file = dir.join("wm.kdl");
    let _ = std::fs::write(&file, "version 1\nmodifier hyper\n");
    let (settings, standing) = loaded(&file, None, terminal());
    assert_eq!(settings, Settings::i3(terminal()));
    let problems = refused_at_start(standing);
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with(&format!("{}:2:", file.display())),
        "{problems:?}"
    );
}

#[test]
fn the_default_counts_whole_where_the_own_file_is_missing_or_broken() {
    let dir = scratch("default");
    let file = dir.join("wm.kdl");
    let usual = |text: &str| Usual {
        file: PathBuf::from("/etc/xdg/bach/wm.kdl"),
        bytes: text.as_bytes().to_vec(),
    };
    let fine = usual("version 1\ngaps inner=3\n");
    let broken = usual("version 1\ngaps inner=900\n");
    let of = |usual: &Usual| {
        let (settings, standing) = loaded(&file, Some(usual), terminal());
        (settings.gaps_inner, standing.usual, standing.how)
    };
    let own = i32::try_from(GAPS_INNER).unwrap();
    assert_eq!(of(&fine), (3, Some(fine.file.clone()), How::Usual));
    let (gaps, named, how) = of(&broken);
    assert_eq!((gaps, named), (own, None));
    let problems = match how {
        How::UsualRefused { problems } => problems,
        how => panic!("{how:?}"),
    };
    assert!(
        problems[0].starts_with("/etc/xdg/bach/wm.kdl:2:"),
        "{problems:?}"
    );

    std::fs::write(&file, "version 1\nmodifier hyper\n").unwrap();
    let (gaps, named, how) = of(&fine);
    assert_eq!((gaps, named), (3, Some(fine.file.clone())));
    assert!(matches!(how, How::Refused { kept: false, problems } if problems.len() == 1));
    let (gaps, named, how) = of(&broken);
    assert_eq!((gaps, named), (own, None));
    assert!(matches!(how, How::Refused { kept: false, problems } if problems.len() == 2));

    std::fs::write(&file, "version 1\ngaps outer=1\n").unwrap();
    assert_eq!(of(&fine), (own, None, How::Read));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_too_large_is_refused() {
    let dir = scratch("large");
    let file = dir.join("wm.kdl");
    let mut text = String::from("version 1\n");
    while text.len() <= bach_config::MAX_BYTES {
        text.push_str("// filler line\n");
    }
    let _ = std::fs::write(&file, text);
    let (_, standing) = loaded(&file, None, terminal());
    let problems = refused_at_start(standing);
    assert!(
        problems.iter().any(|problem| problem.contains("larger")),
        "{problems:?}"
    );
}

#[test]
fn mistakes_in_the_settings_and_in_the_keys_are_told_together() {
    let problems = from("version 1\ngaps outer=201\nkeys { unbind \"Mod+F5\"; }\n")
        .err()
        .unwrap_or_default();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("2:"), "{problems:?}");
    assert!(problems[1].starts_with("3:"), "{problems:?}");
}

#[test]
fn a_mode_left_only_by_a_key_bach_keeps_is_refused() {
    let problems = from(
        "version 1\nkeys { bind \"Mod+m\" mode \"move\"; }\nmode \"move\" { bind \"Ctrl+Alt+F2\" mode \"default\"; }\n",
    )
    .err()
    .unwrap_or_default();
    assert!(
        problems
            .iter()
            .any(|problem| problem.starts_with("3:") && problem.contains("console")),
        "{problems:?}"
    );
    let fine = from(
        "version 1\nkeys { bind \"Mod+m\" mode \"move\"; }\nmode \"move\" { bind \"Escape\" mode \"default\"; }\n",
    );
    assert!(fine.is_ok(), "{fine:?}");
}

#[test]
fn the_layout_setting_is_the_layout_of_new_workspaces() {
    let settings = from("version 1\nlayout master\nkeys { bind \"Mod+m\" swap-master; }\n");
    let settings = match settings {
        Ok(settings) => settings,
        Err(problems) => panic!("{problems:?}"),
    };
    assert_eq!(settings.layout, Layout::Master);
    assert_eq!(
        action(&settings, "default", u32::from('m'), LOGO),
        Some(Action::SwapMaster)
    );
    assert_eq!(
        from("version 1\n").map(|settings| settings.layout),
        Ok(Layout::Dwindle)
    );
}

#[test]
fn the_keys_of_two_full_files_fit_into_what_bach_allows() {
    let mut text = String::from("version 1\n");
    for mode in 0..10 {
        text.push_str(&format!("mode \"m{mode}\" {{\n"));
        text.push_str("  bind \"Escape\" mode \"default\"\n");
        for key in 1..=13 {
            for held in ["", "Mod+", "Shift+"] {
                text.push_str(&format!("  bind \"{held}F{key}\" workspace {key}\n"));
            }
        }
        text.push_str("}\n");
    }
    assert_eq!(text.matches("bind").count(), bach_config::wm::MAX_KEY_LINES);
    let bindings = from(&text).unwrap().bindings;
    let made = bindings.keys().count() + bindings.buttons().len();
    assert!(made > bach_config::wm::MAX_KEY_LINES);
    assert!(made * 2 <= 1024, "{made}");
}

#[test]
fn what_is_no_file_is_not_waited_for() {
    let dir = scratch("no-file");
    let (settings, standing) = loaded(&dir, None, terminal());
    assert_eq!(settings, Settings::i3(terminal()));
    let problems = refused_at_start(standing);
    assert_eq!(
        problems,
        [format!(
            "{}: cannot be read: it is not a file",
            dir.display()
        )]
    );
}

#[test]
fn rules_reach_the_model_in_their_order() {
    let settings = from(
        "version 1\nrule {\n  match app-id=\"mpv\" title=\"a*\" window=dialog x11=no at-startup=yes\n  exclude title=\"b\"\n  float yes\n  size width=800 height=\"50%\"\n  position right=20 top=5\n  remember yes\n  swallow yes\n  swallowed no\n  workspace 3\n  fullscreen no\n  maximize yes\n  pin no\n  focus no\n}\nrule {\n  monitor \"big\"\n  position center\n}\n",
    )
    .unwrap();
    let first = Rule {
        line: 2,
        matches: vec![Match {
            app_id: Some("mpv".to_string()),
            title: Some("a*".to_string()),
            dialog: Some(true),
            x11: Some(false),
            at_startup: Some(true),
        }],
        excludes: vec![Match {
            title: Some("b".to_string()),
            ..Match::default()
        }],
        wanted: Wanted {
            float: Some(true),
            size: Some((Length::Units(800), Length::Percent(50))),
            position: Some((Edge::End(20), Edge::Start(5))),
            place: Some(Place::Workspace(3)),
            fullscreen: Some(false),
            maximize: Some(true),
            pin: Some(false),
            focus: Some(false),
            remember: Some(true),
            swallow: Some(true),
            swallowed: Some(false),
        },
        looks: Looks::default(),
    };
    let second = Rule {
        line: 17,
        wanted: Wanted {
            position: Some((Edge::Middle, Edge::Middle)),
            place: Some(Place::Monitor("big".to_string())),
            ..Wanted::default()
        },
        ..Rule::default()
    };
    assert_eq!(settings.rules, [first, second]);
}

#[test]
fn a_shadow_and_a_glow_are_off_without_a_line_and_take_the_usual_for_what_it_leaves_out() {
    let halos = |text: &str| from(text).map(|settings| (settings.look.shadow, settings.look.glow));
    let off = Halo::default();
    assert_eq!(halos("version 1\n"), Ok((off, off)));
    assert_eq!(
        halos("version 1\nshadow size=20\nglow strength=100\n"),
        Ok((
            Halo {
                size: 20,
                color: 0x6600_0000,
                x: 0,
                y: 4,
            },
            Halo {
                size: 12,
                color: 0xff4c_7899,
                x: 0,
                y: 0,
            }
        ))
    );
    assert_eq!(
        halos("version 1\nshadow size=0 y=9\nglow size=3 color=\"#102030\" strength=0\n"),
        Ok((
            off,
            Halo {
                size: 3,
                color: 0x0010_2030,
                x: 0,
                y: 0,
            }
        ))
    );
}

#[test]
fn windows_are_whole_and_bright_unless_the_file_says_otherwise() {
    let looks =
        |text: &str| from(text).map(|settings| (settings.look.opacity, settings.look.dimming));
    assert_eq!(looks("version 1\n"), Ok((Opacity::default(), 0)));
    let see_through = Opacity {
        focused: 100,
        other: 95,
    };
    assert_eq!(
        looks("version 1\nopacity unfocused=95\ndim unfocused=15\n"),
        Ok((see_through, 15))
    );
}

#[test]
fn windows_move_like_springs_unless_the_file_says_otherwise() {
    use bach_wm_model::Motion;
    let read = |text: &str| {
        let settings = from(&format!("version 1\n{text}\n")).unwrap();
        (settings.motion, settings.animations)
    };
    let usual = Animations::USUAL;
    assert_eq!(read(""), (Motion::Full, usual));
    assert_eq!(read("motion full\nanimations { }"), (Motion::Full, usual));
    assert_eq!(read("motion reduced"), (Motion::Reduced, usual));
    assert_eq!(read("motion off"), (Motion::Off, usual));
    let spring = |ms, bounce| Some(Pace::Spring { ms, bounce });
    let animations = |text: &str| read(&format!("animations {{ {text}; }}")).1;
    let moves = |moves| Animations { moves, ..usual };
    assert_eq!(animations("move off"), moves(None));
    assert_eq!(animations("move spring ms=90"), moves(spring(90, 10)));
    let curve = Some(Pace::Curve {
        ms: 300,
        ease: Pace::EASE,
    });
    assert_eq!(animations("move curve"), moves(curve));
    let open = |open, opens| Animations {
        open,
        opens,
        ..usual
    };
    let pops = |share| Style::Pop { share };
    assert_eq!(animations("open off"), open(None, pops(80)));
    assert_eq!(
        animations("open spring style=fade"),
        open(spring(300, 10), Style::Fade)
    );
    assert_eq!(
        animations("open spring bounce=0 from=50"),
        open(spring(300, 0), pops(50))
    );
    let close = |close, closes| Animations {
        close,
        closes,
        ..usual
    };
    assert_eq!(animations("close off"), close(None, pops(80)));
    assert_eq!(
        animations("close spring style=fade"),
        close(spring(300, 0), Style::Fade)
    );
    assert_eq!(
        animations("close spring bounce=5 to=50"),
        close(spring(300, 5), pops(50))
    );
    let passes = |workspace, passes| Animations {
        workspace,
        passes,
        ..usual
    };
    assert_eq!(animations("workspace off"), passes(None, PassStyle::Slide));
    assert_eq!(
        animations("workspace spring ms=400 bounce=5"),
        passes(spring(400, 5), PassStyle::Slide)
    );
    assert_eq!(
        animations("workspace spring bounce=0 style=fade"),
        passes(spring(300, 0), PassStyle::Fade)
    );
    let fade = spring(300, 5);
    assert_eq!(
        animations("fade spring bounce=5"),
        Animations { fade, ..usual }
    );
    let border_color = spring(500, 5);
    assert_eq!(
        animations("border-color spring bounce=5"),
        Animations {
            border_color,
            ..usual
        }
    );
}

#[test]
fn the_wallpaper_is_blurred_behind_windows_unless_the_file_says_nothing_is() {
    let blur = |text: &str| from(text).map(|settings| settings.look.blur);
    assert_eq!(blur("version 1\n"), Ok(8));
    assert_eq!(blur("version 1\nblur behind=wallpaper\n"), Ok(8));
    assert_eq!(blur("version 1\nblur size=20\n"), Ok(20));
    assert_eq!(blur("version 1\nblur behind=nothing size=20\n"), Ok(0));
}

#[test]
fn a_rule_changes_only_the_part_of_the_blur_it_names() {
    let blur = |whole: &str, rule: &str| {
        let settings = from(&format!("version 1\n{whole}\nrule {{\n  {rule}\n}}\n")).unwrap();
        let look = rules::over(&settings.rules[0].looks, settings.look(), Halo::GLOW);
        (look.blur, look.real_blur)
    };
    assert_eq!(blur("blur size=20", "dim unfocused=5"), (20, false));
    assert_eq!(blur("blur size=20", "blur behind=nothing"), (0, false));
    assert_eq!(blur("blur size=20", "blur behind=wallpaper"), (20, false));
    assert_eq!(blur("blur size=20", "blur behind=everything"), (20, true));
    assert_eq!(blur("blur size=20", "blur size=30"), (30, false));
    let real = "blur behind=everything size=20";
    assert_eq!(blur(real, "dim unfocused=5"), (20, true));
    assert_eq!(blur(real, "blur size=30"), (30, true));
    assert_eq!(blur(real, "blur behind=wallpaper"), (20, false));
    assert_eq!(blur(real, "blur behind=nothing"), (0, false));
    let none = "blur behind=nothing";
    assert_eq!(blur(none, "dim unfocused=5"), (0, false));
    assert_eq!(blur(none, "blur behind=wallpaper"), (8, false));
    assert_eq!(blur(none, "blur behind=everything"), (8, true));
    assert_eq!(blur(none, "blur size=30"), (30, false));
}

#[test]
fn a_theme_colours_only_what_the_file_leaves_open() {
    let worn = |text: &str, colours| {
        let mut settings = from(&format!("version 1\n{text}\n")).unwrap();
        settings.wears(dress(colours));
        settings
    };
    let (dark, light) = (bach_theme::BUILT_IN.dark, bach_theme::BUILT_IN.light);
    let fades = Shade {
        from: 0xff2f_f0a8,
        to: 0xff9a_86ff,
    };
    let bare = worn("border width=3", dark).look.border;
    assert_eq!((bare.width, bare.angle), (3, 45));
    assert_eq!(
        (bare.focused, bare.other),
        (fades, Shade::plain(0xff19_1f2e))
    );
    let named = "border focused=\"#112233\"";
    for colours in [dark, light] {
        let border = worn(named, colours).look.border;
        assert_eq!(border.focused, Shade::plain(0xff11_2233));
        assert_eq!(border.other, dress(colours).other);
    }
    assert_eq!(worn("", light).look.glow, Halo::NONE);
    assert_eq!(worn("glow size=20", light).look.glow.color, 0x994c_c0b4);
    assert_eq!(
        worn("glow color=\"#112233\"", light).look.glow.color,
        0x9911_2233
    );
    let mut twice = worn(named, dark);
    twice.wears(dress(light));
    assert_eq!(twice, worn(named, light));
    let ruled = worn(
        "rule {\n  glow strength=100\n  border other=\"#445566\"\n}",
        light,
    );
    let look = rules::over(&ruled.rules[0].looks, ruled.look(), ruled.usual_glow);
    assert_eq!(look.glow.color, 0xff4c_c0b4);
    assert_eq!(look.border.focused, dress(light).focused);
    assert_eq!(look.border.other, Shade::plain(0xff44_5566));
}

#[test]
fn a_look_means_the_same_in_a_rule_as_in_the_whole_file() {
    let looks = "border width=4 focused=\"#ff0000\" other=\"#0000ff\" other-to=\"#00ff00\" angle=90\ncorners radius=3\nshadow size=30 strength=50 x=-2\nglow color=\"#102030\"\nopacity focused=95 unfocused=80\ndim unfocused=25\nblur behind=everything size=20";
    let whole = from(&format!("version 1\n{looks}\n")).unwrap();
    let ruled = from(&format!("version 1\nrule {{\n{looks}\n}}\n")).unwrap();
    assert_eq!(ruled.look(), Look::I3);
    assert_eq!(
        rules::over(&ruled.rules[0].looks, ruled.look(), Halo::GLOW),
        whole.look()
    );
    let look = whole.look();
    assert_eq!(look.border.width, 4);
    let blue = Shade {
        from: 0xff00_00ff,
        to: 0xff00_ff00,
    };
    assert_eq!((look.border.other, look.border.angle), (blue, 90));
    assert_eq!((look.corners, look.dimming), (3, 25));
    assert_eq!((look.blur, look.real_blur), (20, true));
    let shadow = Halo {
        size: 30,
        color: 0x8000_0000,
        x: -2,
        y: 4,
    };
    assert_eq!(look.shadow, shadow);
    let glow = Halo {
        color: 0x9910_2030,
        ..Halo::GLOW
    };
    assert_eq!(look.glow, glow);
    let opacity = Opacity {
        focused: 95,
        other: 80,
    };
    assert_eq!(look.opacity, opacity);
}

#[test]
fn keys_inside_the_overview_are_added_taken_away_and_checked() {
    let settings =
        from("version 1\nmode \"overview\" {\n  bind \"slash\" search\n  unbind \"Left\"\n}\n")
            .unwrap();
    let slash = action(&settings, "overview", u32::from('/'), 0);
    assert_eq!(slash, Some(Action::Search(None)));
    let mut keys = settings.bindings.keys();
    assert!(!keys.any(|(_, mode, key)| mode == "overview" && key.keysym == 0xff51));
    let problems = from(
        "version 1\nkeys { bind \"Mod+a\" mode \"overview\"; }\nmode \"overview\" {\n  bind \"b\" mode \"gone\"\n  unbind \"c\"\n}\n",
    )
    .unwrap_err();
    assert_eq!(problems.len(), 3, "{problems:?}");
    let wanted = [
        ("2:", "the action `overview` opens it"),
        ("4:3:", "`gone`"),
        ("5:3:", "unbind"),
    ];
    for (problem, (at, why)) in problems.iter().zip(wanted) {
        assert!(
            problem.starts_with(at) && problem.contains(why),
            "{problem}"
        );
    }
}

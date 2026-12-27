use bach_wm_model::rules::{Match, Rule};

use super::*;

const FULL: Rect = Rect::new(12, 12, 1896, 1056);

fn asked(words: &str) -> Option<(Question, bool)> {
    let words: Vec<String> = words.split(' ').map(ToString::to_string).collect();
    question(&words)
}

fn text(told: &Told) -> Vec<String> {
    told.written(false)
        .unwrap()
        .lines()
        .map(ToString::to_string)
        .collect()
}

fn i3() -> Settings {
    Settings::i3(vec!["kitty".to_string()])
}

fn standing(how: How) -> Standing {
    Standing {
        file: Some(PathBuf::from("/c/bach/wm.kdl")),
        usual: None,
        how,
    }
}

fn first_lines(how: How) -> Vec<String> {
    let mut lines = text(&Told::Settings(Box::new(i3()), standing(how)));
    let at = lines.iter().position(|line| line.starts_with("modifier "));
    lines.truncate(at.unwrap_or_default());
    lines
}

#[test]
fn a_question_is_one_word_with_json_before_or_after_it() {
    assert_eq!(asked("windows"), Some((Question::Windows, false)));
    assert_eq!(asked("--json monitors"), Some((Question::Monitors, true)));
    assert_eq!(asked("mode --json"), Some((Question::Mode, true)));
    for other in [
        "mode resize",
        "windows all",
        "--json",
        "--json --json",
        "workspace 3",
        "windows --json --json",
        "Windows",
    ] {
        assert_eq!(asked(other), None, "{other}");
    }
}

#[test]
fn a_refusal_names_the_questions_only_when_the_word_is_no_action() {
    let refused = |words: &str| {
        let words: Vec<String> = words.split(' ').map(ToString::to_string).collect();
        let why = bach_config::wm::action_written(&words).unwrap_err();
        refusal(&words, why)
    };
    let takes = "`windows` is a question and takes nothing but `--json`";
    assert_eq!(refused("windows 3"), takes);
    assert_eq!(refused("--json windows 3"), takes);
    assert!(refused("dance").ends_with(
        "; the questions are `windows`, `workspaces`, `monitors`, `mode`, `settings`, `rules`, and `watch` follows what changes"
    ));
    assert!(refused("dance").starts_with("bach-wm has no action `dance`"));
    let action = refused("workspace 900");
    assert!(!action.contains("question"), "{action}");
}

#[test]
fn windows_stand_under_their_workspace() {
    let windows = Told::Windows(vec![
        WindowState {
            number: Some(7),
            app_id: "kitty".to_string(),
            title: "vim \"notes\"\nmore".to_string(),
            workspace: Some(1),
            monitor: Some("desk".to_string()),
            rect: Some(FULL),
            spot: Some(Rect::new(1, 2, 3, 4)),
            stack: Some(0),
            process: Some(77),
            shown: true,
            focused: true,
            ..WindowState::default()
        },
        WindowState {
            number: Some(9),
            parent: Some(7),
            workspace: Some(1),
            monitor: Some("desk".to_string()),
            rect: Some(Rect::new(1, -2, 3, 4)),
            shown: true,
            floating: true,
            pinned: true,
            ..WindowState::default()
        },
        WindowState {
            app_id: "Slack".to_string(),
            workspace: Some(5),
            maximized: true,
            urgent: true,
            x11: true,
            scratchpad: Some("music".to_string()),
            ..WindowState::default()
        },
        WindowState {
            number: Some(3),
            floating: true,
            behind: Some(9),
            scratchpad: Some(String::new()),
            ..WindowState::default()
        },
        WindowState {
            number: Some(4),
            floating: true,
            scratchpad: Some("music".to_string()),
            ..WindowState::default()
        },
    ]);
    assert_eq!(
        text(&windows),
        [
            "workspace 1 on desk",
            "  7  \"kitty\"  \"vim \\\"notes\\\"\\nmore\"  tiled, focused, 1896x1056 at 12,12",
            "  9  \"\"  \"\"  floating, a dialog of 7, pinned, 3x4 at 1,-2",
            "workspace 5, not shown",
            "  -  \"Slack\"  \"\"  tiled, maximized, of the scratchpad music, asks for attention, X11",
            "scratchpad",
            "  3  \"\"  \"\"  floating, behind 9",
            "scratchpad music",
            "  4  \"\"  \"\"  floating",
        ]
    );
    let json = windows.written(true).unwrap();
    assert_eq!(json.matches('\n').count(), 1);
    assert!(
        json.starts_with(
            "[{\"id\":7,\"app_id\":\"kitty\",\"title\":\"vim \\\"notes\\\"\\u000amore\",\"parent\":null,\"workspace\":1,\"monitor\":\"desk\",\"shown\":true,\"focused\":true,\"floating\":false,\"fullscreen\":false,\"fake_fullscreen\":false,\"maximized\":false,\"pinned\":false,\"urgent\":false,\"x11\":false,\"scratchpad\":null,\"behind\":null,\"rect\":{\"x\":12,\"y\":12,\"width\":1896,\"height\":1056},\"spot\":{\"x\":1,\"y\":2,\"width\":3,\"height\":4},\"stack\":0,\"process\":77},{\"id\":9,"
        ),
        "{json}"
    );
    assert!(json.contains("\"workspace\":null,"), "{json}");
    assert!(
        json.ends_with("\"scratchpad\":\"music\",\"behind\":null,\"rect\":null,\"spot\":null,\"stack\":null,\"process\":null}]\n"),
        "{json}"
    );
}

#[test]
fn workspaces_and_monitors_take_one_line_each() {
    let workspaces = Told::Workspaces(vec![
        WorkspaceState {
            number: 1,
            given_name: Some("mail".to_string()),
            monitor_index: Some(1),
            monitor: Some("desk".to_string()),
            shown: true,
            focused: true,
            windows: 1,
            ..WorkspaceState::default()
        },
        WorkspaceState {
            number: 4,
            layout: Layout::Master,
            urgent: true,
            ..WorkspaceState::default()
        },
    ]);
    assert_eq!(
        text(&workspaces),
        [
            "1 on desk: dwindle, shown, focused, 1 window",
            "4: master, asks for attention, 0 windows",
        ]
    );
    assert_eq!(
        workspaces.written(true).unwrap(),
        "[{\"number\":1,\"name\":null,\"given_name\":\"mail\",\"monitor\":\"desk\",\"monitor_index\":1,\"shown\":true,\"focused\":true,\"urgent\":false,\"layout\":\"dwindle\",\"windows\":1},{\"number\":4,\"name\":null,\"given_name\":null,\"monitor\":null,\"monitor_index\":null,\"shown\":false,\"focused\":false,\"urgent\":true,\"layout\":\"master\",\"windows\":0}]\n"
    );
    let screen = Rect::new(0, 0, 1920, 1080);
    let monitors = Told::Monitors(vec![
        MonitorState {
            name: Some("desk".to_string()),
            own_name: Some("Dell U2720Q 123".to_string()),
            rect: screen,
            free: Rect::new(0, 24, 1920, 1056),
            workspace: Some(1),
            focused: true,
            held: false,
        },
        MonitorState {
            rect: screen,
            free: screen,
            held: true,
            ..MonitorState::default()
        },
    ]);
    assert_eq!(
        text(&monitors),
        [
            "desk (Dell U2720Q 123): 1920x1080 at 0,0, focused, shows workspace 1",
            "  free of bars: 1920x1056 at 0,24",
            "a monitor: 1920x1080 at 0,0, unplugged a moment ago",
        ]
    );
    assert!(monitors.written(true).unwrap().starts_with(
        "[{\"name\":\"desk\",\"own_name\":\"Dell U2720Q 123\",\"workspace\":1,\"focused\":true,\"held\":false,\"rect\":{\"x\":0,"
    ));
}

#[test]
fn the_settings_say_first_where_they_come_from() {
    assert_eq!(
        first_lines(How::BuiltIn),
        ["the built-in settings are used: /c/bach/wm.kdl does not exist"]
    );
    assert_eq!(
        first_lines(How::Read),
        ["the settings of /c/bach/wm.kdl are used"]
    );
    assert_eq!(
        first_lines(How::Gone),
        ["/c/bach/wm.kdl is gone; the settings from before are used"]
    );
    let refused = |kept: bool| How::Refused {
        kept,
        problems: vec!["wm.kdl:2:1: no".to_string()],
    };
    assert_eq!(
        first_lines(refused(true)),
        [
            "/c/bach/wm.kdl was not taken; the settings from before are used",
            "  wm.kdl:2:1: no",
        ]
    );
    assert_eq!(
        first_lines(refused(false))[0],
        "/c/bach/wm.kdl was not taken; the built-in settings are used"
    );
    let nowhere = text(&Told::Settings(Box::new(i3()), Standing::default()));
    assert_eq!(
        nowhere[0],
        "the built-in settings are used: there is no folder for a file"
    );
}

#[test]
fn the_settings_are_told_in_the_words_of_the_file() {
    let mut settings = i3();
    settings.ties.insert(3, "desk".to_string());
    settings.layouts = [(3, Layout::Scrolling), (4, Layout::Master)].into();
    settings.rules.push(Rule::default());
    (settings.look.opacity.other, settings.look.dimming) = (95, 15);
    settings.autostart.push(vec!["waybar".to_string()]);
    let script = ["sh", "-c", "echo \"hi\""].map(ToString::to_string);
    settings.autostart_always.push(script.to_vec());
    let pad = ["kitty", "--class", "pad"].map(str::to_string);
    settings
        .scratchpads
        .insert("term".to_string(), pad.to_vec());
    let keys = |settings: &Settings, mode: &str| {
        let bound = settings.bindings.keys();
        bound.filter(|(_, name, _)| *name == mode).count()
    };
    let (default, resize) = (keys(&settings, "default"), keys(&settings, "resize"));
    let told = Told::Settings(Box::new(settings), standing(How::Read));
    assert_eq!(
        text(&told)[1..],
        [
            "modifier super".to_string(),
            "layout dwindle".to_string(),
            "focus follows-mouse".to_string(),
            "mouse-follows-focus yes".to_string(),
            "gaps inner=5 outer=10".to_string(),
            "border width=2 focused=\"#4c7899\" other=\"#333333\" angle=45".to_string(),
            "corners radius=8".to_string(),
            "shadow size=0".to_string(),
            "glow size=0".to_string(),
            "opacity focused=100 unfocused=95".to_string(),
            "dim unfocused=15".to_string(),
            "blur behind=wallpaper size=8".to_string(),
            "motion full".to_string(),
            "animations { move spring ms=300 bounce=10; open spring ms=300 bounce=10 style=pop-in from=80; close spring ms=300 bounce=0 style=pop-out to=80; fade spring ms=300 bounce=0; border-color spring ms=500 bounce=0; workspace off; }".to_string(),
            "back-and-forth no".to_string(),
            "workspace-swipe 3".to_string(),
            "overview-swipe 4".to_string(),
            "overview-layouts both".to_string(),
            "layout-toast show=both all=no at=bottom-left ms=1200".to_string(),
            "workspaces 3 monitor=\"desk\" layout=scrolling".to_string(),
            "workspaces 4 layout=master".to_string(),
            format!("mode \"default\": {default} keys"),
            format!("mode \"resize\": {resize} keys"),
            "1 rule".to_string(),
            "autostart \"waybar\"".to_string(),
            "autostart-always \"sh\" \"-c\" \"echo \\\"hi\\\"\"".to_string(),
            "scratchpad \"term\" \"kitty\" \"--class\" \"pad\"".to_string(),
        ]
    );
    assert_eq!(
        told.written(true).unwrap(),
        format!(
            "{{\"file\":\"/c/bach/wm.kdl\",\"default\":null,\"state\":\"read\",\"kept\":false,\"problems\":[],\"modifier\":\"super\",\"layout\":\"dwindle\",\"focus_follows_mouse\":true,\"mouse_follows_focus\":true,\"gaps\":{{\"inner\":5,\"outer\":10}},\"border\":{{\"width\":2,\"focused\":\"#4c7899\",\"focused_to\":\"#4c7899\",\"other\":\"#333333\",\"other_to\":\"#333333\",\"angle\":45}},\"corners\":8,\"shadow\":{{\"size\":0,\"color\":\"#000000\",\"strength\":0,\"x\":0,\"y\":0}},\"glow\":{{\"size\":0,\"color\":\"#000000\",\"strength\":0}},\"opacity\":{{\"focused\":100,\"unfocused\":95}},\"dim\":{{\"unfocused\":15}},\"blur\":{{\"behind\":\"wallpaper\",\"size\":8}},\"motion\":\"full\",\"animations\":{{\"move\":{{\"pace\":\"spring\",\"ms\":300,\"bounce\":10}},\"open\":{{\"pace\":\"spring\",\"ms\":300,\"bounce\":10,\"style\":\"pop-in\",\"from\":80}},\"close\":{{\"pace\":\"spring\",\"ms\":300,\"bounce\":0,\"style\":\"pop-out\",\"to\":80}},\"fade\":{{\"pace\":\"spring\",\"ms\":300,\"bounce\":0}},\"border_color\":{{\"pace\":\"spring\",\"ms\":500,\"bounce\":0}},\"workspace\":{{\"pace\":\"off\"}}}},\"back_and_forth\":false,\"workspace_swipe\":3,\"overview_swipe\":4,\"overview_layouts\":\"both\",\"layout_toast\":{{\"show\":\"both\",\"all\":false,\"at\":\"bottom-left\",\"ms\":1200}},\"ties\":[{{\"workspace\":3,\"monitor\":\"desk\"}}],\"layouts\":[{{\"workspace\":3,\"layout\":\"scrolling\"}},{{\"workspace\":4,\"layout\":\"master\"}}],\"modes\":[{{\"name\":\"default\",\"keys\":{default}}},{{\"name\":\"resize\",\"keys\":{resize}}}],\"rules\":1,\"autostart\":[[\"waybar\"]],\"autostart_always\":[[\"sh\",\"-c\",\"echo \\\"hi\\\"\"]],\"scratchpads\":[{{\"name\":\"term\",\"program\":[\"kitty\",\"--class\",\"pad\"]}}]}}\n"
        )
    );
}

#[test]
fn an_animation_is_told_as_the_file_wrote_it() {
    for (pace, json) in [
        ("off", r#"{"pace":"off"}"#),
        (
            "spring ms=5 bounce=0",
            r#"{"pace":"spring","ms":5,"bounce":0}"#,
        ),
        (
            "curve ms=2000 ease=\"0.05 -0.9 1 1.125\"",
            r#"{"pace":"curve","ms":2000,"ease":"0.05 -0.9 1 1.125"}"#,
        ),
    ] {
        let file = format!("version 1\nmotion off\nanimations {{ move {pace}; }}\n");
        let settings = crate::config::from_bytes(file.as_bytes(), vec!["a".to_string()]).unwrap();
        assert_eq!(pace_text(settings.animations.moves), pace);
        let told = Json::Object(pace_fields(settings.animations.moves));
        assert_eq!(told.to_string(), json);
        assert_eq!(settings.motion, Motion::Off);
    }
}

#[test]
fn how_windows_open_is_told_as_the_file_wrote_it() {
    for (open, json) in [
        ("off", r#"{"pace":"off"}"#),
        (
            "spring ms=5 bounce=0 style=fade",
            r#"{"pace":"spring","ms":5,"bounce":0,"style":"fade"}"#,
        ),
        (
            "spring ms=5 bounce=0 style=pop-in from=0",
            r#"{"pace":"spring","ms":5,"bounce":0,"style":"pop-in","from":0}"#,
        ),
    ] {
        let close = open.replace("pop-in", "pop-out").replace("from", "to");
        let passes = open.replace("pop-in from=0", "slide");
        let all = format!(
            "animations {{ move off; open {open}; close {close}; fade off; border-color curve ms=9 ease=\"0 0 1 1\"; workspace {passes}; }}"
        );
        let shuts = json.replace("pop-in", "pop-out").replace("from", "to");
        let file = format!("version 1\nmotion reduced\n{all}\n");
        let settings = crate::config::from_bytes(file.as_bytes(), vec!["a".to_string()]).unwrap();
        assert_eq!(animations_text(&settings.animations), all);
        let told = animations_json(&settings.animations).to_string();
        assert!(told.contains(&format!("\"open\":{json},")), "{told}");
        assert!(told.contains(&format!("\"close\":{shuts},")), "{told}");
        let slides = json.replace("pop-in", "slide").replace(",\"from\":0", "");
        assert!(
            told.contains(&format!("\"workspace\":{slides}}}")),
            "{told}"
        );
        let text = text(&Told::Settings(Box::new(settings), standing(How::Read)));
        assert!(text.contains(&"motion reduced".to_string()));
    }
}

#[test]
fn a_blur_is_told_as_the_file_wrote_it() {
    for line in [
        "blur behind=wallpaper size=30",
        "blur behind=everything size=8",
        "blur behind=nothing",
    ] {
        let file = format!("version 1\n{line}\n");
        let settings =
            crate::config::from_bytes(file.as_bytes(), vec!["true".to_string()]).unwrap();
        let told = text(&Told::Settings(Box::new(settings), standing(How::Read)));
        assert!(told.iter().any(|told| told == line), "{line}: {told:?}");
    }
}

#[test]
fn a_shadow_and_a_glow_are_told_as_the_file_wrote_them() {
    for strength in 0..=100 {
        let shadow = format!("shadow size=20 color=\"#102030\" strength={strength} x=-3 y=4");
        let glow = format!("glow size=12 color=\"#4c7899\" strength={strength}");
        let file = format!("version 1\n{shadow}\n{glow}\n");
        let terminal = vec!["true".to_string()];
        let settings = crate::config::from_bytes(file.as_bytes(), terminal).unwrap();
        let told = text(&Told::Settings(Box::new(settings), standing(How::Read)));
        for line in [&shadow, &glow] {
            assert!(told.contains(line), "{line}: {told:?}");
        }
    }
}

#[test]
fn a_border_that_fades_is_told_with_both_its_colours() {
    let mut settings = i3();
    settings.look.border.focused.to = 0xffff_8800;
    settings.look.border.angle = 90;
    let told = Told::Settings(Box::new(settings), standing(How::Read));
    let line =
        "border width=2 focused=\"#4c7899\" focused-to=\"#ff8800\" other=\"#333333\" angle=90";
    assert!(text(&told).iter().any(|said| said == line));
    assert!(
        told.written(true)
            .unwrap()
            .contains("\"focused_to\":\"#ff8800\"")
    );
}

#[test]
fn the_rules_that_fit_a_window_are_named_by_their_lines() {
    let rule = |line: usize, title: Option<&str>, dialog: Option<bool>| Rule {
        line,
        matches: vec![Match {
            app_id: None,
            title: title.map(ToString::to_string),
            dialog,
            ..Match::default()
        }],
        ..Rule::default()
    };
    let window = |number: u64, title: &str, dialog: bool| RuledWindow {
        number: Some(number),
        app_id: "mpv".to_string(),
        title: title.to_string(),
        dialog,
        at_startup: dialog && title == "c",
        x11: dialog && title == "c",
    };
    let windows = vec![
        window(1, "a", false),
        window(2, "b", true),
        window(3, "c", true),
    ];
    let rules = vec![rule(3, None, Some(true)), rule(9, Some("c"), None)];
    let told = Told::Rules(windows.clone(), rules);
    assert_eq!(
        text(&told),
        [
            "1  app-id=\"mpv\" title=\"a\" window=main: no rule",
            "2  app-id=\"mpv\" title=\"b\" window=dialog: the rule on line 3",
            "3  app-id=\"mpv\" title=\"c\" window=dialog at-startup=yes x11=yes: the rules on lines 3, 9",
        ]
    );
    assert!(told.written(true).unwrap().ends_with(
        "{\"id\":3,\"app_id\":\"mpv\",\"title\":\"c\",\"dialog\":true,\"at_startup\":true,\"x11\":true,\"lines\":[3,9]}]\n"
    ));
    let without = Told::Rules(windows[..1].to_vec(), Vec::new());
    assert_eq!(
        text(&without),
        [
            "the settings have no rules",
            "1  app-id=\"mpv\" title=\"a\" window=main: no rule",
        ]
    );
    assert_eq!(
        without.written(true).unwrap(),
        "[{\"id\":1,\"app_id\":\"mpv\",\"title\":\"a\",\"dialog\":false,\"at_startup\":false,\"x11\":false,\"lines\":[]}]\n"
    );
}

#[test]
fn a_script_learns_whether_the_settings_from_before_are_used() {
    let refused = |kept: bool| How::Refused {
        kept,
        problems: Vec::new(),
    };
    for (how, state, kept) in [
        (How::BuiltIn, "built-in", false),
        (How::Read, "read", false),
        (How::Gone, "gone", true),
        (refused(true), "refused", true),
        (refused(false), "refused", false),
    ] {
        let told = Told::Settings(Box::new(i3()), standing(how));
        let json = told.written(true).unwrap();
        let wanted = format!("\"state\":\"{state}\",\"kept\":{kept},");
        assert!(json.contains(&wanted), "{json}");
    }
}

#[test]
fn the_modifier_is_told_as_the_file_wrote_it() {
    for word in ["super", "alt", "ctrl"] {
        for keys in ["", "no-default-keys\n"] {
            let file = format!("version 1\nmodifier {word}\n{keys}");
            let settings = crate::config::from_bytes(file.as_bytes(), vec!["true".to_string()]);
            let told = Told::Settings(Box::new(settings.unwrap()), standing(How::Read));
            assert!(text(&told).contains(&format!("modifier {word}")));
            let json = told.written(true).unwrap();
            assert!(json.contains(&format!("\"modifier\":\"{word}\"")));
        }
    }
}

#[test]
fn nothing_more_is_written_once_an_answer_is_too_long() {
    let window = WindowState {
        workspace: Some(1),
        ..WindowState::default()
    };
    let windows = vec![window; 100];
    let mut lines = 0;
    let mut answer = Bounded {
        text: String::new(),
        most: 50,
    };
    let counted = windows_text(&windows).inspect(|_| lines += 1);
    assert!(in_lines(counted, &mut answer).is_err());
    assert_eq!(lines, 3);
    assert_eq!(answer.text.lines().count(), 2);
}

#[test]
fn an_answer_that_would_be_too_long_is_refused_in_a_few_words() {
    let refused = || Err(format!("the answer is longer than {MAX_ANSWER} bytes"));
    let mode = |c: char, count: usize| Told::Mode(c.to_string().repeat(count));
    let whole = mode('a', MAX_ANSWER - 1).written(false).unwrap();
    assert_eq!(whole.len(), MAX_ANSWER);
    assert_eq!(mode('a', MAX_ANSWER).written(false), refused());
    let escaped = (MAX_ANSWER - 3) / 6;
    let whole = mode('\u{1b}', escaped).written(true).unwrap();
    assert_eq!(whole.len(), escaped * 6 + 3);
    assert_eq!(mode('\u{1b}', escaped + 1).written(true), refused());
}

#[test]
fn an_answer_holds_no_control_characters_that_a_terminal_would_obey() {
    let mode = Told::Mode("a\u{1b}[2Jb".to_string());
    assert_eq!(text(&mode), ["a\u{FFFD}[2Jb"]);
    assert_eq!(mode.written(true).unwrap(), "\"a\\u001b[2Jb\"\n");
    let monitors = Told::Monitors(vec![MonitorState {
        name: Some("de\nsk\u{9b}".to_string()),
        ..MonitorState::default()
    }]);
    assert_eq!(text(&monitors).len(), 1);
    assert!(text(&monitors)[0].starts_with("de\u{FFFD}sk\u{FFFD}: "));
}

#[test]
fn a_workspace_whose_first_window_was_swallowed_is_shown() {
    let window = |number, behind: Option<u64>| WindowState {
        number: Some(number),
        workspace: Some(2),
        shown: behind.is_none(),
        behind,
        ..WindowState::default()
    };
    assert_eq!(
        text(&Told::Windows(vec![window(7, Some(8)), window(8, None)])),
        [
            "workspace 2",
            "  7  \"\"  \"\"  tiled, behind 8",
            "  8  \"\"  \"\"  tiled",
        ]
    );
}

#[test]
fn the_default_settings_are_named_whenever_they_are_the_ones_in_use() {
    let by_default = |how: How| Standing {
        usual: Some(PathBuf::from("/etc/xdg/bach/wm.kdl")),
        ..standing(how)
    };
    let first = |standing: Standing| {
        let told = Told::Settings(Box::new(i3()), standing);
        (text(&told)[0].clone(), told.written(true).unwrap())
    };
    let (line, json) = first(by_default(How::Usual));
    assert_eq!(
        line,
        "the default settings of /etc/xdg/bach/wm.kdl are used: /c/bach/wm.kdl does not exist"
    );
    assert!(json.contains(r#""default":"/etc/xdg/bach/wm.kdl","state":"default","kept":false"#));
    let problems = vec!["no".to_string()];
    let kept = false;
    let refused = problems.clone();
    let (line, json) = first(by_default(How::Refused { kept, problems }));
    assert_eq!(
        line,
        "/c/bach/wm.kdl was not taken; the default settings of /etc/xdg/bach/wm.kdl are used"
    );
    assert!(json.contains(r#""state":"refused","kept":false,"problems":["no"]"#));
    let (kept, problems) = (true, refused.clone());
    let (again, _) = first(by_default(How::Refused { kept, problems }));
    assert_eq!(again, line);
    let (line, json) = first(standing(How::UsualRefused { problems: refused }));
    assert!(line.starts_with("the built-in settings are used"), "{line}");
    assert!(json.contains(r#""default":null,"state":"built-in","kept":false,"problems":["no"]"#));
}

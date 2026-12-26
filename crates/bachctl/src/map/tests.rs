use super::*;

fn look(width: usize) -> Look {
    Look {
        width,
        coloured: false,
    }
}

fn monitor(number: i64, name: &str, mode: (i64, i64), at: (i64, i64), more: &str) -> String {
    let (width, height) = mode;
    let (x, y) = at;
    let given = |key: &str, usual: &str| {
        let written = format!("\"{key}\":");
        let own = more.split(';').find(|part| part.starts_with(&written));
        own.map_or_else(|| format!("{written}{usual}"), str::to_string)
    };
    format!(
        r#"{{"id":{number}0,"place":{number},"name":"{name}",{},{},{},{},
        "shows":{{"mode":{{"width":{width},"height":{height},"mhz":59997}},{},{},{},"x":{x},"y":{y},{}}}}}"#,
        given("given", "null"),
        given("standing", "\"lit\""),
        given("why", "null"),
        given("settings", "[]"),
        given("scale_percent", "100"),
        given("turned", "\"upright\""),
        given("flipped", "false"),
        given("mirrors", "null"),
    )
}

fn dark(number: i64, name: &str, standing: &str, why: &str) -> String {
    format!(
        r#"{{"id":{number}0,"place":{number},"name":"{name}","given":null,"standing":"{standing}","why":{why},"shows":null,"settings":[]}}"#
    )
}

fn state(monitors: &[String]) -> String {
    format!(
        r#"{{"state":{{"monitors":[{}],"more_monitors":0}}}}"#,
        monitors.join(",")
    )
}

fn mapped(width: usize, monitors: &[String]) -> String {
    let read = Json::read(&state(monitors)).unwrap();
    map(&look(width), &read).unwrap()
}

fn desk() -> Vec<String> {
    vec![
        monitor(
            1,
            "DEL-U2720Q",
            (3840, 2160),
            (0, 0),
            r#""given":"Dell 4K";"scale_percent":150"#,
        ),
        monitor(
            2,
            "DEL-P2419H",
            (1920, 1080),
            (2560, 180),
            r#""given":"Dell FHD""#,
        ),
        monitor(
            3,
            "AUO-1234",
            (1920, 1200),
            (512, 1440),
            r#""given":"Laptop";"scale_percent":125"#,
        ),
    ]
}

#[test]
fn a_desk_is_drawn_as_it_stands() {
    let expected = "\
┌───────────────────────────┐
│ 1  Dell 4K                │┌────────────────────┐
│ 3840×2160 · 60 Hz         ││ 2  Dell FHD        │
│ scale 1.5                 ││ 1920×1080 · 60 Hz  │
│                           ││                    │
│                           ││                    │
│                           │└────────────────────┘
└───────────────────────────┘
      ┌───────────────┐
      │ 3  Laptop     │
      │ 1920×1200     │
      │ 60 Hz         │
      │ scale 1.25    │
      └───────────────┘
";
    assert_eq!(mapped(80, &desk()), expected);
}

fn cells_of(monitors: &[String], width: usize) -> Vec<Area> {
    let monitors: Vec<Monitor> = monitors
        .iter()
        .map(|told| Monitor::read(&Json::read(told).unwrap(), None).unwrap())
        .collect();
    let boxes = boxes(&monitors, width);
    boxes.iter().map(|one| one.cells).collect()
}

#[test]
fn a_turned_monitor_stands_tall_and_a_scaled_one_is_smaller() {
    let turned = [
        monitor(1, "A", (1920, 1080), (0, 0), ""),
        monitor(2, "B", (1920, 1080), (1920, 0), r#""turned":"left""#),
        monitor(3, "C", (3840, 2160), (3000, 0), r#""scale_percent":200"#),
        monitor(4, "D", (1920, 1080), (4920, 0), r#""turned":"upside-down""#),
    ];
    let cells = cells_of(&turned, 100);
    let sides: Vec<(i64, i64)> = cells.iter().map(|a| (a.wide(), a.high())).collect();
    assert_eq!(sides, [(26, 7), (15, 13), (26, 7), (26, 7)]);
    let text = mapped(100, &turned);
    for words in ["turned left", "scale 2", "upside down"] {
        assert!(text.contains(words), "{words}: {text}");
    }
}

#[test]
fn neighbours_touch_and_never_overlap_however_wide_the_terminal() {
    for scale in [100, 101, 110, 117, 125, 133, 150, 158, 175, 200, 233] {
        for width in [1280, 1366, 1920, 2560, 3440] {
            let wide = (f64::from(width) * 100.0 / f64::from(scale)).round() as i64;
            for rounded in [-6, 0, 6] {
                let more = format!("\"scale_percent\":{scale}");
                let beside = [
                    monitor(1, "one", (i64::from(width), 1080), (0, 0), &more),
                    monitor(2, "two", (1920, 1080), (wide + rounded, 100), ""),
                ];
                for columns in 40..=100 {
                    let cells = cells_of(&beside, columns);
                    assert_eq!(cells.len(), 2, "{scale} {width} {columns}");
                    assert_eq!(cells[0].right, cells[1].left);
                    assert!(cells.iter().all(|cells| cells.right <= columns as i64));
                }
            }
        }
    }
}

#[test]
fn what_finds_no_room_in_its_box_stands_below_and_lines_keep_to_the_width() {
    let long = "a monitor with a very long name that nobody can fit into a box".repeat(2);
    let row: Vec<String> = (0..5)
        .map(|at| monitor(at + 1, &long, (1920, 1080), (at * 1920, 0), ""))
        .collect();
    for width in [40, 60, 100] {
        let text = mapped(width, &row);
        assert_eq!(text.contains("│ 1  a mon"), width == 100, "{text}");
        assert!(text.lines().all(|line| line.chars().count() <= width));
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(&format!("5 {long}: 1920×1080 · 60 Hz")),
            "{text}"
        );
    }
    let far = [
        monitor(1, "left", (1920, 1080), (0, 0), ""),
        monitor(2, "right", (1920, 1080), (900_000, 0), ""),
        monitor(3, "lost", (1920, 1080), (99_000_000_000, 0), ""),
        monitor(4, "none", (0, 1080), (0, 0), ""),
        monitor(5, "zero", (10, 10), (0, 0), r#""scale_percent":0"#),
    ];
    let text = mapped(80, &far);
    assert!(!text.contains('┌'), "{text}");
    assert_eq!(text.lines().count(), 5, "{text}");
}

#[test]
fn a_terminal_narrower_than_the_words_gets_no_line_that_breaks_a_box() {
    let long = "a rather long name";
    let two = [
        monitor(1, long, (1920, 1080), (0, 0), ""),
        monitor(2, long, (1920, 1080), (1920, 0), ""),
    ];
    for width in 1..40 {
        let text = mapped(width, &two);
        for line in text.lines().filter(|line| line.contains(['│', '─'])) {
            assert!(line.chars().count() <= width, "{width}: {line}");
        }
    }
    assert!(!mapped(10, &two).contains('┌'));
    let kitty = |name: &str| match name {
        "TERM" => Some("xterm-kitty".into()),
        "LANG" => Some("C.UTF-8".into()),
        _ => None,
    };
    let narrow = Look::on_a_terminal(Some(24), kitty).unwrap();
    assert_eq!(narrow.width, 24);
}

#[test]
fn a_monitor_of_one_dot_is_told_in_words() {
    let dot = [monitor(1, "A", (1, 600), (0, 0), "")];
    assert_eq!(mapped(80, &dot), "  1 A: 1×600 · 60 Hz\n");
    let flat = [monitor(1, "A", (600, 1), (0, 0), "")];
    assert_eq!(mapped(80, &flat), "  1 A: 600×1 · 60 Hz\n");
}

#[test]
fn the_smallest_box_keeps_its_edges_without_a_name() {
    let row: Vec<String> = (0..8)
        .map(|at| monitor(at + 1, "", (1080, 1920), (at * 1080, 0), ""))
        .collect();
    let text = mapped(40, &row);
    let numbers = text.lines().nth(1).unwrap();
    let expected: String = (1..=8).map(|at| format!("│ {at} │")).collect();
    assert_eq!(numbers, expected);
    let mut long = row;
    long.pop();
    long.push(monitor(100, "", (1080, 1920), (7 * 1080, 0), ""));
    let text = mapped(40, &long);
    assert!(!text.contains('│'), "{text}");
    assert!(text.contains("100 a monitor without a name"), "{text}");
    assert!(mapped(80, &long).contains("│ 100 "));
}

#[test]
fn a_name_that_no_box_can_show_makes_no_box_bigger() {
    let named = |name| cells_of(&[monitor(1, name, (1920, 1080), (0, 0), "")], 80);
    assert_eq!(named("מסך"), named("A"));
    assert!(named("מסך")[0].wide() < 30);
}

#[test]
fn a_tall_pile_of_monitors_stays_within_twenty_lines() {
    let pile: Vec<String> = (0..3)
        .map(|at| monitor(at + 1, "M", (1920, 1080), (0, at * 1080), ""))
        .collect();
    let cells = cells_of(&pile, 100);
    assert_eq!(cells.len(), 3);
    assert!(cells.iter().all(|cells| cells.bottom <= MOST_ROWS));
}

#[test]
fn monitors_that_show_nothing_of_their_own_are_told_below() {
    let mut told = desk();
    told.push(monitor(
        4,
        "PROJECTOR",
        (1280, 720),
        (0, 0),
        r#""mirrors":20"#,
    ));
    told.push(dark(5, "OLD", "dark", r#""the card refused it""#));
    told.push(dark(6, "SPARE", "switched off", "null"));
    let text = mapped(80, &told);
    let below = text.lines().skip(14).collect::<Vec<_>>();
    let expected = [
        "  4 PROJECTOR: shows the picture of 2 · 1280×720 · 60 Hz",
        "! 5 OLD: dark: the card refused it",
        "  6 SPARE: switched off",
    ];
    assert_eq!(below, expected);
    let only_dark = mapped(80, &[dark(1, "A", "screens off", "null")]);
    assert_eq!(only_dark, "  1 A: screens off\n");
    let more = r#"{"state":{"monitors":[],"more_monitors":3}}"#;
    let more = map(&look(80), &Json::read(more).unwrap());
    assert_eq!(more.as_deref(), Some("  and 3 more\n"));
}

#[test]
fn a_trial_and_a_monitor_in_trouble_are_marked_in_words_too() {
    let told = [
        monitor(
            1,
            "A",
            (1920, 1080),
            (0, 0),
            r#""settings":[{"setting":"mode","value":"1920x1080","from":"trial"}]"#,
        ),
        monitor(
            2,
            "B",
            (1920, 1080),
            (1920, 0),
            r#""standing":"unsure";"why":"no answer yet""#,
        ),
    ];
    let coloured = Look {
        coloured: true,
        ..look(80)
    };
    let text = map(&coloured, &Json::read(&state(&told)).unwrap()).unwrap();
    assert!(text.contains("on trial"), "{text}");
    assert!(text.contains("\u{1b}[33m┌"), "{text:?}");
    assert!(text.contains("unsure"), "{text}");
    assert!(
        text.contains("B: unsure · 1920×1080 · 60 Hz: no answer yet"),
        "{text}"
    );
}

#[test]
fn a_name_never_breaks_the_box_or_reaches_the_terminal_as_a_command() {
    let told = [
        monitor(1, r"\u001b[31mred", (1920, 1080), (0, 0), ""),
        monitor(2, "מסך", (1920, 1080), (1920, 0), ""),
        monitor(3, "画面", (1920, 1080), (3840, 0), ""),
        monitor(4, "", (1920, 1080), (5760, 0), ""),
    ];
    let text = mapped(100, &told);
    assert!(!text.contains('\u{1b}'));
    let drawn: Vec<&str> = text.lines().filter(|line| line.contains('│')).collect();
    assert!(!drawn.is_empty());
    for line in drawn {
        assert!(line.chars().all(|c| is_one_cell(c) || c == '│'), "{line}");
    }
    assert!(text.contains("2 מסך: 1920×1080"), "{text}");
    assert!(text.contains("3 画面: 1920×1080"), "{text}");
}

#[test]
fn the_numbers_follow_and_an_answer_that_cannot_be_read_draws_nothing() {
    let status = &Status {
        session: "active".to_string(),
        ..Status::default()
    };
    let text = drawn(&look(80), &state(&desk()), status).unwrap();
    let numbers = status.text().replacen("bach status", "\n", 1);
    assert!(text.ends_with(&numbers), "{text}");
    let coloured = Look {
        coloured: true,
        ..look(80)
    };
    let text = drawn(&coloured, &state(&desk()), status).unwrap();
    assert!(text.contains("\u{1b}[2msession:\u{1b}[0m active\n"));
    assert!(text.contains("\u{1b}[33mblack box: degraded: none is kept\u{1b}[0m\n"));
    for broken in [
        "",
        "{}",
        "{\"refused\":{\"code\":\"busy\"}}",
        r#"{"state":{}}"#,
        r#"{"state":{"monitors":[],"more_monitors":0}}"#,
        r#"{"state":{"monitors":[null]}}"#,
        r#"{"state":{"monitors":7,"more_monitors":2}}"#,
        r#"{"state":{"monitors":[{"id":1,"place":1,"name":"A","standing":"lit"}]}}"#,
        r#"{"state":{"monitors":[{"id":1,"place":1,"name":"A","standing":"lit","shows":{"mode":{}}}]}}"#,
        r#"{"state":{"monitors":[{"id":"x","place":1,"name":"A","standing":"dark","shows":null}]}}"#,
    ] {
        assert_eq!(drawn(&look(80), broken, status), None, "{broken}");
    }
}

#[test]
fn the_main_screen_is_marked_as_such() {
    let two = [
        monitor(1, "A", (1920, 1080), (0, 0), ""),
        monitor(2, "B", (1920, 1080), (1920, 0), ""),
    ];
    let with = |main: &str| {
        let told = state(&two).replace(
            "\"more_monitors\"",
            &format!("\"main\":{main},\"more_monitors\""),
        );
        map(&look(80), &Json::read(&told).unwrap()).unwrap()
    };
    let text = with(r#"{"id":20,"chosen":false}"#);
    let line = text.lines().find(|line| line.contains("main")).unwrap();
    assert!(
        line.rfind("main") > line.find("1920"),
        "it is on the right: {text}"
    );
    assert_eq!(text.matches("main").count(), 1);
    for none in ["null", r#"{"id":70,"chosen":true}"#] {
        assert_eq!(with(none), mapped(80, &two));
    }
}

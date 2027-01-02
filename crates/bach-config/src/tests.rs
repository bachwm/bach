use crate::Manager;
use crate::referee::{Dice, damaged, random_document, rounds, seed, soup};
use crate::{
    Command, DrawingCard, Error, LOCK_KEY, LidClosed, LidClosedPanel, MAX_BYTES, MAX_COMMAND_BYTES,
    MAX_COMMAND_WORD_BYTES, MAX_COMMAND_WORDS, MAX_ERRORS, MAX_MAIN_SCREENS, MAX_OUTPUT_NAME_BYTES,
    MAX_OUTPUTS, MAX_PROFILE_NAME_CHARACTERS, MAX_PROFILE_OUTPUTS, MAX_PROFILES, Mode, Output,
    Position, PowerButton, Profile, SCALE_ONE, SCALES, SHOWN_MOST, Settings, Switch, TURNS, Turned,
    UnderLoad, X11Apps, profile_name_fits, read, value_in, with_value,
};

fn refused(text: &str) -> Vec<String> {
    match read(text.as_bytes()) {
        Ok(settings) => panic!("{text:?} was read as {settings:?}"),
        Err(errors) => errors.iter().map(Error::to_string).collect(),
    }
}

#[test]
fn a_file_with_only_its_version_gives_the_built_in_settings() {
    let settings = read(b"version 1\n").unwrap();
    assert_eq!(settings, Settings::default());
    assert_eq!(settings.grace_period_ms, None);
}

#[test]
fn the_grace_period_is_read_from_the_file() {
    assert_eq!(
        read(b"version 1\ngrace-period-ms 5000\n")
            .unwrap()
            .grace_period_ms,
        Some(5_000)
    );
    assert_eq!(
        read(b"version 1\ngrace-period-ms 0")
            .unwrap()
            .grace_period_ms,
        Some(0)
    );
    assert_eq!(
        read(b"version 1; grace-period-ms 60000")
            .unwrap()
            .grace_period_ms,
        Some(60_000)
    );
    assert_eq!(
        read("\u{FEFF}// mine\r\nversion 1\r\n\r\n/-grace-period-ms 1\r\ngrace-period-ms 250 // short\r\n".as_bytes())
            .unwrap()
            .grace_period_ms,
        Some(250)
    );
}

#[test]
fn the_first_setting_must_be_the_version() {
    let first = "the first setting in the file must be `version 1`";
    assert_eq!(refused(""), [format!("1:1: {first}")]);
    assert_eq!(refused("// nothing\n"), [format!("1:1: {first}")]);
    assert_eq!(
        refused("\n\ngrace-period-ms 5000\n"),
        [format!("3:1: {first}")]
    );
    assert_eq!(
        refused("grace-period-ms 5000\nversion 1\n"),
        [
            format!("1:1: {first}"),
            "2:1: `version` is the first setting and is given once".to_string()
        ]
    );
    assert_eq!(refused("/-version 1\n"), [format!("1:1: {first}")]);
}

#[test]
fn an_unknown_version_is_refused() {
    assert_eq!(
        refused("version 2\n"),
        ["1:1: Bach does not know settings version 2; it reads version 1"]
    );
    assert_eq!(
        refused("version 0\n"),
        ["1:1: Bach does not know settings version 0; it reads version 1"]
    );
    let takes = "`version` takes one whole number, as in `version 1`";
    assert_eq!(refused("version\n"), [format!("1:1: {takes}")]);
    assert_eq!(refused("version \"1\"\n"), [format!("1:9: {takes}")]);
    assert_eq!(refused("version 1.0\n"), [format!("1:9: {takes}")]);
    assert_eq!(refused("version -1\n"), [format!("1:9: {takes}")]);
    assert_eq!(refused("version 1 1\n"), [format!("1:11: {takes}")]);
    assert_eq!(refused("version one\n"), [format!("1:9: {takes}")]);
    assert_eq!(
        refused("version 1 {\n}\n"),
        ["1:1: `version` takes no block"]
    );
    assert_eq!(
        refused("version 1 kdl=2\n"),
        ["1:11: `version` has no property `kdl`"]
    );
    assert_eq!(
        refused("version 1\nversion 1\n"),
        ["2:1: `version` is the first setting and is given once"]
    );
}

#[test]
fn an_unknown_setting_is_refused_by_name() {
    assert_eq!(
        refused("version 1\ngrace-period 5000\n"),
        ["2:1: Bach has no setting `grace-period`"]
    );
    assert_eq!(
        refused("version 1\ngrace-period-ms 5000 {\n    extra 1\n}\n"),
        ["2:1: `grace-period-ms` takes no block"]
    );
}

#[test]
fn a_setting_given_twice_is_refused_with_the_line_of_the_first() {
    assert_eq!(
        refused("version 1\n\ngrace-period-ms 5000\n// again\ngrace-period-ms 5000\n"),
        ["5:1: `grace-period-ms` is set twice; the first time is on line 3"]
    );
    assert_eq!(
        refused("version 1\ngrace-period-ms 5000; grace-period-ms 1\n"),
        ["2:23: `grace-period-ms` is set twice; the first time is on line 2"]
    );
    assert_eq!(
        read(b"version 1\n/-grace-period-ms 1\ngrace-period-ms 2\n")
            .unwrap()
            .grace_period_ms,
        Some(2)
    );
}

#[test]
fn the_grace_period_takes_one_whole_number_in_its_range() {
    let takes = "`grace-period-ms` takes one whole number from 0 to 60000";
    for (bad, column) in [
        ("grace-period-ms", 1),
        ("grace-period-ms 60001", 17),
        ("grace-period-ms -1", 17),
        ("grace-period-ms 3.5", 17),
        ("grace-period-ms 3000.0", 17),
        ("grace-period-ms \"3000\"", 17),
        ("grace-period-ms #\"3000\"#", 17),
        ("grace-period-ms long", 17),
        ("grace-period-ms 123456789012345678", 17),
        ("grace-period-ms 3000 4000", 22),
        ("grace-period-ms on 4000", 17),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{bad}\n")),
            [format!("2:{column}: {takes}")],
            "{bad}"
        );
    }
    assert_eq!(
        refused("version 1\ngrace-period-ms 1 2 3 4\n"),
        [format!("2:19: {takes}")]
    );
    assert_eq!(
        refused("version 1\ngrace-period-ms ms=3000\n"),
        [
            format!("2:1: {takes}"),
            "2:17: `grace-period-ms` has no property `ms`".to_string()
        ]
    );
    assert_eq!(
        refused("version 1\ngrace-period-ms 3000 unit=ms\n"),
        ["2:22: `grace-period-ms` has no property `unit`"]
    );
}

#[test]
fn every_wrong_setting_is_reported_not_only_the_first() {
    assert_eq!(
        refused("version 3\nsnap on\ngrace-period-ms 99999\ngrace-period-ms 1\nsnap off\n"),
        [
            "1:1: Bach does not know settings version 3; it reads version 1",
            "2:1: Bach has no setting `snap`",
            "3:17: `grace-period-ms` takes one whole number from 0 to 60000",
            "4:1: `grace-period-ms` is set twice; the first time is on line 3",
            "5:1: Bach has no setting `snap`",
        ]
    );
}

#[test]
fn a_mistake_in_how_the_file_is_written_is_reported_alone_with_its_place() {
    assert_eq!(
        refused("version 1\nsnap on\ngrace-period-ms true\nmore {{{\n"),
        ["3:17: `true` is KDL 1; Bach reads KDL 2, and a switch is a word such as `on` or `off`"]
    );
    assert_eq!(
        refused("version 1\ngrace-period-ms 3000 }\n"),
        ["2:22: this `}` has no `{` before it"]
    );
}

#[test]
fn a_setting_cannot_be_switched_off_from_another_line_through_a_comment() {
    assert_eq!(
        refused("version 1\n/- /* explanation\n*/ grace-period-ms 5000\n"),
        [
            "2:4: a comment over several lines stands between settings or at the end of one; a setting cannot go on after it"
        ]
    );
    assert_eq!(
        read(b"version 1\n/* explanation\n*/ grace-period-ms 5000\n")
            .map(|settings| settings.grace_period_ms),
        Ok(Some(5000))
    );
    assert_eq!(
        read(b"version 1\n/- /* explanation */ grace-period-ms 5000\n")
            .map(|settings| settings.grace_period_ms),
        Ok(None)
    );
}

#[test]
fn a_column_counts_characters_not_bytes() {
    assert_eq!(
        refused("version 1\n/* éé😀 */ grace-period-ms \"é\" Foo\n"),
        ["2:31: `Foo` must be written in quotes; only lowercase words joined by dashes go without"]
    );
    assert_eq!(
        refused("version 1\r\n\tgrace-period-ms\tnever\r\n"),
        ["2:18: `grace-period-ms` takes one whole number from 0 to 60000"]
    );
}

#[test]
fn a_byte_order_mark_is_not_counted_as_a_column() {
    assert_eq!(
        refused("\u{FEFF}version 2\n"),
        ["1:1: Bach does not know settings version 2; it reads version 1"]
    );
    assert_eq!(
        refused("\u{FEFF}version 1 Foo\nsnap on\n"),
        ["1:11: `Foo` must be written in quotes; only lowercase words joined by dashes go without"]
    );
    assert_eq!(
        refused("\u{FEFF}version 1\nsnap on\n"),
        ["2:1: Bach has no setting `snap`"]
    );
    assert_eq!(
        refused("\u{FEFF}"),
        ["1:1: the first setting in the file must be `version 1`"]
    );
}

#[test]
fn at_most_thirty_two_errors_are_reported() {
    let text = format!("version 1\n{}", "nothing 1\n".repeat(100));
    let errors = read(text.as_bytes()).unwrap_err();
    assert_eq!(errors.len(), MAX_ERRORS);
    assert_eq!(errors[31].line, 33);
}

#[test]
fn a_file_at_the_size_limit_is_read_and_a_larger_one_is_not() {
    let head = "version 1\n";
    let mut text = String::from(head);
    text.push_str(&"// filler\n".repeat((MAX_BYTES - head.len()) / 10));
    text.push_str(&" ".repeat(MAX_BYTES - text.len()));
    assert_eq!(text.len(), MAX_BYTES);
    assert_eq!(read(text.as_bytes()), Ok(Settings::default()));
    text.push(' ');
    assert_eq!(
        refused(&text),
        ["1:1: the file is larger than 262144 bytes"]
    );
}

#[test]
fn a_file_that_is_not_text_is_refused_where_the_text_ends() {
    let errors = read(b"version 1\ngrace-period-ms \xFF\xFE\n").unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].to_string(), "2:17: the file is not UTF-8 text");
    let errors = read(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]).unwrap_err();
    assert_eq!(
        errors[0].to_string(),
        "1:1: the character U+007F is not allowed in this file"
    );
    let errors = read(&[0xFF, 0xD8, 0xFF, 0xE0]).unwrap_err();
    assert_eq!(errors[0].to_string(), "1:1: the file is not UTF-8 text");
}

#[test]
fn a_file_in_another_format_is_refused_with_one_error() {
    let json = "{\n  \"grace-period-ms\": 3000\n}\n";
    assert_eq!(refused(json), ["1:1: this `{` has no setting before it"]);
    let toml = "version = 1\ngrace-period-ms = 3000\n";
    assert_eq!(
        refused(toml),
        ["1:9: a property is written `name=value`, with no space around `=`"]
    );
    let ini = "[bach]\ngrace=3000\n";
    assert_eq!(
        refused(ini),
        ["1:1: `[` is not used in Bach's settings; write other text in quotes"]
    );
    let kdl_1 = "version 1\nlid-closed-panel false\n";
    assert_eq!(
        refused(kdl_1),
        ["2:18: `false` is KDL 1; Bach reads KDL 2, and a switch is a word such as `on` or `off`"]
    );
}

fn checked(bytes: &[u8]) {
    if let Err(errors) = read(bytes) {
        assert!(!errors.is_empty() && errors.len() <= MAX_ERRORS);
        let lines = bytes.iter().filter(|b| **b == b'\n').count() + 1;
        for error in errors {
            assert!(
                error.line >= 1 && error.line <= lines,
                "{error} in {bytes:?}"
            );
            assert!(
                error.column >= 1 && error.column <= bytes.len() + 1,
                "{error} in {bytes:?}"
            );
            assert!(!error.message.is_empty());
        }
    }
}

#[test]
fn no_input_makes_the_reader_panic() {
    let reader = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| {
            let mut dice = Dice::new(seed(4));
            for _ in 0..rounds(30_000) {
                let (_, text) = random_document(&mut dice);
                checked(format!("version 1\n{text}").as_bytes());
                checked(damaged(&text, &mut dice).as_bytes());
                checked(soup(&mut dice).as_bytes());
                let mut bytes = damaged(&text, &mut dice).into_bytes();
                for _ in 0..dice.roll(4) {
                    let at = dice.roll(bytes.len().max(1));
                    if let Some(byte) = bytes.get_mut(at) {
                        *byte = dice.roll(256) as u8;
                    }
                }
                checked(&bytes);
                let noise: Vec<u8> = (0..dice.roll(64)).map(|_| dice.roll(256) as u8).collect();
                checked(&noise);
            }
        })
        .unwrap();
    reader.join().unwrap();
}

#[test]
fn reading_the_same_file_twice_gives_the_same_settings_or_the_same_errors() {
    let mut dice = Dice::new(5);
    for _ in 0..5_000 {
        let (_, text) = random_document(&mut dice);
        let text = format!("version 1\ngrace-period-ms {}\n{text}", dice.roll(70_000));
        assert_eq!(read(text.as_bytes()), read(text.as_bytes()));
    }
}

fn outputs(text: &str) -> Vec<Output> {
    read(text.as_bytes()).unwrap().outputs
}

fn output(name: &str, scale_120: Option<u32>, turned: Option<Turned>) -> Output {
    Output {
        name: name.to_string(),
        scale_120,
        turned,
        mirror: None,
        mode: None,
        position: None,
        screen: None,
        flipped: None,
    }
}

fn mirror(name: &str, copied: &str, turned: Option<Turned>) -> Output {
    Output {
        name: name.to_string(),
        scale_120: None,
        turned,
        mirror: Some(copied.to_string()),
        mode: None,
        position: None,
        screen: None,
        flipped: None,
    }
}

#[test]
fn a_file_without_output_blocks_names_no_monitor() {
    assert_eq!(outputs("version 1\ngrace-period-ms 5\n"), []);
    assert_eq!(Settings::default().outputs, []);
}

#[test]
fn an_output_block_gives_one_monitor_its_scale_and_its_turn() {
    assert_eq!(
        outputs("version 1\noutput \"DEL-U2720Q-7XYZ\" {\n    scale 1.5\n    turned right\n}\n"),
        [output("DEL-U2720Q-7XYZ", Some(180), Some(Turned::Right))]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { turned left; scale 2 }\n"),
        [output("a", Some(240), Some(Turned::Left))]
    );
    assert_eq!(
        outputs("version 1\noutput #\"a \"b\" c\"# { turned upside-down }\n"),
        [output("a \"b\" c", None, Some(Turned::UpsideDown))]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { scale 3 }\n"),
        [output("a", Some(360), None)]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" {\n}\noutput \"b\" { /-scale 2\n }\n"),
        [output("a", None, None), output("b", None, None)]
    );
}

#[test]
fn output_blocks_are_kept_in_the_order_of_the_file_among_the_other_settings() {
    let settings = read(
        b"version 1\noutput \"b\" { scale 1 }\ngrace-period-ms 9\noutput \"a\" { scale 1.25 }\n",
    )
    .unwrap();
    assert_eq!(settings.grace_period_ms, Some(9));
    assert_eq!(
        settings.outputs,
        [output("b", Some(120), None), output("a", Some(150), None)]
    );
}

#[test]
fn every_scale_step_is_written_one_way_and_counted_in_120ths() {
    assert_eq!(SCALE_ONE, 120);
    let steps: Vec<u32> = SCALES.iter().map(|(_, scale)| *scale).collect();
    assert_eq!(steps, [120, 150, 180, 210, 240, 270, 300, 330, 360]);
    for (written, scale) in SCALES {
        assert_eq!(
            outputs(&format!("version 1\noutput \"a\" {{ scale {written} }}\n")),
            [output("a", Some(scale), None)]
        );
        let as_number: f64 = written.parse().unwrap();
        assert_eq!(f64::from(scale), as_number * f64::from(SCALE_ONE));
        assert!(crate::SCALE_TAKES.contains(written), "{written}");
    }
    for (bad, column) in [
        ("scale", 14),
        ("scale 1.0", 20),
        ("scale 1.50", 20),
        ("scale 2.00", 20),
        ("scale 0.75", 20),
        ("scale 0", 20),
        ("scale 1.1", 20),
        ("scale 3.25", 20),
        ("scale 4", 20),
        ("scale -1", 20),
        ("scale \"1.5\"", 20),
        ("scale on", 20),
        ("scale 1 2", 22),
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ {bad} }}\n")),
            [format!("2:{column}: {}", crate::SCALE_TAKES)],
            "{bad}"
        );
    }
}

#[test]
fn a_turn_is_one_of_three_words_without_quotes() {
    for (written, turned) in TURNS {
        assert_eq!(
            outputs(&format!("version 1\noutput \"a\" {{ turned {written} }}\n")),
            [output("a", None, Some(turned))]
        );
        assert!(crate::TURNED_TAKES.contains(written), "{written}");
    }
    for (bad, column) in [
        ("turned", 14),
        ("turned \"right\"", 21),
        ("turned 90", 21),
        ("turned normal", 21),
        ("turned none", 21),
        ("turned up", 21),
        ("turned upside", 21),
        ("turned right left", 27),
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ {bad} }}\n")),
            [format!("2:{column}: {}", crate::TURNED_TAKES)],
            "{bad}"
        );
    }
}

#[test]
fn the_settings_of_a_block_take_no_property_and_no_block_of_their_own() {
    assert_eq!(
        refused("version 1\noutput \"a\" { scale 2 by=hand }\n"),
        ["2:22: `scale` has no property `by`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    turned right { scale 2 }\n}\n"),
        ["3:5: `turned` takes no block"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    scale 2 {\n    }\n    turned left\n}\n"),
        ["3:5: `scale` takes no block"]
    );
}

#[test]
fn an_output_block_knows_only_its_own_settings_each_once() {
    assert_eq!(
        refused(
            "version 1\noutput \"a\" {\n    scale 2\n    vrr on\n    scale 1\n    grace-period-ms 5\n}\n"
        ),
        [
            "4:5: an `output` block has no setting `vrr`",
            "5:5: `scale` is set twice in this block; the first time is on line 3",
            "6:5: an `output` block has no setting `grace-period-ms`",
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { turned left; turned left }\n"),
        ["2:27: `turned` is set twice in this block; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { scale 9; scale 2 }\n"),
        [
            format!("2:20: {}", crate::SCALE_TAKES),
            "2:23: `scale` is set twice in this block; the first time is on line 2".to_string()
        ]
    );
    assert_eq!(
        refused("version 1\nscale 2\nturned right\n"),
        [
            "2:1: Bach has no setting `scale`",
            "3:1: Bach has no setting `turned`"
        ]
    );
}

#[test]
fn an_output_block_is_named_by_one_text_and_has_a_block() {
    let takes = crate::OUTPUT_TAKES;
    let block = crate::OUTPUT_BLOCK;
    assert!(takes.contains(&MAX_OUTPUT_NAME_BYTES.to_string()));
    for (bad, column) in [
        ("output { scale 2 }", 1),
        ("output \"\" { scale 2 }", 8),
        ("output work { scale 2 }", 8),
        ("output 1 { scale 2 }", 8),
        ("output \"a\" \"b\" { scale 2 }", 12),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{bad}\n")),
            [format!("2:{column}: {takes}")],
            "{bad}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\"\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\noutput\n"),
        [format!("2:1: {takes}"), format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" scale=2 { turned left }\n"),
        ["2:12: `output` has no property `scale`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" /-{ scale 2 }\n"),
        [format!("2:1: {block}")]
    );
    let longest = "m".repeat(MAX_OUTPUT_NAME_BYTES);
    assert_eq!(
        outputs(&format!("version 1\noutput \"{longest}\" {{ scale 2 }}\n")),
        [output(&longest, Some(240), None)]
    );
    assert_eq!(
        refused(&format!("version 1\noutput \"{longest}m\" {{ scale 2 }}\n")),
        [format!("2:8: {takes}")]
    );
    let wide = "é".repeat(MAX_OUTPUT_NAME_BYTES / 2);
    assert_eq!(
        outputs(&format!("version 1\noutput \"{wide}\" {{ }}\n")).len(),
        1
    );
    assert_eq!(
        refused(&format!("version 1\noutput \"{wide}é\" {{ }}\n")),
        [format!("2:8: {takes}")]
    );
}

#[test]
fn two_blocks_for_one_monitor_are_refused_with_the_line_of_the_first() {
    assert_eq!(
        refused(
            "version 1\n\noutput \"a\" { scale 2 }\noutput \"b\" { scale 2 }\noutput \"a\" { turned left }\n"
        ),
        ["5:1: the monitor \"a\" has two `output` blocks; the first is on line 3"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { scale 9 }\noutput \"a\" { }\n"),
        [
            format!("2:20: {}", crate::SCALE_TAKES),
            "3:1: the monitor \"a\" has two `output` blocks; the first is on line 2".to_string()
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { }\noutput #\"a\"# { }\noutput \"\\u{61}\" { }\n"),
        [
            "3:1: the monitor \"a\" has two `output` blocks; the first is on line 2",
            "4:1: the monitor \"a\" has two `output` blocks; the first is on line 2"
        ]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { }\noutput \"A\" { }\noutput \"a \" { }\n").len(),
        3
    );
}

#[test]
fn a_block_can_say_which_monitor_it_mirrors() {
    assert_eq!(
        outputs("version 1\noutput \"EPS-PROJECTOR-0042\" {\n    mirror \"BOE-0A1B\"\n}\n"),
        [mirror("EPS-PROJECTOR-0042", "BOE-0A1B", None)]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { turned upside-down; mirror #\"b \"c\"\"# }\n"),
        [mirror("a", "b \"c\"", Some(Turned::UpsideDown))]
    );
    assert_eq!(
        outputs(
            "version 1\noutput \"a\" { mirror \"c\" }\noutput \"b\" { mirror \"c\"; turned left }\noutput \"c\" { scale 2; turned right }\n"
        ),
        [
            mirror("a", "c", None),
            mirror("b", "c", Some(Turned::Left)),
            output("c", Some(240), Some(Turned::Right))
        ]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { mirror \"A\" }\noutput \"b\" { mirror \"a \" }\n"),
        [mirror("a", "A", None), mirror("b", "a ", None)]
    );
    let longest = "m".repeat(MAX_OUTPUT_NAME_BYTES);
    assert_eq!(
        outputs(&format!(
            "version 1\noutput \"a\" {{ mirror \"{longest}\" }}\n"
        )),
        [mirror("a", &longest, None)]
    );
}

#[test]
fn mirror_takes_the_name_of_one_monitor_in_quotes() {
    let takes = crate::MIRROR_TAKES;
    assert!(takes.contains(&MAX_OUTPUT_NAME_BYTES.to_string()));
    let too_long = format!("mirror \"{}\"", "m".repeat(MAX_OUTPUT_NAME_BYTES + 1));
    let too_wide = format!("mirror \"{}\"", "é".repeat(MAX_OUTPUT_NAME_BYTES / 2 + 1));
    for (bad, column) in [
        ("mirror", 14),
        ("mirror \"\"", 21),
        ("mirror projector", 21),
        ("mirror 1", 21),
        ("mirror on", 21),
        ("mirror \"b\" \"c\"", 25),
        (too_long.as_str(), 21),
        (too_wide.as_str(), 21),
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ {bad} }}\n")),
            [format!("2:{column}: {takes}")],
            "{bad}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\" { mirror \"b\" fitted=on }\n"),
        ["2:25: `mirror` has no property `fitted`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    mirror \"b\" { turned left }\n}\n"),
        ["3:5: `mirror` takes no block"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    mirror \"b\"\n    mirror \"c\"\n}\n"),
        ["4:5: `mirror` is set twice in this block; the first time is on line 3"]
    );
    assert_eq!(
        refused("version 1\nmirror \"b\"\n"),
        ["2:1: Bach has no setting `mirror`"]
    );
}

#[test]
fn a_block_with_mirror_takes_no_scale() {
    let both = |line: usize| {
        format!(
            "`scale` and `mirror` cannot be in one block (the other is on line {line}): a monitor that mirrors another shows that monitor's picture, fitted to its own screen"
        )
    };
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    scale 2\n    turned left\n    mirror \"b\"\n}\n"),
        [format!("5:5: {}", both(3))]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    mirror \"b\"\n    scale 1\n}\n"),
        [format!("4:5: {}", both(3))]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { scale 9; mirror b }\n"),
        [
            format!("2:20: {}", crate::SCALE_TAKES),
            format!("2:23: {}", both(2)),
            format!("2:30: {}", crate::MIRROR_TAKES),
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mirror \"b\"; scale 2; scale 3 }\n"),
        [
            format!("2:26: {}", both(2)),
            "2:35: `scale` is set twice in this block; the first time is on line 2".to_string(),
        ]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { mirror \"b\" }\noutput \"b\" { scale 2 }\n"),
        [mirror("a", "b", None), output("b", Some(240), None)]
    );
}

#[test]
fn a_monitor_cannot_mirror_itself() {
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    turned left\n    mirror \"a\"\n}\n"),
        ["4:5: the monitor \"a\" cannot mirror itself"]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" { mirror #\"a\"# }\noutput \"b\" { mirror \"\\u{62}\" }\n"
        ),
        [
            "2:14: the monitor \"a\" cannot mirror itself",
            "3:14: the monitor \"b\" cannot mirror itself"
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mirror \"a\" }\noutput \"b\" { mirror \"a\" }\n"),
        ["2:14: the monitor \"a\" cannot mirror itself"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { }\noutput \"a\" {\n    mirror \"a\"\n}\n"),
        [
            "4:5: the monitor \"a\" cannot mirror itself",
            "3:1: the monitor \"a\" has two `output` blocks; the first is on line 2"
        ]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"b\" { mirror \"a\" }\noutput \"a\" { }\noutput \"a\" { mirror \"a\" }\n"
        ),
        [
            "4:14: the monitor \"a\" cannot mirror itself",
            "4:1: the monitor \"a\" has two `output` blocks; the first is on line 3"
        ]
    );
}

#[test]
fn a_monitor_that_mirrors_another_cannot_be_mirrored() {
    let chained = |name: &str, line: usize| {
        format!(
            "the monitor {name:?} mirrors another monitor itself (line {line}); only a monitor that shows its own picture can be mirrored"
        )
    };
    assert_eq!(
        refused(
            "version 1\noutput \"a\" { mirror \"b\" }\n\noutput \"b\" {\n    turned left\n    mirror \"c\"\n}\noutput \"c\" { }\n"
        ),
        [format!("2:14: {}", chained("b", 6))]
    );
    assert_eq!(
        refused("version 1\noutput \"b\" { mirror \"c\" }\noutput \"a\" { mirror \"b\" }\n"),
        [format!("3:14: {}", chained("b", 2))]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mirror \"b\" }\noutput \"b\" { mirror \"a\" }\n"),
        [
            format!("2:14: {}", chained("b", 3)),
            format!("3:14: {}", chained("a", 2))
        ]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" { mirror \"b\" }\noutput \"d\" { mirror \"b\" }\noutput \"b\" { mirror \"c\" }\n"
        ),
        [
            format!("2:14: {}", chained("b", 4)),
            format!("3:14: {}", chained("b", 4))
        ]
    );
    assert_eq!(
        refused(
            "version 1\nsnap on\noutput \"a\" { mirror \"b\" }\noutput \"b\" { mirror \"c\" }\noutput \"e\" { scale 9 }\n"
        ),
        [
            "2:1: Bach has no setting `snap`".to_string(),
            format!("5:20: {}", crate::SCALE_TAKES),
            format!("3:14: {}", chained("b", 4)),
        ]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" { mirror \"b\" }\noutput \"b\" { }\noutput \"b\" { mirror \"c\" }\n"
        ),
        ["4:1: the monitor \"b\" has two `output` blocks; the first is on line 3"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mirror \"b\" }\noutput \"b\" { mirror c }\n"),
        [format!("3:21: {}", crate::MIRROR_TAKES)]
    );
}

#[test]
fn a_mirror_past_the_limit_of_blocks_is_still_checked() {
    let mut text = String::from("version 1\n");
    for number in 0..MAX_OUTPUTS {
        text.push_str(&format!("output \"m{number}\" {{ }}\n"));
    }
    text.push_str("output \"x\" { mirror \"y\" }\noutput \"y\" { mirror \"m0\" }\n");
    assert_eq!(
        refused(&text),
        [
            "66:1: the file has more than 64 `output` blocks",
            "66:14: the monitor \"y\" mirrors another monitor itself (line 67); only a monitor that shows its own picture can be mirrored",
        ]
    );
}

fn shaped(
    name: &str,
    mode: Option<Mode>,
    position: Option<Position>,
    screen: Option<Switch>,
) -> Output {
    Output {
        mode,
        position,
        screen,
        ..output(name, None, None)
    }
}

fn mode(width: u32, height: u32, refresh_mhz: Option<u32>) -> Option<Mode> {
    Some(Mode {
        width,
        height,
        refresh_mhz,
    })
}

fn at(x: i32, y: i32) -> Option<Position> {
    Some(Position { x, y })
}

#[test]
fn a_block_can_give_a_monitor_its_mode_and_its_position_and_switch_it_off() {
    assert_eq!(
        outputs(
            "version 1\n\noutput \"DEL-U2720Q-7XYZ123\" {\n    mode \"3840x2160@60\"\n    scale 1.5\n    position x=0 y=0\n}\n\noutput \"BOE-0A1B\" {\n    position x=2560 y=0\n}\n\noutput \"EPS-PROJECTOR-0042\" {\n    screen off\n}\n"
        ),
        [
            Output {
                scale_120: Some(180),
                ..shaped(
                    "DEL-U2720Q-7XYZ123",
                    mode(3840, 2160, Some(60_000)),
                    at(0, 0),
                    None
                )
            },
            shaped("BOE-0A1B", None, at(2560, 0), None),
            shaped("EPS-PROJECTOR-0042", None, None, Some(Switch::Off)),
        ]
    );
    assert_eq!(
        outputs(
            "version 1\noutput \"a\" { screen on; position y=-1440 x=0; mode \"1920x1080\"; turned left }\n"
        ),
        [Output {
            turned: Some(Turned::Left),
            ..shaped("a", mode(1920, 1080, None), at(0, -1440), Some(Switch::On))
        }]
    );
    assert_eq!(
        outputs("version 1\noutput \"a\" { scale 2 }\n"),
        [output("a", Some(240), None)]
    );
}

#[test]
fn a_mode_is_one_text_with_a_size_and_perhaps_a_rate() {
    for (written, width, height, rate) in [
        ("1x1", 1, 1, None),
        ("16384x16384", 16_384, 16_384, None),
        ("2560x1440@144", 2560, 1440, Some(144_000)),
        ("1920x1080@59.94", 1920, 1080, Some(59_940)),
        ("2560x1440@143.912", 2560, 1440, Some(143_912)),
        ("1920x1080@60.000", 1920, 1080, Some(60_000)),
        ("1920x1080@60.0", 1920, 1080, Some(60_000)),
        ("1920x1080@29.9", 1920, 1080, Some(29_900)),
        ("640x480@1", 640, 480, Some(1_000)),
        ("640x480@1000", 640, 480, Some(1_000_000)),
        ("640x480@1000.000", 640, 480, Some(1_000_000)),
        ("1080x1920@75.05", 1080, 1920, Some(75_050)),
    ] {
        assert_eq!(
            outputs(&format!(
                "version 1\noutput \"a\" {{ mode \"{written}\" }}\n"
            )),
            [shaped("a", mode(width, height, rate), None, None)],
            "{written}"
        );
    }
    for wrong in [
        "",
        "x",
        "1920",
        "1920x",
        "x1080",
        "@60",
        "1920X1080",
        "1920×1080",
        "1920*1080",
        "1920 x 1080",
        " 1920x1080",
        "1920x1080 ",
        "1920x1080x24",
        "01920x1080",
        "1920x01080",
        "0x1080",
        "1920x0",
        "16385x1080",
        "1920x16385",
        "100000x1",
        "-1920x1080",
        "+1920x1080",
        "1920.0x1080",
        "１９２０x1080",
        "1920x1080@",
        "1920x1080@60Hz",
        "1920x1080@60@60",
        "1920x1080@60.",
        "1920x1080@.5",
        "1920x1080@60.0000",
        "1920x1080@060",
        "1920x1080@0",
        "1920x1080@0.999",
        "1920x1080@1000.001",
        "1920x1080@1001",
        "1920x1080@10000",
        "1920x1080@-60",
        "1920x1080@6e1",
        "1920x1080@60,0",
        "1920x1080@6０",
        "1920x1080i",
        "1920x1080@60i",
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ mode \"{wrong}\" }}\n")),
            [format!("2:19: {}", crate::MODE_TAKES)],
            "{wrong:?}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\" { mode 1920 }\n"),
        [format!("2:19: {}", crate::MODE_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode right }\n"),
        [format!("2:19: {}", crate::MODE_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode }\n"),
        [format!("2:14: {}", crate::MODE_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode \"1920x1080\" \"1280x720\" }\n"),
        [format!("2:31: {}", crate::MODE_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode \"1920x1080\" hz=60 }\n"),
        ["2:31: `mode` has no property `hz`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    mode \"1920x1080\" {\n    }\n}\n"),
        ["3:5: `mode` takes no block"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode \"1920x1080\"; mode \"1280x720\" }\n"),
        ["2:32: `mode` is set twice in this block; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nmode \"1920x1080\"\n"),
        ["2:1: Bach has no setting `mode`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { mode 1920x1080 }\n").len(),
        1
    );
}

#[test]
fn a_mode_without_quotes_is_told_to_go_in_quotes() {
    for written in [
        "1920x1080",
        "1920x1080@60",
        "1920x1080@60Hz",
        "3840x2160@59.94",
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ mode {written} }}\n")),
            [format!(
                "2:19: `{written}` is not a number Bach reads; write plain digits such as `3000` or `1.5`, with at most 18 digits before the point and 9 after; a text goes in quotes"
            )]
        );
    }
}

#[test]
fn a_position_is_two_whole_numbers_named_x_and_y() {
    for (written, x, y) in [
        ("x=0 y=0", 0, 0),
        ("y=0 x=0", 0, 0),
        ("x=2560 y=-1440", 2560, -1440),
        ("x=-1000000 y=1000000", -1_000_000, 1_000_000),
        ("x=1000000 y=-1000000", 1_000_000, -1_000_000),
        ("x=-1 y=7", -1, 7),
    ] {
        assert_eq!(
            outputs(&format!(
                "version 1\noutput \"a\" {{ position {written} }}\n"
            )),
            [shaped("a", None, at(x, y), None)],
            "{written}"
        );
    }
    let takes = |column: usize| vec![format!("2:{column}: {}", crate::POSITION_TAKES)];
    for (wrong, column) in [
        ("", 14),
        ("x=0", 14),
        ("y=0", 14),
        ("0 0", 23),
        ("x=0 0", 27),
        ("x=0 y=0 5", 31),
        ("x=1.5 y=0", 23),
        ("x=0 y=0.0", 27),
        ("x=\"0\" y=0", 23),
        ("x=left y=0", 23),
        ("x=-0 y=0", 23),
        ("x=0 y=-0", 27),
        ("x=1000001 y=0", 23),
        ("x=0 y=-1000001", 27),
        ("x=99999999999 y=0", 23),
    ] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ position {wrong} }}\n")),
            takes(column),
            "{wrong:?}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\" { position x=0 y=0 z=0 }\n"),
        ["2:31: `position` has no property `z`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { position x=0 x=5 y=0 }\n"),
        ["2:27: `x` is given twice in `position`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { position x=0 y=1 y=1 }\n"),
        ["2:31: `y` is given twice in `position`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { position x=0 x=5 }\n"),
        [
            "2:27: `x` is given twice in `position`".to_string(),
            format!("2:14: {}", crate::POSITION_TAKES)
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    position x=0 y=0 {\n    }\n}\n"),
        ["3:5: `position` takes no block"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { position x=0 y=0; position x=1 y=1 }\n"),
        ["2:32: `position` is set twice in this block; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nposition x=0 y=0\n"),
        ["2:1: Bach has no setting `position`"]
    );
}

#[test]
fn two_monitors_may_be_given_the_same_position() {
    assert_eq!(
        outputs(
            "version 1\noutput \"home\" { position x=0 y=0 }\noutput \"office\" { position x=0 y=0 }\n"
        ),
        [
            shaped("home", None, at(0, 0), None),
            shaped("office", None, at(0, 0), None)
        ]
    );
}

#[test]
fn a_picture_is_flipped_with_one_of_two_words_without_quotes() {
    assert_eq!(
        outputs(
            "version 1\noutput \"a\" { flipped yes; turned right }\noutput \"b\" { flipped no }\noutput \"c\" { mirror \"a\"; flipped yes }\n"
        ),
        [
            Output {
                flipped: Some(true),
                ..output("a", None, Some(Turned::Right))
            },
            Output {
                flipped: Some(false),
                ..output("b", None, None)
            },
            Output {
                flipped: Some(true),
                ..mirror("c", "a", None)
            },
        ]
    );
    let takes = "`flipped` takes one of the words `yes` and `no`, without quotes";
    for wrong in ["\"yes\"", "1", "on", "yess", "y"] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ flipped {wrong} }}\n")),
            [format!("2:22: {takes}")],
            "{wrong}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\" { flipped }\n"),
        [format!("2:14: {takes}")]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { flipped yes; flipped no }\n"),
        ["2:27: `flipped` is set twice in this block; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nflipped yes\n"),
        ["2:1: Bach has no setting `flipped`"]
    );
    assert_eq!(crate::flipped_written("yes"), Some(true));
    assert_eq!(crate::flipped_written("no"), Some(false));
    assert_eq!(crate::flipped_written("maybe"), None);
}

#[test]
fn a_screen_is_switched_with_one_of_two_words_without_quotes() {
    assert_eq!(
        outputs("version 1\noutput \"a\" { screen off }\noutput \"b\" { screen on }\n"),
        [
            shaped("a", None, None, Some(Switch::Off)),
            shaped("b", None, None, Some(Switch::On))
        ]
    );
    for wrong in ["\"off\"", "dark", "0", "no", "offf", "o"] {
        assert_eq!(
            refused(&format!("version 1\noutput \"a\" {{ screen {wrong} }}\n")),
            [format!("2:21: {}", crate::SCREEN_TAKES)],
            "{wrong}"
        );
    }
    assert_eq!(
        refused("version 1\noutput \"a\" { screen }\n"),
        [format!("2:14: {}", crate::SCREEN_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { screen off on }\n"),
        [format!("2:25: {}", crate::SCREEN_TAKES)]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { screen off for=now }\n"),
        ["2:25: `screen` has no property `for`"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    screen off {\n    }\n}\n"),
        ["3:5: `screen` takes no block"]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { screen off; screen on }\n"),
        ["2:26: `screen` is set twice in this block; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nscreen off\n"),
        ["2:1: Bach has no setting `screen`"]
    );
}

#[test]
fn a_block_with_mirror_takes_no_position_and_may_take_the_rest() {
    let both = |line: usize| {
        format!(
            "`position` and `mirror` cannot be in one block (the other is on line {line}): a monitor that mirrors another takes no spot on the desktop"
        )
    };
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    position x=0 y=0\n    mirror \"b\"\n}\n"),
        [format!("4:5: {}", both(3))]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" {\n    mirror \"b\"\n    turned left\n    position x=0 y=0\n}\n"
        ),
        [format!("5:5: {}", both(3))]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" {\n    scale 2\n    position x=0 y=0\n    mirror \"b\"\n}\n"
        ),
        [
            "5:5: `scale` and `mirror` cannot be in one block (the other is on line 3): a monitor that mirrors another shows that monitor's picture, fitted to its own screen".to_string(),
            format!("5:5: {}", both(4)),
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" {\n    position x=0\n    mirror \"b\"\n}\n"),
        [
            format!("3:5: {}", crate::POSITION_TAKES),
            format!("4:5: {}", both(3)),
        ]
    );
    assert_eq!(
        refused(
            "version 1\noutput \"a\" {\n    mirror \"b\"\n    position x=0 y=0 z=0\n    position x=1.5 y=0\n}\n"
        ),
        [
            format!("4:5: {}", both(3)),
            "4:22: `position` has no property `z`".to_string(),
            "5:5: `position` is set twice in this block; the first time is on line 4".to_string(),
        ]
    );
    let mut many = String::from("version 1\n");
    for number in 0..MAX_OUTPUTS {
        many.push_str(&format!("output \"m{number}\" {{ }}\n"));
    }
    many.push_str("output \"x\" { position x=0 y=0; mirror \"m0\" }\n");
    assert_eq!(
        refused(&many),
        [
            "66:1: the file has more than 64 `output` blocks".to_string(),
            format!("66:32: {}", both(66)),
        ]
    );
    assert_eq!(
        outputs(
            "version 1\noutput \"a\" { mirror \"b\"; mode \"1280x720@60\"; screen off; turned right }\n"
        ),
        [Output {
            mode: mode(1280, 720, Some(60_000)),
            screen: Some(Switch::Off),
            ..mirror("a", "b", Some(Turned::Right))
        }]
    );
}

#[test]
fn a_mistake_inside_a_block_is_reported_beside_the_others() {
    assert_eq!(
        refused(
            "version 1\nsnap on\noutput \"a\" { scale 9; turned right }\noutput \"b\" { turned around }\n"
        ),
        [
            "2:1: Bach has no setting `snap`".to_string(),
            format!("3:20: {}", crate::SCALE_TAKES),
            format!("4:21: {}", crate::TURNED_TAKES),
        ]
    );
}

#[test]
fn at_most_sixty_four_monitors_are_named() {
    let blocks = |count: usize| {
        let mut text = String::from("version 1\n");
        for number in 0..count {
            text.push_str(&format!("output \"m{number}\" {{ scale 2 }}\n"));
        }
        text
    };
    assert_eq!(MAX_OUTPUTS, 64);
    assert_eq!(outputs(&blocks(MAX_OUTPUTS)).len(), MAX_OUTPUTS);
    assert_eq!(
        refused(&blocks(MAX_OUTPUTS + 1)),
        ["66:1: the file has more than 64 `output` blocks"]
    );
    assert_eq!(
        refused(&blocks(MAX_OUTPUTS + 9)),
        ["66:1: the file has more than 64 `output` blocks"]
    );
}

#[test]
fn a_block_past_the_limit_that_is_named_twice_is_still_reported() {
    let mut text = String::from("version 1\n");
    for number in 0..MAX_OUTPUTS {
        text.push_str(&format!("output \"m{number}\" {{ }}\n"));
    }
    text.push_str("output \"extra\" { }\noutput \"m3\" { }\noutput \"extra\" { }\n");
    assert_eq!(
        refused(&text),
        [
            "66:1: the file has more than 64 `output` blocks",
            "67:1: the monitor \"m3\" has two `output` blocks; the first is on line 5",
            "68:1: the monitor \"extra\" has two `output` blocks; the first is on line 66",
        ]
    );
}

#[test]
fn blocks_past_the_limit_are_not_checked_against_each_other_for_one_monitor() {
    let mut text = String::from("version 1\nname \"big\" \"m0\"\n");
    for number in 0..5000 {
        text.push_str(&format!("output \"m{number}\" {{ }}\n"));
    }
    text.push_str("output \"big\" { }\n");
    assert_eq!(
        refused(&text),
        ["67:1: the file has more than 64 `output` blocks"]
    );
}

#[test]
fn the_place_of_a_line_is_worked_out_only_for_the_errors_that_are_reported() {
    let (read, looked) =
        crate::examine(b"version 1\ngrace-period-ms 5\noutput \"a\" { scale 2; turned left }\n");
    assert!(read.is_ok());
    assert_eq!(looked, 0);

    let mut many = String::from("version 1\n");
    while many.len() + 40 <= MAX_BYTES {
        many.push_str("output \"a\" { scale 1; turned left }\n");
    }
    let (read, looked) = crate::examine(many.as_bytes());
    let errors = read.unwrap_err();
    assert_eq!(errors.len(), MAX_ERRORS);
    assert!(looked <= 2 * MAX_ERRORS, "{looked}");

    let mut twice = String::from("version 1\n");
    while twice.len() + 40 <= MAX_BYTES {
        twice.push_str("output \"b\" { scale 1; scale 1 }\n");
    }
    let (read, looked) = crate::examine(twice.as_bytes());
    assert_eq!(read.unwrap_err().len(), MAX_ERRORS);
    assert!(looked <= 2 * MAX_ERRORS, "{looked}");

    let mut chained = String::from("version 1\n");
    let mut number = 0;
    while chained.len() + 40 <= MAX_BYTES {
        chained.push_str(&format!(
            "output \"m{number}\" {{ mirror \"m{}\" }}\n",
            number + 1
        ));
        number += 1;
    }
    let (read, looked) = crate::examine(chained.as_bytes());
    assert_eq!(read.unwrap_err().len(), MAX_ERRORS);
    assert!(looked <= 2 * MAX_ERRORS, "{looked}");

    let mut mirrors = String::from("version 1\n");
    for number in 0..MAX_OUTPUTS - 1 {
        mirrors.push_str(&format!("output \"m{number}\" {{ mirror \"own\" }}\n"));
    }
    let (read, looked) = crate::examine(mirrors.as_bytes());
    assert_eq!(read.unwrap().outputs.len(), MAX_OUTPUTS - 1);
    assert_eq!(looked, 0);

    let mut plain = String::from("version 1\n");
    while plain.len() + 20 <= MAX_BYTES {
        plain.push_str("grace-period-ms 1\n");
    }
    let (read, looked) = crate::examine(plain.as_bytes());
    assert_eq!(read.unwrap_err().len(), MAX_ERRORS);
    assert!(looked <= 2 * MAX_ERRORS, "{looked}");
}

#[test]
fn a_command_reads_a_value_with_the_words_of_the_file() {
    assert_eq!(
        crate::mode_written("2560x1440@143.912"),
        Some(Mode {
            width: 2560,
            height: 1440,
            refresh_mhz: Some(143_912),
        })
    );
    assert_eq!(
        crate::mode_written("1920x1080"),
        Some(Mode {
            width: 1920,
            height: 1080,
            refresh_mhz: None,
        })
    );
    assert_eq!(crate::mode_written("1920 x 1080"), None);
    assert_eq!(crate::mode_written("01920x1080"), None);
    assert_eq!(crate::scale_written("1.5"), Some(180));
    assert_eq!(crate::scale_written("1.4"), None);
    assert_eq!(
        crate::turned_written("upside-down"),
        Some(Turned::UpsideDown)
    );
    assert_eq!(crate::turned_written("Right"), None);
    assert_eq!(crate::coordinate_written("-2560"), Some(-2560));
    assert_eq!(crate::coordinate_written("-0"), None);
    assert_eq!(crate::coordinate_written("1000001"), None);
    assert_eq!(crate::switch_written("off"), Some(Switch::Off));
    assert_eq!(crate::switch_written("of"), None);
}

fn names(text: &str) -> Vec<crate::Name> {
    read(text.as_bytes()).unwrap().names
}

fn name(given: &str, monitors: &[&str]) -> crate::Name {
    crate::Name {
        name: given.to_string(),
        monitors: monitors.iter().map(|named| (*named).to_string()).collect(),
    }
}

#[test]
fn a_name_stands_for_one_or_more_monitors_and_an_output_block_may_use_it() {
    let text = "version 1\nname \"big\" \"DEL-U2720Q-7XYZ\" \"GSM-LG-ULTRAGEAR-1234\"\noutput \"big\" { scale 1.5 }\nname \"panel\" \"port:eDP-1\"\noutput \"DEL-P2414H-42XY\" { }\n";
    assert_eq!(
        names(text),
        [
            name("big", &["DEL-U2720Q-7XYZ", "GSM-LG-ULTRAGEAR-1234"]),
            name("panel", &["port:eDP-1"])
        ]
    );
    assert_eq!(
        read(text.as_bytes()).unwrap().outputs,
        [
            output("big", Some(180), None),
            output("DEL-P2414H-42XY", None, None)
        ]
    );
    assert_eq!(names("version 1\n"), []);
    assert_eq!(
        names("version 1\nname \"A.b_c+d-2\" \"x\"\n"),
        [name("A.b_c+d-2", &["x"])]
    );
    let eight: Vec<String> = (1..=8).map(|n| format!("\"m{n}\"")).collect();
    assert_eq!(
        names(&format!("version 1\nname \"n\" {}\n", eight.join(" ")))[0]
            .monitors
            .len(),
        8
    );
}

#[test]
fn a_name_is_written_one_way_and_stands_for_one_to_eight_monitors() {
    let takes = crate::NAME_TAKES;
    for (text, at) in [
        ("name\n", "2:1"),
        ("name \"big\"\n", "2:1"),
        ("name big \"a\"\n", "2:6"),
        ("name \"\" \"a\"\n", "2:6"),
        ("name \"-big\" \"a\"\n", "2:6"),
        ("name \"2\" \"a\"\n", "2:6"),
        ("name \"2big\" \"a\"\n", "2:6"),
        ("name \"none\" \"a\"\n", "2:6"),
        ("name \"big desk\" \"a\"\n", "2:6"),
        ("name \"big:2\" \"a\"\n", "2:6"),
        ("name \"désk\" \"a\"\n", "2:6"),
        ("name \"abcdefghijklmnopqrstuvwxyz0123456\" \"a\"\n", "2:6"),
        ("name \"big\" 7\n", "2:12"),
        ("name \"big\" \"\"\n", "2:12"),
        ("name \"big\" \"a\" b\n", "2:16"),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}")),
            [format!("{at}: {takes}")],
            "{text}"
        );
    }
    let nine: Vec<String> = (1..=9).map(|n| format!("\"m{n}\"")).collect();
    assert_eq!(
        refused(&format!("version 1\nname \"n\" {}\n", nine.join(" "))),
        [format!("2:50: {takes}")]
    );
    assert_eq!(
        refused("version 1\nname \"n\" \"a\" \"a\"\n"),
        ["2:14: the monitor \"a\" is given twice in this `name`"]
    );
    assert_eq!(
        refused("version 1\nname \"n\" \"a\" k=\"b\"\n"),
        ["2:14: `name` has no property `k`"]
    );
    assert_eq!(
        refused("version 1\nname \"n\" \"a\" { }\n"),
        ["2:1: `name` takes no block"]
    );
}

#[test]
fn one_name_is_given_once_and_one_monitor_has_one_name() {
    assert_eq!(
        refused("version 1\nname \"big\" \"a\"\nname \"big\" \"b\"\n"),
        ["3:1: the name \"big\" is given twice; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nname \"big\" \"a\"\nname \"desk\" \"b\" \"a\"\n"),
        ["3:1: the monitor \"a\" already has the name \"big\" on line 2; a monitor has one name"]
    );
    assert_eq!(
        refused("version 1\nname \"big\" \"desk\"\nname \"desk\" \"b\"\n"),
        ["3:1: the name \"desk\" is also the name of a monitor in the `name` on line 2"]
    );
    assert_eq!(
        refused("version 1\nname \"a\" \"a\"\n"),
        ["2:1: the name \"a\" is also the name of a monitor in the `name` on line 2"]
    );
}

#[test]
fn two_blocks_that_can_be_for_one_monitor_are_refused_even_with_one_plugged_in() {
    assert_eq!(
        refused(
            "version 1\nname \"big\" \"a\" \"b\"\noutput \"big\" { scale 2 }\noutput \"b\" { turned left }\n"
        ),
        [
            "4:1: the `output` blocks for \"b\" and \"big\" (line 3) can both be for the monitor \"b\"; a monitor has one block"
        ]
    );
    assert_eq!(
        refused("version 1\noutput \"a\" { }\noutput \"big\" { }\nname \"big\" \"a\"\n"),
        [
            "3:1: the `output` blocks for \"big\" and \"a\" (line 2) can both be for the monitor \"a\"; a monitor has one block"
        ]
    );
    assert_eq!(
        names("version 1\nname \"big\" \"a\"\noutput \"b\" { }\noutput \"big\" { }\n"),
        [name("big", &["a"])]
    );
}

#[test]
fn a_name_can_be_mirrored_and_mirror_but_never_itself_or_a_mirror() {
    let settings = read(
        b"version 1\nname \"big\" \"a\" \"b\"\nname \"tv\" \"c\"\noutput \"tv\" { mirror \"big\" }\n",
    )
    .unwrap();
    assert_eq!(settings.outputs, [mirror("tv", "big", None)]);
    assert_eq!(
        refused("version 1\nname \"big\" \"a\" \"b\"\noutput \"big\" { mirror \"b\" }\n"),
        ["3:16: \"big\" and \"b\" name the same monitor, which cannot mirror itself"]
    );
    assert_eq!(
        refused(
            "version 1\nname \"big\" \"a\" \"b\"\noutput \"a\" { mirror \"c\" }\noutput \"d\" {\n    mirror \"big\"\n}\n"
        ),
        [
            "5:5: the monitor \"big\" mirrors another monitor itself as \"a\" (line 3); only a monitor that shows its own picture can be mirrored"
        ]
    );
}

#[test]
fn at_most_sixty_four_names_are_given() {
    let lines: Vec<String> = (0..65)
        .map(|n| format!("name \"n{n}\" \"m{n}\"\n"))
        .collect();
    let errors = refused(&format!("version 1\n{}", lines.join("")));
    assert_eq!(errors, ["66:1: the file has more than 64 `name` lines"]);
    assert_eq!(
        names(&format!("version 1\n{}", lines[..64].join(""))).len(),
        64
    );
}

fn keyboard(text: &str) -> Option<crate::Keyboard> {
    read(format!("version 1\n{text}").as_bytes())
        .unwrap()
        .keyboard
}

#[test]
fn a_file_without_a_keyboard_block_leaves_the_keyboard_to_bach() {
    assert_eq!(keyboard(""), None);
    assert_eq!(
        keyboard("keyboard {\n}\n"),
        Some(crate::Keyboard::default())
    );
}

#[test]
fn a_keyboard_block_gives_the_xkb_names_and_the_repeat() {
    let read = keyboard(
        "keyboard {\n    layout \"us,ru,de\"\n    variant \",phonetic,\"\n    options \"grp:alt_shift_toggle,caps:escape,lv3:ralt_switch\"\n    model \"pc105\"\n    repeat-delay-ms 250\n    repeat-rate 40\n}\n",
    );
    assert_eq!(
        read,
        Some(crate::Keyboard {
            layout: Some("us,ru,de".to_string()),
            variant: Some(",phonetic,".to_string()),
            options: Some("grp:alt_shift_toggle,caps:escape,lv3:ralt_switch".to_string()),
            model: Some("pc105".to_string()),
            repeat_delay_ms: Some(250),
            repeat_rate: Some(40),
        })
    );
    assert_eq!(
        keyboard("keyboard { repeat-rate 0; repeat-delay-ms 5000 }")
            .unwrap()
            .repeat_rate,
        Some(0)
    );
    assert_eq!(
        keyboard("keyboard { layout \"fr\"; variant \"azerty\"; options \"compose:ralt\" }")
            .unwrap()
            .variant
            .as_deref(),
        Some("azerty")
    );
    assert_eq!(
        keyboard("keyboard { layout \"us\"; variant \"\" }")
            .unwrap()
            .variant
            .as_deref(),
        Some("")
    );
}

#[test]
fn a_keyboard_block_takes_no_value_and_must_be_a_block() {
    let block = crate::KEYBOARD_BLOCK;
    assert_eq!(refused("version 1\nkeyboard\n"), [format!("2:1: {block}")]);
    assert_eq!(
        refused("version 1\nkeyboard \"us\"\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\nkeyboard \"us\" { }\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\nkeyboard { }\nkeyboard { }\n"),
        ["3:1: `keyboard` is set twice; the first time is on line 2"]
    );
}

#[test]
fn a_keyboard_block_knows_only_its_own_settings_each_once() {
    assert_eq!(
        refused("version 1\nkeyboard {\n    layout \"us\"\n    numlock on\n    layout \"de\"\n}\n"),
        [
            "4:5: a `keyboard` block has no setting `numlock`",
            "5:5: `layout` is set twice in this block; the first time is on line 3",
        ]
    );
    assert_eq!(
        refused("version 1\nlayout \"us\"\n"),
        ["2:1: Bach has no setting `layout`"]
    );
    assert_eq!(
        refused("version 1\nkeyboard { layout \"us\" { } }\n"),
        ["2:12: `layout` takes no block"]
    );
}

#[test]
fn xkb_names_are_short_plain_and_counted() {
    let layouts = crate::List::Layouts.expects();
    let variants = crate::List::Variants.expects();
    let options = crate::List::Options.expects();
    let model = crate::List::Model.expects();
    for (text, column, expects) in [
        ("layout us", 19, &layouts),
        ("layout \"\"", 19, &layouts),
        ("layout \"us,\"", 19, &layouts),
        ("layout \"us,ru,de,fr,ua\"", 19, &layouts),
        ("layout \"us ru\"", 19, &layouts),
        ("layout \"us;ru\"", 19, &layouts),
        ("layout \"ру\"", 19, &layouts),
        ("layout \"us+ru:2\"", 19, &layouts),
        ("layout \"fr(azerty)\"", 19, &layouts),
        ("layout \"grp:alt_shift_toggle\"", 19, &layouts),
        ("variant \"intl+level3\"", 20, &variants),
        ("variant \"a:b\"", 20, &variants),
        ("options \"grp:toggle(x)\"", 20, &options),
        ("options \"caps:escape+ctrl\"", 20, &options),
        ("model \"pc(105)\"", 18, &model),
        ("variant \",,,,x\"", 20, &variants),
        ("variant \"a b\"", 20, &variants),
        ("options \"a,,b\"", 20, &options),
        ("options \"$(boom)\"", 20, &options),
        ("model \"pc105,pc104\"", 18, &model),
        ("model \"\"", 18, &model),
        ("model 105", 18, &model),
    ] {
        assert_eq!(
            refused(&format!("version 1\nkeyboard {{ {text} }}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    let long = "a".repeat(crate::MAX_XKB_ITEM_BYTES);
    assert!(keyboard(&format!("keyboard {{ model \"{long}\" }}")).is_some());
    assert_eq!(
        refused(&format!("version 1\nkeyboard {{ model \"{long}b\" }}\n")),
        [format!("2:18: {model}")]
    );
    let many = ["caps:escape"; crate::MAX_XKB_OPTIONS].join(",");
    assert!(keyboard(&format!("keyboard {{ options \"{many}\" }}")).is_some());
    assert_eq!(
        refused(&format!("version 1\nkeyboard {{ options \"{many},x\" }}\n")),
        [format!("2:20: {options}")]
    );
    let wide = ["abcdefghijklmnopqrstuvwxyz0123456789"; 8].join(",");
    assert!(wide.len() > crate::MAX_XKB_BYTES);
    assert_eq!(
        refused(&format!("version 1\nkeyboard {{ options \"{wide}\" }}\n")),
        [format!("2:20: {options}")]
    );
}

#[test]
fn a_keyboard_block_has_no_more_variants_than_layouts() {
    assert!(keyboard("keyboard { layout \"us,ru\"; variant \"intl,phonetic\" }").is_some());
    assert!(keyboard("keyboard { variant \"dvorak\" }").is_some());
    assert_eq!(
        refused("version 1\nkeyboard { layout \"us\"; variant \"intl,phonetic\" }\n"),
        [
            "2:25: `variant` names 2 variants but there are 1 layouts; give at most one variant for each layout"
        ]
    );
    assert_eq!(
        refused("version 1\nkeyboard { layout \"us, ru\"; variant \",phonetic\" }\n"),
        [format!("2:19: {}", crate::List::Layouts.expects())]
    );
    assert_eq!(
        refused("version 1\nkeyboard { variant \",dvorak\" }\n"),
        [
            "2:12: `variant` names 2 variants but there are 1 layouts; give at most one variant for each layout"
        ]
    );
}

#[test]
fn the_repeat_takes_whole_numbers_in_their_ranges() {
    let delay = "`repeat-delay-ms` takes one whole number from 100 to 5000";
    let rate = "`repeat-rate` takes one whole number of keys a second from 0 to 100, where 0 means a held key is not repeated";
    for (text, expects) in [
        ("repeat-delay-ms 99", format!("2:28: {delay}")),
        ("repeat-delay-ms 5001", format!("2:28: {delay}")),
        ("repeat-delay-ms 1.5", format!("2:28: {delay}")),
        ("repeat-delay-ms \"600\"", format!("2:28: {delay}")),
        ("repeat-rate 101", format!("2:24: {rate}")),
        ("repeat-rate -1", format!("2:24: {rate}")),
    ] {
        assert_eq!(
            refused(&format!("version 1\nkeyboard {{ {text} }}\n")),
            [expects],
            "{text}"
        );
    }
    assert_eq!(
        keyboard("keyboard { repeat-delay-ms 100; repeat-rate 100 }"),
        Some(crate::Keyboard {
            repeat_delay_ms: Some(100),
            repeat_rate: Some(100),
            ..crate::Keyboard::default()
        })
    );
}

fn touchpad(text: &str) -> Option<crate::Touchpad> {
    read(format!("version 1\n{text}").as_bytes())
        .unwrap()
        .touchpad
}

#[test]
fn a_touchpad_block_gives_tapping_scrolling_and_typing() {
    assert_eq!(touchpad(""), None);
    assert_eq!(
        touchpad("touchpad {\n}\n"),
        Some(crate::Touchpad::default())
    );
    assert_eq!(
        touchpad(
            "touchpad {\n    tap yes\n    natural-scroll yes\n    scroll edge\n    off-while-typing no\n    speed 35\n}\n"
        ),
        Some(crate::Touchpad {
            tap: Some(true),
            natural_scroll: Some(true),
            scroll: Some(crate::Scroll::Edge),
            off_while_typing: Some(false),
            speed: Some(35),
        })
    );
    assert_eq!(
        touchpad("touchpad { tap no; scroll two-finger }"),
        Some(crate::Touchpad {
            tap: Some(false),
            scroll: Some(crate::Scroll::TwoFinger),
            ..crate::Touchpad::default()
        })
    );
    assert_eq!(
        touchpad("touchpad { scroll off }").unwrap().scroll,
        Some(crate::Scroll::Off)
    );
}

#[test]
fn a_touchpad_block_knows_only_its_own_settings_and_words() {
    let block = crate::TOUCHPAD_BLOCK;
    assert_eq!(refused("version 1\ntouchpad\n"), [format!("2:1: {block}")]);
    assert_eq!(
        refused("version 1\ntouchpad yes { }\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\ntouchpad { }\ntouchpad { }\n"),
        ["3:1: `touchpad` is set twice; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\ntouchpad {\n    tap yes\n    left-handed yes\n    tap no\n}\n"),
        [
            "4:5: a `touchpad` block has no setting `left-handed`",
            "5:5: `tap` is set twice in this block; the first time is on line 3",
        ]
    );
    let scroll = "`scroll` takes one of the words `two-finger`, `edge` and `off`, without quotes";
    for (text, column, expects) in [
        (
            "tap \"yes\"",
            16,
            "`tap` takes one of the words `yes` and `no`, without quotes".to_string(),
        ),
        (
            "tap on",
            16,
            "`tap` takes one of the words `yes` and `no`, without quotes".to_string(),
        ),
        (
            "natural-scroll 1",
            27,
            "`natural-scroll` takes one of the words `yes` and `no`, without quotes".to_string(),
        ),
        (
            "off-while-typing",
            12,
            "`off-while-typing` takes one of the words `yes` and `no`, without quotes".to_string(),
        ),
        ("scroll twofinger", 19, scroll.to_string()),
        ("scroll \"edge\"", 19, scroll.to_string()),
        ("scroll edge off", 24, scroll.to_string()),
    ] {
        assert_eq!(
            refused(&format!("version 1\ntouchpad {{ {text} }}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\ntouchpad { tap yes { } }\n"),
        ["2:12: `tap` takes no block"]
    );
    assert_eq!(
        refused("version 1\ntap yes\n"),
        ["2:1: Bach has no setting `tap`"]
    );
}

fn mouse(text: &str) -> Option<crate::Mouse> {
    read(format!("version 1\n{text}").as_bytes()).unwrap().mouse
}

#[test]
fn a_mouse_block_gives_speed_acceleration_the_hand_and_scrolling() {
    assert_eq!(mouse(""), None);
    assert_eq!(mouse("mouse {\n}\n"), Some(crate::Mouse::default()));
    assert_eq!(
        mouse(
            "mouse {\n    speed -20\n    acceleration no\n    left-handed yes\n    natural-scroll yes\n}\n"
        ),
        Some(crate::Mouse {
            speed: Some(-20),
            acceleration: Some(false),
            left_handed: Some(true),
            natural_scroll: Some(true),
        })
    );
    assert_eq!(
        mouse("mouse { left-handed no }"),
        Some(crate::Mouse {
            left_handed: Some(false),
            ..crate::Mouse::default()
        })
    );
}

#[test]
fn a_mouse_block_knows_only_its_own_settings_and_words() {
    let block = crate::MOUSE_BLOCK;
    assert_eq!(refused("version 1\nmouse\n"), [format!("2:1: {block}")]);
    assert_eq!(
        refused("version 1\nmouse 5 { }\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\nmouse { }\nmouse { }\n"),
        ["3:1: `mouse` is set twice; the first time is on line 2"]
    );
    assert_eq!(
        refused("version 1\nmouse {\n    speed 1\n    tap yes\n    speed 2\n}\n"),
        [
            "4:5: a `mouse` block has no setting `tap`",
            "5:5: `speed` is set twice in this block; the first time is on line 3",
        ]
    );
    for (setting, column) in [
        ("acceleration", 22),
        ("left-handed", 21),
        ("natural-scroll", 24),
    ] {
        assert_eq!(
            refused(&format!("version 1\nmouse {{ {setting} on }}\n")),
            [format!(
                "2:{column}: `{setting}` takes one of the words `yes` and `no`, without quotes"
            )]
        );
    }
}

fn tablet(text: &str) -> Option<crate::Tablet> {
    read(format!("version 1\n{text}").as_bytes())
        .unwrap()
        .tablet
}

#[test]
fn a_tablet_block_gives_the_keys_of_each_button() {
    use crate::wm::{ALT, CTRL, SHIFT, SUPER};
    assert_eq!(tablet(""), None);
    assert_eq!(tablet("tablet {\n}\n"), Some(crate::Tablet::default()));
    let block = tablet(
        "tablet {\n    button 32 \"Shift\"\n    button 1 \"Ctrl+Shift+z\"\n    button 2 \"space\"\n    button 3 \"Super+Alt\"\n}\n",
    );
    let buttons = block.iter().flat_map(|block| &block.buttons);
    let buttons: Vec<_> = buttons
        .map(|(button, keys)| (*button, keys.modifiers, keys.keysym))
        .collect();
    assert_eq!(
        buttons,
        [
            (1, CTRL | SHIFT, Some(0x7a)),
            (2, 0, Some(0x20)),
            (3, SUPER | ALT, None),
            (32, SHIFT, None),
        ]
    );
}

#[test]
fn a_tablet_block_knows_only_its_own_settings_and_each_button_once() {
    let block = crate::tablet::BLOCK;
    assert_eq!(refused("version 1\ntablet\n"), [format!("2:1: {block}")]);
    assert_eq!(
        refused("version 1\ntablet 1 { }\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\ntablet { }\ntablet { }\n"),
        ["3:1: `tablet` is set twice; the first time is on line 2"]
    );
    assert_eq!(
        refused(
            "version 1\ntablet {\n    button 1 \"a\"\n    button 2 \"a\"\n    speed 1\n    button 1 \"b\"\n}\n"
        ),
        [
            "5:5: a `tablet` block has no setting `speed`",
            "6:5: `button 1` is set twice in this block; the first time is on line 3",
        ]
    );
    let expects = crate::tablet::BUTTON_TAKES;
    for (text, column) in [
        ("button", 10),
        ("button 1", 10),
        ("button 0 \"a\"", 17),
        ("button 33 \"a\"", 17),
        ("button 1.5 \"a\"", 17),
        ("button \"1\" \"a\"", 17),
        ("button \"a\"", 17),
        ("button 1 a", 19),
        ("button 1 \"\"", 19),
        ("button 1 \"A\"", 19),
        ("button 1 \"shift\"", 19),
        ("button 1 \"Mod\"", 19),
        ("button 1 \"Mod+a\"", 19),
        ("button 1 \"Ctrl+\"", 19),
        ("button 1 \"Ctrl+Ctrl\"", 19),
        ("button 1 \"a+Ctrl\"", 19),
        ("button 1 keys=\"a\"", 19),
        ("button 1 \"a\" \"b\"", 23),
    ] {
        assert_eq!(
            refused(&format!("version 1\ntablet {{ {text} }}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\ntablet { button 1 \"a\" { } }\n"),
        ["2:10: `button` takes no block"]
    );
}

#[test]
fn a_pointer_speed_is_a_whole_number_from_minus_100_to_100() {
    for (written, speed) in [("-100", -100), ("0", 0), ("100", 100)] {
        assert_eq!(
            mouse(&format!("mouse {{ speed {written} }}"))
                .unwrap()
                .speed,
            Some(speed)
        );
        assert_eq!(
            touchpad(&format!("touchpad {{ speed {written} }}"))
                .unwrap()
                .speed,
            Some(speed)
        );
    }
    let expects = "`speed` takes one whole number from -100, the slowest, to 100, the fastest";
    for written in ["-101", "101", "0.5", "-0", "fast", "\"5\""] {
        assert_eq!(
            refused(&format!("version 1\nmouse {{ speed {written} }}\n")),
            [format!("2:15: {expects}")],
            "{written}"
        );
        assert_eq!(
            refused(&format!("version 1\ntouchpad {{ speed {written} }}\n")),
            [format!("2:18: {expects}")],
            "{written}"
        );
    }
}

#[test]
fn the_time_before_idle_screens_go_off_is_whole_minutes_and_zero_is_never() {
    let after = |text: &str| {
        read(format!("version 1\n{text}").as_bytes())
            .unwrap()
            .screens_off_after_minutes
    };
    assert_eq!(after(""), None);
    assert_eq!(after("screens-off-after-minutes 10"), Some(10));
    assert_eq!(after("screens-off-after-minutes 0"), Some(0));
    assert_eq!(after("screens-off-after-minutes 1440"), Some(1_440));
    let both = "version 1\nscreens-off-after-minutes 0\nscreens-off-on-battery-after-minutes 5\n";
    let both = read(both.as_bytes()).unwrap();
    assert_eq!(both.screens_off_after_minutes, Some(0));
    assert_eq!(both.screens_off_on_battery_after_minutes, Some(5));
    assert_eq!(
        refused("version 1\nscreens-off-on-battery-after-minutes 1441\n"),
        [
            "2:38: `screens-off-on-battery-after-minutes` takes one whole number from 0 to 1440, where 0 means never"
        ]
    );
    let expects =
        "`screens-off-after-minutes` takes one whole number from 0 to 1440, where 0 means never";
    for text in [
        "screens-off-after-minutes 1441",
        "screens-off-after-minutes -1",
        "screens-off-after-minutes 2.5",
        "screens-off-after-minutes \"10\"",
        "screens-off-after-minutes never",
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!("2:27: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\nscreens-off-after-minutes 5\nscreens-off-after-minutes 6\n"),
        ["3:1: `screens-off-after-minutes` is set twice; the first time is on line 2"]
    );
}

#[test]
fn the_drawing_card_is_an_address_or_left_to_bach() {
    let look = |text: &str| {
        let text = format!("version 1\n{text}\n");
        read(text.as_bytes()).unwrap().drawing_card
    };
    assert_eq!(look(""), None);
    assert_eq!(look("drawing-card auto"), Some(DrawingCard::Auto));
    assert_eq!(
        look("drawing-card \"0000:01:00.0\""),
        Some(DrawingCard::At("0000:01:00.0".to_string()))
    );
    let long = format!("drawing-card \"{}\"", "0".repeat(65));
    for (text, column) in [
        ("drawing-card", 1),
        ("drawing-card \"\"", 14),
        ("drawing-card nvidia", 14),
        ("drawing-card \"/dev/dri/card1\"", 14),
        (&long, 14),
        ("drawing-card auto auto", 19),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!(
                "2:{column}: `drawing-card` takes the word `auto` without quotes, or the address of a graphics card in quotes, as `bachctl status` shows it, such as \"0000:01:00.0\""
            )],
            "{text}"
        );
    }
}

#[test]
fn x11_apps_are_sharp_or_of_the_right_size() {
    let look = |text: &str| {
        let text = format!("version 1\n{text}\n");
        read(text.as_bytes()).unwrap().x11_apps
    };
    assert_eq!(look(""), None);
    assert_eq!(look("x11-apps sharp"), Some(X11Apps::Sharp));
    assert_eq!(look("x11-apps right-size"), Some(X11Apps::RightSize));
    let expects = "`x11-apps` takes one of the words `sharp` and `right-size`, without quotes";
    for (text, column) in [
        ("x11-apps", 1),
        ("x11-apps \"sharp\"", 10),
        ("x11-apps blurry", 10),
        ("x11-apps 1", 10),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\nx11-apps sharp\nx11-apps sharp\n"),
        ["3:1: `x11-apps` is set twice; the first time is on line 2"]
    );
}

#[test]
fn under_load_says_which_effects_stay() {
    let kept = |text: &str| {
        let text = format!("version 1\n{text}\n");
        read(text.as_bytes()).unwrap().under_load
    };
    assert_eq!(kept(""), None);
    for (word, wanted) in [
        ("keep-animations", UnderLoad::KeepAnimations),
        ("drop-effects", UnderLoad::DropEffects),
        ("keep-all", UnderLoad::KeepAll),
    ] {
        assert_eq!(kept(&format!("under-load {word}")), Some(wanted));
    }
    let expects = "`under-load` takes one of the words `keep-animations`, `drop-effects` and `keep-all`, without quotes";
    for (text, column) in [
        ("under-load", 1),
        ("under-load \"keep-all\"", 12),
        ("under-load off", 12),
        ("under-load 1", 12),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
}

fn lock(text: &str) -> Option<crate::Lock> {
    let settings = read(format!("version 1\n{text}").as_bytes()).unwrap();
    settings.lock.block().cloned()
}

#[test]
fn a_lock_block_names_the_lock_program_and_how_often_it_comes_back() {
    assert_eq!(lock(""), None);
    assert_eq!(
        lock("lock {\n    program \"my-lock\"\n    contract \"guarded 1\"\n}\n"),
        Some(crate::Lock {
            program: Some(Command {
                program: "my-lock".to_string(),
                args: Vec::new(),
            }),
            key: LOCK_KEY,
            after_minutes: None,
            held_off_by: None,
            restarts: None,
            console_keys: None,
            show_on_login: false,
        })
    );
    assert_eq!(
        lock(
            "lock { restarts 0; contract \"guarded 1\"; program \"my-lock\" \"-c\" \"/tmp/a b\" }"
        ),
        Some(crate::Lock {
            program: Some(Command {
                program: "my-lock".to_string(),
                args: vec!["-c".to_string(), "/tmp/a b".to_string()],
            }),
            key: LOCK_KEY,
            after_minutes: None,
            held_off_by: None,
            restarts: Some(0),
            console_keys: None,
            show_on_login: false,
        })
    );
    assert_eq!(
        lock("lock { program \"my-lock\"; contract \"guarded 1\"; restarts 100 }")
            .unwrap()
            .restarts,
        Some(100)
    );
    for minutes in [0, 5, 1_440] {
        let written = format!(
            "lock {{ program \"my-lock\"; contract \"guarded 1\"; after-minutes {minutes} }}"
        );
        assert_eq!(lock(&written).unwrap().after_minutes, Some(minutes));
    }
}

#[test]
fn a_lock_block_is_written_in_one_line_as_a_settings_file_has_it() {
    for (read, written) in [
        ("lock { }", "lock { }"),
        (
            "lock { program \"bach-lock\"; contract \"guarded 1\"; }",
            "lock { }",
        ),
        ("lock { key \"Shift+Alt+Ctrl+l\"; }", "lock { }"),
        (
            "lock { console-keys no; restarts 0; after-minutes 5; key \"Super+Page_Up\"; }",
            "lock { key \"Super+Prior\"; after-minutes 5; restarts 0; console-keys no }",
        ),
        (
            "lock {\n    after-minutes 0\n    contract \"guarded 1\"\n    program \"my-lock\" \"-c\" \"/h/a b.conf\"\n    held-off-by any-app\n}\n",
            "lock { program \"my-lock\" \"-c\" \"/h/a b.conf\"; contract \"guarded 1\"; after-minutes 0; held-off-by any-app }",
        ),
        (
            "lock { program \"sh\" \"-c\" \"echo \\\"\\\\\\n\\u{202e}\\\"\"; contract \"guarded 1\"; held-off-by nothing; }",
            "lock { program \"sh\" \"-c\" \"echo \\\"\\\\\\u{a}\\u{202e}\\\"\"; contract \"guarded 1\"; held-off-by nothing }",
        ),
    ] {
        let meant = lock(read).unwrap();
        assert_eq!(meant.to_string(), written, "{read}");
        assert_eq!(lock(written), Some(meant), "{read}");
    }
}

#[test]
fn whatever_a_lock_block_holds_is_written_so_that_the_same_block_is_read_back() {
    const PIECES: [&str; 24] = [
        "a", " ", "\t", "\n", "\r", "\r\n", "\"", "\\", "\"\"\"", "\u{1}", "\u{7f}", "\u{85}",
        "\u{a0}", "\u{200e}", "\u{2028}", "\u{feff}", "é", "😀", "{", "}", ";", "//", "/-",
        "u{41}",
    ];
    const KEYS: [&str; 6] = [
        "Ctrl+Alt+Shift+l",
        "Super+Shift+0",
        "Alt+apostrophe",
        "XF86ScreenSaver",
        "Pause",
        "F24",
    ];
    let mut dice = Dice::new(seed(7));
    for _ in 0..rounds(3_000) {
        let mut word = || {
            let pieces = 1 + dice.roll(5);
            (0..pieces).map(|_| dice.pick(&PIECES)).collect::<String>()
        };
        let command = Command {
            program: word(),
            args: vec![word(), word()],
        };
        let after_minutes = dice.chance(70).then(|| dice.roll(1_441) as u64);
        let by = [crate::HeldOffBy::AnyApp, crate::HeldOffBy::Nothing];
        let by = by[dice.roll(if after_minutes == Some(0) { 1 } else { 2 })];
        let key = dice.pick(&KEYS);
        let meant = crate::Lock {
            program: dice.chance(50).then_some(command),
            key: lock(&format!("lock {{ key \"{key}\"; }}")).unwrap().key,
            after_minutes,
            held_off_by: dice.chance(50).then_some(by),
            restarts: dice.chance(50).then(|| dice.roll(101) as u64),
            console_keys: dice.chance(50).then(|| dice.chance(50)),
            show_on_login: dice.chance(50),
        };
        let written = meant.to_string();
        assert!(!written.contains(char::is_control), "{written:?}");
        assert_eq!(lock(&written), Some(meant), "{written}");
    }
}

#[test]
fn a_lock_block_says_whether_apps_may_hold_the_lock_by_time_off() {
    let with = |lines: &str| lock(&format!("lock {{ {lines} }}")).unwrap();
    for lines in [
        "",
        "held-off-by any-app",
        "after-minutes 0; held-off-by any-app",
    ] {
        assert!(with(lines).apps_hold_it_off(), "{lines}");
    }
    for lines in [
        "held-off-by nothing",
        "held-off-by nothing; after-minutes 1",
    ] {
        let written = with(lines);
        assert_eq!(written.held_off_by, Some(crate::HeldOffBy::Nothing));
        assert!(!written.apps_hold_it_off(), "{lines}");
    }
    let (takes, none_comes) = (crate::lock::HELD_OFF_BY, crate::lock::NOTHING_COMES);
    for (lines, column, says) in [
        ("held-off-by \"nothing\"", 20, takes),
        ("held-off-by no", 20, takes),
        ("held-off-by", 8, takes),
        ("held-off-by any-app nothing", 28, takes),
        ("held-off-by nothing; after-minutes 0", 8, none_comes),
        ("after-minutes 0; held-off-by nothing", 25, none_comes),
    ] {
        assert_eq!(
            refused(&format!("version 1\nlock {{ {lines} }}\n")),
            [format!("2:{column}: {says}")],
            "{lines}"
        );
    }
}

#[test]
fn a_lock_block_says_whether_the_console_keys_work_at_the_lock() {
    let with = |lines: &str| lock(&format!("lock {{ {lines} }}")).unwrap();
    for (lines, written, leaves) in [
        ("", None, true),
        ("console-keys yes", Some(true), true),
        ("console-keys no", Some(false), false),
    ] {
        let read = with(lines);
        assert_eq!(read.console_keys, written, "{lines}");
        assert_eq!(read.leaves_the_console_keys(), leaves, "{lines}");
    }
    let takes = crate::lock::CONSOLE_KEYS;
    for (lines, column) in [
        ("console-keys \"no\"", 21),
        ("console-keys off", 21),
        ("console-keys", 8),
        ("console-keys no yes", 24),
    ] {
        assert_eq!(
            refused(&format!("version 1\nlock {{ {lines} }}\n")),
            [format!("2:{column}: {takes}")],
            "{lines}"
        );
    }
}

#[test]
fn a_lock_block_shows_its_picture_on_the_login_only_when_it_says_so() {
    let with = |lines: &str| lock(&format!("lock {{ {lines} }}")).map(|lock| lock.show_on_login);
    for (lines, shows) in [
        ("", false),
        ("show-on-login no", false),
        ("show-on-login yes", true),
        (
            "program \"my-lock\"; contract \"guarded 1\"; show-on-login yes",
            true,
        ),
    ] {
        assert_eq!(with(lines), Some(shows), "{lines}");
    }
    let takes = crate::lock::SHOW_ON_LOGIN;
    for (lines, column, says) in [
        ("show-on-login \"yes\"", 22, takes),
        ("show-on-login", 8, takes),
    ] {
        assert_eq!(
            refused(&format!("version 1\nlock {{ {lines} }}\n")),
            [format!("2:{column}: {says}")],
            "{lines}"
        );
    }
}

#[test]
fn a_lock_block_that_names_no_other_program_means_bach_s_own_lock() {
    let own = |restarts| {
        Some(crate::Lock {
            program: None,
            key: LOCK_KEY,
            after_minutes: None,
            held_off_by: None,
            restarts,
            console_keys: None,
            show_on_login: false,
        })
    };
    for written in [
        "lock { }",
        "lock {\n}\n",
        "lock { program \"bach-lock\" }",
        "lock { contract \"guarded 1\" }",
        "lock { program \"bach-lock\"; contract \"guarded 1\" }",
    ] {
        assert_eq!(lock(written), own(None), "{written}");
    }
    assert_eq!(lock("lock { restarts 2 }"), own(Some(2)));
    for words in ["\"bach-lock\" \"--big\"", "\"/opt/bach-lock\""] {
        let written = format!("lock {{ program {words}; contract \"guarded 1\" }}");
        assert!(lock(&written).unwrap().program.is_some(), "{written}");
        let contract = crate::lock::CONTRACT;
        assert_eq!(
            refused(&format!("version 1\nlock {{ program {words} }}\n")),
            [format!("2:1: {contract}")]
        );
    }
}

#[test]
fn a_lock_program_that_checks_the_password_itself_is_refused_and_the_way_out_is_said() {
    let gone = crate::lock::PLAIN_IS_GONE;
    for (block, column) in [
        ("contract \"plain\"", 8),
        ("program \"bach-lock\"; contract \"plain\"", 29),
        ("program \"hyprlock\"; contract \"plain\"", 28),
        ("contract \"plain\"; program \"hyprlock\"", 8),
        ("program \"hyprlock\"; contract \"plain\" \"1\"", 28),
    ] {
        let text = format!("version 1\nlock {{ {block} }}\n");
        assert_eq!(refused(&text), [format!("2:{column}: {gone}")], "{block}");
        let errors = read(text.as_bytes()).unwrap_err();
        assert_eq!(
            crate::plain_lock(text.as_bytes()).as_ref(),
            errors.first(),
            "{block}"
        );
    }
    let before = "lock { program \"hyprlock\"; contract \"plain\"; fallback yes; grace 5 }";
    assert_eq!(
        refused(&format!("version 1\n{before}\n")),
        [
            format!("2:28: {gone}"),
            "2:46: a `lock` block has no setting `fallback`".to_string(),
            "2:60: a `lock` block has no setting `grace`".to_string(),
        ]
    );
    for other in [
        "lock { program \"hyprlock\" }",
        "lock { contract \"bare\" }",
    ] {
        let text = format!("version 1\n{other}\n");
        assert!(read(text.as_bytes()).is_err());
        assert_eq!(crate::plain_lock(text.as_bytes()), None, "{other}");
    }
}

#[test]
fn another_mistake_does_not_hide_a_lock_program_that_checks_the_password_itself() {
    let plain = "lock {\n    contract \"plain\"\n}\n";
    let many = "nonsense 1\n".repeat(MAX_ERRORS + 1);
    for (text, line) in [
        (format!("version 1\n{plain}mouse {{\n"), 3),
        (format!("version 1\n{many}{plain}"), MAX_ERRORS + 4),
        (format!("version 1\nlock {{ }}\n{plain}"), 4),
        (
            "version 1\nlock {\n    contract \"guarded 1\"\n    contract \"plain\"\n}\n"
                .to_string(),
            4,
        ),
    ] {
        assert!(read(text.as_bytes()).is_err());
        let found = crate::plain_lock(text.as_bytes()).unwrap();
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, crate::lock::PLAIN_IS_GONE)
        );
    }
    for after in [
        "// \u{200f}\n",
        "/*",
        "/- /*",
        "/-",
        "\"",
        "}",
        "mouse 1 (",
        "mouse { speed \"",
    ] {
        for between in ["", "\n"] {
            let text = format!("version 1\nlock {{ contract \"plain\" }} {between}{after}");
            let found = crate::plain_lock(text.as_bytes());
            assert_eq!(found.map(|found| found.line), Some(2), "{text}");
            let text = text.replace("lock", "/-lock");
            assert_eq!(crate::plain_lock(text.as_bytes()), None, "{text}");
        }
    }
    for cut in ["", ";", " key=", "; key=", "; program \"", "\n}\nmouse 1 }"] {
        let text = format!("version 1\nlock {{ contract \"plain\" {cut}");
        assert!(read(text.as_bytes()).is_err());
        let found = crate::plain_lock(text.as_bytes());
        assert_eq!(found.map(|found| found.line), Some(2), "{text}");
        let text = text.replace("lock {", "lock /-{");
        assert_eq!(crate::plain_lock(text.as_bytes()), None, "{text}");
    }
    for rest in [" ", "/**/"] {
        let rest = rest.repeat(50_000);
        let text = format!("version 1\nlock {{ contract \"plain\" }}\nmouse key={rest}");
        let found = crate::plain_lock(text.as_bytes());
        assert_eq!(found.map(|found| found.line), Some(2));
    }
    let not_text = [
        b"version 1\nlock { contract \"plain\" }\n".as_slice(),
        &[0xff],
    ]
    .concat();
    let found = crate::plain_lock(&not_text);
    assert_eq!(found.map(|found| found.line), Some(2));
    for off in [
        "/-lock {\n    contract \"plain\"\n}\n",
        "lock {\n    /-contract \"plain\"\n}\n",
        "// lock { contract \"plain\" }\n",
    ] {
        let text = format!("version 1\n{off}mouse {{\n");
        assert_eq!(crate::plain_lock(text.as_bytes()), None, "{off}");
    }
}

#[test]
fn a_lock_block_says_what_bach_cannot_keep() {
    let (block, contract) = (crate::lock::BLOCK, crate::lock::CONTRACT);
    assert_eq!(refused("version 1\nlock\n"), [format!("2:1: {block}")]);
    assert_eq!(
        refused("version 1\nlock \"my-lock\" { program \"my-lock\"; contract \"guarded 1\" }\n"),
        [format!("2:1: {block}")]
    );
    assert_eq!(
        refused("version 1\nlock { program \"my-lock\" }\n"),
        [format!("2:1: {contract}")]
    );
    for (written, column) in [
        ("\"guarded\"", 36),
        ("\"guarded 2\"", 36),
        ("\"guarded  1\"", 36),
        ("plain", 36),
    ] {
        assert_eq!(
            refused(&format!(
                "version 1\nlock {{ program \"my-lock\"; contract {written} }}\n"
            )),
            [format!("2:{column}: {contract}")],
            "{written}"
        );
    }
}

#[test]
fn a_lock_block_knows_only_its_own_settings_and_says_which_do_nothing_yet() {
    let with = |line: &str| {
        refused(&format!(
            "version 1\nlock {{\n    program \"my-lock\"\n    contract \"guarded 1\"\n    {line}\n}}\n"
        ))
    };
    assert_eq!(
        with("grace 5"),
        ["5:5: a `lock` block has no setting `grace`"]
    );
    for name in ["fingerprint", "password-after-hours"] {
        assert_eq!(
            with(&format!("{name} yes")),
            [format!(
                "5:5: `{name}` in a `lock` block does nothing yet in this version of Bach; leave it out"
            )]
        );
    }
    assert_eq!(
        with("program \"my-lock\""),
        ["5:5: `program` is set twice in this block; the first time is on line 3"]
    );
    let after = "`after-minutes` takes one whole number from 0 to 1440: after how many minutes without use the session locks, where 0 means never";
    for (written, column) in [
        ("1441", 19),
        ("-1", 19),
        ("2.5", 19),
        ("\"5\"", 19),
        ("never", 19),
        ("", 5),
    ] {
        let line = format!("after-minutes {written}");
        assert_eq!(with(line.trim_end()), [format!("5:{column}: {after}")]);
    }
    let restarts = "`restarts` takes one whole number from 0 to 100: how often the lock program may be started again until the session opens";
    assert_eq!(with("restarts 101"), [format!("5:14: {restarts}")]);
    assert_eq!(with("restarts"), [format!("5:5: {restarts}")]);
    assert_eq!(with("restarts 5 { }"), ["5:5: `restarts` takes no block"]);
    assert_eq!(
        refused("version 1\nlock { program \"\"; contract \"guarded 1\" }\n"),
        [
            "2:16: `program` takes a program and its arguments, each in quotes, 1 to 64 of them, each 1 to 1024 bytes with no NUL"
        ]
    );
    assert_eq!(
        refused(
            "version 1\nlock { program \"a\"; contract \"guarded 1\" }\nlock { program \"b\"; contract \"guarded 1\" }\n"
        ),
        ["3:1: `lock` is set twice; the first time is on line 2"]
    );
}

fn with_key(written: &str) -> Result<crate::wm::Chord, Vec<String>> {
    let text = format!(
        "version 1\nlock {{\n    program \"my-lock\"\n    contract \"guarded 1\"\n    key {written}\n}}\n"
    );
    match read(text.as_bytes()) {
        Ok(settings) => Ok(settings.lock.block().unwrap().key),
        Err(_) => Err(refused(&text)),
    }
}

#[test]
fn the_lock_key_is_written_like_a_key_of_the_window_manager_and_shown_the_same_way() {
    assert_eq!(LOCK_KEY.to_string(), "Ctrl+Alt+Shift+l");
    assert_eq!(with_key("\"Shift+Alt+Ctrl+l\""), Ok(LOCK_KEY));
    for written in [
        "Super+l",
        "Super+Ctrl+Alt+Shift+7",
        "Pause",
        "Print",
        "F1",
        "Shift+F24",
        "Ctrl+Pause",
        "XF86ScreenSaver",
        "Alt+Escape",
        "Super+comma",
    ] {
        let key = with_key(&format!("\"{written}\"")).unwrap();
        assert_eq!(key.to_string(), written);
        assert!(!key.with_mod);
    }
}

#[test]
fn a_lock_key_that_types_something_or_that_bach_uses_is_refused() {
    let key = crate::lock::KEY;
    for written in [
        "\"Mod+l\"",
        "\"Ctrl+Alt+L\"",
        "\"Ctrl+Ctrl+l\"",
        "\"ctrl+l\"",
        "\"\"",
        "\"Ctrl+\"",
        "\"F25\"",
        "12",
        "yes",
    ] {
        assert_eq!(
            with_key(written),
            Err(vec![format!("5:9: {key}")]),
            "{written}"
        );
    }
    let alone = crate::lock::KEY_ALONE;
    for written in [
        "l",
        "Shift+l",
        "space",
        "Escape",
        "Return",
        "Shift+Tab",
        "1",
    ] {
        assert_eq!(
            with_key(&format!("\"{written}\"")),
            Err(vec![format!("5:5: {alone}")]),
            "{written}"
        );
    }
    for (written, why) in [
        ("Ctrl+Alt+BackSpace", "which stops Bach"),
        ("Super+Ctrl+Alt+BackSpace", "which stops Bach"),
        ("Ctrl+Alt+F3", "which switch the console"),
        ("Ctrl+Alt+Shift+r", "the emergency terminal"),
        ("Ctrl+Alt+Shift+Return", "the emergency terminal"),
        ("Super+Tab", "while no window manager runs"),
        ("Super+Shift+q", "while no window manager runs"),
        ("Super+Shift+Right", "while no window manager runs"),
    ] {
        let refusal = with_key(&format!("\"{written}\"")).unwrap_err().join("\n");
        assert!(
            refusal.starts_with("5:5: Bach uses this key already: ") && refusal.contains(why),
            "{written}: {refusal}"
        );
    }
}

#[test]
fn the_window_manager_and_the_emergency_terminal_are_a_program_and_its_arguments() {
    let settings = read(
        b"version 1\nwindow-manager \"bach-wm\" \"--log\" \"/tmp/wm log\"\nemergency-terminal \"kitty\"\n",
    )
    .unwrap();
    assert_eq!(
        settings.window_manager,
        Manager::Named(Command {
            program: "bach-wm".to_string(),
            args: vec!["--log".to_string(), "/tmp/wm log".to_string()],
        })
    );
    assert_eq!(
        settings.emergency_terminal,
        Some(Command {
            program: "kitty".to_string(),
            args: Vec::new(),
        })
    );
    let plain = read(b"version 1\n").unwrap();
    assert_eq!(
        (plain.window_manager, plain.emergency_terminal),
        (Manager::Usual, None)
    );
    let most = format!(
        "version 1\nwindow-manager{}\n",
        " \"a\"".repeat(MAX_COMMAND_WORDS)
    );
    assert_eq!(
        read(most.as_bytes())
            .unwrap()
            .window_manager
            .command()
            .map(|wm| wm.args.len()),
        Some(MAX_COMMAND_WORDS - 1)
    );
    let long = format!(
        "version 1\nwindow-manager \"{}\"\n",
        "a".repeat(MAX_COMMAND_WORD_BYTES)
    );
    let named = read(long.as_bytes()).unwrap().window_manager;
    assert!(matches!(named, Manager::Named(_)));
}

#[test]
fn without_a_line_the_window_manager_is_bach_wm_and_none_is_a_word_of_its_own() {
    let command = |text: &str| {
        let text = format!("version 1\n{text}\n");
        let settings = read(text.as_bytes()).unwrap();
        settings.window_manager.command().map(|wm| wm.shown())
    };
    assert_eq!(command(""), Some("bach-wm".to_string()));
    assert_eq!(command("window-manager none"), None);
    assert_eq!(command("window-manager \"none\""), Some("none".to_string()));
    for text in ["none \"bach-wm\"", "\"bach-wm\" none", "none none"] {
        assert_eq!(
            refused(&format!("version 1\nwindow-manager {text}\n")).len(),
            1,
            "{text}"
        );
    }
    assert_eq!(refused("version 1\nwindow-manager none { x 1 }\n").len(), 2);
}

#[test]
fn a_lock_is_a_block_or_the_word_none_and_a_file_without_either_says_nothing() {
    use crate::{Lock, Locking};
    let locking = |text: &str| {
        let text = format!("version 1\n{text}\n");
        read(text.as_bytes()).unwrap().lock
    };
    assert_eq!(locking(""), Locking::Unsaid);
    assert_eq!(locking("lock none"), Locking::Never);
    assert_eq!(locking("lock { }"), Locking::With(Lock::default()));
    for never in [Locking::Unsaid, Locking::Never] {
        assert_eq!(never.block(), None);
    }
    assert_eq!(Lock::default().to_string(), "lock { }");
    let block = crate::lock::BLOCK;
    for text in ["", "\"none\"", "none none", "never", "x=none"] {
        assert_eq!(
            refused(&format!("version 1\nlock {text}\n")),
            [format!("2:1: {block}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\nlock none { after-minutes 5 }\n"),
        [format!("2:1: {block}")]
    );
}

#[test]
fn a_command_is_shown_on_one_line_with_quotes_where_words_need_them_and_cut_when_long() {
    let shown = |program: &str, args: &[&str]| {
        let args = args.iter().map(|word| word.to_string()).collect();
        Command {
            program: program.to_string(),
            args,
        }
        .shown()
    };
    assert_eq!(shown("bach-wm", &[]), "bach-wm");
    assert_eq!(
        shown("/opt/my bin/lock.sh", &["-c", "a\nb", "", "#000", "x=1"]),
        "\"/opt/my bin/lock.sh\" -c \"a\\nb\" \"\" \"#000\" x=1"
    );
    assert_eq!(
        shown("sh", &["-c", "i=`hostname`; exec my-lock \"$i\""]),
        r#"sh -c "i=\u{60}hostname\u{60}; exec my-lock \"$i\"""#
    );
    let long = shown("wm", &["é".repeat(SHOWN_MOST).as_str(), "-x"]);
    assert!(long.ends_with("é …"), "{long}");
    assert!(long.len() <= SHOWN_MOST + " …".len());
    let ends = shown(&"x".repeat(SHOWN_MOST), &[]);
    assert_eq!(ends.len(), SHOWN_MOST);
}

#[test]
fn a_window_manager_line_that_is_not_quoted_words_is_refused() {
    let expects = "`window-manager` takes the word `none` without quotes, or a program and its arguments, each in quotes, 1 to 64 of them, each 1 to 1024 bytes with no NUL";
    assert_eq!(
        refused("version 1\nwindow-manager\n"),
        [format!("2:1: {expects}")]
    );
    for (text, column) in [
        ("window-manager bach-wm", 16),
        ("window-manager \"\"", 16),
        ("window-manager \"bach-wm\" 3", 26),
        ("window-manager \"a\\u{0}b\"", 16),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\nwindow-manager \"bach-wm\" log=\"x\"\n"),
        ["2:26: `window-manager` has no property `log`"]
    );
    assert_eq!(
        refused("version 1\nwindow-manager \"bach-wm\" { x 1 }\n"),
        ["2:1: `window-manager` takes no block"]
    );
    let many = format!(
        "version 1\nwindow-manager{}\n",
        " \"a\"".repeat(MAX_COMMAND_WORDS + 1)
    );
    assert_eq!(refused(&many).len(), 1);
    let long = format!(
        "version 1\nemergency-terminal \"{}\"\n",
        "a".repeat(MAX_COMMAND_WORD_BYTES + 1)
    );
    assert_eq!(refused(&long).len(), 1);
    let long = format!(" \"{}\"", "a".repeat(MAX_COMMAND_WORD_BYTES));
    let most = long.repeat(MAX_COMMAND_BYTES / MAX_COMMAND_WORD_BYTES);
    for name in ["window-manager", "emergency-terminal"] {
        let fits = format!("version 1\n{name}{most}\n");
        assert!(read(fits.as_bytes()).is_ok(), "{name}");
        let over = format!("version 1\n{name}{most} \"a\"\n");
        assert_eq!(
            refused(&over),
            [format!(
                "2:1: the program and the arguments of `{name}` are longer than 64512 bytes together"
            )]
        );
    }
    assert_eq!(
        refused("version 1\nwindow-manager \"a\"\nwindow-manager \"b\"\n"),
        ["3:1: `window-manager` is set twice; the first time is on line 2"]
    );
}

#[test]
fn a_closed_lid_makes_the_panel_dark_or_leaves_it_lit_when_it_is_alone() {
    let panel = |text: &str| {
        let text = format!("version 1\n{text}\n");
        read(text.as_bytes()).unwrap().lid_closed_panel
    };
    assert_eq!(panel(""), None);
    assert_eq!(panel("lid-closed-panel off"), Some(LidClosedPanel::Off));
    assert_eq!(
        panel("lid-closed-panel lit-when-alone"),
        Some(LidClosedPanel::LitWhenAlone)
    );
    let expects =
        "`lid-closed-panel` takes one of the words `off` and `lit-when-alone`, without quotes";
    for (text, column) in [
        ("lid-closed-panel", 1),
        ("lid-closed-panel \"off\"", 18),
        ("lid-closed-panel on", 18),
        ("lid-closed-panel 1", 18),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [format!("2:{column}: {expects}")],
            "{text}"
        );
    }
    assert_eq!(
        refused("version 1\nlid-closed-panel off\nlid-closed-panel off\n"),
        ["3:1: `lid-closed-panel` is set twice; the first time is on line 2"]
    );
}

#[test]
fn a_closed_lid_and_the_power_button_do_what_their_settings_say() {
    let settings = |text: &str| read(format!("version 1\n{text}\n").as_bytes()).unwrap();
    let lids = |text: &str| {
        let settings = settings(text);
        [
            settings.lid_closed_on_battery,
            settings.lid_closed_on_charger,
            settings.lid_closed_with_monitors,
        ]
    };
    assert_eq!(lids(""), [None; 3]);
    assert_eq!(settings("").power_button, None);
    for (word, wanted) in [
        ("sleep", LidClosed::Sleep),
        ("stay-awake", LidClosed::StayAwake),
    ] {
        for (at, when) in ["on-battery", "on-charger", "with-monitors"]
            .iter()
            .enumerate()
        {
            let mut only = [None; 3];
            only[at] = Some(wanted);
            assert_eq!(lids(&format!("lid-closed-{when} {word}")), only);
        }
    }
    for (word, wanted) in [
        ("ask", PowerButton::Ask),
        ("sleep", PowerButton::Sleep),
        ("screens-off", PowerButton::ScreensOff),
        ("shut-down", PowerButton::ShutDown),
        ("nothing", PowerButton::Nothing),
    ] {
        let button = settings(&format!("power-button {word}")).power_button;
        assert_eq!(button, Some(wanted));
    }
    let lid = "takes one of the words `sleep` and `stay-awake`, without quotes";
    let button = "takes one of the words `ask`, `sleep`, `screens-off`, `shut-down` and `nothing`, without quotes";
    for (name, takes) in [
        ("lid-closed-on-battery", lid),
        ("lid-closed-on-charger", lid),
        ("lid-closed-with-monitors", lid),
        ("power-button", button),
    ] {
        let value = name.len() + 2;
        for (text, column) in [
            (name.to_string(), 1),
            (format!("{name} \"sleep\""), value),
            (format!("{name} hibernate"), value),
        ] {
            assert_eq!(
                refused(&format!("version 1\n{text}\n")),
                [format!("2:{column}: `{name}` {takes}")],
                "{text}"
            );
        }
    }
}

fn profiles(text: &str) -> Vec<Profile> {
    read(format!("version 1\n{text}").as_bytes())
        .unwrap()
        .profiles
}

fn profile_errors(text: &str) -> Vec<String> {
    read(format!("version 1\n{text}").as_bytes())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_profile_holds_the_output_blocks_of_its_monitors() {
    let found = profiles(
        "output \"a\" { scale 2 }\nprofile \"Desk\" {\n    output \"a\" { scale 1.5; turned right }\n    output \"b\" { }\n}\nprofile \"Präsentation 2\" {\n    output \"a\" { }\n    output \"b\" { mirror \"a\" }\n}\n",
    );
    assert_eq!(
        found,
        [
            Profile {
                name: "Desk".to_string(),
                outputs: vec![
                    output("a", Some(180), Some(Turned::Right)),
                    output("b", None, None),
                ],
                main_screen: Vec::new(),
            },
            Profile {
                name: "Präsentation 2".to_string(),
                outputs: vec![output("a", None, None), mirror("b", "a", None)],
                main_screen: Vec::new(),
            },
        ]
    );
    assert_eq!(profiles(""), []);
}

#[test]
fn a_profile_name_is_short_and_plain() {
    for good in ["Desk", "4K at home", "a", "x_1.+-", "Стол", "שולחן"] {
        assert!(profile_name_fits(good), "{good}");
    }
    assert!(profile_name_fits(&"é".repeat(MAX_PROFILE_NAME_CHARACTERS)));
    let long = "d".repeat(MAX_PROFILE_NAME_CHARACTERS + 1);
    for bad in [
        "",
        " Desk",
        "Desk ",
        "-Desk",
        "--automatic",
        "a\nb",
        "a\"b",
        "a/b",
        "a\u{202e}b",
        &long,
    ] {
        assert!(!profile_name_fits(bad), "{bad:?}");
    }
    let errors =
        profile_errors("profile 7 { output \"a\" { } }\nprofile \"a/b\" { output \"a\" { } }\n");
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].starts_with("2:9: `profile` takes its name in quotes"));
    assert!(errors[1].starts_with("3:9: `profile` takes its name in quotes"));
}

#[test]
fn a_profile_that_is_not_whole_is_refused() {
    let refused = |text: &str, wanted: &str| {
        let errors = profile_errors(text);
        assert_eq!(errors.len(), 1, "{text}: {errors:?}");
        assert!(errors[0].contains(wanted), "{text}: {errors:?}");
    };
    refused(
        "profile \"A\"\n",
        "`profile` takes a block with one `output`",
    );
    refused(
        "profile \"A\" { }\n",
        "`profile` takes a block with one `output`",
    );
    refused(
        "profile \"A\" { output \"a\" { }; exec \"x\" }\n",
        "a `profile` block has no setting `exec`",
    );
    refused(
        "profile \"A\" { output \"a\" { } }\nprofile \"A\" { output \"b\" { } }\n",
        "the profile \"A\" is given twice; the first time is on line 2",
    );
    refused(
        "profile \"A\" { output \"a\" { }; output \"a\" { } }\n",
        "the monitor \"a\" has two `output` blocks",
    );
    refused(
        "profile \"A\" { output \"a\" { mirror \"b\" } }\n",
        "\"b\" is not one of the monitors of this profile",
    );
    refused(
        "profile \"A\" { output \"a\" { mirror \"b\" }; output \"b\" { mirror \"c\" }; output \"c\" { } }\n",
        "mirrors another monitor itself",
    );
    refused(
        "name \"big\" \"a\" \"b\"\nprofile \"A\" { output \"big\" { }; output \"b\" { } }\n",
        "can both be for the monitor \"b\"",
    );
}

#[test]
fn a_mirror_in_a_profile_copies_a_block_whichever_monitor_that_stands_for() {
    let of = |copied: &str| {
        format!(
            "name \"big\" \"a\" \"b\"\nname \"one\" \"d\"\nprofile \"A\" {{ output \"big\" {{ }}; output \"one\" {{ }}; output \"c\" {{ mirror \"{copied}\" }} }}\n"
        )
    };
    for copied in ["big", "one", "d"] {
        let found = profiles(&of(copied));
        assert_eq!(found[0].outputs[2].mirror.as_deref(), Some(copied));
    }
    for copied in ["a", "b", "e"] {
        let errors = profile_errors(&of(copied));
        assert_eq!(errors.len(), 1, "{copied}: {errors:?}");
        assert!(errors[0].contains("is not one of the monitors of this profile"));
    }
}

#[test]
fn profiles_and_their_monitors_are_bounded() {
    let outputs = |count: usize| -> String {
        (0..count)
            .map(|n| format!("output \"m{n}\" {{ }};"))
            .collect()
    };
    let most = format!("profile \"A\" {{ {} }}\n", outputs(MAX_PROFILE_OUTPUTS));
    assert_eq!(profiles(&most)[0].outputs.len(), MAX_PROFILE_OUTPUTS);
    let more = format!("profile \"A\" {{ {} }}\n", outputs(MAX_PROFILE_OUTPUTS + 1));
    let errors = profile_errors(&more);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].ends_with("this profile has more than 8 `output` blocks"));

    let blocks = |count: usize| -> String {
        (0..count)
            .map(|n| format!("profile \"P{n}\" {{ output \"a\" {{ }} }}\n"))
            .collect()
    };
    assert_eq!(profiles(&blocks(MAX_PROFILES)).len(), MAX_PROFILES);
    let errors = profile_errors(&blocks(MAX_PROFILES + 1));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].ends_with("the file has more than 32 `profile` blocks"));
}

#[test]
fn the_main_screen_is_a_list_of_monitors_in_order() {
    let main = |text: &str| {
        read(format!("version 1\n{text}\n").as_bytes())
            .unwrap()
            .main_screen
    };
    assert_eq!(main(""), Vec::<String>::new());
    assert_eq!(main("main-screen \"big\" \"small\""), ["big", "small"]);
    let many = |count: usize| -> String {
        let names: String = (0..count).map(|n| format!(" \"m{n}\"")).collect();
        format!("main-screen{names}")
    };
    assert_eq!(main(&many(MAX_MAIN_SCREENS)).len(), MAX_MAIN_SCREENS);
    let takes = "`main-screen` takes the names of 1 to 8 monitors, each in quotes, as in `main-screen \"big\" \"small\"`; the first one that is there is the main screen";
    for (text, expected) in [
        ("main-screen", format!("2:1: {takes}")),
        ("main-screen big", format!("2:13: {takes}")),
        ("main-screen \"\"", format!("2:13: {takes}")),
        (&many(MAX_MAIN_SCREENS + 1), format!("2:53: {takes}")),
        (
            "main-screen \"a\" \"a\"",
            "2:17: the monitor \"a\" is given twice in this `main-screen`".to_string(),
        ),
        (
            "main-screen \"a\" x=1",
            "2:17: `main-screen` has no property `x`".to_string(),
        ),
        (
            "main-screen \"a\" { }",
            "2:1: `main-screen` takes no block".to_string(),
        ),
        (
            "main-screen \"a\"\nmain-screen \"b\"",
            "3:1: `main-screen` is set twice; the first time is on line 2".to_string(),
        ),
    ] {
        assert_eq!(
            refused(&format!("version 1\n{text}\n")),
            [expected],
            "{text}"
        );
    }
}

#[test]
fn the_main_screen_of_a_profile_is_one_of_its_monitors() {
    let found = profiles(
        "name \"big\" \"a\" \"b\"\nprofile \"A\" { main-screen \"c\" \"a\" \"big\"; output \"big\" { }; output \"c\" { screen off } }\n",
    );
    assert_eq!(found[0].main_screen, ["c", "a", "big"]);
    for (text, wanted) in [
        (
            "profile \"A\" { output \"a\" { }; main-screen \"b\" }\n",
            "\"b\" is not one of the monitors of this profile",
        ),
        (
            "profile \"A\" { main-screen \"a\" }\n",
            "`profile` takes a block with one `output`",
        ),
        (
            "profile \"A\" { output \"a\" { }; main-screen \"a\"; main-screen \"a\" }\n",
            "`main-screen` is set twice in this block; the first time is on line 2",
        ),
    ] {
        let errors = profile_errors(text);
        assert_eq!(errors.len(), 1, "{text}: {errors:?}");
        assert!(errors[0].contains(wanted), "{text}: {errors:?}");
    }
}

#[test]
fn a_value_is_changed_and_nothing_else_in_the_file() {
    let changed = |text: &str| {
        let text = with_value(text, "theme", "\"gilt\"");
        with_value(&text, "mode", "light")
    };
    for (before, after) in [
        ("version 1", "version 1\ntheme \"gilt\"\nmode light\n"),
        (
            "version 1 // first\n\n/-theme \"reef\"\nmode dark // at night\naccent \"#ff8800\"\n// end",
            "version 1 // first\n\n/-theme \"reef\"\nmode light // at night\naccent \"#ff8800\"\n// end\ntheme \"gilt\"\n",
        ),
        (
            "version 1; mode dark; theme #\"my.one\"#\nalways-dark \"bar\"\n",
            "version 1; mode light; theme \"gilt\"\nalways-dark \"bar\"\n",
        ),
        (
            "version 1\r\n/* theme \"a\" */\r\ntheme /-\"b\" \"aur\\u{6f}ra\"/* c */\r\nmode light\r\n",
            "version 1\r\n/* theme \"a\" */\r\ntheme /-\"b\" \"gilt\"/* c */\r\nmode light\r\n",
        ),
    ] {
        assert_eq!(changed(before), after);
        assert_eq!(changed(after), after);
        assert_eq!(value_in(after, "theme").as_deref(), Some("gilt"));
        assert_eq!(value_in(after, "mode").as_deref(), Some("light"));
        assert_eq!(value_in(after, "accents"), None);
    }
    assert_eq!(value_in("mode {", "mode"), None);
    assert_eq!(
        value_in("/-battery-low 5\nbattery-low 20 // percent", "battery-low").as_deref(),
        Some("20")
    );
}

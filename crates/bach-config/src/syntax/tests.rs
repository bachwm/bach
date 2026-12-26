use super::*;

fn word(text: &str) -> Value {
    Value::Word(text.to_string())
}

fn text(text: &str) -> Value {
    Value::Text(text.to_string())
}

fn number(text: &str) -> Value {
    Value::Number(text.to_string())
}

fn shape(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        out.push_str(&node.name);
        for entry in &node.entries {
            out.push(' ');
            if let Some(key) = &entry.key {
                out.push_str(key);
                out.push('=');
            }
            match &entry.value {
                Value::Word(word) => out.push_str(word),
                Value::Text(text) => out.push_str(&format!("{text:?}")),
                Value::Number(number) => out.push_str(number),
            }
        }
        if let Some(children) = &node.children {
            out.push_str(" { ");
            out.push_str(&shape(children));
            out.push('}');
        }
        out.push_str("; ");
    }
    out
}

fn reads(source: &str) -> String {
    match parse(source) {
        Ok(nodes) => shape(&nodes),
        Err(fault) => panic!("{source:?} was refused: {fault:?}"),
    }
}

fn refused(source: &str) -> (usize, String) {
    match parse(source) {
        Ok(nodes) => panic!("{source:?} was read as {}", shape(&nodes)),
        Err(fault) => (fault.at, fault.message),
    }
}

fn refused_at(source: &str, at: usize, part: &str) {
    let (found, message) = refused(source);
    assert!(
        message.contains(part),
        "{source:?} was refused with {message:?}, which does not say {part:?}"
    );
    assert_eq!(found, at, "{source:?} was refused with {message:?}");
}

#[test]
fn a_file_of_settings_is_read_as_names_values_and_blocks() {
    let nodes = parse(
        "version 1\ngrace-period-ms 3000\noutput \"work left\" {\n    scale 1.5\n    position x=0 y=-20\n    vrr on\n}\n",
    )
    .unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].name, "version");
    assert_eq!(nodes[0].entries[0].value, number("1"));
    assert_eq!(nodes[1].at, 10);
    assert_eq!(nodes[2].entries[0].value, text("work left"));
    let children = nodes[2].children.as_ref().unwrap();
    assert_eq!(children[0].entries[0].value, number("1.5"));
    assert_eq!(children[1].entries[0].key.as_deref(), Some("x"));
    assert_eq!(children[1].entries[1].value, number("-20"));
    assert_eq!(children[2].entries[0].value, word("on"));
    assert_eq!(children[2].entries[0].at, 97);
}

#[test]
fn an_empty_file_and_a_file_of_comments_hold_no_settings() {
    assert_eq!(reads(""), "");
    assert_eq!(reads("\u{FEFF}"), "");
    assert_eq!(reads("\n\n  \t\r\n"), "");
    assert_eq!(reads("// one\n/* two\n /* inside */ still */ // three"), "");
}

#[test]
fn settings_end_at_a_new_line_a_semicolon_a_comment_or_the_end_of_their_block() {
    assert_eq!(reads("a 1; b 2\r\nc 3 // why\nd"), "a 1; b 2; c 3; d; ");
    assert_eq!(reads("a { b 1; c }"), "a { b 1; c; }; ");
    assert_eq!(reads("a{b{c}}"), "a { b { c; }; }; ");
    assert_eq!(reads("a {\n}\nb"), "a { }; b; ");
}

#[test]
fn a_comment_between_two_values_counts_as_a_space() {
    assert_eq!(reads("a 1/* x */2"), "a 1 2; ");
    assert_eq!(reads("a/**/1"), "a 1; ");
}

#[test]
fn a_comment_over_several_lines_stands_between_settings_or_at_the_end_of_one() {
    assert_eq!(reads("/* one\ntwo */ a 1\n/*\nb 2\n*/\nc 3"), "a 1; c 3; ");
    assert_eq!(reads("a 1 /* why\nand more */\nb 2"), "a 1; b 2; ");
    assert_eq!(reads("a 1 /* why\r\nand more */"), "a 1; ");
    assert_eq!(reads("a {\n/* x\ny */ b 1\n}"), "a { b 1; }; ");
    assert_eq!(reads("a { /* x\ny */ b 1 /* z\nw */\n}"), "a { b 1; }; ");
    let part = "a comment over several lines";
    refused_at("a /* x\ny */ 1", 2, part);
    refused_at("a 1 /* x\ny */ 2", 4, part);
    refused_at("a 1 /* x\ny */ k=2", 4, part);
    refused_at("a 1 /* x\ny */ ; b", 4, part);
    refused_at("a 1 /* x */ /* y\nz */ /* w */ 2", 12, part);
    refused_at("a 1 /* x /* y\nz */ w */ 2", 4, part);
    refused_at("a { b 1 /* x\ny */ }", 8, part);
    refused_at("a /* x\ny */ { b 1 }", 2, part);
    refused_at("a { b 1 } /* x\ny */ c", 10, part);
}

#[test]
fn what_a_slashdash_switches_off_is_on_its_line_also_past_a_comment() {
    let part = "a comment over several lines";
    refused_at(
        "version 1\n/- /* explanation\n*/ grace-period-ms 5000\n",
        13,
        part,
    );
    refused_at("a /- /* x\ny */ 1 2", 5, part);
    refused_at("a 1 /- /* x\ny */ k=2", 7, part);
    refused_at("a 1 /- /* x\ny */ { b }", 7, part);
    assert_eq!(
        reads("/- /* x */ a 1\nb /- /* y */ 1 2\nc /- /* z */ { d }"),
        "b 2; c; "
    );
}

#[test]
fn a_character_that_may_not_appear_is_reported_before_an_earlier_mistake() {
    refused_at("a 1\n}\n// \u{0}", 9, "U+0000 is not allowed");
    refused_at(
        "a \"never closed\nb 1 \u{202E}",
        20,
        "U+202E is not allowed",
    );
    refused_at("a 1\n}\n// fine", 4, "has no `{` before it");
}

#[test]
fn texts_in_quotes_keep_their_escapes() {
    assert_eq!(
        reads(r#"a "one\ttwo\n\"three\" \\ \s\b\f\r \u{e9}\u{1F600}""#),
        "a \"one\\ttwo\\n\\\"three\\\" \\\\  \\u{8}\\u{c}\\r é😀\"; "
    );
    assert_eq!(
        reads("a \"\" \"{ } // /* ; = #\""),
        "a \"\" \"{ } // /* ; = #\"; "
    );
    assert_eq!(
        reads("a \"non\u{A0}breaking\""),
        "a \"non\\u{a0}breaking\"; "
    );
    assert_eq!(reads(r#"a "\u{200E}""#), "a \"\\u{200e}\"; ");
}

#[test]
fn raw_texts_keep_every_character_up_to_their_closing_marks() {
    assert_eq!(
        reads(r##"a #"C:\new "x""#"##),
        "a \"C:\\\\new \\\"x\\\"\"; "
    );
    assert_eq!(reads(r###"a ##"one"#two"##"###), "a \"one\\\"#two\"; ");
    assert_eq!(reads(r##"a #""# #""x"#"##), "a \"\" \"\\\"x\"; ");
}

#[test]
fn numbers_are_plain_decimals() {
    assert_eq!(
        reads("a 0 7 -3 1.5 -0.25 123456789012345678 0.123456789"),
        "a 0 7 -3 1.5 -0.25 123456789012345678 0.123456789; "
    );
    for bad in [
        "0x10",
        "0o7",
        "0b1",
        "1_000",
        "1e3",
        "1.5e3",
        "+3",
        "007",
        "1.",
        ".5",
        "-.5",
        "+.5",
        "1.2.3",
        "1234567890123456789",
        "0.1234567890",
        "1px",
        "-1em",
        "00",
    ] {
        refused_at(&format!("a {bad}"), 2, "is not a number Bach reads");
    }
}

#[test]
fn only_lowercase_words_joined_by_dashes_go_without_quotes() {
    assert_eq!(
        reads("grace-period-ms x1 a-b-c9"),
        "grace-period-ms x1 a-b-c9; "
    );
    for bad in [
        "Foo",
        "a_b",
        "a--b",
        "a-",
        "-a",
        "é",
        "a.b",
        "DP-1",
        "2560x1440@144",
        "a:b",
        "-",
        "+",
        "@",
    ] {
        let (at, message) = refused(&format!("a {bad}"));
        assert_eq!(at, 2, "{bad}");
        assert!(
            message.contains("must be written in quotes") || message.contains("is not a number"),
            "{bad}: {message}"
        );
    }
    refused_at("Foo 1", 0, "must be written in quotes");
}

#[test]
fn the_words_of_kdl_1_are_named_as_such() {
    refused_at("a true", 2, "is KDL 1");
    refused_at("a false", 2, "is KDL 1");
    refused_at("a null", 2, "is KDL 1");
    refused_at("a r\"x\"", 2, "is KDL 1");
    refused_at("output r#\"DP-1\"#", 7, "is written `#\"...\"#`");
    assert_eq!(reads("r \"x\"\na r"), "r \"x\"; a r; ");
    refused_at("/- kdl-version 1\na 1", 3, "says it is KDL 1");
    assert_eq!(reads("/- other-thing 1\na 1"), "a 1; ");
    assert_eq!(reads("/- kdl-version 1 2\na 1"), "a 1; ");
    assert_eq!(reads("/- kdl-version 2\na 1"), "a 1; ");
    assert_eq!(reads("a\n/- kdl-version 1\n"), "a; ");
}

#[test]
fn the_keywords_of_kdl_2_are_refused() {
    refused_at("a #true", 2, "a switch is a word such as `on` or `off`");
    refused_at("a #false", 2, "a switch is a word");
    refused_at("a #null", 2, "`#null` is not used");
    refused_at("a #inf", 2, "`#inf` is not used");
    refused_at("a #-inf", 2, "`#-inf` is not used");
    refused_at("a #nan", 2, "`#nan` is not used");
    refused_at("a inf", 2, "`inf` is not used");
    refused_at("a -inf", 2, "`-inf` is not used");
    refused_at("a nan", 2, "`nan` is not used");
    refused_at("a #", 2, "`#` is not used");
}

#[test]
fn type_annotations_are_refused() {
    refused_at("a (u8)5", 2, "type annotations");
    refused_at("(x)a 5", 0, "type annotations");
    refused_at("a b=(u8)5", 4, "type annotations");
    refused_at("a )", 2, "type annotations");
}

#[test]
fn a_setting_stays_on_one_line() {
    refused_at("a 1 \\\n  2", 4, "cannot continue");
    refused_at("a \"\"\"\n  x\n  \"\"\"", 2, "several lines");
    refused_at("a #\"\"\"\n  x\n  \"\"\"#", 2, "several lines");
    refused_at("a \"one\ntwo\"", 2, "not closed");
    refused_at("a \"one", 2, "not closed");
    refused_at("a #\"one\ntwo\"#", 2, "not closed");
    refused_at("a #\"one\"", 2, "not closed");
    refused_at("a \"one \\\n two\"", 7, "after `\\` in a text");
    refused_at("a \"one \\  two\"", 7, "after `\\` in a text");
}

#[test]
fn a_wrong_escape_is_refused_where_it_stands() {
    for bad in [
        "\\x",
        "\\u",
        "\\u{}",
        "\\u{1234567}",
        "\\u{12",
        "\\u{g}",
        "\\u00e9",
        "\\0",
        "\\'",
    ] {
        refused_at(&format!("a \"ab{bad}\""), 5, "after `\\` in a text");
    }
    refused_at("a \"\\u{D800}\"", 3, "does not name a character");
    refused_at("a \"\\u{110000}\"", 3, "does not name a character");
}

#[test]
fn a_value_needs_a_space_before_it() {
    refused_at("a\"x\"", 1, "a space is missing");
    refused_at("a 1\"x\"", 3, "a space is missing");
    refused_at("a \"x\"\"y\"", 5, "a space is missing");
    refused_at("a \"x\"#\"y\"#", 5, "a space is missing");
    refused_at("a b=1\"x\"", 5, "a space is missing");
    assert_eq!(reads("a /-1 2"), "a 2; ");
    refused_at("a /-1\"x\"", 5, "a space is missing");
}

#[test]
fn a_property_is_a_word_an_equals_sign_and_a_value_with_no_space() {
    assert_eq!(
        reads("a x=1 y=\"two\" z=on w=#\"raw\"#"),
        "a x=1 y=\"two\" z=on w=\"raw\"; "
    );
    assert_eq!(reads("a x=1 x=2"), "a x=1 x=2; ");
    refused_at("a x = 1", 4, "no space around `=`");
    refused_at("a x =1", 4, "no space around `=`");
    refused_at("a x= 1", 5, "right after `x=`");
    refused_at("a x=", 4, "right after `x=`");
    refused_at("a x=\n", 4, "right after `x=`");
    refused_at("a x=;", 4, "right after `x=`");
    refused_at("a x=/-1", 4, "right after `x=`");
    refused_at("a x=y=1", 5, "no space around `=`");
    refused_at("a \"x\"=1", 2, "the name before `=`");
    refused_at("a 1=2", 2, "the name before `=`");
    refused_at("a =1", 2, "no space around `=`");
    refused_at("=1", 0, "the name of a setting is expected");
    refused_at("a=1", 1, "no space around `=`");
}

#[test]
fn a_setting_starts_with_its_name_without_quotes() {
    refused_at("\"a\" 1", 0, "without quotes");
    refused_at("1 2", 0, "the name of a setting is expected");
    refused_at(";", 0, "has no setting before it");
    refused_at("a;;", 2, "has no setting before it");
    refused_at("{ }", 0, "has no setting before it");
    refused_at("a {\n{ }\n}", 4, "has no setting before it");
}

#[test]
fn blocks_open_and_close_in_pairs() {
    refused_at("}", 0, "has no `{` before it");
    refused_at("a 1 }", 4, "has no `{` before it");
    refused_at("a { }\n}", 6, "has no `{` before it");
    refused_at("a {", 2, "never closed");
    refused_at("a {\n b {\n c 1\n", 7, "never closed");
    refused_at("a { } { }", 6, "already has a block");
    refused_at("a { } b", 6, "after the block of `a`");
    refused_at("a { } 1", 6, "after the block of `a`");
    refused_at("a { } \"x\"", 6, "after the block of `a`");
    assert_eq!(reads("a { }; b"), "a { }; b; ");
}

#[test]
fn slashdash_switches_off_a_setting_a_value_a_property_or_a_block() {
    assert_eq!(reads("/-a 1\nb 2"), "b 2; ");
    assert_eq!(reads("/- a 1 {\n c\n}\nb 2"), "b 2; ");
    assert_eq!(reads("a /-1 2 /-x=3 y=4 /- \"five\""), "a 2 y=4; ");
    assert_eq!(reads("a 1 /-{ b } { c } /-{ d }"), "a 1 { c; }; ");
    assert_eq!(reads("a /-{ b }"), "a; ");
    assert_eq!(reads("a {\n /-b 1\n c\n}"), "a { c; }; ");
    assert_eq!(reads("a /-{ b } { c }"), "a { c; }; ");
}

#[test]
fn slashdash_inside_a_setting_has_a_space_before_it() {
    refused_at("a/-1 2", 1, "a space is missing before this `/-`");
    refused_at("a 1/-2", 3, "a space is missing before this `/-`");
    refused_at("a/-{ }", 1, "a space is missing before this `/-`");
    refused_at("a { }/-{ }", 5, "a space is missing before this `/-`");
    refused_at("a \"x\"/-y=1", 5, "a space is missing before this `/-`");
    assert_eq!(reads("a/**//-1 2"), "a 2; ");
    assert_eq!(reads("a {/-b\n}"), "a { }; ");
}

#[test]
fn a_setting_that_is_switched_off_ends_with_its_line_not_at_a_semicolon() {
    refused_at("/-a 1; b", 5, "a `;` cannot end it");
    refused_at("/-a;", 3, "a `;` cannot end it");
    refused_at("a { /-b; c }", 7, "a `;` cannot end it");
    refused_at("/-a { };", 7, "a `;` cannot end it");
    assert_eq!(reads("/-a 1 // why\nb"), "b; ");
    assert_eq!(reads("a { /-b }; c"), "a { }; c; ");
    assert_eq!(reads("a /-1; b"), "a; b; ");
}

#[test]
fn what_is_switched_off_must_still_be_well_formed() {
    refused_at("/-a Foo", 4, "must be written in quotes");
    refused_at("a /-{ b ( }", 8, "type annotations");
    refused_at("a /-x= 1", 7, "right after `x=`");
    refused_at("a /-{ b", 4, "never closed");
    refused_at("/-a { } { }", 8, "already has a block");
}

#[test]
fn slashdash_needs_its_target_on_the_same_line() {
    refused_at("/-\na 1", 0, "`/-` switches off");
    refused_at("/-", 0, "`/-` switches off");
    refused_at("/- // why\na", 0, "`/-` switches off");
    refused_at("/-\"a\" 1", 0, "`/-` switches off");
    refused_at("/-{ }", 0, "`/-` switches off");
    refused_at("/-/-a", 0, "`/-` switches off");
    refused_at("a /-\n1", 2, "`/-` switches off");
    refused_at("a /-;", 2, "`/-` switches off");
    refused_at("a /-}", 2, "`/-` switches off");
    refused_at("a { } /-1", 6, "`/-` switches off");
    refused_at("a /-{ } 1", 8, "after the block of `a`");
    refused_at("a /-{ } /-1", 8, "`/-` switches off");
}

#[test]
fn blocks_nest_eight_deep_and_no_deeper_also_when_switched_off() {
    let nest = |depth: usize, prefix: &str| {
        format!("{prefix}{}{}", "a { ".repeat(depth), "} ".repeat(depth))
    };
    assert!(parse(&nest(MAX_DEPTH, "")).is_ok());
    assert!(parse(&nest(MAX_DEPTH, "/-")).is_ok());
    assert!(parse(&format!("a /-{{ {} }}", nest(MAX_DEPTH - 1, ""))).is_ok());
    refused_at(
        &nest(MAX_DEPTH + 1, ""),
        4 * MAX_DEPTH + 2,
        "nested more than 8 deep",
    );
    refused_at(
        &nest(MAX_DEPTH + 1, "/-"),
        4 * MAX_DEPTH + 4,
        "nested more than 8 deep",
    );
    refused_at(
        &format!("a /-{{ {} }}", nest(MAX_DEPTH, "")),
        4 * MAX_DEPTH + 4,
        "nested more than 8 deep",
    );
    assert!(parse(&format!("a \"{}\"", "{".repeat(100))).is_ok());
    assert!(parse(&format!("a // {}\n", "{".repeat(100))).is_ok());
    assert!(parse(&format!("a /* {} */", "{".repeat(100))).is_ok());
}

#[test]
fn characters_that_hide_or_reorder_text_are_refused_everywhere() {
    for (bad, name) in [
        ('\u{0}', "U+0000"),
        ('\u{8}', "U+0008"),
        ('\u{B}', "U+000B"),
        ('\u{C}', "U+000C"),
        ('\u{1B}', "U+001B"),
        ('\u{7F}', "U+007F"),
        ('\u{85}', "U+0085"),
        ('\u{200E}', "U+200E"),
        ('\u{200F}', "U+200F"),
        ('\u{2028}', "U+2028"),
        ('\u{2029}', "U+2029"),
        ('\u{202A}', "U+202A"),
        ('\u{202E}', "U+202E"),
        ('\u{2066}', "U+2066"),
        ('\u{2069}', "U+2069"),
        ('\u{FEFF}', "U+FEFF"),
    ] {
        refused_at(&format!("a {bad}"), 2, name);
        refused_at(&format!("a \"{bad}\""), 3, name);
        refused_at(&format!("a // {bad}\n"), 5, name);
        refused_at(&format!("a /* {bad} */"), 5, name);
        refused_at(&format!("a #\"{bad}\"#"), 4, name);
    }
    assert_eq!(reads("\u{FEFF}a 1"), "a 1; ");
    refused_at("\u{FEFF}\u{FEFF}a 1", 3, "U+FEFF");
}

#[test]
fn a_carriage_return_only_counts_with_a_line_feed() {
    assert_eq!(reads("a 1\r\nb 2\r\n"), "a 1; b 2; ");
    assert_eq!(reads("a 1 // why\r\nb 2"), "a 1; b 2; ");
    refused_at("a 1\rb 2", 3, "carriage return");
    refused_at("a 1\r", 3, "carriage return");
    refused_at("a \"x\r\ny\"", 2, "not closed");
}

#[test]
fn an_unusual_space_between_values_is_named() {
    for space in [
        '\u{A0}', '\u{1680}', '\u{2000}', '\u{200A}', '\u{202F}', '\u{205F}', '\u{3000}',
    ] {
        refused_at(&format!("a{space}1"), 0, "unusual space");
        refused_at(&format!("a {space}1"), 2, "unusual space");
    }
    assert_eq!(reads("a 1 //\u{A0}\n"), "a 1; ");
    assert_eq!(reads("a 1 /*\u{3000}*/"), "a 1; ");
}

#[test]
fn stray_marks_are_refused() {
    refused_at("a / b", 2, "a `/` is only used");
    refused_at("a [1]", 2, "`[` is not used");
    refused_at("a ]", 2, "`]` is not used");
    refused_at("a /* one /* two */", 2, "never closed with `*/`");
    refused_at("a */", 2, "must be written in quotes");
}

#[test]
fn files_that_overflow_the_kdl_librarys_stack_are_refused_on_a_small_one() {
    let json = "{\"name\": \"x\", \"list\": [1, 2, {\"a\": null}]},\n".repeat(4_000);
    let cases = [
        "}".repeat(100_000),
        "{".repeat(100_000),
        "a{".repeat(100_000),
        "\"".repeat(100_001),
        "/*".repeat(100_000),
        "/- ".repeat(100_000),
        "(a)".repeat(100_000),
        "} ) ( = ; \\ # \" x\n".repeat(10_000),
        "a /-{ } ".repeat(30_000),
        "/-a {\n".repeat(50_000),
        json,
    ];
    let reader = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(move || cases.iter().all(|case| parse(case).is_err()))
        .unwrap();
    assert!(reader.join().unwrap());
}

#[test]
fn a_block_switched_off_many_times_is_read_on_a_small_stack() {
    let text = format!("a {}\n", "/-{ } ".repeat(40_000));
    let reader = std::thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(move || parse(&text).map(|nodes| nodes.len()))
        .unwrap();
    assert_eq!(reader.join().unwrap(), Ok(1));
}

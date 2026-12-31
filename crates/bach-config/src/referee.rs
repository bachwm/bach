use kdl::{KdlDocument, KdlValue};

use crate::syntax::{Entry, Node, Value, parse};

pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Dice {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }

    pub(crate) fn chance(&mut self, percent: usize) -> bool {
        self.roll(100) < percent
    }

    pub(crate) fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.roll(from.len())]
    }
}

const NAMES: [&str; 20] = [
    "a",
    "version",
    "grace-period-ms",
    "output",
    "name",
    "x1",
    "on",
    "keep-refresh-rate",
    "scale",
    "turned",
    "right",
    "mirror",
    "mode",
    "position",
    "screen",
    "off",
    "flipped",
    "yes",
    "x",
    "y",
];

const PIECES: [&str; 28] = [
    "a", "Z", "é", "0", "9", " ", "  ", "\t", "\"", "\\", "#", "{", "}", "/", "*", "-", "=", ";",
    "(", "[", ".", "\u{A0}", "😀", "'", "//", "/*", "n", "u{41}",
];

const SOUP: [&str; 44] = [
    "{",
    "}",
    "\"",
    "#",
    "/",
    "*",
    "-",
    "=",
    ";",
    "\n",
    "\r\n",
    " ",
    "\t",
    "\\",
    "(",
    ")",
    "[",
    "]",
    "0",
    "1",
    ".",
    "a",
    "b=",
    "true",
    "null",
    "#true",
    "#null",
    "/-",
    "/*",
    "*/",
    "//",
    "\"\"\"",
    "é",
    "\u{A0}",
    "_",
    "+",
    "e",
    "x",
    "#\"",
    "\"#",
    "kdl-version",
    "\\n",
    "\\u{",
    "\\ ",
];

fn random_text(dice: &mut Dice) -> String {
    let mut text = String::new();
    for _ in 0..dice.roll(6) {
        text.push_str(dice.pick(&PIECES));
    }
    text
}

fn quoted(text: &str, dice: &mut Dice) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' if dice.chance(50) => out.push_str("\\t"),
            ' ' if dice.chance(10) => out.push_str("\\s"),
            c if dice.chance(5) => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn raw(text: &str, dice: &mut Dice) -> Option<String> {
    if text == "\"" || text.starts_with("\"\"") {
        return None;
    }
    let mut hashes = 1;
    while text.contains(&format!("\"{}", "#".repeat(hashes))) {
        hashes += 1;
    }
    hashes += dice.roll(2);
    let marks = "#".repeat(hashes);
    Some(format!("{marks}\"{text}\"{marks}"))
}

fn random_number(dice: &mut Dice) -> String {
    let mut number = String::new();
    if dice.chance(20) {
        number.push('-');
    }
    number.push_str(&dice.roll(100_000).to_string());
    if dice.chance(30) {
        number.push('.');
        for _ in 0..=dice.roll(4) {
            number.push_str(&dice.roll(10).to_string());
        }
    }
    number
}

fn random_value(dice: &mut Dice) -> (Value, String) {
    match dice.roll(4) {
        0 => {
            let word = dice.pick(&NAMES).to_string();
            (Value::Word(word.clone()), word)
        }
        1 => {
            let number = random_number(dice);
            (Value::Number(number.clone()), number)
        }
        _ => {
            let text = random_text(dice);
            let written = match raw(&text, dice) {
                Some(raw) if dice.chance(40) => raw,
                _ => quoted(&text, dice),
            };
            (Value::Text(text), written)
        }
    }
}

fn gap(dice: &mut Dice) -> &'static str {
    dice.pick(&[
        " ",
        " ",
        " ",
        "  ",
        "\t",
        " /* c */ ",
        "/**/",
        " /* { /* \" */ } */",
    ])
}

fn line_end(dice: &mut Dice) -> &'static str {
    dice.pick(&[
        "\n",
        "\n",
        "\n",
        "\r\n",
        ";",
        " ;\n",
        " // c }\n",
        " /* c\n d */\n",
        "\n\n",
        " //\r\n",
    ])
}

fn random_entry(dice: &mut Dice) -> (Entry, String) {
    let (value, written) = random_value(dice);
    if dice.chance(35) {
        let key = dice.pick(&NAMES).to_string();
        let written = format!("{key}={written}");
        (
            Entry {
                key: Some(key),
                value,
                at: 0,
            },
            written,
        )
    } else {
        (
            Entry {
                key: None,
                value,
                at: 0,
            },
            written,
        )
    }
}

fn random_block(dice: &mut Dice, depth: usize, out: &mut String) -> Vec<Node> {
    out.push('{');
    out.push_str(dice.pick(&["", " ", "\n", " // c\n"]));
    let nodes = random_nodes(dice, depth + 1, out, false);
    out.push_str(dice.pick(&["", " ", "\n"]));
    out.push('}');
    nodes
}

fn random_node(dice: &mut Dice, depth: usize, out: &mut String) -> Node {
    let name = dice.pick(&NAMES).to_string();
    out.push_str(&name);
    let mut entries = Vec::new();
    for _ in 0..dice.roll(4) {
        if dice.chance(15) {
            out.push_str(gap(dice));
            out.push_str("/-");
            out.push_str(dice.pick(&["", " "]));
            out.push_str(&random_entry(dice).1);
        } else {
            let (entry, written) = random_entry(dice);
            out.push_str(gap(dice));
            out.push_str(&written);
            entries.push(entry);
        }
    }
    let mut children = None;
    if depth < 3 {
        for _ in 0..dice.roll(3) {
            if children.is_none() && dice.chance(60) {
                out.push_str(dice.pick(&["", " "]));
                children = Some(random_block(dice, depth, out));
            } else {
                out.push_str(gap(dice));
                out.push_str("/-");
                out.push_str(dice.pick(&["", " "]));
                random_block(dice, depth, out);
            }
        }
    }
    out.push_str(dice.pick(&["", "", " "]));
    Node {
        name,
        at: 0,
        entries,
        opens: None,
        children,
    }
}

fn random_nodes(dice: &mut Dice, depth: usize, out: &mut String, top: bool) -> Vec<Node> {
    let mut nodes = Vec::new();
    let count = dice.roll(4);
    for index in 0..count {
        if dice.chance(20) {
            out.push_str(dice.pick(&[
                "",
                " ",
                "\n",
                "// c\n",
                "/* c */",
                "/* c\n d */",
                "/* c\r\n /* d */\n*/ ",
            ]));
        }
        let off = dice.chance(10);
        if off {
            out.push_str("/-");
            out.push_str(dice.pick(&["", " "]));
            random_node(dice, depth, out);
        } else {
            nodes.push(random_node(dice, depth, out));
        }
        if top || index + 1 < count || dice.chance(50) {
            let mut end = line_end(dice);
            while off && end.contains(';') {
                end = line_end(dice);
            }
            out.push_str(end);
        }
    }
    nodes
}

pub(crate) fn random_document(dice: &mut Dice) -> (Vec<Node>, String) {
    let mut out = String::new();
    if dice.chance(5) {
        out.push('\u{FEFF}');
    }
    let nodes = random_nodes(dice, 0, &mut out, true);
    (nodes, out)
}

pub(crate) fn damaged(text: &str, dice: &mut Dice) -> String {
    let mut text = text.to_string();
    for _ in 0..=dice.roll(3) {
        let mut at = dice.roll(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        match dice.roll(3) {
            0 => text.insert_str(at, dice.pick(&SOUP)),
            1 => {
                if let Some(c) = text[at..].chars().next() {
                    text.replace_range(at..at + c.len_utf8(), "");
                }
            }
            _ => {
                if let Some(c) = text[at..].chars().next() {
                    text.replace_range(at..at + c.len_utf8(), dice.pick(&SOUP));
                }
            }
        }
    }
    text
}

pub(crate) fn soup(dice: &mut Dice) -> String {
    let mut text = String::new();
    for _ in 0..dice.roll(12) {
        text.push_str(dice.pick(&SOUP));
    }
    text
}

fn unplaced(nodes: &[Node]) -> Vec<Node> {
    nodes
        .iter()
        .map(|node| Node {
            name: node.name.clone(),
            at: 0,
            entries: node
                .entries
                .iter()
                .map(|entry| Entry {
                    key: entry.key.clone(),
                    value: entry.value.clone(),
                    at: 0,
                })
                .collect(),
            opens: None,
            children: node.children.as_deref().map(unplaced),
        })
        .collect()
}

fn same_value(ours: &Value, theirs: &KdlValue) -> bool {
    match (ours, theirs) {
        (Value::Word(ours) | Value::Text(ours), KdlValue::String(theirs)) => ours == theirs,
        (Value::Number(ours), KdlValue::Integer(theirs)) => {
            ours.parse::<i128>().ok() == Some(*theirs)
        }
        (Value::Number(ours), KdlValue::Float(theirs)) => {
            ours.contains('.') && ours.parse::<f64>().ok() == Some(*theirs)
        }
        _ => false,
    }
}

fn same(ours: &[Node], theirs: &KdlDocument) -> bool {
    let theirs = theirs.nodes();
    ours.len() == theirs.len()
        && ours.iter().zip(theirs).all(|(ours, theirs)| {
            ours.name == theirs.name().value()
                && theirs.ty().is_none()
                && ours.entries.len() == theirs.entries().len()
                && ours
                    .entries
                    .iter()
                    .zip(theirs.entries())
                    .all(|(ours, theirs)| {
                        ours.key.as_deref() == theirs.name().map(|name| name.value())
                            && theirs.ty().is_none()
                            && same_value(&ours.value, theirs.value())
                    })
                && match (&ours.children, theirs.children()) {
                    (None, None) => true,
                    (Some(ours), Some(theirs)) => same(ours, theirs),
                    _ => false,
                }
        })
}

fn quarrel(text: &str) -> Option<String> {
    let ours = parse(text).ok()?;
    match KdlDocument::parse_v2(text) {
        Ok(theirs) if same(&ours, &theirs) => None,
        Ok(theirs) => Some(format!("they read it differently:\n{ours:#?}\n{theirs:#?}")),
        Err(error) => Some(format!(
            "the kdl library refused it: {:?}",
            error
                .diagnostics
                .first()
                .map(|first| (first.span.offset(), first.message.clone()))
        )),
    }
}

fn smallest(text: &str) -> String {
    let mut text: Vec<char> = text.chars().collect();
    let mut size = text.len();
    while size > 0 {
        let mut at = 0;
        while at < text.len() {
            let mut shorter = text.clone();
            shorter.drain(at..(at + size).min(text.len()));
            if quarrel(&shorter.iter().collect::<String>()).is_some() {
                text = shorter;
            } else {
                at += size;
            }
        }
        size /= 2;
    }
    text.into_iter().collect()
}

fn agrees(text: &str) -> Option<bool> {
    parse(text).ok()?;
    if quarrel(text).is_some() {
        let small = smallest(text);
        panic!(
            "Bach read {small:?} and {}",
            quarrel(&small).unwrap_or_default()
        );
    }
    Some(true)
}

fn from_env(name: &str, otherwise: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(otherwise)
}

pub(crate) fn rounds(usual: usize) -> usize {
    usual * from_env("BACH_CONFIG_ROUNDS", 1) as usize
}

pub(crate) fn seed(usual: u64) -> u64 {
    usual + from_env("BACH_CONFIG_SEED", 0) * 1_000
}

fn on_a_large_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn a_written_document_is_read_back_as_it_was_meant_and_the_kdl_library_agrees() {
    on_a_large_stack(|| {
        let mut dice = Dice::new(seed(1));
        let mut settings = 0;
        for _ in 0..rounds(3_000) {
            let (meant, text) = random_document(&mut dice);
            let ours = match parse(&text) {
                Ok(ours) => ours,
                Err(fault) => panic!(
                    "{fault:?} in a written document, near {:?}",
                    text.get(fault.at.saturating_sub(40)..)
                        .map(|rest| rest.chars().take(80).collect::<String>())
                ),
            };
            assert_eq!(unplaced(&ours), meant, "{text:?}");
            assert_eq!(agrees(&text), Some(true));
            settings += meant.len();
        }
        assert!(settings > 3_000, "only {settings} settings were written");
    });
}

#[test]
fn whatever_bach_reads_from_a_damaged_document_the_kdl_library_reads_the_same() {
    on_a_large_stack(|| {
        let mut dice = Dice::new(seed(2));
        let mut read = 0;
        let mut refused = 0;
        for _ in 0..rounds(6_000) {
            let (_, text) = random_document(&mut dice);
            let text = damaged(&text, &mut dice);
            match agrees(&text) {
                Some(_) => read += 1,
                None => refused += 1,
            }
        }
        assert!(read > 500, "only {read} damaged documents were read");
        assert!(
            refused > 500,
            "only {refused} damaged documents were refused"
        );
    });
}

#[test]
fn whatever_bach_reads_from_a_soup_of_marks_the_kdl_library_reads_the_same() {
    on_a_large_stack(|| {
        let mut dice = Dice::new(seed(3));
        let mut read = 0;
        for _ in 0..rounds(60_000) {
            let text = soup(&mut dice);
            if agrees(&text).is_some() {
                read += 1;
            }
        }
        assert!(read > 600, "only {read} soups were read");
    });
}

#[test]
fn the_examples_of_the_kdl_library_that_bach_reads_mean_the_same() {
    on_a_large_stack(|| {
        for text in [
            "a 1 2 3 x y z",
            "a key=val 3 {\n    b\n    c 1 2\n}",
            "a { b; c }",
            "a \"Hello\\nWorld\"",
            "a #\"C:\\Users\\zkat\"#",
            "a ##\"hello\"#world\"##",
            "a 1.5 -2 0.001",
            "a /-1 2 /-k=3 /-{ b } { c }",
            "/- kdl-version 2\na",
        ] {
            agrees(text);
        }
    });
}

#[test]
#[ignore = "needs BACH_KDL_SUITE, the tests/test_cases folder of the kdl-org/kdl repository"]
fn of_the_kdl_test_suite_bach_reads_only_valid_documents_and_reads_them_as_the_kdl_library_does() {
    let suite = std::path::PathBuf::from(std::env::var("BACH_KDL_SUITE").unwrap());
    on_a_large_stack(move || {
        let mut read = Vec::new();
        let mut total = 0;
        for input in std::fs::read_dir(suite.join("input")).unwrap() {
            let input = input.unwrap();
            let name = input.file_name();
            let Ok(text) = std::fs::read_to_string(input.path()) else {
                continue;
            };
            total += 1;
            if parse(&text).is_err() {
                continue;
            }
            assert!(
                suite.join("expected_kdl").join(&name).exists(),
                "Bach read {name:?}, which the suite calls invalid"
            );
            if let Some(quarrel) = quarrel(&text) {
                panic!("Bach read {name:?} and {quarrel}");
            }
            read.push(name);
        }
        println!("Bach read {} of {total} documents", read.len());
        assert!(read.len() > 20 && total > 300);
    });
}

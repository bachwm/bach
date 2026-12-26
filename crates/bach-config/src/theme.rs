use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::syntax::{Entry, Node, Value, after_the_value};
use crate::{Error, Errors, MAX_ERRORS, examine_as, leaf, version_first, wm};

pub const USUAL: &str = "aurora";
pub const MAX_NAME_BYTES: usize = 64;
pub const SHADES: [(&str, Shade); 2] = [("dark", Shade::Dark), ("light", Shade::Light)];

pub const PARTS: [(&str, Part); 8] = [
    ("apps", Part::Apps),
    ("bar", Part::Bar),
    ("launcher", Part::Launcher),
    ("notifications", Part::Notifications),
    ("screenshot", Part::Screenshot),
    ("settings", Part::Settings),
    ("terminal", Part::Terminal),
    ("windows", Part::Windows),
];

const READABLE: f64 = 4.5;
const SEEN: f64 = 3.0;
pub const STEPS: u8 = 16;

const THEME_TAKES: &str = "`theme` takes the name of one theme in quotes, 1 to 64 bytes of letters, digits, `.`, `_` and `-` that begin with a letter, as in `theme \"aurora\"`";
const MODE_TAKES: &str = "`mode` takes one of the words `dark` and `light`, without quotes";
const ACCENT_TAKES: &str =
    "`accent` takes one colour written `\"#rrggbb\"`, as in `accent \"#33ccff\"`";

const PARTS_TAKEN: &str = "`always-dark` and `always-light` take the names of one or more parts, each once in the file, as in `always-dark \"terminal\"`; the parts are apps, bar, launcher, notifications, screenshot, settings, terminal and windows";

pub type Colour = [u8; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shade {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Apps,
    Bar,
    Launcher,
    Notifications,
    Screenshot,
    Settings,
    Terminal,
    Windows,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub theme: String,
    pub mode: Shade,
    pub accent: Option<Colour>,
    pub always: BTreeMap<Part, Shade>,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            theme: USUAL.to_string(),
            mode: Shade::default(),
            accent: None,
            always: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colours {
    pub background: Colour,
    pub card: Colour,
    pub chosen: Colour,
    pub text: Colour,
    pub soft_text: Colour,
    pub quiet_text: Colour,
    pub accent: Colour,
    pub accent_end: Colour,
    pub accent_text: Colour,
    pub on_accent: Colour,
    pub focus: Colour,
    pub ring: Colour,
    pub glow: Colour,
    pub error: Colour,
    pub warning: Colour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub dark: Colours,
    pub light: Colours,
}

pub const BUILT_IN: Theme = Theme {
    dark: Colours {
        background: [0x0b, 0x0f, 0x16],
        card: [0x10, 0x15, 0x1f],
        chosen: [0x19, 0x1f, 0x2e],
        text: [0xff, 0xff, 0xff],
        soft_text: [0xdd, 0xe2, 0xee],
        quiet_text: [0xd5, 0xda, 0xea],
        accent: [0x2f, 0xf0, 0xa8],
        accent_end: [0x9a, 0x86, 0xff],
        accent_text: [0xa8, 0xf0, 0xd2],
        on_accent: [0x05, 0x13, 0x0f],
        focus: [0x4f, 0xe8, 0xb4],
        ring: [0x6f, 0xd0, 0xd8],
        glow: [0x58, 0xd8, 0xc0],
        error: [0xff, 0xa0, 0x8f],
        warning: [0xff, 0xb0, 0x2e],
    },
    light: Colours {
        background: [0xef, 0xf2, 0xf7],
        card: [0xff, 0xff, 0xff],
        chosen: [0xe7, 0xec, 0xf4],
        text: [0x12, 0x18, 0x24],
        soft_text: [0x27, 0x2f, 0x3e],
        quiet_text: [0x54, 0x5d, 0x70],
        accent: [0x1f, 0xd3, 0x9a],
        accent_end: [0xa5, 0x94, 0xff],
        accent_text: [0x00, 0x70, 0x4f],
        on_accent: [0x05, 0x13, 0x0f],
        focus: [0x00, 0x84, 0x5c],
        ring: [0x3c, 0x74, 0xb8],
        glow: [0x4c, 0xc0, 0xb4],
        error: [0xb3, 0x26, 0x1e],
        warning: [0x8f, 0x52, 0x00],
    },
};

type Role = (&'static str, fn(&mut Colours) -> &mut Colour);

pub(crate) const ROLES: [Role; 15] = [
    ("background", |all| &mut all.background),
    ("card", |all| &mut all.card),
    ("chosen", |all| &mut all.chosen),
    ("text", |all| &mut all.text),
    ("soft-text", |all| &mut all.soft_text),
    ("quiet-text", |all| &mut all.quiet_text),
    ("accent", |all| &mut all.accent),
    ("accent-end", |all| &mut all.accent_end),
    ("accent-text", |all| &mut all.accent_text),
    ("on-accent", |all| &mut all.on_accent),
    ("focus", |all| &mut all.focus),
    ("ring", |all| &mut all.ring),
    ("glow", |all| &mut all.glow),
    ("error", |all| &mut all.error),
    ("warning", |all| &mut all.warning),
];

const GROUNDS: [&str; 3] = ["background", "card", "chosen"];

const PAIRS: [(&str, &[&str], f64); 9] = [
    ("text", &GROUNDS, READABLE),
    ("soft-text", &GROUNDS, READABLE),
    ("quiet-text", &GROUNDS, READABLE),
    ("accent-text", &GROUNDS, READABLE),
    ("error", &GROUNDS, READABLE),
    ("warning", &GROUNDS, READABLE),
    ("on-accent", &["accent", "accent-end"], READABLE),
    ("focus", &GROUNDS, SEEN),
    ("ring", &GROUNDS, SEEN),
];

fn brightness(colour: Colour) -> f64 {
    let [red, green, blue] = colour.map(|part| {
        let part = f64::from(part) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

pub fn contrast(one: Colour, other: Colour) -> f64 {
    let (one, other) = (brightness(one), brightness(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

pub fn between(from: Colour, to: Colour, steps: u8) -> Colour {
    let [red, green, blue] = from;
    let [to_red, to_green, to_blue] = to;
    [(red, to_red), (green, to_green), (blue, to_blue)].map(|(from, to)| {
        let (steps, most) = (u16::from(steps.min(STEPS)), u16::from(STEPS));
        let sum = u16::from(from) * (most - steps) + u16::from(to) * steps;
        u8::try_from((sum + most / 2) / most).unwrap_or(u8::MAX)
    })
}

impl Colours {
    pub fn is_dark(&self) -> bool {
        brightness(self.background) < brightness(self.text)
    }

    pub fn with_accent(self, accent: Colour) -> Colours {
        let grounds = [self.background, self.card, self.chosen];
        let told_apart = |least: f64| {
            (0..STEPS)
                .map(|steps| between(accent, self.text, steps))
                .find(|colour| grounds.iter().all(|on| contrast(*colour, *on) >= least))
                .unwrap_or(self.text)
        };
        let (black, white) = ([0; 3], [u8::MAX; 3]);
        let on_accent = if contrast(black, accent) >= contrast(white, accent) {
            black
        } else {
            white
        };
        Colours {
            accent,
            accent_end: accent,
            accent_text: told_apart(READABLE),
            on_accent,
            focus: told_apart(SEEN),
            ring: told_apart(SEEN),
            glow: accent,
            ..self
        }
    }
}

impl Theme {
    pub fn colours(&self, shade: Shade, accent: Option<Colour>) -> Colours {
        let colours = match shade {
            Shade::Dark => self.dark,
            Shade::Light => self.light,
        };
        accent.map_or(colours, |accent| colours.with_accent(accent))
    }
}

pub fn read(bytes: &[u8]) -> Result<Theme, Vec<Error>> {
    examine_as(bytes, theme).0
}

pub fn read_choice(bytes: &[u8]) -> Result<Choice, Vec<Error>> {
    examine_as(bytes, choice).0
}

pub fn chosen_in(bytes: &[u8], theme: &str, mode: Shade) -> Result<String, Vec<Error>> {
    let values = |nodes: &[Node], errors: &mut Errors<'_>| {
        choice(nodes, errors);
        ["theme", "mode"].map(|name| {
            let node = nodes.iter().find(|node| node.name == name)?;
            node.entries.first().map(|entry| entry.at)
        })
    };
    let [theme_at, mode_at] = examine_as(bytes, values).0?;
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    let word = SHADES.iter().find(|(_, shade)| *shade == mode);
    let mut news = [
        ("theme", format!("\"{theme}\""), theme_at),
        (
            "mode",
            word.map_or_else(String::new, |(word, _)| (*word).to_owned()),
            mode_at,
        ),
    ];
    news.sort_by_key(|(.., at)| Reverse(*at));
    for (setting, value, at) in news {
        if let Some(at) = at {
            text.replace_range(at..after_the_value(&text, at), &value);
        } else {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&format!("{setting} {value}\n"));
        }
    }
    read_choice(text.as_bytes()).map(|_| text)
}

fn colour(value: &Value) -> Option<Colour> {
    let [_, red, green, blue] = wm::colour(value)?.to_be_bytes();
    Some([red, green, blue])
}

fn name(value: &Value) -> Option<String> {
    let Value::Text(text) = value else {
        return None;
    };
    let fits = text.len() <= MAX_NAME_BYTES
        && text.starts_with(|first: char| first.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
    fits.then(|| text.clone())
}

fn shade(value: &Value) -> Option<Shade> {
    let Value::Word(word) = value else {
        return None;
    };
    SHADES
        .iter()
        .find(|(written, _)| written == word)
        .map(|(_, shade)| *shade)
}

fn each<'a>(
    nodes: impl Iterator<Item = &'a Node>,
    errors: &mut Errors<'_>,
    mut take: impl FnMut(&'a Node, &mut Errors<'_>) -> bool,
) {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for node in nodes {
        if errors.count >= MAX_ERRORS {
            break;
        }
        let name = node.name.as_str();
        if let Some(first) = seen.get(name) {
            errors.again(node.at, *first, |earlier| {
                format!("`{name}` is given twice; the first time is on line {earlier}")
            });
        } else if take(node, errors) {
            seen.insert(name, node.at);
        }
    }
}

fn always(node: &Node, shade: Shade, always: &mut BTreeMap<Part, Shade>, errors: &mut Errors<'_>) {
    let part = |entry: &Entry| match (&entry.key, &entry.value) {
        (None, Value::Text(text)) => PARTS.iter().find(|(name, _)| name == text),
        _ => None,
    };
    let mut parts = node.entries.iter().map(part);
    let fits = node.children.is_none()
        && !node.entries.is_empty()
        && parts.all(|part| part.is_some_and(|(_, part)| always.insert(*part, shade).is_none()));
    if !fits {
        errors.add(node.at, PARTS_TAKEN);
    }
}

fn choice(nodes: &[Node], errors: &mut Errors<'_>) -> Choice {
    let mut choice = Choice::default();
    each(version_first(nodes, errors), errors, |node, errors| {
        match node.name.as_str() {
            "theme" => {
                if let Some(name) = leaf(node, THEME_TAKES, errors, name) {
                    choice.theme = name;
                }
            }
            "mode" => {
                if let Some(mode) = leaf(node, MODE_TAKES, errors, shade) {
                    choice.mode = mode;
                }
            }
            "accent" => choice.accent = leaf(node, ACCENT_TAKES, errors, colour),
            "always-dark" => always(node, Shade::Dark, &mut choice.always, errors),
            "always-light" => always(node, Shade::Light, &mut choice.always, errors),
            other => {
                errors.add(
                    node.at,
                    format!(
                        "`theme.kdl` knows no setting `{other}`; it holds `theme`, `mode`, `accent`, `always-dark` and `always-light`"
                    ),
                );
                return false;
            }
        }
        true
    });
    choice
}

fn theme(nodes: &[Node], errors: &mut Errors<'_>) -> Theme {
    let nodes = version_first(nodes, errors);
    let (mut dark, mut light) = (None, None);
    each(nodes, errors, |node, errors| {
        let slot = match shade(&Value::Word(node.name.clone())) {
            Some(Shade::Dark) => &mut dark,
            Some(Shade::Light) => &mut light,
            None => {
                errors.add(
                    node.at,
                    format!(
                        "a theme knows no `{}`; it holds the blocks `dark` and `light`",
                        node.name
                    ),
                );
                return false;
            }
        };
        *slot = Some(colours(node, errors));
        true
    });
    for (name, found) in [("dark", &dark), ("light", &light)] {
        if found.is_none() && errors.count < MAX_ERRORS {
            errors.add(
                0,
                format!(
                    "a theme needs a block `{name}`, as in `{name} {{ background \"#0b0f14\" … }}`"
                ),
            );
        }
    }
    Theme {
        dark: dark.unwrap_or_default(),
        light: light.unwrap_or_default(),
    }
}

fn colours(node: &Node, errors: &mut Errors<'_>) -> Colours {
    let mut colours = Colours::default();
    let Some(children) = &node.children else {
        errors.add(node.at, format!("`{}` takes a block of colours", node.name));
        return colours;
    };
    if let Some(entry) = node.entries.first() {
        errors.add(entry.at, format!("`{}` takes no value", node.name));
    }
    let mut found: BTreeMap<&str, (Colour, usize)> = BTreeMap::new();
    let before = errors.count;
    each(children.iter(), errors, |line, errors| {
        let known = ROLES.iter().find(|(role, _)| *role == line.name);
        let Some((role, slot)) = known else {
            let roles: Vec<String> = ROLES.iter().map(|(role, _)| format!("`{role}`")).collect();
            errors.add(
                line.at,
                format!(
                    "a theme knows no colour `{}`; it knows {}",
                    line.name,
                    roles.join(", ")
                ),
            );
            return false;
        };
        let expects =
            format!("`{role}` takes one colour written `\"#rrggbb\"`, as in `{role} \"#33ccff\"`");
        if let Some(read) = leaf(line, &expects, errors, colour) {
            *slot(&mut colours) = read;
            found.insert(role, (read, line.at));
        }
        true
    });
    if errors.count > before {
        return colours;
    }
    let missing: Vec<String> = ROLES
        .iter()
        .filter(|(role, _)| !found.contains_key(role))
        .map(|(role, _)| format!("`{role}`"))
        .collect();
    if !missing.is_empty() {
        errors.add(
            node.at,
            format!("`{}` lacks {}", node.name, missing.join(", ")),
        );
        return colours;
    }
    for (role, grounds, least) in PAIRS {
        let worst = grounds
            .iter()
            .filter_map(|ground| {
                let (colour, at) = found.get(role)?;
                let (on, _) = found.get(ground)?;
                Some((contrast(*colour, *on), *at, *ground))
            })
            .chain((role == "on-accent").then(|| faded(&found)).flatten())
            .min_by(|one, other| one.0.total_cmp(&other.0));
        if let Some((contrast, at, ground)) = worst
            && contrast < least
        {
            errors.add(
                at,
                format!(
                    "`{role}` cannot be told from `{ground}` well enough in `{}`: their contrast is {:.2} and has to be {least} or more",
                    node.name,
                    (contrast * 100.0).floor() / 100.0
                ),
            );
        }
    }
    colours
}

fn faded(found: &BTreeMap<&str, (Colour, usize)>) -> Option<(f64, usize, &'static str)> {
    let (on_accent, at) = found.get("on-accent")?;
    let (accent, _) = found.get("accent")?;
    let (end, _) = found.get("accent-end")?;
    let least = (1..STEPS)
        .map(|steps| contrast(*on_accent, between(*accent, *end, steps)))
        .min_by(f64::total_cmp)?;
    Some((least, *at, "the fade from accent to accent-end"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = include_str!("../../../share/bach/themes/aurora.kdl");

    fn refused(file: &str) -> Vec<String> {
        let read = read(file.as_bytes()).unwrap_err();
        read.iter().map(ToString::to_string).collect()
    }

    fn chosen(text: &str) -> Result<Choice, Vec<Error>> {
        read_choice(format!("version 1\n{text}\n").as_bytes())
    }

    #[test]
    fn the_file_of_aurora_holds_the_built_in_theme() {
        assert_eq!(read(FILE.as_bytes()), Ok(BUILT_IN));
    }

    #[test]
    fn every_theme_that_bach_brings_can_be_used() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../share/bach/themes");
        let mut names = Vec::new();
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let theme = read(&std::fs::read(&path).unwrap());
            assert!(theme.is_ok(), "{path:?}: {theme:?}");
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            for shade in ["dark", "light"] {
                let picture = format!("{folder}/../desktop/wallpapers/{name}-{shade}.jpg");
                let shipped = name == USUAL && shade == "dark";
                assert!(shipped || std::fs::exists(&picture).unwrap(), "{picture}");
            }
            names.push(name);
        }
        names.sort();
        assert_eq!(
            names,
            [
                "aurora", "dusk", "ember", "fern", "gilt", "glow", "ivory", "lagoon", "reef"
            ]
        );
    }

    #[test]
    fn a_file_with_nothing_but_its_version_is_aurora_in_dark() {
        assert_eq!(chosen(""), Ok(Choice::default()));
        assert_eq!(Choice::default().theme, "aurora");
        assert_eq!(Choice::default().mode, Shade::Dark);
        assert!(read_choice(b"").is_err());
    }

    #[test]
    fn a_choice_is_read() {
        assert_eq!(
            chosen(
                "theme \"my-own.2\"\nmode light\naccent \"#Ff8000\"\nalways-dark \"bar\" \"terminal\""
            ),
            Ok(Choice {
                theme: "my-own.2".to_string(),
                mode: Shade::Light,
                accent: Some([255, 128, 0]),
                always: [Part::Bar, Part::Terminal]
                    .map(|part| (part, Shade::Dark))
                    .into(),
            })
        );
    }

    #[test]
    fn a_theme_is_never_named_by_a_path() {
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        for name in ["", "..", ".hidden", "a/b", "../a", "7up", "a b", "é", &long] {
            let line = format!("theme \"{name}\"");
            let errors = chosen(&line).unwrap_err();
            assert_eq!(errors.len(), 1, "{line}");
            assert_eq!(errors.first().unwrap().message, THEME_TAKES);
        }
        assert!(chosen(&format!("theme \"{}\"", "x".repeat(MAX_NAME_BYTES))).is_ok());
    }

    #[test]
    fn a_choice_that_cannot_be_used_is_said_with_its_line() {
        for (line, at) in [
            ("theme glow", 2),
            ("mode \"dark\"", 2),
            ("mode timed", 2),
            ("accent \"33ccff\"", 2),
            ("accent \"#3cf\"", 2),
            ("accent red", 2),
            ("accent \"#33ccff\" { }", 2),
            ("colour \"#33ccff\"", 2),
            ("mode dark\nmode light", 3),
            ("always-dark", 2),
            ("always-dark bar", 2),
            ("always-dark \"lock\"", 2),
            ("always-dark \"bar\" { }", 2),
            ("always-dark part=\"bar\"", 2),
            ("always-dark \"bar\"\nalways-light \"bar\"", 3),
        ] {
            let errors = chosen(line).unwrap_err();
            assert_eq!(errors.len(), 1, "{line}");
            assert_eq!(errors.first().unwrap().line, at, "{line}");
        }
    }

    #[test]
    fn a_theme_needs_both_blocks_with_every_colour() {
        assert_eq!(refused("version 1\n").len(), 2);
        let without = FILE.replacen("accent-end", "// accent-end", 2);
        assert_eq!(
            refused(&without)
                .iter()
                .filter(|error| error.ends_with("lacks `accent-end`"))
                .count(),
            2
        );
        for (role, _) in ROLES {
            let line = format!("    {role} \"");
            assert_eq!(FILE.matches(&line).count(), 2, "{role}");
            let broken = FILE.replacen(&line, &format!("    {role} \"x"), 1);
            assert_eq!(refused(&broken).len(), 1, "{role}");
        }
    }

    #[test]
    fn what_a_theme_does_not_know_is_a_mistake() {
        for broken in [
            FILE.replacen("dark {", "night {", 1),
            FILE.replacen("dark {", "dark 7 {", 1),
            FILE.replacen("light {", "dark {", 1),
            FILE.replacen("    card ", "    cards ", 1),
            FILE.replacen("    card ", "    background ", 1),
            "version 1\ndark\nlight\n".to_string(),
        ] {
            assert!(!refused(&broken).is_empty(), "{broken}");
        }
    }

    #[test]
    fn a_theme_whose_text_is_hard_to_read_is_refused_at_the_line_of_that_text() {
        let broken = FILE.replacen("quiet-text \"#d5daea\"", "quiet-text \"#5a6470\"", 1);
        let at = FILE
            .lines()
            .position(|line| line.contains("#d5daea"))
            .unwrap();
        let errors = read(broken.as_bytes()).unwrap_err();
        let [error] = errors.as_slice() else {
            panic!("{errors:?}");
        };
        assert_eq!(error.line, at + 1);
        assert_eq!(
            error.message,
            "`quiet-text` cannot be told from `chosen` well enough in `dark`: their contrast is 2.73 and has to be 4.5 or more"
        );
    }

    #[test]
    fn words_have_to_be_readable_on_the_whole_fade_of_the_accent() {
        let broken = FILE
            .replacen("accent \"#2ff0a8\"", "accent \"#000000\"", 1)
            .replacen("accent-end \"#9a86ff\"", "accent-end \"#ffffff\"", 1)
            .replacen("on-accent \"#05130f\"", "on-accent \"#757575\"", 1);
        let errors = read(broken.as_bytes()).unwrap_err();
        let [error] = errors.as_slice() else {
            panic!("{errors:?}");
        };
        assert!(
            error.message.starts_with(
                "`on-accent` cannot be told from `the fade from accent to accent-end` well enough in `dark`"
            ),
            "{error:?}"
        );
    }

    #[test]
    fn contrast_is_counted_as_the_web_guidelines_do() {
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 1e-9);
        assert!((contrast([255; 3], [0; 3]) - 21.0).abs() < 1e-9);
        assert!((contrast([0x77; 3], [255; 3]) - 4.478).abs() < 1e-3);
        assert!((contrast([7, 8, 9], [7, 8, 9]) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn an_accent_of_your_own_can_be_read_whatever_colour_it_is() {
        let steps = [0, 51, 102, 119, 128, 153, 204, 255];
        for shade in [Shade::Dark, Shade::Light] {
            let usual = BUILT_IN.colours(shade, None);
            for red in steps {
                for green in steps {
                    for blue in steps {
                        let accent = [red, green, blue];
                        let mut colours = BUILT_IN.colours(shade, Some(accent));
                        assert_eq!((colours.accent, colours.accent_end), (accent, accent));
                        assert_eq!((colours.text, colours.card), (usual.text, usual.card));
                        let mut of = |wanted: &str| {
                            let (_, slot) = ROLES.iter().find(|(role, _)| *role == wanted).unwrap();
                            *slot(&mut colours)
                        };
                        for (role, grounds, least) in PAIRS {
                            for ground in grounds {
                                let found = contrast(of(role), of(ground));
                                assert!(found >= least, "{accent:?} {shade:?} {role} {ground}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_accent_that_can_be_read_stays_as_it_is() {
        let accent = [0xff, 0x80, 0x00];
        let dark = BUILT_IN.colours(Shade::Dark, Some(accent));
        assert_eq!([dark.accent_text, dark.focus, dark.ring], [accent; 3]);
        assert_eq!(dark.on_accent, [0; 3]);
        let light = BUILT_IN.colours(Shade::Light, Some(accent));
        assert_ne!(light.accent_text, accent);
    }

    #[test]
    fn a_choice_changes_two_values_and_nothing_else_in_the_file() {
        let changed = |text: &str| chosen_in(text.as_bytes(), "gilt", Shade::Light);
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
            assert_eq!(changed(before).as_deref(), Ok(after));
            assert_eq!(changed(after).as_deref(), Ok(after));
        }
        for wrong in [
            "",
            "theme \"gilt\"\n",
            "version 1\nmode grey\n",
            "version 1\nmode dark {",
        ] {
            assert!(changed(wrong).is_err(), "{wrong}");
        }
        assert!(chosen_in(b"version 1", "a\" b", Shade::Dark).is_err());
    }
}

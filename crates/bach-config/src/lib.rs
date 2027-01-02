pub mod autoname;
pub mod lock;
pub mod login;
pub mod look;
pub mod power;
mod profile;
#[cfg(test)]
mod referee;
mod syntax;
mod tablet;
#[cfg(test)]
mod templates;
#[cfg(test)]
mod tests;
pub mod theme;
pub mod wm;

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

pub use lock::{HeldOffBy, LOCK_KEY, Lock, LockContract, Locking, OWN_LOCK, SAFE_MODE_KEYS};
pub use profile::{
    MAX_PROFILE_NAME_CHARACTERS, MAX_PROFILE_OUTPUTS, MAX_PROFILES, Profile, profile_name_fits,
};
use syntax::{Entry, Fault, Node, Value};
pub use tablet::{Keys, TABLET_BUTTONS, Tablet};

pub const MAX_BYTES: usize = 262_144;
pub const MAX_DEPTH: usize = 8;
pub const MAX_ERRORS: usize = 32;
pub const VERSION: u64 = 1;
pub const GRACE_PERIOD_MS_RANGE: RangeInclusive<u64> = 0..=60_000;
pub const SCREENS_OFF_AFTER_MINUTES_RANGE: RangeInclusive<u64> = 0..=1_440;
pub const MAX_OUTPUTS: usize = 64;
pub const MAX_OUTPUT_NAME_BYTES: usize = 128;
pub const MAX_NAMES: usize = 64;
pub const MAX_NAMED_MONITORS: usize = 8;
pub const MAX_MAIN_SCREENS: usize = 8;
pub const MAX_GIVEN_NAME_BYTES: usize = 32;
pub const SCALE_ONE: u32 = 120;
pub const SCALES: [(&str, u32); 9] = [
    ("1", 120),
    ("1.25", 150),
    ("1.5", 180),
    ("1.75", 210),
    ("2", 240),
    ("2.25", 270),
    ("2.5", 300),
    ("2.75", 330),
    ("3", 360),
];
pub const MODE_SIDE_RANGE: RangeInclusive<u32> = 1..=16_384;
pub const MODE_MILLIHERTZ_RANGE: RangeInclusive<u32> = 1_000..=1_000_000;
pub const POSITION_RANGE: RangeInclusive<i32> = -1_000_000..=1_000_000;
pub const SWITCHES: [(&str, Switch); 2] = [("off", Switch::Off), ("on", Switch::On)];
pub const FLIPS: [(&str, bool); 2] = [("yes", true), ("no", false)];
pub const MAX_XKB_BYTES: usize = 256;
pub const MAX_XKB_ITEM_BYTES: usize = 64;
pub const MAX_LAYOUTS: usize = 4;
pub const MAX_XKB_OPTIONS: usize = 16;
pub const REPEAT_DELAY_MS_RANGE: RangeInclusive<u64> = 100..=5_000;
pub const REPEAT_RATE_RANGE: RangeInclusive<u64> = 0..=100;
pub const MAX_COMMAND_WORDS: usize = 64;
pub const SHOWN_MOST: usize = 2048;
pub const MAX_COMMAND_WORD_BYTES: usize = 1_024;
pub const MAX_COMMAND_BYTES: usize = 64_512;
pub const TURNS: [(&str, Turned); 3] = [
    ("right", Turned::Right),
    ("left", Turned::Left),
    ("upside-down", Turned::UpsideDown),
];

const OUTPUT_TAKES: &str = "`output` takes the name of one monitor in quotes, 1 to 128 bytes long";
const OUTPUT_BLOCK: &str = "`output` takes a block, as in `output \"name\" { scale 1.5 }`";
const SCALE_TAKES: &str = "`scale` takes one of 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75 and 3";
const TURNED_TAKES: &str =
    "`turned` takes one of the words `right`, `left` and `upside-down`, without quotes";
const MIRROR_TAKES: &str = "`mirror` takes the name of one monitor in quotes, 1 to 128 bytes long";
const MODE_TAKES: &str = "`mode` takes a size and, if wanted, a refresh rate, in quotes, as in `mode \"2560x1440@144\"` or `mode \"2560x1440\"`: each side from 1 to 16384, the rate from 1 to 1000 with at most 3 digits after the point and nothing behind it, so `@60` and not `@60Hz`";
const POSITION_TAKES: &str = "`position` takes `x=` and `y=`, each one whole number from -1000000 to 1000000, as in `position x=2560 y=0`";
const SCREEN_TAKES: &str = "`screen` takes one of the words `off` and `on`, without quotes";
const NAME_TAKES: &str = "`name` takes the name you give, then the names of the monitors it stands for, each in quotes, as in `name \"desk\" \"DEL-U2720Q-7XYZ\"`: the name you give is 1 to 32 bytes of letters, digits, `.`, `_`, `+` and `-` and begins with a letter, it is not `none`, which `mirror none` means, and it stands for 1 to 8 monitors";
const MAIN_SCREEN_TAKES: &str = "`main-screen` takes the names of 1 to 8 monitors, each in quotes, as in `main-screen \"big\" \"small\"`; the first one that is there is the main screen";
const NOT_A_NAME: &str = "none";
const NO_MANAGER: &str = "none";
const KEYBOARD_BLOCK: &str =
    "`keyboard` takes a block and no value, as in `keyboard { layout \"us,ru\" }`";
const TOUCHPAD_BLOCK: &str = "`touchpad` takes a block and no value, as in `touchpad { tap yes }`";
const MOUSE_BLOCK: &str = "`mouse` takes a block and no value, as in `mouse { speed 20 }`";
const SPEEDS: RangeInclusive<i32> = -100..=100;
const SCROLLS: [(&str, Scroll); 3] = [
    ("two-finger", Scroll::TwoFinger),
    ("edge", Scroll::Edge),
    ("off", Scroll::Off),
];
const MAX_CARD_BYTES: usize = 64;
const DRAWING_CARD_TAKES: &str = "`drawing-card` takes the word `auto` without quotes, or the address of a graphics card in quotes, as `bachctl status` shows it, such as \"0000:01:00.0\"";
const X11_APPS: [(&str, X11Apps); 2] = [
    ("sharp", X11Apps::Sharp),
    ("right-size", X11Apps::RightSize),
];
const LID_CLOSED_PANELS: [(&str, LidClosedPanel); 2] = [
    ("off", LidClosedPanel::Off),
    ("lit-when-alone", LidClosedPanel::LitWhenAlone),
];
const LIDS_CLOSED: [(&str, LidClosed); 2] = [
    ("sleep", LidClosed::Sleep),
    ("stay-awake", LidClosed::StayAwake),
];
const POWER_BUTTONS: [(&str, PowerButton); 5] = [
    ("ask", PowerButton::Ask),
    ("sleep", PowerButton::Sleep),
    ("screens-off", PowerButton::ScreensOff),
    ("shut-down", PowerButton::ShutDown),
    ("nothing", PowerButton::Nothing),
];
const UNDER_LOADS: [(&str, UnderLoad); 3] = [
    ("keep-animations", UnderLoad::KeepAnimations),
    ("drop-effects", UnderLoad::DropEffects),
    ("keep-all", UnderLoad::KeepAll),
];
const XKB_CHARACTERS: &str = "letters, digits, `_` and `-`";
const XKB_OPTION_CHARACTERS: &str = "letters, digits, `_`, `-` and `:`";
const CLASHES: [(&str, &str, &str); 2] = [
    (
        "scale",
        "mirror",
        "a monitor that mirrors another shows that monitor's picture, fitted to its own screen",
    ),
    (
        "position",
        "mirror",
        "a monitor that mirrors another takes no spot on the desktop",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turned {
    Right,
    Left,
    UpsideDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub name: String,
    pub monitors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    pub scale_120: Option<u32>,
    pub turned: Option<Turned>,
    pub mirror: Option<String>,
    pub mode: Option<Mode>,
    pub position: Option<Position>,
    pub screen: Option<Switch>,
    pub flipped: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyboard {
    pub layout: Option<String>,
    pub variant: Option<String>,
    pub options: Option<String>,
    pub model: Option<String>,
    pub repeat_delay_ms: Option<u32>,
    pub repeat_rate: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    TwoFinger,
    Edge,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum X11Apps {
    Sharp,
    RightSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidClosedPanel {
    Off,
    LitWhenAlone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LidClosed {
    Sleep,
    StayAwake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerButton {
    Ask,
    Sleep,
    ScreensOff,
    ShutDown,
    Nothing,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnderLoad {
    #[default]
    KeepAnimations,
    DropEffects,
    KeepAll,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Touchpad {
    pub tap: Option<bool>,
    pub natural_scroll: Option<bool>,
    pub scroll: Option<Scroll>,
    pub off_while_typing: Option<bool>,
    pub speed: Option<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mouse {
    pub speed: Option<i32>,
    pub acceleration: Option<bool>,
    pub left_handed: Option<bool>,
    pub natural_scroll: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
}

impl Command {
    pub fn shown(&self) -> String {
        let mut text = String::new();
        for word in std::iter::once(&self.program).chain(&self.args) {
            if !text.is_empty() {
                text.push(' ');
            }
            let plain = !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c));
            if plain {
                text.push_str(word);
            } else {
                text.push_str(&format!("{word:?}").replace('`', "\\u{60}"));
            }
            if text.len() > SHOWN_MOST {
                let cut = text.floor_char_boundary(SHOWN_MOST);
                text.truncate(cut);
                text.push_str(" …");
                break;
            }
        }
        text
    }
}

pub const USUAL_MANAGER: &str = "bach-wm";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Manager {
    #[default]
    Usual,
    Nobody,
    Named(Command),
}

impl Manager {
    pub fn command(&self) -> Option<Command> {
        match self {
            Manager::Usual => Some(Command {
                program: USUAL_MANAGER.to_string(),
                args: Vec::new(),
            }),
            Manager::Nobody => None,
            Manager::Named(command) => Some(command.clone()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub grace_period_ms: Option<u64>,
    pub screens_off_after_minutes: Option<u64>,
    pub screens_off_on_battery_after_minutes: Option<u64>,
    pub names: Vec<Name>,
    pub outputs: Vec<Output>,
    pub main_screen: Vec<String>,
    pub drawing_card: Option<DrawingCard>,
    pub profiles: Vec<Profile>,
    pub keyboard: Option<Keyboard>,
    pub touchpad: Option<Touchpad>,
    pub mouse: Option<Mouse>,
    pub tablet: Option<Tablet>,
    pub x11_apps: Option<X11Apps>,
    pub lid_closed_panel: Option<LidClosedPanel>,
    pub lid_closed_on_battery: Option<LidClosed>,
    pub lid_closed_on_charger: Option<LidClosed>,
    pub lid_closed_with_monitors: Option<LidClosed>,
    pub power_button: Option<PowerButton>,
    pub under_load: Option<UnderLoad>,
    pub window_manager: Manager,
    pub emergency_terminal: Option<Command>,
    pub lock: Locking,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawingCard {
    Auto,
    At(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl std::error::Error for Error {}

fn place(bytes: &[u8], at: usize) -> (usize, usize) {
    let before = bytes.get(..at).unwrap_or(bytes);
    let line = before.iter().filter(|b| **b == b'\n').count() + 1;
    let start = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |newline| newline + 1);
    let column = before
        .get(start..)
        .unwrap_or_default()
        .iter()
        .filter(|b| **b & 0xC0 != 0x80)
        .count()
        + 1;
    let marked = line == 1 && at > 0 && bytes.starts_with("\u{FEFF}".as_bytes());
    (line, column - usize::from(marked))
}

struct Errors<'a> {
    bytes: &'a [u8],
    found: Vec<Error>,
    count: usize,
    looked: usize,
}

impl Errors<'_> {
    fn add(&mut self, at: usize, message: impl Into<String>) {
        self.count += 1;
        if self.found.len() < MAX_ERRORS {
            let (line, column) = self.place(at);
            self.found.push(Error {
                line,
                column,
                message: message.into(),
            });
        }
    }

    fn again(&mut self, at: usize, first: usize, message: impl FnOnce(usize) -> String) {
        self.count += 1;
        if self.found.len() < MAX_ERRORS {
            let earlier = self.place(first).0;
            let (line, column) = self.place(at);
            self.found.push(Error {
                line,
                column,
                message: message(earlier),
            });
        }
    }

    fn place(&mut self, at: usize) -> (usize, usize) {
        self.looked += 1;
        place(self.bytes, at)
    }
}

fn one<'a, T>(
    node: &'a Node,
    expects: &str,
    errors: &mut Errors<'_>,
    read: impl Fn(&'a Value) -> Option<T>,
) -> Option<T> {
    let before = errors.count;
    let mut arguments = node.entries.iter().filter(|entry| entry.key.is_none());
    let first = arguments.next();
    let value = first.and_then(|entry| read(&entry.value));
    match (first, &value, arguments.next()) {
        (None, _, _) => errors.add(node.at, expects),
        (Some(first), None, _) => errors.add(first.at, expects),
        (Some(_), Some(_), Some(second)) => errors.add(second.at, expects),
        (Some(_), Some(_), None) => {}
    }
    for entry in &node.entries {
        if let Some(key) = &entry.key {
            errors.add(entry.at, format!("`{}` has no property `{key}`", node.name));
        }
    }
    if errors.count == before { value } else { None }
}

fn leaf<'a, T>(
    node: &'a Node,
    expects: &str,
    errors: &mut Errors<'_>,
    read: impl Fn(&'a Value) -> Option<T>,
) -> Option<T> {
    let value = one(node, expects, errors, read);
    if node.children.is_some() {
        errors.add(node.at, format!("`{}` takes no block", node.name));
        return None;
    }
    value
}

fn manager(node: &Node, errors: &mut Errors<'_>) -> Manager {
    if let ([entry], None) = (node.entries.as_slice(), &node.children)
        && entry.key.is_none()
        && entry.value == Value::Word(NO_MANAGER.to_string())
    {
        return Manager::Nobody;
    }
    let or = &format!("the word `{NO_MANAGER}` without quotes, or ");
    command_or(or, node, errors).map_or(Manager::Usual, Manager::Named)
}

fn command(node: &Node, errors: &mut Errors<'_>) -> Option<Command> {
    command_or("", node, errors)
}

fn command_or(or: &str, node: &Node, errors: &mut Errors<'_>) -> Option<Command> {
    let expects = format!(
        "`{}` takes {or}a program and its arguments, each in quotes, 1 to {MAX_COMMAND_WORDS} of them, each 1 to {MAX_COMMAND_WORD_BYTES} bytes with no NUL",
        node.name
    );
    let before = errors.count;
    if node.entries.is_empty() {
        errors.add(node.at, &expects);
    }
    let mut words = Vec::new();
    for (count, entry) in node.entries.iter().enumerate() {
        if let Some(key) = &entry.key {
            errors.add(entry.at, format!("`{}` has no property `{key}`", node.name));
            continue;
        }
        let word = match &entry.value {
            Value::Text(text)
                if (1..=MAX_COMMAND_WORD_BYTES).contains(&text.len())
                    && !text.contains('\0')
                    && count < MAX_COMMAND_WORDS =>
            {
                text
            }
            _ => {
                errors.add(entry.at, &expects);
                break;
            }
        };
        words.push(word.clone());
    }
    if node.children.is_some() {
        errors.add(node.at, format!("`{}` takes no block", node.name));
    }
    if words.iter().map(String::len).sum::<usize>() > MAX_COMMAND_BYTES {
        errors.add(
            node.at,
            format!(
                "the program and the arguments of `{}` are longer than {MAX_COMMAND_BYTES} bytes together",
                node.name
            ),
        );
    }
    if errors.count != before {
        return None;
    }
    let mut words = words.into_iter();
    let program = words.next()?;
    Some(Command {
        program,
        args: words.collect(),
    })
}

fn whole(
    node: &Node,
    range: &RangeInclusive<u64>,
    expects: &str,
    errors: &mut Errors<'_>,
) -> Option<u64> {
    leaf(node, expects, errors, |value| match value {
        Value::Number(text) => text.parse::<u64>().ok().filter(|n| range.contains(n)),
        _ => None,
    })
}

fn screens_off_after(node: &Node, errors: &mut Errors<'_>) -> Option<u64> {
    let expects = format!(
        "`{}` takes one whole number from {} to {}, where 0 means never",
        node.name,
        SCREENS_OFF_AFTER_MINUTES_RANGE.start(),
        SCREENS_OFF_AFTER_MINUTES_RANGE.end()
    );
    whole(node, &SCREENS_OFF_AFTER_MINUTES_RANGE, &expects, errors)
}

fn scale(value: &Value) -> Option<u32> {
    match value {
        Value::Number(text) => SCALES
            .iter()
            .find(|(written, _)| written == text)
            .map(|(_, scale)| *scale),
        _ => None,
    }
}

fn turned(value: &Value) -> Option<Turned> {
    match value {
        Value::Word(word) => TURNS
            .iter()
            .find(|(written, _)| written == word)
            .map(|(_, turned)| *turned),
        _ => None,
    }
}

fn monitor(value: &Value) -> Option<&str> {
    match value {
        Value::Text(name) if (1..=MAX_OUTPUT_NAME_BYTES).contains(&name.len()) => Some(name),
        _ => None,
    }
}

fn drawing_card(value: &Value) -> Option<DrawingCard> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b".:-_".contains(&b);
    match value {
        Value::Word(word) if word == "auto" => Some(DrawingCard::Auto),
        Value::Text(at) if (1..=MAX_CARD_BYTES).contains(&at.len()) && at.bytes().all(plain) => {
            Some(DrawingCard::At(at.clone()))
        }
        _ => None,
    }
}

fn main_screen<'a>(node: &'a Node, errors: &mut Errors<'_>) -> Vec<(&'a str, usize)> {
    let mut found: Vec<(&'a str, usize)> = Vec::new();
    if node.entries.is_empty() {
        errors.add(node.at, MAIN_SCREEN_TAKES);
    }
    for entry in &node.entries {
        if let Some(key) = &entry.key {
            errors.add(entry.at, format!("`main-screen` has no property `{key}`"));
            continue;
        }
        match monitor(&entry.value) {
            Some(name) if found.iter().any(|(known, _)| *known == name) => errors.add(
                entry.at,
                format!("the monitor {name:?} is given twice in this `main-screen`"),
            ),
            Some(name) if found.len() < MAX_MAIN_SCREENS => found.push((name, entry.at)),
            _ => {
                errors.add(entry.at, MAIN_SCREEN_TAKES);
                break;
            }
        }
    }
    if node.children.is_some() {
        errors.add(node.at, "`main-screen` takes no block");
    }
    found
}

fn given(value: &Value) -> Option<&str> {
    let Value::Text(name) = value else {
        return None;
    };
    let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-');
    let begins = name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic());
    (begins
        && name != NOT_A_NAME
        && name.len() <= MAX_GIVEN_NAME_BYTES
        && name.bytes().all(allowed))
    .then_some(name.as_str())
}

fn digits(text: &str, most: usize) -> Option<u32> {
    let plain = !text.is_empty() && text.len() <= most && text.bytes().all(|b| b.is_ascii_digit());
    let padded = text.len() > 1 && text.starts_with('0');
    if plain && !padded {
        text.parse().ok()
    } else {
        None
    }
}

fn millihertz(rate: &str) -> Option<u32> {
    let (whole, fraction) = match rate.split_once('.') {
        Some((whole, fraction)) if (1..=3).contains(&fraction.len()) => (whole, fraction),
        Some(_) => return None,
        None => (rate, ""),
    };
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let thousandths: u32 = fraction
        .bytes()
        .zip([100, 10, 1])
        .map(|(digit, worth)| u32::from(digit - b'0') * worth)
        .sum();
    let rate = digits(whole, 4)? * 1_000 + thousandths;
    MODE_MILLIHERTZ_RANGE.contains(&rate).then_some(rate)
}

fn mode(value: &Value) -> Option<Mode> {
    let Value::Text(text) = value else {
        return None;
    };
    let (size, rate) = match text.split_once('@') {
        Some((size, rate)) => (size, Some(rate)),
        None => (text.as_str(), None),
    };
    let (width, height) = size.split_once('x')?;
    let side = |text: &str| digits(text, 5).filter(|side| MODE_SIDE_RANGE.contains(side));
    let refresh_mhz = match rate {
        Some(rate) => Some(millihertz(rate)?),
        None => None,
    };
    Some(Mode {
        width: side(width)?,
        height: side(height)?,
        refresh_mhz,
    })
}

fn switch(value: &Value) -> Option<Switch> {
    match value {
        Value::Word(word) => SWITCHES
            .iter()
            .find(|(written, _)| written == word)
            .map(|(_, switch)| *switch),
        _ => None,
    }
}

fn word<T: Copy>(table: &[(&str, T)]) -> impl Fn(&Value) -> Option<T> {
    move |value| match value {
        Value::Word(word) => table
            .iter()
            .find(|(written, _)| written == word)
            .map(|(_, found)| *found),
        _ => None,
    }
}

fn one_word<T: Copy>(node: &Node, table: &[(&str, T)], errors: &mut Errors<'_>) -> Option<T> {
    let words: Vec<String> = table.iter().map(|(word, _)| format!("`{word}`")).collect();
    let (last, others) = words.split_last()?;
    let expects = format!(
        "`{}` takes one of the words {} and {last}, without quotes",
        node.name,
        others.join(", ")
    );
    leaf(node, &expects, errors, word(table))
}

fn signed(value: &Value, range: &RangeInclusive<i32>) -> Option<i32> {
    match value {
        Value::Number(text) if text != "-0" => {
            text.parse::<i32>().ok().filter(|n| range.contains(n))
        }
        _ => None,
    }
}

fn coordinate(value: &Value) -> Option<i32> {
    signed(value, &POSITION_RANGE)
}

fn position(node: &Node, errors: &mut Errors<'_>) -> Option<Position> {
    let (mut x, mut y) = (None, None);
    let (mut x_at, mut y_at) = (None, None);
    let mut told = false;
    let mut misshapen = |at: usize, errors: &mut Errors<'_>| {
        if !told {
            errors.add(at, POSITION_TAKES);
            told = true;
        }
    };
    for entry in &node.entries {
        let (slot, first) = match entry.key.as_deref() {
            Some("x") => (&mut x, &mut x_at),
            Some("y") => (&mut y, &mut y_at),
            Some(key) => {
                errors.add(entry.at, format!("`position` has no property `{key}`"));
                continue;
            }
            None => {
                misshapen(entry.at, errors);
                continue;
            }
        };
        if first.is_some() {
            let key = entry.key.as_deref().unwrap_or_default();
            errors.add(entry.at, format!("`{key}` is given twice in `position`"));
            continue;
        }
        *first = Some(entry.at);
        *slot = coordinate(&entry.value);
        if slot.is_none() {
            misshapen(entry.at, errors);
        }
    }
    if x_at.is_none() || y_at.is_none() {
        misshapen(node.at, errors);
    }
    if node.children.is_some() {
        errors.add(node.at, "`position` takes no block");
    }
    Some(Position { x: x?, y: y? })
}

#[derive(Default)]
struct Block<'a> {
    scale_120: Option<u32>,
    turned: Option<Turned>,
    mirror: Option<(&'a str, usize)>,
    mode: Option<Mode>,
    position: Option<Position>,
    screen: Option<Switch>,
    flipped: Option<bool>,
}

fn inside<'a>(node: &'a Node, errors: &mut Errors<'_>) -> Block<'a> {
    let mut block = Block::default();
    let Some(children) = &node.children else {
        errors.add(node.at, OUTPUT_BLOCK);
        return block;
    };
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for child in children {
        if let Some(first) = seen.get(child.name.as_str()) {
            errors.again(child.at, *first, |earlier| {
                format!(
                    "`{}` is set twice in this block; the first time is on line {earlier}",
                    child.name
                )
            });
            continue;
        }
        for (one, other, why) in CLASHES {
            let met = if child.name == one {
                seen.get(other)
            } else if child.name == other {
                seen.get(one)
            } else {
                None
            };
            if let Some(met) = met {
                errors.again(child.at, *met, |earlier| {
                    format!(
                        "`{one}` and `{other}` cannot be in one block (the other is on line {earlier}): {why}"
                    )
                });
            }
        }
        match child.name.as_str() {
            "scale" => block.scale_120 = leaf(child, SCALE_TAKES, errors, scale),
            "turned" => block.turned = leaf(child, TURNED_TAKES, errors, turned),
            "mirror" => {
                block.mirror =
                    leaf(child, MIRROR_TAKES, errors, monitor).map(|name| (name, child.at));
            }
            "mode" => block.mode = leaf(child, MODE_TAKES, errors, mode),
            "position" => block.position = position(child, errors),
            "screen" => block.screen = leaf(child, SCREEN_TAKES, errors, switch),
            "flipped" => block.flipped = yes_no(child, errors),
            _ => {
                errors.add(
                    child.at,
                    format!("an `output` block has no setting `{}`", child.name),
                );
                continue;
            }
        }
        seen.insert(child.name.as_str(), child.at);
    }
    block
}

struct Outputs<'a> {
    found: Vec<Output>,
    named: BTreeMap<&'a str, usize>,
    blocks: usize,
    mirrors: BTreeMap<&'a str, usize>,
    copied: Vec<(&'a str, usize)>,
    most: usize,
    holder: &'static str,
}

impl<'a> Outputs<'a> {
    fn new(most: usize, holder: &'static str) -> Self {
        Outputs {
            found: Vec::new(),
            named: BTreeMap::new(),
            blocks: 0,
            mirrors: BTreeMap::new(),
            copied: Vec::new(),
            most,
            holder,
        }
    }

    fn add(&mut self, node: &'a Node, errors: &mut Errors<'_>) {
        self.blocks += 1;
        if self.blocks == self.most + 1 {
            errors.add(
                node.at,
                format!(
                    "{} has more than {} `output` blocks",
                    self.holder, self.most
                ),
            );
        }
        let name = one(node, OUTPUT_TAKES, errors, monitor);
        let block = inside(node, errors);
        let Some(name) = name else {
            return;
        };
        let mirror = match block.mirror {
            Some((copied, at)) if copied == name => {
                errors.add(at, format!("the monitor {name:?} cannot mirror itself"));
                None
            }
            other => other,
        };
        if let Some(first) = self.named.get(name) {
            errors.again(node.at, *first, |earlier| {
                format!(
                    "the monitor {name:?} has two `output` blocks; the first is on line {earlier}"
                )
            });
            return;
        }
        self.named.insert(name, node.at);
        if let Some((copied, at)) = mirror {
            self.mirrors.insert(name, at);
            self.copied.push((copied, at));
        }
        if self.found.len() < self.most {
            self.found.push(Output {
                name: name.to_string(),
                scale_120: block.scale_120,
                turned: block.turned,
                mirror: mirror.map(|(copied, _)| copied.to_string()),
                mode: block.mode,
                position: block.position,
                screen: block.screen,
                flipped: block.flipped,
            });
        }
    }

    fn overlaps(&self, names: &Names<'a>, errors: &mut Errors<'_>) {
        if self.blocks > self.most {
            return;
        }
        let blocks: Vec<(&'a str, usize)> = self.named.iter().map(|(n, at)| (*n, *at)).collect();
        for (at, (one, line)) in blocks.iter().enumerate() {
            for (other, first) in blocks.iter().skip(at + 1) {
                if let Some(monitor) = names.same(one, other) {
                    let (later, earlier) = if line > first {
                        ((*one, *line), (*other, *first))
                    } else {
                        ((*other, *first), (*one, *line))
                    };
                    errors.again(later.1, earlier.1, |earlier_line| {
                        format!(
                            "the `output` blocks for {:?} and {:?} (line {earlier_line}) can both be for the monitor {monitor:?}; a monitor has one block",
                            later.0, earlier.0
                        )
                    });
                }
            }
        }
        for (name, at) in &self.mirrors {
            let copied = self
                .found
                .iter()
                .find(|output| output.name == *name)
                .and_then(|output| output.mirror.as_deref());
            if let Some(copied) = copied
                && copied != *name
                && names.same(name, copied).is_some()
            {
                errors.add(
                    *at,
                    format!(
                        "{name:?} and {copied:?} name the same monitor, which cannot mirror itself"
                    ),
                );
            }
        }
        for (copied, at) in &self.copied {
            for (mirroring, first) in &self.mirrors {
                if mirroring != copied && at != first && names.same(copied, mirroring).is_some() {
                    errors.again(*at, *first, |line| {
                        format!(
                            "the monitor {copied:?} mirrors another monitor itself as {mirroring:?} (line {line}); only a monitor that shows its own picture can be mirrored"
                        )
                    });
                }
            }
        }
    }

    fn chains(&self, errors: &mut Errors<'_>) {
        for (copied, at) in &self.copied {
            if let Some(first) = self.mirrors.get(copied) {
                errors.again(*at, *first, |line| {
                    format!(
                        "the monitor {copied:?} mirrors another monitor itself (line {line}); only a monitor that shows its own picture can be mirrored"
                    )
                });
            }
        }
    }
}

struct Names<'a> {
    found: Vec<(&'a str, Vec<&'a str>, usize)>,
    lines: usize,
}

impl<'a> Names<'a> {
    fn add(&mut self, node: &'a Node, errors: &mut Errors<'_>) {
        self.lines += 1;
        if self.lines == MAX_NAMES + 1 {
            errors.add(
                node.at,
                format!("the file has more than {MAX_NAMES} `name` lines"),
            );
        }
        let before = errors.count;
        let mut arguments = node.entries.iter().filter(|entry| entry.key.is_none());
        let name = match arguments.next() {
            None => {
                errors.add(node.at, NAME_TAKES);
                None
            }
            Some(first) => {
                let name = given(&first.value);
                if name.is_none() {
                    errors.add(first.at, NAME_TAKES);
                }
                name
            }
        };
        let mut monitors: Vec<&'a str> = Vec::new();
        for entry in arguments {
            match monitor(&entry.value) {
                Some(_) if monitors.len() == MAX_NAMED_MONITORS => {
                    errors.add(entry.at, NAME_TAKES);
                    break;
                }
                Some(named) if monitors.contains(&named) => errors.add(
                    entry.at,
                    format!("the monitor {named:?} is given twice in this `name`"),
                ),
                Some(named) => monitors.push(named),
                None => errors.add(entry.at, NAME_TAKES),
            }
        }
        if name.is_some() && monitors.is_empty() && errors.count == before {
            errors.add(node.at, NAME_TAKES);
        }
        for entry in &node.entries {
            if let Some(key) = &entry.key {
                errors.add(entry.at, format!("`name` has no property `{key}`"));
            }
        }
        if node.children.is_some() {
            errors.add(node.at, "`name` takes no block");
        }
        let Some(name) = name else {
            return;
        };
        if let Some((_, _, first)) = self.found.iter().find(|(known, ..)| *known == name) {
            errors.again(node.at, *first, |earlier| {
                format!("the name {name:?} is given twice; the first time is on line {earlier}")
            });
            return;
        }
        if errors.count == before && self.found.len() < MAX_NAMES {
            self.found.push((name, monitors, node.at));
        }
    }

    fn check(&self, errors: &mut Errors<'_>) {
        for (at, (name, monitors, line)) in self.found.iter().enumerate() {
            if let Some((_, _, other)) = self
                .found
                .iter()
                .find(|(_, others, _)| others.contains(name))
            {
                errors.again(*line, *other, |earlier| {
                    format!(
                        "the name {name:?} is also the name of a monitor in the `name` on line {earlier}"
                    )
                });
            }
            for named in monitors {
                let earlier = self
                    .found
                    .iter()
                    .take(at)
                    .find(|(_, others, _)| others.contains(named));
                if let Some((other, _, first)) = earlier {
                    errors.again(*line, *first, |earlier| {
                        format!(
                            "the monitor {named:?} already has the name {other:?} on line {earlier}; a monitor has one name"
                        )
                    });
                }
            }
        }
    }

    fn cover(&self, name: &'a str) -> Vec<&'a str> {
        match self.found.iter().find(|(known, ..)| *known == name) {
            Some((_, monitors, _)) => monitors.clone(),
            None => vec![name],
        }
    }

    fn covers(&self, one: &'a str, other: &'a str) -> bool {
        let all = self.cover(one);
        self.cover(other).iter().all(|named| all.contains(named))
    }

    fn same(&self, one: &'a str, other: &'a str) -> Option<&'a str> {
        let others = self.cover(other);
        self.cover(one)
            .into_iter()
            .find(|named| others.contains(named))
    }
}

#[derive(Clone, Copy)]
enum List {
    Layouts,
    Variants,
    Options,
    Model,
}

impl List {
    fn expects(self) -> String {
        let (name, what) = match self {
            List::Layouts => (
                "layout",
                format!(
                    "1 to {MAX_LAYOUTS} XKB layouts in quotes, split by commas, as in `layout \"us,ru\"`"
                ),
            ),
            List::Variants => (
                "variant",
                "one XKB variant for each layout in quotes, split by commas and empty for a layout without one, as in `variant \",phonetic\"`".to_string(),
            ),
            List::Options => (
                "options",
                format!(
                    "1 to {MAX_XKB_OPTIONS} XKB options in quotes, split by commas, as in `options \"grp:alt_shift_toggle,caps:escape\"`"
                ),
            ),
            List::Model => (
                "model",
                "one XKB keyboard model in quotes, as in `model \"pc105\"`".to_string(),
            ),
        };
        let characters = match self {
            List::Options => XKB_OPTION_CHARACTERS,
            List::Layouts | List::Variants | List::Model => XKB_CHARACTERS,
        };
        format!(
            "`{name}` takes {what}; each name is 1 to {MAX_XKB_ITEM_BYTES} bytes of {characters}, at most {MAX_XKB_BYTES} bytes in all"
        )
    }
}

fn xkb_name(item: &str, also: &[u8]) -> bool {
    (1..=MAX_XKB_ITEM_BYTES).contains(&item.len())
        && item
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b) || also.contains(&b))
}

fn xkb(list: List) -> impl Fn(&Value) -> Option<&str> {
    move |value| {
        let Value::Text(text) = value else {
            return None;
        };
        if text.len() > MAX_XKB_BYTES {
            return None;
        }
        let items: Vec<&str> = text.split(',').collect();
        let plain = |item: &&str| xkb_name(item, b"");
        let fits = match list {
            List::Layouts => items.len() <= MAX_LAYOUTS && items.iter().all(plain),
            List::Variants => {
                items.len() <= MAX_LAYOUTS
                    && items.iter().all(|item| item.is_empty() || plain(item))
            }
            List::Options => {
                items.len() <= MAX_XKB_OPTIONS && items.iter().all(|item| xkb_name(item, b":"))
            }
            List::Model => items.len() == 1 && items.iter().all(plain),
        };
        fits.then_some(text.as_str())
    }
}

fn keyboard(node: &Node, errors: &mut Errors<'_>) -> Option<Keyboard> {
    let before = errors.count;
    let Some(children) = &node.children else {
        errors.add(node.at, KEYBOARD_BLOCK);
        return None;
    };
    if !node.entries.is_empty() {
        errors.add(node.at, KEYBOARD_BLOCK);
    }
    let mut keyboard = Keyboard::default();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut variant_at = None;
    for child in children {
        if let Some(first) = seen.get(child.name.as_str()) {
            errors.again(child.at, *first, |earlier| {
                format!(
                    "`{}` is set twice in this block; the first time is on line {earlier}",
                    child.name
                )
            });
            continue;
        }
        let text = |list: List, errors: &mut Errors<'_>| {
            leaf(child, &list.expects(), errors, xkb(list)).map(str::to_string)
        };
        match child.name.as_str() {
            "layout" => keyboard.layout = text(List::Layouts, errors),
            "variant" => {
                keyboard.variant = text(List::Variants, errors);
                variant_at = Some(child.at);
            }
            "options" => keyboard.options = text(List::Options, errors),
            "model" => keyboard.model = text(List::Model, errors),
            "repeat-delay-ms" => {
                let expects = format!(
                    "`repeat-delay-ms` takes one whole number from {} to {}",
                    REPEAT_DELAY_MS_RANGE.start(),
                    REPEAT_DELAY_MS_RANGE.end()
                );
                keyboard.repeat_delay_ms = whole(child, &REPEAT_DELAY_MS_RANGE, &expects, errors)
                    .and_then(|delay| u32::try_from(delay).ok());
            }
            "repeat-rate" => {
                let expects = format!(
                    "`repeat-rate` takes one whole number of keys a second from {} to {}, where 0 means a held key is not repeated",
                    REPEAT_RATE_RANGE.start(),
                    REPEAT_RATE_RANGE.end()
                );
                keyboard.repeat_rate = whole(child, &REPEAT_RATE_RANGE, &expects, errors)
                    .and_then(|rate| u32::try_from(rate).ok());
            }
            _ => {
                errors.add(
                    child.at,
                    format!("a `keyboard` block has no setting `{}`", child.name),
                );
                continue;
            }
        }
        seen.insert(child.name.as_str(), child.at);
    }
    let layout_refused = seen.contains_key("layout") && keyboard.layout.is_none();
    if let (Some(variant), Some(at), false) = (&keyboard.variant, variant_at, layout_refused) {
        let layouts = keyboard
            .layout
            .as_deref()
            .map_or(1, |layout| layout.split(',').count());
        let variants = variant.split(',').count();
        if variants > layouts {
            errors.add(
                at,
                format!(
                    "`variant` names {variants} variants but there are {layouts} layouts; give at most one variant for each layout"
                ),
            );
        }
    }
    (errors.count == before).then_some(keyboard)
}

fn numbered(node: &Node) -> String {
    match node.entries.first().map(|entry| &entry.value) {
        Some(Value::Number(number)) if node.name == tablet::BUTTON => {
            format!("{} {number}", node.name)
        }
        _ => node.name.clone(),
    }
}

fn block<'a>(
    node: &'a Node,
    expects: &str,
    errors: &mut Errors<'_>,
    mut take: impl FnMut(&'a Node, &mut Errors<'_>) -> bool,
) -> bool {
    let before = errors.count;
    let Some(children) = &node.children else {
        errors.add(node.at, expects);
        return false;
    };
    if !node.entries.is_empty() {
        errors.add(node.at, expects);
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for child in children {
        let name = numbered(child);
        if let Some(first) = seen.get(&name) {
            errors.again(child.at, *first, |earlier| {
                format!("`{name}` is set twice in this block; the first time is on line {earlier}")
            });
            continue;
        }
        if take(child, errors) {
            seen.insert(name, child.at);
        } else {
            errors.add(
                child.at,
                format!("a `{}` block has no setting `{}`", node.name, child.name),
            );
        }
    }
    errors.count == before
}

fn yes_no(node: &Node, errors: &mut Errors<'_>) -> Option<bool> {
    one_word(node, &FLIPS, errors)
}

fn speed(node: &Node, errors: &mut Errors<'_>) -> Option<i32> {
    let expects = "`speed` takes one whole number from -100, the slowest, to 100, the fastest";
    leaf(node, expects, errors, |value| signed(value, &SPEEDS))
}

fn touchpad(node: &Node, errors: &mut Errors<'_>) -> Option<Touchpad> {
    let mut touchpad = Touchpad::default();
    block(node, TOUCHPAD_BLOCK, errors, |child, errors| {
        match child.name.as_str() {
            "tap" => touchpad.tap = yes_no(child, errors),
            "natural-scroll" => touchpad.natural_scroll = yes_no(child, errors),
            "off-while-typing" => touchpad.off_while_typing = yes_no(child, errors),
            "speed" => touchpad.speed = speed(child, errors),
            "scroll" => touchpad.scroll = one_word(child, &SCROLLS, errors),
            _ => return false,
        }
        true
    })
    .then_some(touchpad)
}

fn mouse(node: &Node, errors: &mut Errors<'_>) -> Option<Mouse> {
    let mut mouse = Mouse::default();
    block(node, MOUSE_BLOCK, errors, |child, errors| {
        match child.name.as_str() {
            "speed" => mouse.speed = speed(child, errors),
            "acceleration" => mouse.acceleration = yes_no(child, errors),
            "left-handed" => mouse.left_handed = yes_no(child, errors),
            "natural-scroll" => mouse.natural_scroll = yes_no(child, errors),
            _ => return false,
        }
        true
    })
    .then_some(mouse)
}

fn version_first<'a>(nodes: &'a [Node], errors: &mut Errors<'_>) -> std::slice::Iter<'a, Node> {
    let mut nodes = nodes.iter();
    let first = "the first setting in the file must be `version 1`";
    match nodes.next() {
        Some(node) if node.name == "version" => {
            let any = 0..=u64::MAX;
            let expects = "`version` takes one whole number, as in `version 1`";
            match whole(node, &any, expects, errors) {
                Some(VERSION) | None => {}
                Some(other) => errors.add(
                    node.at,
                    format!(
                        "Bach does not know settings version {other}; it reads version {VERSION}"
                    ),
                ),
            }
        }
        Some(node) => errors.add(node.at, first),
        None => errors.add(0, first),
    }
    nodes
}

fn settings(nodes: &[Node], errors: &mut Errors<'_>) -> Settings {
    let mut settings = Settings::default();
    let nodes = version_first(nodes, errors);
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut outputs = Outputs::new(MAX_OUTPUTS, "the file");
    let mut profiles = profile::Profiles::default();
    let mut names = Names {
        found: Vec::new(),
        lines: 0,
    };
    for node in nodes {
        if node.name == "output" {
            outputs.add(node, errors);
            continue;
        }
        if node.name == "profile" {
            profiles.add(node, errors);
            continue;
        }
        if node.name == "name" {
            names.add(node, errors);
            continue;
        }
        if let Some(first) = seen.get(node.name.as_str()) {
            errors.again(node.at, *first, |earlier| {
                format!(
                    "`{}` is set twice; the first time is on line {earlier}",
                    node.name
                )
            });
            continue;
        }
        match node.name.as_str() {
            "version" => {
                errors.add(node.at, "`version` is the first setting and is given once");
                continue;
            }
            "grace-period-ms" => {
                let expects = format!(
                    "`grace-period-ms` takes one whole number from {} to {}",
                    GRACE_PERIOD_MS_RANGE.start(),
                    GRACE_PERIOD_MS_RANGE.end()
                );
                if let Some(grace) = whole(node, &GRACE_PERIOD_MS_RANGE, &expects, errors) {
                    settings.grace_period_ms = Some(grace);
                }
            }
            "screens-off-after-minutes" => {
                settings.screens_off_after_minutes = screens_off_after(node, errors);
            }
            "screens-off-on-battery-after-minutes" => {
                settings.screens_off_on_battery_after_minutes = screens_off_after(node, errors);
            }
            "drawing-card" => {
                settings.drawing_card = leaf(node, DRAWING_CARD_TAKES, errors, drawing_card);
            }
            "x11-apps" => settings.x11_apps = one_word(node, &X11_APPS, errors),
            "lid-closed-panel" => {
                settings.lid_closed_panel = one_word(node, &LID_CLOSED_PANELS, errors);
            }
            "lid-closed-on-battery" => {
                settings.lid_closed_on_battery = one_word(node, &LIDS_CLOSED, errors);
            }
            "lid-closed-on-charger" => {
                settings.lid_closed_on_charger = one_word(node, &LIDS_CLOSED, errors);
            }
            "lid-closed-with-monitors" => {
                settings.lid_closed_with_monitors = one_word(node, &LIDS_CLOSED, errors);
            }
            "power-button" => settings.power_button = one_word(node, &POWER_BUTTONS, errors),
            "under-load" => settings.under_load = one_word(node, &UNDER_LOADS, errors),
            "main-screen" => {
                settings.main_screen = main_screen(node, errors)
                    .into_iter()
                    .map(|(name, _)| name.to_string())
                    .collect();
            }
            "keyboard" => settings.keyboard = keyboard(node, errors),
            "window-manager" => settings.window_manager = manager(node, errors),
            "emergency-terminal" => settings.emergency_terminal = command(node, errors),
            "touchpad" => settings.touchpad = touchpad(node, errors),
            "mouse" => settings.mouse = mouse(node, errors),
            "tablet" => settings.tablet = tablet::tablet(node, errors),
            "lock" => settings.lock = lock::locking(node, errors),
            _ => {
                errors.add(node.at, format!("Bach has no setting `{}`", node.name));
                continue;
            }
        }
        seen.insert(node.name.as_str(), node.at);
    }
    names.check(errors);
    outputs.chains(errors);
    outputs.overlaps(&names, errors);
    settings.profiles = profiles.checked(&names, errors);
    settings.names = names
        .found
        .iter()
        .map(|(name, monitors, _)| Name {
            name: (*name).to_string(),
            monitors: monitors.iter().map(|named| (*named).to_string()).collect(),
        })
        .collect();
    settings.outputs = outputs.found;
    settings
}

fn examine(bytes: &[u8]) -> (Result<Settings, Vec<Error>>, usize) {
    examine_as(bytes, settings)
}

fn examine_as<T>(
    bytes: &[u8],
    read: impl FnOnce(&[Node], &mut Errors<'_>) -> T,
) -> (Result<T, Vec<Error>>, usize) {
    let (settings, errors, looked) = examine_partly(bytes, read);
    match settings {
        Some(settings) if errors.is_empty() => (Ok(settings), looked),
        _ => (Err(errors), looked),
    }
}

fn examine_partly<T>(
    bytes: &[u8],
    read: impl FnOnce(&[Node], &mut Errors<'_>) -> T,
) -> (Option<T>, Vec<Error>, usize) {
    let mut errors = Errors {
        bytes,
        found: Vec::new(),
        count: 0,
        looked: 0,
    };
    if bytes.len() > MAX_BYTES {
        errors.add(0, format!("the file is larger than {MAX_BYTES} bytes"));
        return (None, errors.found, errors.looked);
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            errors.add(error.valid_up_to(), "the file is not UTF-8 text");
            return (None, errors.found, errors.looked);
        }
    };
    let nodes = match syntax::parse(text) {
        Ok(nodes) => nodes,
        Err(Fault { at, message }) => {
            errors.add(at, message);
            return (None, errors.found, errors.looked);
        }
    };
    let settings = read(&nodes, &mut errors);
    (Some(settings), errors.found, errors.looked)
}

pub fn read(bytes: &[u8]) -> Result<Settings, Vec<Error>> {
    examine(bytes).0
}

pub fn value_in(text: &str, name: &str) -> Option<String> {
    let nodes = syntax::parse(text).ok()?;
    let node = nodes.iter().find(|node| node.name == name)?;
    match &node.entries.first()?.value {
        Value::Word(value) | Value::Text(value) | Value::Number(value) => Some(value.clone()),
    }
}

pub fn with_value(text: &str, name: &str, value: &str) -> String {
    let nodes = syntax::parse(text).unwrap_or_default();
    let node = nodes.iter().find(|node| node.name == name);
    let mut text = text.to_owned();
    if let Some(Entry { at, .. }) = node.and_then(|node| node.entries.first()) {
        text.replace_range(*at..syntax::after_the_value(&text, *at), value);
        return text;
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{name} {value}\n"));
    text
}

pub fn error_at(bytes: &[u8], at: usize, message: impl Into<String>) -> Error {
    let (line, column) = place(bytes, at);
    Error {
        line,
        column,
        message: message.into(),
    }
}

pub fn line_of(bytes: &[u8], at: usize) -> usize {
    place(bytes, at).0
}

pub fn mode_written(text: &str) -> Option<Mode> {
    mode(&Value::Text(text.to_string()))
}

pub fn scale_written(text: &str) -> Option<u32> {
    scale(&Value::Number(text.to_string()))
}

pub fn turned_written(text: &str) -> Option<Turned> {
    turned(&Value::Word(text.to_string()))
}

pub fn coordinate_written(text: &str) -> Option<i32> {
    coordinate(&Value::Number(text.to_string()))
}

pub fn switch_written(text: &str) -> Option<Switch> {
    switch(&Value::Word(text.to_string()))
}

pub fn flipped_written(text: &str) -> Option<bool> {
    word(&FLIPS)(&Value::Word(text.to_string()))
}

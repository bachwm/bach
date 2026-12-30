use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

use crate::syntax::{Node, Value, in_quotes};
use crate::wm::{self, ALT, CTRL, Chord, SHIFT, SUPER};
use crate::{Command, Errors, FLIPS, command, leaf, whole, word};

pub const RESTARTS_RANGE: RangeInclusive<u64> = 0..=100;
pub const LOCK_AFTER_MINUTES_RANGE: RangeInclusive<u64> = 0..=1_440;
pub const OWN_LOCK: &str = "bach-lock";
pub const LOCK_KEY: Chord = Chord {
    keysym: 0x6c,
    modifiers: CTRL | ALT | SHIFT,
    with_mod: false,
};
pub const SAFE_MODE_KEYS: [(u32, u32); 3] =
    [(TAB, SUPER), (Q, SUPER | SHIFT), (RIGHT, SUPER | SHIFT)];
pub(crate) const CONTRACTS: [(&str, LockContract); 2] = [
    ("plain", LockContract::Plain),
    ("guarded 1", LockContract::Guarded),
];
pub(crate) const HOLDERS: [(&str, HeldOffBy); 2] = [
    ("any-app", HeldOffBy::AnyApp),
    ("nothing", HeldOffBy::Nothing),
];
const LATER: [&str; 2] = ["fingerprint", "password-after-hours"];
const TAB: u32 = 0xff09;
const RIGHT: u32 = 0xff53;
const Q: u32 = 0x71;
const PAUSE: u32 = 0xff13;
const PRINT: u32 = 0xff61;
const FUNCTIONS: RangeInclusive<u32> = 0xffbe..=0xffd5;
const XF86: RangeInclusive<u32> = 0x1008_0000..=0x1008_ffff;

pub(crate) const NEVER: &str = "none";
pub(crate) const BLOCK: &str = "`lock` takes a block and no value, or the word `none` without quotes: `lock { }` locks with Bach's own lock, `lock { program \"hyprlock\"; contract \"plain\"; }` with another program, and with `lock none` Bach locks nothing by itself";
pub(crate) const CONTRACT: &str = "a `lock` block says how Bach works with the program: `contract \"plain\"` when the program checks the password itself, as hyprlock and swaylock do, or `contract \"guarded 1\"` when it is made for Bach and Bach's guard checks the password";
pub(crate) const OWN_IS_GUARDED: &str = "`contract \"plain\"` is for another lock program, which a line such as `program \"hyprlock\"` names; Bach's own lock speaks `guarded 1` and needs no `contract` line";
pub(crate) const FALLBACK: &str = "`fallback` takes one of the words `yes` and `no`, without quotes: whether Bach's own lock stands in for a program with `contract \"plain\"` that is missing or keeps failing";
pub(crate) const FALLBACK_OF_GUARDED: &str = "`fallback` is only for a program with `contract \"plain\"`: for one that speaks `guarded 1` Bach's own lock always stands in";
pub(crate) const HELD_OFF_BY: &str = "`held-off-by` takes one of the words `any-app` and `nothing`, without quotes: `any-app` lets an app that asks to keep the screens on, such as a browser that plays a video, hold off the lock by time, and with `nothing` that lock comes whatever runs";
pub(crate) const NOTHING_COMES: &str = "`held-off-by nothing` is for a lock that comes by time, and with `after-minutes 0` none does: give `after-minutes` at least 1, or leave `held-off-by` out";
pub(crate) const CONSOLE_KEYS: &str = "`console-keys` takes one of the words `yes` and `no`, without quotes: whether Ctrl+Alt+F1 to F12 lead to the text consoles while the session is locked";
pub(crate) const SHOW_ON_LOGIN: &str = "`show-on-login` takes one of the words `yes` and `no`, without quotes: whether the login screen shows the wallpaper of your lock, blurred, where everybody at this computer can see it";
pub(crate) const NOBODY_GIVES_IT: &str = "`show-on-login yes` needs a lock that gives Bach its picture, and a program with `contract \"plain\"` gives none: leave the line out, or let Bach's own lock stand in with `fallback yes`";
pub(crate) const KEY: &str = "`key` takes one key in quotes, written as modifiers and one key name joined with `+`, as in `key \"Ctrl+Alt+Shift+l\"`: the modifiers are `Super`, `Shift`, `Ctrl` and `Alt`, each at most once, and the key is a lower-case letter, a digit, F1 to F24 or an XKB name such as `Pause` or `XF86ScreenSaver`";
pub(crate) const KEY_ALONE: &str = "a lock key needs `Ctrl`, `Alt` or `Super` with it, or the session would lock while you type; only F1 to F24, `Pause`, `Print` and the names that begin with `XF86` can stand without";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockContract {
    Plain,
    Guarded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldOffBy {
    AnyApp,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lock {
    pub program: Option<Command>,
    pub contract: LockContract,
    pub fallback: bool,
    pub key: Chord,
    pub after_minutes: Option<u64>,
    pub held_off_by: Option<HeldOffBy>,
    pub restarts: Option<u64>,
    pub console_keys: Option<bool>,
    pub show_on_login: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Locking {
    #[default]
    Unsaid,
    Never,
    With(Lock),
}

impl Locking {
    pub fn block(&self) -> Option<&Lock> {
        match self {
            Locking::With(lock) => Some(lock),
            Locking::Unsaid | Locking::Never => None,
        }
    }
}

impl Default for Lock {
    fn default() -> Lock {
        Lock {
            program: None,
            contract: LockContract::Guarded,
            fallback: false,
            key: LOCK_KEY,
            after_minutes: None,
            held_off_by: None,
            restarts: None,
            console_keys: None,
            show_on_login: false,
        }
    }
}

impl Lock {
    pub fn apps_hold_it_off(&self) -> bool {
        self.held_off_by != Some(HeldOffBy::Nothing)
    }

    pub fn leaves_the_console_keys(&self) -> bool {
        self.console_keys != Some(false)
    }
}

impl fmt::Display for Lock {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Lock {
            program,
            contract,
            fallback,
            key,
            after_minutes,
            held_off_by,
            restarts,
            console_keys,
            show_on_login,
        } = self;
        let mut lines = Vec::new();
        if let Some(command) = program {
            let words = std::iter::once(&command.program).chain(&command.args);
            let words: Vec<String> = words.map(|word| in_quotes(word)).collect();
            lines.push(format!("program {}", words.join(" ")));
            let known = CONTRACTS.iter().find(|(_, known)| known == contract);
            lines.extend(known.map(|(written, _)| format!("contract \"{written}\"")));
        }
        if *fallback {
            lines.push("fallback yes".to_string());
        }
        if *key != LOCK_KEY {
            lines.push(format!("key \"{key}\""));
        }
        if let Some(minutes) = after_minutes {
            lines.push(format!("after-minutes {minutes}"));
        }
        let known = |by: &HeldOffBy| HOLDERS.iter().find(|(_, known)| known == by);
        let by = held_off_by.as_ref().and_then(known);
        lines.extend(by.map(|(written, _)| format!("held-off-by {written}")));
        if let Some(restarts) = restarts {
            lines.push(format!("restarts {restarts}"));
        }
        if let Some(keep) = console_keys {
            let known = FLIPS.iter().find(|(_, known)| known == keep);
            lines.extend(known.map(|(written, _)| format!("console-keys {written}")));
        }
        if *show_on_login {
            lines.push("show-on-login yes".to_string());
        }
        match lines.is_empty() {
            true => out.write_str("lock { }"),
            false => write!(out, "lock {{ {} }}", lines.join("; ")),
        }
    }
}

pub(crate) fn locking(node: &Node, errors: &mut Errors<'_>) -> Locking {
    if let ([entry], None) = (node.entries.as_slice(), &node.children)
        && entry.key.is_none()
        && entry.value == Value::Word(NEVER.to_string())
    {
        return Locking::Never;
    }
    lock(node, errors).map_or(Locking::Unsaid, Locking::With)
}

fn lock(node: &Node, errors: &mut Errors<'_>) -> Option<Lock> {
    let before = errors.count;
    let Some(children) = &node.children else {
        errors.add(node.at, BLOCK);
        return None;
    };
    if !node.entries.is_empty() {
        errors.add(node.at, BLOCK);
    }
    let mut named = None;
    let mut contract = None;
    let mut fallback = None;
    let mut key = LOCK_KEY;
    let mut after_minutes = None;
    let mut held_off_by = None;
    let mut restarts = None;
    let mut console_keys = None;
    let mut show_on_login = None;
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for child in children {
        let name = child.name.as_str();
        if let Some(first) = seen.get(name) {
            errors.again(child.at, *first, |earlier| {
                format!("`{name}` is set twice in this block; the first time is on line {earlier}")
            });
            continue;
        }
        match name {
            "program" => named = Some(command(child, errors)),
            "contract" => {
                contract = leaf(child, CONTRACT, errors, |value| {
                    let Value::Text(text) = value else {
                        return None;
                    };
                    let mut known = CONTRACTS.iter();
                    let found = known.find(|(written, _)| written == text);
                    found.map(|(_, contract)| *contract)
                });
            }
            "fallback" => fallback = leaf(child, FALLBACK, errors, word(&FLIPS)),
            "key" => key = lock_key(child, errors).unwrap_or(LOCK_KEY),
            "after-minutes" => {
                let expects = format!(
                    "`after-minutes` takes one whole number from {} to {}: after how many minutes without use the session locks, where 0 means never",
                    LOCK_AFTER_MINUTES_RANGE.start(),
                    LOCK_AFTER_MINUTES_RANGE.end()
                );
                after_minutes = whole(child, &LOCK_AFTER_MINUTES_RANGE, &expects, errors);
            }
            "held-off-by" => held_off_by = leaf(child, HELD_OFF_BY, errors, holders),
            "restarts" => {
                let expects = format!(
                    "`restarts` takes one whole number from {} to {}: how often the lock program may be started again until the session opens",
                    RESTARTS_RANGE.start(),
                    RESTARTS_RANGE.end()
                );
                restarts = whole(child, &RESTARTS_RANGE, &expects, errors);
            }
            "console-keys" => console_keys = leaf(child, CONSOLE_KEYS, errors, word(&FLIPS)),
            "show-on-login" => show_on_login = leaf(child, SHOW_ON_LOGIN, errors, word(&FLIPS)),
            _ if LATER.contains(&name) => {
                errors.add(
                    child.at,
                    format!("`{name}` in a `lock` block does nothing yet in this version of Bach; leave it out"),
                );
                continue;
            }
            _ => {
                errors.add(child.at, format!("a `lock` block has no setting `{name}`"));
                continue;
            }
        }
        seen.insert(name, child.at);
    }
    let own = named.as_ref().is_none_or(is_own);
    match seen.get("contract") {
        None if !own => errors.add(node.at, CONTRACT),
        Some(at) if own && contract == Some(LockContract::Plain) => {
            errors.add(*at, OWN_IS_GUARDED);
        }
        _ => {}
    }
    let contract = contract.or(own.then_some(LockContract::Guarded));
    if let Some(at) = seen.get("fallback")
        && contract == Some(LockContract::Guarded)
    {
        errors.add(*at, FALLBACK_OF_GUARDED);
    }
    if let Some(at) = seen.get("held-off-by")
        && held_off_by == Some(HeldOffBy::Nothing)
        && after_minutes == Some(0)
    {
        errors.add(*at, NOTHING_COMES);
    }
    if let Some(at) = seen.get("show-on-login")
        && show_on_login == Some(true)
        && contract == Some(LockContract::Plain)
        && fallback != Some(true)
    {
        errors.add(*at, NOBODY_GIVES_IT);
    }
    let contract = contract.filter(|_| errors.count == before)?;
    Some(Lock {
        program: named.flatten().filter(|_| !own),
        contract,
        fallback: fallback.unwrap_or(false),
        key,
        after_minutes,
        held_off_by,
        restarts,
        console_keys,
        show_on_login: show_on_login.unwrap_or(false),
    })
}

fn holders(value: &Value) -> Option<HeldOffBy> {
    let Value::Word(word) = value else {
        return None;
    };
    let found = HOLDERS.iter().find(|(written, _)| written == word);
    found.map(|(_, by)| *by)
}

fn is_own(named: &Option<Command>) -> bool {
    named
        .as_ref()
        .is_some_and(|command| command.program == OWN_LOCK && command.args.is_empty())
}

fn lock_key(node: &Node, errors: &mut Errors<'_>) -> Option<Chord> {
    let chord = leaf(node, KEY, errors, |value| match value {
        Value::Text(text) => wm::chord(text).filter(|chord| !chord.with_mod),
        _ => None,
    })?;
    if chord.modifiers & (CTRL | ALT | SUPER) == 0 && !stands_alone(chord.keysym) {
        errors.add(node.at, KEY_ALONE);
        return None;
    }
    let taken = wm::bach_s_own(chord.keysym, chord.modifiers).or_else(|| safe_mode_s(chord));
    if let Some(why) = taken {
        errors.add(node.at, format!("Bach uses this key already: {why}"));
        return None;
    }
    Some(chord)
}

fn stands_alone(keysym: u32) -> bool {
    keysym == PAUSE || keysym == PRINT || FUNCTIONS.contains(&keysym) || XF86.contains(&keysym)
}

fn safe_mode_s(chord: Chord) -> Option<&'static str> {
    SAFE_MODE_KEYS
        .contains(&(chord.keysym, chord.modifiers))
        .then_some("Super+Tab, Super+Shift+q and Super+Shift+Right, which move, close and send windows while no window manager runs")
}

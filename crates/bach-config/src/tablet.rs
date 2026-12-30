use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::syntax::{Node, Value};
use crate::{Errors, block, wm, yes_no};

pub const TABLET_BUTTONS: RangeInclusive<u32> = 1..=32;
pub(crate) const BUTTON: &str = "button";
pub(crate) const BLOCK: &str =
    "`tablet` takes a block and no value, as in `tablet { button 1 \"Ctrl+z\" }`";
pub(crate) const BUTTON_TAKES: &str = "`button` takes the number of a button, 1 to 32, and in quotes the keys it presses, as in `button 1 \"Ctrl+z\"` or `button 2 \"Shift\"`: the modifiers `Super`, `Shift`, `Ctrl` and `Alt`, each at most once, and one key, joined with `+`, or only modifiers; the key is a lower-case letter, a digit, F1 to F24 or an XKB name such as `space` or `bracketleft`";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tablet {
    pub left_handed: Option<bool>,
    pub buttons: BTreeMap<u32, Keys>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub modifiers: u32,
    pub keysym: Option<u32>,
}

impl Keys {
    fn written(text: &str) -> Option<Keys> {
        let chord = |text: &str| wm::chord(text).filter(|chord| !chord.with_mod);
        if let Some(chord) = chord(text) {
            return Some(Keys {
                modifiers: chord.modifiers,
                keysym: Some(chord.keysym),
            });
        }
        chord(&format!("{text}+space")).map(|alone| Keys {
            modifiers: alone.modifiers,
            keysym: None,
        })
    }
}

pub(crate) fn tablet(node: &Node, errors: &mut Errors<'_>) -> Option<Tablet> {
    let mut tablet = Tablet::default();
    block(node, BLOCK, errors, |child, errors| {
        match child.name.as_str() {
            "left-handed" => tablet.left_handed = yes_no(child, errors),
            BUTTON => tablet.buttons.extend(button(child, errors)),
            _ => return false,
        }
        true
    })
    .then_some(tablet)
}

fn button(node: &Node, errors: &mut Errors<'_>) -> Option<(u32, Keys)> {
    let value = |at: usize| {
        let entry = node.entries.get(at).filter(|entry| entry.key.is_none());
        entry.map(|entry| &entry.value)
    };
    let number = match value(0) {
        Some(Value::Number(text)) => text.parse().ok().filter(|n| TABLET_BUTTONS.contains(n)),
        _ => None,
    };
    let keys = match value(1) {
        Some(Value::Text(text)) => Keys::written(text),
        _ => None,
    };
    let wrong = [number.is_none(), keys.is_none(), node.entries.len() > 2];
    if let Some(wrong) = wrong.iter().position(|wrong| *wrong) {
        let entry = node.entries.get(wrong);
        errors.add(entry.map_or(node.at, |entry| entry.at), BUTTON_TAKES);
        return None;
    }
    if node.children.is_some() {
        errors.add(node.at, format!("`{BUTTON}` takes no block"));
        return None;
    }
    number.zip(keys)
}

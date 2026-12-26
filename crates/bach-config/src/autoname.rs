use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::syntax::{Node, Value};
use crate::{Error, Errors, FLIPS, MAX_ERRORS, examine_as, leaf, version_first};

pub const MAX_ICONS: usize = 512;
pub const MAX_TEXT_BYTES: usize = 64;
pub const MAX_PATTERN_BYTES: usize = 256;
pub const MOST_ICONS_RANGE: RangeInclusive<u64> = 1..=32;

const NUMBER: &str = "{number}";
const ICONS: &str = "{icons}";
const ICON: &str = "{icon}";
const APP_ID: &str = "{app-id}";

const ICON_TAKES: &str = "`icon` takes the text to show, in quotes, 1 to 64 bytes, and `app-id=`, `title=` or both, each a pattern in quotes in which `*` stands for any text and `?` for one letter, as in `icon \"web\" app-id=\"firefox*\"`; the text may hold `{app-id}`";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub text: String,
    pub app_id: Option<String>,
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Autoname {
    pub workspace: String,
    pub empty: String,
    pub window: String,
    pub focused: String,
    pub fullscreen: String,
    pub separator: String,
    pub more: String,
    pub most_icons: usize,
    pub same_once: bool,
    pub other: String,
    pub icons: Vec<Icon>,
}

impl Default for Autoname {
    fn default() -> Autoname {
        Autoname {
            workspace: format!("{NUMBER} {ICONS}"),
            empty: NUMBER.to_string(),
            window: ICON.to_string(),
            focused: ICON.to_string(),
            fullscreen: format!("[{ICON}]"),
            separator: " ".to_string(),
            more: "…".to_string(),
            most_icons: 6,
            same_once: true,
            other: APP_ID.to_string(),
            icons: Vec::new(),
        }
    }
}

pub fn read(bytes: &[u8]) -> Result<Autoname, Vec<Error>> {
    examine_as(bytes, settings).0
}

fn text(value: &Value, least: usize) -> Option<&String> {
    match value {
        Value::Text(text)
            if (least..=MAX_TEXT_BYTES).contains(&text.len())
                && !text.contains(char::is_control) =>
        {
            Some(text)
        }
        _ => None,
    }
}

fn only_holds(text: &str, known: &[&str]) -> bool {
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        let Some((word, later)) = after.split_once('}') else {
            return true;
        };
        if !known.contains(&format!("{{{word}}}").as_str()) {
            return false;
        }
        rest = later;
    }
    true
}

fn template(node: &Node, known: &[&str], least: usize, slot: &mut String, errors: &mut Errors<'_>) {
    let holds = match known {
        [] => "no `{...}`".to_string(),
        known => {
            let known: Vec<String> = known.iter().map(|word| format!("`{word}`")).collect();
            format!("no `{{...}}` but {}", known.join(" and "))
        }
    };
    let expects = format!(
        "`{}` takes one text in quotes, {least} to {MAX_TEXT_BYTES} bytes, with {holds}",
        node.name
    );
    let read = leaf(node, &expects, errors, |value| {
        text(value, least).filter(|text| only_holds(text, known))
    });
    if let Some(read) = read {
        slot.clone_from(read);
    }
}

fn icon(node: &Node, errors: &mut Errors<'_>) -> Option<Icon> {
    let mut shown = None;
    let (mut app_id, mut title) = (None, None);
    for entry in &node.entries {
        let pattern = || match &entry.value {
            Value::Text(text) if text.len() <= MAX_PATTERN_BYTES => Some(text.clone()),
            _ => None,
        };
        let (slot, value) = match entry.key.as_deref() {
            None => {
                let text = text(&entry.value, 1).filter(|text| only_holds(text, &[APP_ID]));
                (&mut shown, text.cloned())
            }
            Some("app-id") => (&mut app_id, pattern()),
            Some("title") => (&mut title, pattern()),
            Some(_) => {
                errors.add(entry.at, ICON_TAKES);
                return None;
            }
        };
        if value.is_none() || slot.is_some() {
            errors.add(entry.at, ICON_TAKES);
            return None;
        }
        *slot = value;
    }
    let named = app_id.is_some() || title.is_some();
    match shown.filter(|_| named && node.children.is_none()) {
        Some(text) => Some(Icon {
            text,
            app_id,
            title,
        }),
        None => {
            errors.add(node.at, ICON_TAKES);
            None
        }
    }
}

fn settings(nodes: &[Node], errors: &mut Errors<'_>) -> Autoname {
    let mut settings = Autoname::default();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for node in version_first(nodes, errors) {
        let name = node.name.as_str();
        if name == "icon" {
            if settings.icons.len() >= MAX_ICONS {
                errors.add(node.at, format!("the file has more than {MAX_ICONS} icons"));
                break;
            }
            settings.icons.extend(icon(node, errors));
            continue;
        }
        if let Some(first) = seen.get(name) {
            errors.again(node.at, *first, |earlier| {
                format!("`{name}` is given twice; the first time is on line {earlier}")
            });
            continue;
        }
        seen.insert(name, node.at);
        match name {
            "workspace" => {
                template(node, &[NUMBER, ICONS], 1, &mut settings.workspace, errors);
            }
            "empty" => template(node, &[NUMBER], 1, &mut settings.empty, errors),
            "window" => template(node, &[ICON], 1, &mut settings.window, errors),
            "focused-window" => template(node, &[ICON], 1, &mut settings.focused, errors),
            "fullscreen-window" => template(node, &[ICON], 1, &mut settings.fullscreen, errors),
            "separator" => template(node, &[], 0, &mut settings.separator, errors),
            "more" => template(node, &[], 0, &mut settings.more, errors),
            "other-icon" => template(node, &[APP_ID], 0, &mut settings.other, errors),
            "most-icons" => {
                let takes = "`most-icons` takes one whole number from 1 to 32";
                let most = leaf(node, takes, errors, |value| match value {
                    Value::Number(digits) => digits
                        .parse()
                        .ok()
                        .filter(|most| MOST_ICONS_RANGE.contains(most)),
                    _ => None,
                });
                if let Some(most) = most.and_then(|most| usize::try_from(most).ok()) {
                    settings.most_icons = most;
                }
            }
            "same-once" => {
                let takes = "`same-once` takes one of the words `yes` and `no`, without quotes";
                let once = leaf(node, takes, errors, |value| match value {
                    Value::Word(word) => FLIPS.iter().find(|(name, _)| name == word),
                    _ => None,
                });
                if let Some((_, once)) = once {
                    settings.same_once = *once;
                }
            }
            _ => errors.add(
                node.at,
                format!(
                    "bach-wm-autoname has no setting `{name}`; the settings are `workspace`, `empty`, `window`, `focused-window`, `fullscreen-window`, `separator`, `most-icons`, `more`, `same-once`, `icon` and `other-icon`"
                ),
            ),
        }
        if errors.count >= MAX_ERRORS {
            break;
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(text: &str) -> String {
        let errors = read(format!("version 1\n{text}\n").as_bytes()).unwrap_err();
        errors[0].to_string()
    }

    #[test]
    fn a_file_with_nothing_but_its_version_keeps_what_is_built_in() {
        assert_eq!(read(b"version 1\n"), Ok(Autoname::default()));
        assert!(read(b"").is_err());
    }

    #[test]
    fn every_setting_is_read() {
        let file = "version 1\nworkspace \"{number}: {icons}\"\nempty \"-{number}-\"\nwindow \" {icon}\"\nfocused-window \"<{icon}>\"\nfullscreen-window \"{icon}!\"\nseparator \"\"\nmost-icons 3\nmore \"+\"\nsame-once no\nother-icon \"?\"\nicon \"web\" app-id=\"firefox*\"\nicon \"{app-id}\" title=\"*mail*\" app-id=\"x\"\n";
        let wanted = Autoname {
            workspace: "{number}: {icons}".to_string(),
            empty: "-{number}-".to_string(),
            window: " {icon}".to_string(),
            focused: "<{icon}>".to_string(),
            fullscreen: "{icon}!".to_string(),
            separator: String::new(),
            more: "+".to_string(),
            most_icons: 3,
            same_once: false,
            other: "?".to_string(),
            icons: vec![
                Icon {
                    text: "web".to_string(),
                    app_id: Some("firefox*".to_string()),
                    title: None,
                },
                Icon {
                    text: "{app-id}".to_string(),
                    app_id: Some("x".to_string()),
                    title: Some("*mail*".to_string()),
                },
            ],
        };
        assert_eq!(read(file.as_bytes()), Ok(wanted));
    }

    #[test]
    fn what_cannot_be_used_is_said_with_its_line() {
        for (text, why) in [
            (
                "workspace \"{icon}\"",
                "2:`workspace` takes one text in quotes, 1 to 64 bytes, with no `{...}` but `{number}` and `{icons}`",
            ),
            (
                "separator \"{number}\"",
                "2:`separator` takes one text in quotes, 0 to 64 bytes, with no `{...}`",
            ),
            ("window \"\"", "2:`window` takes one text"),
            ("window \"a\\nb\"", "2:`window` takes one text"),
            (
                "most-icons 0",
                "2:`most-icons` takes one whole number from 1 to 32",
            ),
            ("same-once maybe", "2:`same-once` takes one of the words"),
            ("icon \"web\"", "2:`icon` takes the text"),
            ("icon app-id=\"a\"", "2:`icon` takes the text"),
            ("icon \"a\" \"b\" app-id=\"a\"", "`icon` takes the text"),
            (
                "icon \"a\" app-id=\"a\" color=\"b\"",
                "`icon` takes the text",
            ),
            ("icon \"{title}\" app-id=\"a\"", "`icon` takes the text"),
            (
                "colour \"red\"",
                "2:bach-wm-autoname has no setting `colour`",
            ),
            (
                "empty \"a\"\nempty \"b\"",
                "3:`empty` is given twice; the first time is on line 2",
            ),
        ] {
            let said = first(text);
            let (line, column) = said.split_once(':').unwrap();
            let (_, what) = column.split_once(": ").unwrap();
            assert!(format!("{line}:{what}").contains(why), "{text}: {said}");
        }
        let many = format!(
            "version 1\n{}",
            "icon \"a\" app-id=\"b\"\n".repeat(MAX_ICONS + 1)
        );
        assert!(read(many.as_bytes()).is_err());
    }
}

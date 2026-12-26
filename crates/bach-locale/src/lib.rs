mod dates;
mod numbers;
mod texts;

use std::ffi::OsString;

use icu_locale_core::Locale;

pub use dates::{Dates, Time};
pub use numbers::Numbers;
pub use texts::{Texts, Value, piece};

const DIGITS: &str = "-u-nu-latn";
const SCRIPTS: [(&str, &str); 3] = [
    ("latin", "Latn"),
    ("cyrillic", "Cyrl"),
    ("devanagari", "Deva"),
];

pub fn named(kind: &str, named: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    ["LC_ALL", kind, "LANG"]
        .into_iter()
        .filter_map(named)
        .find(|named| !named.is_empty())
}

fn read(name: &str) -> Option<Locale> {
    let (name, more) = name.split_once('@').unwrap_or((name, ""));
    let (name, _) = name.split_once('.').unwrap_or((name, ""));
    let (language, region) = match name.split_once('_') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (name, ""),
    };
    if language.is_empty() {
        return None;
    }
    let script = SCRIPTS.iter().find(|(known, _)| *known == more);
    let script = script.map_or("", |(_, script)| script);
    let parts = [language, script, region];
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    (parts.join("-") + DIGITS).parse().ok()
}

fn of(kind: &str, given: impl Fn(&str) -> Option<OsString>) -> Option<Locale> {
    read(named(kind, given)?.to_str()?)
}

#[cfg(test)]
mod tests;

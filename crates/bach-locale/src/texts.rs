use std::borrow::Cow;
use std::ffi::OsString;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentValue as Value;

const TO_THE_LEFT: char = '\u{200f}';
const PIECE: char = '\u{2068}';
const PIECE_ENDS: char = '\u{2069}';
const ENGLISH: Language = Language {
    name: "en",
    leftwards: false,
    lock: include_str!("../texts/en/lock.ftl"),
    login: include_str!("../texts/en/login.ftl"),
    settings: include_str!("../texts/en/settings.ftl"),
    power: include_str!("../texts/en/power.ftl"),
    overview: include_str!("../texts/en/overview.ftl"),
    screenshot: include_str!("../texts/en/screenshot.ftl"),
    logout: include_str!("../texts/en/logout.ftl"),
    tablet: include_str!("../texts/en/tablet.ftl"),
};
const LANGUAGES: [Language; 3] = [
    ENGLISH,
    Language {
        name: "ru",
        leftwards: false,
        lock: include_str!("../texts/ru/lock.ftl"),
        login: include_str!("../texts/ru/login.ftl"),
        settings: include_str!("../texts/ru/settings.ftl"),
        power: include_str!("../texts/ru/power.ftl"),
        overview: include_str!("../texts/ru/overview.ftl"),
        screenshot: include_str!("../texts/ru/screenshot.ftl"),
        logout: include_str!("../texts/ru/logout.ftl"),
        tablet: include_str!("../texts/ru/tablet.ftl"),
    },
    Language {
        name: "he",
        leftwards: true,
        lock: include_str!("../texts/he/lock.ftl"),
        login: include_str!("../texts/he/login.ftl"),
        settings: include_str!("../texts/he/settings.ftl"),
        power: include_str!("../texts/he/power.ftl"),
        overview: include_str!("../texts/he/overview.ftl"),
        screenshot: include_str!("../texts/he/screenshot.ftl"),
        logout: include_str!("../texts/he/logout.ftl"),
        tablet: include_str!("../texts/he/tablet.ftl"),
    },
];

struct Language {
    name: &'static str,
    leftwards: bool,
    lock: &'static str,
    login: &'static str,
    settings: &'static str,
    power: &'static str,
    overview: &'static str,
    screenshot: &'static str,
    logout: &'static str,
    tablet: &'static str,
}

type Bundle = FluentBundle<FluentResource>;

pub struct Texts {
    leftwards: bool,
    own: Bundle,
    english: Bundle,
}

impl Texts {
    pub fn of_the_lock(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.lock])
    }

    pub fn of_the_login(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.lock, language.login])
    }

    pub fn of_the_settings(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.settings])
    }

    pub fn of_the_power(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.power])
    }

    pub fn of_the_overview(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.overview])
    }

    pub fn of_the_screenshot(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.screenshot])
    }

    pub fn of_the_logout(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.logout])
    }

    pub fn of_the_tablet(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self::of(given, |language| vec![language.tablet])
    }

    fn of(
        given: impl Fn(&str) -> Option<OsString>,
        texts: impl Fn(&Language) -> Vec<&'static str>,
    ) -> Self {
        let named = crate::of("LC_MESSAGES", given);
        let own = named.and_then(|locale| {
            let language = locale.id.language;
            LANGUAGES
                .iter()
                .find(|known| language.as_str() == known.name)
        });
        let own = own.unwrap_or(&ENGLISH);
        Self {
            leftwards: own.leftwards,
            own: bundle(own, &texts(own)),
            english: bundle(&ENGLISH, &texts(&ENGLISH)),
        }
    }

    pub fn run_leftwards(&self) -> bool {
        self.leftwards
    }

    pub fn list(&self, parts: &[String]) -> String {
        if !self.leftwards {
            let parts: Vec<_> = parts.iter().map(|part| piece(part)).collect();
            return parts.join(", ");
        }
        let parts: Vec<String> = parts
            .iter()
            .map(|part| format!("{PIECE}{part}{PIECE_ENDS}"))
            .collect();
        format!("{TO_THE_LEFT}{}", parts.join(", "))
    }

    pub fn text(&self, name: &str) -> String {
        self.with(name, [])
    }

    pub fn with<const COUNT: usize>(
        &self,
        name: &str,
        values: [(&'static str, Value<'_>); COUNT],
    ) -> String {
        let values: FluentArgs<'_> = values.into_iter().collect();
        let in_pieces = || -> FluentArgs<'_> {
            let values = values.iter().map(|(name, value)| match value {
                Value::String(value) => (name, piece(value).into()),
                other => (name, other.clone()),
            });
            values.collect()
        };
        let own = if self.leftwards {
            written(&self.own, name, &values)
        } else {
            written(&self.own, name, &in_pieces())
        };
        let own = own.map(|text| {
            if self.leftwards {
                format!("{TO_THE_LEFT}{text}")
            } else {
                text
            }
        });
        own.or_else(|| written(&self.english, name, &in_pieces()))
            .unwrap_or_else(|| name.to_owned())
    }
}

pub fn piece(value: &str) -> Cow<'_, str> {
    if value.chars().any(runs_leftwards) {
        format!("{PIECE}{value}{PIECE_ENDS}").into()
    } else {
        value.into()
    }
}

fn runs_leftwards(letter: char) -> bool {
    matches!(
        letter,
        '\u{590}'..='\u{8ff}'
            | '\u{fb1d}'..='\u{fdff}'
            | '\u{fe70}'..='\u{fefc}'
            | '\u{10800}'..='\u{10fff}'
            | '\u{1e800}'..='\u{1efff}'
    )
}

fn bundle(own: &Language, texts: &[&str]) -> Bundle {
    let language: LanguageIdentifier = own.name.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new(vec![language]);
    bundle.set_use_isolating(own.leftwards);
    for texts in texts {
        let texts = FluentResource::try_new((*texts).to_owned());
        bundle.add_resource_overriding(texts.unwrap_or_else(|(whole, _)| whole));
    }
    bundle
}

fn written(bundle: &Bundle, name: &str, values: &FluentArgs<'_>) -> Option<String> {
    let text = bundle.get_message(name)?.value()?;
    let mut mistakes = Vec::new();
    let written = bundle.format_pattern(text, Some(values), &mut mistakes);
    mistakes.is_empty().then(|| written.into_owned())
}

#[cfg(test)]
mod tests;

use std::ffi::OsString;

use bach_locale::{Numbers, Texts};

use crate::dialog::About;
use crate::power::Setting;
use crate::told::{From, Mode, Monitor, Profile, Refused, State, Turn};

pub(crate) const REFUSALS: [&str; 12] = [
    "no-answer",
    "run",
    "busy",
    "trial",
    "monitor",
    "ambiguous",
    "full",
    "name",
    "taken",
    "profile",
    "fits",
    "file",
];

const BUILT_IN: [&str; 3] = ["eDP", "LVDS", "DSI"];
const SERIAL: usize = 4;
const MAKERS: [(&str, &str); 24] = [
    ("ACI", "ASUS"),
    ("ACR", "Acer"),
    ("AOC", "AOC"),
    ("APP", "Apple"),
    ("AUS", "ASUS"),
    ("BNQ", "BenQ"),
    ("DEL", "Dell"),
    ("ENC", "EIZO"),
    ("GBT", "Gigabyte"),
    ("GSM", "LG"),
    ("HPN", "HP"),
    ("HWP", "HP"),
    ("IVM", "iiyama"),
    ("LEN", "Lenovo"),
    ("MEI", "Panasonic"),
    ("MSI", "MSI"),
    ("NEC", "NEC"),
    ("PHL", "Philips"),
    ("SAM", "Samsung"),
    ("SHP", "Sharp"),
    ("SNY", "Sony"),
    ("VSC", "ViewSonic"),
    ("XEC", "EIZO"),
    ("XMI", "Xiaomi"),
];

pub struct Speech {
    pub texts: Texts,
    pub numbers: Numbers,
}

impl Speech {
    pub fn named(given: impl Fn(&str) -> Option<OsString>) -> Self {
        Self {
            texts: Texts::of_the_settings(&given),
            numbers: Numbers::named(&given),
        }
    }

    pub fn text(&self, name: &str) -> String {
        self.texts.text(name)
    }

    pub fn about(&self, text: &str, value: &'static str, is: &str) -> String {
        self.texts.with(text, [(value, is.into())])
    }

    pub fn refused(&self, refused: &Refused) -> String {
        let code = refused.code.as_str();
        if REFUSALS.contains(&code) {
            self.text(&format!("refused-{code}"))
        } else {
            self.about("refused", "why", &refused.text)
        }
    }
}

fn made(name: &str) -> Option<String> {
    let (code, model) = name.split_once('-')?;
    let (_, maker) = MAKERS.iter().find(|(known, _)| *known == code)?;
    let is_serial =
        |end: &str| end.len() == SERIAL && end.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let model = match model.rsplit_once('-') {
        Some((model, end)) if is_serial(end) => model,
        _ => model,
    };
    let model = model.replace('-', " ");
    let repeated = model
        .get(..maker.len())
        .is_some_and(|first| first.eq_ignore_ascii_case(maker));
    if repeated {
        Some(model)
    } else {
        Some(format!("{maker} {model}"))
    }
}

fn is_built_in(monitor: &Monitor) -> bool {
    monitor.port.as_ref().is_some_and(|port| {
        BUILT_IN.iter().any(|kind| {
            port.strip_prefix(kind)
                .is_some_and(|rest| rest.starts_with('-'))
        })
    })
}

fn alone(speech: &Speech, monitor: &Monitor) -> String {
    if let Some(given) = &monitor.given {
        return given.clone();
    }
    if is_built_in(monitor) {
        return speech.text("built-in");
    }
    made(&monitor.name).unwrap_or_else(|| monitor.name.clone())
}

pub fn title(speech: &Speech, state: &State, monitor: &Monitor) -> String {
    let title = alone(speech, monitor);
    let shared = state
        .monitors
        .iter()
        .filter(|other| alone(speech, other) == title)
        .count();
    if shared < 2 {
        return title;
    }
    match &monitor.port {
        Some(port) => format!("{title} ({port})"),
        None => format!("{title} ({})", monitor.name),
    }
}

pub fn details(speech: &Speech, state: &State, monitor: &Monitor) -> String {
    let title = title(speech, state, monitor);
    let port = monitor.port.clone().unwrap_or_default();
    if title == monitor.name || port.is_empty() || monitor.name.ends_with(&port) {
        return if port.is_empty() {
            monitor.name.clone()
        } else {
            port
        };
    }
    format!("{} · {port}", monitor.name)
}

pub fn theme(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

pub fn value(speech: &Speech, setting: &Setting, value: &str) -> String {
    match value.parse::<u32>() {
        Err(_) if value.is_empty() => speech.text("system-decides"),
        Err(_) => speech.text(&format!("does-{value}")),
        Ok(0) => speech.text("never"),
        Ok(count) if setting.name.ends_with("-minutes") => speech
            .texts
            .with("after-minutes", [("count", count.into())]),
        Ok(_) => {
            let to = ["dim-on-battery-to", "charge-limit"].contains(&setting.name);
            let text = if to { "to-percent" } else { "at-percent" };
            speech.about(text, "percent", &format!("{value}%"))
        }
    }
}

pub fn size((width, height): (impl std::fmt::Display, impl std::fmt::Display)) -> String {
    format!("{width} × {height}")
}

pub fn rate(mode: Mode, beside: &[Mode], speech: &Speech) -> String {
    let near = |mhz: u32| (mhz + 500) / 1000;
    let alike = |round: &dyn Fn(u32) -> u32| {
        let alike = |other: &Mode| other.mhz != mode.mhz && round(other.mhz) == round(mode.mhz);
        beside.iter().any(alike)
    };
    let (whole, part) = (mode.mhz / 1000, mode.mhz % 1000);
    let written = if alike(&|mhz| mhz / 10) {
        format!("{whole}.{part:03}")
    } else if alike(&near) {
        format!("{whole}.{:02}", part / 10)
    } else {
        near(mode.mhz).to_string()
    };
    speech.about("rate", "rate", &speech.numbers.written(&written))
}

pub fn turn(turn: Turn) -> &'static str {
    match turn {
        Turn::Upright => "upright",
        Turn::Right => "right",
        Turn::UpsideDown => "upside-down",
        Turn::Left => "left",
    }
}

fn percent(value: &str) -> Option<String> {
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    let part = match part.len() {
        0 => 0,
        1 => part.parse::<u32>().ok()? * 10,
        2 => part.parse().ok()?,
        _ => return None,
    };
    let whole: u32 = whole.parse().ok()?;
    Some(format!("{}%", whole.checked_mul(100)?.checked_add(part)?))
}

fn mode(value: &str, speech: &Speech) -> Option<String> {
    let (wanted, rate) = match value.split_once('@') {
        Some((wanted, rate)) => (wanted, Some(rate)),
        None => (value, None),
    };
    let (width, height) = wanted.split_once('x')?;
    let wanted = size((width, height));
    Some(match rate {
        Some(rate) => {
            let rate = speech.numbers.written(rate);
            let values = [("size", wanted.into()), ("rate", rate.into())];
            speech.texts.with("tried-mode", values)
        }
        None => wanted,
    })
}

fn position(value: &str, speech: &Speech) -> Option<String> {
    let (x, y) = value.split_once(' ')?;
    let (x, y) = (x.strip_prefix("x=")?, y.strip_prefix("y=")?);
    let values = [("x", x.into()), ("y", y.into())];
    Some(speech.texts.with("tried-position", values))
}

fn tried(state: &State, kind: &str, value: &str, speech: &Speech) -> Option<String> {
    let fixed = match (kind, value) {
        ("main", "yes") => "tried-main",
        ("screen", "on") => "tried-on",
        ("screen", "off") => "tried-off",
        ("mirror", "none") => "tried-own",
        ("flipped", "yes") => "tried-flipped",
        ("flipped", "no") => "tried-not-flipped",
        ("turned", _) => {
            let turned = turn(Turn::read(value)?);
            return Some(speech.text(&format!("tried-{turned}")));
        }
        ("scale", _) => return percent(value),
        ("mode", _) => return mode(value, speech),
        ("position", _) => return position(value, speech),
        ("mirror", _) => {
            let copied = state
                .monitors
                .iter()
                .find(|monitor| monitor.name == value || monitor.given.as_deref() == Some(value));
            let copied =
                copied.map_or_else(|| value.to_owned(), |copied| title(speech, state, copied));
            return Some(speech.about("tried-mirror", "copied", &copied));
        }
        _ => return None,
    };
    Some(speech.text(fixed))
}

pub fn on_trial(state: &State, speech: &Speech) -> Vec<String> {
    let lines = state.monitors.iter().filter_map(|monitor| {
        let settings: Vec<String> = monitor
            .settings
            .iter()
            .filter(|setting| setting.from == From::Trial)
            .map(|setting| {
                tried(state, &setting.kind, &setting.value, speech)
                    .unwrap_or_else(|| format!("{} {}", setting.kind, setting.value))
            })
            .collect();
        (!settings.is_empty()).then(|| {
            let screen = title(speech, state, monitor);
            let settings = speech.texts.list(&settings);
            let values = [("screen", screen.into()), ("settings", settings.into())];
            speech.texts.with("tried", values)
        })
    });
    lines.collect()
}

fn named(speech: &Speech, state: &State, name: &str) -> String {
    let mut known = state.monitors.iter();
    let known = known.find(|one| one.name == name || one.given.as_deref() == Some(name));
    known.map_or_else(
        || made(name).unwrap_or_else(|| name.to_owned()),
        |known| title(speech, state, known),
    )
}

pub fn drawing_area(speech: &Speech, state: &State) -> String {
    let tablets = state.tablets.as_ref();
    let Some(area) = tablets.and_then(|tablets| tablets.area.as_ref()) else {
        return speech.text("active-monitor");
    };
    let there = area.monitor.and_then(|id| state.monitor(id));
    match there.filter(|monitor| monitor.on_the_desk().is_some()) {
        None => {
            let name = named(speech, state, &area.name);
            speech.about("active-until", "screen", &name)
        }
        Some(monitor) if area.part => {
            speech.about("part-of", "screen", &title(speech, state, monitor))
        }
        Some(monitor) => title(speech, state, monitor),
    }
}

pub fn centimetres(speech: &Speech, (width, height): (u32, u32)) -> String {
    let written = |side: u32| {
        let millimetres = side.saturating_add(500) / 1000;
        let (whole, part) = (millimetres / 10, millimetres % 10);
        speech.numbers.written(&format!("{whole}.{part}"))
    };
    let sides = [
        ("width", written(width).into()),
        ("height", written(height).into()),
    ];
    speech.texts.with("centimetres", sides)
}

pub fn needs(speech: &Speech, state: &State, profile: &Profile) -> String {
    let named = |name: &String| named(speech, state, name);
    let names: Vec<String> = profile.monitors.iter().map(named).collect();
    let names = speech.texts.list(&names);
    match profile.monitors.len() {
        _ if profile.fits => names,
        1 => speech.about("waits-for-alone", "screens", &names),
        _ => speech.about("waits-for", "screens", &names),
    }
}

fn arranged(speech: &Speech, state: &State) -> Vec<String> {
    let mut lit: Vec<_> = state
        .plugged()
        .filter_map(|(_, one)| Some((one.on_the_desk()?, one)))
        .collect();
    lit.sort_by_key(|(shows, _)| (shows.x, shows.y));
    let lit: Vec<String> = lit
        .iter()
        .map(|(_, one)| title(speech, state, one))
        .collect();
    let dark = state
        .plugged()
        .filter(|(_, one)| one.on_the_desk().is_none())
        .map(|(_, one)| format!("{}.", aside(speech, state, one)));
    let lit =
        (!lit.is_empty()).then(|| speech.about("now-on", "screens", &speech.texts.list(&lit)));
    lit.into_iter().chain(dark).collect()
}

pub fn automatic(speech: &Speech, state: &State) -> String {
    let automatic = speech.text("automatic");
    let lower = bach_kit::look::unsteered(&automatic).to_lowercase();
    let mut all = state.profiles.iter().flat_map(|told| &told.all);
    if all.any(|one| one.name.to_lowercase() == lower) {
        speech.text("automatic-no-profile")
    } else {
        automatic
    }
}

fn used(state: &State) -> Option<&Profile> {
    state.profiles.as_ref()?.used()
}

fn switches(state: &State) -> bool {
    state.trial.is_some_and(|trial| trial.switches)
}

fn only_main(state: &State) -> Option<&Monitor> {
    if switches(state) {
        return None;
    }
    let mut tried = state.monitors.iter().flat_map(|monitor| {
        let tried = monitor.settings.iter();
        let tried = tried.filter(|setting| setting.from == From::Trial);
        tried.map(move |setting| (monitor, setting))
    });
    let (monitor, setting) = tried.next()?;
    let alone = tried.next().is_none() && setting.kind == "main" && setting.value == "yes";
    alone.then_some(monitor)
}

pub fn question(speech: &Speech, state: &State) -> String {
    let in_use = state.profiles.as_ref().and_then(|told| told.in_use.clone());
    if switches(state) {
        let name = in_use.unwrap_or_else(|| automatic(speech, state));
        return speech.about("use-profile", "name", &name);
    }
    if let Some(main) = only_main(state) {
        let title = title(speech, state, main);
        return speech.about("use-as-main", "screen", &title);
    }
    match used(state) {
        Some(Profile {
            name, saved: true, ..
        }) => speech.about("keep-in", "name", name),
        _ => speech.text("keep-these"),
    }
}

pub fn at_stake(state: &State, speech: &Speech) -> Vec<String> {
    let tried = on_trial(state, speech);
    let mut lines = Vec::new();
    if switches(state) {
        lines.extend(arranged(speech, state));
    }
    if tried.is_empty() {
        return lines;
    }
    let used = used(state);
    let saved = used.filter(|used| used.saved);
    if only_main(state).is_some() {
        lines.push(speech.text("main-does"));
        lines.extend(saved.map(|used| speech.about("keep-puts", "name", &used.name)));
    } else {
        let also = saved.filter(|_| switches(state));
        lines.extend(also.map(|used| speech.about("keep-also", "name", &used.name)));
        lines.extend(tried);
    }
    if let Some(used) = used.filter(|used| !used.saved) {
        lines.push(speech.about("in-the-file", "name", &used.name));
    }
    lines
}

pub fn heading(speech: &Speech, about: &About) -> String {
    match about {
        About::New => speech.text("new-profile"),
        About::Rename(name) => speech.about("rename-profile", "name", name),
        About::Delete(name) => speech.about("delete-profile", "name", name),
    }
}

pub fn explained(speech: &Speech, state: &State, about: &About) -> String {
    let fits = |profile: &Profile, name: &str| profile.fits && profile.name != name;
    speech.text(match about {
        About::New => "new-does",
        About::Rename(_) => "rename-does",
        About::Delete(name)
            if state
                .profiles
                .as_ref()
                .is_some_and(|told| told.all.iter().any(|one| fits(one, name))) =>
        {
            "delete-to-another"
        }
        About::Delete(_) => "delete-to-automatic",
    })
}

pub fn aside(speech: &Speech, state: &State, monitor: &Monitor) -> String {
    let title = title(speech, state, monitor);
    if let Some(copied) = monitor.shows.and_then(|shows| shows.mirrors) {
        let copied = state
            .monitors
            .iter()
            .find(|other| other.id == Some(copied))
            .map_or_else(
                || speech.text("another-screen"),
                |other| self::title(speech, state, other),
            );
        let values = [("screen", title.into()), ("copied", copied.into())];
        return speech.texts.with("mirrors", values);
    }
    let stands = match monitor.standing.as_str() {
        "switched off" => "is-off",
        "lid closed" => "is-shut",
        "setting up" | "unsure" => "is-starting",
        "no modes" => "has-no-modes",
        "no pipe" | "no room" => "is-one-too-many",
        "screens off" | "away" => "is-dark-for-now",
        "dark" | "put aside" => "stays-dark",
        _ => "shows-nothing",
    };
    speech.about(stands, "screen", &title)
}

pub fn trouble(speech: &Speech, state: &State) -> Option<String> {
    Some(match state.trouble.as_deref()? {
        "mistakes" => {
            let count = [("count", state.mistakes.into())];
            speech.texts.with("file-has-mistakes", count)
        }
        "gone" => speech.text("file-is-gone"),
        _ => speech.text("file-is-unreadable"),
    })
}

#[cfg(test)]
mod tests;

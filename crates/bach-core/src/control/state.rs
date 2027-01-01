use std::collections::BTreeSet;

use bach_model::{OnTrial, Setting, Turn};

use super::json::{self, Object};
use super::profiles::Profiles;
use super::tablets::Tablets;
use super::{ModeSeen, Power, Standing, WHY_CAP, WmState};
use crate::adapter::driver::{setting_as_written, turn_as_written};
use crate::settings::{Source, Trouble};
use crate::wayland::LayoutsTold;

pub const PLACES_AT_LEAST: usize = 32;
pub const ABSENT_MOST: usize = 64;
pub const MODES_MOST: usize = 64;
pub(super) const UPRIGHT: &str = "upright";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Guess,
    File,
    Kept,
    Profile,
    Trial,
}

impl Origin {
    fn told(self) -> &'static str {
        match self {
            Origin::Guess => "guess",
            Origin::File => "file",
            Origin::Kept => "kept",
            Origin::Profile => "profile",
            Origin::Trial => "trial",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub mode: ModeSeen,
    pub scale_percent: u32,
    pub turn: Turn,
    pub flipped: bool,
    pub x: i32,
    pub y: i32,
    pub mirrors: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub id: Option<u64>,
    pub place: Option<u64>,
    pub name: String,
    pub given: Option<String>,
    pub port: Option<String>,
    pub standing: &'static str,
    pub why: Option<String>,
    pub shows: Option<Shown>,
    pub modes: Vec<ModeSeen>,
    pub settings: Vec<(Setting, Origin)>,
}

impl Monitor {
    fn on_trial(&self) -> bool {
        self.settings
            .iter()
            .any(|(_, origin)| *origin == Origin::Trial)
    }

    fn modes_told(&self) -> (Vec<ModeSeen>, usize) {
        let mut modes: Vec<ModeSeen> = Vec::new();
        let shown = self.shows.map(|shown| shown.mode);
        for mode in self.modes.iter().chain(&shown) {
            if !modes.contains(mode) {
                modes.push(*mode);
            }
        }
        let all = modes.len();
        let shown = shown.filter(|mode| modes.iter().skip(MODES_MOST).any(|known| known == mode));
        modes.truncate(MODES_MOST);
        if let (Some(shown), Some(last)) = (shown, modes.last_mut()) {
            *last = shown;
        }
        let more = all.saturating_sub(modes.len());
        (modes, more)
    }

    fn told(&self, object: &mut Object<'_>) {
        object.number("id", self.id);
        object.number("place", self.place);
        object.text("name", Some(&self.name));
        object.text("given", self.given.as_deref());
        object.text("port", self.port.as_deref());
        object.yes("plugged", self.port.is_some());
        object.text("standing", Some(self.standing));
        let why = self
            .why
            .as_ref()
            .map(|why| why.chars().take(WHY_CAP).collect::<String>());
        object.text("why", why.as_deref());
        object.maybe("shows", self.shows, |object, shown| {
            object.object("mode", |object| mode(object, shown.mode));
            object.number("scale_percent", Some(shown.scale_percent));
            object.text("turned", turn_as_written(shown.turn).or(Some(UPRIGHT)));
            object.yes("flipped", shown.flipped);
            object.number("x", Some(shown.x));
            object.number("y", Some(shown.y));
            object.number("mirrors", shown.mirrors);
        });
        let (modes, more) = self.modes_told();
        object.list("modes", |list| {
            for seen in modes {
                list.object(|object| mode(object, seen));
            }
        });
        object.count("more_modes", more);
        object.list("settings", |list| {
            for (setting, origin) in &self.settings {
                let written = setting_as_written(setting);
                let (kind, value) = written.split_once(' ').unwrap_or((&written, ""));
                list.object(|object| {
                    object.text("setting", Some(kind));
                    object.text("value", Some(value));
                    object.text("from", Some(origin.told()));
                });
            }
        });
    }
}

fn mode(object: &mut Object<'_>, mode: ModeSeen) {
    object.number("width", Some(mode.width));
    object.number("height", Some(mode.height));
    object.number("mhz", Some(mode.refresh_mhz));
}

fn screens(power: Power) -> &'static str {
    match power {
        Power::On => "on",
        Power::AskedOff => "going off",
        Power::Off => "off",
    }
}

fn source(source: Source) -> &'static str {
    match source {
        Source::File => "file",
        Source::Kept => "copy",
        Source::BuiltIn => "built in",
    }
}

fn trouble(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Unreadable => "unreadable",
        Trouble::Mistakes(_) => "mistakes",
        Trouble::NotRead => "not read",
        Trouble::Gone => "gone",
    }
}

fn window_manager(state: WmState) -> &'static str {
    match state {
        WmState::Unconfigured => "not configured",
        WmState::Waiting { .. } => "waiting",
        WmState::Starting => "starting",
        WmState::InControl { .. } => "in control",
        WmState::Stopped => "stopped",
        WmState::GaveUp => "gave up",
        WmState::Dropped => "dropped",
        WmState::Taken => "taken by hand",
        WmState::TakenFailed => "failed by hand",
    }
}

#[cfg(test)]
pub fn words() -> Vec<&'static str> {
    let origins = [
        Origin::Guess,
        Origin::File,
        Origin::Kept,
        Origin::Profile,
        Origin::Trial,
    ];
    let powers = [Power::On, Power::AskedOff, Power::Off];
    let sources = [Source::File, Source::Kept, Source::BuiltIn];
    let troubles = [
        Trouble::Unreadable,
        Trouble::Mistakes(1),
        Trouble::NotRead,
        Trouble::Gone,
    ];
    let managers = [
        WmState::Unconfigured,
        WmState::Waiting { in_ms: 0 },
        WmState::Starting,
        WmState::InControl { for_ms: 0 },
        WmState::Stopped,
        WmState::GaveUp,
        WmState::Dropped,
        WmState::Taken,
        WmState::TakenFailed,
    ];
    origins
        .map(Origin::told)
        .into_iter()
        .chain(powers.map(screens))
        .chain(sources.map(source))
        .chain(troubles.map(trouble))
        .chain(managers.map(window_manager))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Main {
    pub id: u64,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub monitors: Vec<Monitor>,
    pub main: Option<Main>,
    pub trial: Option<OnTrial>,
    pub switches: Option<Option<String>>,
    pub profiles: Profiles,
    pub screens: Power,
    pub settings: Standing,
    pub locked: bool,
    pub keyboard: Option<LayoutsTold>,
    pub tablets: Tablets,
    pub captured: Vec<u64>,
    pub captured_windows: usize,
    pub commit: Option<&'static str>,
    pub window_manager: Option<WmState>,
}

fn around_time_left(line: &str) -> (&str, &str) {
    let Some((before, after)) = line.split_once("\"left_ms\":") else {
        return (line, "");
    };
    (
        before,
        after.trim_start_matches(|digit: char| digit.is_ascii_digit()),
    )
}

pub fn differ(one: &str, other: &str) -> bool {
    around_time_left(one) != around_time_left(other)
}

impl State {
    fn monitors_told(&self) -> Vec<&Monitor> {
        let mut placed: Vec<&Monitor> = self
            .monitors
            .iter()
            .filter(|monitor| monitor.place.is_some())
            .collect();
        placed.sort_by_key(|monitor| monitor.place);
        let mut names = BTreeSet::new();
        let (first, rest): (Vec<&Monitor>, Vec<&Monitor>) = placed
            .into_iter()
            .partition(|monitor| monitor.on_trial() && names.insert(monitor.name.as_str()));
        let room = PLACES_AT_LEAST.saturating_sub(first.len());
        let mut told: Vec<&Monitor> = first
            .into_iter()
            .chain(rest.into_iter().take(room))
            .collect();
        told.sort_by_key(|monitor| monitor.place);
        let mut absent: Vec<&Monitor> = self
            .monitors
            .iter()
            .filter(|monitor| monitor.place.is_none())
            .collect();
        absent.sort_by(|a, b| a.name.cmp(&b.name));
        told.extend(absent.into_iter().take(ABSENT_MOST));
        told
    }

    pub fn line(&self) -> String {
        let monitors = self.monitors_told();
        let more = self.monitors.len().saturating_sub(monitors.len());
        let mut line = String::new();
        json::object(&mut line, |object| {
            object.object("state", |object| {
                object.object("bach", |object| {
                    object.text("version", Some(bach_version::NUMBER));
                    object.text("commit", self.commit);
                });
                object.list("monitors", |list| {
                    for monitor in monitors {
                        list.object(|object| monitor.told(object));
                    }
                });
                object.count("more_monitors", more);
                object.maybe("main", self.main, |object, main| {
                    object.number("id", Some(main.id));
                    object.yes("chosen", main.chosen);
                });
                object.maybe("trial", self.trial, |object, trial| {
                    object.number("number", Some(trial.number));
                    object.number("left_ms", Some(trial.left));
                    object.number("clock", Some(trial.clock));
                    object.yes("stands", trial.stands);
                    object.maybe("switches", self.switches.as_ref(), |object, from| {
                        object.text("from", from.as_deref());
                    });
                });
                object.object("profiles", |object| {
                    object.text("in_use", self.profiles.in_use.as_deref());
                    object.yes("automatic", self.profiles.automatic);
                    object.list("all", |list| {
                        for one in &self.profiles.all {
                            list.object(|object| {
                                object.text("name", Some(&one.name));
                                object.text("from", Some(if one.saved { "saved" } else { "file" }));
                                object.yes("fits", one.fits);
                                object.list("monitors", |list| {
                                    for monitor in &one.monitors {
                                        list.text(monitor);
                                    }
                                });
                            });
                        }
                    });
                });
                object.text("screens", Some(screens(self.screens)));
                object.object("settings", |object| {
                    object.text("source", Some(source(self.settings.source)));
                    object.yes("safe_mode", self.settings.safe_mode);
                    object.text("trouble", self.settings.trouble.map(trouble));
                    object.count(
                        "mistakes",
                        match self.settings.trouble {
                            Some(Trouble::Mistakes(count)) => count,
                            _ => 0,
                        },
                    );
                });
                object.object("session", |object| object.yes("locked", self.locked));
                object.maybe("keyboard", self.keyboard.as_ref(), |object, keyboard| {
                    object.list("layouts", |list| {
                        for one in &keyboard.layouts {
                            list.object(|object| {
                                object.text("layout", one.layout.as_deref());
                                object.text("variant", one.variant.as_deref());
                                object.text("name", one.name.as_deref());
                            });
                        }
                    });
                    object.number("active", Some(keyboard.active));
                });
                object.object("tablets", |object| self.tablets.told(object));
                object.list("captured", |list| {
                    for id in &self.captured {
                        list.number(*id);
                    }
                });
                object.count("captured_windows", self.captured_windows);
                object.text("window_manager", self.window_manager.map(window_manager));
            });
        });
        line.push('\n');
        line
    }
}

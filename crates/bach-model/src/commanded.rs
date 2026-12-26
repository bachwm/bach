use std::collections::{BTreeMap, BTreeSet};

use crate::contract::Time;
use crate::layout::Point;
use crate::scale::{Scale, Turn};
use crate::wanted::Wanted;

pub const TRIAL_MS: u64 = 15_000;
pub const COMMANDED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Mode,
    Scale,
    Turn,
    Position,
    Screen,
    Mirror,
    Flip,
    Main,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Mode(Wanted),
    Scale(Scale),
    Turn(Turn),
    Position(Point),
    Off(bool),
    Mirror(Option<String>),
    Flip(bool),
    Main,
}

impl Setting {
    pub fn kind(&self) -> Kind {
        match self {
            Setting::Mode(_) => Kind::Mode,
            Setting::Scale(_) => Kind::Scale,
            Setting::Turn(_) => Kind::Turn,
            Setting::Position(_) => Kind::Position,
            Setting::Off(_) => Kind::Screen,
            Setting::Mirror(_) => Kind::Mirror,
            Setting::Flip(_) => Kind::Flip,
            Setting::Main => Kind::Main,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    Running { until: Time },
    Stopped { left: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    TooManyMonitors,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Settings {
    each: BTreeMap<(String, Kind), Setting>,
    main: Vec<String>,
}

impl Settings {
    fn all(&self) -> impl Iterator<Item = (&str, &Setting)> {
        let each = self
            .each
            .iter()
            .map(|((name, _), setting)| (name.as_str(), setting));
        let main = self.main.iter().map(|name| (name.as_str(), &Setting::Main));
        each.chain(main)
    }

    fn knows(&self, name: &str) -> bool {
        self.all().any(|(named, _)| named == name)
    }

    fn monitors(&self) -> usize {
        let names: BTreeSet<&str> = self.all().map(|(name, _)| name).collect();
        names.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Trial {
    before: Settings,
    clock: Clock,
    switches: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commanded {
    now: Settings,
    trial: Option<Trial>,
    stopped: bool,
    number: u64,
    clock: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnTrial {
    pub number: u64,
    pub clock: u64,
    pub left: u64,
    pub stands: bool,
}

impl Commanded {
    pub fn get(&self, name: &str, kind: Kind) -> Option<&Setting> {
        self.all()
            .find(|(named, setting)| *named == name && setting.kind() == kind)
            .map(|(_, setting)| setting)
    }

    pub fn of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Setting> + 'a {
        self.all()
            .filter(move |(named, _)| *named == name)
            .map(|(_, setting)| setting)
    }

    pub fn all(&self) -> impl Iterator<Item = (&str, &Setting)> {
        self.now.all()
    }

    pub fn remembered(kept: impl IntoIterator<Item = (String, Setting)>) -> Commanded {
        let mut now = Settings::default();
        for (name, setting) in kept {
            let known = now.knows(&name);
            if !known && now.monitors() >= COMMANDED {
                continue;
            }
            if setting != Setting::Main {
                now.each.insert((name, setting.kind()), setting);
            } else if !now.main.contains(&name) {
                now.main.push(name);
            }
        }
        Commanded {
            now,
            ..Commanded::default()
        }
    }

    pub fn kept(&self) -> impl Iterator<Item = (&str, &Setting)> {
        self.trial
            .as_ref()
            .map_or(&self.now, |trial| &trial.before)
            .all()
    }

    pub fn main_on_trial(&self) -> Option<&str> {
        let trial = self.trial.as_ref()?;
        let changed = trial.before.main != self.now.main;
        self.now
            .main
            .first()
            .filter(|_| changed)
            .map(String::as_str)
    }

    pub fn change(&mut self, name: &str, setting: Setting, now: Time) -> Result<(), Refused> {
        self.ran_out(now);
        let mut after = self.now.clone();
        if setting == Setting::Main {
            let before = self.trial.as_ref().map(|trial| &trial.before);
            let others = before.unwrap_or(&self.now).main.iter();
            after.main = std::iter::once(name)
                .chain(others.map(String::as_str).filter(|other| *other != name))
                .map(str::to_owned)
                .collect();
        } else {
            after
                .each
                .insert((name.to_owned(), setting.kind()), setting);
        }
        if after.monitors() > COMMANDED {
            return Err(Refused::TooManyMonitors);
        }
        let clock = self.starts(now);
        if self.trial.is_none() || self.now != after {
            self.number = self.number.saturating_add(1);
        }
        self.clock = self.clock.saturating_add(1);
        match &mut self.trial {
            Some(trial) => trial.clock = clock,
            None => {
                self.trial = Some(Trial {
                    before: self.now.clone(),
                    clock,
                    switches: false,
                });
            }
        }
        self.now = after;
        self.end_when_undone();
        Ok(())
    }

    fn starts(&self, now: Time) -> Clock {
        match self.stopped {
            true => Clock::Stopped { left: TRIAL_MS },
            false => Clock::Running {
                until: now.after(TRIAL_MS),
            },
        }
    }

    pub fn switch(&mut self, now: Time) {
        self.revert();
        self.number = self.number.saturating_add(1);
        self.clock = self.clock.saturating_add(1);
        self.trial = Some(Trial {
            before: self.now.clone(),
            clock: self.starts(now),
            switches: true,
        });
    }

    pub fn keep(&mut self, now: Time) -> bool {
        !self.ran_out(now) && self.trial.take().is_some()
    }

    pub fn revert(&mut self) -> bool {
        match self.trial.take() {
            Some(trial) => {
                self.now = trial.before;
                true
            }
            None => false,
        }
    }

    pub fn ran_out(&mut self, now: Time) -> bool {
        let over = self
            .trial
            .as_ref()
            .is_some_and(|trial| matches!(trial.clock, Clock::Running { until } if until <= now));
        over && self.revert()
    }

    pub fn stop(&mut self, now: Time) {
        self.ran_out(now);
        self.stopped = true;
        if let Some(trial) = &mut self.trial
            && let Clock::Running { until } = trial.clock
        {
            trial.clock = Clock::Stopped {
                left: until.0.saturating_sub(now.0),
            };
            self.clock = self.clock.saturating_add(1);
        }
    }

    pub fn go_on(&mut self, now: Time) {
        self.stopped = false;
        if let Some(trial) = &mut self.trial
            && let Clock::Stopped { left } = trial.clock
        {
            trial.clock = Clock::Running {
                until: now.after(left),
            };
            self.clock = self.clock.saturating_add(1);
        }
    }

    pub fn left(&self, now: Time) -> Option<u64> {
        self.trial.as_ref().map(|trial| match trial.clock {
            Clock::Running { until } => until.0.saturating_sub(now.0),
            Clock::Stopped { left } => left,
        })
    }

    pub fn trial(&self, now: Time) -> Option<OnTrial> {
        let left = self.left(now)?;
        let stands = self
            .trial
            .as_ref()
            .is_some_and(|trial| matches!(trial.clock, Clock::Stopped { .. }));
        Some(OnTrial {
            number: self.number,
            clock: self.clock,
            left,
            stands,
        })
    }

    pub fn on_trial(&self) -> bool {
        self.trial.is_some()
    }

    pub fn gone(&mut self, name: &str) -> bool {
        let Some(trial) = &self.trial else {
            return false;
        };
        let mut after = self.now.clone();
        after.each.retain(|(named, _), _| named != name);
        after.each.extend(
            trial
                .before
                .each
                .iter()
                .filter(|((named, _), _)| named == name)
                .map(|(key, setting)| (key.clone(), setting.clone())),
        );
        if self.main_on_trial() == Some(name) {
            after.main.clone_from(&trial.before.main);
        }
        if after == self.now {
            return false;
        }
        self.now = after;
        self.number = self.number.saturating_add(1);
        self.end_when_undone();
        true
    }

    pub fn exchange(
        &mut self,
        kept: impl IntoIterator<Item = (String, Setting)>,
    ) -> (bool, Vec<(String, Setting)>) {
        let ended = self.revert();
        let before = std::mem::replace(&mut self.now, Commanded::remembered(kept).now);
        let before = before
            .all()
            .map(|(name, setting)| (name.to_owned(), setting.clone()))
            .collect();
        (ended, before)
    }

    fn end_when_undone(&mut self) {
        if self
            .trial
            .as_ref()
            .is_some_and(|trial| !trial.switches && trial.before == self.now)
        {
            self.trial = None;
        }
    }
}

#[cfg(test)]
mod tests;

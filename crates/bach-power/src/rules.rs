use std::time::{Duration, Instant};

use bach_config::power::{Power, Profile};

use crate::supplies::Reading;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low,
    VeryLow,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Unused,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Profile(Profile),
    Light(u64),
    Limit(bool),
    Warn { level: Level, percent: u8 },
    TakeBack,
    Sleep(Why),
}

pub const FULL: u64 = 100;

type OnTheCharger = bool;

#[derive(Clone, Copy)]
struct Told<T> {
    last: T,
    failed: Option<Instant>,
}

impl<T: Copy + PartialEq> Told<T> {
    fn new(last: T) -> Told<T> {
        Told { last, failed: None }
    }

    fn holds(&self, wanted: T, over: impl Fn(Instant) -> bool) -> bool {
        self.last == wanted && !self.failed.is_some_and(over)
    }

    fn done(&mut self, wanted: T, worked: bool, now: Instant) {
        *self = Told {
            last: wanted,
            failed: (!worked).then_some(now),
        };
    }
}

pub struct Rules {
    settings: Power,
    minute: Duration,
    reading: Reading,
    profile: Told<Option<(OnTheCharger, Profile)>>,
    light: Told<u64>,
    limit: Told<Option<bool>>,
    unused: bool,
    said: Option<Level>,
    shown: bool,
    last_since: Option<Instant>,
    failed: Option<(Level, Instant)>,
    asked: Option<(Why, Instant)>,
}

impl Rules {
    pub fn new(settings: Power, minute: Duration) -> Rules {
        Rules {
            settings,
            minute,
            reading: Reading::default(),
            profile: Told::new(None),
            light: Told::new(FULL),
            limit: Told::new(None),
            unused: false,
            said: None,
            shown: false,
            last_since: None,
            failed: None,
            asked: None,
        }
    }

    pub fn settings(&self) -> Power {
        self.settings
    }

    pub fn follow(&mut self, settings: Power) {
        if self.settings == settings {
            return;
        }
        self.settings = settings;
        if self.wanted_profile() != self.profile.last {
            self.profile = Told::new(None);
        }
        if self.wanted_limit() != self.limit.last {
            self.limit = Told::new(None);
        }
        self.said = None;
        self.last_since = None;
        self.failed = None;
    }

    pub fn power(&mut self, reading: Reading) {
        self.reading = reading;
        if self.level() != Some(Level::Last) {
            self.forgets_the_last();
        }
    }

    fn wanted_profile(&self) -> Option<(OnTheCharger, Profile)> {
        let charger = self.reading.charger;
        let profile = self.settings.profile(charger);
        profile
            .filter(|_| self.settings.manage)
            .map(|profile| (charger, profile))
    }

    fn wanted_light(&self) -> u64 {
        let dims = self.settings.manage && !self.reading.charger;
        Some(self.settings.dims_to)
            .filter(|percent| dims && *percent > 0)
            .unwrap_or(FULL)
    }

    fn wanted_limit(&self) -> Option<bool> {
        self.settings.charge_limit.filter(|_| self.settings.manage)
    }

    pub fn wants(&self) -> Option<Duration> {
        let minutes = if !self.settings.manage {
            0
        } else if self.reading.charger {
            self.settings.on_the_charger_after_minutes
        } else {
            self.settings.on_battery_after_minutes
        };
        let minutes = u32::try_from(minutes).ok().filter(|minutes| *minutes > 0)?;
        self.minute.checked_mul(minutes)
    }

    pub fn unused(&mut self, unused: bool) {
        self.unused = unused;
    }

    pub fn woke(&mut self) {
        self.unused = false;
        self.asked = None;
        self.forgets_the_last();
    }

    fn forgets_the_last(&mut self) {
        self.last_since = None;
        self.said = self.said.filter(|said| *said < Level::Last);
    }

    pub fn hurries(&self) -> bool {
        self.last_since.is_some()
    }

    fn level(&self) -> Option<Level> {
        let settings = &self.settings;
        let counts = settings.manage && self.reading.falling;
        let percent = u64::from(self.reading.percent.filter(|_| counts)?);
        [
            (settings.sleeps_at, Level::Last),
            (settings.very_low, Level::VeryLow),
            (settings.low, Level::Low),
        ]
        .into_iter()
        .find(|(at, _)| *at > 0 && percent <= *at)
        .map(|(_, level)| level)
    }

    pub fn due(&self, now: Instant) -> Option<Due> {
        let over = |since: Instant| now.saturating_duration_since(since) >= self.minute;
        let profile = self.wanted_profile();
        if let Some((_, wanted)) = profile
            && !self.profile.holds(profile, over)
        {
            return Some(Due::Profile(wanted));
        }
        let light = self.wanted_light();
        if !self.light.holds(light, over) {
            return Some(Due::Light(light));
        }
        let limit = self.wanted_limit();
        if let Some(wanted) = limit
            && !self.limit.holds(limit, over)
        {
            return Some(Due::Limit(wanted));
        }
        let level = self.level();
        if self.shown && (!self.reading.falling || self.said.or(level).is_none()) {
            return Some(Due::TakeBack);
        }
        let warns = |level| {
            let percent = self.reading.percent?;
            Some(Due::Warn { level, percent })
        };
        if level == Some(Level::Last) {
            return match self.last_since {
                None => warns(Level::Last),
                Some(since) if over(since) && !self.rests(Why::Empty, over) => {
                    Some(Due::Sleep(Why::Empty))
                }
                Some(_) => None,
            };
        }
        if let Some(level) = level.filter(|level| Some(*level) > self.said)
            && self
                .failed
                .is_none_or(|(failed, since)| failed < level || over(since))
        {
            return warns(level);
        }
        (self.unused && self.wants().is_some() && !self.rests(Why::Unused, over))
            .then_some(Due::Sleep(Why::Unused))
    }

    fn rests(&self, why: Why, over: impl Fn(Instant) -> bool) -> bool {
        self.asked
            .filter(|(asked, _)| *asked == why)
            .is_some_and(|(_, since)| !over(since))
    }

    pub fn done(&mut self, due: Due, worked: bool, now: Instant) {
        match due {
            Due::Profile(_) => self.profile.done(self.wanted_profile(), worked, now),
            Due::Light(light) => self.light.done(light, worked, now),
            Due::Limit(limit) => self.limit.done(Some(limit), worked, now),
            Due::Warn { level, .. } => {
                if level == Level::Last {
                    self.last_since = Some(now);
                }
                if worked {
                    self.said = Some(level);
                    self.shown = true;
                }
                self.failed = (!worked).then_some((level, now));
            }
            Due::TakeBack => {
                self.said = None;
                self.shown = false;
            }
            Due::Sleep(why) => self.asked = Some((why, now)),
        }
    }
}

#[cfg(test)]
mod tests;

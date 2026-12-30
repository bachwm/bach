use std::time::{Duration, Instant};

use bach_config::power::Power;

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
    Warn { level: Level, percent: u8 },
    TakeBack,
    Sleep(Why),
}

pub struct Rules {
    settings: Power,
    minute: Duration,
    reading: Reading,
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

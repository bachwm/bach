use crate::contract::Time;
use crate::keeper::{Run, SHORT_MS};

pub const RESTS_MS: [u64; 5] = [0, 1_000, 2_000, 4_000, 8_000];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standby {
    Waiting,
    Running { run: Run, since: Option<Time> },
    Resting { until: Time },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Askers {
    Refused,
    Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnDemand {
    standby: Standby,
    failures: usize,
    last: Run,
}

impl Default for OnDemand {
    fn default() -> OnDemand {
        OnDemand {
            standby: Standby::Waiting,
            failures: 0,
            last: Run(0),
        }
    }
}

impl OnDemand {
    pub fn standby(&self) -> Standby {
        self.standby
    }

    pub fn failures(&self) -> usize {
        self.failures
    }

    pub fn asked(&mut self, now: Time) -> Option<Run> {
        self.tick(now);
        if self.standby != Standby::Waiting {
            return None;
        }
        self.last = Run(self.last.0.wrapping_add(1));
        self.standby = Standby::Running {
            run: self.last,
            since: None,
        };
        Some(self.last)
    }

    pub fn started(&mut self, run: Run, now: Time) {
        if let Standby::Running { run: alive, since } = &mut self.standby
            && *alive == run
        {
            since.get_or_insert(now);
        }
    }

    pub fn ended(&mut self, run: Run, now: Time) -> Option<Askers> {
        let since = match self.standby {
            Standby::Running { run: alive, since } if alive == run => since,
            _ => return None,
        };
        if since.is_some_and(|since| now >= since.after(SHORT_MS)) {
            self.failures = 0;
            self.standby = Standby::Waiting;
            return Some(Askers::Kept);
        }
        let rest = RESTS_MS
            .get(self.failures)
            .or(RESTS_MS.last())
            .copied()
            .unwrap_or_default();
        self.failures = self.failures.saturating_add(1);
        self.standby = Standby::Resting {
            until: now.after(rest),
        };
        self.tick(now);
        Some(Askers::Refused)
    }

    pub fn due(&self) -> Option<Time> {
        match self.standby {
            Standby::Resting { until } => Some(until),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Time) {
        if let Standby::Resting { until } = self.standby
            && now >= until
        {
            self.standby = Standby::Waiting;
        }
    }
}

#[cfg(test)]
mod tests;

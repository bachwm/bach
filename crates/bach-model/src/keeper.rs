use crate::contract::Time;

pub const TAKE_CONTROL_MS: u64 = 10_000;
pub const PAUSES_MS: [u64; FAILURES - 1] = [0, 1_000, 2_000, 4_000];
pub const FAILURES: usize = 5;
pub const SHORT_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Run(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Crashed,
    Broke,
    Slow,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Start(Run),
    End(Run),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeping {
    Unconfigured,
    Waiting { at: Time },
    Starting { run: Run, since: Time },
    InControl { run: Run, since: Time },
    Stopped,
    GaveUp,
    Dropped,
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Failures,
    Run,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keeper {
    keeping: Keeping,
    configured: bool,
    failures: usize,
    last: Run,
}

impl Keeper {
    pub fn new(configured: bool, now: Time) -> Keeper {
        Keeper {
            keeping: if configured {
                Keeping::Waiting { at: now }
            } else {
                Keeping::Unconfigured
            },
            configured,
            failures: 0,
            last: Run(0),
        }
    }

    pub fn keeping(&self) -> Keeping {
        self.keeping
    }

    pub fn failures(&self) -> usize {
        self.failures
    }

    pub fn alive(&self) -> Option<Run> {
        match self.keeping {
            Keeping::Starting { run, .. } | Keeping::InControl { run, .. } => Some(run),
            _ => None,
        }
    }

    pub fn expects_one(&self) -> bool {
        match self.keeping {
            Keeping::Waiting { .. }
            | Keeping::Starting { .. }
            | Keeping::InControl { .. }
            | Keeping::Taken => true,
            Keeping::Unconfigured | Keeping::Stopped | Keeping::GaveUp | Keeping::Dropped => false,
        }
    }

    pub fn due(&self) -> Option<Time> {
        match self.keeping {
            Keeping::Waiting { at } => Some(at),
            Keeping::Starting { since, .. } => Some(since.after(TAKE_CONTROL_MS)),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: Time) -> Vec<Act> {
        match self.keeping {
            Keeping::Waiting { at } if now >= at => {
                self.last = Run(self.last.0.wrapping_add(1));
                self.keeping = Keeping::Starting {
                    run: self.last,
                    since: now,
                };
                vec![Act::Start(self.last)]
            }
            Keeping::Starting { run, since } if now >= since.after(TAKE_CONTROL_MS) => {
                self.ended(run, Ending::Slow, now)
            }
            _ => Vec::new(),
        }
    }

    pub fn took_control(&mut self, run: Run, now: Time) {
        if let Keeping::Starting {
            run: starting,
            since,
        } = self.keeping
            && starting == run
            && now < since.after(TAKE_CONTROL_MS)
        {
            self.keeping = Keeping::InControl { run, since };
        }
    }

    pub fn ended(&mut self, run: Run, ending: Ending, now: Time) -> Vec<Act> {
        let since = match self.keeping {
            Keeping::Starting { run: alive, since } | Keeping::InControl { run: alive, since }
                if alive == run =>
            {
                since
            }
            _ => return Vec::new(),
        };
        let mut acts = vec![Act::End(run)];
        if ending == Ending::Stopped {
            self.failures = 0;
            self.keeping = if self.configured {
                Keeping::Stopped
            } else {
                Keeping::Unconfigured
            };
            return acts;
        }
        if now.0.saturating_sub(since.0) >= SHORT_MS {
            self.failures = 0;
        }
        self.failures = (self.failures + 1).min(FAILURES);
        self.keeping = if !self.configured {
            self.failures = 0;
            Keeping::Unconfigured
        } else if self.failures >= FAILURES {
            Keeping::GaveUp
        } else {
            let pause = PAUSES_MS.get(self.failures - 1).copied().unwrap_or(0);
            Keeping::Waiting {
                at: now.after(pause),
            }
        };
        acts.extend(self.tick(now));
        acts
    }

    pub fn restart(&mut self, now: Time) -> Vec<Act> {
        let mut acts: Vec<Act> = self.alive().map(Act::End).into_iter().collect();
        self.failures = 0;
        self.keeping = if self.configured {
            Keeping::Waiting { at: now }
        } else {
            Keeping::Unconfigured
        };
        acts.extend(self.tick(now));
        acts
    }

    pub fn emergency(&mut self) -> Vec<Act> {
        let acts = self.alive().map(Act::End).into_iter().collect();
        self.keeping = if self.configured {
            Keeping::Dropped
        } else {
            Keeping::Unconfigured
        };
        acts
    }

    pub fn take(&mut self) -> Vec<Act> {
        let acts = self.alive().map(Act::End).into_iter().collect();
        self.keeping = Keeping::Taken;
        acts
    }

    pub fn taken_ended(&mut self, in_control: bool, now: Time) -> Vec<Act> {
        if self.keeping != Keeping::Taken {
            return Vec::new();
        }
        if !in_control {
            self.keeping = Keeping::Dropped;
            return Vec::new();
        }
        self.restart(now)
    }

    pub fn taken_dropped(&mut self) {
        if self.keeping == Keeping::Taken {
            self.keeping = Keeping::Dropped;
        }
    }

    pub fn configured(&mut self, configured: bool, now: Time) -> Vec<Act> {
        self.configured = configured;
        match self.keeping {
            Keeping::Unconfigured if configured => self.restart(now),
            Keeping::Waiting { .. } | Keeping::Stopped | Keeping::GaveUp | Keeping::Dropped
                if !configured =>
            {
                self.failures = 0;
                self.keeping = Keeping::Unconfigured;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub fn broken(&self) -> Option<Flaw> {
        if self.failures > FAILURES
            || (self.keeping == Keeping::GaveUp && self.failures != FAILURES)
        {
            return Some(Flaw::Failures);
        }
        if let Some(run) = self.alive()
            && run != self.last
        {
            return Some(Flaw::Run);
        }
        None
    }
}

#[cfg(test)]
mod tests;

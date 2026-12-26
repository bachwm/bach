#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Card,
    Drawing,
    Effects,
    Lock(OfTheLock),
    ScreensHeldOverTheBus,
    WindowManager { in_safe_mode: bool },
    X11,
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfTheLock {
    Stands,
    Guard,
    ProgramSays,
    CouldNotStandIn,
    NoAppHolds,
    OpenElsewhere,
    TheLoginLacks,
    HeldOff,
    WasDue,
    Rest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub about: About,
    label: &'static str,
    before: String,
    degraded: Option<String>,
}

impl Line {
    pub fn is_degraded(&self) -> bool {
        self.degraded.is_some()
    }

    pub fn says(&self) -> String {
        let trouble = self.degraded.as_deref().unwrap_or_default();
        format!("{}{trouble}", self.before)
    }

    pub fn plain(&self) -> String {
        format!("{}{}", self.label, self.says())
    }

    pub fn shown(&self) -> String {
        format!("{}{}", self.label, self.told())
    }

    pub(crate) fn told(&self) -> String {
        match &self.degraded {
            Some(trouble) => format!("{}degraded: {trouble}", self.before),
            None => self.before.clone(),
        }
    }
}

pub(crate) struct Said {
    before: String,
    degraded: Option<String>,
}

impl Said {
    pub fn well(says: impl Into<String>) -> Said {
        Said {
            before: says.into(),
            degraded: None,
        }
    }

    pub fn degraded(before: impl Into<String>, trouble: impl Into<String>) -> Said {
        Said {
            before: before.into(),
            degraded: Some(trouble.into()),
        }
    }

    pub fn after(self, before: &str) -> Said {
        Said {
            before: format!("{before}{}", self.before),
            ..self
        }
    }

    pub fn with(mut self, more: &str) -> Said {
        self.degraded
            .as_mut()
            .unwrap_or(&mut self.before)
            .push_str(more);
        self
    }

    pub fn line(self, about: About, label: &'static str) -> Line {
        Line {
            about,
            label,
            before: self.before,
            degraded: self.degraded,
        }
    }
}

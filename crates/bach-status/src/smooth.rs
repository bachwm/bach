use std::fmt::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const SLOW: Duration = Duration::from_millis(8);

const MEGABYTE: u64 = 1_000_000;

const SHARES: u64 = 1_000_000_000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refreshes {
    pub all: u64,
    pub missed: u64,
}

impl Refreshes {
    pub fn add(&mut self, more: Refreshes) {
        self.all = self.all.saturating_add(more.all);
        self.missed = self.missed.saturating_add(more.missed);
    }

    fn told(self) -> String {
        format!(
            "{} of {} refreshes without a new picture",
            self.missed, self.all
        )
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frames {
    drawn: u64,
    shares: u64,
}

impl Frames {
    pub fn drew(&mut self, part: u64, whole: u64) {
        let share = u128::from(part) * u128::from(SHARES) / u128::from(whole.max(1));
        let share = u64::try_from(share).unwrap_or(SHARES).min(SHARES);
        self.drawn = self.drawn.saturating_add(1);
        self.shares = self.shares.saturating_add(share);
    }

    pub(crate) fn told(self) -> String {
        let all = u128::from(self.drawn.max(1)) * u128::from(SHARES);
        let percent = (u128::from(self.shares) * 100).div_ceil(all);
        let hundredths = self.shares / (SHARES / 100);
        format!(
            "{} frames drawn, as much as {}.{:02} whole ones, {percent} % of the screen in each on average",
            self.drawn,
            hundredths / 100,
            hundredths % 100
        )
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub pictures: u64,
    pub bytes: u64,
}

impl Loaded {
    pub fn picture(&mut self, bytes: u64) {
        self.add(Loaded { pictures: 1, bytes });
    }

    pub fn add(&mut self, more: Loaded) {
        self.pictures = self.pictures.saturating_add(more.pictures);
        self.bytes = self.bytes.saturating_add(more.bytes);
    }

    fn told(self) -> String {
        format!(
            "app pictures loaded for drawing: {}, {} MB",
            self.pictures,
            self.bytes / MEGABYTE
        )
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Smoothness {
    pub screens: Vec<(Option<u64>, Refreshes)>,
    pub frames: Vec<(Option<u64>, Frames)>,
    pub slow: Vec<(Doing, Slow)>,
    pub loaded: Loaded,
}

impl Smoothness {
    pub(crate) fn lines(&self) -> Vec<String> {
        let mut lines = vec!["smoothness:".to_string()];
        let screens = self.screens.iter();
        lines.extend(screens.map(|(place, seen)| format!("  {}: {}", at(*place), seen.told())));
        let frames = self.frames.iter();
        lines.extend(frames.map(|(place, seen)| format!("  {}: {}", at(*place), seen.told())));
        lines.push(format!("  {}", self.slow_told()));
        lines.push(format!("  {}", self.loaded.told()));
        lines
    }

    pub fn over(&self, time: Duration) -> Option<String> {
        let missed = self.screens.iter().any(|(_, seen)| seen.missed > 0);
        if !missed && self.slow.is_empty() {
            return None;
        }
        let mut text = format!("in {:.1} s: ", time.as_secs_f64());
        for (place, refreshes) in &self.screens {
            let _ = write!(text, "{}: {}; ", at(*place), refreshes.told());
        }
        let _ = write!(text, "{}; {}", self.slow_told(), self.loaded.told());
        Some(text)
    }

    fn slow_told(&self) -> String {
        let limit = SLOW.as_millis();
        if self.slow.is_empty() {
            return format!("work of {limit} ms or longer: none");
        }
        let told: Vec<String> = self
            .slow
            .iter()
            .map(|(doing, slow)| {
                format!(
                    "{} {} times, {} ms at the longest",
                    doing.told(),
                    slow.times,
                    slow.longest.as_millis()
                )
            })
            .collect();
        format!("work of {limit} ms or longer: {}", told.join("; "))
    }
}

fn at(place: Option<u64>) -> String {
    place.map_or_else(
        || String::from("a screen with no place"),
        |place| format!("place {place}"),
    )
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slow {
    pub times: u64,
    pub longest: Duration,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Waiting,
    Resetting,
    Lighting,
    SwitchingOff,
    Drawing,
    Loading,
    Seat,
    Card,
    Looking,
    Clients,
    Testing,
    Buffers,
    Switching,
    Retraining,
    StartingGpu,
    Keyboards,
    Plugs,
    LettingGo,
    Turning,
}

impl Doing {
    pub fn told(self) -> &'static str {
        match self {
            Doing::Waiting => "between two pieces of work",
            Doing::Resetting => "while switching every screen off",
            Doing::Lighting => "while setting a screen up",
            Doing::SwitchingOff => "while switching a screen off",
            Doing::Drawing => "while showing a frame",
            Doing::Loading => "while loading what apps drew",
            Doing::Seat => "while asking the seat",
            Doing::Card => "while starting to drive the graphics card",
            Doing::Looking => "while reading what the display reports",
            Doing::Clients => "while serving Wayland clients",
            Doing::Testing => "while asking the kernel whether a screen fits",
            Doing::Buffers => "while making a screen's buffers",
            Doing::Switching => "while switching a monitor to its mode",
            Doing::Retraining => "while setting a monitor's link up again",
            Doing::StartingGpu => "while starting to draw with the GPU",
            Doing::Keyboards => "while reading the keyboards",
            Doing::Plugs => "while hearing what was plugged in or out",
            Doing::LettingGo => "while letting go of the graphics card",
            Doing::Turning => "while the output model decides",
        }
    }
}

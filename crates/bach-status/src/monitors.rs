use serde::{Deserialize, Serialize};

use crate::line::{About, Line, Said};

const DARK: &str = "dark; ";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Padlock,
    WithHelp,
}

pub const WHY_CAP: usize = 200;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stages {
    pub drawn: u32,
    pub read: u32,
    pub waited: u32,
    pub carried: u32,
    pub heard: u32,
    pub stretches: u32,
    pub slow: u32,
    pub ahead: bool,
}

impl Stages {
    fn told(&self) -> String {
        let ms = |micros: u32| format!("{}.{} ms", micros / 1000, micros % 1000 / 100);
        format!(
            ", a picture takes {} to draw and read out, {} to take in and {} to carry over after a wait of {}, Bach hears {} late that it is shown, {} of {} stretches of 120 pictures were slow{}",
            ms(self.drawn),
            ms(self.read),
            ms(self.carried),
            ms(self.waited),
            ms(self.heard),
            self.slow,
            self.stretches,
            if self.ahead {
                ", drawn one picture ahead"
            } else {
                ""
            }
        )
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ScreenStatus {
    pub connector: u32,
    pub other_card: Option<String>,
    pub crtc: u32,
    pub width: i32,
    pub height: i32,
    pub frames: u64,
    pub place: Option<u64>,
    pub pictures: usize,
    pub locked_frames: u64,
    pub shows_locked: bool,
    pub bared_frames: u64,
    pub mark: Mark,
    pub stages: Option<Stages>,
    pub captured: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSeen {
    pub width: u32,
    pub height: u32,
    pub refresh_mhz: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Showing {
    Lit(ModeSeen),
    SettingUp,
    Dark,
    Away,
    Unsure,
    NoPipe,
    NoModes,
    NoRoom,
    PutAside,
    Off,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct MonitorStatus {
    pub connector: u32,
    pub other_card: Option<String>,
    pub showing: Showing,
    pub best: Option<ModeSeen>,
    pub failures: u32,
    pub why: Option<String>,
}

fn hertz(millihertz: u32) -> String {
    let whole = millihertz / 1000;
    let part = millihertz % 1000;
    if part == 0 {
        return whole.to_string();
    }
    let digits = format!("{part:03}");
    format!("{whole}.{}", digits.trim_end_matches('0'))
}

pub(crate) fn mode(mode: ModeSeen) -> String {
    format!(
        "{}x{} at {} Hz",
        mode.width,
        mode.height,
        hertz(mode.refresh_mhz)
    )
}

fn connector(number: u32, other_card: Option<&String>) -> String {
    match other_card {
        Some(card) => format!("connector {number} of {card}"),
        None => format!("connector {number}"),
    }
}

impl MonitorStatus {
    pub fn line(&self) -> Line {
        let connector = connector(self.connector, self.other_card.as_ref());
        let connector = format!("{connector}: ");
        state(self).after(&connector).line(About::Rest, "  ")
    }
}

fn state(monitor: &MonitorStatus) -> Said {
    let why = monitor
        .why
        .as_deref()
        .map(|why| {
            let mut cut: String = why.chars().take(WHY_CAP).collect();
            if cut.len() < why.len() {
                cut.push_str(" [cut]");
            }
            format!("; last: {cut}")
        })
        .unwrap_or_default();
    let tries = (monitor.failures > 0).then(|| format!("{} failed tries", monitor.failures));
    match monitor.showing {
        Showing::Lit(lit) => {
            let lower = monitor
                .best
                .filter(|best| *best != lit)
                .map(|best| format!("stepped down from {}", mode(best)));
            let troubles: Vec<String> = lower.into_iter().chain(tries).collect();
            let lit = format!("lit at {}", mode(lit));
            match troubles.is_empty() {
                true => Said::well(format!("{lit}{why}")),
                false => {
                    Said::degraded(format!("{lit}; "), format!("{}{why}", troubles.join(", ")))
                }
            }
        }
        Showing::Dark => {
            let tries = tries.unwrap_or_else(|| "not lit".to_string());
            Said::degraded(DARK, format!("{tries}{why}"))
        }
        Showing::SettingUp => Said::well(format!("being set up{why}")),
        Showing::Away => Said::well("not shown while the session is away"),
        Showing::Unsure => Said::well(format!(
            "being checked: whether it is lit is not known yet{why}"
        )),
        Showing::NoPipe => Said::degraded(DARK, "no free display pipe (CRTC) that can drive it"),
        Showing::NoModes => Said::degraded(DARK, "it offers no mode"),
        Showing::NoRoom => Said::degraded(
            DARK,
            format!(
                "the display takes none of its modes, and no lit screen makes room for it by stepping down{why}"
            ),
        ),
        Showing::Off => Said::well("dark; switched off on request"),
        Showing::PutAside => Said::degraded(
            DARK,
            format!(
                "put aside after {} failed tries, tried again every few seconds{why}",
                monitor.failures
            ),
        ),
    }
}

impl ScreenStatus {
    pub(crate) fn told(&self) -> String {
        let place = self.place.map(|place| place.to_string());
        let place = place.as_deref().unwrap_or("none");
        let locked = match self.locked_frames {
            0 => String::new(),
            locked => format!(", {locked} of them locked"),
        };
        let bared = match self.bared_frames {
            0 => String::new(),
            bared => format!(", {bared} locked with app pictures"),
        };
        let pictures = if self.shows_locked { "lock" } else { "app" };
        let stages = self.stages.map(|stages| stages.told()).unwrap_or_default();
        let mark = match self.mark {
            Mark::None => "",
            Mark::Padlock => ", padlock shown",
            Mark::WithHelp => ", padlock shown with help",
        };
        format!(
            "{} on CRTC {}: {}x{}, place {place}, {} frames{locked}{bared}, {} {pictures} pictures{mark}{stages}",
            connector(self.connector, self.other_card.as_ref()),
            self.crtc,
            self.width,
            self.height,
            self.frames,
            self.pictures
        )
    }
}

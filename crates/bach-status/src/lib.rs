mod awake;
mod drawing;
mod line;
mod lock;
mod monitors;
mod programs;
mod settings;
mod smooth;

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use line::Said;

pub use awake::{Awake, Holder, Holding, LastUse, Overdue, Touch, Unheard, What, Why, another};
pub use drawing::{Chosen, Drawing};
pub use line::{About, Line, OfTheLock};
pub use lock::{
    BARED, LockProgram, LockState, LockStatus, LockedBy, Login, NO_LOCK_BY_ITSELF, NoLock,
    OWN_GUARD, OWN_LOCK, OnLogin, Prepared, STARTER_GONE, WayBack,
};
pub use monitors::{Mark, ModeSeen, MonitorStatus, ScreenStatus, Showing, Stages, WHY_CAP};
pub use programs::{WmState, WmStatus, X11State, X11Status};
pub use settings::{Commanded, Source, Standing, Trouble, standing};
pub use smooth::{Doing, Frames, Loaded, Refreshes, SLOW, Slow, Smoothness};

pub const END: &str = "end of status\n";
pub const CARD_IS_LATE: &str = "the graphics card is late with its frames";
pub const NO_LOCK_LINE: &str = "no line";

const MONITORS_TOLD: usize = 32;
const ASKED_OFF: &str =
    "asked off, not switched off yet; `bachctl screens on` or a key press lights them again";
const SWITCHED_OFF: &str =
    "switched off on request; `bachctl screens on` or a key press lights them again";

#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    #[default]
    On,
    AskedOff,
    Off,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherCard {
    Shows,
    StaysDark,
    Empty,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    Looks,
    LooksAndAnimations,
}

impl LeftOut {
    pub fn said(self) -> &'static str {
        match self {
            LeftOut::Looks => "blurs, shadows and glows",
            LeftOut::LooksAndAnimations => "animations, blurs, shadows and glows",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
pub struct Status {
    pub version: String,
    pub card: Option<String>,
    pub card_passed_over: Option<String>,
    pub other_cards: Vec<(String, OtherCard)>,
    pub drawing: Option<Drawing>,
    pub left_out: Option<LeftOut>,
    pub session: String,
    pub power: Power,
    pub lid: Option<Vec<u64>>,
    pub settings: Standing,
    pub monitors: Vec<MonitorStatus>,
    pub screens: Vec<ScreenStatus>,
    pub captured_windows: usize,
    pub wayland: Option<(String, usize)>,
    pub black_box: Option<(String, u64)>,
    pub display_errors: u64,
    pub main_loop: Option<(u64, Duration)>,
    pub smoothness: Smoothness,
    pub started_over: Option<(u64, String)>,
    pub main: Option<u64>,
    pub commanded: Commanded,
    pub lock_line: Option<String>,
    pub does_not_lock: Option<NoLock>,
    pub lock: Option<LockedBy>,
    pub locker: Option<LockStatus>,
    pub on_login: Option<OnLogin>,
    pub monitors_on_login: Option<OnLogin>,
    pub awake: Awake,
    pub wm: Option<WmStatus>,
    pub x11: Option<X11Status>,
}

impl Status {
    pub fn told(mut self) -> String {
        self.awake.shorten();
        format!(
            "{}\n{END}",
            serde_json::to_string(&self).unwrap_or_default()
        )
    }

    pub fn read(told: &str) -> Option<Status> {
        let told: Value = serde_json::from_str(told).ok()?;
        let status = Status::deserialize(&told).ok()?;
        (serde_json::to_value(&status).ok()? == told).then_some(status)
    }

    pub fn text(&self) -> String {
        let mut text = String::from("bach status\n");
        for line in self.lines() {
            text.push_str(&line.shown());
            text.push('\n');
        }
        text
    }

    pub fn is_locked(&self) -> bool {
        match &self.locker {
            Some(locker) => locker.is_locked(),
            None => self.lock.is_some(),
        }
    }

    pub fn why_no_lock_by_itself(&self) -> Option<&NoLock> {
        let nobody = self.locker.is_none() && self.lock.is_none();
        self.does_not_lock.as_ref().filter(|_| nobody)
    }

    pub fn lines(&self) -> Vec<Line> {
        let mut lines = vec![rest("version: ", &self.version), self.card_line()];
        lines.extend(self.card_passed_over.as_ref().map(|card| {
            Said::degraded(
                "",
                format!("{card} does not draw, because Bach had to take another card"),
            )
            .line(About::Card, "drawing-card in the settings: ")
        }));
        lines.extend(self.other_card_lines());
        let drawing = self.drawing.as_ref();
        lines.extend(drawing.map(|drawing| {
            drawing
                .said(self.screens.len())
                .line(About::Drawing, "drawing: ")
        }));
        if let Some(left_out) = self.left_out {
            let says = format!(
                "{} are left out until the graphics card keeps up again",
                left_out.said()
            );
            lines.push(Said::degraded("", says).line(About::Effects, "effects: "));
        }
        lines.push(rest("session: ", &self.session));
        lines.extend(self.lock_lines());
        lines.extend(self.awake.lines());
        match self.power {
            Power::On => {}
            Power::AskedOff => lines.push(rest("screens: ", ASKED_OFF)),
            Power::Off => lines.push(rest("screens: ", SWITCHED_OFF)),
        }
        lines.extend(self.lid.as_deref().map(lid));
        lines.push(settings::said(self.settings).line(About::Rest, "settings: "));
        let of_the_lock = self.lock_line.as_deref().unwrap_or("none");
        lines.push(rest("settings for the lock: ", of_the_lock));
        lines.extend(self.commanded.lines());
        lines.push(rest("monitors: ", self.monitors.len()));
        lines.extend(
            self.monitors
                .iter()
                .take(MONITORS_TOLD)
                .map(MonitorStatus::line),
        );
        lines.push(rest("screens lit: ", self.screens.len()));
        lines.extend(self.screens.iter().map(|screen| rest("  ", screen.told())));
        if let Some(main) = self.main {
            lines.push(rest("main screen: ", format!("place {main}")));
        }
        let captured = self.screens.iter().filter(|screen| screen.captured);
        let captured: Vec<String> = captured
            .filter_map(|screen| screen.place.map(|place| place.to_string()))
            .collect();
        if !captured.is_empty() {
            let places = format!("places {}", captured.join(", "));
            lines.push(rest("screens an app captures: ", places));
        }
        if self.captured_windows > 0 {
            lines.push(rest("windows an app captures: ", self.captured_windows));
        }
        lines.push(match &self.wayland {
            Some((name, clients)) => rest("wayland: ", format!("{name}, {clients} clients")),
            None => rest("wayland: ", "no socket; apps cannot connect"),
        });
        lines.extend(self.wm.as_ref().map(WmStatus::line));
        lines.extend(self.x11.as_ref().map(X11Status::line));
        lines.push(self.black_box_line());
        lines.push(self.main_loop_line());
        lines.extend(
            self.smoothness
                .lines()
                .into_iter()
                .map(|line| rest("", line)),
        );
        lines.push(rest("display errors: ", self.display_errors));
        if let Some((times, last)) = &self.started_over {
            let says = format!(
                "started over {times} times after a fault in what Bach keeps of them; last: {last}"
            );
            lines.push(Said::degraded("", says).line(About::Rest, "screens: "));
        }
        lines
    }

    fn card_line(&self) -> Line {
        let card = self.card.as_deref().unwrap_or("none; waiting for one");
        Said::well(card).line(About::Card, "graphics card: ")
    }

    fn other_card_lines(&self) -> impl Iterator<Item = Line> {
        self.other_cards.iter().map(|(card, other)| {
            let said = match other {
                OtherCard::Shows => Said::well(format!(
                    "{card}; shows on its monitors what the first one draws"
                )),
                OtherCard::StaysDark => Said::degraded(
                    format!("{card}; "),
                    "not used, so a monitor connected to it stays dark",
                ),
                OtherCard::Empty => {
                    Said::well(format!("{card}; not used, no monitor detected on it"))
                }
            };
            said.line(About::Card, "other graphics card: ")
        })
    }

    fn lock_lines(&self) -> Vec<Line> {
        let stands = |says: &str| lock::of_the_lock(OfTheLock::Stands, Said::well(says));
        let mut lines = match (&self.locker, self.lock) {
            (Some(locker), _) => locker.lines(),
            (None, Some(LockedBy::Bach)) => vec![stands(
                "locked by Bach; no lock program has taken it over yet",
            )],
            (None, Some(LockedBy::Program)) => vec![stands("locked by its lock program")],
            (None, Some(LockedBy::Left)) => vec![stands(
                "locked; its lock program went away, the next one takes over",
            )],
            (None, None) => {
                let why = self.does_not_lock.iter();
                why.map(|why| stands(&format!("open; {}", why.says())))
                    .collect()
            }
        };
        lines.extend(self.on_login.as_ref().map(OnLogin::line));
        let monitors = self.monitors_on_login.as_ref();
        lines.extend(monitors.and_then(OnLogin::line_on_monitors));
        lines
    }

    fn black_box_line(&self) -> Line {
        let said = match &self.black_box {
            Some((folder, 0)) => Said::well(folder),
            Some((folder, dropped)) => {
                Said::degraded(format!("{folder}; "), format!("{dropped} entries dropped"))
            }
            None => Said::degraded("", "none is kept"),
        };
        said.line(About::Rest, "black box: ")
    }

    fn main_loop_line(&self) -> Line {
        let said = match self.main_loop {
            Some((0, _)) => Said::well("watched"),
            Some((times, longest)) => Said::well(format!(
                "watched; it stood still for more than a second {times} times, {}.{} s at the longest",
                longest.as_secs(),
                longest.subsec_millis() / 100
            )),
            None => Said::degraded("", "nobody watches whether it still turns"),
        };
        said.line(About::Rest, "main loop: ")
    }
}

fn rest(label: &'static str, says: impl ToString) -> Line {
    Said::well(says.to_string()).line(About::Rest, label)
}

fn lid(places: &[u64]) -> Line {
    let places: Vec<String> = places
        .iter()
        .map(|place| format!("place {place}"))
        .collect();
    match places.is_empty() {
        true => rest("lid: ", "closed; it keeps no screen dark"),
        false => rest(
            "lid: ",
            format!(
                "closed; {} stays dark until it is opened",
                places.join(" and ")
            ),
        ),
    }
}

#[cfg(test)]
mod tests;

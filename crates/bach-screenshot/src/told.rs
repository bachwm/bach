use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use bach_kit::window::{ONE, in_dots};
use serde_json::Value;

use crate::pick::{Area, Window};

const GREETS: &str = "bach-control 1";
const ANSWERS_WITHIN: Duration = Duration::from_secs(1);
const LONGEST: u64 = 1 << 20;
pub const NO_ANSWER: &str = "Bach does not answer";
pub const TURNS: [&str; 4] = ["upright", "right", "upside-down", "left"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: u64,
    pub port: String,
    pub dots: (u32, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tablet {
    pub name: String,
    pub ratio: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub monitors: Vec<Monitor>,
    pub tablet: Option<Tablet>,
    pub quarters: usize,
    pub area: Option<(u64, Option<Area>)>,
}

pub struct Bach {
    socket: PathBuf,
    greets: String,
}

impl Bach {
    pub fn at(socket: PathBuf) -> Self {
        Self {
            socket,
            greets: GREETS.to_owned(),
        }
    }

    pub fn asked(&mut self, request: &str) -> Option<String> {
        let mut line = UnixStream::connect(&self.socket).ok()?;
        line.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
        line.set_write_timeout(Some(ANSWERS_WITHIN)).ok()?;
        let mut answers = BufReader::new(line.try_clone().ok()?);
        let mut says = |asked: &str| {
            line.write_all(format!("{asked}\n").as_bytes()).ok()?;
            let mut answer = String::new();
            let mut one = answers.by_ref().take(LONGEST);
            (one.read_line(&mut answer).ok()? > 0).then_some(answer)
        };
        let greeting = read(&says(&self.greets)?)?;
        let run = greeting.get("run")?.as_str()?;
        self.greets = format!("{GREETS} {run}");
        says(request)
    }
}

fn read(answer: &str) -> Option<Value> {
    serde_json::from_str(answer).ok()
}

fn area(told: &Value) -> Option<Area> {
    let part = |name: &str| told.get(name)?.as_f64();
    Some(Area {
        x: part("x")?,
        y: part("y")?,
        width: part("width")?,
        height: part("height")?,
    })
}

pub fn windows(answer: &str) -> Option<Vec<Window>> {
    let answer = read(answer)?;
    let windows = answer.get("windows")?.as_array()?.iter();
    let seen = windows.filter_map(|window| {
        Some(Window {
            area: area(window.get("seen")?)?,
            active: window.get("active").and_then(Value::as_bool) == Some(true),
        })
    });
    Some(seen.collect())
}

pub fn state(answer: &str) -> Option<State> {
    let answer = read(answer)?;
    let state = answer.get("state")?;
    let tablets = state.get("tablets")?;
    let monitor = |told: &Value| {
        let shows = told.get("shows")?;
        let side = |name: &str| {
            let dots = shows.get("mode")?.get(name)?.as_u64()?;
            in_dots(u32::try_from(dots).ok()?, ONE)
        };
        let (width, height) = (side("width")?, side("height")?);
        let on_its_side = matches!(shows.get("turned")?.as_str()?, "left" | "right");
        Some(Monitor {
            id: told.get("id")?.as_u64()?,
            port: told.get("port")?.as_str()?.to_owned(),
            dots: if on_its_side {
                (height, width)
            } else {
                (width, height)
            },
        })
    };
    let tablet = |told: &Value| {
        let side = |name: &str| told.get(name)?.as_f64();
        let sides = side("width_um").zip(side("height_um"));
        Some(Tablet {
            name: told.get("name")?.as_str()?.to_owned(),
            ratio: sides.map(|(width, height)| width / height),
        })
    };
    let monitors = state.get("monitors")?.as_array()?.iter();
    let turned = tablets.get("turned").and_then(Value::as_str);
    let chosen = tablets.get("area")?;
    Some(State {
        monitors: monitors.filter_map(monitor).collect(),
        tablet: tablets.get("all")?.as_array()?.first().and_then(tablet),
        quarters: TURNS
            .iter()
            .position(|turn| Some(*turn) == turned)
            .unwrap_or_default(),
        area: chosen
            .get("monitor")
            .and_then(Value::as_u64)
            .map(|monitor| {
                let part = chosen.get("part").and_then(area);
                (monitor, part)
            }),
    })
}

pub fn done(answer: Option<&str>) -> Result<(), String> {
    let answer = answer.and_then(read).unwrap_or_default();
    if answer.get("done").is_some() {
        return Ok(());
    }
    let refused = answer.get("refused");
    let why = refused.and_then(|refused| refused.get("text")?.as_str());
    Err(why.unwrap_or(NO_ANSWER).to_owned())
}

#[cfg(test)]
mod tests;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::pick::{Area, Window};

const GREETS: &str = "bach-control 1";
const ANSWERS_WITHIN: Duration = Duration::from_secs(1);
const LONGEST: u64 = 1 << 20;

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
    pub area: Option<(u64, Option<Area>)>,
}

pub fn asked(socket: &Path, request: &str) -> Option<String> {
    let mut line = UnixStream::connect(socket).ok()?;
    line.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
    line.set_write_timeout(Some(ANSWERS_WITHIN)).ok()?;
    let mut answers = BufReader::new(line.try_clone().ok()?);
    let mut says = |asked: &str| {
        line.write_all(format!("{asked}\n").as_bytes()).ok()?;
        let mut answer = String::new();
        let mut one = answers.by_ref().take(LONGEST);
        (one.read_line(&mut answer).ok()? > 0).then_some(answer)
    };
    says(GREETS)?;
    says(request)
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
        let side = |name: &str| u32::try_from(shows.get("mode")?.get(name)?.as_u64()?).ok();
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
    let chosen = tablets.get("area")?;
    Some(State {
        monitors: monitors.filter_map(monitor).collect(),
        tablet: tablets.get("all")?.as_array()?.first().and_then(tablet),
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
    let answer = answer.and_then(read).ok_or("Bach does not answer")?;
    let refused = answer.get("refused");
    let why = refused.map(|why| why.get("text").and_then(Value::as_str));
    match why {
        None => Ok(()),
        Some(why) => Err(why.unwrap_or("Bach refused the drawing area").to_owned()),
    }
}

#[cfg(test)]
mod tests;

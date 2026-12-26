use serde_json::Value;

use bach_signs::inside::Names;
use bach_signs::{App, Sign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn holds(&self, (x, y): (f64, f64)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: u64,
    pub workspace: u64,
    pub area: Area,
    pub focused: bool,
    pub urgent: bool,
    pub floating: bool,
    pub covers: bool,
    pub stack: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tenant {
    pub id: u64,
    pub workspace: u64,
    pub app: String,
    pub title: String,
    pub process: Option<u32>,
    pub runs: Vec<Names>,
    pub sign: Sign,
    pub spot: Area,
    pub focused: bool,
    pub urgent: bool,
    pub floating: bool,
}

impl Tenant {
    pub fn known(&self) -> App<'_> {
        App {
            app: &self.app,
            title: &self.title,
            runs: &self.runs,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub number: u64,
    pub name: Option<String>,
    pub monitor: Option<u64>,
    pub shown: bool,
    pub focused: bool,
    pub urgent: bool,
    pub scrolls: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub index: u64,
    pub area: Area,
    pub free: Area,
    pub workspace: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub windows: Vec<Window>,
    pub tenants: Vec<Tenant>,
    pub workspaces: Vec<Workspace>,
    pub monitors: Vec<Monitor>,
}

pub type Shades = [[u8; 4]; 2];

impl Told {
    pub fn read(line: &str) -> Option<Told> {
        let told: Value = serde_json::from_str(line).ok()?;
        let list = |name| told.get(name).and_then(Value::as_array);
        Some(Told {
            windows: list("windows")?.iter().filter_map(window).collect(),
            tenants: list("windows")?.iter().filter_map(tenant).collect(),
            workspaces: list("workspaces")
                .into_iter()
                .flatten()
                .filter_map(workspace)
                .collect(),
            monitors: (0..)
                .zip(list("monitors")?)
                .filter_map(|(index, value)| monitor(index, value))
                .collect(),
        })
    }
}

fn is(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool) == Some(true)
}

fn window(value: &Value) -> Option<Window> {
    Some(Window {
        id: value.get("id")?.as_u64()?,
        workspace: value.get("workspace")?.as_u64()?,
        area: area(value.get("rect")?)?,
        focused: is(value, "focused"),
        urgent: is(value, "urgent"),
        floating: is(value, "floating"),
        covers: is(value, "fullscreen") || is(value, "maximized"),
        stack: value.get("stack").and_then(Value::as_u64).unwrap_or(0),
    })
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_string)
}

fn tenant(value: &Value) -> Option<Tenant> {
    if value.get("behind").is_some_and(|front| !front.is_null()) {
        return None;
    }
    Some(Tenant {
        id: value.get("id")?.as_u64()?,
        workspace: value.get("workspace")?.as_u64()?,
        app: text(value, "app_id").unwrap_or_default(),
        title: text(value, "title").unwrap_or_default(),
        process: value
            .get("process")
            .and_then(Value::as_u64)
            .and_then(|process| process.try_into().ok()),
        runs: Vec::new(),
        sign: Sign::default(),
        spot: area(value.get("spot")?)?,
        focused: is(value, "focused"),
        urgent: is(value, "urgent"),
        floating: is(value, "floating"),
    })
}

fn workspace(value: &Value) -> Option<Workspace> {
    Some(Workspace {
        number: value.get("number")?.as_u64()?,
        name: text(value, "given_name").filter(|name| !name.is_empty()),
        monitor: value.get("monitor_index").and_then(Value::as_u64),
        shown: is(value, "shown"),
        focused: is(value, "focused"),
        urgent: is(value, "urgent"),
        scrolls: text(value, "layout").is_some_and(|layout| layout == "scrolling"),
    })
}

fn monitor(index: u64, value: &Value) -> Option<Monitor> {
    if is(value, "held") {
        return None;
    }
    Some(Monitor {
        index,
        area: area(value.get("rect")?)?,
        free: area(value.get("free")?)?,
        workspace: value.get("workspace")?.as_u64()?,
    })
}

fn area(value: &Value) -> Option<Area> {
    let side = |name| value.get(name)?.as_f64();
    Some(Area {
        x: side("x")?,
        y: side("y")?,
        width: side("width")?,
        height: side("height")?,
    })
}

pub fn shades(line: &str) -> Option<Shades> {
    let told: Value = serde_json::from_str(line).ok()?;
    let border = told.get("border")?;
    let shade = |name| colour(border.get(name)?.as_str()?);
    Some([shade("focused")?, shade("focused_to")?])
}

fn colour(written: &str) -> Option<[u8; 4]> {
    let digits = written.strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some((number << 8 | 0xff).to_be_bytes()),
        8 => Some(number.to_be_bytes()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;

use bach_status::Status;

use crate::json::Json;
use crate::look::{BOLD, COMMAND, FAINT, Look, WARN};
use crate::{doctor, shown};

const FEWEST_COLUMNS: usize = 12;
const MOST_ROWS: i64 = 20;
const LEAST_WIDE: i64 = 5;
const LEAST_HIGH: i64 = 3;
const FARTHEST: i64 = 10_000_000;
const LARGEST_MODE: i64 = 65_535;
const HUNDRED: i64 = 100;
const LIT: &str = "lit";
const QUIET: [&str; 5] = [
    "away",
    "lid closed",
    "screens off",
    "switched off",
    "unplugged",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Area {
    fn wide(&self) -> i64 {
        self.right - self.left
    }

    fn high(&self) -> i64 {
        self.bottom - self.top
    }

    fn overlaps(&self, other: &Area) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

struct Monitor {
    id: Option<i64>,
    place: Option<i64>,
    name: String,
    standing: String,
    why: Option<String>,
    on_trial: bool,
    is_main: bool,
    details: Vec<String>,
    mirrors: Option<i64>,
    area: Option<Area>,
}

impl Monitor {
    fn read(told: &Json, main: Option<i64>) -> Option<Monitor> {
        let text = |name: &str| told.get(name).and_then(Json::text).map(shown);
        let number = |name: &str| match told.get(name)? {
            Json::Number(number) => Some(Some(*number)),
            Json::Other => Some(None),
            _ => None,
        };
        let shows = match told.get("shows")? {
            Json::Other => None,
            shows => Some(readable(shows)?),
        };
        let settings = told.get("settings").map(Json::list).unwrap_or_default();
        let name = text("name")?;
        let id = number("id")?;
        Some(Monitor {
            id,
            place: number("place")?,
            name: text("given").unwrap_or(name),
            standing: text("standing")?,
            why: text("why"),
            on_trial: settings
                .iter()
                .any(|setting| setting.get("from").and_then(Json::text) == Some("trial")),
            is_main: main.is_some() && id == main,
            details: shows.map(details).unwrap_or_default(),
            mirrors: shows.and_then(|shows| shows.get("mirrors")?.number()),
            area: shows.and_then(area),
        })
    }

    fn number(&self) -> String {
        self.place
            .map_or_else(|| "-".to_string(), |place| place.to_string())
    }

    fn is_lit(&self) -> bool {
        self.standing == LIT
    }

    fn colour(&self) -> &'static str {
        match (self.on_trial, self.is_lit()) {
            (true, _) => WARN,
            (false, true) => COMMAND,
            (false, false) => FAINT,
        }
    }

    fn parts(&self) -> Vec<String> {
        let standing = (!self.is_lit()).then(|| self.standing.clone());
        let trial = self.on_trial.then(|| "on trial".to_string());
        let main = self.is_main.then(|| "main".to_string());
        let parts = standing.into_iter().chain(trial).chain(main);
        parts.chain(self.details.iter().cloned()).collect()
    }

    fn told(&self, look: &Look, all: &[Monitor]) -> String {
        let mut says = self.parts();
        if let Some(copied) = self.mirrors {
            let copied = all.iter().find(|other| other.id == Some(copied));
            let copied = copied.map_or_else(|| "another monitor".to_string(), Monitor::number);
            says.insert(0, format!("shows the picture of {copied}"));
        }
        let mut says = says.join(" · ");
        if !self.is_lit()
            && let Some(why) = &self.why
        {
            says.push_str(&format!(": {why}"));
        }
        let number = self.number();
        let indent = number.chars().count().saturating_add(3);
        let quiet = self.is_lit() || QUIET.contains(&self.standing.as_str());
        let mark = if quiet {
            " ".to_string()
        } else {
            look.paint(WARN, "!")
        };
        let first = format!("{mark} {} ", look.paint(BOLD, &number));
        let name = if self.name.is_empty() {
            "a monitor without a name"
        } else {
            &self.name
        };
        look.block(&first, indent, &format!("{name}: {says}"), None)
    }
}

fn readable(shows: &Json) -> Option<&Json> {
    let mode = shows.get("mode")?;
    let wanted = [
        mode.get("width"),
        mode.get("height"),
        shows.get("scale_percent"),
        shows.get("x"),
        shows.get("y"),
    ];
    let read = |value: Option<&Json>| value.and_then(Json::number).is_some();
    wanted.into_iter().all(read).then_some(shows)
}

fn details(shows: &Json) -> Vec<String> {
    let mut details = Vec::new();
    let number = |of: Option<&Json>, name: &str| of?.get(name)?.number();
    let mode = shows.get("mode");
    if let (Some(width), Some(height)) = (number(mode, "width"), number(mode, "height")) {
        details.push(format!("{width}×{height}"));
    }
    if let Some(rate) = number(mode, "mhz").and_then(hertz) {
        details.push(rate);
    }
    let scale = number(Some(shows), "scale_percent");
    if let Some(scale) = scale.filter(|scale| *scale != HUNDRED) {
        details.push(format!("scale {}", hundredths(scale)));
    }
    let turned = shows.get("turned").and_then(Json::text);
    match turned {
        None | Some("upright") => {}
        Some("upside-down") => details.push("upside down".to_string()),
        Some(turned) => details.push(format!("turned {}", shown(turned))),
    }
    if shows.get("flipped").and_then(Json::truth) == Some(true) {
        details.push("flipped".to_string());
    }
    details
}

fn hertz(millihertz: i64) -> Option<String> {
    (millihertz > 0).then(|| format!("{} Hz", hundredths(millihertz.saturating_add(5) / 10)))
}

fn hundredths(number: i64) -> String {
    let text = format!("{}.{:02}", number / HUNDRED, (number % HUNDRED).abs());
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn area(shows: &Json) -> Option<Area> {
    let number = |of: &Json, name: &str| of.get(name)?.number();
    let mode = shows.get("mode")?;
    let scale = number(shows, "scale_percent").filter(|scale| (1..=10_000).contains(scale))?;
    let side = |name: &str| {
        let pixels = number(mode, name).filter(|side| (1..=LARGEST_MODE).contains(side))?;
        Some(((pixels * HUNDRED + scale / 2) / scale).max(1))
    };
    let corner =
        |name: &str| number(shows, name).filter(|corner| (-FARTHEST..=FARTHEST).contains(corner));
    let (mut wide, mut high) = (side("width")?, side("height")?);
    let turned = shows.get("turned").and_then(Json::text);
    if matches!(turned, Some("left" | "right")) {
        std::mem::swap(&mut wide, &mut high);
    }
    let (left, top) = (corner("x")?, corner("y")?);
    Some(Area {
        left,
        top,
        right: left + wide,
        bottom: top + high,
    })
}

fn joined(own: i64, end: i64, starts: impl Iterator<Item = i64>) -> i64 {
    let close = (end - own) / HUNDRED + 1;
    let gap = |start: &i64| (start - end).abs();
    starts
        .filter(|start| *start > own && gap(start) <= close)
        .min_by_key(gap)
        .unwrap_or(end)
}

fn touching(areas: &[Area]) -> Vec<Area> {
    let touch = |area: &Area| Area {
        right: joined(area.left, area.right, areas.iter().map(|a| a.left)),
        bottom: joined(area.top, area.bottom, areas.iter().map(|a| a.top)),
        ..*area
    };
    areas.iter().map(touch).collect()
}

struct Words {
    lines: Vec<(String, String)>,
    find_room: bool,
    fit_for_a_box: bool,
}

struct Boxed<'a> {
    monitor: &'a Monitor,
    cells: Area,
}

impl Boxed<'_> {
    fn room(&self) -> usize {
        usize::try_from(self.cells.wide() - 4).unwrap_or(0)
    }

    fn words(&self) -> Words {
        let (room, number) = (self.room(), self.monitor.number());
        let (mut find_room, mut fit_for_a_box) = (true, true);
        let left = room.saturating_sub(number.chars().count().saturating_add(2));
        let name = &self.monitor.name;
        let name = if name.is_empty() {
            String::new()
        } else if !name.chars().all(is_one_cell) {
            fit_for_a_box = false;
            String::new()
        } else if left < 2 {
            find_room = false;
            String::new()
        } else if name.chars().count() > left {
            find_room = false;
            let cut: String = name.chars().take(left - 1).collect();
            format!("  {}…", cut.trim_end())
        } else {
            format!("  {name}")
        };
        let mut lines = vec![(number, name)];
        let mut line = String::new();
        for part in self.monitor.parts() {
            let (used, long) = (line.chars().count(), part.chars().count());
            if !part.chars().all(is_one_cell) {
                fit_for_a_box = false;
            } else if long > room {
                find_room = false;
            } else if used == 0 {
                line = part;
            } else if used.saturating_add(long).saturating_add(3) <= room {
                line = format!("{line} · {part}");
            } else {
                lines.push((String::new(), std::mem::replace(&mut line, part)));
            }
        }
        if !line.is_empty() {
            lines.push((String::new(), line));
        }
        let rows = usize::try_from(self.cells.high() - 2).unwrap_or(0);
        find_room &= lines.len() <= rows;
        lines.truncate(rows);
        Words {
            lines,
            find_room,
            fit_for_a_box,
        }
    }

    fn is_told_whole(&self) -> bool {
        let words = self.words();
        words.find_room && words.fit_for_a_box
    }
}

fn is_one_cell(letter: char) -> bool {
    matches!(letter, ' '..='~' | '\u{a1}'..='\u{ac}' | '\u{ae}'..='\u{2ff}'
        | '\u{370}'..='\u{482}' | '\u{48a}'..='\u{52f}')
}

fn cells(areas: &[Area], columns: i64) -> Option<Vec<Area>> {
    let left = areas.iter().map(|area| area.left).min()?;
    let top = areas.iter().map(|area| area.top).min()?;
    let wide = areas.iter().map(|area| area.right).max()? - left;
    let column = |x: i64| ((x - left) * columns + wide / 2) / wide;
    let row = |y: i64| ((y - top) * columns + wide) / (wide * 2);
    let cells: Vec<Area> = areas
        .iter()
        .map(|area| Area {
            left: column(area.left),
            top: row(area.top),
            right: column(area.right),
            bottom: row(area.bottom),
        })
        .collect();
    let fit = cells.iter().enumerate().all(|(at, one)| {
        one.wide() >= LEAST_WIDE
            && one.high() >= LEAST_HIGH
            && one.bottom <= MOST_ROWS
            && !cells.iter().skip(at + 1).any(|other| one.overlaps(other))
    });
    fit.then_some(cells)
}

fn boxes<'a>(monitors: &'a [Monitor], width: usize) -> Vec<Boxed<'a>> {
    let (shown, areas): (Vec<&Monitor>, Vec<Area>) = monitors
        .iter()
        .filter(|monitor| monitor.mirrors.is_none())
        .filter_map(|monitor| Some((monitor, monitor.area?)))
        .unzip();
    let areas = touching(&areas);
    let mut best = Vec::new();
    for columns in FEWEST_COLUMNS..=width {
        let Some(cells) = i64::try_from(columns)
            .ok()
            .and_then(|columns| cells(&areas, columns))
        else {
            continue;
        };
        let boxes = shown.iter().zip(cells);
        let boxes: Vec<Boxed> = boxes
            .map(|(monitor, cells)| Boxed { monitor, cells })
            .collect();
        if boxes
            .iter()
            .any(|one| one.monitor.number().len() > one.room())
        {
            continue;
        }
        best = boxes;
        if best.iter().all(|one| one.words().find_room) {
            break;
        }
    }
    best
}

type Cell = (char, &'static str);

struct Canvas(Vec<Vec<Cell>>);

impl Canvas {
    fn new(boxes: &[Boxed]) -> Canvas {
        let end = |side: fn(&Area) -> i64| {
            let end = boxes.iter().map(|one| side(&one.cells)).max();
            end.and_then(|end| usize::try_from(end).ok()).unwrap_or(0)
        };
        let row = vec![(' ', ""); end(|cells| cells.right)];
        Canvas(vec![row; end(|cells| cells.bottom)])
    }

    fn write(&mut self, x: i64, y: i64, text: &str, colour: &'static str) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let row = self.0.get_mut(y).into_iter().flatten().skip(x);
        for (cell, letter) in row.zip(text.chars()) {
            *cell = (letter, colour);
        }
    }

    fn draw(&mut self, one: &Boxed) {
        let Area {
            left,
            top,
            right,
            bottom,
        } = one.cells;
        let colour = one.monitor.colour();
        let line = "─".repeat(usize::try_from(one.cells.wide() - 2).unwrap_or(0));
        self.write(left, top, &format!("┌{line}┐"), colour);
        self.write(left, bottom - 1, &format!("└{line}┘"), colour);
        for y in top + 1..bottom - 1 {
            self.write(left, y, "│", colour);
            self.write(right - 1, y, "│", colour);
        }
        for (y, (number, text)) in (top + 1..).zip(one.words().lines) {
            let after = i64::try_from(number.chars().count()).unwrap_or(0);
            self.write(left + 2, y, &number, BOLD);
            let colour = if number.is_empty() { FAINT } else { "" };
            self.write(left + 2 + after, y, &text, colour);
        }
    }

    fn text(&self, look: &Look) -> String {
        let mut text = String::new();
        for row in &self.0 {
            let end = row.iter().rposition(|(letter, _)| *letter != ' ');
            let row = row.get(..end.map_or(0, |end| end + 1)).unwrap_or_default();
            for run in row.chunk_by(|one, next| one.1 == next.1) {
                let letters: String = run.iter().map(|(letter, _)| letter).collect();
                let colour = run.first().map_or("", |(_, colour)| colour);
                if colour.is_empty() {
                    text.push_str(&letters);
                } else {
                    text.push_str(&look.paint(colour, &letters));
                }
            }
            text.push('\n');
        }
        text
    }
}

fn map(look: &Look, state: &Json) -> Option<String> {
    let state = state.get("state")?;
    let Json::List(monitors) = state.get("monitors")? else {
        return None;
    };
    let main = state.get("main").and_then(|main| main.get("id")?.number());
    let read = |told| Monitor::read(told, main);
    let monitors: Vec<Monitor> = monitors.iter().map(read).collect::<Option<_>>()?;
    let boxes = boxes(&monitors, look.width);
    let mut canvas = Canvas::new(&boxes);
    for one in &boxes {
        canvas.draw(one);
    }
    let mut text = canvas.text(look);
    let is_told = |monitor: &Monitor| {
        let is_it = |one: &&Boxed| std::ptr::eq(one.monitor, monitor);
        let explained = monitor.is_lit() || monitor.why.is_none();
        explained && boxes.iter().find(is_it).is_some_and(Boxed::is_told_whole)
    };
    for monitor in monitors.iter().filter(|monitor| !is_told(monitor)) {
        text.push_str(&monitor.told(look, &monitors));
    }
    let more = state.get("more_monitors").and_then(Json::number);
    if let Some(more) = more.filter(|more| *more > 0) {
        text.push_str(&format!("  and {more} more\n"));
    }
    (!text.is_empty()).then_some(text)
}

fn numbers(look: &Look, status: &Status) -> String {
    let mut text = String::new();
    for told in status.lines() {
        let line = doctor::clean(&told.shown());
        match line.split_once(": ") {
            _ if let Some(colour) = doctor::colour_of(&told) => {
                text.push_str(&look.paint(colour, &line));
            }
            Some((name, says)) if !name.starts_with(' ') => {
                text.push_str(&format!(
                    "{} {says}",
                    look.paint(FAINT, &format!("{name}:"))
                ));
            }
            _ => text.push_str(&line),
        }
        text.push('\n');
    }
    text
}

pub fn drawn(look: &Look, state: &str, status: &Status) -> Option<String> {
    let map = map(look, &Json::read(state)?)?;
    Some(format!("\n{map}\n{}", numbers(look, status)))
}

#[cfg(test)]
mod tests;

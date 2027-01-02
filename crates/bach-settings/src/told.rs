use serde_json::Value;

const FARTHEST: i64 = 1_000_000;
const SHARE: i64 = 120;
const PERCENT: i64 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: String,
    pub text: String,
}

impl Refused {
    pub fn new(code: &str, text: &str) -> Self {
        Self {
            code: code.to_owned(),
            text: text.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub mhz: u32,
}

impl Mode {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Upright,
    Right,
    UpsideDown,
    Left,
}

impl Turn {
    pub const ALL: [Turn; 4] = [Turn::Upright, Turn::Right, Turn::UpsideDown, Turn::Left];

    pub fn word(self) -> &'static str {
        match self {
            Turn::Upright => "upright",
            Turn::Right => "right",
            Turn::UpsideDown => "upside-down",
            Turn::Left => "left",
        }
    }

    pub fn read(word: &str) -> Option<Turn> {
        Turn::ALL.into_iter().find(|turn| turn.word() == word)
    }

    pub fn lies(self) -> bool {
        matches!(self, Turn::Right | Turn::Left)
    }

    pub fn of(self, (x, y): (f32, f32)) -> (f32, f32) {
        match self {
            Turn::Upright => (x, y),
            Turn::Right => (-y, x),
            Turn::UpsideDown => (-x, -y),
            Turn::Left => (y, -x),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shows {
    pub mode: Mode,
    pub percent: u32,
    pub turn: Turn,
    pub x: i64,
    pub y: i64,
    pub mirrors: Option<u64>,
}

impl Shows {
    pub fn size(&self) -> (i64, i64) {
        on_the_desk(self.mode, self.percent, self.turn)
    }
}

pub fn on_the_desk(mode: Mode, percent: u32, turn: Turn) -> (i64, i64) {
    let by = (i64::from(percent) * SHARE / PERCENT).max(1);
    let scaled = |dots: u32| ((i64::from(dots) * 2 * SHARE + by) / (2 * by)).max(1);
    let (width, height) = (scaled(mode.width), scaled(mode.height));
    if turn.lies() {
        (height, width)
    } else {
        (width, height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Guess,
    File,
    Kept,
    Trial,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub kind: String,
    pub value: String,
    pub from: From,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: Option<u64>,
    pub place: Option<u64>,
    pub name: String,
    pub given: Option<String>,
    pub port: Option<String>,
    pub plugged: bool,
    pub standing: String,
    pub why: Option<String>,
    pub shows: Option<Shows>,
    pub modes: Vec<Mode>,
    pub settings: Vec<Setting>,
}

impl Monitor {
    pub fn setting(&self, kind: &str) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.kind == kind)
    }

    pub fn on_the_desk(&self) -> Option<Shows> {
        self.shows.filter(|shows| shows.mirrors.is_none())
    }

    pub fn is_off(&self) -> bool {
        self.shows.is_none() && self.standing == "switched off"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trial {
    pub number: u64,
    pub left_ms: u64,
    pub clock: u64,
    pub stands: bool,
    pub switches: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Main {
    pub id: u64,
    pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub saved: bool,
    pub fits: bool,
    pub monitors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    pub in_use: Option<String>,
    pub all: Vec<Profile>,
}

impl Profiles {
    pub fn used(&self) -> Option<&Profile> {
        let name = self.in_use.as_ref()?;
        self.all.iter().find(|profile| profile.name == *name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tablet {
    pub name: String,
    pub size: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawsOn {
    pub monitor: Option<u64>,
    pub name: String,
    pub part: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tablets {
    pub all: Vec<Tablet>,
    pub turn: Turn,
    pub area: Option<DrawsOn>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub monitors: Vec<Monitor>,
    pub more_monitors: u64,
    pub main: Option<Main>,
    pub trial: Option<Trial>,
    pub trouble: Option<String>,
    pub mistakes: u64,
    pub locked: bool,
    pub profiles: Option<Profiles>,
    pub tablets: Option<Tablets>,
}

impl State {
    pub fn read(line: &str) -> Option<State> {
        State::told(&serde_json::from_str(line).ok()?)
    }

    pub fn told(told: &Value) -> Option<State> {
        let state = told.get("state")?;
        let monitors = state.get("monitors")?.as_array()?;
        let settings = state.get("settings")?;
        Some(State {
            monitors: monitors.iter().map(monitor).collect::<Option<_>>()?,
            more_monitors: whole(state, "more_monitors")?,
            main: match state.get("main") {
                Some(told) if !told.is_null() => Some(main_screen(told)?),
                _ => None,
            },
            trial: or_null(state, "trial", trial)?,
            trouble: or_null(settings, "trouble", as_text)?,
            mistakes: whole(settings, "mistakes")?,
            locked: yes(state.get("session")?, "locked")?,
            profiles: match state.get("profiles") {
                Some(told) => Some(profiles(told)?),
                None => None,
            },
            tablets: match state.get("tablets") {
                Some(told) => Some(tablets(told)?),
                None => None,
            },
        })
    }

    pub fn plugged(&self) -> impl Iterator<Item = (u64, &Monitor)> {
        self.monitors
            .iter()
            .filter(|monitor| monitor.plugged)
            .filter_map(|monitor| Some((monitor.id?, monitor)))
    }

    pub fn monitor(&self, id: u64) -> Option<&Monitor> {
        self.plugged()
            .find(|(known, _)| *known == id)
            .map(|(_, monitor)| monitor)
    }

    pub fn monitor_mut(&mut self, id: u64) -> Option<&mut Monitor> {
        let mut monitors = self.monitors.iter_mut();
        monitors.find(|monitor| monitor.plugged && monitor.id == Some(id))
    }

    pub fn shows_mut(&mut self, id: u64) -> Option<&mut Shows> {
        self.monitor_mut(id)?.shows.as_mut()
    }

    pub fn is_copied(&self, id: u64) -> bool {
        self.plugged()
            .filter_map(|(_, monitor)| monitor.shows)
            .any(|shows| shows.mirrors == Some(id))
    }
}

fn or_null<T>(
    told: &Value,
    name: &str,
    read: impl FnOnce(&Value) -> Option<T>,
) -> Option<Option<T>> {
    match told.get(name)? {
        Value::Null => Some(None),
        told => read(told).map(Some),
    }
}

fn as_text(told: &Value) -> Option<String> {
    told.as_str().map(str::to_owned)
}

fn text(told: &Value, name: &str) -> Option<String> {
    as_text(told.get(name)?)
}

fn whole(told: &Value, name: &str) -> Option<u64> {
    told.get(name)?.as_u64()
}

fn small(told: &Value, name: &str) -> Option<u32> {
    u32::try_from(whole(told, name)?).ok()
}

fn yes(told: &Value, name: &str) -> Option<bool> {
    told.get(name)?.as_bool()
}

fn main_screen(told: &Value) -> Option<Main> {
    Some(Main {
        id: whole(told, "id")?,
        chosen: yes(told, "chosen")?,
    })
}

fn mode(told: &Value) -> Option<Mode> {
    Some(Mode {
        width: small(told, "width")?,
        height: small(told, "height")?,
        mhz: small(told, "mhz")?,
    })
}

fn shows(told: &Value) -> Option<Shows> {
    let along = |name: &str| {
        let at = told.get(name)?.as_i64()?;
        Some(at.clamp(-FARTHEST, FARTHEST))
    };
    Some(Shows {
        mode: mode(told.get("mode")?)?,
        percent: small(told, "scale_percent")?,
        turn: Turn::read(told.get("turned")?.as_str()?).unwrap_or(Turn::Upright),
        x: along("x")?,
        y: along("y")?,
        mirrors: or_null(told, "mirrors", Value::as_u64)?,
    })
}

fn setting(told: &Value) -> Option<Setting> {
    Some(Setting {
        kind: text(told, "setting")?,
        value: text(told, "value")?,
        from: match told.get("from")?.as_str()? {
            "guess" => From::Guess,
            "file" => From::File,
            "kept" => From::Kept,
            "trial" => From::Trial,
            _ => From::Unknown,
        },
    })
}

fn monitor(told: &Value) -> Option<Monitor> {
    let list = |name: &str| told.get(name)?.as_array();
    Some(Monitor {
        id: or_null(told, "id", Value::as_u64)?,
        place: or_null(told, "place", Value::as_u64)?,
        name: text(told, "name")?,
        given: or_null(told, "given", as_text)?,
        port: or_null(told, "port", as_text)?,
        plugged: yes(told, "plugged")?,
        standing: text(told, "standing")?,
        why: or_null(told, "why", as_text)?,
        shows: or_null(told, "shows", shows)?,
        modes: list("modes")?.iter().map(mode).collect::<Option<_>>()?,
        settings: list("settings")?
            .iter()
            .map(setting)
            .collect::<Option<_>>()?,
    })
}

fn trial(told: &Value) -> Option<Trial> {
    Some(Trial {
        number: whole(told, "number")?,
        left_ms: whole(told, "left_ms")?,
        clock: whole(told, "clock")?,
        stands: yes(told, "stands")?,
        switches: told.get("switches").is_some_and(|told| !told.is_null()),
    })
}

fn profile(told: &Value) -> Option<Profile> {
    let monitors = told.get("monitors")?.as_array()?;
    Some(Profile {
        name: text(told, "name")?,
        saved: told.get("from")?.as_str()? == "saved",
        fits: yes(told, "fits")?,
        monitors: monitors.iter().map(as_text).collect::<Option<_>>()?,
    })
}

fn profiles(told: &Value) -> Option<Profiles> {
    let all = told.get("all")?.as_array()?;
    Some(Profiles {
        in_use: or_null(told, "in_use", as_text)?,
        all: all.iter().map(profile).collect::<Option<_>>()?,
    })
}

fn tablet(told: &Value) -> Option<Tablet> {
    Some(Tablet {
        name: text(told, "name")?,
        size: small(told, "width_um").zip(small(told, "height_um")),
    })
}

fn draws_on(told: &Value) -> Option<DrawsOn> {
    Some(DrawsOn {
        monitor: or_null(told, "monitor", Value::as_u64)?,
        name: text(told, "name")?,
        part: !told.get("part")?.is_null(),
    })
}

fn tablets(told: &Value) -> Option<Tablets> {
    let all = told.get("all")?.as_array()?;
    let turned = told.get("turned").and_then(Value::as_str);
    Some(Tablets {
        all: all.iter().map(tablet).collect::<Option<_>>()?,
        turn: turned.and_then(Turn::read).unwrap_or(Turn::Upright),
        area: or_null(told, "area", draws_on)?,
    })
}

#[cfg(test)]
pub mod tests;

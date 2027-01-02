use crate::desk::{self, Stand, Way};
use crate::told::{From, Main, Mode, Monitor, Setting, Shows, State, Turn, on_the_desk};

pub const PERCENTS: [u32; 9] = [100, 125, 150, 175, 200, 225, 250, 275, 300];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Mode(Mode),
    Percent(u32),
    Turn(Turn),
    Mirror(Option<u64>),
    Lit(bool),
    Move(Way),
    Main,
    Drop { x: i64, y: i64, snap: i64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub saw: Option<u64>,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub lines: Vec<String>,
    pub desk: Vec<Stand>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub lines: Vec<String>,
    desk: Vec<Stand>,
}

fn parts(line: &str) -> Option<(u64, &str, &str)> {
    let (id, setting) = line.strip_prefix("monitor ")?.split_once(' ')?;
    let (kind, value) = setting.split_once(' ')?;
    Some((id.parse().ok()?, kind, value))
}

fn replaces(new: &str, old: &str) -> bool {
    let (Some((id, kind, _)), Some((other, known, _))) = (parts(new), parts(old)) else {
        return false;
    };
    kind == known && (id == other || kind == "main")
}

fn is_so(state: &State, line: &str) -> bool {
    let Some((id, kind, value)) = parts(line) else {
        return false;
    };
    let Some(monitor) = state.monitor(id) else {
        return false;
    };
    let shows = |is: &dyn Fn(Shows) -> bool| match monitor.shows {
        Some(shows) => is(shows),
        None => monitor.setting(kind).is_some_and(|set| set.value == value),
    };
    match kind {
        "mode" => shows(&|shows| mode_written(shows.mode) == value),
        "scale" => shows(&|shows| scale_written(shows.percent) == value),
        "turned" => shows(&|shows| shows.turn.word() == value),
        "mirror" if value == "none" && !wants_its_own(monitor) => false,
        "mirror" => shows(&|shows| shows.mirrors == value.parse().ok()),
        "screen" => monitor.is_off() == (value == "off"),
        "main" => state.main.is_some_and(|main| main.chosen && main.id == id),
        _ => false,
    }
}

impl Draft {
    pub fn with(&self, step: Step, told: &State) -> Option<Draft> {
        let stays = |line: &&String| !step.lines.iter().any(|new| replaces(new, line));
        let mut lines: Vec<String> = self.lines.iter().filter(stays).cloned().collect();
        lines.extend(step.lines);
        let stands = |id: u64| step.desk.iter().any(|one| one.id == id);
        lines.retain(|line| {
            let dark = parts(line).is_some_and(|(id, kind, _)| kind == "main" && !stands(id));
            !dark && !is_so(told, line)
        });
        let mut draft = Draft {
            lines,
            desk: step.desk,
        };
        let corners = |state: &State| -> Vec<(u64, i64, i64)> {
            let desk = desk(state);
            desk.iter().map(|one| (one.id, one.x, one.y)).collect()
        };
        let after = draft.over(told);
        let same = if is_placed(told) {
            desk(&after) == desk(told)
        } else {
            corners(&after) == corners(told)
        };
        if same {
            let moves = |line: &String| parts(line).is_some_and(|(_, kind, _)| kind == "position");
            draft.lines.retain(|line| !moves(line));
        }
        (!draft.lines.is_empty()).then_some(draft)
    }

    pub fn over(&self, told: &State) -> State {
        let mut state = told.clone();
        for (id, kind, value) in self.lines.iter().filter_map(|line| parts(line)) {
            let copied = value.parse().ok().filter(|_| kind == "mirror");
            let copied = copied.and_then(|copied| told.monitor(copied));
            if kind == "main" {
                state.main = Some(Main { id, chosen: true });
            }
            if let Some(monitor) = state.monitor_mut(id) {
                let value = copied.map_or(value, |copied| &copied.name).to_owned();
                monitor.settings.retain(|setting| setting.kind != kind);
                monitor.settings.push(Setting {
                    kind: kind.to_owned(),
                    value,
                    from: From::Trial,
                });
            }
        }
        for monitor in &mut state.monitors {
            wears_its_settings(monitor, &self.desk);
        }
        let copies: Vec<(u64, u64)> = state
            .plugged()
            .filter_map(|(id, _)| Some((id, copied_by(&state, id)?)))
            .collect();
        for (id, copied) in copies {
            if let Some(shows) = state.shows_mut(id) {
                shows.mirrors = Some(copied);
            }
        }
        for one in desk::in_the_corner(self.desk.clone()) {
            if let Some(shows) = state.shows_mut(one.id) {
                (shows.x, shows.y) = (one.x, one.y);
            }
        }
        state
    }
}

fn remembers_what_it_showed(monitor: &mut Monitor, shows: Shows) {
    for (kind, value) in [
        ("mode", mode_written(shows.mode)),
        ("scale", scale_written(shows.percent)),
        ("turned", shows.turn.word().to_owned()),
    ] {
        if monitor.setting(kind).is_none() {
            monitor.settings.push(Setting {
                kind: kind.to_owned(),
                value,
                from: From::Guess,
            });
        }
    }
}

fn wears_its_settings(monitor: &mut Monitor, desk: &[Stand]) {
    let drafted = |kind: &str| {
        let setting = monitor.setting(kind)?;
        (setting.from == From::Trial).then_some(setting.value.as_str())
    };
    let wants = wanted(monitor);
    let shows = match drafted("screen") {
        Some("off") => None,
        Some(_) => wants.map(|(mode, percent, turn)| {
            let stand = desk.iter().find(|one| Some(one.id) == monitor.id);
            let fits = |percent: &u32| {
                let size = on_the_desk(mode, *percent, turn);
                stand.is_some_and(|one| (one.width, one.height) == size)
            };
            let percent = percent.or_else(|| PERCENTS.into_iter().find(fits));
            Shows {
                mode,
                percent: percent.unwrap_or(100),
                turn,
                x: 0,
                y: 0,
                mirrors: None,
            }
        }),
        None => monitor.shows.map(|mut shows| {
            shows.mirrors = shows.mirrors.filter(|_| drafted("mirror").is_none());
            if let Some((mode, percent, turn)) = wants {
                if drafted("mode").is_some() {
                    shows.mode = mode;
                }
                if drafted("turned").is_some() {
                    shows.turn = turn;
                }
                if drafted("scale").is_some() {
                    shows.percent = percent.unwrap_or(shows.percent);
                }
            }
            shows
        }),
    };
    let standing = drafted("screen").map(|lit| if lit == "off" { "switched off" } else { "lit" });
    if let Some(before) = monitor.on_the_desk() {
        remembers_what_it_showed(monitor, before);
    }
    monitor.shows = shows;
    if let Some(standing) = standing {
        standing.clone_into(&mut monitor.standing);
    }
}

impl Change {
    pub fn written(&self) -> String {
        let saw = self
            .saw
            .map_or_else(|| "none".to_owned(), |saw| saw.to_string());
        let mut written = format!("change {saw}\n");
        for line in &self.lines {
            written.push_str(line);
            written.push('\n');
        }
        written.push_str("apply\n");
        written
    }
}

pub fn desk(state: &State) -> Vec<Stand> {
    state
        .plugged()
        .filter_map(|(id, monitor)| {
            let shows = monitor.on_the_desk()?;
            let (width, height) = shows.size();
            Some(Stand {
                id,
                x: shows.x,
                y: shows.y,
                width,
                height,
            })
        })
        .collect()
}

pub fn sizes(modes: &[Mode]) -> Vec<(u32, u32)> {
    let mut sizes = Vec::new();
    for mode in modes {
        if !sizes.contains(&mode.size()) {
            sizes.push(mode.size());
        }
    }
    let best = usize::from(!sizes.is_empty());
    if let Some(rest) = sizes.get_mut(best..) {
        rest.sort_by_key(|(width, height)| {
            std::cmp::Reverse((u64::from(*width) * u64::from(*height), *width))
        });
    }
    sizes
}

pub fn rates(modes: &[Mode], size: (u32, u32)) -> Vec<Mode> {
    let mut rates: Vec<Mode> = modes
        .iter()
        .filter(|mode| mode.size() == size)
        .copied()
        .collect();
    rates.sort_by_key(|mode| std::cmp::Reverse(mode.mhz));
    rates.dedup();
    rates
}

pub fn best_of(modes: &[Mode], size: (u32, u32)) -> Option<Mode> {
    modes
        .first()
        .filter(|best| best.size() == size)
        .copied()
        .or_else(|| rates(modes, size).first().copied())
}

pub fn may_go_dark(state: &State, id: u64) -> bool {
    let Some(monitor) = state.monitor(id) else {
        return false;
    };
    let others = desk(state).iter().any(|one| one.id != id);
    !state.is_copied(id) && (others || monitor.on_the_desk().is_none())
}

pub fn may_copy(state: &State, id: u64, copied: u64) -> bool {
    let stands = state
        .monitor(copied)
        .is_some_and(|monitor| monitor.on_the_desk().is_some());
    id != copied && stands && !state.is_copied(id)
}

fn rate(mhz: u32) -> String {
    let (whole, part) = (mhz / 1000, mhz % 1000);
    if part == 0 {
        return whole.to_string();
    }
    let part = format!("{part:03}");
    format!("{whole}.{}", part.trim_end_matches('0'))
}

fn is_placed(state: &State) -> bool {
    state
        .plugged()
        .any(|(_, monitor)| monitor.shows.is_some() && monitor.setting("position").is_some())
}

fn asked_place(monitor: &Monitor) -> Option<(i64, i64)> {
    let (x, y) = monitor.setting("position")?.value.split_once(' ')?;
    let along = |written: &str, name: &str| written.strip_prefix(name)?.parse::<i32>().ok();
    Some((along(x, "x=")?.into(), along(y, "y=")?.into()))
}

fn corner_asked(state: &State) -> Option<(i64, i64)> {
    let mut corners = desk(state).into_iter().filter_map(|one| {
        let (x, y) = asked_place(state.monitor(one.id)?)?;
        Some((x - one.x, y - one.y))
    });
    let first = corners.next()?;
    corners.all(|corner| corner == first).then_some(first)
}

fn places(state: &State, desk: impl IntoIterator<Item = Stand>) -> impl Iterator<Item = String> {
    let (left, top) = corner_asked(state).unwrap_or((0, 0));
    desk.into_iter().map(move |one| {
        let (x, y) = (one.x + left, one.y + top);
        format!("monitor {} position x={x} y={y}", one.id)
    })
}

fn wanted(monitor: &Monitor) -> Option<(Mode, Option<u32>, Turn)> {
    let value = |kind: &str| Some(monitor.setting(kind)?.value.as_str());
    let asked = value("mode").and_then(|mode| {
        let exact = |known: &&Mode| mode_written(**known) == mode;
        if let Some(exact) = monitor.modes.iter().find(exact) {
            return Some(*exact);
        }
        let size = mode.split_once('@').map_or(mode, |(size, _)| size);
        let (width, height) = size.split_once('x')?;
        let size = (width.parse().ok()?, height.parse().ok()?);
        best_of(&monitor.modes, size)
    });
    let mode = asked.or_else(|| monitor.modes.first().copied())?;
    let turn = value("turned")
        .and_then(Turn::read)
        .unwrap_or(Turn::Upright);
    let known = value("scale").and_then(|scale| {
        PERCENTS
            .into_iter()
            .find(|percent| scale_written(*percent) == scale)
    });
    Some((mode, known, turn))
}

fn sizes_it_may_have(monitor: &Monitor) -> Option<Vec<(i64, i64)>> {
    let (mode, known, turn) = wanted(monitor)?;
    let percents = known.map_or_else(|| PERCENTS.to_vec(), |known| vec![known]);
    Some(
        percents
            .into_iter()
            .map(|percent| on_the_desk(mode, percent, turn))
            .collect(),
    )
}

fn asks_to_copy(one: &Monitor, other: &Monitor) -> bool {
    one.setting("mirror").is_some_and(|mirror| {
        mirror.value == other.name || other.given.as_ref() == Some(&mirror.value)
    })
}

fn wants_its_own(monitor: &Monitor) -> bool {
    monitor
        .setting("mirror")
        .is_none_or(|mirror| mirror.value == "none")
}

fn copied_by(state: &State, id: u64) -> Option<u64> {
    let monitor = state.monitor(id)?;
    let mut others = state.plugged();
    let copied = others.find(|(other, copied)| {
        let stands = *other != id && copied.on_the_desk().is_some();
        stands && wants_its_own(copied) && asks_to_copy(monitor, copied)
    });
    copied.map(|(other, _)| other)
}

fn back_on_the_desk(state: &State, id: u64, may_be_copied: bool) -> Option<Vec<Stand>> {
    let monitor = state.monitor(id)?;
    let now = state
        .plugged()
        .filter(|(other, copy)| may_be_copied && *other != id && asks_to_copy(copy, monitor))
        .fold(desk(state), |desk, (copy, _)| desk::without(&desk, copy));
    let sizes = sizes_it_may_have(monitor)?;
    let stand = |(x, y): (i64, i64), (width, height): (i64, i64)| Stand {
        id,
        x,
        y,
        width,
        height,
    };
    let before = asked_place(monitor)
        .zip(corner_asked(state))
        .map(|((x, y), (left, top))| (x - left, y - top));
    if let Some(before) = before {
        for size in &sizes {
            let mut all = now.clone();
            all.push(stand(before, *size));
            if desk::is_sound(&all) {
                return Some(all);
            }
        }
        if let [size] = sizes.as_slice() {
            return Some(desk::with(&now, stand(before, *size)));
        }
    }
    let end = desk::at_the_end(&now).unwrap_or((0, 0));
    let mut all = now;
    all.push(stand(end, *sizes.first()?));
    Some(all)
}

fn mode_written(mode: Mode) -> String {
    format!("{}x{}@{}", mode.width, mode.height, rate(mode.mhz))
}

fn scale_written(percent: u32) -> String {
    rate(percent / 100 * 1000 + percent % 100 * 10)
}

pub fn change(state: &State, id: u64, wish: Wish) -> Option<Step> {
    let monitor = state.monitor(id)?;
    let shows = monitor.shows;
    let stands = monitor.on_the_desk();
    let now = desk(state);
    let of = |setting: String| format!("monitor {id} {setting}");
    let mut lines = Vec::new();
    let mut after = None;
    match wish {
        Wish::Mode(mode) => {
            if shows.is_some_and(|shows| shows.mode == mode) || !monitor.modes.contains(&mode) {
                return None;
            }
            lines.push(of(format!("mode {}", mode_written(mode))));
            after = stands
                .map(|shows| desk::resized(&now, id, on_the_desk(mode, shows.percent, shows.turn)));
        }
        Wish::Percent(percent) => {
            if shows?.percent == percent || !PERCENTS.contains(&percent) {
                return None;
            }
            lines.push(of(format!("scale {}", scale_written(percent))));
            after = stands
                .map(|shows| desk::resized(&now, id, on_the_desk(shows.mode, percent, shows.turn)));
        }
        Wish::Turn(turn) => {
            if shows?.turn == turn {
                return None;
            }
            lines.push(of(format!("turned {}", turn.word())));
            after = stands
                .map(|shows| desk::resized(&now, id, on_the_desk(shows.mode, shows.percent, turn)));
        }
        Wish::Mirror(None) => {
            shows?.mirrors?;
            lines.push(of("mirror none".to_owned()));
            after = back_on_the_desk(state, id, true);
        }
        Wish::Mirror(Some(copied)) => {
            let already = shows.is_some_and(|shows| shows.mirrors == Some(copied));
            if already || !may_copy(state, id, copied) {
                return None;
            }
            if monitor.is_off() {
                lines.push(of("screen on".to_owned()));
            }
            lines.push(of(format!("mirror {copied}")));
            after = stands.map(|_| desk::without(&now, id));
        }
        Wish::Lit(true) => {
            if !monitor.is_off() {
                return None;
            }
            lines.push(of("screen on".to_owned()));
            if copied_by(state, id).is_none() {
                after = back_on_the_desk(state, id, wants_its_own(monitor));
            }
        }
        Wish::Lit(false) => {
            if monitor.is_off() || !may_go_dark(state, id) {
                return None;
            }
            lines.push(of("screen off".to_owned()));
            after = stands.map(|_| desk::without(&now, id));
        }
        Wish::Main => {
            stands?;
            if state.main.is_none_or(|main| main.chosen && main.id == id) {
                return None;
            }
            lines.push(of("main yes".to_owned()));
        }
        Wish::Move(way) => {
            let moved = desk::moved(&now, id, way)?;
            lines.extend(places(state, moved.clone()));
            return Some(Step { lines, desk: moved });
        }
        Wish::Drop { x, y, snap } => {
            stands?;
            let after = desk::dropped(&now, id, (x, y), snap);
            if after == now {
                return None;
            }
            lines.extend(places(state, after.clone()));
            return Some(Step { lines, desk: after });
        }
    }
    let stand = after.clone().unwrap_or_else(|| now.clone());
    if let Some(after) = after.filter(|after| is_placed(state) && desk::is_sound(after)) {
        let gone: Vec<Stand> = now
            .into_iter()
            .filter(|one| after.iter().all(|stays| stays.id != one.id))
            .collect();
        lines.extend(places(state, after.into_iter().chain(gone)));
    }
    Some(Step { lines, desk: stand })
}

#[cfg(test)]
mod tests;

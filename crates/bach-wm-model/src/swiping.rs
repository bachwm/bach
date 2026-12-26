use std::collections::BTreeMap;
use std::time::Duration;

use crate::overview::CARD_SHARE;
use crate::strip::Strip;
use crate::{Layout, Motion, OutputId, Pace, Placement, WindowId, Wm};

pub const SWIPE_ACROSS: f64 = 300.0;
const DECIDES_AFTER: f64 = 10.0;
const LOOKS_BACK: Duration = Duration::from_millis(100);
const TURNS: f64 = 0.02;
const LOOKS_AHEAD: f64 = 0.15;
const ZOOM_LOOKS_AHEAD: f64 = 0.3;
pub(crate) const GIVES: i32 = 6;
const ROW_SHARE: f64 = 0.25;
const CARDS_SHARE: f64 = 0.5;
const ROW_LOOKS_AHEAD: f64 = 0.3;
const STEPS_MOST: usize = 32;
const LETS_GO: (u32, u32) = (300, 0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Held { beside: Option<u32>, by: i32 },
    LetGo { speed: i32, ms: u32, bounce: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Held,
    LetGo { speed: i32, ms: u32, bounce: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Workspaces,
    Row { focus: WindowId },
    Zoom,
    Cards,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Swipe {
    output: OutputId,
    from: u32,
    zooms: bool,
    way: Option<(Way, f64)>,
    gone: f64,
    steps: Vec<(Duration, f64)>,
}

impl Eq for Swipe {}

impl Swipe {
    fn speed_of(&self, seen: impl Fn(f64) -> f64) -> f64 {
        let Some((now, stands)) = self.steps.last().copied() else {
            return 0.0;
        };
        let (mut since, mut from) = (now, stands);
        for (at, step) in self.steps.iter().rev() {
            if now.saturating_sub(*at) > LOOKS_BACK {
                break;
            }
            let (run, back) = (stands - from, from - step);
            if run.abs() >= TURNS && back * run.signum() <= -TURNS {
                break;
            }
            if run.abs() < TURNS || back * run.signum() >= 0.0 {
                (since, from) = (*at, *step);
            }
        }
        let passed = now.saturating_sub(since).as_secs_f64();
        if passed > 0.0 {
            (seen(stands) - seen(from)) / passed
        } else {
            0.0
        }
    }
}

fn along(gone: f64, share: f64, strip: &Strip) -> f64 {
    gone * share * f64::from(strip.wide())
}

pub(crate) fn lets_go(pace: Option<Pace>) -> (u32, u32) {
    match pace {
        Some(Pace::Spring { ms, bounce }) => (ms, bounce),
        _ => LETS_GO,
    }
}

pub(crate) fn units(of: f64) -> i32 {
    of.round().clamp(-1e6, 1e6) as i32
}

impl Wm {
    pub fn swipe_began(&mut self) {
        self.swipe_ends();
        if self.settings.workspace_swipe.is_some() {
            self.takes_a_swipe(false);
        }
    }

    pub fn overview_swipe_began(&mut self) {
        self.swipe_ends();
        if self.settings.overview_swipe.is_some() {
            self.takes_a_swipe(true);
        }
    }

    fn takes_a_swipe(&mut self, zooms: bool) {
        if self.drag.is_some() || self.is_switching() || self.is_pressed() {
            return;
        }
        let output = self.lit();
        let shown = output.and_then(|id| Some((id, self.outputs.get(&id)?.shown?)));
        self.swipe = shown.map(|(output, from)| Swipe {
            output,
            from,
            zooms,
            way: None,
            gone: 0.0,
            steps: Vec::new(),
        });
    }

    pub fn swipe_passed(&mut self, after: Duration, dx: f64, dy: f64) {
        self.swipe_goes_on();
        let Some(swipe) = &self.swipe else {
            return;
        };
        let (from, zooms, way) = (swipe.from, swipe.zooms, swipe.way);
        let up_or_down = match (zooms, self.is_open()) {
            (true, _) => Way::Zoom,
            (false, true) => Way::Cards,
            (false, false) => Way::Workspaces,
        };
        let (way, start) = match way {
            Some(way) => way,
            None if dx.abs().max(dy.abs()) < DECIDES_AFTER => return,
            None if dy.abs() >= dx.abs() => (up_or_down, DECIDES_AFTER.copysign(dy)),
            None if zooms => return self.swipe_ends(),
            None => match self.row_in_view(from) {
                Some(focus) => (Way::Row { focus }, DECIDES_AFTER.copysign(dx)),
                None => return self.swipe_ends(),
            },
        };
        let Some(swipe) = &mut self.swipe else {
            return;
        };
        let went = match way {
            Way::Row { .. } => dx,
            Way::Workspaces | Way::Zoom | Way::Cards => dy,
        };
        swipe.way = Some((way, start));
        swipe.gone = (start - went) / SWIPE_ACROSS;
        if swipe.steps.len() >= STEPS_MOST {
            swipe.steps.remove(0);
        }
        swipe.steps.push((after, swipe.gone));
    }

    pub fn swipe_ended(&mut self, cancelled: bool) {
        self.swipe_goes_on();
        let Some(swipe) = self.swipe.clone() else {
            return;
        };
        match swipe.way {
            Some((Way::Row { focus }, _)) => {
                return self.row_is_let_go(&swipe, focus, cancelled);
            }
            Some((Way::Zoom, _)) => return self.zoom_is_let_go(&swipe, cancelled),
            Some((Way::Cards, _)) => return self.cards_are_let_go(&swipe, cancelled),
            Some((Way::Workspaces, _)) | None => {}
        }
        let speed = swipe.speed_of(|gone| gone);
        let next = self.beside_the_swipe().filter(|_| !cancelled);
        let ahead = (swipe.gone + speed * LOOKS_AHEAD) * swipe.gone.signum();
        let next = next.filter(|_| ahead >= 0.5);
        let height = self.height_of(swipe.output);
        self.swipe = None;
        self.thrown = Some((swipe.output, units(speed * height)));
        if let Some(number) = next {
            self.led(false, |wm| wm.workspace_requested(number));
        }
    }

    pub(crate) fn swipe_ends(&mut self) {
        if let Some(swipe) = self.swipe.take() {
            let still = (swipe.output, 0);
            match swipe.way {
                Some((Way::Row { .. }, _)) => {
                    self.row_thrown.get_or_insert(still);
                }
                Some((Way::Zoom, _)) => {
                    self.overview.thrown.get_or_insert(0);
                }
                Some((Way::Cards, _)) => {
                    self.overview.cards_thrown.get_or_insert(still);
                }
                Some((Way::Workspaces, _)) | None => {
                    self.thrown.get_or_insert(still);
                }
            }
        }
    }

    pub(crate) fn swipe_goes_on(&mut self) {
        let goes_on = |swipe: &Swipe| {
            let output = self.outputs.get(&swipe.output);
            let stands = output.is_some_and(|it| !it.held && it.shown == Some(swipe.from));
            let same = match swipe.way {
                Some((Way::Row { focus }, _)) => self.row_in_view(swipe.from) == Some(focus),
                _ => true,
            };
            let here = self.focused_output == Some(swipe.output);
            let zooms = matches!(swipe.way, Some((Way::Zoom, _)));
            (zooms || stands && same && here) && self.drag.is_none()
        };
        if !self.swipe.as_ref().is_some_and(goes_on) {
            self.swipe_ends();
        }
    }

    fn row_in_view(&self, number: u32) -> Option<WindowId> {
        let covers = self.windows.values().any(|window| {
            let whole = window.fullscreen || window.maximized;
            window.placed && window.workspace == number && whole
        });
        let scrolls = !covers && self.layout_of(number) == Layout::Scrolling;
        self.last_tiled(number, None).filter(|_| scrolls)
    }

    pub(crate) fn pulled_by(&self, number: u32, strip: &Strip) -> i32 {
        let swipe = self.swipe.as_ref().filter(|swipe| swipe.from == number);
        let row = |swipe: &&Swipe| matches!(swipe.way, Some((Way::Row { .. }, _)));
        swipe
            .filter(row)
            .map_or(0, |swipe| units(along(swipe.gone, self.row_share(), strip)))
    }

    fn row_share(&self) -> f64 {
        if self.is_open() {
            ROW_SHARE / CARD_SHARE
        } else {
            ROW_SHARE
        }
    }

    pub(crate) fn zoomed_by(&self) -> Option<f64> {
        let swipe = self.swipe.as_ref()?;
        matches!(swipe.way, Some((Way::Zoom, _))).then_some(swipe.gone)
    }

    pub(crate) fn cards_pulled(&self) -> Option<(OutputId, f64)> {
        let swipe = self.swipe.as_ref()?;
        let pulls = matches!(swipe.way, Some((Way::Cards, _)));
        let by = swipe.gone * CARDS_SHARE * self.height_of(swipe.output);
        (pulls && self.settings.motion == Motion::Full).then_some((swipe.output, by))
    }

    fn zoom_is_let_go(&mut self, swipe: &Swipe, cancelled: bool) {
        self.swipe = None;
        let stood = f64::from(u8::from(self.is_open()));
        let seen = |gone: f64| (stood + gone).clamp(0.0, 1.0);
        let speed = match cancelled {
            true => 0.0,
            false => swipe.speed_of(seen),
        };
        self.overview.thrown = Some(units(speed * 1000.0));
        let opens = seen(swipe.gone) + speed * ZOOM_LOOKS_AHEAD >= 0.5;
        match (self.is_open(), opens) {
            _ if cancelled => {}
            (false, true) => self.overview_opens(),
            (true, false) => self.overview_closes(),
            _ => {}
        }
    }

    fn cards_are_let_go(&mut self, swipe: &Swipe, cancelled: bool) {
        self.swipe = None;
        let whole = CARDS_SHARE * self.height_of(swipe.output);
        let speed = match cancelled {
            true => 0.0,
            false => swipe.speed_of(|gone| gone * whole),
        };
        self.overview.cards_thrown = Some((swipe.output, units(speed)));
        let numbers = self.column_on(swipe.output);
        let Some(at) = numbers.iter().position(|number| *number == swipe.from) else {
            return;
        };
        let ahead = swipe.gone * whole + speed * LOOKS_AHEAD;
        let steps = units(ahead / self.card_step(swipe.output));
        let last = i32::try_from(numbers.len().saturating_sub(1)).unwrap_or(i32::MAX);
        let to = i32::try_from(at).unwrap_or(last).saturating_add(steps);
        let to = usize::try_from(to.clamp(0, last)).unwrap_or(at);
        let next = numbers.get(to).copied();
        if let Some(next) = next.filter(|next| !cancelled && *next != swipe.from) {
            self.led(false, |wm| wm.workspace_requested(next));
        }
    }

    pub(crate) fn pulls_a_row(&self) -> bool {
        matches!(
            self.swipe.as_ref().and_then(|swipe| swipe.way),
            Some((Way::Row { .. }, _))
        )
    }

    pub(crate) fn row_waits(&self, number: u32) -> bool {
        let thrown = self.row_thrown.map(|(output, _)| output);
        let swipe = self.swipe.as_ref().filter(|swipe| swipe.from == number);
        let again = swipe.is_some_and(|swipe| thrown == Some(swipe.output));
        again && self.pulls_a_row() && self.settings.motion == Motion::Full
    }

    fn row_is_let_go(&mut self, swipe: &Swipe, focus: WindowId, cancelled: bool) {
        self.swipe = None;
        let Some((strip, eye)) = self.strip_at_rest(swipe.from) else {
            return;
        };
        let share = self.row_share();
        let seen = |gone| strip.pulled(eye.at, units(along(gone, share, &strip)));
        let speed = match cancelled {
            true => 0.0,
            false => swipe.speed_of(|gone| f64::from(seen(gone))),
        };
        let ahead = seen(swipe.gone).saturating_add(units(speed * ROW_LOOKS_AHEAD));
        let eye = strip.resting(strip.rests_near(ahead), focus);
        self.row_thrown = Some((swipe.output, units(speed)));
        if let Some(next) = eye.glanced.filter(|next| *next != focus) {
            if self.focused_window() == Some(focus) {
                self.remember_focus();
                self.passed = None;
                self.led(false, |wm| wm.focus(next, false));
            } else if let Some(workspace) = self.workspaces.get_mut(&swipe.from) {
                workspace.history.retain(|id| *id != next);
                let after = workspace.history.iter().position(|id| *id == focus);
                let at = after.map_or(0, |at| at.saturating_add(1));
                workspace.history.insert(at, next);
            }
        }
        if let Some(workspace) = self.workspaces.get_mut(&swipe.from) {
            workspace.eye = eye;
        }
    }

    pub(crate) fn height_of(&self, output: OutputId) -> f64 {
        let output = self.outputs.get(&output);
        output.map_or(0.0, |output| f64::from(output.rect.height))
    }

    fn beside_the_swipe(&self) -> Option<u32> {
        let swipe = self.swipe.as_ref()?;
        let on = |number: &u32| {
            let workspace = self.workspaces.get(number);
            workspace.is_some_and(|workspace| workspace.output == Some(swipe.output))
        };
        let mut numbers = self.workspaces.keys().copied().filter(on);
        if swipe.gone > 0.0 {
            numbers.find(|number| *number > swipe.from)
        } else if swipe.gone < 0.0 {
            numbers.rfind(|number| *number < swipe.from)
        } else {
            None
        }
    }

    fn held_by(&self) -> Option<(OutputId, View)> {
        let swipe = self.swipe.as_ref()?;
        let follows = matches!(swipe.way, Some((Way::Workspaces, _)));
        if !follows || self.settings.motion == Motion::Off {
            return None;
        }
        let beside = self.beside_the_swipe();
        let gone = swipe.gone.clamp(-1.0, 1.0);
        let gone = if beside.is_some() {
            gone
        } else {
            gone / f64::from(GIVES)
        };
        let by = units(gone * self.height_of(swipe.output));
        Some((swipe.output, View::Held { beside, by }))
    }

    pub(crate) fn beside_in_view(&self) -> Vec<(OutputId, u32)> {
        let beside = match self.held_by() {
            Some((output, View::Held { beside, .. })) => beside.map(|beside| (output, beside)),
            _ => None,
        };
        beside.into_iter().chain(self.on_cards()).collect()
    }

    pub(crate) fn placed_beside(&self) -> BTreeMap<WindowId, Placement> {
        let mut placements = BTreeMap::new();
        for (output, number) in self.beside_in_view() {
            self.place_on(output, number, &mut placements);
        }
        placements
    }

    pub(crate) fn stands_still(&self) -> Vec<WindowId> {
        let held = self.held_by().and(self.swipe.as_ref());
        held.map(|swipe| self.pinned_on(swipe.from, |_| true))
            .unwrap_or_default()
    }

    pub(crate) fn views(&mut self) -> (Vec<(OutputId, View)>, bool) {
        let sent = self.view_sent.map(|(output, _)| output);
        let thrown = self.thrown.take().filter(|(on, _)| sent == Some(*on));
        let held = self.held_by();
        let waits = thrown.is_some() && held.is_some();
        let held = held.filter(|_| !waits);
        let mut views = Vec::new();
        if let Some(output) = sent.filter(|id| self.outputs.contains_key(id))
            && held.is_none_or(|(on, _)| on != output)
        {
            let speed = thrown.map_or(0, |(_, speed)| speed);
            let (ms, bounce) = lets_go(self.settings.moving().workspace);
            views.push((output, View::LetGo { speed, ms, bounce }));
        }
        views.extend(held.filter(|_| self.view_sent != held));
        self.view_sent = held;
        (views, waits)
    }

    pub(crate) fn rows(&mut self) -> (Vec<(OutputId, Row)>, bool) {
        let thrown = self.row_thrown.take();
        let held = self.swipe.as_ref().filter(|_| self.pulls_a_row());
        let held = held.map(|swipe| swipe.output);
        if self.settings.motion != Motion::Full {
            return (Vec::new(), false);
        }
        let waits = thrown.is_some_and(|(on, _)| held == Some(on));
        let (ms, bounce) = lets_go(self.settings.moving().moves);
        let thrown = thrown.filter(|(on, _)| self.outputs.contains_key(on));
        let thrown = thrown.map(|(on, speed)| (on, Row::LetGo { speed, ms, bounce }));
        let held = held.filter(|_| !waits).map(|on| (on, Row::Held));
        (thrown.into_iter().chain(held).collect(), waits)
    }
}

#[cfg(test)]
mod tests;

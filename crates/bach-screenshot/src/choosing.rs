use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_kit::keys::{Keys, Pressed};
use bach_kit::look::{DARK, Faces, WHITE};
use bach_kit::window::{Dots, signed};
use bach_locale::Texts;
use tiny_skia::{Color, Pixmap};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

use crate::choice::{Choice, Chosen, Over};
use crate::draw::{AROUND, Canvas, Look, Stamp, label};
use crate::panel::{Panel, Press, Stands, Words};
use crate::pick::{Area, Mark};
use crate::program::Goes;
use crate::told::{self, Monitor, State, TURNS};
use crate::veil::Shows;

pub type Asks = Box<dyn FnMut(&str) -> Option<String>>;

const LOOKS_EVERY: Duration = Duration::from_secs(1);
const USUAL_RATIO: f64 = 1.6;
const MONITOR_KEY: char = 'm';
const ACTIVE_KEY: char = 'a';
const ROTATE_KEY: char = 'r';
const LABEL_OFF: f64 = 9.0;
const OUTLINE: f32 = 2.0;
const OUTLINE_SEEN: u8 = 190;
const HANDLE: f32 = 14.0;
const RING: f32 = 3.0;
const PEN: f32 = 16.0;
const PEN_ON_THE_TABLET: f32 = 8.0;
const YELLOW: [u8; 3] = [0xff, 0xd1, 0x66];

pub struct Choosing {
    asks: Asks,
    monitors: Vec<Option<Monitor>>,
    choice: Choice,
    panel: Option<Panel>,
    quarters: usize,
    pen: Option<(usize, Option<(f64, f64)>)>,
    under: Option<Press>,
    held: Option<Press>,
    changed: bool,
    ended: Option<Result<(), String>>,
    looks: Instant,
}

fn dot(look: &Look, side: f32, colour: [u8; 3], unit: f32) -> Option<Pixmap> {
    let whole = side + 2.0 * RING;
    let mut canvas = Canvas::new(whole, whole, unit, look.colours)?;
    canvas.coloured([0.0, 0.0, whole, whole], whole / 2.0, DARK);
    canvas.coloured([RING, RING, side, side], side / 2.0, colour);
    Some(canvas.done())
}

fn centred(picture: Pixmap, (x, y): (f64, f64), unit: f32) -> Stamp {
    let begins = |at: f64, long: u32| (at * f64::from(unit) - f64::from(long) / 2.0).round() as i32;
    Stamp {
        x: begins(x, picture.width()),
        y: begins(y, picture.height()),
        picture: Rc::new(picture),
    }
}

fn outline(dots: Dots, unit: f32) -> impl Iterator<Item = Stamp> {
    let edge = (OUTLINE * unit).round().max(1.0) as u32;
    let right = dots.x + dots.width.saturating_sub(edge);
    let bottom = dots.y + dots.height.saturating_sub(edge);
    let sides = [
        (dots.x, dots.y, dots.width, edge),
        (dots.x, bottom, dots.width, edge),
        (
            dots.x,
            dots.y + edge,
            edge,
            dots.height.saturating_sub(2 * edge),
        ),
        (
            right,
            dots.y + edge,
            edge,
            dots.height.saturating_sub(2 * edge),
        ),
    ];
    sides.into_iter().filter_map(|(x, y, width, height)| {
        let mut picture = Pixmap::new(width, height)?;
        let [red, green, blue] = WHITE;
        picture.fill(Color::from_rgba8(red, green, blue, OUTLINE_SEEN));
        Some(Stamp {
            picture: Rc::new(picture),
            x: signed(x),
            y: signed(y),
        })
    })
}

impl Choosing {
    pub fn new(
        mut asks: Asks,
        screens: &[(String, Area)],
        faces: &Faces,
        texts: &Texts,
    ) -> Result<Self, String> {
        let state = asks("state").and_then(|answer| told::state(&answer));
        let state = state.ok_or("Bach does not tell about its monitors and drawing tablets")?;
        let windows = asks("windows").and_then(|answer| told::windows(&answer));
        let known = |port: &String| {
            let mut monitors = state.monitors.iter();
            monitors.find(|monitor| monitor.port == *port).cloned()
        };
        let monitors: Vec<_> = screens.iter().map(|(port, _)| known(port)).collect();
        let areas = screens.iter().map(|(_, area)| *area).collect();
        let mut choosing = Self {
            asks,
            monitors,
            choice: Choice::new(
                areas,
                windows.unwrap_or_default(),
                USUAL_RATIO,
                Chosen::Active,
            ),
            panel: None,
            quarters: 0,
            pen: None,
            under: None,
            held: None,
            changed: false,
            ended: None,
            looks: Instant::now() + LOOKS_EVERY,
        };
        choosing.begins(&state, faces, texts);
        Ok(choosing)
    }

    fn begins(&mut self, state: &State, faces: &Faces, texts: &Texts) {
        self.panel = state.tablet.as_ref().map(|tablet| {
            let words = Words {
                name: tablet.name.clone(),
                active: texts.text("active-monitor"),
                rotate: texts.text("rotate"),
                save: texts.text("save"),
                hint: texts.text("drag-or-click"),
            };
            Panel::new(faces, words, texts.run_leftwards())
        });
        self.hears(state);
    }

    fn hears(&mut self, state: &State) {
        let ratio = state.tablet.as_ref().and_then(|tablet| tablet.ratio);
        let ratio = ratio.unwrap_or(USUAL_RATIO);
        let on_its_side = state.quarters % 2 == 1;
        let ratio = if on_its_side { 1.0 / ratio } else { ratio };
        self.quarters = state.quarters;
        self.choice.has_the_ratio(ratio);
        if let Some(panel) = &mut self.panel {
            panel.lies(ratio, state.quarters);
        }
        if let Some(chosen) = state.area.and_then(|area| self.told(area)) {
            self.choice.takes(chosen);
        }
    }

    fn told(&self, (id, part): (u64, Option<Area>)) -> Option<Chosen> {
        let has_it =
            |monitor: &Option<Monitor>| monitor.as_ref().is_some_and(|there| there.id == id);
        let screen = self.monitors.iter().position(has_it)?;
        let whole = self.choice.screen(screen)?;
        Some(part.map_or(Chosen::Monitor(screen), |part| {
            let area = Area {
                x: whole.x + part.x,
                y: whole.y + part.y,
                ..part
            };
            Chosen::Part(Mark { screen, area })
        }))
    }

    pub(crate) fn goes_on(&mut self, now: Instant, faces: &Faces, texts: &Texts) -> Goes {
        if self.ended.is_some() {
            return Goes::Over;
        }
        if !self.waits() {
            return Goes::On;
        }
        if now < self.looks {
            return Goes::Until(self.looks);
        }
        self.looks = now + LOOKS_EVERY;
        let state = (self.asks)("state").and_then(|answer| told::state(&answer));
        let Some(state) = state.filter(|state| state.tablet.is_some()) else {
            return Goes::Until(self.looks);
        };
        self.begins(&state, faces, texts);
        Goes::Until(now)
    }

    pub fn waits(&self) -> bool {
        self.panel.is_none()
    }

    pub fn ended(self) -> Result<(), String> {
        self.ended.unwrap_or(Ok(()))
    }

    pub fn standing(&self) -> usize {
        self.choice.standing()
    }

    pub fn screen(&self, index: usize) -> Option<Area> {
        self.choice.screen(index)
    }

    pub fn dots(&self, screen: usize) -> Option<(u32, u32)> {
        let monitor = self.monitors.get(screen)?.as_ref()?;
        Some(monitor.dots)
    }

    fn corner(&self, screen: usize) -> Option<(f64, f64)> {
        let panel = self.panel.as_ref()?;
        let here = self.choice.standing() == screen && !self.choice.is_dragged();
        let whole = self.choice.screen(screen).filter(|_| here)?;
        let shown = self.choice.shown().filter(|mark| mark.screen == screen);
        let taken = shown.map(|Mark { area, .. }| Area {
            x: area.x - whole.x,
            y: area.y - whole.y,
            ..area
        });
        Some(panel.corner((whole.width, whole.height), taken))
    }

    fn is_on_the_panel(&mut self, screen: usize, at: (f64, f64)) -> bool {
        let panel = self.panel.as_ref().filter(|_| !self.choice.is_pressed());
        let Some((panel, corner)) = panel.zip(self.corner(screen)) else {
            self.under = None;
            return false;
        };
        let at = (at.0 - corner.0, at.1 - corner.1);
        self.under = panel.at(at);
        panel.holds(at)
    }

    pub fn has_the_mouse(&mut self, screen: usize, at: (f64, f64)) -> Shape {
        if self.is_on_the_panel(screen, at) {
            self.choice.loses_the_mouse();
            return self.under.map_or(Shape::Default, |_| Shape::Pointer);
        }
        self.choice.moves(screen, at);
        match self.choice.over() {
            _ if self.waits() => Shape::Default,
            Over::Corner => Shape::NwseResize,
            Over::Area => Shape::Move,
            Over::Rest => Shape::Crosshair,
        }
    }

    pub fn loses_the_mouse(&mut self) {
        self.under = None;
        self.choice.loses_the_mouse();
    }

    pub fn presses(&mut self, screen: usize, at: (f64, f64)) {
        if self.waits() {
            return;
        }
        let on_it = self.is_on_the_panel(screen, at);
        self.held = self.under;
        if !on_it {
            self.choice.presses(screen, at);
        }
    }

    pub fn lets_go(&mut self) {
        let held = self.held.take();
        match held.filter(|_| held == self.under) {
            Some(Press::Active) => self.takes(Chosen::Active),
            Some(Press::Rotate) => self.rotates(),
            Some(Press::Save) => self.saves(),
            None if self.choice.lets_go() => self.tells(),
            None => {}
        }
    }

    pub fn is_hit(&mut self, keys: &mut Keys, code: u32) {
        let is_busy = self.waits() || self.choice.is_dragged();
        match (keys.pressed(code, |_| {}), keys.latin(code)) {
            (Pressed::Escape, _) => self.gives_up(),
            _ if is_busy => {}
            (Pressed::Enter, _) => self.saves(),
            (_, Some(MONITOR_KEY)) => self.takes(Chosen::Monitor(self.standing())),
            (_, Some(ACTIVE_KEY)) => self.takes(Chosen::Active),
            (_, Some(ROTATE_KEY)) => self.rotates(),
            _ => {}
        }
    }

    fn takes(&mut self, chosen: Chosen) {
        self.choice.takes(chosen);
        self.tells();
    }

    fn rotates(&mut self) {
        let next = TURNS.iter().cycle().nth(self.quarters + 1);
        let Some(next) = next.filter(|_| self.ended.is_none()) else {
            return;
        };
        self.changed = true;
        self.says(&format!("tablet turned {next}"));
        let state = (self.asks)("state").and_then(|answer| told::state(&answer));
        match state {
            Some(state) => self.hears(&state),
            None => _ = self.ended.get_or_insert(Err(told::NO_ANSWER.to_owned())),
        }
    }

    fn tells(&mut self) {
        let monitors = &self.monitors;
        let id = |screen: usize| Some(monitors.get(screen)?.as_ref()?.id);
        let request = self.choice.asks(id);
        if let Some(request) = request.filter(|_| self.ended.is_none()) {
            self.changed = true;
            self.says(&request);
        }
    }

    fn says(&mut self, request: &str) {
        let answer = (self.asks)(request);
        if let Err(why) = told::done(answer.as_deref()) {
            self.ended.get_or_insert(Err(why));
        }
    }

    fn saves(&mut self) {
        if self.ended.is_none() {
            self.says("tablet keep");
        }
        self.ended.get_or_insert(Ok(()));
    }

    pub fn gives_up(&mut self) {
        if self.changed {
            self.says("tablet revert");
        }
        self.ended.get_or_insert(Ok(()));
    }

    pub fn has_the_pen(&mut self, screen: Option<usize>) {
        self.choice.has_the_pen(screen);
        self.pen = screen.map(|screen| (screen, None));
    }

    pub fn moves_the_pen(&mut self, to: (f64, f64)) {
        if let Some((_, at)) = &mut self.pen {
            *at = Some(to);
        }
    }

    pub fn wanted(
        &mut self,
        screen: usize,
        (size, unit): ((u32, u32), f32),
        look: &Look,
        texts: &Texts,
    ) -> Shows {
        let mut stamps = Vec::new();
        let whole = self.choice.screen(screen).unwrap_or_default();
        let here = |mark: &Mark| mark.screen == screen;
        let dots = |mark: Mark| mark.area.dots(whole, size);
        let shown = self.choice.shown().filter(here).map(dots);
        let hovered = self.choice.hovered().filter(here).map(dots);
        stamps.extend(hovered.into_iter().flat_map(|dots| outline(dots, unit)));
        if let Some(shown) = shown {
            let name = match self.choice.chosen() {
                Chosen::Active => "active-monitor",
                Chosen::Monitor(_) => "whole-monitor",
                Chosen::Part(_) => "selected-area",
            };
            let off = signed((LABEL_OFF * f64::from(unit)).round() as u32);
            stamps.extend(label(look, &texts.text(name), unit).map(|picture| Stamp {
                picture: Rc::new(picture),
                x: signed(shown.x) + off,
                y: signed(shown.y) + off,
            }));
        }
        if let Chosen::Part(Mark { area, .. }) = self.choice.chosen() {
            let end = (
                area.x + area.width - whole.x,
                area.y + area.height - whole.y,
            );
            let handle = dot(look, HANDLE, WHITE, unit);
            stamps.extend(handle.map(|handle| centred(handle, end, unit)));
        }
        let pen = self.pen.and_then(|(on, at)| Some((on, at?)));
        let corner = self.corner(screen);
        if let Some((panel, corner)) = self.panel.as_mut().zip(corner) {
            let stands = Stands {
                active: self.choice.chosen() == Chosen::Active,
                under: self.under,
                unit,
            };
            let begins = |at: f64| ((at - f64::from(AROUND)) * f64::from(unit)).round() as i32;
            stamps.extend(panel.paint(look, stands).map(|picture| Stamp {
                picture,
                x: begins(corner.0),
                y: begins(corner.1),
            }));
            let share = pen.and_then(|(on, at)| self.choice.on_the_tablet(on, at));
            let small = share.zip(dot(look, PEN_ON_THE_TABLET, YELLOW, unit));
            stamps.extend(small.map(|(share, small)| {
                let (x, y) = panel.on_the_tablet(share);
                centred(small, (corner.0 + x, corner.1 + y), unit)
            }));
        }
        let pen = pen.filter(|(on, _)| *on == screen);
        let pen = pen.zip(dot(look, PEN, YELLOW, unit));
        stamps.extend(pen.map(|((_, at), pen)| centred(pen, at, unit)));
        Shows {
            mark: shown,
            stamps,
            drawn: 0,
        }
    }
}

#[cfg(test)]
mod tests;

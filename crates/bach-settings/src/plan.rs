use std::time::{Duration, Instant};

use bach_kit::look::{Face, Faces, LONGEST, steered};

use bach_theme::{Colours, Shade};

use crate::desk::{Stand, Way};
use crate::dialog::{About, Dialog};
use crate::page::{Line, List, PROFILES_SHOWN, Page, ROWS_SHOWN, Row, Spot, Tab, scrolling};
use crate::power::Setting;
use crate::told::{Monitor, State, Tablets, Turn};
use crate::words::{self, Speech};

pub const WIDE: (f32, f32) = (1316.0, 792.0);
pub const NARROW: (f32, f32) = (620.0, 1026.0);
const EDGE: f32 = 28.0;
const PICTURE_TOP: f32 = 71.0;
const PICTURE: f32 = 236.0;
const LARGEST_UNIT: f32 = 0.24;
const SCREEN_GAP: f32 = 6.0;
const ASIDE_TOP: f32 = 321.0;
const NAME_TOP: f32 = 379.0;
const ROWS_TOP: f32 = 445.0;
const ROW: f32 = 68.0;
const ROW_GAP: f32 = 10.0;
const TIGHT: f32 = 0.88;
const FIELD: f32 = 52.0;
const FIELD_WIDE: f32 = 220.0;
const BUTTON: f32 = 44.0;
const LIST_WIDE: f32 = 292.0;
const LIST_PAD: f32 = 6.0;
const LIST_STEP: f32 = 46.0;
const DIALOG: f32 = 460.0;
const DIALOG_PAD: f32 = 32.0;
const DIALOG_LINE: f32 = 22.0;
const DIALOG_REST: f32 = 206.0;
const TITLE_LINE: f32 = 32.0;
const TITLE_MIDDLE: f32 = 41.5;
const COUNTER: f32 = 80.0;
const TABS: [(&str, Tab); 4] = [
    ("displays", Tab::Displays),
    ("colours", Tab::Colours),
    ("power", Tab::Power),
    ("tablet", Tab::Tablet),
];
const TABS_NARROW: f32 = 292.0;
const TAB_TEXT: f32 = 22.0;
const TAB_GAP: f32 = 18.0;
const TAB: f32 = 48.0;
const PAGES: f32 = 216.0;
const PAGES_TOP: f32 = 80.0;
const DESKS_TOP: f32 = 88.0;
const HEADING: f32 = 38.0;
const COLUMN_WIDE: f32 = LIST_WIDE + 12.0;
const COLUMN_NARROW: f32 = 212.0;
const COLUMN_GAP: f32 = 8.0;
const COLUMN_HEAD: f32 = 44.0;
const COLUMN_STEP: f32 = FIELD + ROW_GAP;
const DESK_NAME: f32 = 34.0;
const DESK_GAP: f32 = 14.0;
const NOTE: f32 = 46.0;
const PROFILE_WIDE: f32 = 300.0;
const PROFILE_NARROW: f32 = 200.0;
const PROFILE_FIELD: f32 = 48.0;
const DRAFT_GAP: f32 = 8.0;
const CLOSE: f32 = PROFILE_FIELD;
const CLOSE_GAP: f32 = 10.0;
const PROFILES_TOP: f32 = 66.0;
const PROFILES_WIDE: f32 = 400.0;
const PROFILE_STEP: f32 = 60.0;
const DIVIDER: f32 = 13.0;
const WHOLE_TRIAL: f32 = 15_000.0;
const DEVICE: f32 = 166.0;
const DEVICE_PAD: f32 = 22.0;
const BODY: (f32, f32) = (196.0, 122.0);
const BODY_EDGE: f32 = 14.0;
const USUAL_RATIO: f32 = 1.6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn middle(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub fn inset(&self, by: f32) -> Self {
        Self::new(
            self.x + by,
            self.y + by,
            (self.width - 2.0 * by).max(1.0),
            (self.height - 2.0 * by).max(1.0),
        )
    }

    pub fn holds(&self, (x, y): (f32, f32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    White,
    Soft,
    Quiet,
    Mint,
    Dark,
    OnDanger,
    Troubled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Nothing,
    White(f32),
    Black(f32),
    Tag,
    Card,
    Chosen,
    Glow,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Nothing,
    Glow(f32),
    Focus,
    Dashed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Plate {
        area: Area,
        round: f32,
        fill: Fill,
        edge: Edge,
        shines: f32,
    },
    Screen {
        area: Area,
        chosen: bool,
        ghost: bool,
    },
    Desk {
        area: Area,
        colours: Colours,
        chosen: bool,
    },
    Text {
        text: String,
        at: (f32, f32),
        high: f32,
        ink: Ink,
        light: bool,
        side: Side,
        faint: bool,
    },
    Chevron {
        middle: (f32, f32),
        faint: bool,
    },
    Cross {
        middle: (f32, f32),
    },
    Arrow {
        middle: (f32, f32),
        turn: Turn,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub shapes: Vec<Shape>,
    pub spots: Vec<(Spot, Area)>,
    pub sheet: Option<Area>,
    pub unit: f32,
}

impl Plan {
    pub fn at(&self, place: (f32, f32)) -> Option<Spot> {
        let mut found = self.spots.iter().rev();
        found
            .find(|(_, area)| area.holds(place))
            .map(|(spot, _)| *spot)
    }

    pub fn order(&self) -> Vec<Spot> {
        let spots = self.spots.iter().map(|(spot, _)| *spot);
        let reached = |spot: &Spot| self.sheet.is_none() || *spot != Spot::Close;
        spots.filter(reached).collect()
    }

    pub fn area(&self, spot: Spot) -> Option<Area> {
        let mut found = self.spots.iter();
        found
            .find(|(known, _)| *known == spot)
            .map(|(_, area)| *area)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    pub board: (f32, f32),
    pub zoom: f32,
    pub left: f32,
    pub top: f32,
}

impl Fitted {
    pub fn new((width, height): (f32, f32)) -> Self {
        let zoom = |board: (f32, f32)| (width / board.0).min(height / board.1);
        let board = if zoom(WIDE).min(1.0) >= zoom(NARROW).min(1.0) {
            WIDE
        } else {
            NARROW
        };
        let zoom = zoom(board).clamp(f32::EPSILON, 1.0);
        Self {
            board,
            zoom,
            left: ((width - board.0 * zoom) / 2.0).max(0.0),
            top: ((height - board.1 * zoom) / 2.0).max(0.0),
        }
    }

    pub fn largest(room: Option<(u32, u32)>) -> (u32, u32) {
        let Some(room) = room else {
            return (WIDE.0 as u32, WIDE.1 as u32);
        };
        let fitted = Self::new((room.0 as f32, room.1 as f32));
        let side = |side: f32| (side * fitted.zoom).floor().max(1.0) as u32;
        (side(fitted.board.0), side(fitted.board.1))
    }

    pub fn on_the_board(&self, (x, y): (f64, f64)) -> (f32, f32) {
        let along = |at: f64, start: f32| (at as f32 - start) / self.zoom;
        (along(x, self.left), along(y, self.top))
    }
}

struct Planner<'a> {
    page: &'a Page,
    speech: &'a Speech,
    face: &'a Face,
    board: (f32, f32),
    wide: bool,
    shift: f32,
    now: Instant,
    mirrored: bool,
    plan: Plan,
}

pub fn plan(page: &Page, faces: &Faces, board: (f32, f32), now: Instant) -> Plan {
    let mut planner = Planner {
        page,
        speech: &page.speech,
        face: &faces.medium,
        board,
        wide: board == WIDE,
        shift: 0.0,
        now,
        mirrored: page.speech.texts.run_leftwards(),
        plan: Plan::default(),
    };
    if planner.wide {
        planner.pages();
    }
    match (page.tab, &page.state, &page.line) {
        (Tab::Colours, ..) => planner.colours(),
        (Tab::Power, ..) => planner.power(),
        (_, _, Line::Lost(why)) => {
            planner.says(why);
            planner.head();
        }
        (_, None, Line::Waiting) => planner.head(),
        (Tab::Tablet, Some(state), _) => planner.tablet(state),
        (_, Some(state), _) => planner.whole(state),
    }
    planner.focus();
    planner.plan
}

impl Planner<'_> {
    fn draw(&mut self, mut shape: Shape) {
        match &mut shape {
            Shape::Plate { area, .. } | Shape::Screen { area, .. } | Shape::Desk { area, .. } => {
                *area = self.placed(*area)
            }
            Shape::Chevron { middle, .. }
            | Shape::Cross { middle }
            | Shape::Arrow { middle, .. } => {
                middle.0 = self.across(middle.0);
            }
            Shape::Text { at, side, .. } => {
                at.0 = self.across(at.0);
                *side = match *side {
                    Side::Left if self.mirrored => Side::Right,
                    Side::Right if self.mirrored => Side::Left,
                    side => side,
                };
            }
        }
        self.plan.shapes.push(shape);
    }

    fn across(&self, x: f32) -> f32 {
        self.shift + if self.mirrored { self.board.0 - x } else { x }
    }

    fn placed(&self, area: Area) -> Area {
        let near = if self.mirrored { area.right() } else { area.x };
        Area {
            x: self.across(near),
            ..area
        }
    }

    fn as_it_is(&mut self, draws: impl FnOnce(&mut Self)) {
        let mirrored = std::mem::take(&mut self.mirrored);
        draws(self);
        self.mirrored = mirrored;
    }

    fn plate(&mut self, area: Area, round: f32, fill: Fill, edge: Edge) {
        self.draw(Shape::Plate {
            area,
            round,
            fill,
            edge,
            shines: 0.0,
        });
    }

    fn text(&mut self, text: &str, at: (f32, f32), high: f32, ink: Ink, side: Side) {
        self.words(text, at, high, ink, side, false);
    }

    fn words(&mut self, text: &str, at: (f32, f32), high: f32, ink: Ink, side: Side, faint: bool) {
        self.draw(Shape::Text {
            text: text.to_owned(),
            at,
            high,
            ink,
            light: false,
            side,
            faint,
        });
    }

    fn cut(&self, text: &str, high: f32, width: f32) -> String {
        if self.face.width(text, high) <= width {
            return text.to_owned();
        }
        self.face.broken(text, high, width.max(high), 1).join(" ")
    }

    fn in_full(&self, text: &str, high: f32, width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for letter in text.chars().take(LONGEST) {
            line.push(letter);
            if self.face.width(&line, high) <= width || line.chars().nth(1).is_none() {
                continue;
            }
            let lone = |at: usize| {
                let (before, after) = line.split_at(at);
                !before.ends_with(' ') && !after.get(1..).unwrap_or_default().starts_with(' ')
            };
            let ends = line.match_indices(' ').map(|(at, _)| at);
            let mut ends = ends.filter(|at| *at > 0 && at + 1 < line.len() && lone(*at));
            let end = ends
                .next_back()
                .map_or(line.len() - letter.len_utf8(), |at| at + 1);
            let rest = line.split_off(end);
            lines.push(std::mem::replace(&mut line, rest));
        }
        lines.push(line);
        steered(text, lines)
    }

    fn spot(&mut self, spot: Spot, area: Area) {
        self.plan.spots.push((spot, self.placed(area)));
    }

    fn inside(&self) -> f32 {
        self.board.0 - 2.0 * EDGE
    }

    fn says(&mut self, why: &str) {
        let lines = self.face.broken(why, 18.0, self.inside() - 40.0, 8);
        let mut y = self.board.1 / 2.0 - 14.0 * lines.len() as f32;
        for line in lines {
            let at = (self.board.0 / 2.0, y);
            self.text(&line, at, 18.0, Ink::Soft, Side::Middle);
            y += 28.0;
        }
    }

    fn whole(&mut self, state: &State) {
        if state.plugged().next().is_none() {
            self.says(&self.speech.text("no-screen"));
            self.head();
            return;
        }
        self.trouble(state);
        if self.page.draft.is_none() {
            self.profile(state);
        }
        self.head();
        self.as_it_is(|planner| planner.picture(state));
        self.asides(state);
        if let Some(monitor) = self.page.monitor() {
            self.name(state, monitor);
            self.settings(state, monitor);
        }
        if self.page.draft.is_some() {
            self.drafted();
        }
        if self.page.trial().is_some() {
            self.asks(state);
        } else if let Some(dialog) = &self.page.dialog {
            self.dialog(state, dialog);
        } else if let Some(list) = self.page.open {
            self.list(list);
        }
    }

    fn trouble(&mut self, state: &State) {
        let (text, ink) = match &self.page.trouble {
            Some(trouble) => (trouble.clone(), Ink::Troubled),
            None if self.page.draft.is_some() => (self.speech.text("not-yet"), Ink::Mint),
            None => match words::trouble(self.speech, state) {
                Some(trouble) => (trouble, Ink::Quiet),
                None => return,
            },
        };
        self.note(&text, ink);
    }

    fn note(&mut self, text: &str, ink: Ink) {
        let text = self.cut(text, 15.0, self.inside() - 8.0);
        let at = (EDGE + 4.0, self.board.1 - 22.5);
        self.text(&text, at, 15.0, ink, Side::Left);
    }

    fn beside_the_cross(&self) -> Area {
        let width = if self.wide {
            PROFILE_WIDE
        } else {
            PROFILE_NARROW
        };
        Area::new(
            self.board.0 - EDGE - CLOSE - CLOSE_GAP - width,
            TITLE_MIDDLE - PROFILE_FIELD / 2.0,
            width,
            PROFILE_FIELD,
        )
    }

    fn drafted(&mut self) {
        let both = self.beside_the_cross();
        let width = (both.width - DRAFT_GAP) / 2.0;
        let discard = Area { width, ..both };
        let apply = Area {
            x: both.right() - width,
            ..discard
        };
        let light = if self.page.under == Some(Spot::Discard) {
            0.12
        } else {
            0.08
        };
        for (area, name, spot, fill, ink) in [
            (
                discard,
                "cancel",
                Spot::Discard,
                Fill::White(light),
                Ink::White,
            ),
            (apply, "apply", Spot::Apply, Fill::Glow, Ink::Dark),
        ] {
            self.plate(area, 14.0, fill, Edge::Nothing);
            let label = self.cut(&self.speech.text(name), 16.0, width - 8.0);
            self.text(&label, area.middle(), 16.0, ink, Side::Middle);
            self.spot(spot, area);
        }
    }

    fn profile(&mut self, state: &State) {
        let Some(profiles) = &state.profiles else {
            return;
        };
        let area = self.beside_the_cross();
        if self.wide {
            let at = (area.x - 14.0, TITLE_MIDDLE);
            let label = self.speech.text("profile");
            self.text(&label, at, 15.0, Ink::Quiet, Side::Right);
        }
        let name = profiles.in_use.clone();
        let name = name.unwrap_or_else(|| words::automatic(self.speech, state));
        self.opener(area, List::Profiles, &name);
    }

    fn pages(&mut self) {
        let title = self.speech.text("settings");
        let at = (30.0, TITLE_MIDDLE);
        self.text(&title, at, 20.0, Ink::White, Side::Left);
        for (at, (name, tab)) in TABS.into_iter().enumerate() {
            let y = PAGES_TOP + at as f32 * (TAB + 4.0);
            let area = Area::new(14.0, y, PAGES - 28.0, TAB);
            let (spot, on) = (Spot::Tab(tab), self.page.tab == tab);
            let ink = if on {
                self.plate(area, 13.0, Fill::Chosen, Edge::Glow(1.5));
                Ink::White
            } else {
                if self.page.under == Some(spot) {
                    self.plate(area, 13.0, Fill::White(0.08), Edge::Nothing);
                }
                Ink::Soft
            };
            let (left, (_, y)) = (area.x + 16.0, area.middle());
            let label = self.speech.text(name);
            self.text(&label, (left, y), 16.0, ink, Side::Left);
            self.spot(spot, area);
        }
        let line = Area::new(PAGES - 1.0, 0.0, 1.0, self.board.1);
        self.plate(line, 0.0, Fill::White(0.09), Edge::Nothing);
        self.board.0 -= PAGES;
        self.shift = if self.mirrored { 0.0 } else { PAGES };
    }

    fn head(&mut self) {
        if self.wide {
            let named = TABS.into_iter().find(|(_, tab)| *tab == self.page.tab);
            let title = named.map_or_else(String::new, |(name, _)| self.speech.text(name));
            let at = (30.0, TITLE_MIDDLE);
            self.text(&title, at, 26.0, Ink::White, Side::Left);
        } else {
            self.tabs();
        }
        self.close();
    }

    fn tabs(&mut self) {
        let labels = TABS.map(|(name, _)| self.speech.text(name));
        let whole: f32 = labels
            .iter()
            .map(|label| self.face.width(label, TAB_TEXT))
            .sum();
        let room = TABS_NARROW - TAB_GAP * (TABS.len() - 1) as f32;
        let high = (TAB_TEXT * room / whole).min(TAB_TEXT);
        let mut x = 30.0;
        for ((_, tab), label) in TABS.into_iter().zip(labels) {
            let width = self.face.width(&label, high);
            let (spot, on) = (Spot::Tab(tab), self.page.tab == tab);
            let ink = if on || self.page.under == Some(spot) {
                Ink::White
            } else {
                Ink::Quiet
            };
            self.text(&label, (x, TITLE_MIDDLE), high, ink, Side::Left);
            if on {
                let line = Area::new(x, TITLE_MIDDLE + 19.0, width, 3.0);
                self.plate(line, 1.5, Fill::Glow, Edge::Nothing);
            }
            let top = TITLE_MIDDLE - TAB / 2.0;
            let around = TAB_GAP / 2.0 - 1.0;
            let area = Area::new(x - around, top, width + 2.0 * around, TAB);
            self.spot(spot, area);
            x += width + TAB_GAP;
        }
    }

    fn colours(&mut self) {
        let page = self.page;
        self.head();
        let (columns, gap, high) = if self.wide {
            (3, 20.0, 146.0)
        } else {
            (2, 16.0, 102.0)
        };
        let width = (self.inside() - gap * (columns - 1) as f32) / columns as f32;
        let step = high + DESK_NAME + DESK_GAP;
        for (at, (name, theme)) in page.worn.themes.iter().enumerate() {
            let (row, column) = (at / columns, at % columns);
            let left = EDGE + column as f32 * (width + gap);
            let area = Area::new(left, DESKS_TOP + row as f32 * step, width, high);
            let chosen = *name == page.worn.name;
            let colours = match page.worn.mode {
                Shade::Dark => theme.dark,
                Shade::Light => theme.light,
            };
            self.draw(Shape::Desk {
                area,
                colours,
                chosen,
            });
            let spot = Spot::Theme(name);
            let ink = if chosen || page.under == Some(spot) {
                Ink::White
            } else {
                Ink::Soft
            };
            let label = words::theme(name);
            let y = area.bottom() + 21.0;
            self.text(&label, (left + 4.0, y), 16.0, ink, Side::Left);
            let room = width - self.face.width(&label, 16.0) - 24.0;
            let about = self.speech.text(&format!("theme-{name}"));
            let about = self.cut(&about, 14.0, room);
            let right = (area.right() - 4.0, y);
            self.text(&about, right, 14.0, Ink::Mint, Side::Right);
            let whole = high + DESK_NAME;
            self.spot(
                spot,
                Area {
                    height: whole,
                    ..area
                },
            );
        }
        let below = |number: usize| Area {
            y: self.cell(number).y - ROWS_TOP,
            ..self.cell(number)
        };
        let (first, second) = (below(0), below(1));
        let top = self.board.1 - NOTE - second.bottom();
        let modes = [
            (
                "dark",
                Spot::Mode(Shade::Dark),
                page.worn.mode == Shade::Dark,
            ),
            (
                "light",
                Spot::Mode(Shade::Light),
                page.worn.mode == Shade::Light,
            ),
        ];
        let area = self.about("mode", "mode-does", first, top);
        self.segments(area.right() - 8.0, area.y + 8.0, &modes);
        self.about("lock-and-login", "always-dark", second, top);
        self.is_saved();
    }

    fn is_saved(&mut self) -> bool {
        let (note, ink) = match &self.page.saved {
            None => return false,
            Some(Ok(file)) => (self.speech.about("saved", "file", file), Ink::Quiet),
            Some(Err(why)) => (self.speech.about("not-saved", "why", why), Ink::Troubled),
        };
        self.note(&note, ink);
        true
    }

    fn about(&mut self, name: &str, does: &str, area: Area, top: f32) -> Area {
        let area = Area {
            y: area.y + top,
            ..area
        };
        self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
        self.says_of(area, name, (&self.speech.text(does), Ink::Quiet));
        area
    }

    fn says_of(&mut self, area: Area, name: &str, (below, ink): (&str, Ink)) {
        let (left, (_, y)) = (area.x + 20.0, area.middle());
        let label = self.speech.text(name);
        self.text(&label, (left, y - 10.0), 16.0, Ink::Soft, Side::Left);
        self.text(below, (left, y + 12.0), 13.0, ink, Side::Left);
    }

    fn power(&mut self) {
        let page = self.page;
        self.head();
        let mut top = self.switch();
        if !page.power.is_on() {
            top = self.is_off(top);
        }
        let mut opened = None;
        let pairs = page.power.pairs();
        if !pairs.is_empty() {
            opened = self.pairs(&pairs, top);
            top += COLUMN_HEAD + pairs.len() as f32 * COLUMN_STEP + ROW_GAP;
            if page.power.is_on() {
                let name = self.speech.text("battery-lid-and-button");
                let at = (EDGE + 4.0, top + 14.0);
                self.text(&name, at, 17.0, Ink::White, Side::Left);
                top += HEADING;
            }
        }
        let tight = if self.wide { 1.0 } else { TIGHT };
        for (at, setting) in page.power.ones().into_iter().enumerate() {
            let cell = self.cell(at);
            let area = Area {
                y: top + (cell.y - ROWS_TOP) * tight,
                height: cell.height * tight,
                ..cell
            };
            self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
            let (below, ink) = self.below(setting);
            self.says_of(area, &setting.called(), (&below, ink));
            opened = opened.or(self.choice(setting, field(area)));
        }
        if !self.is_saved() {
            let quiet = page
                .power
                .lacks()
                .then(|| self.speech.text("see-the-doctor"));
            match (&page.power.trouble, quiet) {
                (Some(trouble), _) => self.note(trouble, Ink::Troubled),
                (None, Some(quiet)) => self.note(&quiet, Ink::Quiet),
                (None, None) => {}
            }
        }
        if let (Some(list), Some(field)) = (page.open, opened) {
            let rows = page.rows(list);
            let y = field.y.min(self.board.1 - EDGE - high(rows.len()));
            self.offers(&rows, field.right(), y);
        }
    }

    fn pairs(&mut self, pairs: &[&[&'static Setting; 2]], top: f32) -> Option<Area> {
        let wide = if self.wide {
            COLUMN_WIDE
        } else {
            COLUMN_NARROW
        };
        let left = self.board.0 - EDGE - 2.0 * wide - COLUMN_GAP;
        let lefts = [left, left + wide + COLUMN_GAP];
        let height = COLUMN_HEAD + pairs.len() as f32 * COLUMN_STEP - 4.0;
        let charger = self.page.power.is_on_the_charger();
        for (x, name, now) in [
            (lefts[0], "column-battery", !charger),
            (lefts[1], "column-charger", charger),
        ] {
            let area = Area::new(x, top, wide, height);
            let at = (x + 24.0, top + 23.0);
            if now {
                self.plate(area, 20.0, Fill::Chosen, Edge::Glow(1.5));
                let name = self.speech.text(&format!("{name}-now"));
                self.text(&name, at, 16.0, Ink::Mint, Side::Left);
            } else {
                self.plate(area, 20.0, Fill::White(0.045), Edge::Nothing);
                self.text(&self.speech.text(name), at, 16.0, Ink::White, Side::Left);
            }
        }
        let mut opened = None;
        for (at, pair) in pairs.iter().enumerate() {
            let y = top + COLUMN_HEAD + at as f32 * COLUMN_STEP;
            let field = Area::new(0.0, y, wide - 12.0, FIELD);
            let lacks = |one: &&Setting| self.page.power.lacks_for(one);
            let spoken = pair.iter().copied().find(lacks).unwrap_or(pair[0]);
            self.label(spoken, field.middle().1, left - EDGE - 12.0);
            for (x, setting) in lefts.into_iter().zip(**pair) {
                let field = Area {
                    x: x + 6.0,
                    ..field
                };
                opened = opened.or(self.choice(setting, field));
            }
        }
        opened
    }

    fn label(&mut self, setting: &'static Setting, middle: f32, room: f32) {
        let (below, ink) = self.below(setting);
        let lacks = self.page.power.lacks_for(setting);
        let most = if self.wide || lacks { 2 } else { 0 };
        let mut lines = self.face.broken(&below, 13.0, room, 2);
        lines.truncate(most);
        let (x, y) = (EDGE + 4.0, middle - 9.0 * lines.len() as f32);
        let label = self.speech.text(&setting.called());
        self.text(&label, (x, y), 16.0, Ink::Soft, Side::Left);
        self.lines(&lines, (x, y + 21.0), (13.0, 16.0), ink);
    }

    fn below(&self, setting: &Setting) -> (String, Ink) {
        let power = &self.page.power;
        match power.why_not(setting) {
            Some(why) => (self.speech.text(why), Ink::Quiet),
            None if power.is_not_left(setting) => (self.speech.text("not-left"), Ink::Troubled),
            None => (self.speech.text(setting.does()), Ink::Quiet),
        }
    }

    fn choice(&mut self, setting: &'static Setting, area: Area) -> Option<Area> {
        let power = &self.page.power;
        let value = power.says(self.speech, setting, power.value(setting));
        let list = List::Power(setting);
        self.opener(area, list, &value);
        (self.page.open == Some(list)).then_some(area)
    }

    fn switch(&mut self) -> f32 {
        let on = self.page.power.is_on();
        let parts = [
            ("on", Spot::Manage(true), on),
            ("off", Spot::Manage(false), !on),
        ];
        let state = self.page.power.state(self.speech);
        if !self.wide {
            let area = Area::new(EDGE, DESKS_TOP, self.inside(), ROW);
            self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
            self.says_of(area, "manage", (&state, Ink::Quiet));
            self.segments(area.right() - 8.0, area.y + 8.0, &parts);
            return area.bottom() + ROW_GAP;
        }
        let right = self.board.0 - EDGE - CLOSE - CLOSE_GAP;
        let left = self.segments(right, TITLE_MIDDLE - FIELD / 2.0, &parts) - 14.0;
        let label = self.speech.text("manage");
        let at = (left, TITLE_MIDDLE);
        self.text(&label, at, 15.0, Ink::Soft, Side::Right);
        let title = self.face.width(&self.speech.text("power"), 26.0);
        let at = (30.0 + title + 16.0, TITLE_MIDDLE + 3.0);
        self.text(&state, at, 15.0, Ink::Quiet, Side::Left);
        DESKS_TOP
    }

    fn is_off(&mut self, top: f32) -> f32 {
        let what = if self.page.power.has_a_battery() {
            "off-on-a-laptop"
        } else {
            "off-elsewhere"
        };
        let what = self.speech.text(what);
        let lines = self.face.broken(&what, 15.0, self.inside() - 40.0, 3);
        let height = 60.0 + DIALOG_LINE * lines.len() as f32;
        let area = Area::new(EDGE, top, self.inside(), height);
        self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
        let (left, title) = (area.x + 20.0, self.speech.text("power-is-off"));
        let at = (left, area.y + 26.0);
        self.text(&title, at, 17.0, Ink::White, Side::Left);
        self.lines(
            &lines,
            (left, area.y + 54.0),
            (15.0, DIALOG_LINE),
            Ink::Quiet,
        );
        area.bottom() + 2.0 * ROW_GAP
    }

    fn tablet(&mut self, state: &State) {
        self.head();
        self.device(state.tablets.as_ref());
        let top = DESKS_TOP + DEVICE + ROW_GAP;
        let [area, turned, buttons] = [0.0, 1.0, 2.0].map(|at| {
            let y = top + at * (ROW + ROW_GAP);
            Area::new(EDGE, y, self.inside(), ROW)
        });
        self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
        let left = self.button(area, "select-on-screen", Spot::Select);
        let draws_on = words::drawing_area(self.speech, state);
        let draws_on = self.cut(&draws_on, 13.0, left - area.x - 32.0);
        self.says_of(area, "drawing-area", (&draws_on, Ink::Mint));
        self.about("rotation", "tablet-lies", turned, 0.0);
        let now = state.tablets.as_ref().map(|tablets| tablets.turn);
        let turns =
            Turn::ALL.map(|turn| (words::turn(turn), Spot::Rotate(turn), Some(turn) == now));
        self.segments(turned.right() - 8.0, turned.y + 8.0, &turns);
        self.about("tablet-buttons", "assign-shortcuts", buttons, 0.0);
        if let Some(trouble) = &self.page.trouble {
            self.note(trouble, Ink::Troubled);
        }
    }

    fn device(&mut self, tablets: Option<&Tablets>) {
        let all = tablets.map_or(&[][..], |tablets| &tablets.all);
        let area = Area::new(EDGE, DESKS_TOP, self.inside(), DEVICE);
        self.plate(area, DEVICE_PAD, Fill::White(0.045), Edge::Nothing);
        let left = area.x + DEVICE_PAD;
        let (x, y) = (left + BODY.0 / 2.0, area.middle().1);
        let size = all.first().and_then(|one| one.size);
        let ratio = size.map_or(USUAL_RATIO, |(width, height)| {
            (width as f32 / height.max(1) as f32).clamp(0.5, 2.0)
        });
        let turn = tablets.map_or(Turn::Upright, |tablets| tablets.turn);
        let lying = |width: f32, height: f32| {
            let (width, height) = if turn.lies() {
                let smaller = BODY.1 / BODY.0;
                (height * smaller, width * smaller)
            } else {
                (width, height)
            };
            Area::new(x - width / 2.0, y - height / 2.0, width, height)
        };
        let body = lying(BODY.0, BODY.1);
        self.plate(body, BODY_EDGE, Fill::White(0.07), Edge::Nothing);
        let [wide, high] = [BODY.0, BODY.1].map(|side| side - 2.0 * BODY_EDGE);
        let width = wide.min(high * ratio);
        let feels = lying(width, width / ratio);
        let (fill, edge) = if all.is_empty() {
            (Fill::Nothing, Edge::Dashed)
        } else {
            (Fill::Chosen, Edge::Glow(2.0))
        };
        self.plate(feels, 6.0, fill, edge);
        if !all.is_empty() {
            self.draw(Shape::Arrow {
                middle: (x, y),
                turn,
            });
        }
        let names: Vec<String> = all.iter().map(|one| one.name.clone()).collect();
        let text = |name| self.speech.text(name);
        let (title, below) = match (tablets, all, size) {
            (None, ..) => (text("bach-updated"), text("log-out-once")),
            (_, [], _) => (text("no-tablet"), text("unknown-tablet")),
            (_, [one], Some(size)) => (one.name.clone(), words::centimetres(self.speech, size)),
            _ => (self.speech.texts.list(&names), String::new()),
        };
        let left = left + BODY.0 + DEVICE_PAD;
        let room = area.right() - DEVICE_PAD - left;
        let title = self.face.broken(&title, 20.0, room, 2);
        let below = self.face.broken(&below, 15.0, room, 3);
        let whole = 27.0 * title.len() as f32 + DIALOG_LINE * below.len() as f32;
        let first = y - whole / 2.0 + 13.5;
        self.lines(&title, (left, first), (20.0, 27.0), Ink::White);
        let first = first + 27.0 * title.len() as f32;
        self.lines(&below, (left, first), (15.0, DIALOG_LINE), Ink::Quiet);
    }

    fn close(&mut self) {
        let area = Area::new(
            self.board.0 - EDGE - CLOSE,
            TITLE_MIDDLE - CLOSE / 2.0,
            CLOSE,
            CLOSE,
        );
        let light = if self.page.under == Some(Spot::Close) {
            0.12
        } else {
            0.08
        };
        self.plate(area, 14.0, Fill::White(light), Edge::Nothing);
        self.draw(Shape::Cross {
            middle: area.middle(),
        });
        self.spot(Spot::Close, area);
    }

    fn picture(&mut self, state: &State) {
        let page = self.page;
        let dragged = page.drag.as_ref().filter(|drag| drag.moving);
        let now = dragged.map_or_else(|| page.desk(), |drag| drag.desk.clone());
        let wide = now.iter().map(|one| one.x + one.width).max().unwrap_or(1);
        let tall = now.iter().map(|one| one.y + one.height).max().unwrap_or(1);
        let unit = (self.inside() / wide.max(1) as f32)
            .min(PICTURE / tall.max(1) as f32)
            .min(LARGEST_UNIT);
        self.plan.unit = unit;
        let left = (self.board.0 - wide as f32 * unit) / 2.0;
        let top = PICTURE_TOP + (PICTURE - tall as f32 * unit) / 2.0;
        let area = |one: &Stand| {
            Area::new(
                left + one.x as f32 * unit,
                top + one.y as f32 * unit,
                one.width as f32 * unit,
                one.height as f32 * unit,
            )
            .inset(SCREEN_GAP)
        };
        let lifted = dragged.map(|drag| drag.id);
        let before = self.plan.spots.len();
        for one in now.iter().filter(|one| Some(one.id) != lifted) {
            self.screen(state, one, area(one), false);
        }
        let leftwards = self.speech.texts.run_leftwards();
        let screens = self.plan.spots.get_mut(before..).unwrap_or_default();
        screens.sort_by(|(_, one), (_, other)| {
            let across = one.x.total_cmp(&other.x);
            let across = if leftwards { across.reverse() } else { across };
            across.then(one.y.total_cmp(&other.y))
        });
        let Some(drag) = dragged else { return };
        if let Some(one) = drag.desk.iter().find(|one| one.id == drag.id) {
            let mut area = area(one);
            area.x += drag.by.0 as f32;
            area.y += drag.by.1 as f32;
            let landed = page.lands(f64::from(unit)).unwrap_or_default();
            if let Some(spot) = landing(&drag.desk, &landed, drag.id) {
                let shadow = Area::new(
                    left + spot.0 as f32 * unit,
                    top + spot.1 as f32 * unit,
                    one.width as f32 * unit,
                    one.height as f32 * unit,
                );
                self.draw(Shape::Screen {
                    area: shadow.inset(SCREEN_GAP),
                    chosen: false,
                    ghost: true,
                });
            }
            self.screen(state, one, area, true);
        }
    }

    fn screen(&mut self, state: &State, one: &Stand, area: Area, lifted: bool) {
        let Some(monitor) = state.monitor(one.id) else {
            return;
        };
        self.draw(Shape::Screen {
            area,
            chosen: lifted || self.page.chosen == Some(one.id),
            ghost: false,
        });
        let room = area.width - 20.0;
        let title = match monitor.place {
            Some(place) => format!("{place} · {}", words::title(self.speech, state, monitor)),
            None => words::title(self.speech, state, monitor),
        };
        let (middle, _) = area.middle();
        let low = area.bottom();
        let shown = monitor.shows.map(|shows| shows.mode.size());
        let shown = shown.map(words::size).unwrap_or_default();
        if area.height >= 56.0 {
            let title = self.cut(&title, 15.0, room);
            self.text(&title, (middle, low - 38.0), 15.0, Ink::White, Side::Middle);
            let size = self.cut(&shown, 14.0, room);
            self.text(&size, (middle, low - 18.0), 14.0, Ink::White, Side::Middle);
        } else {
            let title = self.cut(&title, 13.0, room);
            self.text(&title, area.middle(), 13.0, Ink::White, Side::Middle);
        }
        let several = crate::asked::desk(state).len() > 1;
        if several && state.main.is_some_and(|main| main.id == one.id) && area.height >= 84.0 {
            let label = self.speech.text("main");
            let width = self.face.width(&label, 12.0) + 18.0;
            if width + 20.0 <= area.width {
                let pill = Area::new(area.x + 10.0, area.y + 10.0, width, 22.0);
                self.plate(pill, 11.0, Fill::Tag, Edge::Nothing);
                self.text(&label, pill.middle(), 12.0, Ink::Mint, Side::Middle);
            }
        }
        self.spot(Spot::Screen(one.id), area);
    }

    fn asides(&mut self, state: &State) {
        let aside: Vec<(u64, String)> = state
            .plugged()
            .filter(|(_, monitor)| monitor.on_the_desk().is_none())
            .map(|(id, monitor)| (id, words::aside(self.speech, state, monitor)))
            .collect();
        if aside.is_empty() {
            return;
        }
        let count = aside.len() as f32;
        let most = (self.inside() - 8.0 * (count - 1.0)) / count - 36.0;
        let pills: Vec<(u64, String, f32)> = aside
            .into_iter()
            .map(|(id, text)| {
                let text = self.cut(&text, 15.0, most);
                let width = self.face.width(&text, 15.0) + 36.0;
                (id, text, width)
            })
            .collect();
        let all = pills.iter().map(|(.., width)| width).sum::<f32>() + 8.0 * (count - 1.0);
        let mut x = (self.board.0 - all) / 2.0;
        for (id, text, width) in pills {
            let area = Area::new(x, ASIDE_TOP, width, BUTTON);
            if self.page.chosen == Some(id) {
                self.plate(area, 22.0, Fill::Chosen, Edge::Glow(1.5));
            } else {
                self.plate(area, 22.0, Fill::Black(0.35), Edge::Dashed);
            }
            self.text(&text, area.middle(), 15.0, Ink::White, Side::Middle);
            self.spot(Spot::Screen(id), area);
            x += width + 8.0;
        }
    }

    fn name(&mut self, state: &State, monitor: &Monitor) {
        let y = NAME_TOP + FIELD / 2.0;
        let right = self.board.0 - EDGE;
        let off = self.page.is_off();
        let power = [
            ("on", Spot::Lit(true), !off),
            ("off", Spot::Lit(false), off),
        ];
        let left = self.segments(right, NAME_TOP, &power);
        let room = left - EDGE - 24.0;
        let title = self.cut(&words::title(self.speech, state, monitor), 24.0, room);
        self.text(&title, (EDGE + 4.0, y), 24.0, Ink::White, Side::Left);
        let after = EDGE + 18.0 + self.face.width(&title, 24.0);
        let room = left - after - 20.0;
        if room > 60.0 {
            let details = self.cut(&words::details(self.speech, state, monitor), 15.0, room);
            self.text(&details, (after, y + 3.0), 15.0, Ink::Quiet, Side::Left);
        }
    }

    fn segments(&mut self, right: f32, top: f32, parts: &[(&str, Spot, bool)]) -> f32 {
        let parts: Vec<_> = parts
            .iter()
            .map(|(name, spot, on)| (self.speech.text(name), *spot, *on))
            .collect();
        let widths: Vec<f32> = parts
            .iter()
            .map(|(label, ..)| self.face.width(label, 15.0) + 26.0)
            .collect();
        let width = widths.iter().sum::<f32>() + 8.0;
        let left = right - width;
        let around = Area::new(left, top, width, FIELD);
        self.plate(around, 14.0, Fill::White(0.06), Edge::Nothing);
        let mut x = left + 4.0;
        for ((label, spot, on), width) in parts.iter().zip(widths) {
            let area = Area::new(x, top + 4.0, width, BUTTON);
            let can = self.page.can(*spot);
            if *on {
                self.plate(area, 11.0, Fill::Chosen, Edge::Glow(1.5));
            } else if can && self.page.under == Some(*spot) {
                self.plate(area, 11.0, Fill::White(0.07), Edge::Nothing);
            }
            let faint = !can && !on;
            let middle = area.middle();
            self.words(label, middle, 15.0, Ink::White, Side::Middle, faint);
            if can {
                self.spot(*spot, area);
            }
            x += width;
        }
        left
    }

    fn cell(&self, number: usize) -> Area {
        let columns = if self.wide { 2 } else { 1 };
        let width = (self.inside() - ROW_GAP * (columns - 1) as f32) / columns as f32;
        let (row, column) = (number / columns, number % columns);
        Area::new(
            EDGE + column as f32 * (width + ROW_GAP),
            ROWS_TOP + row as f32 * (ROW + ROW_GAP),
            width,
            ROW,
        )
    }

    fn row(&mut self, number: usize, name: &str, monitor: &Monitor, kind: &str) -> Area {
        let area = self.cell(number);
        self.plate(area, 18.0, Fill::White(0.045), Edge::Nothing);
        let (_, y) = area.middle();
        let from_file = monitor
            .setting(kind)
            .is_some_and(|setting| setting.from == crate::told::From::File);
        let x = area.x + 20.0;
        let label = self.speech.text(name);
        if from_file {
            self.text(&label, (x, y - 10.0), 16.0, Ink::Soft, Side::Left);
            self.text(
                &self.speech.text("from-file"),
                (x, y + 12.0),
                13.0,
                Ink::Quiet,
                Side::Left,
            );
        } else {
            self.text(&label, (x, y), 16.0, Ink::Soft, Side::Left);
        }
        area
    }

    fn opener(&mut self, area: Area, list: List, value: &str) {
        let spot = Spot::Opens(list);
        let can = self.page.can(spot);
        let light = if can && self.page.under == Some(spot) {
            0.12
        } else {
            0.08
        };
        self.plate(area, 14.0, Fill::White(light), Edge::Nothing);
        let (_, y) = area.middle();
        let value = self.cut(value, 16.0, area.width - 50.0);
        self.words(
            &value,
            (area.x + 18.0, y),
            16.0,
            Ink::White,
            Side::Left,
            !can,
        );
        self.draw(Shape::Chevron {
            middle: (area.right() - 23.0, y),
            faint: !can,
        });
        if can {
            self.spot(spot, area);
        }
    }

    fn settings(&mut self, state: &State, monitor: &Monitor) {
        const NONE: &str = "—";
        let shows = monitor.shows;
        let stands = self.page.stands();
        let row = self.row(0, "resolution", monitor, "mode");
        let size = shows.map(|shows| words::size(shows.mode.size()));
        self.opener(field(row), List::Sizes, size.as_deref().unwrap_or(NONE));
        let row = self.row(1, "scale", monitor, "scale");
        let percent = shows
            .filter(|_| stands)
            .map(|shows| format!("{}%", shows.percent));
        self.opener(
            field(row),
            List::Percents,
            percent.as_deref().unwrap_or(NONE),
        );
        let row = self.row(2, "refresh-rate", monitor, "mode");
        let rate = self.page.rows(List::Rates).into_iter().find(|row| row.on);
        self.opener(
            field(row),
            List::Rates,
            rate.as_ref().map_or(NONE, |rate| &rate.label),
        );
        let row = self.row(3, "rotation", monitor, "turned");
        let turns = Turn::ALL.map(|turn| {
            let on = stands && shows.is_some_and(|shows| shows.turn == turn);
            (words::turn(turn), Spot::Turn(turn), on)
        });
        self.segments(row.right() - 8.0, row.y + 8.0, &turns);
        let row = self.row(4, "mirror", monitor, "mirror");
        let copied = shows
            .and_then(|shows| shows.mirrors)
            .and_then(|copied| state.monitor(copied))
            .map(|copied| words::title(self.speech, state, copied));
        let copied = copied.unwrap_or_else(|| self.speech.text("nothing"));
        self.opener(field(row), List::Mirrors, &copied);
        let row = self.row(5, "position", monitor, "position");
        let mut moves = [
            ("move-left", Spot::Move(Way::Left), false),
            ("move-right", Spot::Move(Way::Right), false),
            ("move-up", Spot::Move(Way::Up), false),
            ("move-down", Spot::Move(Way::Down), false),
        ];
        if self.mirrored {
            moves.reverse();
        }
        self.segments(row.right() - 8.0, row.y + 8.0, &moves);
        self.main_screen(state, monitor);
    }

    fn main_screen(&mut self, state: &State, monitor: &Monitor) {
        let several = crate::asked::desk(state).len() > 1;
        let Some(main) = state.main.filter(|_| several && self.page.stands()) else {
            return;
        };
        let row = Area {
            width: self.inside(),
            ..self.cell(6)
        };
        self.plate(row, 18.0, Fill::White(0.045), Edge::Nothing);
        let this = monitor.id == Some(main.id);
        let settled = this && main.chosen;
        let right = if settled {
            row.right() - 22.0
        } else {
            self.button(row, "make-main", Spot::Main) - 18.0
        };
        let now = match (this, main.chosen) {
            (true, true) => self.speech.text("this-one"),
            (true, false) => self.speech.text("this-one-for-now"),
            (false, _) => state.monitor(main.id).map_or_else(String::new, |main| {
                let title = words::title(self.speech, state, main);
                self.speech.about("now-main", "screen", &title)
            }),
        };
        let from_file = monitor.setting("main").filter(|_| this);
        let from_file = from_file.is_some_and(|setting| setting.from == crate::told::From::File);
        let below = if from_file { "from-file" } else { "main-does" };
        let below = self.speech.text(below);
        let left = row.x + 20.0;
        let (_, y) = row.middle();
        let ink = if this { Ink::Mint } else { Ink::Quiet };
        let label = self.speech.text("main-screen");
        self.text(&label, (left, y - 10.0), 16.0, Ink::Soft, Side::Left);
        if self.wide || (settled && from_file) {
            let now = self.cut(&now, 15.0, (right - left) / 2.0);
            self.text(&now, (right, y), 15.0, ink, Side::Right);
            let room = right - self.face.width(&now, 15.0) - left - 20.0;
            let below = self.cut(&below, 13.0, room);
            self.text(&below, (left, y + 12.0), 13.0, Ink::Quiet, Side::Left);
        } else {
            let now = self.cut(&now, 13.0, right - left);
            self.text(&now, (left, y + 12.0), 13.0, ink, Side::Left);
        }
    }

    fn button(&mut self, row: Area, name: &str, spot: Spot) -> f32 {
        let label = self.speech.text(name);
        let width = self.face.width(&label, 15.0) + 44.0;
        let area = Area::new(row.right() - 8.0 - width, row.y + 8.0, width, FIELD);
        let can = self.page.can(spot);
        let light = if can && self.page.under == Some(spot) {
            0.12
        } else {
            0.08
        };
        self.plate(area, 14.0, Fill::White(light), Edge::Nothing);
        let middle = area.middle();
        self.words(&label, middle, 15.0, Ink::White, Side::Middle, !can);
        if can {
            self.spot(spot, area);
        }
        area.x
    }

    fn sheet(&mut self, area: Area, round: f32, edge: f32, shines: f32) {
        self.plan.spots.retain(|(spot, _)| *spot == Spot::Close);
        self.plan.sheet = Some(self.placed(area));
        self.draw(Shape::Plate {
            area,
            round,
            fill: Fill::Card,
            edge: Edge::Glow(edge),
            shines,
        });
    }

    fn list(&mut self, list: List) {
        let rows = self.page.rows(list);
        let count = scrolling(&rows);
        let (scrolled, acts) = rows.split_at(count);
        let number = match list {
            List::Sizes => 0,
            List::Percents => 1,
            List::Rates => 2,
            List::Mirrors => 4,
            List::Profiles => return self.profiles(scrolled, acts),
            List::Power(_) => return,
        };
        let below = self.cell(number);
        let y = below.bottom() - 8.0 - high(count);
        self.offers(scrolled, below.right() - 8.0, y);
    }

    fn offers(&mut self, rows: &[Row], right: f32, y: f32) {
        let area = Area::new(right - LIST_WIDE, y, LIST_WIDE, high(rows.len()));
        self.sheet(area, 17.0, 1.5, 25.0);
        self.listed(area, rows, ROWS_SHOWN, LIST_STEP);
    }

    fn profiles(&mut self, rows: &[Row], acts: &[Row]) {
        let shown = rows.len().min(PROFILES_SHOWN);
        let first = shown as f32 * PROFILE_STEP;
        let height = first + DIVIDER + acts.len() as f32 * LIST_STEP - 2.0 + 2.0 * LIST_PAD;
        let left = self.board.0 - EDGE - CLOSE - CLOSE_GAP - PROFILES_WIDE;
        let area = Area::new(left, PROFILES_TOP, PROFILES_WIDE, height);
        self.sheet(area, 17.0, 1.5, 25.0);
        let upper = Area {
            height: first - 2.0 + 2.0 * LIST_PAD,
            ..area
        };
        self.listed(upper, rows, PROFILES_SHOWN, PROFILE_STEP);
        let top = area.y + LIST_PAD + first;
        let line = Area::new(left + 14.0, top + 5.0, PROFILES_WIDE - 28.0, 1.0);
        self.plate(line, 0.0, Fill::White(0.14), Edge::Nothing);
        for (place, row) in acts.iter().enumerate() {
            let y = top + DIVIDER + place as f32 * LIST_STEP;
            let width = PROFILES_WIDE - 2.0 * LIST_PAD;
            let button = Area::new(left + LIST_PAD, y, width, BUTTON);
            self.offer(button, Spot::Row(rows.len() + place), row);
        }
    }

    fn listed(&mut self, area: Area, rows: &[Row], most: usize, step: f32) {
        let all = rows.len();
        let shown = all.min(most);
        let scrolls = all > shown;
        let width = area.width - 2.0 * LIST_PAD - if scrolls { 10.0 } else { 0.0 };
        let first = self.page.scrolled;
        for (place, (at, row)) in rows.iter().enumerate().skip(first).take(shown).enumerate() {
            let y = area.y + LIST_PAD + place as f32 * step;
            let button = Area::new(area.x + LIST_PAD, y, width, step - 2.0);
            self.offer(button, Spot::Row(at), row);
        }
        if scrolls {
            let track = area.height - 2.0 * LIST_PAD - 8.0;
            let long = track * shown as f32 / all as f32;
            let y = area.y + LIST_PAD + 4.0 + track * first as f32 / all as f32;
            let thumb = Area::new(area.right() - 11.0, y, 4.0, long);
            self.plate(thumb, 2.0, Fill::White(0.35), Edge::Nothing);
        }
    }

    fn offer(&mut self, button: Area, spot: Spot, row: &Row) {
        if row.on {
            self.plate(button, 11.0, Fill::Chosen, Edge::Glow(1.5));
        } else if row.can && self.page.under == Some(spot) {
            self.plate(button, 11.0, Fill::White(0.08), Edge::Nothing);
        }
        let (_, middle) = button.middle();
        let two = !row.below.is_empty();
        let (y, small) = if two {
            (middle - 10.0, 13.0)
        } else {
            (middle, 14.0)
        };
        let (left, right) = (button.x + 14.0, button.right() - 14.0);
        let tag = self.face.width(&row.tag, small);
        let label = self.cut(&row.label, 16.0, right - left - 8.0 - tag);
        self.words(&label, (left, y), 16.0, Ink::White, Side::Left, !row.can);
        self.text(&row.tag, (right, y), small, Ink::Mint, Side::Right);
        if two {
            let below = self.cut(&row.below, small, right - left);
            let at = (left, middle + 12.0);
            self.text(&below, at, small, Ink::Quiet, Side::Left);
        }
        if row.can {
            self.spot(spot, button);
        }
    }

    fn over_all(&mut self, height: f32) -> Area {
        let all = Area::new(-4096.0, -4096.0, 16384.0, 16384.0);
        self.plate(all, 0.0, Fill::Black(0.62), Edge::Nothing);
        let area = Area::new(
            (self.board.0 - DIALOG) / 2.0,
            (self.board.1 - height) / 2.0,
            DIALOG,
            height,
        );
        self.sheet(area, 26.0, 2.0, 40.0);
        area
    }

    fn lines(&mut self, lines: &[String], (x, y): (f32, f32), (high, step): (f32, f32), ink: Ink) {
        let mut y = y;
        for line in lines {
            self.text(line, (x, y), high, ink, Side::Left);
            y += step;
        }
    }

    fn answers(&mut self, area: Area, yes: Option<(&str, Spot, Fill)>, no: (&str, Spot)) {
        let (left, right) = (area.x + DIALOG_PAD, area.right() - DIALOG_PAD);
        let half = (right - left - 12.0) / 2.0;
        let keep = Area::new(left, area.bottom() - DIALOG_PAD - FIELD, half, FIELD);
        let back = Area {
            x: right - half,
            ..keep
        };
        if let Some((label, spot, fill)) = yes {
            let label = &self.speech.text(label);
            if self.page.can(spot) {
                let ink = if fill == Fill::Danger {
                    Ink::OnDanger
                } else {
                    Ink::Dark
                };
                self.plate(keep, 13.0, fill, Edge::Nothing);
                self.text(label, keep.middle(), 17.0, ink, Side::Middle);
                self.spot(spot, keep);
            } else {
                self.plate(keep, 13.0, Fill::White(0.06), Edge::Nothing);
                let middle = keep.middle();
                self.words(label, middle, 17.0, Ink::White, Side::Middle, true);
            }
        }
        let light = if self.page.under == Some(no.1) {
            0.18
        } else {
            0.12
        };
        self.plate(back, 13.0, Fill::White(light), Edge::Nothing);
        self.text(
            &self.speech.text(no.0),
            back.middle(),
            17.0,
            Ink::White,
            Side::Middle,
        );
        self.spot(no.1, back);
    }

    fn dialog(&mut self, state: &State, dialog: &Dialog) {
        let room = DIALOG - 2.0 * DIALOG_PAD;
        let title = words::heading(self.speech, &dialog.about);
        let title = self.in_full(&title, 26.0, room);
        let (hint, ink) = match &dialog.refused {
            Some(why) => (why.clone(), Ink::Troubled),
            None => (
                words::explained(self.speech, state, &dialog.about),
                Ink::Quiet,
            ),
        };
        let mut hint = self.face.broken(&hint, 15.0, room, 4);
        let least = if dialog.names() { 2 } else { 1 };
        hint.resize(hint.len().max(least), String::new());
        let named = if dialog.names() { 105.0 } else { 0.0 };
        let height = 49.0
            + TITLE_LINE * title.len() as f32
            + named
            + DIALOG_LINE * hint.len() as f32
            + 16.0
            + FIELD
            + DIALOG_PAD;
        let area = self.over_all(height);
        let left = area.x + DIALOG_PAD;
        let top = (left, area.y + 49.0);
        self.lines(&title, top, (26.0, TITLE_LINE), Ink::White);
        let below = area.y + 49.0 + TITLE_LINE * title.len() as f32;
        if dialog.names() {
            self.text(
                &self.speech.text("name"),
                (left, below + 9.0),
                15.0,
                Ink::Quiet,
                Side::Left,
            );
            self.name_field(Area::new(left, below + 26.0, room, FIELD), dialog);
        }
        let at = (left, below + named + 5.0);
        self.lines(&hint, at, (15.0, DIALOG_LINE), ink);
        let yes = match dialog.about {
            About::Delete(_) => ("delete", Spot::Yes, Fill::Danger),
            About::New | About::Rename(_) => ("save", Spot::Yes, Fill::Glow),
        };
        self.answers(area, Some(yes), ("cancel", Spot::No));
    }

    fn name_field(&mut self, area: Area, dialog: &Dialog) {
        self.plate(area, 13.0, Fill::White(0.08), Edge::Nothing);
        let room = area.width - 34.0;
        let wide = |text: &str| self.face.width(text, 17.0);
        let starts = |text: &str| -> Vec<usize> { text.char_indices().map(|(at, _)| at).collect() };
        let before = dialog.before_the_caret();
        let from = starts(before)
            .into_iter()
            .find(|from| before.get(*from..).is_none_or(|text| wide(text) <= room))
            .unwrap_or(before.len());
        let mut shown = dialog.text.get(from..).unwrap_or_default();
        while wide(shown) > room {
            let end = shown.char_indices().next_back().map_or(0, |(at, _)| at);
            shown = shown.get(..end).unwrap_or_default();
        }
        let (_, y) = area.middle();
        self.text(shown, (area.x + 16.0, y), 17.0, Ink::White, Side::Left);
        if self.page.is_typing() {
            let after = before.get(from..).map_or(0, str::len);
            let mut caret = area.x + 16.0;
            if self.mirrored {
                caret = self.board.0 - caret - wide(shown);
            }
            let caret = caret + self.face.caret(shown, 17.0, after);
            let caret = Area::new(caret, y - 12.0, 2.0, 24.0);
            self.as_it_is(|planner| {
                planner.plate(caret, 0.0, Fill::White(1.0), Edge::Nothing);
            });
        }
        self.spot(Spot::Name, area);
    }

    fn asks(&mut self, state: &State) {
        let page = self.page;
        let room = DIALOG - 2.0 * DIALOG_PAD;
        let title = words::question(self.speech, state);
        let title = self.in_full(&title, 26.0, room - COUNTER);
        let titled = TITLE_LINE * title.len() as f32;
        let tried = words::at_stake(state, self.speech);
        let whole = tried.iter().all(|line| line.chars().count() <= LONGEST);
        let mut lines: Vec<String> = tried
            .iter()
            .flat_map(|line| self.face.broken(line, 15.0, room, usize::MAX))
            .collect();
        let most = ((self.board.1 - 40.0 - DIALOG_REST - titled) / DIALOG_LINE) as usize;
        let all_shown = whole && lines.len() <= most;
        if !all_shown {
            lines.truncate(most.saturating_sub(1).max(1));
            lines.push(self.speech.text("more-on-trial"));
        }
        let area = self.over_all(DIALOG_REST + titled + DIALOG_LINE * lines.len() as f32);
        let (left, right) = (area.x + DIALOG_PAD, area.right() - DIALOG_PAD);
        let stands = state.trial.is_some_and(|trial| trial.stands);
        let time = page.left(self.now).unwrap_or(Duration::ZERO);
        let seconds = time.as_millis().div_ceil(1000);
        let top = (left, area.y + 49.0);
        self.lines(&title, top, (26.0, TITLE_LINE), Ink::White);
        let below = if stands {
            "waits-in-the-dark"
        } else {
            "otherwise-back"
        };
        let y = area.y + 48.0 + titled;
        self.text(
            &self.speech.text(below),
            (left, y),
            17.0,
            Ink::Soft,
            Side::Left,
        );
        self.draw(Shape::Text {
            text: seconds.to_string(),
            at: (right, area.y + 62.0),
            high: 56.0,
            ink: Ink::White,
            light: true,
            side: Side::Right,
            faint: false,
        });
        let first = (left, area.y + 92.0 + titled);
        self.lines(&lines, first, (15.0, DIALOG_LINE), Ink::Quiet);
        let y = first.1 + DIALOG_LINE * lines.len() as f32;
        let track = Area::new(left, y + 2.0, room, 5.0);
        self.plate(track, 2.5, Fill::White(0.16), Edge::Nothing);
        let part = (time.as_millis() as f32 / WHOLE_TRIAL).clamp(0.0, 1.0);
        if part > 0.0 {
            let bar = Area::new(left, y + 2.0, (room * part).max(5.0), 5.0);
            self.plate(bar, 2.5, Fill::Glow, Edge::Nothing);
        }
        let keep = all_shown.then_some(("keep", Spot::Keep, Fill::Glow));
        self.answers(area, keep, ("go-back", Spot::Back));
    }

    fn focus(&mut self) {
        let Some(area) = self.page.focus.and_then(|spot| self.plan.area(spot)) else {
            return;
        };
        self.plan.shapes.push(Shape::Plate {
            area: area.inset(-3.0),
            round: 15.0,
            fill: Fill::Nothing,
            edge: Edge::Focus,
            shines: 0.0,
        });
    }
}

fn field(row: Area) -> Area {
    Area::new(
        row.right() - 8.0 - FIELD_WIDE,
        row.middle().1 - FIELD / 2.0,
        FIELD_WIDE,
        FIELD,
    )
}

fn high(rows: usize) -> f32 {
    rows.min(ROWS_SHOWN) as f32 * LIST_STEP - 2.0 + 2.0 * LIST_PAD
}

fn landing(desk: &[Stand], landed: &[Stand], id: u64) -> Option<(i64, i64)> {
    let find = |desk: &[Stand], id: u64| desk.iter().find(|one| one.id == id).copied();
    let there = find(landed, id)?;
    let shift = landed
        .iter()
        .filter(|one| one.id != id)
        .find_map(|one| find(desk, one.id).map(|was| (was.x - one.x, was.y - one.y)));
    let (x, y) = shift?;
    Some((there.x + x, there.y + y))
}

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::carrying::Pull;
use crate::finding::Search;
use crate::geometry::{Dir, Rect, beyond, in_the_way};
use crate::leading::Focus;
use crate::swiping::{GIVES, lets_go, units};
use crate::tags::CardLook;
use crate::{Layout, Motion, Output, OutputId, Placement, WindowId, Wm};

pub(crate) const CARD_SHARE: f64 = 0.28;
const GAP_SHARE: f64 = 0.05;
const HEAD_SHARE: f64 = 0.06;
const FOOT_SHARE: f64 = 0.026;
const EDGE_SHARE: f64 = 0.08;
const THOUSANDTHS: f64 = 1000.0;
const AT_ONCE: (u32, u32) = (1, 0);
const BACKDROP_BLUR: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub x: i32,
    pub y: i32,
    pub width: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backdrop {
    pub blur: u32,
    pub dimming: u32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage {
    pub covered: u32,
    pub color: u32,
    pub in_view: u32,
    pub out_of_view: u32,
    pub empty: u32,
    pub mark: u32,
}

impl Stage {
    pub const DARK: Stage = Stage {
        covered: 45,
        color: 0,
        in_view: 0xffff_ffff,
        out_of_view: 0xff7f_8ba3,
        empty: 0xff5b_697d,
        mark: 0xff33_ccff,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    Held {
        by: i32,
    },
    LetGo {
        open: bool,
        speed: i32,
        ms: u32,
        bounce: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardsRun {
    pub speed: i32,
    pub ms: u32,
    pub bounce: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Zooming {
    pub(crate) zooms: Vec<(OutputId, Zoom)>,
    pub(crate) cards: Vec<(u32, Card)>,
    pub(crate) looks: Vec<(u32, CardLook)>,
    pub(crate) runs: Vec<(OutputId, CardsRun)>,
    pub(crate) backdrop: Option<Backdrop>,
    pub(crate) again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    Held(i32),
    Open,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Overview {
    open: bool,
    came: Option<Focus>,
    told: BTreeMap<OutputId, Told>,
    pub(crate) cards: BTreeMap<u32, Card>,
    pub(crate) looks: BTreeMap<u32, CardLook>,
    backdrop: Option<Backdrop>,
    pub(crate) thrown: Option<i32>,
    pub(crate) cards_thrown: Option<(OutputId, i32)>,
    pub(crate) search: Search,
}

struct Column {
    left: f64,
    top: f64,
    width: f64,
    pitch: f64,
}

impl Column {
    fn new(output: &Output, count: usize, at: usize, pull: f64, hand: Option<Pull>) -> Column {
        let (wide, high) = (f64::from(output.rect.width), f64::from(output.rect.height));
        let room = output.room();
        let (width, height) = (wide * CARD_SHARE, high * CARD_SHARE);
        let gap = high * GAP_SHARE;
        let pitch = height + gap;
        let first = f64::from(room.y.saturating_sub(output.rect.y)) + high * HEAD_SHARE;
        let free = f64::from(room.height) - high * (HEAD_SHARE + FOOT_SHARE);
        let whole = pitch * count_of(count) - gap;
        let top = if whole <= free {
            first + (free - whole) / 2.0 - pull / f64::from(GIVES)
        } else {
            let last = first + free - whole;
            let middle = first + free / 2.0 - pitch * count_of(at) - height / 2.0;
            let rests = middle.max(last).min(first);
            match hand {
                Some(hand) => reached(output.rect, hand, [first, rests, last]),
                None => {
                    let to = rests - pull;
                    let stands = to.max(last).min(first);
                    stands + (to - stands) / f64::from(GIVES)
                }
            }
        };
        let left = f64::from(room.x.saturating_sub(output.rect.x));
        Column {
            left: left + (f64::from(room.width) - width) / 2.0,
            top,
            width,
            pitch,
        }
    }

    fn card(&self, at: usize) -> Card {
        Card {
            x: units(self.left),
            y: units(self.top + self.pitch * count_of(at)),
            width: units(self.width).unsigned_abs().max(1),
        }
    }
}

fn reached(screen: Rect, hand: Pull, [first, rests, last]: [f64; 3]) -> f64 {
    let high = f64::from(screen.height);
    let edge = high * EDGE_SHARE;
    let [from, to] = [hand.from, hand.to].map(|y| f64::from(y) - f64::from(screen.y));
    let (room, end) = match to < from {
        true => (from - edge, first),
        false => (high - edge - from, last),
    };
    let share = ((to - from).abs() / room.max(1.0)).min(1.0);
    rests + (end - rests) * share
}

fn count_of(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

pub(crate) fn seen_through(card: Card, screen: Rect, (x, y): (i32, i32)) -> (i32, i32) {
    let grows = f64::from(screen.width) / f64::from(card.width.max(1));
    let along = |at: i32, start: i32, card: i32| {
        let from = f64::from(at) - f64::from(start) - f64::from(card);
        units(from * grows).saturating_add(start)
    };
    (along(x, screen.x, card.x), along(y, screen.y, card.y))
}

impl Wm {
    pub fn is_open(&self) -> bool {
        self.overview.open
    }

    pub(crate) fn turn_overview(&mut self) {
        if self.overview.open {
            self.overview_closes();
            if self.overview.came != Some(self.focus_now()) {
                self.leads_to_the_focus();
            }
        } else {
            self.overview_opens();
        }
    }

    pub(crate) fn overview_opens(&mut self) {
        if self.drag.is_none() && !self.overview.open {
            self.swipe_ends();
            self.overview.open = true;
            self.overview.came = Some(self.focus_now());
            self.overview.search = Search::begins(self.focused_output);
        }
    }

    pub(crate) fn overview_closes(&mut self) {
        self.swipe_ends();
        self.overview.open = false;
        self.overview.search = Search::default();
        self.puts_back();
    }

    pub(crate) fn zooms(&self) -> bool {
        self.overview.open || self.hand_on_overview().is_some()
    }

    pub(crate) fn hand_on_overview(&self) -> Option<i32> {
        let gone = self.zoomed_by()?;
        if self.settings.motion != Motion::Full {
            return None;
        }
        let stood = f64::from(u8::from(self.overview.open));
        let by = gone.clamp(-stood, 1.0 - stood);
        let holds = |told: &Told| matches!(told, Told::Held(_));
        let begins = by != 0.0 || self.overview.told.values().any(holds);
        begins.then(|| units(by * THOUSANDTHS))
    }

    fn overview_pace(&self) -> (u32, u32) {
        match self.settings.motion {
            Motion::Full => lets_go(self.settings.moving().workspace),
            _ => AT_ONCE,
        }
    }

    pub(crate) fn numbers_on(&self, output: OutputId) -> Vec<u32> {
        let here = self.workspaces.iter();
        here.filter(|(_, workspace)| workspace.output == Some(output))
            .map(|(number, _)| *number)
            .collect()
    }

    pub(crate) fn spares(&self) -> BTreeMap<OutputId, u32> {
        let mut spares: BTreeMap<OutputId, u32> = BTreeMap::new();
        if !self.zooms() {
            return spares;
        }
        for (id, output) in &self.outputs {
            let last = self.numbers_on(*id).last().copied();
            let last =
                last.filter(|last| !output.held && output.shows() && self.has_windows(*last));
            let Some(last) = last else {
                continue;
            };
            let free = |number: &u32| {
                let here = self.tied_to(*number).is_none_or(|on| on == *id);
                let taken = spares.values().any(|spare| spare == number);
                here && !taken && !self.workspaces.contains_key(number)
            };
            let mut numbers = last.saturating_add(1)..=crate::MAX_WORKSPACE;
            if let Some(spare) = numbers.find(free) {
                spares.insert(*id, spare);
            }
        }
        spares
    }

    pub(crate) fn on_a_spare(&self, number: u32) -> Option<OutputId> {
        let mut spares = self.spares().into_iter();
        spares.find(|(_, spare)| *spare == number).map(|(id, _)| id)
    }

    pub(crate) fn column_on(&self, output: OutputId) -> Vec<u32> {
        let mut numbers = self.numbers_on(output);
        numbers.extend(self.spares().get(&output));
        numbers
    }

    pub(crate) fn card_step(&self, output: OutputId) -> f64 {
        let high = self.height_of(output);
        (high * (CARD_SHARE + GAP_SHARE)).max(1.0)
    }

    pub(crate) fn cards_on(&self, id: OutputId, output: &Output, pull: f64) -> Vec<(u32, Card)> {
        let numbers = self.column_on(id);
        let shown = output.shown;
        let Some(at) = numbers.iter().position(|number| Some(*number) == shown) else {
            return Vec::new();
        };
        if output.rect.is_empty() {
            return Vec::new();
        }
        let hand = self.pulled_by_hand().filter(|(on, _)| *on == id);
        let hand = hand.map(|(_, hand)| hand);
        let column = Column::new(output, numbers.len(), at, pull, hand);
        let numbers = numbers.into_iter().enumerate();
        numbers
            .map(|(at, number)| (number, column.card(at)))
            .collect()
    }

    fn cards_now(&self, pulled: Option<(OutputId, f64)>) -> BTreeMap<OutputId, Vec<(u32, Card)>> {
        if !self.zooms() {
            return BTreeMap::new();
        }
        let pull = |id: OutputId| pulled.filter(|(on, _)| *on == id).map_or(0.0, |(_, by)| by);
        let outputs = self.outputs.iter();
        outputs
            .map(|(id, output)| (*id, self.cards_on(*id, output, pull(*id))))
            .filter(|(_, cards)| !cards.is_empty())
            .collect()
    }

    pub(crate) fn zooming(&mut self) -> Zooming {
        let thrown = self.overview.thrown.take();
        let cards_thrown = self.overview.cards_thrown.take();
        let pulled = self.cards_pulled();
        let cards_wait = cards_thrown.is_some() && pulled.is_some();
        let pulled = pulled.filter(|_| !cards_wait);
        let cards = self.cards_now(pulled);
        let (ms, bounce) = self.overview_pace();
        let mut zooming = Zooming {
            again: cards_wait,
            ..Zooming::default()
        };
        let backdrop = Backdrop {
            blur: if self.settings.look.blur > 0 {
                BACKDROP_BLUR
            } else {
                0
            },
            dimming: self.settings.stage.covered,
            color: self.settings.stage.color,
        };
        if !cards.is_empty() && self.overview.backdrop != Some(backdrop) {
            self.overview.backdrop = Some(backdrop);
            zooming.backdrop = Some(backdrop);
        }
        let spares = self.spares();
        let workspaces = &self.workspaces;
        let stays = |number: &u32| {
            workspaces.contains_key(number) || spares.values().any(|spare| spare == number)
        };
        self.overview.cards.retain(|number, _| stays(number));
        self.overview.looks.retain(|number, _| stays(number));
        let aim = self.aim();
        let hand = aim.map(|aim| aim.output);
        for (id, cards) in &cards {
            let shown = self.outputs.get(id).and_then(|output| output.shown);
            let goal = aim.map(|aim| aim.number);
            for (number, _) in cards {
                let shown = goal.is_none() && shown == Some(*number);
                let look = self.card_look(*number, shown, goal == Some(*number));
                if self.overview.looks.insert(*number, look) != Some(look) {
                    zooming.looks.push((*number, look));
                }
            }
        }
        for (id, cards) in &cards {
            let mut moved = false;
            for (number, card) in cards {
                let before = self.overview.cards.insert(*number, *card);
                if before != Some(*card) {
                    moved |= before.is_some();
                    zooming.cards.push((*number, *card));
                }
            }
            let stood = self.overview.told.contains_key(id);
            let follows = pulled.is_some_and(|(on, _)| on == *id) || hand == Some(*id);
            if moved && stood && !follows {
                let speed = cards_thrown.filter(|(on, _)| on == id);
                let speed = speed.map_or(0, |(_, speed)| speed);
                zooming.runs.push((*id, CardsRun { speed, ms, bounce }));
            }
        }
        let held = self.hand_on_overview();
        let (outputs, open) = (&self.outputs, self.overview.open);
        self.overview.told.retain(|id, _| outputs.contains_key(id));
        for id in outputs.keys() {
            let was = self.overview.told.get(id).copied();
            let waits = matches!(was, Some(Told::Held(_))) && thrown.is_some() && held.is_some();
            let wanted = match held.filter(|_| !waits) {
                Some(by) => Some(Told::Held(by)),
                None => open.then_some(Told::Open),
            };
            let wanted = wanted.filter(|_| cards.contains_key(id) || waits);
            zooming.again |= waits;
            if wanted == was && !waits {
                continue;
            }
            let let_go = |open| Zoom::LetGo {
                open,
                speed: thrown.unwrap_or(0),
                ms,
                bounce,
            };
            zooming.zooms.push((
                *id,
                match wanted {
                    Some(Told::Held(by)) => Zoom::Held { by },
                    Some(Told::Open) => let_go(true),
                    None => let_go(false),
                },
            ));
            match wanted {
                Some(told) => self.overview.told.insert(*id, told),
                None => self.overview.told.remove(id),
            };
        }
        zooming
    }

    pub(crate) fn on_cards(&self) -> Vec<(OutputId, u32)> {
        if !self.zooms() {
            return Vec::new();
        }
        let shown = |id: OutputId, number: u32| {
            let output = self.outputs.get(&id);
            output.is_some_and(|output| output.shown == Some(number))
        };
        let workspaces = self.workspaces.iter();
        workspaces
            .filter_map(|(number, workspace)| Some((workspace.output?, *number)))
            .filter(|(id, number)| !shown(*id, *number))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn zoomed_wrong(
        &self,
        before: &BTreeMap<OutputId, bool>,
        render: &crate::Render,
    ) -> Option<String> {
        let mut told = before.clone();
        for (id, zoom) in &render.zooms {
            let was = match zoom {
                Zoom::Held { .. } => told.insert(*id, true).or(Some(true)),
                Zoom::LetGo { open: true, .. } => told.insert(*id, false).or(Some(true)),
                Zoom::LetGo { open: false, .. } => told.remove(id),
            };
            if was.is_none() {
                return Some(format!("{id:?} closes and was not open"));
            }
        }
        told.retain(|id, _| self.outputs.contains_key(id));
        let now = self.told_open();
        if told != now {
            return Some(format!("{told:?} is said and {now:?} is known"));
        }
        for id in now.keys() {
            let shown = self.outputs.get(id).and_then(|output| output.shown);
            let card = shown.and_then(|shown| self.overview.cards.get(&shown));
            if card.is_none() && !render.again {
                return Some(format!("{id:?} is open without a card for {shown:?}"));
            }
        }
        let all = self.zooms() && !render.again;
        let shows = |output: &Output| output.shows() && !output.rect.is_empty();
        let mut outputs = self.outputs.iter();
        let missing = outputs.find(|(id, output)| shows(output) && !now.contains_key(*id));
        missing
            .filter(|_| all)
            .map(|(id, _)| format!("{id:?} stays closed"))
    }

    #[cfg(test)]
    pub(crate) fn told_open(&self) -> BTreeMap<OutputId, bool> {
        let told = self.overview.told.iter();
        told.map(|(id, told)| (*id, matches!(told, Told::Held(_))))
            .collect()
    }

    fn windows_on(&self, number: u32) -> usize {
        let placed = |window: &&crate::Window| window.placed && window.workspace == number;
        self.windows.values().filter(placed).count()
    }

    pub(crate) fn has_windows(&self, number: u32) -> bool {
        self.windows_on(number) > 0
    }

    fn above_or_below(&self, dir: Dir, more_than: usize) -> Option<u32> {
        let id = self.focused_output?;
        let shown = self.outputs.get(&id).filter(|output| !output.held)?.shown?;
        let numbers = self.numbers_on(id);
        match dir {
            Dir::Up => numbers.into_iter().rfind(|number| *number < shown),
            Dir::Down => {
                let next = numbers.into_iter().find(|number| *number > shown);
                let new = || {
                    let wanted = self.windows_on(shown) > more_than;
                    self.spares().get(&id).filter(|_| wanted).copied()
                };
                next.or_else(new)
            }
            Dir::Left | Dir::Right => None,
        }
    }

    pub(crate) fn focus_on_cards(&mut self, dir: Dir) -> bool {
        if !self.goes_only_straight(dir) {
            return false;
        }
        let focused = self.focused_window();
        let from = focused.and_then(|id| Some((id, self.home(id)?)));
        if let Some((id, from)) = from {
            let floats = self.is_floating(id);
            let number = self.window_workspace(id);
            let placements = self.placements.iter();
            let best = placements
                .filter(|(other, _)| **other != id && self.window_workspace(**other) == number)
                .filter(|(other, _)| self.is_floating(**other) == floats && !self.covered(**other))
                .filter_map(|(other, there)| {
                    let there = there.home.or(there.rect)?;
                    let there = in_the_way(from, there, dir).then_some(there)?;
                    Some((beyond(from, there, dir)?, *other))
                })
                .min();
            if let Some((_, other)) = best {
                self.focus(other, true);
                return true;
            }
        }
        let Some(number) = self.above_or_below(dir, 0) else {
            let from = from.map(|(_, from)| from);
            let from = from.or_else(|| self.focused_output_rect());
            let beyond = from.and_then(|from| self.output_towards(from, dir, Output::shows));
            if let Some(output) = beyond {
                self.look_at(output);
            }
            return true;
        };
        let near = from.and_then(|(_, from)| self.nearest_on(number, from, dir));
        self.show_workspace(number);
        if let Some(near) = near {
            self.focus(near, true);
        }
        true
    }

    fn nearest_on(&self, number: u32, from: Rect, dir: Dir) -> Option<WindowId> {
        if self.layout_of(number) == Layout::Scrolling {
            return None;
        }
        let mut placements: BTreeMap<WindowId, Placement> = BTreeMap::new();
        self.place_on(self.focused_output?, number, &mut placements);
        let (middle, _) = from.centre();
        let tiles = self.tiled_windows(number).into_iter().enumerate();
        let near = tiles.filter_map(|(at, id)| {
            let placement = placements.get(&id)?;
            let there = placement.home.or(placement.rect)?;
            let apart = there.away_from((middle, there.y));
            let edge = match dir {
                Dir::Up => there.bottom().saturating_neg(),
                _ => there.y,
            };
            Some((apart, edge, at, id))
        });
        near.min().map(|(.., id)| id)
    }

    pub(crate) fn goes_only_straight(&self, dir: Dir) -> bool {
        self.overview.open && matches!(dir, Dir::Up | Dir::Down)
    }

    pub(crate) fn move_on_cards(&mut self, id: WindowId, from: Rect, dir: Dir) -> bool {
        if !self.overview.open {
            return false;
        }
        let Some(number) = self.above_or_below(dir, 1) else {
            return false;
        };
        self.show_workspace(number);
        self.enters(id, number, from, dir);
        self.focus(id, true);
        true
    }

    pub(crate) fn picked(&self, point: (i32, i32)) -> Option<(u32, Option<WindowId>)> {
        let mut outputs = self.outputs.iter();
        let (id, output) =
            outputs.find(|(_, output)| !output.held && output.rect.contains(point.0, point.1))?;
        let mut placements = self.place();
        placements.extend(self.placed_beside());
        let mut stack = self.stack();
        stack.reverse();
        let mut bare = None;
        for number in self.column_on(*id) {
            let Some(card) = self.overview.cards.get(&number).copied() else {
                continue;
            };
            let at = seen_through(card, output.rect, point);
            let inside = output.rect.contains(at.0, at.1);
            let hit = stack.iter().find(|window| {
                let placement = placements.get(*window);
                placement.is_some_and(|placement| {
                    self.window_workspace(**window) == Some(number)
                        && (inside || placement.kept)
                        && placement.rect.is_some_and(|rect| rect.contains(at.0, at.1))
                })
            });
            if let Some(window) = hit {
                return Some((number, Some(*window)));
            }
            bare = bare.or(inside.then_some((number, None)));
        }
        bare
    }
}

#[cfg(test)]
mod tests;

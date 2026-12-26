use std::collections::BTreeMap;

use crate::input::{Position, UNIT};
use crate::places::PlaceId;
use crate::rounds::Edges;
use crate::windows::WindowId;

pub const TOLD_AT_ONCE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Move,
    Resize(Edges),
}

impl Pointed {
    pub fn is_empty(&self) -> bool {
        *self == Pointed::default()
    }
}

impl Request {
    fn sound(self) -> bool {
        match self {
            Request::Move => true,
            Request::Resize(edges) => {
                (edges.top || edges.bottom || edges.left || edges.right)
                    && !(edges.top && edges.bottom)
                    && !(edges.left && edges.right)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hover {
    Left,
    Entered(WindowId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Arrived(PlaceId),
    Moved,
    Clicked(WindowId),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pointed {
    pub hover: Vec<Hover>,
    pub acts: Vec<Act>,
    pub requested: Vec<(WindowId, Request)>,
    pub place: Option<(i32, i32)>,
    pub moved: Option<(i32, i32)>,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Started,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Many,
    Twice,
    Request,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Let {
    Held,
    Due,
    Told,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drag {
    start: (i32, i32),
    at: Position,
    place_told: Option<(i32, i32)>,
    told: (i32, i32),
    released: Let,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    Refused,
    Short(Drag),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct Staged {
    ends: bool,
    starts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pointing {
    over: Option<WindowId>,
    told: Option<WindowId>,
    unknown: Option<WindowId>,
    reached: Option<WindowId>,
    acts: Vec<Act>,
    held_back: bool,
    moved_since: bool,
    bare: Option<PlaceId>,
    kept: bool,
    arrived_since: bool,
    went: bool,
    requested: BTreeMap<WindowId, Request>,
    staged: Staged,
    drag: Option<Drag>,
    cut: Option<Cut>,
}

fn units(at: i64) -> i32 {
    let whole = at.div_euclid(UNIT);
    i32::try_from(whole).unwrap_or(if whole < 0 { i32::MIN } else { i32::MAX })
}

fn place(pointer: Position) -> (i32, i32) {
    (units(pointer.x), units(pointer.y))
}

fn less(from: (i32, i32), what: (i32, i32)) -> (i32, i32) {
    (from.0.saturating_sub(what.0), from.1.saturating_sub(what.1))
}

impl Drag {
    fn carried(&mut self, from: Position, to: Position) {
        let way = self.way();
        self.at = Position {
            x: self.at.x.saturating_add(to.x.saturating_sub(from.x)),
            y: self.at.y.saturating_add(to.y.saturating_sub(from.y)),
        };
        self.start = less(self.place(), way);
    }

    fn place(&self) -> (i32, i32) {
        place(self.at)
    }

    fn way(&self) -> (i32, i32) {
        less(self.place(), self.start)
    }

    fn owes(&self) -> bool {
        self.way() != self.told
            || self.place_told != Some(self.place())
            || self.released == Let::Due
    }

    fn tells(&mut self, pointed: &mut Pointed) {
        let (place, way) = (self.place(), self.way());
        if self.place_told.replace(place) != Some(place) {
            pointed.place = Some(place);
        }
        if way != self.told {
            pointed.moved = Some(way);
        }
        self.told = way;
        if self.released == Let::Due {
            pointed.released = true;
            self.released = Let::Told;
        }
    }
}

impl Pointing {
    pub fn new() -> Pointing {
        Pointing::default()
    }

    pub fn over(&mut self, window: Option<WindowId>) -> bool {
        if self.over != window && !self.acts.contains(&Act::Moved) {
            self.reached = None;
        }
        self.over = window;
        self.waits()
    }

    pub fn beneath(&mut self, window: Option<WindowId>, by_hand: bool) {
        if window == self.reached {
            return;
        }
        self.acts.retain(|act| *act != Act::Moved);
        self.reached = window.filter(|_| by_hand);
        if self.reached.is_some() {
            self.acts.push(Act::Moved);
            self.went = true;
            self.moved_since = self.held_back;
        }
    }

    pub fn holds_moves_back(&mut self, held_back: bool) {
        self.held_back = held_back;
        self.moved_since &= held_back;
    }

    pub fn bare(&mut self, screen: Option<PlaceId>, by_hand: bool, kept: bool) {
        self.kept = kept;
        self.arrived_since &= kept;
        if screen == self.bare {
            return;
        }
        self.acts.retain(|act| !matches!(act, Act::Arrived(_)));
        self.bare = screen.filter(|_| by_hand);
        if let Some(screen) = self.bare {
            self.acts.push(Act::Arrived(screen));
            self.went = true;
            self.arrived_since = kept;
        }
    }

    pub fn interacted(&mut self, window: WindowId) -> bool {
        self.acts.retain(|act| *act != Act::Clicked(window));
        if self.clicks().count() >= TOLD_AT_ONCE
            && let Some(first) = self
                .acts
                .iter()
                .position(|act| matches!(act, Act::Clicked(_)))
        {
            self.acts.remove(first);
        }
        self.acts.push(Act::Clicked(window));
        self.waits()
    }

    pub fn requested(&mut self, window: WindowId, request: Request) -> bool {
        let room = self.requested.len() < TOLD_AT_ONCE || self.requested.contains_key(&window);
        if request.sound() && room {
            self.requested.insert(window, request);
        }
        self.waits()
    }

    pub fn closed(&mut self, window: WindowId) {
        self.acts.retain(|act| *act != Act::Clicked(window));
        self.requested.remove(&window);
        if self.over == Some(window) {
            self.over = None;
        }
        if self.told == Some(window) {
            self.told = None;
        }
        if self.unknown == Some(window) {
            self.unknown = None;
        }
        if self.reached == Some(window) {
            self.reached = None;
            self.acts.retain(|act| *act != Act::Moved);
        }
    }

    pub fn stage(&mut self, start: bool) {
        self.staged = Staged {
            ends: self.staged.ends || !start,
            starts: start,
        };
    }

    pub fn land(&mut self, pointer: Position, held: bool) -> Option<Op> {
        let staged = std::mem::take(&mut self.staged);
        let ended = staged.ends && self.drag.take().is_some();
        if staged.starts && self.drag.is_none() {
            self.drag = Some(Drag {
                start: place(pointer),
                at: pointer,
                place_told: None,
                told: (0, 0),
                released: if held { Let::Held } else { Let::Due },
            });
            return Some(Op::Started);
        }
        ended.then_some(Op::Ended)
    }

    pub fn moved(&mut self, pointer: Position) -> bool {
        if let Some(drag) = &mut self.drag
            && drag.released == Let::Held
        {
            drag.at = pointer;
        }
        self.waits()
    }

    pub fn buttons(&mut self, held: bool) -> bool {
        if let Some(drag) = &mut self.drag
            && drag.released == Let::Held
            && !held
        {
            drag.released = Let::Due;
        }
        self.waits()
    }

    pub fn screens_carry(&mut self, from: Position, to: Position) {
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.released == Let::Held) {
            drag.carried(from, to);
        }
    }

    pub fn screens_carry_ends(&mut self, along: impl Fn(Position) -> Position) {
        let running = self.drag.iter_mut();
        let cut = self.cut.iter_mut().filter_map(|cut| match cut {
            Cut::Short(drag) => Some(drag),
            Cut::Refused => None,
        });
        for drag in running.chain(cut) {
            if drag.released == Let::Due {
                drag.carried(drag.at, along(drag.at));
            }
        }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel(&mut self) -> bool {
        let staged = std::mem::take(&mut self.staged);
        self.requested.clear();
        let drag = self.drag.take();
        let refused = staged.starts && (staged.ends || drag.is_none());
        let cut = match drag {
            _ if refused => Some(Cut::Refused),
            Some(drag) if !staged.ends && drag.released != Let::Told => Some(Cut::Short(Drag {
                released: Let::Due,
                ..drag
            })),
            _ => None,
        };
        self.cut = cut.or(self.cut);
        drag.is_some()
    }

    pub fn refuse(&mut self) {
        self.cut.get_or_insert(Cut::Refused);
    }

    pub fn reset(&mut self) -> bool {
        let dragged = self.dragging();
        *self = Pointing {
            over: self.over,
            ..Pointing::default()
        };
        dragged
    }

    pub fn clicked(&mut self) {
        self.went = true;
    }

    pub fn hand_went(&self) -> bool {
        self.went
    }

    pub fn waits(&self) -> bool {
        (self.over != self.told && (self.unknown.is_none() || self.over != self.unknown))
            || (self.over == self.told && self.owes_moved())
            || self.owes_arrival()
            || self.clicks().next().is_some()
            || !self.requested.is_empty()
            || self.cut.is_some()
            || self.drag.is_some_and(|drag| drag.owes())
    }

    fn owes_moved(&self) -> bool {
        !(self.held_back && self.moved_since)
            && self.told.is_some()
            && self.reached == self.told
            && self.acts.contains(&Act::Moved)
    }

    fn owes_arrival(&self) -> bool {
        !(self.kept && self.arrived_since) && self.arrivals() > 0
    }

    fn arrivals(&self) -> usize {
        let arrival = |act: &&Act| matches!(act, Act::Arrived(_));
        self.acts.iter().filter(arrival).count()
    }

    fn clicks(&self) -> impl Iterator<Item = WindowId> {
        self.acts.iter().filter_map(|act| match act {
            Act::Arrived(_) | Act::Moved => None,
            Act::Clicked(window) => Some(*window),
        })
    }

    pub fn news(&mut self, known: impl Fn(WindowId) -> bool) -> Pointed {
        let mut pointed = self.news_of_hands(&known);
        self.acts.retain(|act| !matches!(act, Act::Clicked(_)));
        self.went = !self.acts.is_empty();
        pointed.requested = std::mem::take(&mut self.requested)
            .into_iter()
            .filter(|(window, _)| known(*window))
            .collect();
        pointed
    }

    pub fn news_of_drag(&mut self) -> Pointed {
        let mut pointed = Pointed::default();
        match self.cut.take() {
            Some(Cut::Short(mut drag)) => drag.tells(&mut pointed),
            Some(Cut::Refused) => pointed.released = true,
            None => {}
        }
        if let Some(drag) = &mut self.drag {
            drag.tells(&mut pointed);
        }
        pointed
    }

    pub fn news_of_hands(&mut self, known: impl Fn(WindowId) -> bool) -> Pointed {
        let mut pointed = Pointed::default();
        let over = self.over.filter(|window| known(*window));
        self.unknown = self.over.filter(|_| over.is_none());
        if over != self.told {
            if self.told.is_some() {
                pointed.hover.push(Hover::Left);
            }
            if let Some(window) = over {
                pointed.hover.push(Hover::Entered(window));
            }
            self.told = over;
        }
        let moved = self.owes_moved();
        let arrived = self.owes_arrival();
        for act in std::mem::take(&mut self.acts) {
            match act {
                Act::Arrived(_) if !arrived => self.acts.push(act),
                Act::Moved if !moved => self.acts.push(act),
                Act::Clicked(window) if !known(window) => self.acts.push(act),
                Act::Arrived(_) | Act::Moved | Act::Clicked(_) => pointed.acts.push(act),
            }
        }
        pointed
    }

    pub fn broken(&self) -> Option<Flaw> {
        if self.clicks().count() > TOLD_AT_ONCE || self.requested.len() > TOLD_AT_ONCE {
            return Some(Flaw::Many);
        }
        if self
            .acts
            .iter()
            .enumerate()
            .any(|(at, act)| self.acts.iter().skip(at + 1).any(|later| later == act))
            || self.arrivals() > 1
        {
            return Some(Flaw::Twice);
        }
        if self.requested.values().any(|request| !request.sound()) {
            return Some(Flaw::Request);
        }
        None
    }
}

#[cfg(test)]
mod tests;

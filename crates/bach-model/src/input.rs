use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::layout::Spot;
use crate::panels::PanelId;
use crate::places::PlaceId;
use crate::windows::{Drawn, Owner, Part, PopupId, Rect, WindowId, Windows};

pub const UNIT: i64 = 256;
pub const DEVICES: usize = 64;
pub const BUTTONS: usize = 16;
pub const MENUS: usize = 16;
const DISMISSED: usize = 4 * MENUS;
const MOST_PIECES: usize = 64;
const MOST_COVERS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Position {
    pub x: i64,
    pub y: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Under {
    pub part: Part,
    pub at: Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub to: Option<Under>,
    pub raise: Option<WindowId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    Dropped,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Released {
    pub to: Option<Under>,
    pub buttons: Vec<u32>,
    pub carried: Option<Carried>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Held,
    Stale,
    Off,
    Outside(PlaceId),
    Astray,
    Focus,
    Grab,
    Hover,
    Menu,
    Away,
    Carrying,
    Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Load {
    by: BTreeSet<(DeviceId, u32)>,
    out_of: Option<WindowId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Still,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Window(WindowId),
    Screen(PlaceId),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Input {
    pointer: Position,
    on: Option<PlaceId>,
    screens: Vec<Spot>,
    under: Option<Under>,
    beneath: Option<Under>,
    grab: Option<Part>,
    sent: BTreeSet<u32>,
    held: BTreeMap<DeviceId, BTreeSet<u32>>,
    focus: Option<WindowId>,
    typed: Option<PanelId>,
    menus: Vec<PopupId>,
    dismissed: Vec<PopupId>,
    away: bool,
    load: Option<Load>,
    kept: Option<(Part, Keep)>,
}

fn low(at: i32) -> i64 {
    i64::from(at).saturating_mul(UNIT)
}

fn high(at: i32, size: u32) -> i64 {
    (i64::from(at) + i64::from(size))
        .saturating_mul(UNIT)
        .saturating_sub(1)
}

fn within(spot: &Spot, point: Position) -> bool {
    (low(spot.at.x)..=high(spot.at.x, spot.size.width)).contains(&point.x)
        && (low(spot.at.y)..=high(spot.at.y, spot.size.height)).contains(&point.y)
}

pub(crate) fn clamped(spot: &Spot, point: Position) -> Position {
    Position {
        x: point
            .x
            .clamp(low(spot.at.x), high(spot.at.x, spot.size.width)),
        y: point
            .y
            .clamp(low(spot.at.y), high(spot.at.y, spot.size.height)),
    }
}

fn middle(spot: &Spot) -> Position {
    Position {
        x: low(spot.at.x).saturating_add(i64::from(spot.size.width).saturating_mul(UNIT / 2)),
        y: low(spot.at.y).saturating_add(i64::from(spot.size.height).saturating_mul(UNIT / 2)),
    }
}

fn distance(one: Position, other: Position) -> u128 {
    let square = |one: i64, other: i64| {
        let apart = (i128::from(one) - i128::from(other)).unsigned_abs();
        apart.saturating_mul(apart)
    };
    square(one.x, other.x).saturating_add(square(one.y, other.y))
}

fn nearest(screens: &[Spot], target: Position, on: Option<PlaceId>) -> Option<(PlaceId, Position)> {
    screens
        .iter()
        .map(|spot| (spot.place, clamped(spot, target)))
        .min_by_key(|(place, point)| (distance(*point, target), Some(*place) != on, *place))
}

fn along(point: i64, was_at: i32, was: u32, now_at: i32, now: u32) -> i64 {
    let into = i128::from(point.saturating_sub(low(was_at)));
    let scaled = into * i128::from(now) / i128::from(was.max(1));
    low(now_at).saturating_add(i64::try_from(scaled).unwrap_or(i64::MAX))
}

fn rescaled(was: &Spot, now: &Spot, point: Position) -> Position {
    clamped(
        now,
        Position {
            x: along(point.x, was.at.x, was.size.width, now.at.x, now.size.width),
            y: along(
                point.y,
                was.at.y,
                was.size.height,
                now.at.y,
                now.size.height,
            ),
        },
    )
}

fn corner(drawn: &Drawn) -> Position {
    Position {
        x: low(drawn.at.x),
        y: low(drawn.at.y),
    }
}

fn covers(drawn: &Drawn, point: Position) -> bool {
    (low(drawn.at.x)..=high(drawn.at.x, drawn.size.width)).contains(&point.x)
        && (low(drawn.at.y)..=high(drawn.at.y, drawn.size.height)).contains(&point.y)
}

fn local(drawn: &Drawn, point: Position) -> Under {
    let corner = corner(drawn);
    Under {
        part: drawn.part,
        at: Position {
            x: point.x.saturating_sub(corner.x),
            y: point.y.saturating_sub(corner.y),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Field {
    from: Position,
    to: Position,
}

fn area(drawn: &Drawn) -> Rect {
    Rect {
        at: drawn.at,
        size: drawn.size,
    }
}

fn cut(pieces: Vec<Field>, cover: &Field) -> Vec<Field> {
    let (touched, mut left): (Vec<Field>, Vec<Field>) = pieces
        .into_iter()
        .partition(|piece| piece.shared(cover).is_some());
    for piece in touched.iter().flat_map(|piece| piece.around(cover)) {
        if !left.iter().any(|other| other.holds(&piece)) {
            left.retain(|other| !piece.holds(other));
            left.push(piece);
        }
    }
    left.sort_by_key(|piece| Reverse(piece.extent()));
    left.truncate(MOST_PIECES);
    left
}

fn listening(drawn: &Drawn, windows: &Windows) -> Vec<Field> {
    let own = Field::of(&area(drawn));
    let Part::Panel(id) = drawn.part else {
        return vec![own];
    };
    let Some(parts) = windows.listening(id) else {
        return vec![own];
    };
    let mut all = Vec::new();
    for listens in parts {
        let whole = Field::of(&listens.area).beside(own.from);
        let Some(region) = &listens.parts else {
            all.push(whole);
            continue;
        };
        let mut pieces = Vec::new();
        for (hears, part) in region {
            let Some(part) = Field::of(part).beside(whole.from).shared(&whole) else {
                continue;
            };
            if *hears {
                pieces.push(part);
            } else {
                pieces = cut(pieces, &part);
            }
        }
        all.extend(pieces);
    }
    all
}

fn field(area: &Rect, screen: &Spot) -> Option<Field> {
    Field::of(area).shared(&Field::of(&Rect {
        at: screen.at,
        size: screen.size,
    }))
}

impl Field {
    fn of(area: &Rect) -> Field {
        Field {
            from: Position {
                x: low(area.at.x),
                y: low(area.at.y),
            },
            to: Position {
                x: high(area.at.x, area.size.width),
                y: high(area.at.y, area.size.height),
            },
        }
    }

    fn beside(&self, corner: Position) -> Field {
        let moved = |at: Position| Position {
            x: at.x.saturating_add(corner.x),
            y: at.y.saturating_add(corner.y),
        };
        Field {
            from: moved(self.from),
            to: moved(self.to),
        }
    }

    fn shared(&self, other: &Field) -> Option<Field> {
        let from = Position {
            x: self.from.x.max(other.from.x),
            y: self.from.y.max(other.from.y),
        };
        let to = Position {
            x: self.to.x.min(other.to.x),
            y: self.to.y.min(other.to.y),
        };
        (from.x <= to.x && from.y <= to.y).then_some(Field { from, to })
    }

    fn holds(&self, other: &Field) -> bool {
        self.shared(other) == Some(*other)
    }

    fn middle(&self) -> Position {
        let half = |from: i64, to: i64| from.saturating_add(to.saturating_sub(from) / 2);
        Position {
            x: half(self.from.x, self.to.x),
            y: half(self.from.y, self.to.y),
        }
    }

    fn extent(&self) -> i128 {
        let long = |from: i64, to: i64| i128::from(to) - i128::from(from) + 1;
        long(self.from.x, self.to.x) * long(self.from.y, self.to.y)
    }

    fn around(&self, cover: &Field) -> impl Iterator<Item = Field> + use<> {
        let piece = |left: i64, top: i64, right: i64, bottom: i64| Field {
            from: Position { x: left, y: top },
            to: Position {
                x: right,
                y: bottom,
            },
        };
        let (from, to) = (self.from, self.to);
        [
            piece(from.x, from.y, cover.from.x.saturating_sub(1), to.y),
            piece(cover.to.x.saturating_add(1), from.y, to.x, to.y),
            piece(from.x, from.y, to.x, cover.from.y.saturating_sub(1)),
            piece(from.x, cover.to.y.saturating_add(1), to.x, to.y),
        ]
        .into_iter()
        .filter(|piece| piece.from.x <= piece.to.x && piece.from.y <= piece.to.y)
    }

    fn nearest(&self, target: Position) -> Position {
        Position {
            x: target.x.clamp(self.from.x, self.to.x),
            y: target.y.clamp(self.from.y, self.to.y),
        }
    }

    fn touches(&self, other: &Field) -> bool {
        let apart = |ends: i64, begins: i64| begins.saturating_sub(ends).max(0);
        let across = apart(self.to.x, other.from.x).max(apart(other.to.x, self.from.x));
        let down = apart(self.to.y, other.from.y).max(apart(other.to.y, self.from.y));
        across.saturating_add(down) <= 1
    }
}

fn walked(fields: &[Field], from: Position, target: Position) -> Position {
    let start = Field { from, to: from };
    let mut joined = vec![start];
    let mut left: Vec<Field> = fields.to_vec();
    let mut looked = 0;
    while let Some(field) = joined.get(looked).copied() {
        left.retain(|other| {
            let touches = field.touches(other);
            if touches {
                joined.push(*other);
            }
            !touches
        });
        looked += 1;
    }
    joined
        .iter()
        .map(|field| field.nearest(target))
        .min_by_key(|near| distance(*near, target))
        .unwrap_or(from)
}

fn window_of(windows: &Windows, part: Part) -> Option<WindowId> {
    match windows.owner(part) {
        Some(Owner::Window(id)) => Some(id),
        Some(Owner::Panel(_)) | None => None,
    }
}

impl Input {
    pub fn new() -> Input {
        Input::default()
    }

    pub fn pointer(&self) -> Position {
        self.pointer
    }

    pub fn on(&self) -> Option<PlaceId> {
        self.on
    }

    pub fn under(&self) -> Option<Under> {
        self.under
    }

    pub fn focus(&self) -> Option<WindowId> {
        self.focus
    }

    pub fn grab(&self) -> Option<Part> {
        self.grab
    }

    pub fn menus(&self) -> &[PopupId] {
        &self.menus
    }

    pub fn keyed(&self) -> Option<Part> {
        match self.menus.last() {
            Some(menu) => Some(Part::Popup(*menu)),
            None => self.typed.map(Part::Panel).or(self.focus.map(Part::Window)),
        }
    }

    pub fn typing(&self, windows: &Windows) -> Option<WindowId> {
        self.keyed().and_then(|part| window_of(windows, part))
    }

    pub fn menu(&mut self, popup: PopupId, windows: &Windows) -> bool {
        self.follow(windows);
        let Some(found) = windows.popups().iter().find(|found| found.id == popup) else {
            return false;
        };
        let next = match found.above {
            Part::Window(_) | Part::Panel(_) => self.menus.is_empty(),
            Part::Popup(above) => self.menus.last() == Some(&above),
        };
        if !next
            || !self.lets(found.owner)
            || self.menus.contains(&popup)
            || self.menus.len() >= MENUS
        {
            return false;
        }
        self.menus.push(popup);
        self.settle(windows);
        true
    }

    fn lets(&self, owner: Owner) -> bool {
        match owner {
            Owner::Window(id) => self.focus == Some(id) && self.typed.is_none(),
            Owner::Panel(id) => self.typed.is_none_or(|typed| typed == id),
        }
    }

    pub fn dismissed(&mut self) -> Vec<PopupId> {
        std::mem::take(&mut self.dismissed)
    }

    pub fn held(&self) -> usize {
        self.held.values().map(BTreeSet::len).sum()
    }

    pub fn follow(&mut self, windows: &Windows) {
        let lit = windows.lit();
        if lit != self.screens.as_slice() {
            self.place(lit, windows);
            self.screens = lit.to_vec();
        }
        self.settle(windows);
    }

    pub fn along_with_its_screen(&self, point: Position, windows: &Windows) -> Position {
        let was = self.screens.iter().find(|spot| within(spot, point));
        let now = was.and_then(|was| windows.lit().iter().find(|now| now.place == was.place));
        match was.zip(now) {
            Some((was, now)) if was != now => rescaled(was, now, point),
            _ => point,
        }
    }

    pub fn moved(&mut self, by: Position, windows: &Windows) {
        self.follow(windows);
        let target = Position {
            x: self.pointer.x.saturating_add(by.x),
            y: self.pointer.y.saturating_add(by.y),
        };
        self.go(target, windows);
    }

    pub fn moved_to(&mut self, target: Position, windows: &Windows) {
        self.follow(windows);
        self.go(target, windows);
    }

    pub fn lands(&mut self, target: Position, windows: &Windows) -> bool {
        self.follow(windows);
        let lit = self.screens.iter().any(|spot| within(spot, target));
        if lit {
            self.go(target, windows);
        }
        lit
    }

    pub fn brought(&mut self, to: Goal, windows: &Windows) -> bool {
        self.follow(windows);
        if self.is_taken() {
            return false;
        }
        let there = match to {
            Goal::Window(id) => self.over(windows) == Some(id),
            Goal::Screen(place) => self.on == Some(place),
        };
        let target = match to {
            _ if there => None,
            Goal::Window(id) => self.way_onto(id, windows),
            Goal::Screen(place) => {
                let mut screens = self.screens.iter();
                screens
                    .find(|spot| spot.place == place && windows.lights(place))
                    .map(middle)
            }
        };
        if let Some(target) = target {
            self.go(target, windows);
        }
        target.is_some()
    }

    pub fn starts(&mut self, windows: &Windows) -> bool {
        self.follow(windows);
        let Some(main) = windows.main().filter(|_| !self.is_taken()) else {
            return false;
        };
        self.go(middle(main), windows);
        true
    }

    fn is_taken(&self) -> bool {
        self.away
            || self.is_carrying()
            || self.kept.is_some()
            || self.held() > 0
            || !self.menus.is_empty()
    }

    fn way_onto(&self, id: WindowId, windows: &Windows) -> Option<Position> {
        let drawn = windows.within_reach();
        let at = drawn
            .iter()
            .position(|drawn| drawn.part == Part::Window(id))?;
        let window = drawn.get(at)?;
        let over: Vec<&Drawn> = drawn
            .iter()
            .skip(at)
            .filter(|drawn| window_of(windows, drawn.part) != Some(id))
            .collect();
        let lit = self.screens.iter();
        let (own, others): (Vec<&Spot>, Vec<&Spot>) = lit
            .filter(|screen| windows.lights(screen.place))
            .partition(|screen| screen.place == window.on);
        own.into_iter().chain(others).find_map(|screen| {
            let whole = field(&area(window), screen)?;
            let reaches = |point: &Position| {
                self.topmost(&drawn, screen.place, *point, windows)
                    .is_some_and(|under| window_of(windows, under.part) == Some(id))
            };
            Some(whole.middle()).filter(reaches).or_else(|| {
                over.iter()
                    .filter(|drawn| drawn.may_be_on(screen.place))
                    .flat_map(|drawn| listening(drawn, windows))
                    .filter(|cover| whole.shared(cover).is_some())
                    .take(MOST_COVERS)
                    .fold(vec![whole], |bare, cover| cut(bare, &cover))
                    .into_iter()
                    .map(|piece| piece.middle())
                    .find(reaches)
            })
        })
    }

    pub fn moved_within(&mut self, areas: &[Rect], target: Position, windows: &Windows) {
        self.follow(windows);
        let screens = self.screens.iter();
        let fields: Vec<Field> = screens
            .flat_map(|screen| areas.iter().filter_map(|area| field(area, screen)))
            .collect();
        let target = walked(&fields, self.pointer, target);
        self.go(target, windows);
    }

    pub fn keep(&mut self, how: Keep, windows: &Windows) -> bool {
        self.follow(windows);
        self.kept = self.under.map(|under| (under.part, how));
        self.settle(windows);
        self.kept.is_some()
    }

    pub fn keeps_no_more(&mut self, windows: &Windows) {
        self.kept = None;
        self.follow(windows);
    }

    pub fn kept(&self) -> Option<Part> {
        self.kept.map(|(part, _)| part)
    }

    pub fn stands_still(&self) -> bool {
        matches!(self.kept, Some((_, Keep::Still)))
    }

    fn may_keep(&self, part: Part, how: Keep, drawn: &[Drawn], windows: &Windows) -> bool {
        if self.away || self.is_carrying() || !self.menus.is_empty() {
            return false;
        }
        let owner = |part| windows.owner(part);
        let (Some(owned), Some(on)) = (owner(part), self.on) else {
            return false;
        };
        let reaches = |drawn: &&Drawn| drawn.may_be_on(on);
        let there = drawn
            .iter()
            .filter(reaches)
            .any(|drawn| drawn.part == part && covers(drawn, self.pointer))
            && (how == Keep::Still
                || self.grab == Some(part)
                || self
                    .heard_of(owned, drawn, on, windows)
                    .is_some_and(|under| under.part == part));
        there && self.keyed().and_then(owner) == Some(owned)
    }

    fn heard_of(
        &self,
        owned: Owner,
        drawn: &[Drawn],
        on: PlaceId,
        windows: &Windows,
    ) -> Option<Under> {
        drawn
            .iter()
            .rev()
            .filter(|drawn| windows.owner(drawn.part) == Some(owned))
            .find_map(|drawn| heard(drawn, on, self.pointer, windows))
    }

    pub fn away(&mut self, away: bool, windows: &Windows) -> Released {
        self.follow(windows);
        if away == self.away {
            return Released::default();
        }
        self.away = away;
        if !away {
            self.settle(windows);
            return Released::default();
        }
        self.all_let_go(windows)
    }

    pub fn carry(&mut self, windows: &Windows) -> bool {
        self.follow(windows);
        if self.is_carrying() || self.sent.is_empty() {
            return false;
        }
        let held = self.held.iter();
        let by = held
            .flat_map(|(device, buttons)| buttons.iter().map(|button| (*device, *button)))
            .filter(|(_, button)| self.sent.contains(button))
            .collect();
        let out_of = self.grab.and_then(|part| window_of(windows, part));
        self.load = Some(Load { by, out_of });
        self.settle(windows);
        true
    }

    pub fn carries_no_more(&mut self, windows: &Windows) -> Released {
        self.follow(windows);
        if !self.is_carrying() {
            return Released::default();
        }
        self.all_let_go(windows)
    }

    pub fn is_carrying(&self) -> bool {
        self.load.is_some()
    }

    fn all_let_go(&mut self, windows: &Windows) -> Released {
        let to = self.under;
        let buttons: Vec<u32> = std::mem::take(&mut self.sent).into_iter().collect();
        let carried = self.ends(Carried::Cancelled);
        self.settle(windows);
        Released {
            to: if buttons.is_empty() { None } else { to },
            buttons,
            carried,
        }
    }

    fn ends(&mut self, how: Carried) -> Option<Carried> {
        self.load.take_if(|_| self.sent.is_empty()).map(|_| how)
    }

    pub fn over(&self, windows: &Windows) -> Option<WindowId> {
        let Some(load) = &self.load else {
            return self.under.and_then(|under| window_of(windows, under.part));
        };
        let drawn = windows.within_reach();
        load.out_of
            .filter(|id| drawn.iter().any(|drawn| drawn.part == Part::Window(*id)))
    }

    pub fn beneath(&self, windows: &Windows) -> Option<WindowId> {
        self.beneath
            .and_then(|under| window_of(windows, under.part))
    }

    pub fn is_held(&self) -> bool {
        self.grab.is_some() || self.is_carrying()
    }

    pub fn is_away(&self) -> bool {
        self.away
    }

    pub fn pressing(&self) -> &BTreeSet<u32> {
        &self.sent
    }

    pub fn pressed(&mut self, device: DeviceId, button: u32, windows: &Windows) -> Option<Press> {
        self.follow(windows);
        let known = self.held.get(&device);
        if known.is_some_and(|buttons| buttons.contains(&button) || buttons.len() >= BUTTONS) {
            return None;
        }
        if known.is_none() && self.held.len() >= DEVICES {
            return None;
        }
        let elsewhere = self.holds(button);
        self.held.entry(device).or_default().insert(button);
        if elsewhere {
            return None;
        }
        if self.away || self.is_carrying() {
            return Some(Press {
                to: None,
                raise: None,
            });
        }
        let Some(under) = self.under else {
            self.dismiss(windows);
            return Some(Press {
                to: None,
                raise: None,
            });
        };
        self.sent.insert(button);
        if self.grab.is_some() {
            return Some(Press {
                to: Some(under),
                raise: None,
            });
        }
        self.grab = Some(under.part);
        self.settle(windows);
        let raise = window_of(windows, under.part)
            .filter(|window| Some(*window) != self.focus && windows.laid().is_none());
        Some(Press {
            to: Some(under),
            raise,
        })
    }

    pub fn released(&mut self, device: DeviceId, button: u32, windows: &Windows) -> Released {
        self.follow(windows);
        let Some(buttons) = self.held.get_mut(&device) else {
            return Released::default();
        };
        if !buttons.remove(&button) {
            return Released::default();
        }
        if buttons.is_empty() {
            self.held.remove(&device);
        }
        let still = match &mut self.load {
            Some(load) => {
                !load.by.remove(&(device, button)) || load.by.iter().any(|(_, by)| *by == button)
            }
            None => self.holds(button),
        };
        if still || !self.sent.remove(&button) {
            return Released::default();
        }
        let to = self.under;
        let carried = self.ends(Carried::Dropped);
        self.settle(windows);
        Released {
            to,
            buttons: vec![button],
            carried,
        }
    }

    pub fn gone(&mut self, device: DeviceId, windows: &Windows) -> Released {
        self.follow(windows);
        let buttons = self.held.remove(&device).unwrap_or_default();
        match &self.load {
            Some(load) if load.by.iter().any(|(by, _)| *by == device) => self.all_let_go(windows),
            Some(_) => Released::default(),
            None => self.let_go(buttons, windows),
        }
    }

    pub fn paused(&mut self, windows: &Windows) -> Released {
        self.follow(windows);
        let buttons: BTreeSet<u32> = std::mem::take(&mut self.held)
            .into_values()
            .flatten()
            .collect();
        self.let_go(buttons, windows)
    }

    pub fn broken(&self, windows: &Windows) -> Option<Fault> {
        if self.held.len() > DEVICES
            || self
                .held
                .values()
                .any(|buttons| buttons.is_empty() || buttons.len() > BUTTONS)
        {
            return Some(Fault::Held);
        }
        if self.screens.as_slice() != windows.lit() {
            return Some(Fault::Stale);
        }
        match self.on {
            None if !self.screens.is_empty() => return Some(Fault::Astray),
            Some(_) if self.screens.is_empty() => return Some(Fault::Off),
            Some(on) => {
                let spot = self.screens.iter().find(|spot| spot.place == on);
                if !spot.is_some_and(|spot| within(spot, self.pointer)) {
                    return Some(Fault::Outside(on));
                }
            }
            None => {}
        }
        let drawn = windows.within_reach();
        if self.focus != windows.typed_in() || self.typed != windows.typed() {
            return Some(Fault::Focus);
        }
        let pressed = match &self.load {
            Some(load) => {
                let by: BTreeSet<u32> = load.by.iter().map(|(_, button)| *button).collect();
                by == self.sent
                    && load.by.iter().all(|(device, button)| {
                        let held = self.held.get(device);
                        held.is_some_and(|buttons| buttons.contains(button))
                    })
            }
            None => self.sent.iter().all(|button| self.holds(*button)),
        };
        let held = match self.grab {
            Some(grab) => !self.sent.is_empty() && drawn.iter().any(|drawn| drawn.part == grab),
            None => self.sent.is_empty() != self.is_carrying(),
        };
        if !pressed || !held {
            return Some(Fault::Grab);
        }
        if self.under != self.hovered(&drawn, windows)
            || self.beneath != self.reached(&drawn, windows)
        {
            return Some(Fault::Hover);
        }
        if self.menus.len() > MENUS || !self.chained(windows) {
            return Some(Fault::Menu);
        }
        if self.away && !self.sent.is_empty() {
            return Some(Fault::Away);
        }
        if self.is_carrying() && self.grab.is_some() {
            return Some(Fault::Carrying);
        }
        if self.kept.is_some_and(|(part, how)| {
            !self.may_keep(part, how, &drawn, windows) || self.grab.is_some_and(|grab| grab != part)
        }) {
            return Some(Fault::Kept);
        }
        None
    }

    fn chained(&self, windows: &Windows) -> bool {
        let popups = windows.popups();
        let mut below = None;
        for menu in &self.menus {
            let Some(popup) = popups.iter().find(|popup| popup.id == *menu) else {
                return false;
            };
            let follows = match (popup.above, below) {
                (Part::Window(_) | Part::Panel(_), None) => true,
                (Part::Popup(above), Some(below)) => above == below,
                _ => false,
            };
            if !follows || !self.lets(popup.owner) {
                return false;
            }
            below = Some(*menu);
        }
        true
    }

    fn dismiss(&mut self, windows: &Windows) {
        if self.menus.is_empty() {
            return;
        }
        self.close_menus();
        self.settle(windows);
    }

    fn close_menus(&mut self) {
        let menus = std::mem::take(&mut self.menus);
        self.dismissed.extend(menus.into_iter().rev());
        let over = self.dismissed.len().saturating_sub(DISMISSED);
        self.dismissed.drain(..over);
    }

    fn holds(&self, button: u32) -> bool {
        self.held.values().any(|buttons| buttons.contains(&button))
    }

    fn let_go(&mut self, buttons: BTreeSet<u32>, windows: &Windows) -> Released {
        let mut sent = Vec::new();
        for button in buttons {
            if !self.holds(button) && self.sent.remove(&button) {
                sent.push(button);
            }
        }
        let to = if sent.is_empty() { None } else { self.under };
        let carried = self.ends(Carried::Cancelled);
        self.settle(windows);
        Released {
            to,
            buttons: sent,
            carried,
        }
    }

    fn go(&mut self, target: Position, windows: &Windows) {
        if self.on.is_none() {
            return;
        }
        if let Some((place, point)) = nearest(&self.screens, target, self.on) {
            self.on = Some(place);
            self.pointer = point;
        }
        self.settle(windows);
    }

    fn place(&mut self, lit: &[Spot], windows: &Windows) {
        let was = self
            .on
            .and_then(|on| self.screens.iter().find(|spot| spot.place == on))
            .copied();
        let now = self
            .on
            .and_then(|on| lit.iter().find(|spot| spot.place == on))
            .copied();
        if let (Some(was), Some(now)) = (was, now) {
            self.pointer = rescaled(&was, &now, self.pointer);
            return;
        }
        let drawn = windows.within_reach();
        let keyed = windows
            .keyboard()
            .and_then(|id| drawn.iter().find(|drawn| drawn.part == Part::Window(id)));
        let home = keyed
            .and_then(|drawn| lit.iter().find(|spot| spot.place == drawn.on))
            .or(windows.main());
        self.on = home.map(|spot| spot.place);
        if let Some(home) = home {
            self.pointer = middle(home);
        }
    }

    fn settle(&mut self, windows: &Windows) {
        let drawn = windows.within_reach();
        let before = std::mem::replace(&mut self.focus, windows.typed_in());
        self.typed = windows.typed();
        let open = self
            .menus
            .iter()
            .take_while(|menu| windows.popups().iter().any(|popup| popup.id == **menu))
            .count();
        self.menus.truncate(open);
        let owned = self
            .menus
            .first()
            .and_then(|menu| windows.owner(Part::Popup(*menu)));
        if let Some(owned) = owned {
            let moved = self.focus.is_some() && self.focus != before;
            let left = matches!(owned, Owner::Panel(_)) && self.typed.is_none() && moved;
            if left || !self.lets(owned) {
                self.close_menus();
            }
        }
        if let Some(grab) = self.grab
            && !drawn.iter().any(|drawn| drawn.part == grab)
        {
            self.grab = None;
        }
        if self.is_carrying() {
            self.grab = None;
        } else if self.grab.is_none() || self.sent.is_empty() {
            self.grab = None;
            self.sent.clear();
        }
        self.kept = self
            .kept
            .filter(|(part, how)| self.may_keep(*part, *how, &drawn, windows));
        self.under = self.hovered(&drawn, windows);
        self.beneath = self.reached(&drawn, windows);
    }

    fn reached(&self, drawn: &[Drawn], windows: &Windows) -> Option<Under> {
        match self.on {
            Some(on) if !self.away && (self.grab.is_some() || !self.menus.is_empty()) => {
                self.topmost(drawn, on, self.pointer, windows)
            }
            _ => self.under,
        }
    }

    fn hovered(&self, drawn: &[Drawn], windows: &Windows) -> Option<Under> {
        if self.away {
            return None;
        }
        let on = self.on?;
        if let Some(menu) = self.menus.first()
            && !self.is_carrying()
        {
            let owned = windows.owner(Part::Popup(*menu))?;
            return self.heard_of(owned, drawn, on, windows);
        }
        if let Some(grab) = self.grab.or(self.kept()) {
            return drawn
                .iter()
                .find(|drawn| drawn.part == grab)
                .map(|drawn| local(drawn, self.pointer));
        }
        self.topmost(drawn, on, self.pointer, windows)
    }

    fn topmost(
        &self,
        drawn: &[Drawn],
        on: PlaceId,
        point: Position,
        windows: &Windows,
    ) -> Option<Under> {
        drawn
            .iter()
            .rev()
            .find_map(|drawn| heard(drawn, on, point, windows))
    }
}

fn heard(drawn: &Drawn, on: PlaceId, point: Position, windows: &Windows) -> Option<Under> {
    if !drawn.may_be_on(on) {
        return None;
    }
    let under = local(drawn, point);
    let hears = match under.part {
        Part::Panel(id) => windows.hears(id, under.at),
        Part::Window(_) | Part::Popup(_) => covers(drawn, point),
    };
    hears.then_some(under)
}

#[cfg(test)]
mod tests;

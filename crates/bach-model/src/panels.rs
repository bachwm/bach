use std::collections::BTreeMap;

use crate::input::{Position, UNIT};
use crate::layout::{Point, Size, Spot};
use crate::places::PlaceId;
use crate::rounds::Edges;
use crate::windows::{Drawn, Part, Rect, Refused};

pub const PANELS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PanelId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Layer {
    #[default]
    Background,
    Bottom,
    Top,
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Margin {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Zone {
    #[default]
    Avoids,
    Ignores,
    Takes(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Typing {
    #[default]
    Never,
    WhenClicked,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PanelWish {
    pub size: Size,
    pub edges: Edges,
    pub margin: Margin,
    pub zone: Zone,
    pub side: Option<Side>,
    pub layer: Layer,
    pub typing: Typing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listens {
    pub area: Rect,
    pub parts: Option<Vec<(bool, Rect)>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub id: PanelId,
    pub on: Option<PlaceId>,
    pub named: bool,
    pub wish: PanelWish,
    pub size: Option<Size>,
    pub told: Option<Size>,
    pub at: Point,
    pub hears: Option<Vec<Listens>>,
}

impl Panel {
    pub(crate) fn spot(&self, lit: &[Spot]) -> Option<(PlaceId, Point)> {
        self.size?;
        let on = self.on?;
        let lit = lit.iter().any(|spot| spot.place == on);
        lit.then_some((on, self.at))
    }
}

impl Listens {
    fn at(&self, at: Position) -> bool {
        let start = |start: i32| i64::from(start) * UNIT;
        let within = |rect: &Rect, at: Position| {
            let reaches = |from: i32, length: u32, at: i64| {
                at >= start(from) && at < start(from) + i64::from(length) * UNIT
            };
            reaches(rect.at.x, rect.size.width, at.x) && reaches(rect.at.y, rect.size.height, at.y)
        };
        let local = Position {
            x: at.x.saturating_sub(start(self.area.at.x)),
            y: at.y.saturating_sub(start(self.area.at.y)),
        };
        within(&self.area, at)
            && self.parts.as_ref().is_none_or(|parts| {
                let last = parts.iter().rev().find(|(_, part)| within(part, local));
                last.is_some_and(|(hears, _)| *hears)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Panels {
    list: Vec<Panel>,
    clicked: Option<PanelId>,
    free: BTreeMap<PlaceId, Rect>,
}

const LAYERS_DOWN: [Layer; 4] = [Layer::Overlay, Layer::Top, Layer::Bottom, Layer::Background];

fn near(far: i64) -> i32 {
    i32::try_from(far).unwrap_or(if far < 0 { i32::MIN } else { i32::MAX })
}

fn long(length: i64) -> u32 {
    u32::try_from(length.max(1)).unwrap_or(u32::MAX)
}

fn span(
    (start, room): (i32, u32),
    wanted: u32,
    (low, high): (bool, bool),
    (before, after): (i32, i32),
) -> (i32, u32) {
    let (start, room) = (i64::from(start), i64::from(room));
    let (before, after) = (i64::from(before), i64::from(after));
    if wanted == 0 {
        return (near(start + before), long(room - before - after));
    }
    let long = i64::from(wanted);
    let at = match (low, high) {
        (true, false) => start + before,
        (false, true) => start + room - long - after,
        _ => start + (room - long) / 2,
    };
    (near(at), wanted)
}

fn stands(wish: &PanelWish, bounds: Rect) -> Rect {
    let (x, width) = span(
        (bounds.at.x, bounds.size.width),
        wish.size.width,
        (wish.edges.left, wish.edges.right),
        (wish.margin.left, wish.margin.right),
    );
    let (y, height) = span(
        (bounds.at.y, bounds.size.height),
        wish.size.height,
        (wish.edges.top, wish.edges.bottom),
        (wish.margin.top, wish.margin.bottom),
    );
    Rect {
        at: Point { x, y },
        size: Size { width, height },
    }
}

fn along_side(wish: &PanelWish) -> Option<Side> {
    let Edges {
        top,
        bottom,
        left,
        right,
    } = wish.edges;
    let named = wish.side.filter(|side| match side {
        Side::Top => top,
        Side::Bottom => bottom,
        Side::Left => left,
        Side::Right => right,
    });
    named.or(match (top, bottom, left, right) {
        (true, false, left, right) if left == right => Some(Side::Top),
        (false, true, left, right) if left == right => Some(Side::Bottom),
        (top, bottom, true, false) if top == bottom => Some(Side::Left),
        (top, bottom, false, true) if top == bottom => Some(Side::Right),
        _ => None,
    })
}

fn left_by(wish: &PanelWish, free: Rect, whole: Size) -> Rect {
    let (Zone::Takes(zone), Some(side)) = (wish.zone, along_side(wish)) else {
        return free;
    };
    let margin = match side {
        Side::Top => wish.margin.top,
        Side::Bottom => wish.margin.bottom,
        Side::Left => wish.margin.left,
        Side::Right => wish.margin.right,
    };
    let taken = (i64::from(zone) + i64::from(margin)).max(0);
    let across = matches!(side, Side::Left | Side::Right);
    let (length, most) = if across {
        (free.size.width, whole.width)
    } else {
        (free.size.height, whole.height)
    };
    let rest = i64::from(length) - taken;
    if rest < i64::from(most.div_ceil(2)) {
        return free;
    }
    let mut free = free;
    match side {
        Side::Top => free.at.y = near(i64::from(free.at.y) + taken),
        Side::Left => free.at.x = near(i64::from(free.at.x) + taken),
        Side::Bottom | Side::Right => {}
    }
    if across {
        free.size.width = long(rest);
    } else {
        free.size.height = long(rest);
    }
    free
}

pub(crate) fn whole(spot: &Spot) -> Rect {
    Rect {
        at: Point { x: 0, y: 0 },
        size: spot.size,
    }
}

impl Panels {
    pub(crate) fn list(&self) -> &[Panel] {
        &self.list
    }

    pub(crate) fn free(&self, spot: &Spot) -> Rect {
        self.free.get(&spot.place).copied().unwrap_or(whole(spot))
    }

    pub(crate) fn open(
        &mut self,
        id: PanelId,
        on: Option<PlaceId>,
        named: bool,
    ) -> Result<(), Refused> {
        if self.list.iter().any(|panel| panel.id == id) {
            return Err(Refused::Known);
        }
        if self.list.len() >= PANELS {
            return Err(Refused::Full);
        }
        self.list.push(Panel {
            id,
            on,
            named,
            wish: PanelWish::default(),
            size: None,
            told: None,
            at: Point::default(),
            hears: None,
        });
        Ok(())
    }

    pub(crate) fn close(&mut self, gone: &[PanelId]) {
        self.list.retain(|panel| !gone.contains(&panel.id));
        if self.clicked.is_some_and(|clicked| gone.contains(&clicked)) {
            self.clicked = None;
        }
    }

    pub(crate) fn committed(
        &mut self,
        id: PanelId,
        wish: PanelWish,
        size: Option<Size>,
        lit: &[Spot],
    ) -> Result<(), Refused> {
        if size.is_some_and(|size| size.width == 0 || size.height == 0) {
            return Err(Refused::Empty);
        }
        let had = self.typed(lit) == Some(id);
        let found = self.list.iter_mut().find(|panel| panel.id == id);
        let panel = found.ok_or(Refused::Unknown)?;
        panel.wish = wish;
        panel.size = size;
        if had && size.is_some() && wish.typing == Typing::WhenClicked {
            self.clicked = Some(id);
        } else if self.clicked == Some(id) && (size.is_none() || wish.typing == Typing::Never) {
            self.clicked = None;
        }
        Ok(())
    }

    pub(crate) fn clicked(&mut self, id: Option<PanelId>) {
        let Some(id) = id else {
            self.clicked = None;
            return;
        };
        let listens = |panel: &Panel| panel.id == id && panel.wish.typing != Typing::Never;
        if self.list.iter().any(listens) {
            self.clicked = Some(id);
        }
    }

    pub(crate) fn arrange(&mut self, lit: &[Spot], home: Option<PlaceId>) {
        let dark = |on: Option<PlaceId>| !lit.iter().any(|spot| Some(spot.place) == on);
        for panel in &mut self.list {
            if !panel.named && dark(panel.on) && home.is_some() {
                panel.on = home;
            }
        }
        self.free.clear();
        for spot in lit {
            let mut free = whole(spot);
            for takes in [true, false] {
                for layer in LAYERS_DOWN {
                    for panel in &mut self.list {
                        let first = matches!(panel.wish.zone, Zone::Takes(zone) if zone > 0)
                            && along_side(&panel.wish).is_some();
                        let here = panel.on == Some(spot.place) && panel.wish.layer == layer;
                        if !here || first != takes {
                            continue;
                        }
                        let bounds = if panel.wish.zone == Zone::Ignores {
                            whole(spot)
                        } else {
                            free
                        };
                        let rect = stands(&panel.wish, bounds);
                        panel.at = rect.at;
                        panel.told = Some(rect.size);
                        if takes && panel.size.is_some() {
                            free = left_by(&panel.wish, free, spot.size);
                        }
                    }
                }
            }
            self.free.insert(spot.place, free);
        }
    }

    pub(crate) fn drawn(&self, lit: &[Spot]) -> Vec<(Layer, Drawn)> {
        let mut drawn: Vec<(Layer, Drawn)> = self
            .list
            .iter()
            .filter_map(|panel| {
                let spot = lit.iter().find(|spot| Some(spot.place) == panel.on)?;
                Some((
                    panel.wish.layer,
                    Drawn {
                        part: Part::Panel(panel.id),
                        on: spot.place,
                        at: Point {
                            x: spot.at.x.saturating_add(panel.at.x),
                            y: spot.at.y.saturating_add(panel.at.y),
                        },
                        size: panel.size?,
                        confined: true,
                    },
                ))
            })
            .collect();
        drawn.sort_by_key(|(layer, _)| *layer);
        drawn
    }

    pub(crate) fn spot(&self, id: PanelId, lit: &[Spot]) -> Option<(PlaceId, Point)> {
        let panel = self.list.iter().find(|panel| panel.id == id)?;
        panel.spot(lit)
    }

    pub(crate) fn typed(&self, lit: &[Spot]) -> Option<PanelId> {
        let seen = |panel: &&Panel| {
            let Some(size) = panel.size else {
                return false;
            };
            let shows = |start: i32, length: u32, screen: u32| {
                let start = i64::from(start);
                start < i64::from(screen) && start + i64::from(length) > 0
            };
            lit.iter().any(|spot| {
                Some(spot.place) == panel.on
                    && shows(panel.at.x, size.width, spot.size.width)
                    && shows(panel.at.y, size.height, spot.size.height)
            })
        };
        let holds =
            |panel: &&Panel| panel.wish.typing == Typing::Always && panel.wish.layer >= Layer::Top;
        self.list
            .iter()
            .filter(seen)
            .filter(holds)
            .max_by_key(|panel| panel.wish.layer)
            .or_else(|| {
                let clicked = |panel: &&Panel| Some(panel.id) == self.clicked;
                self.list.iter().filter(seen).find(clicked)
            })
            .map(|panel| panel.id)
    }

    pub(crate) fn listens(&mut self, id: PanelId, hears: Vec<Listens>) {
        if let Some(panel) = self.list.iter_mut().find(|panel| panel.id == id) {
            panel.hears = Some(hears);
        }
    }

    pub(crate) fn listening(&self, id: PanelId) -> Option<&[Listens]> {
        let panel = self.list.iter().find(|panel| panel.id == id)?;
        panel.hears.as_deref()
    }

    pub(crate) fn hears(&self, id: PanelId, at: Position) -> bool {
        let Some(panel) = self.list.iter().find(|panel| panel.id == id) else {
            return false;
        };
        let Some(listens) = &panel.hears else {
            let area = Rect {
                at: Point::default(),
                size: panel.size.unwrap_or_default(),
            };
            return Listens { area, parts: None }.at(at);
        };
        listens.iter().any(|listens| listens.at(at))
    }

    pub(crate) fn broken(&self, lit: &[Spot]) -> bool {
        let mut again = self.clone();
        again.arrange(lit, lit.first().map(|spot| spot.place));
        let twice = |(at, panel): (usize, &Panel)| {
            self.list
                .iter()
                .skip(at + 1)
                .any(|other| other.id == panel.id)
        };
        let clicked = self.clicked.is_some_and(|clicked| {
            !self
                .list
                .iter()
                .any(|panel| panel.id == clicked && panel.wish.typing != Typing::Never)
        });
        again != *self
            || clicked
            || self.list.len() > PANELS
            || self.list.iter().enumerate().any(twice)
    }
}

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use crate::input::Position;
use crate::layout::{Point, SCREENS, Size, Spot};
use crate::motion::{Animation, Backdrop, Overview, Pace, Passing, Row, Style, Thrown, View};
use crate::panels::{Layer, Listens, Panel, PanelId, PanelWish, Panels, whole};
use crate::places::PlaceId;

pub const WINDOWS: usize = 4096;
pub const POPUPS: usize = 4096;
pub const NEVER_A_SCREEN: Size = Size {
    width: 1280,
    height: 720,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub parent: Option<WindowId>,
    pub size: Option<Size>,
    pub least: Size,
    pub most: Size,
    pub asked: Option<Size>,
    pub place: Option<(PlaceId, Point)>,
    pub hidden: bool,
    pub unseen: bool,
    pub mapping: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Left {
    pub rank: usize,
    pub at: Point,
    pub mapping: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaving {
    pub on: PlaceId,
    pub lay: BTreeMap<WindowId, usize>,
    pub gone: BTreeMap<WindowId, Left>,
}

struct There {
    size: Size,
    mapping: u64,
    only_on: Option<PlaceId>,
}

impl Leaving {
    pub fn none(on: PlaceId) -> Leaving {
        Leaving {
            on,
            lay: BTreeMap::new(),
            gone: BTreeMap::new(),
        }
    }

    fn among(&self, all: Vec<Drawn>, there: &BTreeMap<WindowId, There>) -> Vec<Drawn> {
        let still = |(id, left): (&WindowId, &Left)| {
            let there = there.get(id)?;
            let one = Drawn {
                part: Part::Window(*id),
                on: self.on,
                at: left.at,
                size: there.size,
                confined: true,
            };
            let here = there.only_on.is_none_or(|only| only == self.on);
            (here && there.mapping == left.mapping).then_some((left.rank, one))
        };
        let mut left: Vec<(usize, Drawn)> = self.gone.iter().filter_map(still).collect();
        left.sort_by_key(|(rank, _)| *rank);
        let mut rank = None;
        let mut ranked = Vec::with_capacity(all.len());
        for one in all {
            if let Part::Window(id) = one.part {
                rank = self.lay.get(&id).copied();
            }
            ranked.push((rank, one));
        }
        let mut merged = Vec::with_capacity(ranked.len() + left.len());
        while let Some((rank, one)) = ranked.pop() {
            let over = |(left, _): &mut (usize, Drawn)| rank.is_some_and(|rank| *left > rank);
            while let Some((_, above)) = left.pop_if(over) {
                merged.push(above);
            }
            merged.push(one);
        }
        merged.extend(left.into_iter().rev().map(|(_, one)| one));
        merged.reverse();
        merged
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Shade {
    pub from: u32,
    pub to: u32,
}

impl Shade {
    pub const fn plain(color: u32) -> Shade {
        Shade {
            from: color,
            to: color,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Border {
    pub width: u32,
    pub focused: Shade,
    pub other: Shade,
    pub angle: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Halo {
    pub size: u32,
    pub color: u32,
    pub x: i32,
    pub y: i32,
}

impl Halo {
    pub fn drawn(self) -> Option<Halo> {
        (self.size > 0).then_some(self)
    }

    pub fn shines(&self) -> bool {
        self.color >> 24 > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opacity {
    pub focused: u32,
    pub other: u32,
}

impl Default for Opacity {
    fn default() -> Opacity {
        Opacity {
            focused: 100,
            other: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub border: Border,
    pub corners: u32,
    pub shadow: Halo,
    pub glow: Halo,
    pub opacity: Opacity,
    pub dimming: u32,
    pub blur: u32,
    pub real_blur: bool,
}

pub const BORDER_MOST: u32 = 32;
pub const CORNERS_MOST: u32 = 64;
pub const FULL_TURN: u32 = 360;
pub const HALO_MOST: u32 = 100;
pub const BLUR_MOST: u32 = 64;

pub fn premultiplied(color: u32) -> [f64; 4] {
    let [blue, green, red, alpha] = color.to_le_bytes();
    let alpha = f64::from(alpha) / 255.0;
    let times = |channel: u8| f64::from(channel) / 255.0 * alpha;
    [times(red), times(green), times(blue), alpha]
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Laid {
    pub stack: Vec<WindowId>,
    pub at: BTreeMap<WindowId, Point>,
    pub size: BTreeMap<WindowId, Size>,
    pub hidden: BTreeSet<WindowId>,
    pub unseen: BTreeSet<WindowId>,
    pub keyboard: Option<WindowId>,
    pub looks: BTreeMap<WindowId, Looks>,
    pub panels_on: Option<PlaceId>,
    pub apps_blur: u32,
    pub apps_real_blur: bool,
    pub paces: BTreeMap<Animation, Pace>,
    pub opens: Style,
    pub closes: Style,
    pub passes: Passing,
    pub views: BTreeMap<PlaceId, View>,
    pub rows: BTreeMap<PlaceId, Row>,
    pub only_on: BTreeMap<WindowId, PlaceId>,
    pub overviews: BTreeMap<PlaceId, Overview>,
    pub cards_run: BTreeMap<PlaceId, Thrown>,
    pub backdrop: Backdrop,
}

impl Laid {
    pub fn moves(&self) -> bool {
        !self.paces.is_empty()
            || !self.views.is_empty()
            || !self.rows.is_empty()
            || !self.overviews.is_empty()
    }

    pub fn shows_over(&self, place: PlaceId) -> bool {
        let overview = self.overviews.get(&place);
        overview.is_some_and(|overview| overview.opens())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PopupId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Window(WindowId),
    Popup(PopupId),
    Panel(PanelId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner {
    Window(WindowId),
    Panel(PanelId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub at: Point,
    pub size: Size,
}

impl Rect {
    pub fn shared_with(self, other: Rect) -> Option<Rect> {
        let along = |at: i32, long: u32, from: i32, other: u32| {
            let start = at.max(from);
            let ends = at
                .saturating_add_unsigned(long)
                .min(from.saturating_add_unsigned(other));
            let long = u32::try_from(i64::from(ends).saturating_sub(i64::from(start))).ok()?;
            (long > 0).then_some((start, long))
        };
        let (x, width) = along(self.at.x, self.size.width, other.at.x, other.size.width)?;
        let (y, height) = along(self.at.y, self.size.height, other.at.y, other.size.height)?;
        Some(Rect {
            at: Point { x, y },
            size: Size { width, height },
        })
    }

    pub fn without(self, other: Rect) -> Vec<Rect> {
        let Some(hole) = self.shared_with(other) else {
            return vec![self];
        };
        let corners = |rect: Rect| {
            let Rect { at, size } = rect;
            let right = at.x.saturating_add_unsigned(size.width);
            let bottom = at.y.saturating_add_unsigned(size.height);
            (at.x, at.y, right, bottom)
        };
        let part = |left: i32, top: i32, right: i32, bottom: i32| {
            let long = |from: i32, to: i32| (to > from).then(|| to.abs_diff(from));
            Some(Rect {
                at: Point { x: left, y: top },
                size: Size {
                    width: long(left, right)?,
                    height: long(top, bottom)?,
                },
            })
        };
        let (left, top, right, bottom) = corners(self);
        let (from, above, to, below) = corners(hole);
        let parts = [
            part(left, top, right, above),
            part(left, above, from, below),
            part(to, above, right, below),
            part(left, below, right, bottom),
        ];
        parts.into_iter().flatten().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Popup {
    pub id: PopupId,
    pub above: Part,
    pub owner: Owner,
    pub at: Point,
    pub size: Size,
    exact: Far,
}

impl Popup {
    pub fn over_its_window(&self) -> Point {
        near(self.exact)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Told {
    pub asks: Vec<Ask>,
    pub dismissed: Vec<PopupId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub window: WindowId,
    pub size: Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight {
    pub window: WindowId,
    pub on: PlaceId,
    pub area: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub part: Part,
    pub on: PlaceId,
    pub at: Point,
    pub size: Size,
    pub confined: bool,
}

impl Drawn {
    pub fn may_be_on(&self, place: PlaceId) -> bool {
        !self.confined || self.on == place
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Known,
    Full,
    Unknown,
    Empty,
    Bounds,
    Loop,
    Unseen,
    Managed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Many,
    Twice(WindowId),
    Orphan(WindowId),
    Under(WindowId),
    Placed(WindowId),
    Waits(WindowId),
    Nowhere(WindowId),
    Astray(WindowId),
    Asked(WindowId),
    Loose(PopupId),
    Laid(WindowId),
    Stale(WindowId),
    Order,
    Circle(WindowId),
    Kept(WindowId),
    Panels,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Windows {
    stack: Vec<Window>,
    popups: Vec<Popup>,
    lit: Vec<Spot>,
    last: Size,
    laid: Option<Laid>,
    kept: Option<WindowId>,
    panels: Panels,
    dark: Vec<PlaceId>,
    main: Option<PlaceId>,
}

impl Default for Windows {
    fn default() -> Windows {
        Windows {
            stack: Vec::new(),
            popups: Vec::new(),
            lit: Vec::new(),
            last: NEVER_A_SCREEN,
            laid: None,
            kept: None,
            panels: Panels::default(),
            dark: Vec::new(),
            main: None,
        }
    }
}

fn one(wanted: u32, room: u32, least: u32, most: u32) -> u32 {
    let within = if most == 0 { wanted } else { wanted.min(most) };
    within.min(room).max(least).max(1)
}

fn over(size: Size, room: Size) -> bool {
    size.width > room.width || size.height > room.height
}

fn ask(window: &Window, room: Size) -> Option<Size> {
    let size = window.size?;
    let standing = window.asked.unwrap_or(size);
    let outside =
        |wanted: u32, least: u32, most: u32| wanted < least || (most != 0 && wanted > most);
    let obeys = window.asked.is_none_or(|asked| {
        !outside(asked.width, window.least.width, window.most.width)
            && !outside(asked.height, window.least.height, window.most.height)
    });
    if obeys && !over(size, room) && !over(standing, room) {
        return window.asked;
    }
    let width = if size.width > room.width {
        room.width
    } else {
        standing.width
    };
    let height = if size.height > room.height {
        room.height
    } else {
        standing.height
    };
    Some(Size {
        width: one(width, room.width, window.least.width, window.most.width),
        height: one(height, room.height, window.least.height, window.most.height),
    })
}

fn along(at: i32, size: u32, start: i32, room: u32) -> i32 {
    let (at, size, room) = (i64::from(at), i64::from(size), i64::from(room));
    let start = i64::from(start);
    let rests = if size > room {
        start
    } else if at < start || at + size > start + room {
        start + (room - size) / 2
    } else {
        at
    };
    i32::try_from(rests).unwrap_or(0)
}

fn rests(at: Point, size: Size, free: Rect) -> Point {
    Point {
        x: along(at.x, size.width, free.at.x, free.size.width),
        y: along(at.y, size.height, free.at.y, free.size.height),
    }
}

pub(crate) fn hides(at: Point, size: Size, spot: &Spot) -> bool {
    let over = |at: i32, size: u32, from: i32, room: u32| {
        at <= from && i64::from(at) + i64::from(size) >= i64::from(from) + i64::from(room)
    };
    over(at.x, size.width, spot.at.x, spot.size.width)
        && over(at.y, size.height, spot.at.y, spot.size.height)
}

const OUTSIDE: Point = Point { x: -1, y: -1 };
const NO_BOUND: Size = Size {
    width: 0,
    height: 0,
};

fn add(one: Point, other: Point) -> Point {
    Point {
        x: one.x.saturating_add(other.x),
        y: one.y.saturating_add(other.y),
    }
}

type Far = (i64, i64);

fn far(point: Point) -> Far {
    (i64::from(point.x), i64::from(point.y))
}

fn plus(one: Far, other: Far) -> Far {
    (one.0.saturating_add(other.0), one.1.saturating_add(other.1))
}

fn minus(one: Far, other: Far) -> Far {
    (one.0.saturating_sub(other.0), one.1.saturating_sub(other.1))
}

fn near(far: Far) -> Point {
    let near = |far: i64| i32::try_from(far).unwrap_or(if far < 0 { i32::MIN } else { i32::MAX });
    Point {
        x: near(far.0),
        y: near(far.1),
    }
}

fn overlap(at: Point, size: Size, spot: &Spot) -> u64 {
    let span = |at: i32, size: u32, from: i32, room: u32| {
        let start = i64::from(at).max(i64::from(from));
        let end = (i64::from(at) + i64::from(size)).min(i64::from(from) + i64::from(room));
        u64::try_from(end.saturating_sub(start)).unwrap_or(0)
    };
    span(at.x, size.width, spot.at.x, spot.size.width).saturating_mul(span(
        at.y,
        size.height,
        spot.at.y,
        spot.size.height,
    ))
}

fn laid_on(
    lit: &[Spot],
    at: Point,
    size: Size,
    only: Option<&PlaceId>,
) -> Option<(PlaceId, Point)> {
    let mut screens = lit.iter();
    let screen = match only {
        Some(only) => screens.find(|spot| spot.place == *only)?,
        None => {
            screens.max_by_key(|spot| (overlap(at, size, spot), std::cmp::Reverse(spot.place)))?
        }
    };
    Some((screen.place, near(minus(far(at), far(screen.at)))))
}

type Stood = BTreeMap<Owner, Option<(PlaceId, Point)>>;

impl Windows {
    pub fn new() -> Windows {
        Windows::default()
    }

    pub fn len(&self) -> usize {
        self.stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    pub fn stack(&self) -> &[Window] {
        &self.stack
    }

    pub fn lit(&self) -> &[Spot] {
        &self.lit
    }

    pub fn get(&self, id: WindowId) -> Option<&Window> {
        self.stack.iter().find(|window| window.id == id)
    }

    pub fn popups(&self) -> &[Popup] {
        &self.popups
    }

    pub fn looks(&self, id: WindowId) -> Looks {
        let laid = self.laid.as_ref();
        let looks = laid.and_then(|laid| laid.looks.get(&id));
        looks.copied().unwrap_or_default()
    }

    pub fn look(&self, id: WindowId, active: bool) -> [f64; 3] {
        let share = |percent: u32| f64::from(percent.min(100)) / 100.0;
        let looks = self.looks(id);
        if active {
            let glow = looks.glow.drawn().map_or(0.0, |glow| {
                let [_, _, _, alpha] = premultiplied(glow.color);
                alpha
            });
            [1.0, share(looks.opacity.focused), glow]
        } else {
            [1.0 - share(looks.dimming), share(looks.opacity.other), 0.0]
        }
    }

    pub fn edge(&self, id: WindowId, active: bool) -> Option<[f64; 8]> {
        let border = self.looks(id).border;
        if border.width == 0 {
            return None;
        }
        let shade = if active { border.focused } else { border.other };
        let [a, b, c, d] = premultiplied(shade.from);
        let [e, f, g, h] = premultiplied(shade.to);
        Some([a, b, c, d, e, f, g, h])
    }

    pub fn apps_blur(&self) -> Option<u32> {
        let size = self.laid.as_ref()?.apps_blur;
        (size > 0).then_some(size)
    }

    pub fn apps_real_blur(&self) -> bool {
        self.laid.as_ref().is_some_and(|laid| laid.apps_real_blur)
    }

    pub fn laid(&self) -> Option<&Laid> {
        self.laid.as_ref()
    }

    pub fn keyboard(&self) -> Option<WindowId> {
        let shown = |id: &WindowId| self.get(*id).is_some_and(|window| self.shows(window));
        match &self.laid {
            Some(laid) => laid.keyboard.filter(shown),
            None => self.kept.filter(shown).or_else(|| {
                self.stack
                    .iter()
                    .rev()
                    .find(|window| self.shows(window))
                    .map(|window| window.id)
            }),
        }
    }

    pub fn has_an_overview(&self) -> bool {
        self.lit.iter().any(|spot| self.shows_over(spot.place))
    }

    fn shows_over(&self, place: PlaceId) -> bool {
        let laid = self.laid.as_ref();
        laid.is_some_and(|laid| laid.shows_over(place))
    }

    pub fn typed_in(&self) -> Option<WindowId> {
        self.keyboard().filter(|_| !self.has_an_overview())
    }

    pub fn active(&self) -> Option<WindowId> {
        self.typed_in().filter(|_| self.typed().is_none())
    }

    pub fn looked_at(&self) -> Option<WindowId> {
        if self.has_an_overview() {
            self.keyboard()
        } else {
            self.active()
        }
    }

    pub fn panels(&self) -> &[Panel] {
        self.panels.list()
    }

    pub fn typed(&self) -> Option<PanelId> {
        self.panels.typed(&self.lit)
    }

    pub fn free(&self, place: PlaceId) -> Option<Rect> {
        self.screen(place).map(|spot| self.panels.free(spot))
    }

    pub(crate) fn listening(&self, id: PanelId) -> Option<&[Listens]> {
        self.panels.listening(id)
    }

    pub(crate) fn hears(&self, id: PanelId, at: Position) -> bool {
        self.panels.hears(id, at)
    }

    pub fn active_screen(&self, near: Option<PlaceId>) -> Option<PlaceId> {
        let typing = match self.typed() {
            Some(id) => self
                .panels()
                .iter()
                .find(|panel| panel.id == id)
                .and_then(|panel| panel.on),
            None => self
                .keyboard()
                .and_then(|id| self.get(id))
                .and_then(|window| window.place)
                .map(|(on, _)| on),
        };
        let chosen = self.laid.as_ref().and_then(|laid| laid.panels_on);
        [chosen, typing, near]
            .into_iter()
            .flatten()
            .find(|place| self.lights(*place))
            .or(self.first_lit())
    }

    pub fn open_panel(
        &mut self,
        id: PanelId,
        on: Option<PlaceId>,
        near: Option<PlaceId>,
    ) -> Result<(), Refused> {
        let here = on.or_else(|| self.active_screen(near));
        self.panels.open(id, here, on.is_some())?;
        self.arrange_panels();
        Ok(())
    }

    pub fn dark(&mut self, places: &[PlaceId]) {
        self.dark = places.iter().take(SCREENS + SCREENS).copied().collect();
    }

    pub fn main_is(&mut self, place: Option<PlaceId>) -> bool {
        std::mem::replace(&mut self.main, place) != place
    }

    pub(crate) fn main(&self) -> Option<&Spot> {
        self.main
            .and_then(|place| self.screen(place))
            .or(self.lit.first())
    }

    pub(crate) fn lights(&self, place: PlaceId) -> bool {
        self.screen(place).is_some() && !self.dark.contains(&place)
    }

    fn first_lit(&self) -> Option<PlaceId> {
        let main = self.main().map(|spot| spot.place);
        let places = self.lit.iter().map(|spot| spot.place);
        main.into_iter()
            .chain(places)
            .find(|place| self.lights(*place))
            .or(main)
    }

    fn arrange_panels(&mut self) {
        let home = self
            .home()
            .filter(|home| self.lights(*home))
            .or(self.first_lit());
        self.panels.arrange(&self.lit, home);
    }

    pub fn open_panel_again(
        &mut self,
        id: PanelId,
        on: Option<PlaceId>,
        named: bool,
    ) -> Result<(), Refused> {
        self.panels.open(id, on, named)?;
        self.arrange_panels();
        Ok(())
    }

    pub fn panel_committed(
        &mut self,
        id: PanelId,
        wish: PanelWish,
        size: Option<Size>,
    ) -> Result<Told, Refused> {
        let stood = self.stood();
        self.panels.committed(id, wish, size, &self.lit)?;
        Ok(self.rearrange(&stood))
    }

    pub fn panel_listens(&mut self, id: PanelId, hears: Vec<Listens>) {
        self.panels.listens(id, hears);
    }

    pub fn close_panels(&mut self, gone: &[PanelId]) -> Told {
        let stood = self.stood();
        self.panels.close(gone);
        self.rearrange(&stood)
    }

    pub fn clicked(&mut self, part: Option<Part>) {
        self.panels
            .clicked(match part.and_then(|part| self.owner(part)) {
                Some(Owner::Panel(id)) => Some(id),
                Some(Owner::Window(_)) | None => None,
            });
    }

    fn rearrange(&mut self, stood: &Stood) -> Told {
        let before: Vec<Rect> = self.lit.iter().map(|spot| self.panels.free(spot)).collect();
        self.arrange_panels();
        let mut after = self.lit.iter().map(|spot| self.panels.free(spot));
        let asks = if before.iter().copied().eq(after.by_ref()) {
            Vec::new()
        } else {
            let all: Vec<WindowId> = self.stack.iter().map(|window| window.id).collect();
            self.settle(&all)
        };
        self.told(asks, stood)
    }

    fn typing_moves(&mut self, before: Option<WindowId>) {
        let now = self.keyboard();
        if now.is_some() && now != before {
            self.panels.clicked(None);
        }
    }

    pub fn unseen(&self, id: WindowId) -> bool {
        self.get(id).is_some_and(|window| window.unseen)
    }

    pub fn shows_unseen(&self) -> bool {
        self.stack
            .iter()
            .any(|window| window.unseen && self.shows(window))
    }

    pub fn standing(&self) -> Laid {
        if let Some(laid) = &self.laid {
            return laid.clone();
        }
        let mut laid = Laid {
            stack: self.stack.iter().map(|window| window.id).collect(),
            keyboard: self.keyboard(),
            ..Laid::default()
        };
        for window in &self.stack {
            if let Some(size) = window.asked {
                laid.size.insert(window.id, size);
            }
            if window.hidden {
                laid.hidden.insert(window.id);
            }
            if window.unseen {
                laid.unseen.insert(window.id);
            }
            let on = window.place.filter(|_| window.size.is_some());
            if let Some((on, at)) = on
                && let Some(screen) = self.screen(on)
            {
                laid.at.insert(window.id, add(screen.at, at));
            }
        }
        laid
    }

    pub fn lay(&mut self, laid: Laid) -> Told {
        let typing = self.keyboard();
        let stood = self.stood();
        let known: BTreeSet<WindowId> = self.stack.iter().map(|window| window.id).collect();
        let mut listed = BTreeSet::new();
        let stack: Vec<WindowId> = laid
            .stack
            .into_iter()
            .filter(|id| known.contains(id) && listed.insert(*id))
            .collect();
        let mut ordered: Vec<Window> = stack
            .iter()
            .filter_map(|id| self.get(*id).copied())
            .collect();
        ordered.extend(
            self.stack
                .iter()
                .filter(|window| !listed.contains(&window.id))
                .copied(),
        );
        self.stack = ordered;
        self.kept = None;
        self.laid = Some(Laid {
            stack,
            at: laid
                .at
                .into_iter()
                .filter(|(id, _)| known.contains(id))
                .collect(),
            size: laid
                .size
                .into_iter()
                .filter(|(id, _)| known.contains(id))
                .collect(),
            hidden: laid
                .hidden
                .into_iter()
                .filter(|id| known.contains(id))
                .collect(),
            unseen: laid
                .unseen
                .into_iter()
                .filter(|id| known.contains(id))
                .collect(),
            keyboard: laid.keyboard.filter(|id| known.contains(id)),
            looks: laid
                .looks
                .into_iter()
                .filter(|(id, _)| known.contains(id))
                .collect(),
            panels_on: laid.panels_on,
            apps_blur: laid.apps_blur,
            apps_real_blur: laid.apps_real_blur,
            paces: laid.paces,
            opens: laid.opens,
            closes: laid.closes,
            passes: laid.passes,
            views: laid.views,
            rows: laid.rows,
            only_on: laid
                .only_on
                .into_iter()
                .filter(|(id, _)| known.contains(id))
                .collect(),
            overviews: laid.overviews,
            cards_run: laid.cards_run,
            backdrop: laid.backdrop,
        });
        self.follow();
        self.typing_moves(typing);
        self.told(Vec::new(), &stood)
    }

    pub fn lay_panels_on(&mut self, place: Option<PlaceId>) {
        if let Some(laid) = &mut self.laid {
            laid.panels_on = place;
        }
    }

    pub fn lay_keyboard(&mut self, keyboard: Option<WindowId>) -> Told {
        let typing = self.keyboard();
        let known = keyboard.is_none_or(|id| self.get(id).is_some());
        if let Some(laid) = &mut self.laid
            && known
        {
            laid.keyboard = keyboard;
        }
        self.typing_moves(typing);
        Told::default()
    }

    pub fn unlay(&mut self) -> Told {
        let Some(laid) = self.laid.take() else {
            return Told::default();
        };
        let stood = self.stood();
        let home = self.home();
        for window in &mut self.stack {
            if window.size.is_none() {
                continue;
            }
            window.asked = laid.size.get(&window.id).copied();
            if window.place.is_none() {
                window.place = home.map(|home| (home, OUTSIDE));
            }
        }
        self.families();
        let focused = laid
            .keyboard
            .and_then(|id| self.get(id))
            .filter(|window| self.spot(window).is_some() && window.size.is_some())
            .map(|window| window.id);
        if let Some(focused) = focused.filter(|focused| self.keyboard() != Some(*focused)) {
            self.lift(focused, None);
            if self.keyboard() != Some(focused) {
                self.kept = Some(focused);
            }
        }
        let all: Vec<WindowId> = self.stack.iter().map(|window| window.id).collect();
        let asks = self.settle(&all);
        self.told(asks, &stood)
    }

    pub fn drawn(&self) -> Vec<Drawn> {
        self.drawn_with(&[], |_| false)
    }

    pub fn within_reach(&self) -> Vec<Drawn> {
        let mut windows = self.windows_drawn(&[]);
        if self.has_an_overview() {
            windows.retain(|one| !self.shows_over(one.on));
            windows.iter_mut().for_each(|one| one.confined = true);
        }
        self.among_panels(windows, |place| self.shows_over(place))
    }

    pub fn in_sight(&self) -> Vec<Sight> {
        let screens = self.lit.iter().map(|spot| {
            let screen = Rect {
                at: spot.at,
                size: spot.size,
            };
            (spot.place, (screen, vec![screen]))
        });
        let mut screens: BTreeMap<PlaceId, (Rect, Vec<Rect>)> = screens.collect();
        let mut sights = Vec::new();
        for drawn in self.drawn().into_iter().rev() {
            let Part::Window(window) = drawn.part else {
                continue;
            };
            let Some((screen, free)) = screens.get_mut(&drawn.on) else {
                continue;
            };
            let whole = Rect {
                at: drawn.at,
                size: drawn.size,
            };
            let Some(area) = whole.shared_with(*screen) else {
                continue;
            };
            if free.iter().any(|part| part.shared_with(area).is_some()) {
                *free = free.iter().flat_map(|part| part.without(area)).collect();
                sights.push(Sight {
                    window,
                    on: drawn.on,
                    area,
                });
            }
        }
        sights
    }

    pub(crate) fn drawn_with(
        &self,
        leaving: &[&Leaving],
        over: impl Fn(PlaceId) -> bool,
    ) -> Vec<Drawn> {
        self.among_panels(self.windows_drawn(leaving), over)
    }

    fn among_panels(&self, windows: Vec<Drawn>, stay: impl Fn(PlaceId) -> bool) -> Vec<Drawn> {
        if self.panels.list().is_empty() {
            return windows;
        }
        let typed = self.typed().map(Part::Panel);
        let mut drawn = Vec::new();
        let mut bars = Vec::new();
        let mut over = Vec::new();
        for (layer, panel) in self.panels.drawn(&self.lit) {
            match layer {
                Layer::Background | Layer::Bottom => drawn.push(panel),
                Layer::Top if Some(panel.part) != typed => bars.push(panel),
                Layer::Top | Layer::Overlay => over.push(panel),
            }
        }
        for part in windows {
            if matches!(part.part, Part::Window(_)) {
                for spot in self.lit.iter().filter(|spot| !stay(spot.place)) {
                    if part.may_be_on(spot.place) && hides(part.at, part.size, spot) {
                        drawn.extend(bars.extract_if(.., |bar| bar.on == spot.place));
                    }
                }
            }
            drawn.push(part);
        }
        drawn.extend(bars);
        drawn.extend(over);
        self.panel_popups_drawn(&mut drawn);
        drawn
    }

    fn panel_popups_drawn(&self, drawn: &mut Vec<Drawn>) {
        let corners: BTreeMap<PanelId, (PlaceId, Far)> = drawn
            .iter()
            .filter_map(|drawn| match drawn.part {
                Part::Panel(id) => Some((id, (drawn.on, far(drawn.at)))),
                Part::Window(_) | Part::Popup(_) => None,
            })
            .collect();
        for popup in &self.popups {
            let Owner::Panel(id) = popup.owner else {
                continue;
            };
            let Some((on, corner)) = corners.get(&id) else {
                continue;
            };
            drawn.push(Drawn {
                part: Part::Popup(popup.id),
                on: *on,
                at: near(plus(*corner, popup.exact)),
                size: popup.size,
                confined: true,
            });
        }
    }

    pub fn window_drawn(&self, id: WindowId) -> Option<Rect> {
        let window = self.get(id).filter(|window| self.shows(window))?;
        Some(Rect {
            at: near(self.desk(window)?),
            size: window.size?,
        })
    }

    pub(crate) fn waiting_on(&self, on: PlaceId, wanted: impl Fn(WindowId) -> bool) -> Leaving {
        let places = self.laid.as_ref().map(|laid| &laid.at);
        let ranked = || self.stack.iter().enumerate();
        let gone = ranked().filter(|(_, one)| one.size.is_some() && wanted(one.id));
        let gone = gone.filter_map(|(rank, window)| {
            let at = *places?.get(&window.id)?;
            let mapping = window.mapping;
            Some((window.id, Left { rank, at, mapping }))
        });
        Leaving {
            on,
            lay: ranked().map(|(rank, one)| (one.id, rank)).collect(),
            gone: gone.collect(),
        }
    }

    pub(crate) fn mappings(&self) -> BTreeMap<WindowId, u64> {
        let there = self.stack.iter().filter(|window| window.size.is_some());
        there.map(|window| (window.id, window.mapping)).collect()
    }

    fn windows_drawn(&self, leaving: &[&Leaving]) -> Vec<Drawn> {
        let mut above: BTreeMap<WindowId, Vec<&Popup>> = BTreeMap::new();
        for popup in &self.popups {
            if let Owner::Window(window) = popup.owner {
                above.entry(window).or_default().push(popup);
            }
        }
        let mut drawn = Vec::new();
        for window in self.stack.iter() {
            if window.hidden {
                continue;
            }
            let (Some((on, _)), Some(size)) = (window.place, window.size) else {
                continue;
            };
            let Some(corner) = self.desk(window) else {
                continue;
            };
            let at = near(corner);
            let laid = self.laid.as_ref();
            let confined = laid.is_some_and(|laid| laid.only_on.contains_key(&window.id));
            drawn.push(Drawn {
                part: Part::Window(window.id),
                on,
                at,
                size,
                confined,
            });
            for popup in above.get(&window.id).into_iter().flatten() {
                drawn.push(Drawn {
                    part: Part::Popup(popup.id),
                    on,
                    at: near(plus(corner, popup.exact)),
                    size: popup.size,
                    confined,
                });
            }
        }
        if leaving.is_empty() {
            return drawn;
        }
        let only_on = |id| self.laid.as_ref()?.only_on.get(&id).copied();
        let there = self.stack.iter().filter_map(|one| {
            let there = There {
                size: one.size?,
                mapping: one.mapping,
                only_on: only_on(one.id),
            };
            Some((one.id, there))
        });
        let there: BTreeMap<WindowId, There> = there.collect();
        for left in leaving {
            drawn = left.among(drawn, &there);
        }
        drawn
    }

    pub fn within(&self, above: Part) -> Option<Rect> {
        let (owner, corner) = self.corner(above)?;
        let (screen, desk, room) = match owner {
            Owner::Window(id) => {
                let window = self.get(id)?;
                let (on, _) = window.place?;
                let screen = self.screen(on)?;
                let desk = self.desk(window)?;
                let room = if hides(near(desk), window.size?, screen) {
                    whole(screen)
                } else {
                    self.panels.free(screen)
                };
                (screen, desk, room)
            }
            Owner::Panel(id) => {
                let (on, at) = self.panels.spot(id, &self.lit)?;
                let screen = self.screen(on)?;
                (screen, plus(far(screen.at), far(at)), whole(screen))
            }
        };
        let room_at = plus(far(screen.at), far(room.at));
        Some(Rect {
            at: near(minus(minus(room_at, desk), corner)),
            size: room.size,
        })
    }

    pub fn pop(&mut self, id: PopupId, above: Part, rect: Rect) -> Result<(), Refused> {
        if rect.size.width == 0 || rect.size.height == 0 {
            return Err(Refused::Empty);
        }
        if self.popups.iter().any(|popup| popup.id == id) {
            return Err(Refused::Known);
        }
        let (owner, corner) = self.corner(above).ok_or(Refused::Unknown)?;
        if self.stands(owner).is_none() {
            return Err(Refused::Unseen);
        }
        if self.popups.len() >= POPUPS {
            return Err(Refused::Full);
        }
        let exact = plus(corner, far(rect.at));
        self.popups.push(Popup {
            id,
            above,
            owner,
            at: near(exact),
            size: rect.size,
            exact,
        });
        Ok(())
    }

    pub fn moved(&mut self, id: PopupId, rect: Rect) -> Result<(), Refused> {
        if rect.size.width == 0 || rect.size.height == 0 {
            return Err(Refused::Empty);
        }
        let was = self.popups.iter().find(|popup| popup.id == id);
        let was = *was.ok_or(Refused::Unknown)?;
        let (_, corner) = self.corner(was.above).ok_or(Refused::Unknown)?;
        let exact = plus(corner, far(rect.at));
        let by = minus(exact, was.exact);
        let mut family = BTreeSet::from([id]);
        for popup in &mut self.popups {
            if popup.id == id {
                popup.exact = exact;
                popup.at = near(exact);
                popup.size = rect.size;
            } else if matches!(popup.above, Part::Popup(above) if family.contains(&above)) {
                family.insert(popup.id);
                popup.exact = plus(popup.exact, by);
                popup.at = near(popup.exact);
            }
        }
        Ok(())
    }

    pub fn closed(&mut self, id: PopupId) -> Result<Vec<PopupId>, Refused> {
        if !self.popups.iter().any(|popup| popup.id == id) {
            return Err(Refused::Unknown);
        }
        let mut gone = self.dismiss(|popup| popup.id == id);
        gone.retain(|gone| *gone != id);
        Ok(gone)
    }

    pub fn room(&self, id: WindowId) -> Option<Size> {
        let window = self.get(id)?;
        let on = window.place.map(|(on, _)| on).or(self.home());
        Some(
            on.and_then(|on| self.screen(on))
                .map_or(self.last, |screen| self.panels.free(screen).size),
        )
    }

    pub fn open(&mut self, id: WindowId) -> Result<(), Refused> {
        if self.get(id).is_some() {
            return Err(Refused::Known);
        }
        if self.stack.len() >= WINDOWS {
            return Err(Refused::Full);
        }
        self.stack.push(Window {
            id,
            parent: None,
            size: None,
            least: NO_BOUND,
            most: NO_BOUND,
            asked: None,
            place: None,
            hidden: false,
            unseen: false,
            mapping: 0,
        });
        Ok(())
    }

    pub fn hide_from_capture(&mut self, id: WindowId) -> bool {
        if self.laid.is_some() {
            return false;
        }
        self.window(id).map(|window| window.unseen = true).is_some()
    }

    pub fn close(&mut self, id: WindowId) -> Result<Told, Refused> {
        let gone = *self.get(id).ok_or(Refused::Unknown)?;
        self.stack.retain(|window| window.id != id);
        if self.kept == Some(id) {
            self.kept = None;
        }
        if let Some(laid) = &mut self.laid {
            laid.stack.retain(|window| *window != id);
            laid.at.remove(&id);
            laid.size.remove(&id);
            laid.hidden.remove(&id);
            laid.unseen.remove(&id);
            laid.looks.remove(&id);
            laid.only_on.remove(&id);
            if laid.keyboard == Some(id) {
                laid.keyboard = None;
            }
        }
        for window in &mut self.stack {
            if window.parent == Some(id) {
                window.parent = gone.parent;
            }
        }
        Ok(Told {
            asks: Vec::new(),
            dismissed: self.dismiss(|popup| popup.owner == Owner::Window(id)),
        })
    }

    pub fn bounds(&mut self, id: WindowId, least: Size, most: Size) -> Result<Told, Refused> {
        let crossed = |least: u32, most: u32| most != 0 && least > most;
        if crossed(least.width, most.width) || crossed(least.height, most.height) {
            return Err(Refused::Bounds);
        }
        self.get(id).ok_or(Refused::Unknown)?;
        let stood = self.stood();
        if let Some(window) = self.window(id) {
            window.least = least;
            window.most = most;
        }
        let asks = self.settle(&[id]);
        Ok(self.told(asks, &stood))
    }

    pub fn sized(&mut self, id: WindowId, size: Option<Size>) -> Result<Told, Refused> {
        if size.is_some_and(|size| size.width == 0 || size.height == 0) {
            return Err(Refused::Empty);
        }
        let before = self.get(id).ok_or(Refused::Unknown)?.size;
        let typing = self.keyboard();
        let stood = self.stood();
        let asks = match (before, size) {
            (None, None) => Vec::new(),
            (Some(_), None) => {
                let above = self.get(id).and_then(|window| window.parent);
                for window in &mut self.stack {
                    if window.id == id {
                        if self.kept == Some(id) {
                            self.kept = None;
                        }
                        window.size = None;
                        window.mapping = window.mapping.wrapping_add(1);
                        window.asked = None;
                        window.place = None;
                        window.parent = None;
                        window.least = NO_BOUND;
                        window.most = NO_BOUND;
                        window.hidden = false;
                    } else if window.parent == Some(id) {
                        window.parent = above;
                    }
                }
                self.follow();
                Vec::new()
            }
            (_, Some(_)) if self.laid.is_some() => {
                if let Some(window) = self.window(id) {
                    window.size = size;
                }
                self.follow();
                self.typing_moves(typing);
                Vec::new()
            }
            (None, Some(_)) => {
                self.kept = None;
                let on = self.home();
                if let Some(window) = self.window(id) {
                    window.size = size;
                    window.place = on.map(|on| (on, OUTSIDE));
                }
                self.lift(id, None);
                self.typing_moves(typing);
                self.settle(&[id])
            }
            (Some(_), Some(_)) => {
                if let Some(window) = self.window(id) {
                    window.size = size;
                }
                self.settle(&[id])
            }
        };
        Ok(self.told(asks, &stood))
    }

    pub fn parent(&mut self, id: WindowId, parent: Option<WindowId>) -> Result<(), Refused> {
        self.get(id).ok_or(Refused::Unknown)?;
        if parent == Some(id) {
            return Err(Refused::Loop);
        }
        let shown = match parent {
            Some(parent) => self.get(parent).ok_or(Refused::Unknown)?.size.is_some(),
            None => false,
        };
        let parent = parent.filter(|_| shown);
        if parent.is_some_and(|parent| self.line(parent).contains(&id)) {
            return Err(Refused::Loop);
        }
        if let Some(window) = self.window(id) {
            window.parent = parent;
        }
        if let Some(parent) = parent.filter(|_| self.laid.is_none()) {
            let index = |wanted: WindowId| self.stack.iter().position(|w| w.id == wanted);
            if index(id) < index(parent) {
                self.lift(id, Some(parent));
            }
        }
        Ok(())
    }

    pub fn raise(&mut self, id: WindowId) -> bool {
        if self.get(id).is_none() || self.laid.is_some() {
            return false;
        }
        let typing = self.keyboard();
        self.kept = None;
        self.lift(id, None);
        self.typing_moves(typing);
        true
    }

    pub fn next_up(&mut self) -> Option<WindowId> {
        if self.laid.is_some() {
            return None;
        }
        let lowest = self
            .stack
            .iter()
            .find(|window| {
                window.size.is_some()
                    && window
                        .place
                        .is_some_and(|(on, _)| self.screen(on).is_some())
            })?
            .id;
        self.bring_up(lowest).then_some(lowest)
    }

    pub fn bring_up(&mut self, id: WindowId) -> bool {
        if self.get(id).is_none() || self.laid.is_some() {
            return false;
        }
        let typing = self.keyboard();
        self.lift(id, None);
        self.kept = None;
        for id in self.line_down(id) {
            if let Some(window) = self.window(id) {
                window.hidden = false;
            }
        }
        self.typing_moves(typing);
        true
    }

    pub fn onward(&mut self, id: WindowId) -> Result<Told, Refused> {
        let window = self.get(id).ok_or(Refused::Unknown)?;
        if self.laid.is_some() {
            return Err(Refused::Managed);
        }
        let (on, _) = self.spot(window).ok_or(Refused::Unseen)?;
        let after = self.lit.iter().find(|spot| spot.place > on);
        let Some(to) = after.or(self.lit.first()).map(|spot| spot.place) else {
            return Ok(Told::default());
        };
        if to == on {
            return Ok(Told::default());
        }
        let stood = self.stood();
        let mut family = vec![id];
        for window in &mut self.stack {
            let joins = window.parent.is_some_and(|parent| family.contains(&parent));
            if window.id != id && !joins {
                continue;
            }
            if joins {
                family.push(window.id);
            }
            if window.place.is_some() {
                window.place = Some((to, OUTSIDE));
            }
        }
        let asks = self.settle(&family);
        Ok(self.told(asks, &stood))
    }

    pub fn screens(&mut self, lit: &[Spot]) -> Told {
        self.screens_without(lit, &[])
    }

    pub fn screens_without(&mut self, lit: &[Spot], gone: &[PanelId]) -> Told {
        let stood = self.stood();
        let mut lit: Vec<Spot> = lit
            .iter()
            .filter(|spot| spot.size.width > 0 && spot.size.height > 0)
            .copied()
            .collect();
        lit.sort_by_key(|spot| spot.place);
        lit.dedup_by_key(|spot| spot.place);
        lit.truncate(SCREENS);
        if lit.is_empty() {
            let home = self.home().and_then(|home| self.screen(home));
            if let Some(home) = home {
                self.last = self.panels.free(home).size;
            }
        }
        self.lit = lit;
        self.panels.close(gone);
        self.arrange_panels();
        if self.laid.is_some() {
            self.follow();
            return self.told(Vec::new(), &stood);
        }
        let home = self.home();
        let mut all = Vec::with_capacity(self.stack.len());
        for at in 0..self.stack.len() {
            let Some(window) = self.stack.get(at).copied() else {
                continue;
            };
            all.push(window.id);
            if window.size.is_none() {
                continue;
            }
            let stays = window.place.filter(|(on, _)| self.screen(*on).is_some());
            let place = stays.or(home.map(|home| (home, OUTSIDE))).or(window.place);
            if let Some(window) = self.stack.get_mut(at) {
                window.place = place;
            }
        }
        let asks = self.settle(&all);
        self.told(asks, &stood)
    }

    pub fn broken(&self) -> Option<Flaw> {
        if self.stack.len() > WINDOWS || self.popups.len() > POPUPS {
            return Some(Flaw::Many);
        }
        let mut open = BTreeMap::new();
        for popup in &self.popups {
            let stands = match popup.above {
                Part::Window(window) => popup.owner == Owner::Window(window),
                Part::Panel(panel) => popup.owner == Owner::Panel(panel),
                Part::Popup(above) => open.get(&above) == Some(&popup.owner),
            };
            let seen = self.stands(popup.owner);
            let told = popup.at == near(popup.exact);
            if !stands || !told || seen.is_none() || open.insert(popup.id, popup.owner).is_some() {
                return Some(Flaw::Loose(popup.id));
            }
        }
        if let Some(flaw) = self.laid_broken() {
            return Some(flaw);
        }
        if self.panels.broken(&self.lit) {
            return Some(Flaw::Panels);
        }
        if let Some(kept) = self.kept
            && (self.laid.is_some() || self.get(kept).is_none())
        {
            return Some(Flaw::Kept(kept));
        }
        let mut below = BTreeSet::new();
        for window in &self.stack {
            if !below.insert(window.id) {
                return Some(Flaw::Twice(window.id));
            }
            if let Some(parent) = window.parent {
                if self.get(parent).is_none_or(|parent| parent.size.is_none()) {
                    return Some(Flaw::Orphan(window.id));
                }
                if !below.contains(&parent) && self.laid.is_none() {
                    return Some(Flaw::Under(window.id));
                }
            }
            let Some(size) = window.size else {
                if window.place.is_some() || window.asked.is_some() {
                    return Some(Flaw::Placed(window.id));
                }
                continue;
            };
            if let Some(laid) = &self.laid {
                let wanted = laid
                    .at
                    .get(&window.id)
                    .and_then(|at| laid_on(&self.lit, *at, size, laid.only_on.get(&window.id)));
                let hidden = laid.hidden.contains(&window.id);
                if window.place != wanted || window.asked.is_some() || window.hidden != hidden {
                    return Some(Flaw::Laid(window.id));
                }
                continue;
            }
            let room = match window.place {
                None if self.lit.is_empty() => self.last,
                None => return Some(Flaw::Waits(window.id)),
                Some((on, at)) => {
                    let free = match self.screen(on) {
                        Some(screen) => self.panels.free(screen),
                        None if self.lit.is_empty() => continue,
                        None => return Some(Flaw::Nowhere(window.id)),
                    };
                    if rests(at, size, free) != at {
                        return Some(Flaw::Astray(window.id));
                    }
                    free.size
                }
            };
            if ask(window, room) != window.asked {
                return Some(Flaw::Asked(window.id));
            }
        }
        None
    }

    fn laid_broken(&self) -> Option<Flaw> {
        let laid = self.laid.as_ref()?;
        let named = laid
            .stack
            .iter()
            .chain(laid.at.keys())
            .chain(laid.size.keys())
            .chain(&laid.hidden)
            .chain(&laid.unseen)
            .chain(laid.looks.keys())
            .chain(laid.only_on.keys())
            .chain(&laid.keyboard);
        for id in named {
            if self.get(*id).is_none() {
                return Some(Flaw::Stale(*id));
            }
        }
        let listed: BTreeSet<WindowId> = laid.stack.iter().copied().collect();
        let order = self
            .stack
            .iter()
            .map(|window| window.id)
            .filter(|id| listed.contains(id));
        if !order.eq(laid.stack.iter().copied()) {
            return Some(Flaw::Order);
        }
        for window in self.stack.iter().filter(|window| window.size.is_none()) {
            if window.hidden != laid.hidden.contains(&window.id) {
                return Some(Flaw::Laid(window.id));
            }
        }
        for window in &self.stack {
            if window.unseen != laid.unseen.contains(&window.id) {
                return Some(Flaw::Laid(window.id));
            }
        }
        for window in &self.stack {
            if window.parent.is_some() && self.line(window.id).len() > self.stack.len() {
                return Some(Flaw::Circle(window.id));
            }
        }
        None
    }

    fn corner(&self, above: Part) -> Option<(Owner, Far)> {
        match above {
            Part::Window(id) => self.get(id).map(|_| (Owner::Window(id), (0, 0))),
            Part::Popup(id) => self
                .popups
                .iter()
                .find(|popup| popup.id == id)
                .map(|popup| (popup.owner, popup.exact)),
            Part::Panel(id) => self
                .panels()
                .iter()
                .any(|panel| panel.id == id)
                .then_some((Owner::Panel(id), (0, 0))),
        }
    }

    pub fn owner(&self, part: Part) -> Option<Owner> {
        self.corner(part).map(|(owner, _)| owner)
    }

    fn stands(&self, owner: Owner) -> Option<(PlaceId, Point)> {
        match owner {
            Owner::Window(id) => self.get(id).and_then(|window| self.spot(window)),
            Owner::Panel(id) => self.panels.spot(id, &self.lit),
        }
    }

    fn dismiss(&mut self, gone: impl Fn(&Popup) -> bool) -> Vec<PopupId> {
        let mut family = BTreeSet::new();
        self.popups.retain(|popup| {
            let goes =
                gone(popup) || matches!(popup.above, Part::Popup(above) if family.contains(&above));
            if goes {
                family.insert(popup.id);
            }
            !goes
        });
        family.into_iter().collect()
    }

    fn spot(&self, window: &Window) -> Option<(PlaceId, Point)> {
        let place = window.place.filter(|_| !window.hidden);
        place.filter(|(on, _)| self.screen(*on).is_some())
    }

    fn line_down(&self, from: WindowId) -> BTreeSet<WindowId> {
        let mut family = BTreeSet::from([from]);
        for window in &self.stack {
            if window.parent.is_some_and(|parent| family.contains(&parent)) {
                family.insert(window.id);
            }
        }
        family
    }

    fn line(&self, from: WindowId) -> Vec<WindowId> {
        let parents: BTreeMap<WindowId, WindowId> = self
            .stack
            .iter()
            .filter_map(|window| Some((window.id, window.parent?)))
            .collect();
        let mut line = vec![from];
        let mut at = from;
        while let Some(above) = parents.get(&at) {
            if line.len() > self.stack.len() {
                break;
            }
            line.push(*above);
            at = *above;
        }
        line
    }

    fn shows(&self, window: &Window) -> bool {
        window.size.is_some() && self.spot(window).is_some()
    }

    fn desk(&self, window: &Window) -> Option<Far> {
        let (on, at) = window.place?;
        let screen = self.screen(on)?;
        let laid = self.laid.as_ref().and_then(|laid| laid.at.get(&window.id));
        Some(laid.map_or(plus(far(screen.at), far(at)), |laid| far(*laid)))
    }

    fn follow(&mut self) {
        let Some(laid) = &self.laid else {
            return;
        };
        let lit = &self.lit;
        for window in &mut self.stack {
            window.asked = None;
            window.hidden = laid.hidden.contains(&window.id);
            window.unseen = laid.unseen.contains(&window.id);
            window.place = window
                .size
                .zip(laid.at.get(&window.id))
                .and_then(|(size, at)| laid_on(lit, *at, size, laid.only_on.get(&window.id)));
        }
    }

    fn families(&mut self) {
        let mut stood = BTreeSet::new();
        let mut waiting: Vec<Window> = Vec::new();
        let mut ordered = Vec::with_capacity(self.stack.len());
        for window in self.stack.iter().copied() {
            if window.parent.is_some_and(|parent| !stood.contains(&parent)) {
                waiting.push(window);
                continue;
            }
            let mut ready = vec![window];
            while let Some(next) = ready.pop() {
                stood.insert(next.id);
                ordered.push(next);
                let (children, rest): (Vec<Window>, Vec<Window>) = std::mem::take(&mut waiting)
                    .into_iter()
                    .partition(|waits| waits.parent == Some(next.id));
                waiting = rest;
                ready.extend(children.into_iter().rev());
            }
        }
        ordered.extend(waiting);
        self.stack = ordered;
    }

    fn stood(&self) -> Stood {
        let owners: BTreeSet<Owner> = self.popups.iter().map(|popup| popup.owner).collect();
        self.spots(&owners)
    }

    fn spots(&self, owners: &BTreeSet<Owner>) -> Stood {
        if owners.is_empty() {
            return Stood::new();
        }
        let windows = self.stack.iter().filter_map(|window| {
            let owner = Owner::Window(window.id);
            owners.contains(&owner).then(|| (owner, self.spot(window)))
        });
        let panels = self.panels.list().iter().filter_map(|panel| {
            let owner = Owner::Panel(panel.id);
            owners
                .contains(&owner)
                .then(|| (owner, panel.spot(&self.lit)))
        });
        windows.chain(panels).collect()
    }

    fn told(&mut self, asks: Vec<Ask>, stood: &Stood) -> Told {
        let owners: BTreeSet<Owner> = stood.keys().copied().collect();
        let stand = self.spots(&owners);
        let left: BTreeSet<Owner> = owners
            .into_iter()
            .filter(|owner| stand.get(owner) != stood.get(owner))
            .collect();
        Told {
            asks,
            dismissed: self.dismiss(|popup| left.contains(&popup.owner)),
        }
    }

    fn window(&mut self, id: WindowId) -> Option<&mut Window> {
        self.stack.iter_mut().find(|window| window.id == id)
    }

    fn screen(&self, place: PlaceId) -> Option<&Spot> {
        self.lit.iter().find(|spot| spot.place == place)
    }

    fn home(&self) -> Option<PlaceId> {
        self.stack
            .iter()
            .filter_map(|window| window.place.map(|(on, _)| on))
            .find(|on| self.screen(*on).is_some())
            .or(self.main().map(|spot| spot.place))
    }

    fn lift(&mut self, id: WindowId, above: Option<WindowId>) {
        let mut family = BTreeSet::from([id]);
        let (lifted, mut rest): (Vec<Window>, Vec<Window>) =
            self.stack.iter().copied().partition(|window| {
                let inside =
                    window.id == id || window.parent.is_some_and(|parent| family.contains(&parent));
                if inside {
                    family.insert(window.id);
                }
                inside
            });
        let at = above
            .and_then(|above| rest.iter().position(|window| window.id == above))
            .map_or(rest.len(), |at| at + 1);
        let tail = rest.split_off(at);
        rest.extend(lifted);
        rest.extend(tail);
        self.stack = rest;
    }

    fn settle(&mut self, ids: &[WindowId]) -> Vec<Ask> {
        if self.laid.is_some() {
            return Vec::new();
        }
        let wanted: BTreeSet<WindowId> = ids.iter().copied().collect();
        let lit = &self.lit;
        let panels = &self.panels;
        let last = self.last;
        let mut asks = Vec::new();
        for window in &mut self.stack {
            if !wanted.contains(&window.id) {
                continue;
            }
            let Some(size) = window.size else {
                continue;
            };
            let screen = window
                .place
                .and_then(|(on, _)| lit.iter().find(|spot| spot.place == on));
            if window.place.is_some() && screen.is_none() {
                continue;
            }
            let free = screen.map(|screen| panels.free(screen));
            let asked = ask(window, free.map_or(last, |free| free.size));
            if asked != window.asked {
                window.asked = asked;
                if let Some(size) = asked {
                    asks.push(Ask {
                        window: window.id,
                        size,
                    });
                }
            }
            if let (Some((on, at)), Some(free)) = (window.place, free) {
                window.place = Some((on, rests(at, size, free)));
            }
        }
        asks
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod managed;

use std::collections::{BTreeMap, BTreeSet};

use crate::contract::Time;
use crate::input::Goal;
use crate::layout::{Point, SCREENS, Size, Spot};
use crate::main_screen::MainScreen;
use crate::motion::{Animation, Backdrop, Overview, Pace, Passing, Row, Style, Thrown, View};
use crate::places::PlaceId;
use crate::tally::{Open, Tally};
use crate::windows::{
    BLUR_MOST, BORDER_MOST, Border, CORNERS_MOST, FULL_TURN, HALO_MOST, Halo, Laid, Looks, Opacity,
    Rect, WINDOWS, WindowId,
};

pub const ROUND_MS: u64 = 1000;
pub const STOOD_MOST_MS: u64 = 10_000;
pub const REDRAW_MS: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Manage,
    Render,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Size(WindowId, Size),
    Fullscreen(WindowId, bool),
    Maximized(WindowId, bool),
    Resizing(WindowId, bool),
    Tiled(WindowId, Edges),
    Keyboard(Option<WindowId>),
    Bindings,
    Pointer,
    Place(WindowId, Point),
    Hide(WindowId, bool),
    Unseen(WindowId, bool),
    Border(WindowId, Border),
    Corners(WindowId, u32),
    Shadow(WindowId, Halo),
    Glow(WindowId, Halo),
    Opacity(WindowId, Opacity),
    Dimming(WindowId, u32),
    Blur(WindowId, u32),
    AppsBlur(u32),
    RealBlur(WindowId, bool),
    OnlyOn(WindowId, Option<PlaceId>),
    AppsRealBlur(bool),
    Animate(Animation, Option<Pace>),
    Opens(Style),
    Closes(Style),
    Passes(Passing),
    View(PlaceId, View),
    Row(PlaceId, Row),
    Overview(PlaceId, Overview),
    CardsRun(PlaceId, Thrown),
    Backdrop(Backdrop),
    Bring(Goal),
    Workspaces,
    PanelsOn(PlaceId),
}

impl Wish {
    fn kind(&self) -> Kind {
        match self {
            Wish::Size(..)
            | Wish::Fullscreen(..)
            | Wish::Maximized(..)
            | Wish::Resizing(..)
            | Wish::Tiled(..)
            | Wish::Keyboard(..)
            | Wish::Bindings
            | Wish::Pointer
            | Wish::PanelsOn(..) => Kind::Manage,
            Wish::Place(..)
            | Wish::Hide(..)
            | Wish::Unseen(..)
            | Wish::Border(..)
            | Wish::Corners(..)
            | Wish::Shadow(..)
            | Wish::Glow(..)
            | Wish::Opacity(..)
            | Wish::Dimming(..)
            | Wish::Blur(..)
            | Wish::AppsBlur(..)
            | Wish::RealBlur(..)
            | Wish::OnlyOn(..)
            | Wish::AppsRealBlur(..)
            | Wish::Animate(..)
            | Wish::Opens(..)
            | Wish::Closes(..)
            | Wish::Passes(..)
            | Wish::View(..)
            | Wish::Row(..)
            | Wish::Overview(..)
            | Wish::CardsRun(..)
            | Wish::Backdrop(..)
            | Wish::Bring(..)
            | Wish::Workspaces => Kind::Render,
        }
    }

    fn window(&self) -> Option<WindowId> {
        match *self {
            Wish::Size(id, _)
            | Wish::Fullscreen(id, _)
            | Wish::Maximized(id, _)
            | Wish::Resizing(id, _)
            | Wish::Tiled(id, _)
            | Wish::Place(id, _)
            | Wish::Hide(id, _)
            | Wish::Unseen(id, _)
            | Wish::Border(id, _)
            | Wish::Corners(id, _)
            | Wish::Shadow(id, _)
            | Wish::Glow(id, _)
            | Wish::Opacity(id, _)
            | Wish::Dimming(id, _)
            | Wish::Blur(id, _)
            | Wish::RealBlur(id, _)
            | Wish::OnlyOn(id, _)
            | Wish::Bring(Goal::Window(id)) => Some(id),
            Wish::Keyboard(id) => id,
            Wish::Bindings
            | Wish::Pointer
            | Wish::Workspaces
            | Wish::PanelsOn(..)
            | Wish::AppsBlur(..)
            | Wish::AppsRealBlur(..)
            | Wish::Animate(..)
            | Wish::Opens(..)
            | Wish::Closes(..)
            | Wish::Passes(..)
            | Wish::View(..)
            | Wish::Row(..)
            | Wish::Overview(..)
            | Wish::CardsRun(..)
            | Wish::Backdrop(..)
            | Wish::Bring(Goal::Screen(_)) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Late,
    OutOfRound,
    WrongRound(Kind),
    NeverTold(WindowId),
    EmptySize(WindowId),
    StackTwice(WindowId),
    StackTooLong,
    Edges(WindowId),
    Backlog,
    Modifiers,
    Bindings,
    Workspaces,
    Workspace,
    Label,
    Swipe,
    Border(WindowId),
    Corners(WindowId),
    Halo(WindowId),
    Opacity(WindowId),
    Blur(WindowId),
    AppsBlur,
    Backdrop,
    Animation,
    Note,
    Stopped,
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Edges {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Placed {
    pub size: Option<Size>,
    pub at: Option<Point>,
    pub hidden: bool,
    pub unseen: bool,
    pub looks: Looks,
    pub only_on: Option<PlaceId>,
    pub fullscreen: bool,
    pub maximized: bool,
    pub resizing: bool,
    pub tiled: Edges,
}

impl Placed {
    pub fn told(&self) -> Placed {
        Placed {
            at: None,
            hidden: false,
            unseen: false,
            looks: Looks::default(),
            only_on: None,
            ..*self
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct News {
    pub opened: Vec<WindowId>,
    pub changed: Vec<WindowId>,
    pub closed: Vec<WindowId>,
    pub screens: Option<Vec<Spot>>,
    pub held: Option<Vec<PlaceId>>,
    pub free: Option<Vec<(PlaceId, Rect)>>,
    pub main: Option<Option<PlaceId>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Round { number: u64, kind: Kind, news: News },
    Managed(u64),
    Resize(Vec<(WindowId, Size)>),
    Shown,
    Dropped(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Many,
    Unknown(WindowId),
    Stack,
    Keyboard,
    Idle,
    Waiting(WindowId),
    Safe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Open(Kind),
    Redraw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Round {
    number: u64,
    stage: Stage,
    opened: Time,
    began: Time,
    stood_ms: u64,
    wishes: Wishes,
    resized: BTreeSet<WindowId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Wishes {
    each: BTreeMap<(WindowId, u8), Wish>,
    keyboard: Option<Option<WindowId>>,
    panels_on: Option<PlaceId>,
    apps_blur: Option<u32>,
    apps_real_blur: Option<bool>,
    paces: BTreeMap<Animation, Option<Pace>>,
    opens: Option<Style>,
    closes: Option<Style>,
    passes: Option<Passing>,
    views: BTreeMap<PlaceId, View>,
    rows: BTreeMap<PlaceId, Row>,
    overviews: BTreeMap<PlaceId, Overview>,
    cards_run: BTreeMap<PlaceId, Thrown>,
    backdrop: Option<Backdrop>,
    brings: Option<Goal>,
    stack: Option<Vec<WindowId>>,
}

impl Wishes {
    fn forget(&mut self, id: WindowId) {
        self.each.retain(|(window, _), _| *window != id);
        if self.keyboard == Some(Some(id)) {
            self.keyboard = Some(None);
        }
        self.brings = self.brings.filter(|goal| *goal != Goal::Window(id));
        if let Some(stack) = &mut self.stack {
            stack.retain(|window| *window != id);
        }
    }
}

fn slot(wish: &Wish) -> u8 {
    match wish {
        Wish::Size(..) => 0,
        Wish::Fullscreen(..) => 1,
        Wish::Keyboard(..) => 2,
        Wish::Place(..) => 3,
        Wish::Hide(..) => 4,
        Wish::Maximized(..) => 5,
        Wish::Resizing(..) => 6,
        Wish::Tiled(..) => 7,
        Wish::Bindings => 8,
        Wish::Pointer => 9,
        Wish::Workspaces => 10,
        Wish::Unseen(..) => 11,
        Wish::Border(..) => 12,
        Wish::PanelsOn(..) => 13,
        Wish::Corners(..) => 14,
        Wish::Shadow(..) => 15,
        Wish::Glow(..) => 16,
        Wish::Opacity(..) => 17,
        Wish::Dimming(..) => 18,
        Wish::Blur(..) => 19,
        Wish::AppsBlur(..) => 20,
        Wish::RealBlur(..) => 21,
        Wish::AppsRealBlur(..) => 22,
        Wish::Animate(..) => 23,
        Wish::Opens(..) | Wish::Closes(..) | Wish::Passes(..) => 24,
        Wish::View(..) => 25,
        Wish::Bring(..) => 26,
        Wish::OnlyOn(..) => 27,
        Wish::Row(..) => 28,
        Wish::Overview(..) | Wish::CardsRun(..) | Wish::Backdrop(..) => 29,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Rounds {
    in_control: bool,
    more_ms: u64,
    known: BTreeMap<WindowId, Placed>,
    stack: Vec<WindowId>,
    keyboard: Option<WindowId>,
    told: BTreeSet<WindowId>,
    retired: BTreeMap<WindowId, u64>,
    screens: Vec<Spot>,
    told_screens: Vec<Spot>,
    held: Vec<PlaceId>,
    told_held: Vec<PlaceId>,
    free: Vec<(PlaceId, Rect)>,
    told_free: Vec<(PlaceId, Rect)>,
    main: MainScreen,
    told_main: Option<Option<PlaceId>>,
    heard_of: Vec<PlaceId>,
    panels_on: Option<PlaceId>,
    apps_blur: u32,
    apps_real_blur: bool,
    paces: BTreeMap<Animation, Pace>,
    opens: Style,
    closes: Style,
    passes: Passing,
    views: BTreeMap<PlaceId, View>,
    rows: BTreeMap<PlaceId, Row>,
    overviews: BTreeMap<PlaceId, Overview>,
    cards_run: BTreeMap<PlaceId, Thrown>,
    backdrop: Backdrop,
    brings: Option<Goal>,
    opened: BTreeSet<WindowId>,
    changed: BTreeSet<WindowId>,
    closed: BTreeSet<WindowId>,
    round: Option<Round>,
    next: u64,
    dirty: bool,
    sized: BTreeSet<WindowId>,
    tally: Tally,
}

impl Rounds {
    pub fn new() -> Rounds {
        Rounds::default()
    }

    pub fn in_control(&self) -> bool {
        self.in_control
    }

    pub fn counted(&mut self) -> Vec<String> {
        self.tally.lines()
    }

    pub fn open(&self) -> Option<Kind> {
        match self.round.as_ref()?.stage {
            Stage::Open(kind) => Some(kind),
            Stage::Redraw => None,
        }
    }

    pub fn placed(&self, id: WindowId) -> Option<Placed> {
        self.known.get(&id).copied()
    }

    pub fn stack(&self) -> &[WindowId] {
        &self.stack
    }

    pub fn keyboard(&self) -> Option<WindowId> {
        self.keyboard
    }

    pub fn panels_on(&self) -> Option<PlaceId> {
        self.panels_on
    }

    pub fn brings(&mut self) -> Option<Goal> {
        self.brings.take()
    }

    pub fn shown(&self) -> Vec<(WindowId, Point, Size)> {
        self.stack
            .iter()
            .filter_map(|id| {
                let placed = self.known.get(id)?;
                match (placed.at, placed.size, placed.hidden) {
                    (Some(at), Some(size), false) => Some((*id, at, size)),
                    _ => None,
                }
            })
            .collect()
    }

    pub fn laid(&self) -> Laid {
        let mut laid = Laid {
            stack: self.stack.clone(),
            keyboard: self.keyboard,
            panels_on: self.panels_on,
            apps_blur: self.apps_blur,
            apps_real_blur: self.apps_real_blur,
            paces: self.paces.clone(),
            opens: self.opens,
            closes: self.closes,
            passes: self.passes,
            views: self.views.clone(),
            rows: self.rows.clone(),
            overviews: self.overviews.clone(),
            cards_run: self.cards_run.clone(),
            backdrop: self.backdrop,
            ..Laid::default()
        };
        for (id, placed) in &self.known {
            if let Some(at) = placed.at {
                laid.at.insert(*id, at);
            }
            if let Some(size) = placed.size {
                laid.size.insert(*id, size);
            }
            if placed.hidden {
                laid.hidden.insert(*id);
            }
            if placed.unseen {
                laid.unseen.insert(*id);
            }
            if placed.looks != Looks::default() {
                laid.looks.insert(*id, placed.looks);
            }
            if let Some(only) = placed.only_on {
                laid.only_on.insert(*id, only);
            }
        }
        laid
    }

    pub fn take(&mut self, now: Time, standing: &Laid) -> Vec<Said> {
        for (id, placed) in &mut self.known {
            *placed = Placed {
                size: standing.size.get(id).copied(),
                at: standing.at.get(id).copied(),
                hidden: standing.hidden.contains(id),
                unseen: standing.unseen.contains(id),
                ..Placed::default()
            };
        }
        let mut listed = BTreeSet::new();
        let mut stack: Vec<WindowId> = standing
            .stack
            .iter()
            .copied()
            .filter(|id| self.known.contains_key(id) && listed.insert(*id))
            .collect();
        stack.extend(self.stack.iter().copied().filter(|id| !listed.contains(id)));
        self.stack = stack;
        self.keyboard = standing.keyboard.filter(|id| self.known.contains_key(id));
        self.in_control = true;
        self.round = None;
        self.told.clear();
        self.retired.clear();
        self.told_screens.clear();
        self.told_held.clear();
        self.told_free.clear();
        self.told_main = None;
        self.heard_of.clear();
        self.panels_on = None;
        self.apps_blur = 0;
        self.apps_real_blur = false;
        self.paces.clear();
        self.opens = Style::default();
        self.closes = Style::default();
        self.passes = Passing::default();
        self.views.clear();
        self.rows.clear();
        self.overviews.clear();
        self.cards_run.clear();
        self.backdrop = Backdrop::default();
        self.closed.clear();
        self.changed.clear();
        self.sized.clear();
        self.dirty = true;
        self.opened = self.known.keys().copied().collect();
        self.begin(now)
    }

    pub fn drop_manager(&mut self, why: Why) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        self.in_control = false;
        self.main_screens_seen();
        self.brings = None;
        let open = self.round.take().map(|round| match round.stage {
            Stage::Open(kind) => Open::Round(kind, round.number),
            Stage::Redraw => Open::Redraw(round.number),
        });
        self.tally.dropped(open);
        self.dirty = false;
        vec![Said::Dropped(why)]
    }

    pub fn window_opened(&mut self, id: WindowId, now: Time) -> Vec<Said> {
        if self.known.contains_key(&id) || self.known.len() >= WINDOWS {
            return Vec::new();
        }
        self.known.insert(id, Placed::default());
        self.stack.push(id);
        self.opened.insert(id);
        self.begin(now)
    }

    pub fn window_changed(&mut self, id: WindowId, now: Time) -> Vec<Said> {
        if !self.known.contains_key(&id) {
            return Vec::new();
        }
        if !self.opened.contains(&id) {
            self.changed.insert(id);
        }
        self.begin(now)
    }

    pub fn window_closed(&mut self, id: WindowId, now: Time) -> Vec<Said> {
        if self.known.remove(&id).is_none() {
            return Vec::new();
        }
        self.stack.retain(|window| *window != id);
        self.sized.remove(&id);
        if self.keyboard == Some(id) {
            self.keyboard = None;
        }
        self.opened.remove(&id);
        self.changed.remove(&id);
        if self.told.remove(&id) {
            self.closed.insert(id);
        }
        if let Some(round) = &mut self.round {
            round.wishes.forget(id);
            round.resized.remove(&id);
        }
        let mut said = self.redrawn(now);
        said.extend(self.begin(now));
        said
    }

    pub fn screens(&mut self, lit: &[Spot], now: Time) -> Vec<Said> {
        self.stand_on(lit);
        self.begin(now)
    }

    pub fn stand_on(&mut self, lit: &[Spot]) {
        let mut lit = lit.to_vec();
        lit.sort_by_key(|spot| spot.place);
        lit.dedup_by_key(|spot| spot.place);
        lit.truncate(SCREENS + SCREENS);
        self.screens = lit;
    }

    pub fn wants_main(&mut self, wanted: &[PlaceId]) {
        self.main.want(wanted);
    }

    pub fn main_screen(&self) -> Option<PlaceId> {
        match self.main.of(&self.shows()) {
            None => {
                let all: Vec<PlaceId> = self.screens.iter().map(|spot| spot.place).collect();
                self.main.of(&all)
            }
            main => main,
        }
    }

    fn main_to_tell(&self, shows: &[PlaceId]) -> Option<PlaceId> {
        self.main_screen()
            .filter(|place| shows.contains(place) || self.heard_of.contains(place))
    }

    fn shows(&self) -> Vec<PlaceId> {
        self.screens
            .iter()
            .map(|spot| spot.place)
            .filter(|place| !self.held.contains(place))
            .take(SCREENS)
            .collect()
    }

    fn main_screens_seen(&mut self) {
        self.main.told(&self.shows(), &self.held);
    }

    pub fn screens_known(&self) -> bool {
        !self.screens_changed()
    }

    pub fn held(&mut self, held: &[PlaceId]) {
        let mut held = held.to_vec();
        held.sort();
        held.dedup();
        held.truncate(SCREENS + SCREENS);
        self.held = held;
    }

    pub fn free(&mut self, free: &[(PlaceId, Rect)]) -> bool {
        let mut free = free.to_vec();
        free.sort_by_key(|(place, _)| *place);
        free.dedup_by_key(|(place, _)| *place);
        free.truncate(SCREENS + SCREENS);
        let changed = self.free != free;
        self.free = free;
        changed
    }

    pub fn settle(&mut self, now: Time) -> Vec<Said> {
        self.begin(now)
    }

    pub fn wish(&mut self, wish: Wish) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        let Some(Stage::Open(kind)) = self.round.as_ref().map(|round| round.stage) else {
            return self.drop_manager(Why::OutOfRound);
        };
        if wish.kind() != kind {
            return self.drop_manager(Why::WrongRound(kind));
        }
        if let Some(why) = self.malformed(&wish) {
            return self.drop_manager(why);
        }
        let Some(round) = &mut self.round else {
            return Vec::new();
        };
        match wish {
            Wish::Keyboard(id) => {
                if id.is_none_or(|id| self.known.contains_key(&id)) {
                    round.wishes.keyboard = Some(id);
                }
            }
            Wish::PanelsOn(place) => round.wishes.panels_on = Some(place),
            Wish::AppsBlur(size) => round.wishes.apps_blur = Some(size),
            Wish::AppsRealBlur(real) => round.wishes.apps_real_blur = Some(real),
            Wish::Animate(animation, pace) => {
                round.wishes.paces.insert(animation, pace);
            }
            Wish::Opens(style) => round.wishes.opens = Some(style),
            Wish::Closes(style) => round.wishes.closes = Some(style),
            Wish::Passes(style) => round.wishes.passes = Some(style),
            Wish::View(place, view) => {
                round.wishes.views.insert(place, view);
            }
            Wish::Row(place, row) => {
                round.wishes.rows.insert(place, row);
            }
            Wish::Overview(place, overview) => {
                round.wishes.overviews.insert(place, overview);
            }
            Wish::CardsRun(place, thrown) => {
                round.wishes.cards_run.insert(place, thrown);
            }
            Wish::Backdrop(backdrop) => round.wishes.backdrop = Some(backdrop),
            Wish::Bring(goal) => {
                let known = |id| self.known.contains_key(&id);
                if wish.window().is_none_or(known) {
                    round.wishes.brings = Some(goal);
                }
            }
            other => {
                if let Some(id) = other.window().filter(|id| self.known.contains_key(id)) {
                    round.wishes.each.insert((id, slot(&other)), other);
                }
            }
        }
        Vec::new()
    }

    pub fn restack(&mut self, order: &[WindowId]) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        let Some(Stage::Open(kind)) = self.round.as_ref().map(|round| round.stage) else {
            return self.drop_manager(Why::OutOfRound);
        };
        if kind != Kind::Render {
            return self.drop_manager(Why::WrongRound(kind));
        }
        if order.len() > WINDOWS {
            return self.drop_manager(Why::StackTooLong);
        }
        let mut seen = BTreeSet::new();
        for id in order {
            if self.never_told(*id) {
                return self.drop_manager(Why::NeverTold(*id));
            }
            if !seen.insert(*id) {
                return self.drop_manager(Why::StackTwice(*id));
            }
        }
        let alive: Vec<WindowId> = order
            .iter()
            .copied()
            .filter(|id| self.known.contains_key(id))
            .collect();
        if alive.is_empty() && !order.is_empty() {
            return Vec::new();
        }
        if let Some(round) = &mut self.round {
            round.wishes.stack = Some(alive);
        }
        Vec::new()
    }

    pub fn done(&mut self, now: Time) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        let Some(round) = self.round.take() else {
            return self.drop_manager(Why::OutOfRound);
        };
        let Stage::Open(kind) = round.stage else {
            self.round = Some(round);
            return self.drop_manager(Why::OutOfRound);
        };
        let took = now.0.saturating_sub(round.began.0);
        if took >= self.round_ms() {
            self.round = Some(round);
            return self.drop_manager(Why::Late);
        }
        self.tally.finished(kind, round.number, took, now);
        match kind {
            Kind::Manage => self.managed(round, now),
            Kind::Render => {
                self.rendered(round.wishes);
                let mut said = vec![Said::Shown];
                said.extend(self.begin(now));
                said
            }
        }
    }

    pub fn finish(&mut self, kind: Kind, now: Time) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        match self.open() {
            Some(open) if open == kind => self.done(now),
            Some(open) => self.drop_manager(Why::WrongRound(open)),
            None => self.drop_manager(Why::OutOfRound),
        }
    }

    pub fn dirty(&mut self, now: Time) -> Vec<Said> {
        if !self.in_control {
            return Vec::new();
        }
        self.dirty = true;
        self.begin(now)
    }

    pub fn waits_to_redraw(&self) -> impl Iterator<Item = WindowId> {
        let round = self.round.iter();
        round
            .filter(|round| round.stage == Stage::Redraw)
            .flat_map(|round| round.resized.iter().copied())
    }

    pub fn redrawn_by(&mut self, id: WindowId, now: Time) -> Vec<Said> {
        if let Some(round) = &mut self.round {
            round.resized.remove(&id);
        }
        self.redrawn(now)
    }

    pub fn gives_more(&mut self, ms: u64) {
        self.more_ms = ms;
    }

    fn round_ms(&self) -> u64 {
        ROUND_MS.saturating_add(self.more_ms)
    }

    pub fn stood(&mut self, from: Time, to: Time) {
        if let Some(round) = &mut self.round {
            let given = (to.0.saturating_sub(from.max(round.opened).0))
                .min(STOOD_MOST_MS.saturating_sub(round.stood_ms));
            round.stood_ms = round.stood_ms.saturating_add(given);
            round.began = round.began.after(given);
        }
    }

    pub fn tick(&mut self, now: Time) -> Vec<Said> {
        let Some(round) = &self.round else {
            return Vec::new();
        };
        let waited = now.0.saturating_sub(round.began.0);
        match round.stage {
            Stage::Open(_) if waited >= self.round_ms() => self.drop_manager(Why::Late),
            Stage::Redraw if waited >= REDRAW_MS => self.render(now),
            _ => Vec::new(),
        }
    }

    pub fn deadline(&self) -> Option<Time> {
        let round = self.round.as_ref()?;
        Some(round.began.after(match round.stage {
            Stage::Open(_) => self.round_ms(),
            Stage::Redraw => REDRAW_MS,
        }))
    }

    pub fn broken(&self) -> Option<Flaw> {
        if self.known.len() > WINDOWS || self.stack.len() != self.known.len() {
            return Some(Flaw::Many);
        }
        let stacked: BTreeSet<WindowId> = self.stack.iter().copied().collect();
        if stacked.len() != self.stack.len() || stacked.iter().ne(self.known.keys()) {
            return Some(Flaw::Stack);
        }
        if self
            .keyboard
            .is_some_and(|id| !self.known.contains_key(&id))
        {
            return Some(Flaw::Keyboard);
        }
        let waiting = self
            .opened
            .iter()
            .chain(&self.changed)
            .chain(&self.told)
            .chain(&self.sized);
        if let Some(id) = waiting.copied().find(|id| !self.known.contains_key(id)) {
            return Some(Flaw::Unknown(id));
        }
        let ended = self.closed.iter().chain(self.retired.keys());
        if let Some(id) = ended.into_iter().find(|id| self.known.contains_key(id)) {
            return Some(Flaw::Waiting(*id));
        }
        let Some(round) = &self.round else {
            if self.in_control && self.has_news() {
                return Some(Flaw::Idle);
            }
            return None;
        };
        if !self.in_control {
            return Some(Flaw::Safe);
        }
        let wished = round.wishes.each.keys().map(|(id, _)| id);
        let others = round.wishes.stack.iter().flatten().chain(&round.resized);
        if let Some(id) = wished
            .chain(others)
            .chain(round.wishes.keyboard.iter().flatten())
            .find(|id| !self.known.contains_key(id))
        {
            return Some(Flaw::Unknown(*id));
        }
        None
    }

    fn malformed(&self, wish: &Wish) -> Option<Why> {
        if let Wish::AppsBlur(size) = wish
            && *size > BLUR_MOST
        {
            return Some(Why::AppsBlur);
        }
        if let Wish::Animate(_, Some(pace)) = wish
            && !pace.sound()
        {
            return Some(Why::Animation);
        }
        if let Wish::Opens(style) | Wish::Closes(style) = wish
            && !style.sound()
        {
            return Some(Why::Animation);
        }
        if let Wish::View(_, View::LetGo { pace, .. }) | Wish::Row(_, Row::LetGo { pace, .. }) =
            wish
            && !pace.sound()
        {
            return Some(Why::Animation);
        }
        if let Wish::Overview(_, Overview::Runs { pace, .. })
        | Wish::CardsRun(_, Thrown { pace, .. }) = wish
            && !pace.sound()
        {
            return Some(Why::Animation);
        }
        if let Wish::Backdrop(backdrop) = wish
            && (backdrop.blur > BLUR_MOST || backdrop.dimming > 100)
        {
            return Some(Why::Backdrop);
        }
        let id = wish.window()?;
        if self.never_told(id) {
            return Some(Why::NeverTold(id));
        }
        if let Wish::Size(_, size) = wish
            && (size.width == 0 || size.height == 0)
        {
            return Some(Why::EmptySize(id));
        }
        if let Wish::Corners(_, radius) = wish
            && *radius > CORNERS_MOST
        {
            return Some(Why::Corners(id));
        }
        if let Wish::Shadow(_, halo) | Wish::Glow(_, halo) = wish
            && [halo.size, halo.x.unsigned_abs(), halo.y.unsigned_abs()]
                .iter()
                .any(|length| *length > HALO_MOST)
        {
            return Some(Why::Halo(id));
        }
        if let Wish::Blur(_, size) = wish
            && *size > BLUR_MOST
        {
            return Some(Why::Blur(id));
        }
        let shares = match wish {
            Wish::Opacity(_, opacity) => [opacity.focused, opacity.other],
            Wish::Dimming(_, dimming) => [*dimming, 0],
            _ => [0, 0],
        };
        if shares.iter().any(|share| *share > 100) {
            return Some(Why::Opacity(id));
        }
        if let Wish::Border(_, border) = wish
            && (border.width > BORDER_MOST || border.angle >= FULL_TURN)
        {
            return Some(Why::Border(id));
        }
        None
    }

    fn never_told(&self, id: WindowId) -> bool {
        !self.told.contains(&id) && !self.closed.contains(&id) && !self.retired.contains_key(&id)
    }

    fn has_news(&self) -> bool {
        self.dirty
            || !self.opened.is_empty()
            || !self.changed.is_empty()
            || !self.closed.is_empty()
            || self.screens_changed()
            || self.free != self.told_free
            || self.told_main != Some(self.main_to_tell(&self.shows()))
    }

    fn screens_changed(&self) -> bool {
        self.screens != self.told_screens || self.held != self.told_held
    }

    fn begin(&mut self, now: Time) -> Vec<Said> {
        if !self.in_control {
            self.main_screens_seen();
        }
        if !self.in_control || self.round.is_some() || !self.has_news() {
            return Vec::new();
        }
        self.main_screens_seen();
        let shows = self.shows();
        let main = Some(self.main_to_tell(&shows));
        let held = &self.held;
        self.heard_of
            .retain(|place| held.contains(place) && !shows.contains(place));
        self.heard_of.extend(shows);
        let news = News {
            opened: std::mem::take(&mut self.opened).into_iter().collect(),
            changed: std::mem::take(&mut self.changed).into_iter().collect(),
            closed: std::mem::take(&mut self.closed).into_iter().collect(),
            screens: self.screens_changed().then(|| {
                self.screens
                    .iter()
                    .filter(|spot| !self.held.contains(&spot.place))
                    .take(SCREENS)
                    .copied()
                    .collect()
            }),
            held: self.screens_changed().then(|| self.held.clone()),
            free: (self.screens_changed() || self.free != self.told_free).then(|| {
                self.free
                    .iter()
                    .filter(|(place, _)| !self.held.contains(place))
                    .take(SCREENS)
                    .copied()
                    .collect()
            }),
            main: (main != self.told_main).then_some(main).flatten(),
        };
        self.dirty = false;
        self.told_main = main;
        self.told.extend(news.opened.iter().copied());
        self.told_screens.clone_from(&self.screens);
        self.told_held.clone_from(&self.held);
        self.told_free.clone_from(&self.free);
        let number = self.next.wrapping_add(1);
        self.retired
            .retain(|_, retired| retired.saturating_add(3) >= number);
        self.retired
            .extend(news.closed.iter().map(|id| (*id, number)));
        self.open_round(Kind::Manage, news, now)
    }

    fn open_round(&mut self, kind: Kind, news: News, now: Time) -> Vec<Said> {
        self.next = self.next.wrapping_add(1);
        self.round = Some(Round {
            number: self.next,
            stage: Stage::Open(kind),
            opened: now,
            began: now,
            stood_ms: 0,
            wishes: Wishes::default(),
            resized: BTreeSet::new(),
        });
        vec![Said::Round {
            number: self.next,
            kind,
            news,
        }]
    }

    fn managed(&mut self, round: Round, now: Time) -> Vec<Said> {
        let mut resize = Vec::new();
        for ((id, _), wish) in &round.wishes.each {
            let Some(placed) = self.known.get_mut(id) else {
                continue;
            };
            match *wish {
                Wish::Size(_, size) if placed.size != Some(size) || !self.sized.contains(id) => {
                    placed.size = Some(size);
                    self.sized.insert(*id);
                    resize.push((*id, size));
                }
                Wish::Fullscreen(_, on) => placed.fullscreen = on,
                Wish::Maximized(_, on) => placed.maximized = on,
                Wish::Resizing(_, on) => placed.resizing = on,
                Wish::Tiled(_, edges) => placed.tiled = edges,
                _ => {}
            }
        }
        if let Some(keyboard) = round.wishes.keyboard {
            self.keyboard = keyboard.filter(|id| self.known.contains_key(id));
        }
        self.panels_on = round.wishes.panels_on.or(self.panels_on);
        let resized: BTreeSet<WindowId> = resize.iter().map(|(id, _)| *id).collect();
        let mut said = vec![Said::Managed(round.number)];
        if !resize.is_empty() {
            said.push(Said::Resize(resize));
        }
        self.round = Some(Round {
            number: round.number,
            stage: Stage::Redraw,
            opened: now,
            began: now,
            stood_ms: 0,
            wishes: Wishes::default(),
            resized,
        });
        said.extend(self.redrawn(now));
        said
    }

    fn redrawn(&mut self, now: Time) -> Vec<Said> {
        match &self.round {
            Some(round) if round.stage == Stage::Redraw && round.resized.is_empty() => {
                self.render(now)
            }
            _ => Vec::new(),
        }
    }

    fn render(&mut self, now: Time) -> Vec<Said> {
        self.round = None;
        self.open_round(Kind::Render, News::default(), now)
    }

    fn rendered(&mut self, wishes: Wishes) {
        for ((id, _), wish) in &wishes.each {
            let Some(placed) = self.known.get_mut(id) else {
                continue;
            };
            let looks = &mut placed.looks;
            match *wish {
                Wish::Place(_, at) => placed.at = Some(at),
                Wish::Hide(_, hidden) => placed.hidden = hidden,
                Wish::Unseen(_, unseen) => placed.unseen = unseen,
                Wish::OnlyOn(_, only) => placed.only_on = only,
                Wish::Border(_, border) => looks.border = border,
                Wish::Corners(_, radius) => looks.corners = radius,
                Wish::Shadow(_, halo) => looks.shadow = halo,
                Wish::Glow(_, halo) => looks.glow = halo,
                Wish::Opacity(_, opacity) => looks.opacity = opacity,
                Wish::Dimming(_, dimming) => looks.dimming = dimming,
                Wish::Blur(_, size) => looks.blur = size,
                Wish::RealBlur(_, real) => looks.real_blur = real,
                _ => {}
            }
        }
        self.apps_blur = wishes.apps_blur.unwrap_or(self.apps_blur);
        self.apps_real_blur = wishes.apps_real_blur.unwrap_or(self.apps_real_blur);
        self.opens = wishes.opens.unwrap_or(self.opens);
        self.closes = wishes.closes.unwrap_or(self.closes);
        self.passes = wishes.passes.unwrap_or(self.passes);
        let screens = &self.screens;
        let lit = |place: &PlaceId| screens.iter().any(|spot| spot.place == *place);
        self.views
            .retain(|_, view| matches!(view, View::Held { .. }));
        self.views.extend(wishes.views);
        self.views.retain(|place, _| lit(place));
        self.rows = wishes.rows;
        let earlier = std::mem::take(&mut self.overviews).into_iter();
        let lasting = earlier.filter_map(|(place, overview)| Some((place, overview.lasts()?)));
        self.overviews = lasting.chain(wishes.overviews).collect();
        self.overviews.retain(|place, _| lit(place));
        self.cards_run = wishes.cards_run;
        self.backdrop = wishes.backdrop.unwrap_or(self.backdrop);
        self.brings = wishes.brings;
        for (animation, pace) in wishes.paces {
            match pace {
                Some(pace) => self.paces.insert(animation, pace),
                None => self.paces.remove(&animation),
            };
        }
        if let Some(order) = wishes.stack {
            let listed: BTreeSet<WindowId> = order.iter().copied().collect();
            let (untold, mut stack): (Vec<WindowId>, Vec<WindowId>) = self
                .stack
                .iter()
                .copied()
                .filter(|id| !listed.contains(id))
                .partition(|id| self.opened.contains(id));
            stack.extend(order.into_iter().filter(|id| self.known.contains_key(id)));
            stack.extend(untold);
            self.stack = stack;
        }
    }
}

#[cfg(test)]
mod tests;

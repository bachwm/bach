use std::collections::{BTreeMap, BTreeSet};

use super::{Course, Frame, Moment, Motions, NEAR, Pace, Zoom, Zoomed, no_faster};
use crate::layout::Spot;
use crate::places::PlaceId;
use crate::windows::{Drawn, Leaving, Left, Part, Rect, WindowId, Windows, hides};
use crate::workspaces::{Workspace, WorkspaceId, Workspaces};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Passing {
    #[default]
    Slide,
    Fade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Held {
        beside: Option<WorkspaceId>,
        by: i32,
    },
    LetGo {
        speed: i32,
        pace: Pace,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Asks<'a> {
    pub pace: Option<Pace>,
    pub style: Passing,
    pub views: &'a BTreeMap<PlaceId, View>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    from: f64,
    at: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Brought {
    id: Option<WorkspaceId>,
    away: i32,
    turned: Option<Turned>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Turned {
    id: WorkspaceId,
    stood: i32,
    comes: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slid {
    pub on: PlaceId,
    pub down: f64,
    pub come: f64,
    pub sheet: Option<Frame>,
    pub zoomed: Option<Zoomed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Showing {
    id: WorkspaceId,
    number: Option<u32>,
}

impl Showing {
    pub(super) fn id(self) -> WorkspaceId {
        self.id
    }

    fn is_after(self, other: Showing) -> bool {
        match (self.number, other.number) {
            (Some(one), Some(other)) if one != other => one > other,
            _ => self.id > other.id,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Room {
    showing: Showing,
    slot: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Strip {
    spot: Spot,
    rooms: Vec<Room>,
    leaving: Vec<(i32, Leaving)>,
    active: WorkspaceId,
    still: BTreeSet<WindowId>,
    camera: Course<1>,
    held: Option<Held>,
    brought: Brought,
    by_hand: bool,
    style: Passing,
}

impl Strip {
    pub(super) fn screen(&self) -> Rect {
        whole(&self.spot)
    }

    fn standing(spot: &Spot, showing: Showing, asks: &Asks, now: Moment) -> Strip {
        Strip {
            spot: *spot,
            rooms: vec![Room { showing, slot: 0 }],
            leaving: Vec::new(),
            active: showing.id,
            still: BTreeSet::new(),
            camera: Course {
                from: [0.0],
                speed: [0.0],
                to: [0.0],
                near: 0.0,
                pace: asks.pace.unwrap_or(Pace::Spring { ms: 1, bounce: 0 }),
                began: now,
            },
            held: None,
            brought: Brought::default(),
            by_hand: false,
            style: asks.style,
        }
    }

    fn across(&self, units: i32) -> f64 {
        f64::from(units) / f64::from(self.spot.size.height.max(1))
    }

    fn slot_of(&self, id: WorkspaceId) -> Option<i32> {
        let mut rooms = self.rooms.iter();
        let room = rooms.find(|room| room.showing.id == id);
        room.map(|room| room.slot)
    }

    fn runs_to(
        &mut self,
        slot: i32,
        (at, speed): (f64, f64),
        (pace, thrown): (Pace, Option<i32>),
        now: Moment,
    ) {
        let to = f64::from(slot);
        let speed = match thrown {
            Some(thrown) => self.pushed(to - at, thrown, pace),
            None if self.camera.pace == pace => speed,
            None => 0.0,
        };
        self.held = None;
        self.brought = Brought::default();
        self.camera = Course {
            from: [at],
            speed: [speed],
            to: [to],
            near: NEAR / f64::from(self.spot.size.height.max(1)),
            pace,
            began: now,
        };
    }

    fn pushed(&self, way: f64, thrown: i32, pace: Pace) -> f64 {
        no_faster(way, self.across(thrown), pace)
    }

    fn seen(&self, now: Moment) -> Option<(f64, f64)> {
        if let Some(held) = self.held {
            return Some((held.at, 0.0));
        }
        self.camera.at(now).map(|([at], [speed])| (at, speed))
    }

    fn stands_at(&self, now: Moment) -> Option<(f64, f64)> {
        let (at, speed) = self.seen(now)?;
        if self.style == Passing::Slide {
            return Some((at, speed));
        }
        let slots = || self.rooms.iter().map(|room| f64::from(room.slot));
        let first = slots().fold(f64::INFINITY, f64::min);
        let last = slots().fold(f64::NEG_INFINITY, f64::max);
        let runs_off = (at < first && speed < 0.0) || (at > last && speed > 0.0);
        let at = at.max(first).min(last);
        Some((at, if runs_off { 0.0 } else { speed }))
    }

    fn clears(&mut self, slot: i32) {
        self.rooms.retain(|room| room.slot != slot);
        self.leaving.retain(|(of, _)| *of != slot);
    }

    fn brings(
        &mut self,
        windows: &Windows,
        workspaces: &Workspaces,
        drawn: &BTreeSet<WindowId>,
        beside: Option<WorkspaceId>,
        active: Showing,
    ) {
        let Brought { id, turned, .. } = std::mem::take(&mut self.brought);
        let on = self.spot.place;
        let middle = self.slot_of(active.id).unwrap_or(0);
        let beside = beside.filter(|id| *id != active.id);
        let beside = beside.and_then(|id| {
            let workspace = workspaces.shown().get(&id)?;
            let number = workspace.number;
            (workspace.screen == Some(on)).then_some(Showing { id, number })
        });
        let asked = |id: WorkspaceId| beside.is_some_and(|showing| showing.id == id);
        let old = id.filter(|id| !asked(*id) && *id != active.id);
        if let Some(slot) = old.and_then(|id| self.slot_of(id)) {
            self.clears(slot);
        }
        if let Some(turned) = turned.filter(|turned| !asked(turned.id)) {
            self.moves(turned.id, turned.stood);
        }
        let brought = id.filter(|_| old.is_none());
        let turned = turned.filter(|turned| asked(turned.id));
        let Some(showing) = beside else {
            return;
        };
        let id = showing.id;
        let stands = self.slot_of(id);
        let way = if showing.is_after(active) { 1 } else { -1 };
        let free = |slot: &i32| self.rooms.iter().all(|room| room.slot != *slot);
        let mut slots = (1..=i32::MAX).map(|steps| middle.saturating_add(way * steps));
        let turns = |slot: i32| slot.saturating_sub(middle).signum() != way;
        let turned = turned.or_else(|| {
            let stood = stands.filter(|slot| turns(*slot))?;
            let comes = slots.find(free)?;
            Some(Turned { id, stood, comes })
        });
        let Some(slot) = stands.or_else(|| slots.find(free)) else {
            return;
        };
        self.clears(slot);
        self.rooms.push(Room { showing, slot });
        let its_own = |one: WindowId| workspaces.on(one) == Some(id) && !drawn.contains(&one);
        let waiting = windows.waiting_on(on, its_own);
        if !waiting.gone.is_empty() {
            self.leaving.push((slot, waiting));
        }
        let goes_to = turned.map_or(slot, |turned| turned.comes);
        self.brought = Brought {
            id: brought.or(stands.is_none().then_some(id)),
            away: goes_to.saturating_sub(middle),
            turned,
        };
    }

    fn moves(&mut self, id: WorkspaceId, to: i32) {
        let Some(from) = self.slot_of(id) else {
            return;
        };
        for room in self.rooms.iter_mut().filter(|room| room.slot == from) {
            room.slot = to;
        }
        for (slot, _) in self.leaving.iter_mut().filter(|(slot, _)| *slot == from) {
            *slot = to;
        }
    }

    fn turns_round(&mut self, at: f64) {
        if let Some(Turned { id, stood, comes }) = self.brought.turned {
            let seen = (f64::from(stood) - at).abs() < 1.0;
            self.moves(id, if seen { stood } else { comes });
        }
    }

    fn keeps_what_is_near(&mut self, at: f64, active: WorkspaceId) {
        self.rooms
            .retain(|room| room.showing.id == active || (f64::from(room.slot) - at).abs() < 1.0);
        let rooms = &self.rooms;
        self.leaving
            .retain(|(slot, _)| rooms.iter().any(|room| room.slot == *slot));
    }

    fn leaves(&self, id: WindowId) -> Option<i32> {
        let mut leaving = self.leaving.iter();
        let left = leaving.find(|(_, left)| left.gone.contains_key(&id));
        left.map(|(slot, _)| *slot)
    }

    fn holds(&self, id: WindowId, home: WorkspaceId) -> Option<i32> {
        if home != self.active || self.still.contains(&id) {
            return None;
        }
        self.slot_of(home)
    }

    fn slid(&self, slot: i32, now: Moment) -> Option<Slid> {
        let (at, _) = self.stands_at(now)?;
        let slot = f64::from(slot);
        let (down, come) = match self.style {
            Passing::Slide => ((slot - at) * f64::from(self.spot.size.height), 1.0),
            Passing::Fade => (0.0, (1.0 - (slot - at).abs()).max(0.0)),
        };
        let sheet = (self.style == Passing::Slide).then(|| Frame {
            x: f64::from(self.spot.at.x),
            y: f64::from(self.spot.at.y) + down,
            width: f64::from(self.spot.size.width),
            height: f64::from(self.spot.size.height),
        });
        Some(Slid {
            on: self.spot.place,
            down,
            come,
            sheet,
            zoomed: None,
        })
    }
}

pub(super) fn whole(spot: &Spot) -> Rect {
    Rect {
        at: spot.at,
        size: spot.size,
    }
}

pub(super) fn windows_of(all: &[Drawn]) -> BTreeSet<WindowId> {
    let window = |drawn: &Drawn| match drawn.part {
        Part::Window(id) => Some(id),
        _ => None,
    };
    all.iter().filter_map(window).collect()
}

impl Motions {
    pub(super) fn pass(
        &mut self,
        windows: &Windows,
        workspaces: &Workspaces,
        mappings: &BTreeMap<WindowId, u64>,
        (asks, jumps): (Option<Asks>, bool),
    ) -> (Vec<Rect>, Vec<Drawn>) {
        let now = self.now;
        let before = std::mem::take(&mut self.showing);
        self.showing = showing(windows.lit(), workspaces, &before);
        let switched = windows.lit().iter().filter(|spot| {
            let both = before.get(&spot.place).zip(self.showing.get(&spot.place));
            both.is_some_and(|(old, new)| old.id != new.id)
        });
        let switched = switched.map(whole).collect();
        self.zoom(windows, workspaces, jumps);
        let zooms = &self.zooms;
        self.strips.retain(|place, _| !zooms.contains_key(place));
        let Some(asks) = asks else {
            self.strips.clear();
            return (switched, self.pictured(windows));
        };
        self.strips.retain(|_, strip| {
            let goes_on = asks.pace.is_some() || strip.by_hand;
            goes_on && strip.style == asks.style && strip.seen(now).is_some()
        });
        let live = windows.drawn();
        let drawn = windows_of(&live);
        for strip in self.strips.values_mut() {
            strip.still.retain(|id| drawn.contains(id));
            for (_, left) in &mut strip.leaving {
                left.gone.retain(|id, left| {
                    !drawn.contains(id) && mappings.get(id) == Some(&left.mapping)
                });
            }
            strip.leaving.retain(|(_, left)| !left.gone.is_empty());
        }
        for spot in windows.lit() {
            let place = spot.place;
            if self.zooms.contains_key(&place) {
                continue;
            }
            let view = asks.views.get(&place).copied();
            let shows = self.showing.get(&place).copied();
            let earlier = before.get(&place).copied();
            let earlier = earlier.or(shows.filter(|_| matches!(view, Some(View::Held { .. }))));
            let Some((old, new)) = earlier.zip(shows) else {
                self.strips.remove(&place);
                continue;
            };
            let mut strip = self.strips.remove(&place);
            let was_held = strip.as_ref().is_some_and(|strip| strip.held.is_some());
            let thrown = match view {
                Some(View::LetGo { speed, pace }) if was_held => Some((pace, Some(speed))),
                _ => None,
            };
            if old.id != new.id {
                let moved = |old: &Workspace| old.screen.is_some_and(|on| on != place);
                let moved = workspaces.shown().get(&old.id).is_some_and(moved);
                let runs = thrown.or(asks.pace.map(|pace| (pace, None)));
                strip = runs.filter(|_| !moved).map(|runs| {
                    let strip = strip.unwrap_or_else(|| Strip::standing(spot, old, &asks, now));
                    self.switched(strip, workspaces, &drawn, (old, new), runs)
                });
            } else if let Some(runs) = thrown {
                strip = strip.map(|strip| self.returns(strip, &drawn, runs));
            }
            if let Some(View::Held { beside, by }) = view {
                let mut had = strip.unwrap_or_else(|| Strip::standing(spot, new, &asks, now));
                let spent = if was_held && old.id != new.id { by } else { 0 };
                if had.held.is_none() {
                    let (at, _) = had.stands_at(now).unwrap_or_default();
                    had.keeps_what_is_near(at, new.id);
                }
                had.brings(windows, workspaces, &drawn, beside, new);
                strip = Some(self.held(had, new.id, (by, spent)));
            }
            self.strips.extend(strip.map(|strip| (place, strip)));
        }
        let all = if self.leaving().is_empty() && self.zooms.is_empty() {
            live
        } else {
            self.pictured(windows)
        };
        let had = self.strips.len();
        self.strips.retain(|_, strip| {
            let covers = |one: &Drawn| {
                matches!(one.part, Part::Window(_))
                    && one.may_be_on(strip.spot.place)
                    && hides(one.at, one.size, &strip.spot)
            };
            !all.iter().any(covers)
        });
        if had == self.strips.len() {
            (switched, all)
        } else {
            (switched, self.pictured(windows))
        }
    }

    fn switched(
        &self,
        mut strip: Strip,
        workspaces: &Workspaces,
        drawn: &BTreeSet<WindowId>,
        (old, new): (Showing, Showing),
        (pace, thrown): (Pace, Option<i32>),
    ) -> Strip {
        let now = self.now;
        let seen = strip.stands_at(now).unwrap_or_default();
        let stood = self.tracks.iter().filter(|(_, track)| !track.leaves);
        let still = stood.filter(|(id, _)| drawn.contains(id));
        strip.still.extend(still.map(|(id, _)| *id));
        if let Some(slot) = strip.slot_of(old.id) {
            let lay = self.order.iter().enumerate();
            let lay: BTreeMap<WindowId, usize> = lay.map(|(at, id)| (*id, at)).collect();
            let gone = self.tracks.iter().filter_map(|(id, track)| {
                let leaves = track.home == Some(old.id) && !drawn.contains(id) && !track.leaves;
                let left = Left {
                    rank: *lay.get(id)?,
                    at: track.stands.at,
                    mapping: track.mapping,
                };
                leaves.then_some((*id, left))
            });
            let gone: BTreeMap<WindowId, Left> = gone.collect();
            if !gone.is_empty() {
                let on = strip.spot.place;
                strip.leaving.push((slot, Leaving { on, lay, gone }));
            }
        }
        let near = |room: &Room| (f64::from(room.slot) - seen.0).abs() < 1.0;
        let any = strip.rooms.iter().any(near);
        strip
            .rooms
            .retain(|room| near(room) || (!any && room.showing.id == old.id));
        let rooms = &strip.rooms;
        strip
            .leaving
            .retain(|(slot, _)| rooms.iter().any(|room| room.slot == *slot));
        let gone = |room: &Room| !workspaces.shown().contains_key(&room.showing.id);
        let again = |room: &Room| {
            room.showing.id == new.id
                || (gone(room) && room.showing.number.is_some_and(|it| Some(it) == new.number))
        };
        let slot = if let Some(room) = strip.rooms.iter_mut().find(|room| again(room)) {
            room.showing = new;
            let slot = room.slot;
            strip.leaving.retain(|(of, _)| *of != slot);
            slot
        } else {
            let slots = strip.rooms.iter().map(|room| room.slot);
            let slot = if new.is_after(old) {
                slots.max().unwrap_or(0).saturating_add(1)
            } else {
                slots.min().unwrap_or(0).saturating_sub(1)
            };
            strip.rooms.push(Room { showing: new, slot });
            slot
        };
        strip.active = new.id;
        strip.runs_to(slot, seen, (pace, thrown), now);
        strip
    }

    fn returns(
        &self,
        mut strip: Strip,
        drawn: &BTreeSet<WindowId>,
        runs: (Pace, Option<i32>),
    ) -> Strip {
        let stood = self.tracks.iter();
        let stood = stood.filter(|(_, track)| !track.leaves && track.slides.is_none());
        let still = stood.filter(|(id, _)| drawn.contains(id));
        strip.still.extend(still.map(|(id, _)| *id));
        let slot = strip.slot_of(strip.active).unwrap_or(0);
        let seen = strip.stands_at(self.now).unwrap_or_default();
        strip.runs_to(slot, seen, runs, self.now);
        strip
    }

    fn held(&self, mut strip: Strip, active: WorkspaceId, (by, spent): (i32, i32)) -> Strip {
        let slot = f64::from(strip.slot_of(active).unwrap_or(0));
        let from = strip.held.map(|held| held.from).unwrap_or_else(|| {
            let (at, _) = strip.stands_at(self.now).unwrap_or((slot, 0.0));
            at - slot - strip.across(spent).clamp(-1.0, 1.0)
        });
        let by = strip.across(by).clamp(-1.0, 1.0);
        let brought = strip.brought;
        let far = if (brought.away > 0) == (by > 0.0) {
            f64::from(brought.away).abs().max(1.0)
        } else {
            1.0
        };
        let stretched = if far > 1.0 {
            (far - from * by.signum()).max(1.0)
        } else {
            1.0
        };
        let gone = from + by * stretched;
        let at = slot + gone.max(from.min(-far)).min(from.max(far));
        strip.held = Some(Held { from, at });
        strip.turns_round(at);
        strip.by_hand = true;
        strip
    }

    pub(super) fn leaving(&self) -> Vec<&Leaving> {
        let left = self.strips.values().flat_map(|strip| &strip.leaving);
        left.map(|(_, left)| left).collect()
    }

    pub fn pictured(&self, windows: &Windows) -> Vec<Drawn> {
        let mut waiting = self.leaving();
        waiting.extend(self.zooms.values().map(Zoom::waiting));
        let mut all = windows.drawn_with(&waiting, |place| self.zooms.contains_key(&place));
        if !self.zooms.is_empty() {
            all.iter_mut().for_each(|one| one.confined = true);
        }
        all
    }

    pub(super) fn slides(
        &self,
        id: WindowId,
        home: Option<WorkspaceId>,
        only: Option<PlaceId>,
    ) -> Option<PlaceId> {
        let on = self.passes_on(id, home, only);
        on.map(|(strip, _)| strip.spot.place)
    }

    fn passes_on(
        &self,
        id: WindowId,
        home: Option<WorkspaceId>,
        only: Option<PlaceId>,
    ) -> Option<(&Strip, i32)> {
        let here = move |strip: &&Strip| only.is_none_or(|only| only == strip.spot.place);
        let strips = || self.strips.values().filter(here);
        let leaves = strips().find_map(|strip| Some((strip, strip.leaves(id)?)));
        leaves.or_else(|| strips().find_map(|strip| Some((strip, strip.holds(id, home?)?))))
    }

    pub fn slid(&self, id: WindowId) -> Option<Slid> {
        let track = self.tracks.get(&id)?;
        if let Some(on) = track.zooms_on {
            return self.zoomed(on, track.only_on);
        }
        let (strip, slot) = self.passes_on(id, track.home, track.only_on)?;
        strip.slid(slot, self.now)
    }
}

fn showing(
    lit: &[Spot],
    workspaces: &Workspaces,
    before: &BTreeMap<PlaceId, Showing>,
) -> BTreeMap<PlaceId, Showing> {
    let mut showing = BTreeMap::new();
    for place in lit.iter().map(|spot| spot.place) {
        let shown =
            |workspace: &Workspace| workspace.states.active && workspace.screen == Some(place);
        let earlier = before.get(&place).map(|earlier| earlier.id);
        let mut active: Vec<_> = workspaces.shown().iter().collect();
        active.retain(|(_, workspace)| shown(workspace));
        let kept = active.iter().find(|(id, _)| Some(**id) == earlier);
        if let Some((id, workspace)) = kept.or(active.first()) {
            let number = workspace.number;
            showing.insert(place, Showing { id: **id, number });
        }
    }
    showing
}

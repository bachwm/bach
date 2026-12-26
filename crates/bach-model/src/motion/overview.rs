use std::collections::{BTreeMap, BTreeSet};

use super::slide::windows_of;
use super::{Animation, Course, Frame, Moment, Motions, NEAR, Pace, Slid, no_faster};
use crate::layout::{Size, Spot};
use crate::places::PlaceId;
use crate::windows::{Leaving, Rect, WindowId, Windows};
use crate::workspaces::{Card, WorkspaceId, Workspaces, seen_on};

const SHARES: f64 = 1000.0;
const NEARLY_WHOLE: f64 = 1e-6;
const TURNS: Pace = Pace::Spring { ms: 300, bounce: 0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overview {
    Held { by: i32 },
    Open,
    Runs { open: bool, speed: i32, pace: Pace },
}

impl Overview {
    pub fn opens(self) -> bool {
        !matches!(self, Overview::Runs { open: false, .. })
    }

    pub(crate) fn lasts(self) -> Option<Overview> {
        match self {
            Overview::Runs { open, .. } => open.then_some(Overview::Open),
            other => Some(other),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thrown {
    pub speed: i32,
    pub pace: Pace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Backdrop {
    pub blur: u32,
    pub dimming: u32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoomed {
    pub from: Frame,
    pub to: Frame,
    pub moves: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ZoomedOn {
    place: PlaceId,
    card: Option<WorkspaceId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Way<const N: usize> {
    stands: [f64; N],
    course: Option<Course<N>>,
}

impl<const N: usize> Way<N> {
    fn still(stands: [f64; N]) -> Way<N> {
        Way {
            stands,
            course: None,
        }
    }

    fn on_the_way(&self, now: Moment) -> Option<([f64; N], [f64; N])> {
        self.course?.at(now)
    }

    fn seen(&self, now: Moment) -> [f64; N] {
        self.on_the_way(now).map_or(self.stands, |(at, _)| at)
    }

    fn runs(
        self,
        to: [f64; N],
        (pace, thrown): (Pace, Option<[f64; N]>),
        near: f64,
        now: Moment,
    ) -> Way<N> {
        if to == self.stands {
            return self;
        }
        let (from, had) = self.on_the_way(now).unwrap_or((self.stands, [0.0; N]));
        let same = self.course.is_some_and(|course| course.pace == pace);
        let speed = match thrown {
            Some(mut thrown) => {
                for ((speed, from), to) in thrown.iter_mut().zip(from).zip(to) {
                    *speed = no_faster(to - from, *speed, pace);
                }
                thrown
            }
            None if same => had,
            None => [0.0; N],
        };
        Way {
            stands: to,
            course: Some(Course {
                from,
                speed,
                to,
                near,
                pace,
                began: now,
            }),
        }
    }

    fn follows(self, to: [f64; N], now: Moment) -> Way<N> {
        let mut by = to;
        for (by, was) in by.iter_mut().zip(self.stands) {
            *by -= was;
        }
        let along = |mut at: [f64; N]| {
            for (at, by) in at.iter_mut().zip(by) {
                *at += by;
            }
            at
        };
        let course = self.course.filter(|course| course.at(now).is_some());
        Way {
            stands: to,
            course: course.map(|course| Course {
                from: along(course.from),
                to: along(course.to),
                ..course
            }),
        }
    }

    fn rests(&self, now: Moment) -> bool {
        self.on_the_way(now).is_none()
    }
}

type Place = Way<3>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Zoom {
    spot: Spot,
    cards: BTreeMap<WorkspaceId, Place>,
    active: WorkspaceId,
    apart: Option<Place>,
    share: Way<1>,
    held: Option<f64>,
    opens: bool,
    waiting: Leaving,
}

fn sides(card: Card) -> [f64; 3] {
    [
        f64::from(card.at.x),
        f64::from(card.at.y),
        f64::from(card.width),
    ]
}

impl Zoom {
    fn closed(spot: &Spot, active: WorkspaceId) -> Zoom {
        Zoom {
            spot: *spot,
            cards: BTreeMap::new(),
            active,
            apart: None,
            share: Way::still([0.0]),
            held: None,
            opens: true,
            waiting: Leaving::none(spot.place),
        }
    }

    pub(super) fn waiting(&self) -> &Leaving {
        &self.waiting
    }

    pub(super) fn screen(&self) -> Rect {
        super::slide::whole(&self.spot)
    }

    pub(super) fn arrives(&mut self) {
        self.share.course = None;
        self.apart = None;
        for card in self.cards.values_mut() {
            card.course = None;
        }
    }

    fn is_gone(&self, now: Moment) -> bool {
        !self.opens && self.share.rests(now)
    }

    pub(super) fn moves(&self, now: Moment) -> bool {
        let cards = self.cards.values().chain(&self.apart);
        !self.share.rests(now) || cards.into_iter().any(|card| !card.rests(now))
    }

    fn arranges(
        &mut self,
        places: BTreeMap<WorkspaceId, [f64; 3]>,
        active: WorkspaceId,
        (thrown, runs, jumps): (Option<Thrown>, Option<Pace>, bool),
        now: Moment,
    ) {
        let before = self.anchor();
        let stands_open = self.share.stands == [1.0] && self.share.rests(now);
        let mut earlier = std::mem::take(&mut self.cards);
        let goes = |card: Place, to: [f64; 3]| match thrown {
            _ if jumps => Way::still(to),
            Some(Thrown { speed, pace }) => {
                let speed = (speed != 0).then(|| [0.0, -f64::from(speed), 0.0]);
                card.runs(to, (pace, speed), NEAR, now)
            }
            None if card.stands == to => card,
            None => card.follows(to, now),
        };
        for (id, to) in places {
            let card = earlier.remove(&id);
            let card = card.map_or(Way::still(to), |card| goes(card, to));
            self.cards.insert(id, card);
        }
        let switched = self.active != active;
        self.active = active;
        let Some(card) = self.cards.get(&active) else {
            return;
        };
        let pace = thrown.map(|thrown| thrown.pace).or(runs);
        self.apart = match (self.apart, before, pace) {
            _ if stands_open || jumps => None,
            (_, Some(before), Some(pace)) if switched => {
                Some(before.runs(card.stands, (pace, None), NEAR, now))
            }
            (Some(apart), ..) if !switched => Some(goes(apart, card.stands)),
            _ => None,
        }
        .filter(|apart| !apart.rests(now));
    }

    fn goes(&mut self, wish: Overview, jumps: bool, now: Moment) {
        let [seen] = self.share.seen(now);
        self.opens = wish.opens();
        match wish {
            Overview::Held { by } => {
                let from = *self.held.get_or_insert(seen);
                let at = (from + f64::from(by) / SHARES).clamp(0.0, 1.0);
                self.share = Way::still([at]);
            }
            Overview::Open => {
                self.held = None;
                if self.share.stands != [1.0] || jumps {
                    self.share = Way::still([1.0]);
                }
            }
            Overview::Runs { open, speed, pace } => {
                let to = if open { [1.0] } else { [0.0] };
                self.held = None;
                self.share = if jumps {
                    Way::still(to)
                } else {
                    let speed = (speed != 0).then(|| [f64::from(speed) / SHARES]);
                    let near = NEAR / f64::from(self.spot.size.height.max(1));
                    self.share.runs(to, (pace, speed), near, now)
                };
            }
        }
    }

    fn anchor(&self) -> Option<Place> {
        self.apart.or_else(|| self.cards.get(&self.active).copied())
    }

    fn shown(&self, card: &Place, now: Moment) -> Option<Frame> {
        let [ax, ay, aw] = self.anchor()?.seen(now);
        let [x, y, width] = card.seen(now);
        let [share] = self.share.seen(now);
        let Size {
            width: wide,
            height: high,
        } = self.spot.size;
        let (wide, high) = (f64::from(wide.max(1)), f64::from(high.max(1)));
        let small = (aw / wide).max(NEARLY_WHOLE);
        let grown = small.powf(share - 1.0);
        let still = if (1.0 - small).abs() < NEARLY_WHOLE {
            share - 1.0
        } else {
            (1.0 - grown) / (1.0 - small)
        };
        let width = width * grown;
        Some(Frame {
            x: f64::from(self.spot.at.x) + x * grown + ax * still,
            y: f64::from(self.spot.at.y) + y * grown + ay * still,
            width,
            height: width * high / wide,
        })
    }

    fn screen_frame(&self) -> Frame {
        Frame::of(self.screen())
    }

    fn slid(&self, home: Option<WorkspaceId>, whole: bool, now: Moment) -> Slid {
        let card = self.cards.get(&home.unwrap_or(self.active));
        let to = card.and_then(|card| self.shown(card, now));
        let from = self.screen_frame();
        let nowhere = Frame {
            width: 0.0,
            height: 0.0,
            ..from
        };
        let sheet = if whole { Some(from) } else { to };
        Slid {
            on: self.spot.place,
            down: 0.0,
            come: 1.0,
            sheet: to.and(sheet).or(Some(nowhere)),
            zoomed: Some(Zoomed {
                from,
                to: to.unwrap_or(from),
                moves: self.held.is_some() || self.moves(now),
            }),
        }
    }
}

impl Motions {
    pub(super) fn zoom(&mut self, windows: &Windows, workspaces: &Workspaces, jumps: bool) {
        let now = self.now;
        let mut earlier = std::mem::take(&mut self.zooms);
        let Some(laid) = windows.laid() else {
            return;
        };
        if earlier.is_empty() && laid.overviews.is_empty() {
            return;
        }
        let drawn = windows_of(&windows.drawn());
        for spot in windows.lit() {
            let place = spot.place;
            let wish = laid.overviews.get(&place).copied();
            let wish = wish.filter(|_| workspaces.shows_cards(place));
            let had = earlier.remove(&place);
            let Some(active) = self.showing.get(&place).map(|showing| showing.id()) else {
                continue;
            };
            let shown = workspaces.shown().iter();
            let here = shown.filter(|(_, workspace)| workspace.screen == Some(place));
            let cards = here.filter_map(|(id, workspace)| Some((*id, sides(workspace.card?))));
            let cards: BTreeMap<WorkspaceId, [f64; 3]> = cards.collect();
            if !cards.contains_key(&active) {
                continue;
            }
            let mut zoom = match (had, wish) {
                (Some(zoom), Some(_)) => zoom,
                (Some(zoom), None) if !zoom.opens => zoom,
                (None, Some(wish)) if wish.opens() => Zoom::closed(spot, active),
                _ => continue,
            };
            zoom.spot = *spot;
            let runs = match wish {
                Some(Overview::Runs { pace, .. }) => Some(pace),
                _ => zoom.share.course.map(|course| course.pace),
            };
            let runs = runs.or_else(|| laid.paces.get(&Animation::Workspace).copied());
            let runs = runs.or(zoom.held.map(|_| TURNS));
            let thrown = laid.cards_run.get(&place).copied();
            let homes: BTreeSet<WorkspaceId> = cards.keys().copied().collect();
            zoom.arranges(cards, active, (thrown, runs, jumps), now);
            if let Some(wish) = wish {
                zoom.goes(wish, jumps, now);
            }
            if zoom.is_gone(now) {
                continue;
            }
            let waits = |id: WindowId| {
                let only = laid.only_on.get(&id).copied();
                let stays = workspaces.stays(id);
                let on = only.or(stays.map(|(_, stays)| stays));
                let shows =
                    stays.is_some_and(|(home, stays)| stays != place || homes.contains(&home));
                !drawn.contains(&id) && on == Some(place) && shows
            };
            zoom.waiting = windows.waiting_on(place, waits);
            self.zooms.insert(place, zoom);
        }
    }

    pub fn is_zoomed(&self, place: PlaceId) -> bool {
        self.zooms.contains_key(&place)
    }

    pub fn cards(&self, place: PlaceId) -> Vec<(WorkspaceId, Zoomed)> {
        let Some(zoom) = self.zooms.get(&place) else {
            return Vec::new();
        };
        let cards = zoom.cards.iter();
        let from = zoom.screen_frame();
        let moves = zoom.held.is_some() || zoom.moves(self.now);
        let shown = cards.filter_map(|(id, card)| {
            let to = zoom.shown(card, self.now)?;
            Some((*id, Zoomed { from, to, moves }))
        });
        shown.collect()
    }

    pub fn openness(&self, place: PlaceId) -> f64 {
        let zoom = self.zooms.get(&place);
        zoom.map_or(0.0, |zoom| zoom.share.seen(self.now)[0])
    }

    pub(super) fn zooms_on(
        &self,
        home: Option<(WorkspaceId, PlaceId)>,
        only: Option<PlaceId>,
        on: PlaceId,
    ) -> Option<ZoomedOn> {
        let place = seen_on(only, home).unwrap_or(on);
        let card = home.filter(|(_, stays)| *stays == place);
        self.zooms.contains_key(&place).then_some(ZoomedOn {
            place,
            card: card.map(|(home, _)| home),
        })
    }

    pub(super) fn zoomed(&self, on: ZoomedOn, only: Option<PlaceId>) -> Option<Slid> {
        let zoom = self.zooms.get(&on.place)?;
        Some(zoom.slid(on.card, only.is_some(), self.now))
    }
}

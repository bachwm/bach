use std::collections::BTreeSet;

use crate::identity::{Connected, Match, Port, Remembered, recognise};
use crate::places::PlaceId;

pub const SETS: usize = 64;
pub const SCREENS: usize = 16;
pub const EDGE: u32 = 16_384;
const BUILT_IN_KINDS: [u32; 3] = [7, 14, 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub place: PlaceId,
    pub monitor: Connected,
    pub size: Size,
    pub wished: Option<Point>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub place: PlaceId,
    pub at: Point,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub monitor: Connected,
    pub at: Point,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    pub members: Vec<Member>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    Nothing,
    Memory,
    Part,
    Desktop,
    Order,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsound {
    Overlap(PlaceId, PlaceId),
    Apart(PlaceId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arranged {
    pub basis: Basis,
    pub moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recall {
    Now,
    Later,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layouts {
    known: Vec<Arrangement>,
    desk: Vec<Screen>,
    shown: Vec<Spot>,
    said: Vec<Screen>,
    stood: Vec<Spot>,
    added: BTreeSet<PlaceId>,
    unsound: Option<Unsound>,
    held: Option<(Vec<Screen>, Vec<Spot>)>,
    owed_back: Option<(Vec<Screen>, Vec<Spot>)>,
}

pub fn built_in(port: &Port) -> bool {
    BUILT_IN_KINDS.contains(&port.kind)
}

fn fits(size: Size) -> bool {
    (1..=EDGE).contains(&size.width) && (1..=EDGE).contains(&size.height)
}

fn span(from: i32, length: u32) -> (i64, i64) {
    let from = i64::from(from);
    (from, from.saturating_add(i64::from(length)))
}

fn shared(a: (i64, i64), b: (i64, i64)) -> i64 {
    a.1.min(b.1).saturating_sub(a.0.max(b.0))
}

fn overlap(a: &(Point, Size), b: &(Point, Size)) -> bool {
    shared(span(a.0.x, a.1.width), span(b.0.x, b.1.width)) > 0
        && shared(span(a.0.y, a.1.height), span(b.0.y, b.1.height)) > 0
}

fn touch(a: &(Point, Size), b: &(Point, Size)) -> bool {
    let across = shared(span(a.0.x, a.1.width), span(b.0.x, b.1.width));
    let down = shared(span(a.0.y, a.1.height), span(b.0.y, b.1.height));
    (across == 0 && down > 0) || (down == 0 && across > 0)
}

pub fn sound(spots: &[(Point, Size)]) -> bool {
    if spots.is_empty() {
        return false;
    }
    if !spots.iter().all(|(_, size)| fits(*size)) {
        return false;
    }
    let left = spots.iter().map(|(at, _)| at.x).min();
    let top = spots.iter().map(|(at, _)| at.y).min();
    if left != Some(0) || top != Some(0) {
        return false;
    }
    let pairs = || {
        spots
            .iter()
            .enumerate()
            .flat_map(|(i, a)| spots.iter().skip(i.saturating_add(1)).map(move |b| (a, b)))
    };
    if pairs().any(|(a, b)| overlap(a, b)) {
        return false;
    }
    joined(spots).len() == spots.len()
}

fn joined(spots: &[(Point, Size)]) -> BTreeSet<usize> {
    let mut reached: BTreeSet<usize> = BTreeSet::from([0]);
    loop {
        let more: Vec<usize> = spots
            .iter()
            .enumerate()
            .filter(|(i, _)| !reached.contains(i))
            .filter(|(_, spot)| {
                reached
                    .iter()
                    .filter_map(|r| spots.get(*r))
                    .any(|other| touch(spot, other))
            })
            .map(|(i, _)| i)
            .collect();
        if more.is_empty() {
            break;
        }
        reached.extend(more);
    }
    reached
}

fn moved_to_the_corner(from: i32, corner: i32) -> i32 {
    let moved = i64::from(from).saturating_sub(i64::from(corner));
    i32::try_from(moved).unwrap_or(i32::MAX)
}

fn wished(screens: &[Screen]) -> Option<Result<Vec<Spot>, Unsound>> {
    let mut asked: Vec<(PlaceId, Point, Size)> = screens
        .iter()
        .filter_map(|screen| Some((screen.place, screen.wished?, screen.size)))
        .collect();
    asked.sort_by_key(|(place, _, _)| *place);
    let left = asked.iter().map(|(_, at, _)| at.x).min()?;
    let top = asked.iter().map(|(_, at, _)| at.y).min()?;
    let spots: Vec<Spot> = asked
        .iter()
        .map(|(place, at, size)| Spot {
            place: *place,
            at: Point {
                x: moved_to_the_corner(at.x, left),
                y: moved_to_the_corner(at.y, top),
            },
            size: *size,
        })
        .collect();
    let plain: Vec<(Point, Size)> = asked.iter().map(|(_, at, size)| (*at, *size)).collect();
    let clash = spots
        .iter()
        .zip(&plain)
        .enumerate()
        .find_map(|(i, (a, one))| {
            let later = spots.iter().zip(&plain).skip(i.saturating_add(1));
            later
                .filter(|(_, other)| overlap(one, other))
                .map(|(b, _)| Unsound::Overlap(a.place, b.place))
                .next()
        });
    if let Some(clash) = clash {
        return Some(Err(clash));
    }
    let reached = joined(&plain);
    let apart = spots
        .iter()
        .enumerate()
        .find(|(i, _)| !reached.contains(i))
        .map(|(_, spot)| Unsound::Apart(spot.place));
    Some(match apart {
        Some(apart) => Err(apart),
        None => Ok(spots),
    })
}

fn usable(arrangement: &Arrangement) -> bool {
    if arrangement.members.len() > SCREENS {
        return false;
    }
    let spots: Vec<(Point, Size)> = arrangement
        .members
        .iter()
        .map(|member| (member.at, member.size))
        .collect();
    sound(&spots)
}

fn right_edge(spot: &Spot) -> i64 {
    span(spot.at.x, spot.size.width).1
}

fn beside(spots: &mut Vec<Spot>, screen: &Screen) {
    let neighbour = spots
        .iter()
        .max_by_key(|spot| (right_edge(spot), std::cmp::Reverse(spot.at.y)));
    let at = match neighbour {
        Some(spot) => Point {
            x: i32::try_from(right_edge(spot)).unwrap_or(i32::MAX),
            y: spot.at.y,
        },
        None => Point { x: 0, y: 0 },
    };
    spots.push(Spot {
        place: screen.place,
        at,
        size: screen.size,
    });
}

fn as_they_stood(stood: &[(&Screen, Point, Size)], whole: bool) -> Vec<Spot> {
    if whole && stood.iter().all(|(screen, _, size)| screen.size == *size) {
        return stood
            .iter()
            .map(|(screen, at, _)| Spot {
                place: screen.place,
                at: *at,
                size: screen.size,
            })
            .collect();
    }
    let mut ordered: Vec<&(&Screen, Point, Size)> = stood.iter().collect();
    ordered.sort_by_key(|(screen, at, _)| (*at, screen.place));
    let mut spots = Vec::new();
    for (screen, _, _) in ordered {
        beside(&mut spots, screen);
    }
    spots
}

fn within(arrangement: &Arrangement, screens: &[Screen]) -> Option<Vec<Option<usize>>> {
    if arrangement.members.is_empty() || arrangement.members.len() > screens.len() {
        return None;
    }
    let remembered: Vec<Remembered> = arrangement
        .members
        .iter()
        .map(|member| Remembered {
            key: member.monitor.key.clone(),
            port: member.monitor.port.clone(),
            seen: 0,
        })
        .collect();
    let connected: Vec<Connected> = screens
        .iter()
        .map(|screen| screen.monitor.clone())
        .collect();
    let found: Vec<Option<usize>> = recognise(&remembered, &connected)
        .into_iter()
        .map(|matched| match matched {
            Match::Known { remembered, .. } => Some(remembered),
            Match::New => None,
        })
        .collect();
    let distinct: BTreeSet<usize> = found.iter().flatten().copied().collect();
    let every_member = distinct.len() == arrangement.members.len();
    let each_once = found.iter().flatten().count() == distinct.len();
    (every_member && each_once).then_some(found)
}

fn by_memory<'a>(
    arrangement: &Arrangement,
    found: &[Option<usize>],
    screens: &'a [Screen],
) -> Vec<(&'a Screen, Point, Size)> {
    screens
        .iter()
        .zip(found)
        .filter_map(|(screen, member)| {
            let member = arrangement.members.get((*member)?)?;
            Some((screen, member.at, member.size))
        })
        .collect()
}

impl Layouts {
    pub fn new(known: Vec<Arrangement>) -> Layouts {
        let mut kept: Vec<Arrangement> = known.into_iter().filter(usable).collect();
        let extra = kept.len().saturating_sub(SETS);
        kept.drain(..extra);
        Layouts {
            known: kept,
            desk: Vec::new(),
            shown: Vec::new(),
            said: Vec::new(),
            stood: Vec::new(),
            added: BTreeSet::new(),
            unsound: None,
            held: None,
            owed_back: None,
        }
    }

    pub fn hold(&mut self) {
        self.held = self
            .owed_back
            .clone()
            .or_else(|| Some((self.desk.clone(), self.shown.clone())));
    }

    pub fn put_back(&mut self) {
        if let Some(held) = self.held.take() {
            self.owed_back = Some(held);
        }
    }

    fn given_back(&self, screens: &[Screen]) -> Option<Vec<Spot>> {
        let (desk, shown) = self.owed_back.as_ref()?;
        if screens.len() != desk.len() {
            return None;
        }
        let stood: Vec<(&Screen, Point, Size)> = screens
            .iter()
            .filter_map(|screen| {
                desk.iter().find(|was| {
                    was.place == screen.place && was.monitor.key == screen.monitor.key
                })?;
                let spot = shown.iter().find(|spot| spot.place == screen.place)?;
                Some((screen, spot.at, spot.size))
            })
            .collect();
        let whole = shown.len() == desk.len();
        (stood.len() == screens.len()).then(|| as_they_stood(&stood, whole))
    }

    pub fn closed(&mut self, open: &[PlaceId]) {
        for kept in [&mut self.held, &mut self.owed_back] {
            if let Some((desk, _)) = kept.as_mut() {
                desk.retain(|screen| open.contains(&screen.place));
                if desk.is_empty() {
                    *kept = None;
                }
            }
        }
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn known(&self) -> &[Arrangement] {
        &self.known
    }

    pub fn shown(&self) -> &[Spot] {
        &self.shown
    }

    pub fn unsound(&self) -> Option<Unsound> {
        self.unsound
    }

    fn recalled(&self, screens: &[Screen]) -> Option<(usize, Vec<Option<usize>>)> {
        if screens.len() > SCREENS {
            return None;
        }
        self.known
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, arrangement)| arrangement.members.len() == screens.len())
            .find_map(|(index, arrangement)| Some((index, within(arrangement, screens)?)))
    }

    fn part(&self, screens: &[Screen]) -> Option<(&Arrangement, Vec<Option<usize>>)> {
        self.known
            .iter()
            .enumerate()
            .filter(|(_, arrangement)| arrangement.members.len() < screens.len())
            .filter_map(|(index, arrangement)| {
                Some((index, arrangement, within(arrangement, screens)?))
            })
            .max_by_key(|(index, arrangement, _)| (arrangement.members.len(), *index))
            .map(|(_, arrangement, found)| (arrangement, found))
    }

    fn staying<'a>(&self, screens: &'a [Screen], added: bool) -> Vec<(&'a Screen, Point, Size)> {
        screens
            .iter()
            .filter(|screen| added || !self.added.contains(&screen.place))
            .filter_map(|screen| {
                let spot = self.shown.iter().find(|spot| spot.place == screen.place)?;
                Some((screen, spot.at, spot.size))
            })
            .collect()
    }

    fn said_of(&self, screens: &[Screen]) -> bool {
        screens.len() == self.said.len()
            && screens.iter().all(|screen| {
                self.said
                    .iter()
                    .any(|was| was.place == screen.place && was.monitor.key == screen.monitor.key)
            })
    }

    fn as_said<'a>(&self, screens: &'a [Screen]) -> Vec<(&'a Screen, Point, Size)> {
        screens
            .iter()
            .filter_map(|screen| {
                let spot = self.stood.iter().find(|spot| spot.place == screen.place)?;
                Some((screen, spot.at, spot.size))
            })
            .collect()
    }

    fn owed(&self) -> bool {
        self.shown != self.stood || !self.said_of(&self.desk)
    }

    fn by_the_file(screens: &[Screen], mut spots: Vec<Spot>) -> Vec<Spot> {
        let mut joining: Vec<&Screen> = screens
            .iter()
            .filter(|screen| screen.wished.is_none())
            .collect();
        joining.sort_by_key(|screen| (&screen.monitor.port, screen.place));
        for screen in joining {
            beside(&mut spots, screen);
        }
        spots
    }

    fn place(&self, screens: &[Screen], recall: Recall) -> (Basis, Vec<Spot>) {
        let later = recall == Recall::Later;
        if !later && self.said_of(screens) {
            return (Basis::Desktop, as_they_stood(&self.as_said(screens), true));
        }
        if !later
            && let Some((index, found)) = self.recalled(screens)
            && let Some(arrangement) = self.known.get(index)
        {
            let stood = by_memory(arrangement, &found, screens);
            return (Basis::Memory, as_they_stood(&stood, true));
        }
        let staying = self.staying(screens, later);
        let part = if later { None } else { self.part(screens) };
        let (basis, mut spots) = match part {
            Some((arrangement, found)) if arrangement.members.len() > staying.len() => {
                let stood = by_memory(arrangement, &found, screens);
                (Basis::Part, as_they_stood(&stood, true))
            }
            _ if staying.is_empty() => (Basis::Order, Vec::new()),
            _ => {
                let stood = self
                    .shown
                    .iter()
                    .filter(|spot| later || !self.added.contains(&spot.place))
                    .count();
                (
                    Basis::Desktop,
                    as_they_stood(&staying, staying.len() == stood),
                )
            }
        };
        let mut joining: Vec<&Screen> = screens
            .iter()
            .filter(|screen| spots.iter().all(|spot| spot.place != screen.place))
            .collect();
        joining.sort_by_key(|screen| {
            let first = basis == Basis::Order && built_in(&screen.monitor.port);
            (!first, &screen.monitor.port, screen.place)
        });
        for screen in joining {
            beside(&mut spots, screen);
        }
        (basis, spots)
    }

    fn arranged(&mut self, screens: &[Screen], recall: Recall) -> Arranged {
        let mut places: BTreeSet<PlaceId> = BTreeSet::new();
        let screens: Vec<Screen> = screens
            .iter()
            .filter(|screen| fits(screen.size) && places.insert(screen.place))
            .cloned()
            .collect();
        let recall = if self.shown.is_empty() || screens.is_empty() {
            Recall::Now
        } else {
            recall
        };
        let asked = match recall {
            Recall::Now => {
                let (asked, unsound) = match wished(&screens) {
                    Some(Ok(spots)) => (Some(spots), None),
                    Some(Err(unsound)) => (None, Some(unsound)),
                    None => (None, None),
                };
                self.unsound = unsound;
                asked
            }
            Recall::Later => None,
        };
        let given_back = match (&asked, recall) {
            (None, Recall::Now) => self.given_back(&screens),
            _ => None,
        };
        if recall == Recall::Now {
            let within = self.owed_back.as_ref().is_some_and(|(desk, _)| {
                screens
                    .iter()
                    .all(|screen| desk.iter().any(|was| was.place == screen.place))
            });
            if asked.is_some() || given_back.is_some() || !within {
                self.owed_back = None;
            }
        }
        let (basis, mut spots) = match (asked, given_back) {
            (Some(spots), _) => (Basis::File, Layouts::by_the_file(&screens, spots)),
            (None, _) if screens.is_empty() => (Basis::Nothing, Vec::new()),
            (None, Some(spots)) => (Basis::Desktop, spots),
            (None, None) => self.place(&screens, recall),
        };
        spots.sort_by_key(|spot| spot.place);
        let added: BTreeSet<PlaceId> = match recall {
            Recall::Now => BTreeSet::new(),
            Recall::Later => places
                .into_iter()
                .filter(|place| {
                    self.added.contains(place) || self.shown.iter().all(|spot| spot.place != *place)
                })
                .collect(),
        };
        let moved = self.shown != spots;
        if basis == Basis::File {
            self.said.clear();
            self.stood.clear();
        } else if recall == Recall::Now {
            self.said.clone_from(&screens);
            self.stood.clone_from(&spots);
        }
        self.shown = spots;
        self.desk = screens;
        self.added = added;
        Arranged { basis, moved }
    }

    pub fn arrange(&mut self, screens: &[Screen]) -> Arranged {
        self.arranged(screens, Recall::Now)
    }

    pub fn arrange_around(&mut self, screens: &[Screen]) -> Arranged {
        self.arranged(screens, Recall::Later)
    }

    pub fn remember(&mut self) -> bool {
        let mut members: Vec<Member> = self
            .desk
            .iter()
            .filter_map(|screen| {
                let spot = self.shown.iter().find(|spot| spot.place == screen.place)?;
                Some(Member {
                    monitor: screen.monitor.clone(),
                    at: spot.at,
                    size: spot.size,
                })
            })
            .collect();
        members.sort_by_key(|member| member.at);
        let arrangement = Arrangement { members };
        if self.owed() {
            return false;
        }
        if !usable(&arrangement) || arrangement.members.len() != self.desk.len() {
            return false;
        }
        let recalled = self.recalled(&self.desk).map(|(index, _)| index);
        let newest = self.known.len().checked_sub(1);
        if recalled.is_some() && recalled == newest && self.known.last() == Some(&arrangement) {
            return false;
        }
        if let Some(index) = recalled
            && index < self.known.len()
        {
            self.known.remove(index);
        }
        self.known.push(arrangement);
        let extra = self.known.len().saturating_sub(SETS);
        self.known.drain(..extra);
        true
    }
}

#[cfg(test)]
mod tests;

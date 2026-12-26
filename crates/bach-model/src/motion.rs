use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use crate::layout::{Point, Size, Spot};
use crate::panels::Layer;
use crate::places::PlaceId;
use crate::windows::{Drawn, Halo, Owner, Part, Rect, WINDOWS, WindowId, Windows, hides};
use crate::workspaces::{WorkspaceId, Workspaces};

mod overview;
mod slide;

pub use overview::{Backdrop, Overview, Thrown, Zoomed};
use overview::{Zoom, ZoomedOn};
use slide::{Asks, Showing, Strip, whole};
pub use slide::{Passing, Slid, View};

pub const MOTION_MOST_MS: u32 = 2000;
pub const BOUNCE_MOST: u32 = 50;
pub const WHOLE: i32 = 1000;
pub const OVERSHOOT_MOST: i32 = 2000;
pub const STYLE_MOST: u32 = 100;

const NEAR: f64 = 0.25;
const NEAR_SHARE: f64 = 0.002;
const STRETCH_MOST: f64 = 2.0;
const LONGEST: f64 = 10.0;
const HALVINGS: u32 = 40;
const FRESH_SHARE: f64 = 0.5;
const OLD_WAITS: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Moment(pub u64);

impl Moment {
    fn since(self, earlier: Moment) -> f64 {
        self.0.saturating_sub(earlier.0) as f64 / 1e6
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Animation {
    Move,
    Open,
    Close,
    Fade,
    BorderColor,
    Workspace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Fade,
    Pop(u32),
}

impl Style {
    pub fn sound(&self) -> bool {
        match *self {
            Style::Fade => true,
            Style::Pop(from) => from <= STYLE_MOST,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Spring { ms: u32, bounce: u32 },
    Curve { ms: u32, ease: [i32; 4] },
}

impl Pace {
    pub fn sound(&self) -> bool {
        let lasts = |ms: u32| (1..=MOTION_MOST_MS).contains(&ms);
        match *self {
            Pace::Spring { ms, bounce } => lasts(ms) && bounce <= BOUNCE_MOST,
            Pace::Curve {
                ms,
                ease: [x1, y1, x2, y2],
            } => {
                let across = [x1, x2].iter().all(|x| (0..=WHOLE).contains(x));
                let up = [y1, y2]
                    .iter()
                    .all(|y| (WHOLE - OVERSHOOT_MOST..=OVERSHOOT_MOST).contains(y));
                lasts(ms) && across && up
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Held,
    LetGo { speed: i32, pace: Pace },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    fn of(rect: Rect) -> Frame {
        Frame {
            x: f64::from(rect.at.x),
            y: f64::from(rect.at.y),
            width: f64::from(rect.size.width),
            height: f64::from(rect.size.height),
        }
    }

    fn grown(self, percent: u32) -> Frame {
        let share = f64::from(percent.min(STYLE_MOST)) / f64::from(STYLE_MOST);
        let (width, height) = (self.width * share, self.height * share);
        Frame {
            x: self.x + (self.width - width) / 2.0,
            y: self.y + (self.height - height) / 2.0,
            width,
            height,
        }
    }

    fn is_near(self, sizes: [Size; 2]) -> bool {
        let most = |side: fn(Size) -> u32| {
            f64::from(sizes.map(side).into_iter().max().unwrap_or(0)) * STRETCH_MOST
        };
        self.width <= most(|size| size.width) && self.height <= most(|size| size.height)
    }

    fn sides(self) -> [f64; 4] {
        [self.x, self.y, self.width, self.height]
    }

    fn meets(self, rect: Rect) -> bool {
        let meets = |at: f64, long: f64, start: i32, room: u32| {
            let start = f64::from(start);
            at < start + f64::from(room) && start < at + long
        };
        meets(self.x, self.width, rect.at.x, rect.size.width)
            && meets(self.y, self.height, rect.at.y, rect.size.height)
    }

    fn with([x, y, width, height]: [f64; 4]) -> Frame {
        Frame {
            x,
            y,
            width: width.max(1.0),
            height: height.max(1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Course<const N: usize> {
    from: [f64; N],
    speed: [f64; N],
    to: [f64; N],
    near: f64,
    pace: Pace,
    began: Moment,
}

impl Course<4> {
    fn carried(self, by: [f64; 2]) -> Course<4> {
        let along = |mut sides: [f64; 4]| {
            for (side, by) in sides.iter_mut().zip(by) {
                *side += by;
            }
            sides
        };
        Course {
            from: along(self.from),
            to: along(self.to),
            ..self
        }
    }
}

impl<const N: usize> Course<N> {
    fn at(&self, now: Moment) -> Option<([f64; N], [f64; N])> {
        let passed = now.since(self.began);
        match self.pace {
            Pace::Spring { ms, bounce } => self.sprung(passed, seconds(ms), bounce),
            Pace::Curve { ms, ease } => {
                let part = passed / seconds(ms);
                if part >= 1.0 {
                    return None;
                }
                let done = eased(ease, part);
                let mut at = self.from;
                for (at, to) in at.iter_mut().zip(self.to) {
                    *at += (to - *at) * done;
                }
                Some((at, [0.0; N]))
            }
        }
    }

    fn sprung(&self, passed: f64, lasts: f64, bounce: u32) -> Option<([f64; N], [f64; N])> {
        let turns = TAU / lasts;
        let damping = damped(bounce);
        let mut at = self.from;
        let mut speeds = self.speed;
        let mut rests = true;
        for ((at, speed), to) in at.iter_mut().zip(&mut speeds).zip(self.to) {
            let (off, moves) = spring(*at - to, *speed, turns, damping, passed);
            rests &= off.abs() < self.near && moves.abs() < self.near * turns;
            *at = to + off;
            *speed = moves;
        }
        (!rests && passed < lasts * LONGEST).then_some((at, speeds))
    }
}

fn drawn((sides, mut speed): ([f64; 4], [f64; 4])) -> ([f64; 4], [f64; 4]) {
    let from = Frame::with(sides).sides();
    for ((speed, side), seen) in speed.iter_mut().zip(sides).zip(from) {
        if side < seen {
            *speed = 0.0;
        }
    }
    (from, speed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bounds {
    Shares,
    Colors,
}

impl Bounds {
    fn within<const N: usize>(self, mut at: [f64; N]) -> [f64; N] {
        for share in &mut at {
            *share = share.clamp(0.0, 1.0);
        }
        if self == Bounds::Colors {
            for color in at.chunks_exact_mut(4) {
                if let [channels @ .., alpha] = color {
                    for channel in channels {
                        *channel = channel.min(*alpha);
                    }
                }
            }
        }
        at
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Tint<const N: usize> {
    stands: [f64; N],
    course: Option<Course<N>>,
    bounds: Bounds,
}

impl<const N: usize> Tint<N> {
    fn still(stands: [f64; N], bounds: Bounds) -> Tint<N> {
        Tint {
            stands,
            course: None,
            bounds,
        }
    }

    fn on_the_way(&self, now: Moment) -> Option<([f64; N], [f64; N])> {
        let (raw, mut speed) = self.course?.at(now)?;
        let at = self.bounds.within(raw);
        for ((speed, raw), at) in speed.iter_mut().zip(raw).zip(at) {
            if (raw - at) * *speed > 0.0 {
                *speed = 0.0;
            }
        }
        Some((at, speed))
    }

    fn seen(&self, now: Moment) -> [f64; N] {
        self.on_the_way(now).map_or(self.stands, |(at, _)| at)
    }

    fn toward(self, stands: [f64; N], pace: Option<Pace>, now: Moment) -> Tint<N> {
        let Some(pace) = pace else {
            return Tint::still(stands, self.bounds);
        };
        let seen = self.on_the_way(now);
        if stands == self.stands {
            let course = self.course.filter(|_| seen.is_some());
            return Tint { course, ..self };
        }
        let (from, speed) = seen.unwrap_or((self.stands, [0.0; N]));
        let same = self.course.is_some_and(|course| course.pace == pace);
        Tint {
            stands,
            course: Some(Course {
                from,
                speed: if same { speed } else { [0.0; N] },
                to: stands,
                near: NEAR_SHARE,
                pace,
                began: now,
            }),
            bounds: self.bounds,
        }
    }
}

type Sample = ([f64; 4], [f64; 4]);

fn leaves(stood: Rect, seen: Option<Sample>, stands: Rect, unasked: bool) -> Sample {
    let still = (Frame::of(stood).sides(), [0.0; 4]);
    let (mut from, mut speed) = seen.map_or(still, drawn);
    if unasked {
        let to = Frame::of(stands).sides();
        for ((from, speed), to) in from.iter_mut().zip(&mut speed).zip(to).skip(2) {
            *from = to;
            *speed = 0.0;
        }
    }
    (from, speed)
}

fn pushed([x, ..]: [f64; 4], stands: Rect, thrown: i32, pace: Pace) -> [f64; 4] {
    [
        no_faster(f64::from(stands.at.x) - x, -f64::from(thrown), pace),
        0.0,
        0.0,
        0.0,
    ]
}

fn no_faster(way: f64, speed: f64, pace: Pace) -> f64 {
    let Pace::Spring { ms, .. } = pace else {
        return 0.0;
    };
    let most = way * TAU / seconds(ms);
    speed.max(most.min(0.0)).min(most.max(0.0))
}

fn growing((from, speed): ([f64; 1], [f64; 1]), size: Size, pace: Pace, now: Moment) -> Course<1> {
    let side = size.width.max(size.height).max(1);
    Course {
        from,
        speed,
        to: [1.0],
        near: NEAR / f64::from(side),
        pace,
        began: now,
    }
}

fn overlap(one: Rect, other: Rect) -> bool {
    let along = |at: i32, long: u32, from: i32, reach: u32| {
        i64::from(at) < i64::from(from) + i64::from(reach)
            && i64::from(from) < i64::from(at) + i64::from(long)
    };
    along(one.at.x, one.size.width, other.at.x, other.size.width)
        && along(one.at.y, one.size.height, other.at.y, other.size.height)
}

fn seconds(ms: u32) -> f64 {
    f64::from(ms.max(1)) / 1000.0
}

fn spring(off: f64, speed: f64, turns: f64, damping: f64, passed: f64) -> (f64, f64) {
    let slows = damping * turns;
    let fades = (-slows * passed).exp();
    let swings = turns * (1.0 - damping * damping).max(0.0).sqrt();
    let push = speed + slows * off;
    if swings < 1e-9 {
        let at = (off + push * passed) * fades;
        return (at, push * fades - slows * at);
    }
    let (sin, cos) = (swings * passed).sin_cos();
    let side = push / swings;
    let at = (off * cos + side * sin) * fades;
    let turning = (side * cos - off * sin) * swings * fades;
    (at, turning - slows * at)
}

fn damped(bounce: u32) -> f64 {
    1.0 - f64::from(bounce.min(BOUNCE_MOST)) / 100.0
}

fn reaches(pace: Pace) -> Option<f64> {
    match pace {
        Pace::Spring { ms, bounce } => {
            let damping = damped(bounce);
            let swings = (1.0 - damping * damping).max(0.0).sqrt();
            let turned = swings.atan2(-damping);
            (swings > 0.0).then(|| turned * seconds(ms) / (TAU * swings))
        }
        Pace::Curve { ms, ease } => {
            let [x1, y1, x2, y2] = ease;
            let (square, slope) = (WHOLE + 3 * (y1 - y2), WHOLE - 3 * y1);
            let under = slope * slope - 4 * WHOLE * square;
            let root = f64::from(under.max(0)).sqrt();
            let first = 2.0 * f64::from(WHOLE) / (root - f64::from(slope));
            let at = (under >= 0 && first > 0.0 && first < 1.0).then_some(first)?;
            let share = |value: i32| f64::from(value) / f64::from(WHOLE);
            Some(bend(share(x1), share(x2), at) * seconds(ms))
        }
    }
}

fn bend(first: f64, second: f64, at: f64) -> f64 {
    let left = 1.0 - at;
    3.0 * left * left * at * first + 3.0 * left * at * at * second + at * at * at
}

fn eased([x1, y1, x2, y2]: [i32; 4], part: f64) -> f64 {
    let share = |value: i32| f64::from(value) / f64::from(WHOLE);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..HALVINGS {
        let middle = f64::midpoint(low, high);
        if bend(share(x1), share(x2), middle) < part {
            low = middle;
        } else {
            high = middle;
        }
    }
    bend(share(y1), share(y2), f64::midpoint(low, high))
}

const ASKS_MOST: usize = 16;
const CLOSING_MOST: usize = 16;

fn decided(mut asks: Vec<Ask>, glides: bool) -> Vec<Ask> {
    for ask in asks.iter_mut().filter(|ask| ask.shown) {
        ask.glides.get_or_insert(glides);
    }
    asks
}

fn later(one: u32, other: u32) -> bool {
    one != other && one.wrapping_sub(other) <= u32::MAX / 2
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    asked: Moment,
    serial: Option<u32>,
    shown: bool,
    glides: Option<bool>,
}

impl Ask {
    fn at(asked: Moment) -> Ask {
        Ask {
            asked,
            serial: None,
            shown: false,
            glides: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Answer {
    size: Size,
    glides: Option<bool>,
    in_time: bool,
    late: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Before {
    wanted: Wanted,
    kept: Option<bool>,
    presented: bool,
    since: Option<(Moment, f64)>,
    next: Option<Wanted>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Wanted {
    number: u64,
    size: Size,
    shows: Size,
    mixed: bool,
    asked: Moment,
}

impl Wanted {
    fn of(self, id: WindowId) -> Outgrown {
        Outgrown {
            id,
            number: self.number,
            size: self.size,
            shows: self.shows,
            mixed: self.mixed,
        }
    }

    fn waits(&self, now: Moment) -> bool {
        now.since(self.asked) < OLD_WAITS
    }
}

impl Before {
    fn of(wanted: Wanted) -> Before {
        Before {
            wanted,
            kept: None,
            presented: false,
            since: None,
            next: None,
        }
    }

    fn begins(self, pace: Pace, now: Moment) -> Before {
        let (Pace::Spring { ms, .. } | Pace::Curve { ms, .. }) = pace;
        Before {
            since: self.since.or(Some((now, seconds(ms) * FRESH_SHARE))),
            next: None,
            ..self
        }
    }

    fn is_in_time(&self, answer: Option<Answer>, sized: bool, now: Moment) -> bool {
        let answered = answer.map(|answer| answer.in_time);
        if sized {
            return answered == Some(true);
        }
        self.since.is_some() || answered.unwrap_or(self.wanted.waits(now))
    }

    fn stands_alone(&self) -> bool {
        self.kept == Some(true) && self.since.is_none() && !self.presented
    }

    fn adds_to(&self, size: Size) -> bool {
        self.kept == Some(true) && (self.wanted.mixed || self.wanted.size != size)
    }

    fn fresh(&self, now: Moment) -> f64 {
        self.since
            .map_or(0.0, |(began, lasts)| (now.since(began) / lasts).min(1.0))
    }

    fn asked_again(self, wanted: Wanted, moves: bool, seen: bool) -> Before {
        let now = wanted.asked;
        let still_waits = self.since.is_none() && (moves || self.wanted.waits(now));
        match self.kept {
            Some(true) if still_waits && seen => Before {
                presented: false,
                wanted: Wanted {
                    asked: now,
                    ..self.wanted
                },
                ..self
            },
            Some(true) if moves && seen => {
                let (one, other) = (self.wanted.size, wanted.shows);
                let size = Size {
                    width: one.width.max(other.width),
                    height: one.height.max(other.height),
                };
                Before {
                    next: Some(Wanted {
                        size,
                        mixed: true,
                        ..wanted
                    }),
                    ..self
                }
            }
            None if still_waits && !self.presented && self.wanted.shows == wanted.shows => self,
            _ => Before::of(wanted),
        }
    }

    fn wants(&self, now: Moment) -> Option<Wanted> {
        let wanted = match self.kept {
            None => Some(self.wanted),
            Some(_) => self.next.filter(|next| next.mixed),
        };
        wanted.filter(|wanted| wanted.waits(now))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Track {
    stands: Rect,
    drawn: Rect,
    asked: (Option<Point>, Option<Size>),
    asks: Vec<Ask>,
    answer: Option<Answer>,
    before: Option<Before>,
    course: Option<Course<4>>,
    sizes: [Size; 2],
    pops: bool,
    grows: Option<Course<1>>,
    come: Tint<1>,
    look: Tint<3>,
    halo: Option<Halo>,
    edge: Option<Tint<8>>,
    unseen: bool,
    home: Option<WorkspaceId>,
    mapping: u64,
    leaves: bool,
    slides: Option<PlaceId>,
    zooms_on: Option<ZoomedOn>,
    only_on: Option<PlaceId>,
    by_hand: bool,
}

impl Track {
    fn arrives(&mut self) {
        self.course = None;
        self.come.course = None;
        self.look.course = None;
        if let Some(edge) = &mut self.edge {
            edge.course = None;
        }
    }

    fn tinted(&self, now: Moment) -> bool {
        self.come.on_the_way(now).is_some()
            || self.look.on_the_way(now).is_some()
            || self.edge.is_some_and(|edge| edge.on_the_way(now).is_some())
    }

    fn tints(&self, now: Moment) -> Tinted {
        let [come] = self.come.seen(now);
        let [light, opacity, glow] = self.look.seen(now);
        let border = self.edge.map(|edge| {
            let [a, b, c, d, e, f, g, h] = edge.seen(now);
            [[a, b, c, d], [e, f, g, h]]
        });
        Tinted {
            come,
            light,
            opacity,
            glow,
            halo: self.halo,
            border,
        }
    }

    fn moves(&self, now: Moment) -> bool {
        self.course.is_some_and(|course| course.at(now).is_some())
    }

    fn waits_in_vain(&self) -> bool {
        let shown = self.asks.last().is_some_and(|ask| ask.shown);
        shown && self.answer.is_none()
    }

    fn rests(self, now: Moment) -> Track {
        let waits = |before: &Before| {
            !self.asks.is_empty() && before.since.is_none() && before.wanted.waits(now)
        };
        let moves = self.moves(now);
        let before = self.before.map(|before| match before.next {
            Some(live) if !moves && !live.mixed => Before {
                presented: true,
                ..Before::of(live)
            },
            _ => before,
        });
        let before = before.filter(|before| moves || waits(before));
        Track { before, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tinted {
    pub come: f64,
    pub light: f64,
    pub opacity: f64,
    pub glow: f64,
    pub halo: Option<Halo>,
    pub border: Option<[[f64; 4]; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub from: Frame,
    pub to: Frame,
    pub moves: bool,
    pub grows: Option<f64>,
    pub before: Option<Old>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Old {
    pub size: Size,
    pub fresh: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outgrown {
    pub id: WindowId,
    pub number: u64,
    pub size: Size,
    pub shows: Size,
    pub mixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closing {
    pub id: WindowId,
    pub before: usize,
    pub frame: Frame,
    pub tints: Tinted,
    pub unseen: bool,
    pub only_on: Option<PlaceId>,
}

#[derive(Clone, Debug, PartialEq)]
struct Left {
    id: WindowId,
    stood: Rect,
    frame: Frame,
    course: Option<Course<4>>,
    come: Tint<1>,
    tints: Tinted,
    over: BTreeSet<WindowId>,
    clear: Option<f64>,
    since: u64,
    unseen: bool,
    only_on: Option<PlaceId>,
}

impl Left {
    fn seen(&self, now: Moment) -> Option<(Frame, Tinted)> {
        let course = self.come.course?;
        if self
            .clear
            .is_some_and(|clear| now.since(course.began) >= clear)
        {
            return None;
        }
        self.come.on_the_way(now)?;
        let [come] = self.come.seen(now);
        let course = self.course.as_ref();
        let frame = course.map_or(self.frame, |course| {
            let sides = course.at(now).map_or(course.to, |(sides, _)| sides);
            Frame::with(sides)
        });
        Some((frame, Tinted { come, ..self.tints }))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Motions {
    tracks: BTreeMap<WindowId, Track>,
    left: Vec<Left>,
    order: Vec<WindowId>,
    closes: u64,
    resizes: u64,
    known: BTreeSet<WindowId>,
    showing: BTreeMap<PlaceId, Showing>,
    strips: BTreeMap<PlaceId, Strip>,
    zooms: BTreeMap<PlaceId, Zoom>,
    follows: bool,
    glides: bool,
    lit: Vec<Spot>,
    now: Moment,
}

impl Motions {
    pub fn stop(&mut self) {
        self.tracks.clear();
        self.left.clear();
        self.order.clear();
        self.known.clear();
        self.showing.clear();
        self.strips.clear();
        self.zooms.clear();
        self.follows = false;
        self.glides = false;
    }

    pub fn arrive(&mut self) {
        self.left.clear();
        self.strips.clear();
        self.zooms.values_mut().for_each(Zoom::arrives);
        self.tracks.values_mut().for_each(Track::arrives);
    }

    pub fn asked(&mut self, id: WindowId, now: Moment) {
        if let Some(track) = self.tracks.get_mut(&id) {
            track.asks.retain(|ask| ask.serial.is_some());
            if track.asks.len() >= ASKS_MOST {
                track.asks.remove(0);
            }
            track.asks.push(Ask::at(now));
            if self.glides {
                self.resizes = self.resizes.wrapping_add(1);
                let wanted = Wanted {
                    number: self.resizes,
                    size: track.stands.size,
                    shows: track.stands.size,
                    mixed: false,
                    asked: now,
                };
                let moves = track.moves(self.now);
                let size = track.drawn.size;
                track.before = Some(match track.before {
                    Some(before) => {
                        let carried = moves || track.drawn != track.stands;
                        let seen = before.stands_alone() || (carried && before.adds_to(size));
                        before.asked_again(wanted, moves, seen)
                    }
                    None => Before::of(wanted),
                });
            }
        }
    }

    pub fn outgrown(&self) -> impl Iterator<Item = Outgrown> {
        let wanted = |track: &Track| track.before?.wants(self.now);
        let tracks = self.tracks.iter();
        let all = tracks.filter_map(move |(id, track)| Some((*id, wanted(track)?)));
        all.map(|(id, wanted)| wanted.of(id))
    }

    pub fn may_be_stale(&self) -> impl Iterator<Item = Outgrown> {
        let kept = |track: &Track| {
            let late = track.answer.is_some_and(|answer| answer.late);
            let before = track.before.filter(|_| late || track.waits_in_vain())?;
            let live = track.drawn == track.stands && !before.adds_to(track.drawn.size);
            let lasts = before.kept == Some(true) && before.since.is_none();
            (live && lasts && before.presented && before.wanted.waits(self.now))
                .then_some(before.wanted)
        };
        let tracks = self.tracks.iter();
        let all = tracks.filter_map(move |(id, track)| Some((*id, kept(track)?)));
        all.map(|(id, wanted)| wanted.of(id))
    }

    pub fn lost(&mut self, outgrown: Outgrown) {
        let track = self.tracks.get_mut(&outgrown.id);
        if let Some(before) = track.and_then(|track| track.before.as_mut())
            && before.wanted.number == outgrown.number
        {
            before.kept = None;
        }
    }

    pub fn kept(&mut self, outgrown: Outgrown, kept: bool) {
        let track = self.tracks.get_mut(&outgrown.id);
        let Some(before) = track.and_then(|track| track.before.as_mut()) else {
            return;
        };
        if before.wanted.number == outgrown.number {
            before.kept = Some(kept);
        } else if let Some(next) = before
            .next
            .take_if(|next| next.number == outgrown.number)
            .filter(|_| kept)
        {
            *before = Before {
                kept: Some(true),
                ..Before::of(next)
            };
        }
    }

    pub fn keeps_only(&mut self, held: impl Fn(WindowId) -> bool) {
        for (id, track) in &mut self.tracks {
            if let Some(before) = track.before.as_mut()
                && before.kept == Some(true)
                && !held(*id)
            {
                before.kept = Some(false);
            }
        }
    }

    pub fn before(&self, id: WindowId) -> Option<u64> {
        let before = self.tracks.get(&id)?.before?;
        (before.kept == Some(true)).then_some(before.wanted.number)
    }

    pub fn told(&mut self, id: WindowId, serial: u32) {
        let asks = self.tracks.get_mut(&id).map(|track| &mut track.asks);
        for ask in asks.into_iter().flatten() {
            ask.serial.get_or_insert(serial);
        }
    }

    pub fn shown(&mut self) {
        let asks = self.tracks.values_mut().flat_map(|track| &mut track.asks);
        asks.for_each(|ask| ask.shown = true);
        let late = |track: &&mut Track| track.waits_in_vain();
        for track in self.tracks.values_mut().filter(late) {
            let Some(before) = &mut track.before else {
                continue;
            };
            let mixed = Some(before.wanted).filter(|wanted| wanted.mixed && before.since.is_none());
            let Some(mixed) = before.next.or(mixed) else {
                continue;
            };
            self.resizes = self.resizes.wrapping_add(1);
            let live = Wanted {
                number: self.resizes,
                size: track.stands.size,
                shows: track.stands.size,
                mixed: false,
                ..mixed
            };
            *before = match before.since {
                Some(_) => Before {
                    next: Some(live),
                    ..*before
                },
                None => Before::of(live),
            };
        }
        let tracks = self.tracks.values_mut();
        for before in tracks.filter_map(|track| track.before.as_mut()) {
            before.presented = true;
        }
    }

    pub fn answered(&mut self, id: WindowId, size: Option<Size>, serial: u32, now: Moment) {
        let Some(track) = self.tracks.get_mut(&id) else {
            return;
        };
        let answers = |ask: &Ask| ask.serial.is_some_and(|told| !later(told, serial));
        if let Some(ask) = track.asks.iter().rfind(|ask| answers(ask)) {
            track.answer = size.map(|size| Answer {
                size,
                glides: ask.glides,
                in_time: now.since(ask.asked) < OLD_WAITS,
                late: ask.shown,
            });
        }
        track.asks.retain(|ask| !answers(ask));
    }

    pub fn moving(&self) -> bool {
        let mut tracks = self.tracks.values();
        let still = self.left.is_empty() && self.strips.is_empty();
        let waits = |track: &Track| track.before.is_some_and(|before| before.stands_alone());
        !still
            || self.zooms.values().any(|zoom| zoom.moves(self.now))
            || tracks.any(|track| track.moves(self.now) || track.tinted(self.now) || waits(track))
    }

    pub fn tinted(&self, id: WindowId) -> Option<Tinted> {
        let track = self.tracks.get(&id)?;
        if !track.tinted(self.now) {
            return None;
        }
        Some(track.tints(self.now))
    }

    pub fn follow(
        &mut self,
        windows: &Windows,
        workspaces: &Workspaces,
        waits: impl Fn(WindowId) -> bool,
        jumps: bool,
        now: Moment,
    ) {
        self.now = now;
        let changed = self.lit != windows.lit();
        let glides = !jumps;
        let jumps = changed || jumps;
        if changed {
            self.lit = windows.lit().to_vec();
        }
        let laid = windows.laid();
        let runs = |track: &Track| track.by_hand && track.moves(now);
        let runs =
            !self.strips.is_empty() || !self.zooms.is_empty() || self.tracks.values().any(runs);
        let Some(laid) = laid.filter(|laid| laid.moves() || runs) else {
            self.stop();
            return;
        };
        if !self.follows {
            let there = windows.stack().iter().filter(|one| one.size.is_some());
            self.known = there.map(|one| one.id).collect();
            self.follows = true;
        }
        let pace = |animation| laid.paces.get(&animation).copied();
        self.glides = pace(Animation::Move).is_some() && glides;
        let pops_in = matches!(laid.opens, Style::Pop(..STYLE_MOST));
        let active = windows.looked_at();
        let asks = (!jumps).then(|| Asks {
            pace: pace(Animation::Workspace),
            style: laid.passes,
            views: &laid.views,
        });
        let mappings = windows.mappings();
        let mut turned = Vec::new();
        let (switched, all) = self.pass(windows, workspaces, &mappings, (asks, jumps));
        let leaving = self.leaving().into_iter();
        let leaving: BTreeSet<WindowId> =
            leaving.flat_map(|left| left.gone.keys().copied()).collect();
        let mut earlier = std::mem::take(&mut self.tracks);
        for drawn in &all {
            let Part::Window(id) = drawn.part else {
                continue;
            };
            if self.tracks.len() >= WINDOWS {
                break;
            }
            let stands = Rect {
                at: drawn.at,
                size: drawn.size,
            };
            let holds = active == Some(id);
            let only_on = laid.only_on.get(&id).copied();
            let earlier = earlier.remove(&id);
            let last = earlier.as_ref().filter(|_| leaving.contains(&id));
            let at = last.map_or_else(|| laid.at.get(&id).copied(), |track| track.asked.0);
            let asked = (at, laid.size.get(&id).copied());
            let seen = earlier
                .as_ref()
                .and_then(|track| track.course.as_ref()?.at(now));
            let outgrows = |track: &Track| {
                seen.is_some_and(|(sides, _)| !Frame::with(sides).is_near(track.sizes))
            };
            let jumps = jumps || earlier.as_ref().is_some_and(outgrows);
            let earlier = earlier.map(|track| Track {
                come: track
                    .come
                    .toward([1.0], pace(Animation::Open).filter(|_| !jumps), now),
                ..track
            });
            let lasts = |track: &Track| {
                let kind = if track.pops {
                    pace(Animation::Open).filter(|_| pops_in)
                } else {
                    pace(Animation::Move)
                };
                !jumps && (kind.is_some() || track.by_hand)
            };
            let track = match earlier {
                None => {
                    if self.known.contains(&id) {
                        turned.extend(self.part_on(stands, only_on));
                    }
                    let opens = pace(Animation::Open)
                        .filter(|_| !jumps && !self.known.contains(&id))
                        .filter(|_| self.may_glide(stands, only_on));
                    let track = self.opened((stands, asked), opens, laid.opens);
                    Track {
                        look: Tint::still(windows.look(id, holds), Bounds::Shares),
                        ..track
                    }
                }
                Some(track) if waits(id) && !changed => Track {
                    course: track.course.filter(|_| lasts(&track)),
                    asks: decided(
                        track.asks,
                        !jumps && self.may_glide(track.stands, track.only_on),
                    ),
                    ..track
                },
                Some(track) => {
                    let moves = pace(Animation::Move).filter(|_| !jumps);
                    let lasts = lasts(&track);
                    let track = Track { only_on, ..track };
                    let seen = seen.filter(|_| lasts);
                    let row = only_on.and_then(|on| laid.rows.get(&on).copied());
                    let row = row.filter(|_| !jumps && at != track.asked.0);
                    let row = row.filter(|_| stands.size == track.stands.size);
                    match row {
                        Some(Row::Held) => self.goes_along(track, stands, asked, seen),
                        _ => self.next(track, stands, asked, (moves, row), seen),
                    }
                    .rests(now)
                }
            };
            let look = track
                .look
                .toward(windows.look(id, holds), pace(Animation::Fade), self.now);
            let edge = windows.edge(id, holds).map(|edge| match track.edge {
                Some(track) => track.toward(edge, pace(Animation::BorderColor), self.now),
                None => Tint::still(edge, Bounds::Colors),
            });
            let halo = windows
                .looks(id)
                .glow
                .drawn()
                .filter(Halo::shines)
                .or(track.halo);
            let home = workspaces.on(id);
            let slides = self.slides(id, home, only_on);
            let zooms_on = self.zooms_on(workspaces.stays(id), only_on, drawn.on);
            self.tracks.insert(
                id,
                Track {
                    drawn: stands,
                    slides,
                    zooms_on,
                    look,
                    halo,
                    edge,
                    home,
                    unseen: laid.unseen.contains(&id),
                    mapping: mappings.get(&id).copied().unwrap_or(0),
                    leaves: leaving.contains(&id),
                    only_on,
                    ..track
                },
            );
        }
        let closes = pace(Animation::Close).filter(|_| !jumps);
        self.leave(windows, earlier, (turned, switched), (closes, laid.closes));
        self.order = self.ordered(windows, &all);
        let tracks = &self.tracks;
        self.known = windows
            .stack()
            .iter()
            .map(|window| window.id)
            .filter(|id| {
                tracks.contains_key(id) || laid.hidden.contains(id) || self.known.contains(id)
            })
            .collect();
    }

    fn leave(
        &mut self,
        windows: &Windows,
        mut earlier: BTreeMap<WindowId, Track>,
        (mut turned, mut passes): (Vec<Rect>, Vec<Rect>),
        (pace, style): (Option<Pace>, Style),
    ) {
        let now = self.now;
        earlier.retain(|_, track| !track.leaves);
        if !earlier.is_empty() {
            let there = windows.stack().iter().filter(|one| one.size.is_some());
            let there: BTreeSet<WindowId> = there.map(|one| one.id).collect();
            let hidden = earlier.extract_if(.., |id, _| there.contains(id));
            turned
                .extend(hidden.filter_map(|(_, track)| self.part_on(track.stands, track.only_on)));
        }
        let Some(pace) = pace else {
            self.left.clear();
            return;
        };
        if self.left.is_empty() && earlier.is_empty() {
            return;
        }
        let order = std::mem::take(&mut self.order);
        let mut still = std::mem::take(&mut self.left);
        passes.extend(self.strips.values().map(Strip::screen));
        passes.extend(self.zooms.values().map(Zoom::screen));
        let stays = |left: &Left| {
            let stood = self.part_on(left.stood, left.only_on);
            let covered =
                stood.is_some_and(|stood| turned.iter().any(|other| overlap(stood, *other)));
            let own = left.only_on.map(|only| self.spot(only).map(whole));
            let mut passes = passes
                .iter()
                .filter(|on| own.is_none_or(|own| own == Some(**on)));
            let seen = left.seen(now);
            !covered && seen.is_some_and(|(frame, _)| !passes.any(|on| frame.meets(*on)))
        };
        let gone = order.iter().enumerate().rev();
        let gone = gone.filter_map(|(at, id)| Some((at, *id, earlier.get(id)?)));
        let gone = gone.filter(|(.., track)| {
            let on = track.slides.as_ref();
            on.is_none_or(|on| !self.strips.contains_key(on))
        });
        let closed = gone.filter_map(|(at, id, track)| {
            let mut left = self.closed(id, track, pace, style).filter(stays)?;
            left.over = order.iter().take(at).copied().collect();
            Some(left)
        });
        let closed: Vec<Left> = closed.take(CLOSING_MOST).collect();
        let tracks = &self.tracks;
        still.retain(|left| stays(left) && !tracks.contains_key(&left.id));
        self.left = still;
        for left in closed.into_iter().rev() {
            self.closes = self.closes.wrapping_add(1);
            let since = self.closes;
            self.left.push(Left { since, ..left });
        }
        self.left.sort_by_key(|left| left.since);
        let over = self.left.len().saturating_sub(CLOSING_MOST);
        self.left.drain(..over);
        let lay = order.iter().enumerate().map(|(at, id)| (*id, at));
        let lay: BTreeMap<WindowId, usize> = lay.collect();
        self.left.sort_by_key(|left| lay.get(&left.id).copied());
    }

    fn closed(&self, id: WindowId, track: &Track, pace: Pace, style: Style) -> Option<Left> {
        let course = track.course.as_ref();
        let seen = course.and_then(|course| course.at(self.now));
        let frame = seen.map_or_else(|| Frame::of(track.stands), |(sides, _)| Frame::with(sides));
        let near = frame.is_near(track.sizes);
        let only = track.only_on;
        if !near || !self.may_glide(track.stands, only) || !self.shows(frame, only) {
            return None;
        }
        let course = match style {
            Style::Fade | Style::Pop(STYLE_MOST..) => None,
            Style::Pop(to) => Some(Course {
                from: frame.sides(),
                speed: [0.0; 4],
                to: frame.grown(to).sides(),
                near: NEAR,
                pace,
                began: self.now,
            }),
        };
        let come = Tint::still(track.come.seen(self.now), Bounds::Shares);
        let come = come.toward([0.0], Some(pace), self.now);
        Some(Left {
            id,
            stood: track.stands,
            frame,
            course,
            clear: reaches(pace),
            come,
            tints: track.tints(self.now),
            over: BTreeSet::new(),
            since: 0,
            unseen: track.unseen,
            only_on: only,
        })
    }

    fn ordered(&self, windows: &Windows, all: &[Drawn]) -> Vec<WindowId> {
        let mut closing = self.closing(windows, all).into_iter().peekable();
        let mut order = Vec::with_capacity(all.len() + self.left.len());
        for (at, drawn) in all.iter().enumerate() {
            while let Some(left) = closing.next_if(|left| left.before <= at) {
                order.push(left.id);
            }
            if let Part::Window(id) = drawn.part {
                order.push(id);
            }
        }
        order.extend(closing.map(|left| left.id));
        order
    }

    pub fn closing(&self, windows: &Windows, all: &[Drawn]) -> Vec<Closing> {
        if self.left.is_empty() {
            return Vec::new();
        }
        let under = |part: Part| {
            let Part::Panel(id) = part else {
                return false;
            };
            let mut panels = windows.panels().iter();
            panels.any(|panel| {
                panel.id == id && matches!(panel.wish.layer, Layer::Background | Layer::Bottom)
            })
        };
        let owner = |one: &Drawn| match one.part {
            Part::Window(id) => Some(Owner::Window(id)),
            Part::Popup(_) => windows.owner(one.part),
            _ => None,
        };
        let owners: Vec<Option<Owner>> = all.iter().map(owner).collect();
        let lowest = all.iter().take_while(|one| under(one.part)).count();
        let mut found: Vec<Closing> = Vec::with_capacity(self.left.len());
        for left in &self.left {
            let Some((frame, tints)) = left.seen(self.now) else {
                continue;
            };
            let below = |owner: &Option<Owner>| matches!(owner, Some(Owner::Window(id)) if left.over.contains(id));
            let window = owners.iter().rposition(below).map_or(lowest, |at| at + 1);
            let others = found.iter().filter(|other| left.over.contains(&other.id));
            let other = others.map(|other| other.before).max().unwrap_or(0);
            let before = window.max(other);
            let at = found.iter().rposition(|other| other.before <= before);
            found.insert(
                at.map_or(0, |at| at + 1),
                Closing {
                    id: left.id,
                    before,
                    frame,
                    tints,
                    unseen: left.unseen,
                    only_on: left.only_on,
                },
            );
        }
        found
    }

    pub fn shows_unseen(&self) -> bool {
        let waiting = self.zooms.values().map(Zoom::waiting);
        let leaving = self.leaving().into_iter().chain(waiting);
        let mut tracks = leaving
            .flat_map(|left| left.gone.keys())
            .filter_map(|id| self.tracks.get(id));
        self.left.iter().any(|left| left.unseen) || tracks.any(|track| track.unseen)
    }

    pub fn closes(&self) -> bool {
        !self.left.is_empty()
    }

    pub fn closes_only(&mut self, seen: impl Fn(WindowId) -> bool) {
        self.left.retain(|left| seen(left.id));
    }

    pub fn leaves(&self, id: WindowId) -> Option<u64> {
        let left = self.left.iter().find(|left| left.id == id);
        left.map(|left| left.since)
    }

    pub fn keeps(&self, id: WindowId) -> bool {
        self.tracks.contains_key(&id) || self.leaves(id).is_some()
    }

    fn opened(
        &self,
        (stands, asked): (Rect, (Option<Point>, Option<Size>)),
        opens: Option<Pace>,
        style: Style,
    ) -> Track {
        let course = opens.and_then(|pace| match style {
            Style::Fade | Style::Pop(STYLE_MOST..) => None,
            Style::Pop(from) => Some(Course {
                from: Frame::of(stands).grown(from).sides(),
                speed: [0.0; 4],
                to: Frame::of(stands).sides(),
                near: NEAR,
                pace,
                began: self.now,
            }),
        });
        let grows = course.and_then(|course| match style {
            Style::Pop(from) => Some(growing(
                ([f64::from(from) / f64::from(STYLE_MOST)], [0.0]),
                stands.size,
                course.pace,
                self.now,
            )),
            Style::Fade => None,
        });
        let come = match opens {
            Some(_) => Tint::still([0.0], Bounds::Shares).toward([1.0], opens, self.now),
            None => Tint::still([1.0], Bounds::Shares),
        };
        Track {
            stands,
            drawn: stands,
            asked,
            asks: Vec::new(),
            answer: None,
            before: None,
            sizes: [stands.size; 2],
            pops: course.is_some(),
            grows,
            course,
            come,
            look: Tint::still([1.0, 1.0, 0.0], Bounds::Shares),
            halo: None,
            edge: None,
            unseen: false,
            home: None,
            mapping: 0,
            leaves: false,
            slides: None,
            zooms_on: None,
            only_on: None,
            by_hand: false,
        }
    }

    fn goes_along(
        &self,
        track: Track,
        stands: Rect,
        asked: (Option<Point>, Option<Size>),
        seen: Option<Sample>,
    ) -> Track {
        let (from, to) = (Frame::of(track.stands), Frame::of(stands));
        let by = [to.x - from.x, to.y - from.y];
        let course = track.course.filter(|_| seen.is_some());
        Track {
            stands,
            asked,
            course: course.map(|course| course.carried(by)),
            ..track
        }
    }

    fn next(
        &self,
        track: Track,
        stands: Rect,
        asked: (Option<Point>, Option<Size>),
        (moves, row): (Option<Pace>, Option<Row>),
        seen: Option<Sample>,
    ) -> Track {
        let thrown = match row {
            Some(Row::LetGo { speed, pace }) => Some((speed, pace)),
            _ => None,
        };
        let pace = thrown.map(|(_, pace)| pace).or(moves);
        let resized = stands.size != track.stands.size;
        let placed = asked.0 != track.asked.0;
        let answer = track.answer.filter(|answer| answer.size == stands.size);
        let sized = resized && answer.is_some_and(|answer| answer.glides != Some(false));
        let sent = stands != track.stands && (placed || sized);
        let stays = stands == track.stands;
        let sizes = [track.stands.size, stands.size];
        let only = track.only_on;
        let (course, able) = if stays {
            (track.course.filter(|_| seen.is_some()), true)
        } else {
            let (from, speed) = leaves(track.stands, seen, stands, resized && !sized);
            let able = self.may_glide(track.stands, only) && self.may_glide(stands, only) && {
                let from = Frame::with(from);
                (only.is_some() || self.shows(from, None)) && from.is_near(sizes)
            };
            let same = track.course.as_ref().map(|course| course.pace) == pace;
            let course = pace.filter(|_| sent && able).map(|pace| Course {
                from,
                speed: match thrown {
                    Some((thrown, _)) => pushed(from, stands, thrown, pace),
                    None if same => speed,
                    None => [0.0; 4],
                },
                to: Frame::of(stands).sides(),
                near: NEAR,
                pace,
                began: self.now,
            });
            (course, able)
        };
        let grows = match course {
            Some(_) if stays => track.grows,
            Some(course) if sized || !resized => track
                .grows
                .filter(|_| seen.is_some())
                .and_then(|grows| Some((grows.pace, grows.at(self.now)?)))
                .map(|(pace, (share, speed))| {
                    let same = course.pace == pace;
                    let speed = if same { speed } else { [0.0] };
                    growing((share, speed), stands.size, course.pace, self.now)
                }),
            _ => None,
        };
        let come = if able {
            track.come
        } else {
            Tint::still([1.0], Bounds::Shares)
        };
        let glides = if sent {
            course.is_some()
        } else {
            pace.is_some() && self.may_glide(track.stands, only)
        };
        Track {
            stands,
            asked,
            before: match (pace, course) {
                (Some(pace), Some(_)) if sized || (!resized && track.asks.is_empty()) => {
                    let before = track.before;
                    let before =
                        before.filter(|before| before.is_in_time(track.answer, sized, self.now));
                    before.map(|before| before.begins(pace, self.now))
                }
                _ => track.before.filter(|_| !resized),
            },
            asks: decided(track.asks, glides),
            answer: None,
            course,
            by_hand: if stays {
                track.by_hand
            } else {
                thrown.is_some()
            },
            sizes: if stays { track.sizes } else { sizes },
            pops: track.pops && stays,
            grows,
            come,
            ..track
        }
    }

    fn may_glide(&self, rect: Rect, only: Option<PlaceId>) -> bool {
        (only.is_some() || self.shows(Frame::of(rect), None)) && !self.covers_a_screen(rect, only)
    }

    fn shows(&self, frame: Frame, only: Option<PlaceId>) -> bool {
        self.screens(only).any(|spot| frame.meets(whole(spot)))
    }

    fn covers_a_screen(&self, rect: Rect, only: Option<PlaceId>) -> bool {
        self.screens(only)
            .any(|spot| hides(rect.at, rect.size, spot))
    }

    fn screens(&self, only: Option<PlaceId>) -> impl Iterator<Item = &Spot> {
        let lit = self.lit.iter();
        lit.filter(move |spot| only.is_none_or(|only| only == spot.place))
    }

    fn spot(&self, place: PlaceId) -> Option<&Spot> {
        self.lit.iter().find(|spot| spot.place == place)
    }

    fn part_on(&self, rect: Rect, only: Option<PlaceId>) -> Option<Rect> {
        let Some(only) = only else {
            return Some(rect);
        };
        rect.shared_with(whole(self.spot(only)?))
    }

    pub fn stands(&self, id: WindowId) -> Option<Rect> {
        self.tracks.get(&id).map(|track| track.stands)
    }

    pub fn carried(&self, id: WindowId, at: Point, size: Size) -> Option<Carried> {
        let track = self.tracks.get(&id)?;
        let stands = Rect { at, size };
        let course = track.course.as_ref();
        let seen = course.and_then(|course| course.at(self.now));
        let moves = seen.is_some();
        let grown = track.grows.filter(|_| moves);
        let grown = grown.and_then(|course| course.at(self.now));
        let to = seen.map_or_else(|| Frame::of(track.stands), |(sides, _)| Frame::with(sides));
        let from = Frame::of(stands);
        let before = track.before;
        let before = before.filter(|before| before.stands_alone() || before.adds_to(size));
        let alone = before.is_some_and(|before| before.stands_alone());
        (to != from || alone).then_some(Carried {
            from,
            to,
            moves,
            grows: grown.map(|([share], _)| share),
            before: before.map(|before| Old {
                size: before.wanted.size,
                fresh: before.fresh(self.now),
            }),
        })
    }
}

#[cfg(test)]
mod tests;

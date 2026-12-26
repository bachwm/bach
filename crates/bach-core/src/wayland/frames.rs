use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use bach_model::{Drawn, Part, PlaceId, Spot};
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_callback::WlCallback;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Resource, Weak};
use smithay::utils::{Point, Rectangle};

use super::drawn::{Carried, framed};
use super::kept::Area;
use super::lock::root_of;
use super::{Server, WAITING};

pub const UNSEEN_PACE: Duration = Duration::from_millis(100);

pub(super) struct Owed {
    surface: Weak<WlSurface>,
    callback: WlCallback,
    since: Instant,
}

struct Roots(HashMap<ObjectId, ObjectId>);

impl Roots {
    fn of(waiting: &[Owed]) -> Roots {
        let mut roots = HashMap::new();
        for surface in waiting
            .iter()
            .filter_map(|owed| owed.surface.upgrade().ok())
        {
            roots
                .entry(surface.id())
                .or_insert_with(|| root_of(&surface).id());
        }
        Roots(roots)
    }

    fn stands_in(&self, owed: &Owed, shown: &HashSet<ObjectId>) -> bool {
        let root = self.0.get(&owed.surface.id());
        root.is_some_and(|root| shown.contains(root))
    }
}

impl Server {
    pub fn tick(&mut self) {
        self.turns();
        self.answers_frames(|_| true);
    }

    pub fn tick_beside_screens(&mut self, now: Instant) {
        self.turns();
        if self.waiting.is_empty() {
            return;
        }
        let awaited = self.unseen_but_awaited();
        let of_the_awaited: &[Owed] = if awaited.is_empty() {
            &[]
        } else {
            &self.waiting
        };
        let roots = Roots::of(of_the_awaited);
        self.answers_frames(|owed| {
            let waited = now.saturating_duration_since(owed.since);
            waited >= UNSEEN_PACE
                || owed.surface.upgrade().is_err()
                || roots.stands_in(owed, &awaited)
        });
    }

    pub fn drew(&mut self, spot: Spot) {
        if self.waiting.is_empty() {
            return;
        }
        let roots = Roots::of(&self.waiting);
        let shown = self.roots_on(spot, &roots.0.values().collect());
        self.answers_frames(|owed| roots.stands_in(owed, &shown));
    }

    pub fn owes_a_sign_on(&self, spot: Spot) -> bool {
        if self.waiting.is_empty() {
            return false;
        }
        let roots = Roots::of(&self.waiting);
        let shown = self.roots_on(spot, &roots.0.values().collect());
        self.waiting
            .iter()
            .any(|owed| roots.stands_in(owed, &shown))
    }

    pub(super) fn answers_later(&mut self, surface: &WlSurface, frames: Vec<WlCallback>) {
        for callback in frames.into_iter().filter(Resource::is_alive) {
            if self.waiting.len() >= WAITING {
                self.answers_frames(|_| true);
            }
            self.waiting.push(Owed {
                surface: surface.downgrade(),
                callback,
                since: Instant::now(),
            });
        }
    }

    fn answers_frames(&mut self, due: impl Fn(&Owed) -> bool) {
        let time = self.time();
        for owed in self.waiting.extract_if(.., |owed| due(owed)) {
            owed.callback.done(time);
        }
    }

    fn unseen_but_awaited(&self) -> HashSet<ObjectId> {
        let awaited = self.wm.rounds().waits_to_redraw().map(Part::Window);
        let mut awaited: Vec<Part> = awaited.collect();
        awaited.extend(self.captured_roots());
        if awaited.is_empty() {
            return HashSet::new();
        }
        let drawn = if self.locked() {
            Vec::new()
        } else {
            self.shell.windows.drawn()
        };
        awaited
            .into_iter()
            .filter_map(|part| {
                let (surface, frame) = self.root(part)?;
                let drawn = drawn.iter().find(|drawn| drawn.part == part);
                let seen = drawn.and_then(|drawn| self.seen_on(drawn, &surface, frame));
                seen.is_none().then(|| surface.id())
            })
            .collect()
    }

    fn roots_on(&self, spot: Spot, waiting: &HashSet<&ObjectId>) -> HashSet<ObjectId> {
        let mut roots: HashSet<ObjectId> = if self.locked() {
            self.faces_shown_on(spot).map(Resource::id).collect()
        } else {
            let drawn = self.motions.pictured(&self.shell.windows).into_iter();
            drawn
                .filter_map(|drawn| Some((self.root(drawn.part)?, drawn)))
                .filter(|((surface, _), _)| waiting.contains(&surface.id()))
                .filter(|((surface, frame), drawn)| {
                    self.seen_on(drawn, surface, *frame) == Some(spot.place)
                })
                .map(|((surface, _), _)| surface.id())
                .collect()
        };
        if self.hands.input.on() == Some(spot.place) {
            roots.extend(self.pointer_surfaces().map(Resource::id));
        }
        roots
    }

    fn seen_on(&self, drawn: &Drawn, surface: &WlSurface, frame: Area) -> Option<PlaceId> {
        let mut pictures = Vec::new();
        let corner = Point::from((drawn.at.x, drawn.at.y)) - frame.loc;
        self.tree(surface, corner, false, &mut pictures);
        let dark = &self.shell.dark;
        let spots = self.shell.windows.lit().iter();
        let mut lit = spots.filter(|spot| !dark.contains(&spot.place));
        let slid = self.slid(drawn.part);
        let carried = self.carried(drawn, Point::default(), slid);
        let zoomed = slid.and_then(|slid| slid.zoomed);
        let zoomed = zoomed.map(|zoomed| Carried::by(&zoomed, Point::default()));
        let shows = |spot: &&Spot| {
            let corner = Point::from((spot.at.x, spot.at.y)).to_f64();
            let size = (f64::from(spot.size.width), f64::from(spot.size.height));
            let screen = Rectangle::new(corner, size.into());
            pictures.iter().any(|one| {
                let bounds = one.bounds();
                let bounds = carried.map_or(bounds, |carried| carried.takes(bounds));
                let bounds = zoomed.map_or(bounds, |zoomed| zoomed.takes(bounds));
                match slid.and_then(|slid| slid.sheet) {
                    Some(sheet) => {
                        let seen = framed(sheet, Point::default()).intersection(screen);
                        seen.is_some_and(|seen| bounds.overlaps(seen))
                    }
                    None => bounds.overlaps(screen),
                }
            })
        };
        if let Some(slid) = slid {
            if slid.come <= 0.0 && matches!(drawn.part, Part::Window(_)) {
                return None;
            }
            let mut on = lit.filter(|spot| spot.place == slid.on);
            return on.find(shows).map(|spot| spot.place);
        }
        let own = lit.clone().find(|spot| spot.place == drawn.on);
        let seen = own.filter(shows).or_else(|| lit.find(shows))?;
        drawn.may_be_on(seen.place).then_some(seen.place)
    }
}

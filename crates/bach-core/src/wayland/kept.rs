use bach_model::{Keep, Point, Position, Rect, Size};
use smithay::backend::input::InputTime;
use smithay::input::pointer::RelativeMotionEvent;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::compositor::{SurfaceAttributes, with_states};

use super::Server;
use super::regions::{obeyed, pieces};
use super::seat::{Spot, fixed};

const MOST_AREAS: usize = 256;

pub(super) type Area = Rectangle<i32, Logical>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub by: (f64, f64),
    pub raw: (f64, f64),
    pub at: InputTime,
}

impl Moved {
    pub(super) fn and(self, next: Moved) -> Moved {
        let sum = |one: (f64, f64), other: (f64, f64)| (one.0 + other.0, one.1 + other.1);
        Moved {
            by: sum(self.by, next.by),
            raw: sum(self.raw, next.raw),
            at: next.at,
        }
    }
}

struct Asks {
    how: Keep,
    areas: Vec<Area>,
}

impl Asks {
    fn here(&self, location: Spot) -> bool {
        let at = location.to_i32_floor();
        self.areas.iter().any(|area| area.contains(at))
    }
}

fn shared(one: &[Area], other: &[Area]) -> Vec<Area> {
    if one.len().saturating_mul(other.len()) > MOST_AREAS {
        return Vec::new();
    }
    one.iter()
        .flat_map(|area| other.iter().filter_map(|other| area.intersection(*other)))
        .filter(|area| !area.is_empty())
        .collect()
}

fn rect(area: &Area) -> Rect {
    Rect {
        at: Point {
            x: area.loc.x,
            y: area.loc.y,
        },
        size: Size {
            width: area.size.w.unsigned_abs(),
            height: area.size.h.unsigned_abs(),
        },
    }
}

fn place(spot: Spot) -> Position {
    Position {
        x: fixed(spot.x),
        y: fixed(spot.y),
    }
}

fn area(rect: Rect) -> Option<Area> {
    let width = i32::try_from(rect.size.width).ok()?;
    let height = i32::try_from(rect.size.height).ok()?;
    let corner = (rect.at.x, rect.at.y);
    Some(Area::new(corner.into(), (width, height).into()))
}

impl Server {
    fn reach(&self, surface: &WlSurface, corner: Spot) -> Option<Area> {
        let part = self.hands.input.under()?.part;
        let drawn = self.shell.windows.drawn();
        let drawn = drawn.iter().find(|drawn| drawn.part == part)?;
        let mut window = area(Rect {
            at: drawn.at,
            size: drawn.size,
        })?;
        if drawn.confined {
            let mut lit = self.shell.windows.lit().iter();
            let screen = lit.find(|spot| spot.place == drawn.on)?;
            window = window.intersection(area(Rect {
                at: screen.at,
                size: screen.size,
            })?)?;
        }
        Area::new(corner.to_i32_round(), self.whole(surface)?.size).intersection(window)
    }

    fn asks_to_keep(&self, surface: &WlSurface, corner: Spot) -> Option<Asks> {
        let wish = self.hands.wishes.get(&surface.id())?;
        let whole = Area::new(corner.to_i32_round(), self.whole(surface)?.size);
        let reach = self.reach(surface, corner)?;
        let everywhere = || vec![reach];
        let listens = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            obeyed(cached.current()).map(|region| pieces(region, whole))
        });
        let areas = shared(
            &wish.areas(surface, whole).unwrap_or_else(everywhere),
            &listens.unwrap_or_else(everywhere),
        );
        let areas = shared(&areas, &everywhere());
        Some(Asks {
            how: wish.how(),
            areas,
        })
    }

    fn kept_by(&self) -> Option<Asks> {
        let surface = self.hands.kept.as_ref()?;
        self.hands.input.kept()?;
        let spot = self.pointer_spot();
        let hears = self.hands.input.stands_still()
            || self.hands.pointer.is_grabbed()
            || self
                .hit(&self.surfaces(spot), spot)
                .is_some_and(|(hit, _)| hit == *surface);
        self.asks_to_keep(surface, self.shown_at(surface)?)
            .filter(|asks| hears && asks.here(spot))
    }

    fn shown_at(&self, surface: &WlSurface) -> Option<Spot> {
        if !surface.is_alive() {
            return None;
        }
        self.surfaces(self.pointer_spot())
            .into_iter()
            .find_map(|(shown, corner)| (shown == *surface).then_some(corner))
    }

    pub(super) fn keeping_ends(&mut self) {
        if self.hands.kept.is_some() && self.kept_by().is_none() {
            self.lets_the_pointer_go();
        }
    }

    pub(super) fn keeping_committed(&mut self) {
        if self.hands.kept.is_some() {
            self.follow_windows();
            self.keeping_ends();
        }
    }

    fn lets_the_pointer_go(&mut self) {
        if let Some(surface) = self.hands.kept.take() {
            self.hands.input.keeps_no_more(&self.shell.windows);
            self.wish_ends(&surface);
        }
    }

    pub(super) fn keeping_starts(&mut self) {
        let elsewhere = self.keyboard_focus().is_none() || self.pen_on().is_some();
        if self.hands.kept.is_some() || self.locked() || elsewhere {
            return;
        }
        let Some((surface, _)) = self.hands.aimed.clone() else {
            return;
        };
        let asks = self
            .shown_at(&surface)
            .and_then(|corner| self.asks_to_keep(&surface, corner));
        let Some(asks) = asks else {
            return;
        };
        if !asks.here(self.pointer_spot()) || !self.hands.input.keep(asks.how, &self.shell.windows)
        {
            return;
        }
        self.wish_begins(&surface);
        self.hands.kept = Some(surface);
    }

    pub(super) fn pointer_goes(&mut self, target: Position) {
        match self.kept_by() {
            None => self.hands.input.moved_to(target, &self.shell.windows),
            Some(asks) if asks.how == Keep::Still => {}
            Some(asks) => {
                let areas: Vec<Rect> = asks.areas.iter().map(rect).collect();
                self.hands
                    .input
                    .moved_within(&areas, target, &self.shell.windows);
            }
        }
    }

    pub(super) fn tells_movement(&mut self, moved: Moved) {
        let pointer = self.hands.pointer.clone();
        if pointer.current_focus().is_none() {
            return;
        }
        let event = RelativeMotionEvent {
            delta: moved.by.into(),
            delta_unaccel: moved.raw.into(),
            time: moved.at,
        };
        let aimed = self.hands.aimed.clone();
        pointer.relative_motion(self, aimed, &event);
        self.hands.unframed = true;
    }

    pub(super) fn ends_the_frame(&mut self) {
        if std::mem::take(&mut self.hands.unframed) {
            let pointer = self.hands.pointer.clone();
            pointer.frame(self);
        }
    }

    pub(super) fn keeping_given_up(&mut self, surface: &WlSurface, hint: Option<Spot>) {
        if self.hands.kept.as_ref() != Some(surface) {
            return;
        }
        self.follow_windows();
        let ahead = self.hands.pointer.current_location() - self.hands.spot;
        let aimed = self.hands.aimed.as_ref();
        let told = aimed.map(|(_, corner)| *corner + ahead);
        let hint = hint.and_then(|hint| {
            let corner = self.shown_at(surface)?;
            let reach = self.reach(surface, corner)?;
            let there = corner + hint;
            let inside = reach.contains(there.to_i32_floor());
            inside.then_some((corner, there, told? + hint))
        });
        self.lets_the_pointer_go();
        let Some((corner, there, told)) = hint else {
            return;
        };
        if self.hands.input.lands(place(there), &self.shell.windows) {
            self.hands.spot = self.pointer_spot();
            self.hands.aimed = Some((surface.clone(), corner));
            self.hands.pointer.set_location(told);
        }
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bach_model::{
    Backdrop, CardLook, Closing, Halo, Label, Mark, Owner, Part, PlaceId, Point, Slid, Turn,
    WindowId, Zoomed, premultiplied,
};
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::{Dmabuf, WeakDmabuf};
use smithay::backend::renderer::pixman::{PixmanRenderer, PixmanTexture};
use smithay::backend::renderer::{
    Bind, Color32F, ExportMem, Frame, Offscreen, Renderer, Texture, buffer_dimensions,
    buffer_has_alpha,
};
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Buffer, Logical, Physical, Rectangle, Size, Transform};
use smithay::wayland::compositor::{
    SUBSURFACE_ROLE, SubsurfaceCachedState, SurfaceAttributes, SurfaceData, TraversalAction,
    with_states, with_surface_tree_upward,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::shm::with_buffer_contents;

use super::Server;
use super::asked;
use super::blurs::{Blurs, Wallpaper};
use super::changed::Changes;
use super::cursor::Arrow;
use super::edged::{Blurred, Edges, MOST_PIXELS, Piece, Spares, around, meets, pixels, room_for};
use super::fitted::fitted;
use super::regions::{PARTS, pieces};
use super::rounded::{Fade, Look, Ring, Round, Rounds, Soft};
use crate::counter;
use crate::smooth::Loaded;

mod before;
mod captured;
mod closed;
mod gist;
mod hidden;
mod panes;

use before::{Before, Clip, Seen, Spans};
use captured::Capture;
pub use captured::captured;
use closed::{Closed, Left};
pub use gist::Gist;
use hidden::{covers, hides};
use panes::{Pane, Panes, looks_through};

type At = smithay::utils::Point<i32, Logical>;

const NEARLY: f64 = 1e-6;
const PIXEL: i32 = 4;
const PIXEL_BYTES: u64 = 4;
const MOST_CANVAS_PIXELS: u64 = 64 << 20;
const MOST_REAL_BLUR_PIXELS: u64 = 32 << 20;
const MARK_CORNERS: f64 = 7.0;
const MARK_FRAME: f64 = 3.0;
const MARKS: u64 = 1 << 62;
const BARE_CARD: Color32F = Color32F::new(0.09, 0.1, 0.12, 1.0);

#[derive(Clone)]
enum Source {
    Surface(WlSurface, WlBuffer),
    Arrow(Arc<Arrow>),
    Border(Edge),
    Halo(Around),
    Backdrop(Behind),
    Closed(Closed),
    Beneath(WindowId, Behind),
    Old(WindowId, Arc<HashMap<Key, Seen>>),
    Shade(Color32F),
}

#[derive(Clone)]
pub struct Picture {
    source: Source,
    pub(super) at: At,
    nudge: smithay::utils::Point<f64, Logical>,
    exact: Option<Rectangle<f64, Logical>>,
    stretched: Option<Rectangle<f64, Logical>>,
    moves: bool,
    size: Size<f64, Logical>,
    part: Option<Rectangle<f64, Buffer>>,
    cut: Option<Cut>,
    last: Option<Cut>,
    sheet: Option<Sheet>,
    clip: Option<Clip>,
    share: f32,
    turn: Transform,
    pub(super) given: u64,
    changes: Arc<Changes>,
    counted: bool,
    wallpaper: bool,
    capture: Capture,
    opaque: Vec<Rectangle<i32, Logical>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sheet {
    Screen(Rectangle<f64, Logical>),
    Card(Rectangle<f64, Logical>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Surface(ObjectId),
    Arrow(u64),
}

#[derive(Default)]
pub struct Elsewhere {
    pictures: HashMap<ObjectId, (u64, Arc<Changes>)>,
    windows: BTreeSet<WindowId>,
}

impl Elsewhere {
    pub(super) fn of(pictures: &[Picture], windows: BTreeSet<WindowId>) -> Elsewhere {
        let shown = pictures.iter();
        let shown = shown.filter_map(|picture| {
            let shows = (picture.given, picture.changes.clone());
            Some((picture.surface()?.id(), shows))
        });
        Elsewhere {
            pictures: shown.collect(),
            windows,
        }
    }

    fn shows<T>(&self, key: &Key, kept: &Kept<T>) -> bool {
        let Key::Surface(surface) = key else {
            return false;
        };
        self.pictures.get(surface).is_some_and(|(given, changes)| {
            *given == kept.given || (kept.can_change() && changes.since(kept.given).is_some())
        })
    }
}

pub struct Textures<T> {
    kept: HashMap<Key, Kept<T>>,
    left: BTreeMap<WindowId, Left<T>>,
    before: BTreeMap<WindowId, Before<T>>,
    read: bool,
    most: u64,
    corners: Spares<T>,
    blurs: Blurs<T>,
    canvases: Spares<T>,
    real_blurs: u64,
    loaded: Loaded,
    loading: Duration,
}

struct Kept<T> {
    given: u64,
    of: Option<WeakDmabuf>,
    texture: Option<T>,
    lent: bool,
    edged: Option<(Rectangle<i32, Buffer>, Option<T>)>,
}

impl<T> Kept<T> {
    fn can_change(&self) -> bool {
        self.of.is_none() && self.texture.is_some() && !self.lent
    }

    fn room(&self) -> u64 {
        match &self.edged {
            Some((part, Some(_))) => room_for(*part),
            _ => 0,
        }
    }
}

impl<T> Default for Textures<T> {
    fn default() -> Textures<T> {
        Textures {
            kept: HashMap::new(),
            left: BTreeMap::new(),
            before: BTreeMap::new(),
            read: false,
            most: MOST_PIXELS,
            corners: Spares::default(),
            blurs: Blurs::default(),
            canvases: Spares::holding(MOST_CANVAS_PIXELS),
            real_blurs: MOST_REAL_BLUR_PIXELS,
            loaded: Loaded::default(),
            loading: Duration::ZERO,
        }
    }
}

impl<T> Textures<T> {
    pub fn takes_loaded(&mut self) -> Loaded {
        std::mem::take(&mut self.loaded)
    }

    pub fn takes_loading(&mut self) -> Duration {
        std::mem::take(&mut self.loading)
    }

    pub fn read_an_app(&mut self) -> bool {
        std::mem::take(&mut self.read)
    }

    pub(super) fn room(&self) -> u64 {
        let counted = |piece: &&Imported<T>| {
            piece.from.as_ref().is_some_and(|from| {
                let kept = self.kept.get(&from.key);
                kept.is_some_and(|kept| kept.given == from.given && kept.room() > 0)
            })
        };
        let pieces = || self.left.values().flat_map(Left::pieces);
        let copies = pieces().filter(|piece| !counted(piece));
        let copies: u64 = copies.map(|piece| piece.room).sum();
        let before = self.before.values().map(Before::counts);
        let before: BTreeMap<u64, u64> = before.chain(pieces().filter_map(|one| one.old)).collect();
        let copies = copies.saturating_add(before.values().sum());
        copies.saturating_add(self.kept.values().map(Kept::room).sum())
    }

    pub(super) fn lets_go<R>(
        &mut self,
        renderer: &mut R,
        leaves: impl Fn(WindowId) -> Option<u64>,
        holds: impl Fn(&Given, bool) -> bool,
    ) where
        R: Edges<TextureId = T>,
        T: Texture + Clone,
    {
        self.left
            .retain(|id, left| !left.has_gone() || left.gone_for(leaves(*id)));
        let mut room = self.room();
        let (most, read) = (self.most, &mut self.read);
        self.left.retain(|id, left| {
            leaves(*id)
                .is_none_or(|close| left.lets_go(renderer, close, (&mut room, most), &holds, read))
        });
        let gone = self.left.values().filter(|left| left.has_gone());
        for from in gone
            .flat_map(Left::pieces)
            .filter_map(|piece| piece.from.as_ref())
        {
            if let Some(kept) = self.kept.get_mut(&from.key) {
                kept.lent |= kept.given == from.given;
            }
        }
    }

    pub(super) fn has_let_go(&self, id: WindowId) -> bool {
        self.left.get(&id).is_some_and(Left::has_gone)
    }

    pub(super) fn forget_gone(&mut self, keeps: impl Fn(WindowId) -> bool) {
        self.left.retain(|id, _| keeps(*id));
        self.before.retain(|id, _| keeps(*id));
        self.kept
            .retain(|_, kept| !kept.of.as_ref().is_some_and(WeakDmabuf::is_gone));
    }

    #[cfg(test)]
    pub(super) fn all(&self) -> Vec<&T> {
        self.kept
            .values()
            .flat_map(|kept| {
                let edged = kept.edged.as_ref().and_then(|(_, copy)| copy.as_ref());
                kept.texture.iter().chain(edged)
            })
            .chain(self.left.values().flat_map(Left::textures))
            .chain(self.before.values().map(Before::texture))
            .chain(self.corners.textures())
            .chain(self.blurs.textures())
            .chain(self.canvases.textures())
            .collect()
    }

    #[cfg(test)]
    pub(super) fn with_room_for_real_blurs(most: u64) -> Textures<T> {
        Textures {
            real_blurs: most,
            ..Textures::default()
        }
    }

    #[cfg(test)]
    pub(super) fn cramped(corners: u64, real_blurs: u64, blurs: usize) -> Textures<T> {
        Textures {
            corners: Spares::holding(corners),
            blurs: Blurs::holding(blurs),
            real_blurs,
            ..Textures::default()
        }
    }

    #[cfg(test)]
    pub(super) fn keeps_a_corner(&mut self, texture: T, size: Size<i32, Physical>) {
        self.corners.keeps(texture, size);
    }

    #[cfg(test)]
    pub(super) fn with_room_for_copies(most: u64) -> Textures<T> {
        Textures {
            most,
            ..Textures::default()
        }
    }

    #[cfg(test)]
    pub(super) fn blurs(&self) -> Vec<&T> {
        self.blurs.textures().collect()
    }

    #[cfg(test)]
    pub(super) fn canvases(&self) -> Vec<&T> {
        self.canvases.textures().collect()
    }

    #[cfg(test)]
    pub(super) fn corner_pixels(&self) -> u64 {
        self.corners.room()
    }

    #[cfg(test)]
    pub(super) fn without_corners() -> Textures<T> {
        Textures::with_room_for_corners(0)
    }

    #[cfg(test)]
    pub(super) fn with_room_for_corners(most: u64) -> Textures<T> {
        Textures {
            corners: Spares::holding(most),
            ..Textures::default()
        }
    }

    #[cfg(test)]
    pub(super) fn corners(&self) -> Vec<&T> {
        self.corners.textures().collect()
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.kept.len()
    }

    #[cfg(test)]
    pub(super) fn left(&self) -> usize {
        self.left.len()
    }

    #[cfg(test)]
    pub(super) fn edged(&self) -> usize {
        let edged = |kept: &&Kept<T>| kept.room() > 0;
        self.kept.values().filter(edged).count()
    }
}

#[derive(Clone)]
enum Paint<T> {
    Texture(T),
    Border(Edge),
    Halo(Around),
    Backdrop(Behind),
    Pane(Pane),
    Shade(Color32F),
}

#[derive(Clone)]
pub struct Imported<T> {
    paint: Paint<T>,
    at: smithay::utils::Point<f64, Logical>,
    size: Size<f64, Logical>,
    part: Option<Rectangle<f64, Buffer>>,
    stretched: Option<Rectangle<f64, Logical>>,
    spans: Option<Arc<Spans>>,
    moves: bool,
    fixed: Option<Rectangle<i32, Physical>>,
    cut: Option<Cut>,
    last: Option<Cut>,
    sheet: Option<Sheet>,
    clip: Option<Clip>,
    weight: f32,
    old: Option<(u64, u64)>,
    room: u64,
    look: Look,
    share: Share,
    turn: Transform,
    counted: bool,
    card: bool,
    copied: bool,
    backdrop: bool,
    real: bool,
    wallpaper: bool,
    capture: Capture,
    from: Option<Given>,
    opaque: Vec<Rectangle<i32, Logical>>,
    holds: Vec<Held>,
}

#[derive(Clone, Debug)]
struct Held {
    surface: ObjectId,
    area: Rectangle<i32, Physical>,
}

impl<T> Imported<T> {
    fn surface(&self) -> Option<&ObjectId> {
        match &self.from.as_ref()?.key {
            Key::Surface(surface) => Some(surface),
            Key::Arrow(_) => None,
        }
    }

    #[cfg(test)]
    pub(super) fn made_for(&self) -> Option<Rectangle<i32, Physical>> {
        self.fixed
    }

    fn held(&self, dst: Rectangle<i32, Physical>) -> impl Iterator<Item = Held> {
        let own = self.surface().map(|surface| Held {
            surface: surface.clone(),
            area: dst,
        });
        self.holds.iter().cloned().chain(own)
    }
}

impl Held {
    fn within(&self, area: Rectangle<i32, Physical>) -> Option<Held> {
        meets(self.area, area).then(|| Held {
            area: self.area.intersection(area).unwrap_or(self.area),
            ..self.clone()
        })
    }

    fn lies_in(
        &self,
        parts: &[Rectangle<i32, Physical>],
        from: smithay::utils::Point<i32, Physical>,
    ) -> bool {
        let own = Rectangle::new(self.area.loc - from, self.area.size);
        parts.iter().any(|part| meets(*part, own))
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Given {
    pub(super) key: Key,
    pub(super) given: u64,
    pub(super) part: Option<Rectangle<f64, Buffer>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Manager,
    App,
    Overruled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Behind {
    who: Option<Part>,
    by: By,
    size: f64,
    real: bool,
    whole: Rectangle<f64, Logical>,
    within: Rectangle<f64, Logical>,
    card: Option<Rectangle<f64, Logical>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    width: f64,
    colors: [Color32F; 2],
    angle: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Around {
    edge: Option<Edge>,
    shadow: Fade,
    by: (f64, f64),
    glow: Fade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    Whole,
    Middle { corner: bool },
    Joined { seen: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cut {
    of: WindowId,
    window: Rectangle<f64, Logical>,
    natural: Size<f64, Logical>,
    radius: f64,
    look: Look,
    opened: Look,
    come: f32,
    always_fades: bool,
}

impl Server {
    pub fn pictures(&self, corner: Point) -> Vec<Picture> {
        self.pictures_beside(corner).0
    }

    pub(super) fn pictures_beside(&self, corner: Point) -> (Vec<Picture>, Elsewhere) {
        let lit = self.shell.windows.lit().iter();
        let on = lit.into_iter().find(|spot| spot.at == corner);
        let on = on.map(|spot| spot.place);
        let corner = At::from((corner.x, corner.y));
        let mut pictures = Vec::new();
        let mut others = Vec::new();
        let active = self.shell.windows.looked_at();
        let windows = &self.shell.windows;
        let all = self.motions.pictured(windows);
        let closing = self.motions.closing(windows, &all).into_iter();
        let (closing, not_here): (Vec<Closing>, Vec<Closing>) =
            closing.partition(|one| one.only_on.is_none_or(|only| Some(only) == on));
        let mut closing = closing.into_iter().peekable();
        let mut cards = on;
        let mut frames = on;
        let mut away: BTreeSet<WindowId> = not_here.iter().map(|one| one.id).collect();
        let leaves = self.closes_slowly();
        let keeps = leaves || self.glides_slowly();
        for (index, drawn) in all.into_iter().enumerate() {
            while let Some(one) = closing.next_if(|one| one.before <= index) {
                pictures.push(closed::picture(&one, corner, self.blurs_real()));
            }
            if !self.is_wallpaper(drawn.part)
                && let Some(place) = cards.take()
            {
                self.lays_cards(place, corner, &mut pictures);
            }
            if self.lies_over_windows(drawn.part)
                && let Some(place) = frames.take()
            {
                let framed = self.card_frames(place, corner, &pictures);
                pictures.extend(framed);
            }
            let Some((surface, frame)) = self.root(drawn.part) else {
                continue;
            };
            let slid = self.slid(drawn.part);
            let sheet = slid.and_then(|slid| Sheet::of(&slid, corner));
            let only = slid.map(|slid| slid.on);
            let only = only.or(drawn.confined.then_some(drawn.on));
            if only.is_some_and(|only| Some(only) != on) {
                self.tree(&surface, At::default(), false, &mut others);
                if let Part::Window(id) = drawn.part {
                    away.insert(id);
                }
                continue;
            }
            let at = At::from((drawn.at.x, drawn.at.y)) - corner;
            let carried = self.carried(&drawn, corner, slid);
            let zoomed = slid.and_then(|slid| slid.zoomed);
            let zoomed = zoomed.map(|zoomed| Carried::by(&zoomed, corner));
            let mut own = Rectangle::new(at.to_f64(), length(drawn.size));
            let mut lit = false;
            let mut cut = None;
            let mut last = None;
            let mut tinted = false;
            let mut backdrop = None;
            let mut asks = true;
            if let Part::Window(id) = drawn.part
                && let Some((zoomed, on)) = zoomed.zip(only)
                && let Some(mark) = self.wm_workspaces().mark_of(id)
            {
                pictures.extend(marked(id, mark, &zoomed, self.motions.openness(on), sheet));
            }
            let first = pictures.len();
            if let Part::Window(id) = drawn.part {
                let windows = &self.shell.windows;
                let seen = self.motions.stands(id);
                let (stands, size) = seen.map_or((drawn.at, drawn.size), |at| (at.at, at.size));
                let bare = zoomed.is_none() && self.covers_a_screen(stands, size, only);
                let tints = self.motions.tinted(id);
                tinted = tints.is_some() && !bare;
                let share = slid.map_or(1.0, |slid| slid.come);
                let come = tints.map_or(1.0, |tints| tints.come) * share;
                let [light, opacity, glows] = tints.map_or_else(
                    || windows.look(id, active == Some(id)),
                    |tints| [tints.light, tints.opacity, tints.glow],
                );
                let come = if bare { 1.0 } else { come };
                let opened = if bare {
                    Look::PLAIN
                } else {
                    Look {
                        light: light as f32,
                        opacity: opacity as f32,
                    }
                };
                let looks = windows.looks(id);
                let window = Cut {
                    of: id,
                    window: carried.map_or_else(
                        || Rectangle::new(at.to_f64(), length(drawn.size)),
                        |carried| carried.to,
                    ),
                    natural: carried
                        .map_or_else(|| length(drawn.size), |carried| carried.from.size),
                    radius: if bare { 0.0 } else { f64::from(looks.corners) },
                    look: Look {
                        opacity: opened.opacity * come as f32,
                        ..opened
                    },
                    opened,
                    come: come as f32,
                    always_fades: false,
                };
                let blur = Some(looks.blur).filter(|size| *size > 0 && !bare && self.effects);
                last = (keeps && !bare && zoomed.is_none()).then_some(window);
                own = window.window;
                lit = active == Some(id);
                let resized = carried.is_some_and(|carried| carried.resized().is_some());
                cut = (window.shapes() || blur.is_some() || resized).then_some(window);
                asks = !bare && blur.is_none();
                let colors = tints.and_then(|tints| tints.border).or_else(|| {
                    let [a, b, c, d, e, f, g, h] = windows.edge(id, active == Some(id))?;
                    Some([[a, b, c, d], [e, f, g, h]])
                });
                let border = Some(looks.border).filter(|border| border.width > 0);
                let edge = border.zip(colors).map(|(border, colors)| Edge {
                    width: f64::from(border.width),
                    colors: colors.map(|color| shaded(color, 1.0)),
                    angle: f64::from(border.angle).to_radians(),
                });
                if !bare && self.effects {
                    let glow = tints.map_or_else(|| looks.glow.drawn(), |tints| tints.halo);
                    let glow = glow
                        .filter(|_| glows > 0.0 || (leaves && last.is_some()))
                        .map(solid);
                    let shadow = looks.shadow.drawn();
                    if shadow.is_some() || glow.is_some() {
                        pictures.push(softened(window, edge, shadow, (glow, glows)));
                    }
                }
                pictures.extend(edge.map(|edge| bordered(window, edge)));
                backdrop = blur.map(|size| {
                    let behind = Behind {
                        who: Some(drawn.part),
                        by: By::Manager,
                        size: f64::from(size),
                        real: looks.real_blur && self.blurs_real(),
                        whole: window.window,
                        within: window.window,
                        card: None,
                    };
                    beside(Some(window), window.window, Source::Backdrop(behind))
                });
            }
            let origin = at - frame.loc;
            let mut parts = Vec::new();
            self.tree(&surface, origin, true, &mut parts);
            let wallpaper = self.is_wallpaper(drawn.part);
            for picture in &mut parts {
                picture.cut = cut;
                picture.wallpaper = wallpaper;
            }
            let by = if asks { By::App } else { By::Overruled };
            let mut asked = if !wallpaper {
                let frame = (!frame.is_empty()).then(|| Rectangle::new(at, frame.size));
                self.asked((drawn.part, by), &surface, &parts, cut, frame)
            } else {
                Vec::new()
            };
            let behind = backdrop.is_some() || (asks && !asked.is_empty());
            if behind || last.is_some() {
                say_opaque(&mut parts);
            }
            if let Some(carried) = &carried {
                for picture in parts.iter_mut().chain(&mut asked) {
                    picture.carried(carried);
                }
            }
            for picture in &mut parts {
                picture.moves |= tinted;
            }
            let resized = carried.and_then(|carried| carried.resized());
            if let Some((resized, cut)) = resized.zip(cut) {
                let behind = self.behind_apps((drawn.part, by), cut.window, cut.window);
                resized.beside_the_old(cut, behind, &mut asked, &mut parts);
            }
            pictures.extend(asked);
            pictures.extend(backdrop);
            pictures.append(&mut parts);
            let unseen = self.is_unseen(drawn.part);
            for picture in pictures.iter_mut().skip(first) {
                picture.last = last;
                if unseen {
                    picture.capture = Capture::Black;
                }
                picture.sheet = sheet;
                if let Some(zoomed) = &zoomed {
                    picture.shrinks(zoomed, own, lit);
                }
            }
            if let Part::Window(id) = drawn.part
                && zoomed.is_none()
                && on == Some(drawn.on)
            {
                pictures.extend(self.wm_workspaces().lights_of(id).map(|light| {
                    let at = At::from((light.at.x, light.at.y)).to_f64();
                    let size = (f64::from(light.width), f64::from(light.height));
                    let color = shaded(premultiplied(light.color), 1.0);
                    let within = Rectangle::new(at, size.into());
                    beside(None, within, Source::Shade(color))
                }));
            }
            if let Part::Window(id) = drawn.part
                && let Some(((zoomed, on), label)) = zoomed.zip(only).zip(self.label_of(id))
            {
                let to = zoomed.takes(own);
                let from = to.loc + smithay::utils::Point::from((0.0, to.size.h));
                let share = self.motions.openness(on);
                for mut picture in self.labelled(label, from, (share, zoomed.moves)) {
                    picture.sheet = sheet;
                    if unseen {
                        picture.capture = Capture::Black;
                    }
                    pictures.push(picture);
                }
            }
        }
        if let Some(place) = cards {
            self.lays_cards(place, corner, &mut pictures);
        }
        if let Some(place) = frames {
            let framed = self.card_frames(place, corner, &pictures);
            pictures.extend(framed);
        }
        let real = self.blurs_real();
        pictures.extend(closing.map(|one| closed::picture(&one, corner, real)));
        (pictures, Elsewhere::of(&others, away))
    }

    fn lays_cards(&self, on: PlaceId, corner: At, pictures: &mut Vec<Picture>) {
        let cards = self.motions.cards(on);
        let Some((_, first)) = cards.first() else {
            return;
        };
        let screen = framed(first.from, corner);
        let walls = pictures.iter().filter(|picture| picture.wallpaper);
        let walls: Vec<Picture> = walls.cloned().collect();
        let laid = self.shell.windows.laid();
        let Backdrop {
            blur,
            dimming,
            color,
        } = laid.map(|laid| laid.backdrop).unwrap_or_default();
        if blur > 0 && !walls.is_empty() && self.effects {
            let behind = Behind {
                who: None,
                by: By::Manager,
                size: f64::from(blur),
                real: false,
                whole: screen,
                within: screen,
                card: None,
            };
            pictures.push(beside(None, screen, Source::Backdrop(behind)));
        }
        if dimming > 0 {
            let dark = shaded(
                premultiplied(color | 0xff00_0000),
                f64::from(dimming) / 100.0,
            );
            pictures.push(beside(None, screen, Source::Shade(dark)));
        }
        let shown = self.wm_workspaces().shown();
        let share = self.motions.openness(on);
        let mut labels = Vec::new();
        for (id, card) in cards {
            let card = Carried::by(&card, corner);
            let workspace = shown.get(&id);
            if let Some(label) = workspace.and_then(|workspace| workspace.label) {
                labels.extend(self.labelled(label, card.to.loc, (share, card.moves)));
            }
            if !card.to.overlaps(screen) {
                continue;
            }
            if walls.is_empty() {
                let mut bare = beside(None, card.to, Source::Shade(BARE_CARD));
                bare.moves = card.moves;
                pictures.push(bare);
            }
            pictures.extend(walls.iter().cloned().map(|mut wall| {
                wall.shrinks(&card, screen, false);
                wall.sheet = Some(Sheet::Card(card.to));
                wall.counted = false;
                let look = workspace
                    .map(|workspace| workspace.look)
                    .unwrap_or_default();
                let round = f64::from(look.corners) * share;
                wall.cut = (round > 0.0).then(|| Cut::plain(id.0, card.to, round));
                wall.wallpaper = false;
                wall
            }));
        }
        pictures.append(&mut labels);
    }

    fn card_frames(&self, on: PlaceId, corner: At, below: &[Picture]) -> Vec<Picture> {
        let papered = below.iter().any(|picture| picture.wallpaper);
        let shown = self.wm_workspaces().shown();
        let share = self.motions.openness(on);
        let cards = self.motions.cards(on).into_iter();
        let framed = cards.filter_map(|(id, card)| {
            let CardLook {
                corners,
                frame,
                color,
            } = shown.get(&id)?.look;
            if frame == 0 {
                return None;
            }
            let card = Carried::by(&card, corner);
            let round = if papered { f64::from(corners) } else { 0.0 };
            let cut = Cut::plain(id.0, card.to, round * share);
            let color = shaded(premultiplied(color), share);
            let mut frame = bordered(
                cut,
                Edge {
                    width: f64::from(frame),
                    colors: [color; 2],
                    angle: 0.0,
                },
            );
            frame.moves = card.moves;
            Some(frame)
        });
        framed.collect()
    }

    fn label_of(&self, id: WindowId) -> Option<Label> {
        self.wm_workspaces().label_of(id)
    }

    fn labelled(
        &self,
        label: Label,
        from: smithay::utils::Point<f64, Logical>,
        (share, moves): (f64, bool),
    ) -> Vec<Picture> {
        let mut parts = Vec::new();
        if let Some(surface) = self.label_surface(label.picture) {
            self.tree(surface, At::default(), false, &mut parts);
        }
        let to = from + smithay::utils::Point::from((label.at.x, label.at.y)).to_f64();
        let to = if moves {
            to
        } else {
            to.to_i32_round::<i32>().to_f64()
        };
        for part in &mut parts {
            let mut lies = part.bounds();
            lies.loc += to;
            part.exact = Some(lies);
            part.moves = moves;
            if share < 1.0 {
                let look = Look {
                    opacity: share as f32,
                    ..Look::PLAIN
                };
                part.cut = Some(Cut {
                    look,
                    opened: look,
                    always_fades: true,
                    ..Cut::plain(label.picture.0, lies, 0.0)
                });
            }
        }
        parts
    }

    fn window_of(&self, part: Part) -> Option<WindowId> {
        if let Part::Window(id) = part {
            return Some(id);
        }
        match self.shell.windows.owner(part)? {
            Owner::Window(id) => Some(id),
            Owner::Panel(_) => None,
        }
    }

    pub(super) fn slid(&self, part: Part) -> Option<Slid> {
        self.window_of(part).and_then(|id| self.motions.slid(id))
    }

    pub(super) fn carried(
        &self,
        drawn: &bach_model::Drawn,
        corner: At,
        slid: Option<Slid>,
    ) -> Option<Carried> {
        let carried = self.glided(drawn, corner);
        let Some(slid) = slid else {
            return carried;
        };
        if slid.zoomed.is_some() {
            return carried.map(|carried| Carried {
                before: None,
                ..carried
            });
        }
        let at = At::from((drawn.at.x, drawn.at.y)) - corner;
        let stands = Rectangle::new(at.to_f64(), length(drawn.size));
        let mut carried = carried.unwrap_or(Carried {
            from: stands,
            to: stands,
            moves: true,
            grows: None,
            before: None,
        });
        carried.to.loc.y += slid.down;
        carried.moves = true;
        Some(carried)
    }

    fn glided(&self, drawn: &bach_model::Drawn, corner: At) -> Option<Carried> {
        let id = self.window_of(drawn.part)?;
        if drawn.part == Part::Window(id) {
            let carried = self.motions.carried(id, drawn.at, drawn.size)?;
            return Some(Carried {
                from: framed(carried.from, corner),
                to: framed(carried.to, corner),
                moves: carried.moves,
                grows: carried.grows,
                before: carried.before,
            });
        }
        let window = self.shell.windows.window_drawn(id)?;
        let carried = self.motions.carried(id, window.at, window.size)?;
        let from = Rectangle::new(At::from((drawn.at.x, drawn.at.y)) - corner, (1, 1).into());
        let from = from.to_f64();
        let by = (carried.to.x - carried.from.x, carried.to.y - carried.from.y);
        let to = Rectangle::new(from.loc + smithay::utils::Point::from(by), from.size);
        Some(Carried {
            from,
            to,
            moves: carried.moves && by != (0.0, 0.0),
            grows: None,
            before: None,
        })
    }

    fn asked(
        &self,
        who: (Part, By),
        surface: &WlSurface,
        parts: &[Picture],
        cut: Option<Cut>,
        frame: Option<Rectangle<i32, Logical>>,
    ) -> Vec<Picture> {
        let Some(own) = parts.iter().find(|part| part.surface() == Some(surface)) else {
            return Vec::new();
        };
        let whole = own.bounds();
        let within = frame.map_or(whole, Rectangle::to_f64);
        let Some(behind) = self.behind_apps(who, whole, within) else {
            return Vec::new();
        };
        asked::blurs(surface, behind.whole.to_i32_round())
            .into_iter()
            .filter_map(|part| part.to_f64().intersection(within))
            .map(|part| beside(cut, part, Source::Backdrop(behind)))
            .collect()
    }

    fn behind_apps(
        &self,
        (who, by): (Part, By),
        whole: Rectangle<f64, Logical>,
        within: Rectangle<f64, Logical>,
    ) -> Option<Behind> {
        let size = self.blur_for_apps();
        let size = size.filter(|_| self.effects)?;
        Some(Behind {
            who: Some(who),
            by,
            size: f64::from(size),
            real: self.shell.windows.apps_real_blur() && self.blurs_real(),
            whole,
            within,
            card: None,
        })
    }

    pub(super) fn blurs_real(&self) -> bool {
        self.effects && !(self.captures_a_screen() && self.shows_unseen())
    }

    fn is_unseen(&self, part: Part) -> bool {
        let windows = &self.shell.windows;
        matches!(windows.owner(part), Some(Owner::Window(id)) if windows.unseen(id))
    }

    fn is_wallpaper(&self, part: Part) -> bool {
        let Part::Panel(id) = part else {
            return false;
        };
        let mut panels = self.shell.windows.panels().iter();
        panels.any(|panel| panel.id == id && panel.wish.layer == bach_model::Layer::Background)
    }

    fn lies_over_windows(&self, part: Part) -> bool {
        let windows = &self.shell.windows;
        let id = match part {
            Part::Panel(id) => Some(id),
            _ => match windows.owner(part) {
                Some(Owner::Panel(id)) => Some(id),
                _ => None,
            },
        };
        let mut panels = windows.panels().iter();
        id.is_some_and(|id| {
            panels.any(|panel| panel.id == id && panel.wish.layer >= bach_model::Layer::Top)
        })
    }

    fn covers_a_screen(&self, at: Point, size: bach_model::Size, only: Option<PlaceId>) -> bool {
        let whole = |spot: &bach_model::Spot| {
            only.is_none_or(|only| only == spot.place)
                && spot.at == at
                && size.width >= spot.size.width
                && size.height >= spot.size.height
        };
        self.shell.windows.lit().iter().any(whole)
    }

    pub(super) fn tree(
        &self,
        surface: &WlSurface,
        origin: At,
        counted: bool,
        pictures: &mut Vec<Picture>,
    ) {
        let shown = &self.shown;
        let given = &self.given;
        with_surface_tree_upward(
            surface,
            origin,
            |surface, states, origin| match shown.on(&surface.id()) {
                Some(_) => TraversalAction::DoChildren(*origin + placed(states)),
                None => TraversalAction::SkipChildren,
            },
            |surface, states, origin| {
                let Some(buffer) = shown.on(&surface.id()) else {
                    return;
                };
                let Some(size) = buffer_dimensions(buffer) else {
                    return;
                };
                let fitted = fitted(states, size);
                let at = *origin + placed(states);
                let gifts = given.get(&surface.id());
                pictures.push(Picture {
                    source: Source::Surface(surface.clone(), buffer.clone()),
                    wallpaper: false,
                    capture: Capture::Shown,
                    opaque: Vec::new(),
                    at,
                    nudge: smithay::utils::Point::default(),
                    exact: None,
                    stretched: None,
                    moves: false,
                    size: fitted.size.to_f64(),
                    part: fitted.part,
                    cut: None,
                    last: None,
                    sheet: None,
                    clip: None,
                    share: 1.0,
                    turn: fitted.turn,
                    given: gifts.map_or(0, |gifts| gifts.last),
                    changes: gifts.map_or_else(Arc::default, |gifts| gifts.changes.clone()),
                    counted,
                });
            },
            |_, _, _| true,
        );
    }
}

impl Picture {
    #[cfg(test)]
    pub(super) fn is_a_backdrop(&self) -> bool {
        matches!(self.source, Source::Backdrop(behind) if behind.by != By::Overruled)
    }

    pub(super) fn counted_surface(&self) -> Option<&WlSurface> {
        match &self.source {
            Source::Surface(surface, _) if self.counted => Some(surface),
            _ => None,
        }
    }

    pub(super) fn card(&self) -> Option<&Dmabuf> {
        match &self.source {
            Source::Surface(_, buffer) => get_dmabuf(buffer).ok(),
            Source::Arrow(_)
            | Source::Border(_)
            | Source::Halo(_)
            | Source::Backdrop(_)
            | Source::Closed(_)
            | Source::Beneath(..)
            | Source::Old(..)
            | Source::Shade(_) => None,
        }
    }

    #[cfg(test)]
    pub(super) fn is_cut_to(&mut self, sheet: Rectangle<f64, Logical>) {
        self.sheet = Some(Sheet::Screen(sheet));
    }

    #[cfg(test)]
    pub(super) fn exact(&self) -> Option<Rectangle<f64, Logical>> {
        self.exact
    }

    pub(super) fn lies_on(&self, onto: &Onto) -> bool {
        let placed = outlined(self, Paint::Texture(()));
        placed.stands(&placed.clipped(onto)).is_some()
    }

    pub(super) fn surface(&self) -> Option<&WlSurface> {
        match &self.source {
            Source::Surface(surface, _) => Some(surface),
            Source::Arrow(_)
            | Source::Border(_)
            | Source::Halo(_)
            | Source::Backdrop(_)
            | Source::Closed(_)
            | Source::Beneath(..)
            | Source::Old(..)
            | Source::Shade(_) => None,
        }
    }

    fn gives(&self) -> Option<Seen> {
        let surface = self.surface()?;
        let given = Given {
            key: Key::Surface(surface.id()),
            given: self.given,
            part: self.part,
        };
        Some(Seen::new(given, self.turn, self.size))
    }

    pub(super) fn is_the_pointer(&mut self) {
        self.capture = Capture::Pointer;
    }

    pub(super) fn is_never_captured(&mut self) {
        self.capture = Capture::Never;
    }

    pub(super) fn nudged(&mut self, by: smithay::utils::Point<f64, Logical>) {
        self.nudge = by;
    }

    fn carried(&mut self, carried: &Carried) {
        if let Some(resized) = carried.resized() {
            resized.places(self);
            self.moves = carried.moves;
            return;
        }
        let was = self.bounds();
        let bounds = carried.takes(was);
        self.exact = Some(bounds);
        self.moves = carried.moves;
        if carried.from.size != carried.to.size {
            self.stretched = Some(carried.to);
            for part in &mut self.opaque {
                *part = within(*part, was.size, bounds.size);
            }
            self.opaque.retain(|part| !part.is_empty());
        }
        if let Source::Backdrop(behind) = &mut self.source {
            behind.whole = carried.takes(behind.whole);
            behind.within = carried.takes(behind.within);
        }
    }

    fn shrinks(&mut self, by: &Carried, own: Rectangle<f64, Logical>, lit: bool) {
        let share = by.to.size.w / by.from.size.w.max(1.0);
        let was = self.bounds();
        let mut bounds = by.takes(was);
        for part in &mut self.opaque {
            *part = within(*part, was.size, bounds.size);
        }
        self.opaque.retain(|part| !part.is_empty());
        self.stretched = Some(by.takes(self.stretched.unwrap_or(own)));
        self.clip = self.clip.map(|clip| clip.carried(by));
        if let Some(cut) = &mut self.cut {
            cut.window = by.takes(cut.window);
            cut.radius *= share;
        }
        match (&mut self.source, &self.cut) {
            (Source::Border(edge), Some(cut)) => {
                edge.shrinks(share, lit);
                bounds = grown(cut.window, edge.width);
            }
            (Source::Halo(around), Some(cut)) => {
                if let Some(edge) = &mut around.edge {
                    edge.shrinks(share, lit);
                }
                around.shadow.size *= share;
                around.by = (around.by.0 * share, around.by.1 * share);
                around.glow.size *= share;
                bounds = around.reaches(cut.window);
            }
            (Source::Backdrop(behind), _) => {
                behind.whole = by.takes(behind.whole);
                behind.within = by.takes(behind.within);
                behind.real = false;
                behind.card = Some(by.to);
            }
            _ => {}
        }
        self.exact = Some(bounds);
        self.moves |= by.moves;
    }

    pub(super) fn bounds(&self) -> Rectangle<f64, Logical> {
        self.exact
            .unwrap_or_else(|| Rectangle::new(self.at.to_f64() + self.nudge, self.size))
    }

    pub(super) fn arrow(arrow: Arc<Arrow>, exact: Rectangle<f64, Logical>) -> Picture {
        Picture {
            source: Source::Arrow(arrow),
            at: exact.loc.to_i32_floor(),
            nudge: smithay::utils::Point::default(),
            exact: Some(exact),
            stretched: None,
            moves: false,
            size: exact.size,
            part: None,
            cut: None,
            last: None,
            sheet: None,
            clip: None,
            share: 1.0,
            turn: Transform::Normal,
            given: 0,
            changes: Arc::default(),
            counted: false,
            wallpaper: false,
            capture: Capture::Pointer,
            opaque: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Carried {
    from: Rectangle<f64, Logical>,
    to: Rectangle<f64, Logical>,
    moves: bool,
    grows: Option<f64>,
    before: Option<bach_model::Old>,
}

impl Sheet {
    fn of(slid: &Slid, corner: At) -> Option<Sheet> {
        let area = slid.sheet?;
        let shows = framed(area, corner);
        let card = slid.zoomed.is_some_and(|zoomed| zoomed.from != area);
        Some(if card {
            Sheet::Card(shows)
        } else {
            Sheet::Screen(shows)
        })
    }
}

impl Carried {
    pub(super) fn by(zoomed: &Zoomed, corner: At) -> Carried {
        Carried {
            from: framed(zoomed.from, corner),
            to: framed(zoomed.to, corner),
            moves: zoomed.moves,
            grows: None,
            before: None,
        }
    }

    pub(super) fn takes(&self, area: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        let across = self.to.size.w / self.from.size.w.max(1.0);
        let down = self.to.size.h / self.from.size.h.max(1.0);
        let off = area.loc - self.from.loc;
        Rectangle::new(
            self.to.loc + smithay::utils::Point::from((off.x * across, off.y * down)),
            (area.size.w * across, area.size.h * down).into(),
        )
    }
}

fn within(
    part: Rectangle<i32, Logical>,
    was: Size<f64, Logical>,
    now: Size<f64, Logical>,
) -> Rectangle<i32, Logical> {
    let along = |from: i32, long: i32, was: f64, now: f64| {
        let end = from.saturating_add(long);
        let first = (f64::from(from) / was.max(1.0) * now).ceil();
        let last = if f64::from(end) >= was {
            now.ceil()
        } else {
            (f64::from(end) / was * now).floor()
        };
        (first as i32, (last - first).max(0.0) as i32)
    };
    let (x, w) = along(part.loc.x, part.size.w, was.w, now.w);
    let (y, h) = along(part.loc.y, part.size.h, was.h, now.h);
    Rectangle::new((x, y).into(), (w, h).into())
}

pub(super) fn framed(frame: bach_model::Frame, corner: At) -> Rectangle<f64, Logical> {
    let at = smithay::utils::Point::from((frame.x, frame.y));
    Rectangle::new(at - corner.to_f64(), (frame.width, frame.height).into())
}

impl Edge {
    fn shrinks(&mut self, share: f64, lit: bool) {
        if !lit {
            self.width *= share;
        }
    }
}

impl Around {
    fn reaches(&self, window: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        let body = grown(window, self.edge.map_or(0.0, |edge| edge.width));
        let mut exact = grown(body, self.shadow.size);
        exact.loc += smithay::utils::Point::from(self.by);
        exact.merge(grown(body, self.glow.size))
    }

    fn is_dark(&self) -> bool {
        [self.shadow, self.glow]
            .iter()
            .all(|fade| fade.size <= 0.0 || fade.color.a() <= 0.0)
    }
}

impl Cut {
    fn plain(of: u64, window: Rectangle<f64, Logical>, radius: f64) -> Cut {
        Cut {
            of: WindowId(u64::MAX.wrapping_sub(of)),
            window,
            natural: window.size,
            radius,
            look: Look::PLAIN,
            opened: Look::PLAIN,
            come: 1.0,
            always_fades: false,
        }
    }

    fn shapes(&self) -> bool {
        self.radius > 0.0 || self.look != Look::PLAIN
    }
}

fn say_opaque(parts: &mut [Picture]) {
    let mut room = PARTS;
    for picture in parts {
        picture.opaque = opaque(picture, &mut room);
    }
}

fn opaque(picture: &Picture, room: &mut usize) -> Vec<Rectangle<i32, Logical>> {
    let Source::Surface(surface, buffer) = &picture.source else {
        return Vec::new();
    };
    let whole = Rectangle::from_size(picture.size.to_i32_ceil());
    let mut takes = |parts: usize| {
        let left = room.checked_sub(parts);
        *room = left.unwrap_or(*room);
        left.is_some()
    };
    if buffer_has_alpha(buffer) == Some(false) {
        return if takes(1) { vec![whole] } else { Vec::new() };
    }
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let region = cached.current().opaque_region.as_ref();
        region
            .filter(|region| takes(region.rects.len()))
            .map(|region| pieces(region, whole))
            .unwrap_or_default()
    })
}

fn length(size: bach_model::Size) -> Size<f64, Logical> {
    Size::from((f64::from(size.width), f64::from(size.height)))
}

fn bordered(cut: Cut, edge: Edge) -> Picture {
    beside(
        Some(cut),
        grown(cut.window, edge.width),
        Source::Border(edge),
    )
}

fn marked(
    id: WindowId,
    mark: Mark,
    zoomed: &Carried,
    share: f64,
    sheet: Option<Sheet>,
) -> [Picture; 2] {
    let at = At::from((mark.at.x, mark.at.y)).to_f64() + zoomed.from.loc;
    let size = (f64::from(mark.width), f64::from(mark.height));
    let within = zoomed.takes(Rectangle::new(at, size.into()));
    let round = MARK_CORNERS.min(within.size.w.min(within.size.h) / 2.0);
    let color = premultiplied(mark.color);
    let frame = Edge {
        width: MARK_FRAME,
        colors: [shaded(color, share); 2],
        angle: 0.0,
    };
    let inside = beside(None, within, Source::Shade(shaded(color, share / 2.0)));
    let frame = bordered(Cut::plain(MARKS.wrapping_add(id.0), within, round), frame);
    [inside, frame].map(|mut picture| {
        picture.moves = zoomed.moves;
        picture.sheet = sheet;
        picture
    })
}

fn shaded(color: [f64; 4], share: f64) -> Color32F {
    let [red, green, blue, alpha] = color.map(|channel| (channel * share) as f32);
    Color32F::new(red, green, blue, alpha)
}

fn solid(halo: Halo) -> Halo {
    Halo {
        color: halo.color | 0xff00_0000,
        ..halo
    }
}

fn softened(
    cut: Cut,
    edge: Option<Edge>,
    shadow: Option<Halo>,
    (glow, bright): (Option<Halo>, f64),
) -> Picture {
    let fade = |share: f64| {
        move |halo: Halo| Fade {
            size: f64::from(halo.size),
            color: shaded(premultiplied(halo.color), share),
        }
    };
    let around = Around {
        edge,
        shadow: shadow.map_or(Fade::NONE, fade(1.0)),
        by: shadow.map_or((0.0, 0.0), |halo| (f64::from(halo.x), f64::from(halo.y))),
        glow: glow.map_or(Fade::NONE, fade(bright)),
    };
    beside(Some(cut), around.reaches(cut.window), Source::Halo(around))
}

fn grown(area: Rectangle<f64, Logical>, by: f64) -> Rectangle<f64, Logical> {
    Rectangle::new(
        (area.loc.x - by, area.loc.y - by).into(),
        (area.size.w + 2.0 * by, area.size.h + 2.0 * by).into(),
    )
}

fn beside(cut: Option<Cut>, exact: Rectangle<f64, Logical>, source: Source) -> Picture {
    Picture {
        source,
        at: exact.loc.to_i32_floor(),
        nudge: smithay::utils::Point::default(),
        exact: Some(exact),
        stretched: None,
        moves: false,
        size: exact.size,
        part: None,
        cut,
        last: None,
        sheet: None,
        clip: None,
        share: 1.0,
        turn: Transform::Normal,
        given: 0,
        changes: Arc::default(),
        counted: false,
        wallpaper: false,
        capture: Capture::Shown,
        opaque: Vec::new(),
    }
}

fn placed(states: &SurfaceData) -> At {
    if states.role != Some(SUBSURFACE_ROLE) {
        return At::default();
    }
    let mut cached = states.cached_state.get::<SubsurfaceCachedState>();
    cached.current().location
}

pub fn imported<R>(
    renderer: &mut R,
    pictures: &[Picture],
    textures: &mut Textures<R::TextureId>,
    onto: &Onto,
) -> (Vec<Imported<R::TextureId>>, Option<String>)
where
    R: Edges,
    R::Error: Display,
    R::TextureId: Clone,
{
    let made = imported_beside(renderer, pictures, &Elsewhere::default(), textures, onto);
    (made.ready, made.left_out)
}

pub struct Readied<T> {
    pub ready: Vec<Imported<T>>,
    pub left_out: Option<String>,
    pub only: Option<Rectangle<i32, Physical>>,
    pub complete: bool,
}

impl<T> Readied<T> {
    pub fn nothing() -> Readied<T> {
        Readied {
            ready: Vec::new(),
            left_out: None,
            only: None,
            complete: true,
        }
    }
}

pub fn imported_beside<R>(
    renderer: &mut R,
    pictures: &[Picture],
    elsewhere: &Elsewhere,
    textures: &mut Textures<R::TextureId>,
    onto: &Onto,
) -> Readied<R::TextureId>
where
    R: Edges,
    R::Error: Display,
    R::TextureId: Clone,
{
    let made = readied(renderer, pictures, elsewhere, textures, onto);
    if made.complete || made.only.is_none() {
        return made;
    }
    let read = made.ready.iter().any(Imported::was_read);
    let mut whole = readied(renderer, pictures, elsewhere, textures, &onto.everywhere());
    if let Some(first) = whole.ready.first_mut() {
        first.copied |= read;
    }
    whole
}

fn readied<R>(
    renderer: &mut R,
    pictures: &[Picture],
    elsewhere: &Elsewhere,
    textures: &mut Textures<R::TextureId>,
    onto: &Onto,
) -> Readied<R::TextureId>
where
    R: Edges,
    R::Error: Display,
    R::TextureId: Clone,
{
    let mut complete = true;
    let mut ready = Vec::with_capacity(pictures.len());
    let mut kept = HashMap::with_capacity(pictures.len());
    let mut failed = None;
    if !textures.left.is_empty() {
        let closed = pictures.iter().filter_map(|picture| match &picture.source {
            Source::Closed(closed) => Some(closed.of),
            _ => None,
        });
        let closed: Vec<WindowId> = closed.collect();
        let away = &elsewhere.windows;
        textures
            .left
            .retain(|of, _| closed.contains(of) || away.contains(of));
    }
    let whole_screen = onto.everywhere();
    let mut room = textures.room();
    let away = |of: &WindowId, _: &mut Left<R::TextureId>| elsewhere.windows.contains(of);
    let mut left: BTreeMap<_, _> = textures.left.extract_if(.., away).collect();
    for picture in pictures {
        let key = match &picture.source {
            Source::Surface(surface, _) => Key::Surface(surface.id()),
            Source::Arrow(arrow) => Key::Arrow(arrow.id),
            Source::Border(edge) => {
                ready.push(placed_at(picture, Paint::Border(*edge)));
                continue;
            }
            Source::Backdrop(behind) => {
                if renderer.smears() {
                    ready.push(placed_at(picture, Paint::Backdrop(*behind)));
                }
                continue;
            }
            Source::Closed(closed) => {
                if let Some(one) = textures.left.remove(&closed.of)
                    && one.has_gone()
                {
                    ready.extend(one.shows(closed));
                    left.insert(closed.of, one);
                }
                continue;
            }
            Source::Beneath(of, behind) => {
                if let Some(before) = textures.before.get(of).filter(|_| renderer.smears()) {
                    ready.extend(before.blurs(picture, *behind));
                }
                continue;
            }
            Source::Old(of, live) => {
                let before = textures.before.get(of);
                let mixes = |before: &&Before<_>| {
                    picture.share >= 1.0 || (before.covers && renderer.cuts())
                };
                if let Some(before) = before.filter(mixes) {
                    ready.push(before.placed(picture, live, onto));
                }
                continue;
            }
            Source::Shade(color) => {
                ready.push(placed_at(picture, Paint::Shade(*color)));
                continue;
            }
            Source::Halo(around) => {
                if renderer.cuts() {
                    ready.push(placed_at(picture, Paint::Halo(*around)));
                }
                continue;
            }
        };
        let mut now = match textures.kept.remove(&key).or_else(|| kept.remove(&key)) {
            Some(earlier) if earlier.given == picture.given => earlier,
            earlier => {
                room = room.saturating_sub(earlier.as_ref().map_or(0, Kept::room));
                let begun = Instant::now();
                let loaded = loaded(renderer, picture, earlier);
                if matches!(picture.source, Source::Surface(..)) && picture.card().is_none() {
                    textures.loading += begun.elapsed();
                    if let Ok((_, bytes)) = &loaded {
                        textures.loaded.picture(*bytes);
                    }
                }
                let loaded = loaded.map_err(|error| failed.get_or_insert(error));
                Kept {
                    given: picture.given,
                    of: picture.card().map(|card| card.weak()),
                    texture: loaded.ok().map(|(texture, _)| texture),
                    lent: false,
                    edged: None,
                }
            }
        };
        if let Some(texture) = &now.texture {
            let mut placed = placed_at(picture, Paint::Texture(texture.clone()));
            let whole = Rectangle::from_size(texture.size()).to_f64();
            let part = picture.part.unwrap_or(whole);
            let seen = placed.clipped(&whole_screen).drawn(placed.pixels(onto));
            if seen.is_some() && needs_an_edge::<R>(picture, part, onto) {
                let texels = around(part);
                if now.edged.as_ref().is_none_or(|(of, _)| *of != texels) {
                    room = room.saturating_sub(now.room());
                    now.edged = None;
                    let fits = room.saturating_add(room_for(texels)) <= textures.most;
                    let mut read = false;
                    now.edged =
                        fits.then(|| (texels, renderer.edged(texture, texels, &mut read).ok()));
                    placed.copied = read && placed.card;
                    room = room.saturating_add(now.room());
                }
                if let Some((of, Some(edged))) = &now.edged {
                    let inside =
                        part.loc - of.loc.to_f64() + smithay::utils::Point::from((1.0, 1.0));
                    placed.paint = Paint::Texture(edged.clone());
                    placed.card = false;
                    placed.room = room_for(*of);
                    placed.part = Some(Rectangle::new(inside, part.size));
                } else {
                    placed.opaque.clear();
                    complete = false;
                }
            }
            placed.from = Some(Given {
                key: key.clone(),
                given: picture.given,
                part: picture.part,
            });
            ready.push(placed);
        } else {
            complete = false;
        }
        kept.insert(key, now);
    }
    let others = textures.kept.drain();
    kept.extend(others.filter(|(key, kept)| elsewhere.shows(key, kept)));
    textures.kept = kept;
    for picture in &ready {
        if let Some(last) = picture.last {
            let one = left.entry(last.of).or_insert_with(|| Left::of(last));
            one.keeps(picture);
        }
    }
    textures.left = left;
    ready.retain(|picture| !picture.is_overruled());
    let mut only = onto.only.filter(|_| complete);
    if renderer.cuts() {
        ready.retain(|picture| !matches!(&picture.paint, Paint::Halo(around) if around.is_dark()));
        ready.retain(|picture| {
            picture.sheet.is_none() || picture.clipped(&whole_screen).shows_any()
        });
        drop_hidden(&mut ready, &whole_screen);
        complete &= looks_through(&mut ready, textures.real_blurs, &whole_screen);
        let blurs = &mut textures.blurs;
        let (made, all) = blurred_wallpapers(renderer, &mut ready, blurs, &whole_screen);
        complete &= all;
        only = only
            .filter(|_| complete && room_to_join(&ready, &whole_screen) <= textures.corners.most());
        let onto = Onto { only, ..*onto };
        backdrops(&mut ready, &made, &onto);
        complete &= joins(renderer, &mut ready, textures, &onto);
    }
    Readied {
        ready,
        left_out: failed,
        only,
        complete,
    }
}

type Smeared<T> = (f64, Blurred<T>);

fn blurred_wallpapers<R>(
    renderer: &mut R,
    ready: &mut [Imported<R::TextureId>],
    blurs: &mut Blurs<R::TextureId>,
    whole_screen: &Onto,
) -> (Vec<Smeared<R::TextureId>>, bool)
where
    R: Edges,
    R::TextureId: Clone,
{
    blurs.next_draw();
    let mut wanted = Vec::new();
    for picture in ready.iter() {
        if let Paint::Backdrop(behind) = picture.paint
            && picture.lies_behind(&behind, whole_screen).is_some()
            && !wanted.contains(&behind.size)
        {
            wanted.push(behind.size);
        }
    }
    let mut made = Vec::with_capacity(wanted.len());
    let (mut read, mut all) = (false, true);
    if !wanted.is_empty() {
        let pieces = ready.iter().filter(|picture| picture.wallpaper);
        let pieces = pieces
            .filter_map(|picture| Some((picture.from.clone()?, picture.piece(whole_screen)?)));
        let mut wallpaper = Wallpaper::of(pieces, whole_screen.shown());
        for size in wanted {
            let blurred = blurs.of(renderer, &mut wallpaper, size * whole_screen.scale);
            all &= blurred.is_some() || wallpaper.is_empty();
            made.extend(blurred.map(|blurred| (size, blurred)));
        }
        read = wallpaper.read;
    }
    if read && let Some(wallpaper) = ready.iter_mut().find(|picture| picture.wallpaper) {
        wallpaper.copied = true;
    }
    (made, all)
}

fn backdrops<T: Texture + Clone>(ready: &mut Vec<Imported<T>>, made: &[Smeared<T>], onto: &Onto) {
    ready.retain_mut(|picture| {
        let Paint::Backdrop(behind) = picture.paint else {
            return true;
        };
        let made = made.iter().find(|(made, _)| *made == behind.size);
        let dst = picture.lies_behind(&behind, onto);
        let Some(((_, blurred), dst)) = made.zip(dst) else {
            return false;
        };
        let card = behind.card.map(|card| onto.laid(onto.sized(card)));
        picture.shows_behind(blurred, dst, card);
        true
    });
}

fn drop_hidden<T: Texture + Clone>(ready: &mut Vec<Imported<T>>, onto: &Onto) {
    let mut hidden = vec![false; ready.len()];
    let mut own = 0..0;
    let mut over = None;
    for (at, (picture, hidden)) in ready.iter().zip(&mut hidden).enumerate().rev() {
        let Paint::Backdrop(behind) = &picture.paint else {
            let end = if own.start == at + 1 && picture.is_a_picture() {
                own.end
            } else {
                at + usize::from(picture.is_a_picture())
            };
            own = at..end;
            over = None;
            continue;
        };
        let over = over.get_or_insert_with(|| {
            let own = ready.get(own.clone()).unwrap_or_default();
            covers(own, onto)
        });
        let area = picture.lies_behind(behind, onto);
        *hidden = area.is_none_or(|area| hides(area, over));
    }
    let mut hidden = hidden.into_iter();
    ready.retain(|_| !hidden.next().unwrap_or(false));
}

fn room_to_join<T: Texture + Clone>(ready: &[Imported<T>], onto: &Onto) -> u64 {
    let of = |picture: &Imported<T>| {
        let seen = picture.is_a_picture() || matches!(picture.paint, Paint::Backdrop(_));
        picture.cut.filter(|_| seen).map(|cut| cut.of)
    };
    let windows = ready.chunk_by(|one, next| of(one) == of(next));
    let rooms = windows.map(|window| {
        let first = window.first().filter(|first| of(first).is_some());
        let Some((first, cut)) = first.and_then(|first| Some((first, first.cut?))) else {
            return 0;
        };
        let onto = first.clipped(onto);
        let own = window
            .iter()
            .filter(|picture| matches!(picture.paint, Paint::Texture(_)))
            .filter_map(|picture| Some(picture.stands(&onto)?.0));
        let own: Vec<Rectangle<i32, Physical>> = own.collect();
        let round = (cut.radius > 0.0).then(|| onto.rounded(&cut));
        let joins = cut.look.opacity < 1.0 && own.len() > 1;
        let whole = match &round {
            Some(round) => Some(round.area),
            None => own.into_iter().reduce(Rectangle::merge),
        };
        let whole = whole.filter(|_| joins);
        let whole = whole.and_then(|area| area.intersection(onto.shown()));
        let corners = round.iter().flat_map(Round::corners);
        let corners = corners.filter(|area| onto.within(*area, *area).is_some());
        let areas = whole.into_iter().chain(corners);
        areas.map(|area| pixels(area.size)).sum::<u64>()
    });
    rooms.sum()
}

fn joins<R>(
    renderer: &mut R,
    ready: &mut Vec<Imported<R::TextureId>>,
    textures: &mut Textures<R::TextureId>,
    onto: &Onto,
) -> bool
where
    R: Edges,
    R::TextureId: Clone,
{
    let spares = &mut textures.corners;
    spares.next_draw();
    let mut panes = Panes::of(&mut textures.canvases, onto);
    let mut done = Vec::with_capacity(ready.len());
    let mut pictures = std::mem::take(ready).into_iter().peekable();
    while let Some(first) = pictures.next() {
        let Some(first) = panes.cleared(renderer, first, &done, onto) else {
            continue;
        };
        let sheet = first.sheet;
        let cut_off = first.clipped(onto);
        let Some(cut) = first.cut.filter(|_| first.is_a_picture()) else {
            done.push(first);
            continue;
        };
        let mut window = vec![first];
        while let Some(next) = pictures
            .next_if(|next| next.is_a_picture() && next.cut.is_some_and(|other| other.of == cut.of))
        {
            window.extend(panes.cleared(renderer, next, &done, onto));
        }
        let behind = window.iter().take_while(|picture| picture.backdrop).count();
        let once = behind > 0 && cut.opened == Look::PLAIN;
        let mut whole = once
            .then(|| joined_opening(renderer, &mut window, &cut, spares, &cut_off))
            .flatten();
        if whole.is_none() {
            let own = window.get_mut(behind..).unwrap_or_default();
            let plain = |_: &Imported<R::TextureId>| Look::PLAIN;
            if let Some(own) =
                joined_whole(renderer, own, (&cut, cut.look), plain, spares, &cut_off)
            {
                done.extend(window.drain(behind..));
                window.push(own);
            }
            if behind > 0 && !once {
                whole = joined_opening(renderer, &mut window, &cut, spares, &cut_off);
            }
        }
        if let Some(whole) = whole {
            done.append(&mut window);
            window.push(whole);
        }
        let corners = if cut.radius > 0.0 {
            joined_corners(renderer, &mut window, &cut, spares, &cut_off)
        } else {
            Vec::new()
        };
        done.append(&mut window);
        done.extend(
            corners
                .into_iter()
                .map(|corner| Imported { sheet, ..corner }),
        );
    }
    let (looked_through, read) = panes.ends();
    if let Some(first) = done.first_mut() {
        first.copied |= read;
    }
    *ready = done;
    looked_through && !spares.lacks()
}

fn joined_opening<R>(
    renderer: &mut R,
    window: &mut [Imported<R::TextureId>],
    cut: &Cut,
    spares: &mut Spares<R::TextureId>,
    onto: &Onto,
) -> Option<Imported<R::TextureId>>
where
    R: Edges,
    R::TextureId: Clone,
{
    let opened = |picture: &Imported<R::TextureId>| {
        if picture.backdrop {
            Look::PLAIN
        } else {
            cut.opened
        }
    };
    let come = Look {
        opacity: cut.come,
        ..Look::PLAIN
    };
    joined_whole(renderer, window, (cut, come), opened, spares, onto)
}

fn joined_whole<R>(
    renderer: &mut R,
    window: &mut [Imported<R::TextureId>],
    (cut, look): (&Cut, Look),
    alone: impl Fn(&Imported<R::TextureId>) -> Look,
    spares: &mut Spares<R::TextureId>,
    onto: &Onto,
) -> Option<Imported<R::TextureId>>
where
    R: Edges,
    R::TextureId: Clone,
{
    if look.opacity >= 1.0 || window.len() < 2 {
        return None;
    }
    let pieces: Vec<Option<Piece<R::TextureId>>> = window
        .iter()
        .map(|picture| {
            let alone = alone(picture);
            picture.piece(onto).map(|piece| Piece {
                look: Look {
                    opacity: alone.opacity * picture.weight,
                    ..alone
                },
                ..piece
            })
        })
        .collect();
    let area = if cut.radius > 0.0 {
        onto.rounded(cut).area
    } else {
        let drawn = pieces.iter().flatten().map(|piece| piece.dst);
        drawn.reduce(Rectangle::merge)?
    };
    let area = area.intersection(onto.shown())?;
    let seen: Vec<bool> = pieces
        .iter()
        .map(|piece| piece.as_ref().is_some_and(|piece| meets(piece.dst, area)))
        .collect();
    let holds = window.iter().zip(&pieces);
    let holds = holds.filter_map(|(picture, piece)| Some(picture.held(piece.as_ref()?.dst)));
    let holds: Vec<Held> = holds
        .flatten()
        .filter_map(|held| held.within(area))
        .collect();
    let mut pieces: Vec<Piece<R::TextureId>> = pieces.into_iter().flatten().collect();
    pieces.retain(|piece| meets(piece.dst, area));
    if pieces.len() < 2 {
        return None;
    }
    let mut read = false;
    let joined = joined_in(renderer, spares, &[area], &pieces, cut, &mut read);
    if let Some(first) = window.first_mut() {
        first.copied |= read;
    }
    let mut joined = joined?.pop()?;
    joined.look = look;
    joined.holds = holds;
    joined.capture = window.first().map_or(Capture::Shown, |first| first.capture);
    for (picture, seen) in window.iter_mut().zip(seen) {
        joined.backdrop |= seen && picture.backdrop;
        joined.real |= seen && picture.real;
        joined.moves |= seen && picture.moves;
        picture.share = Share::Joined { seen };
    }
    Some(joined)
}

fn joined_in<R>(
    renderer: &mut R,
    spares: &mut Spares<R::TextureId>,
    areas: &[Rectangle<i32, Physical>],
    pieces: &[Piece<R::TextureId>],
    cut: &Cut,
    read: &mut bool,
) -> Option<Vec<Imported<R::TextureId>>>
where
    R: Edges,
    R::TextureId: Clone,
{
    if !spares.has_room_for(areas) {
        spares.has_failed();
        return None;
    }
    let mut joined = Vec::with_capacity(areas.len());
    for area in areas {
        let spare = spares.takes(area.size);
        let Ok(texture) = renderer.joined(spare, *area, pieces, read) else {
            spares.has_failed();
            return None;
        };
        spares.keeps(texture.clone(), area.size);
        joined.push(Imported {
            paint: Paint::Texture(texture),
            at: cut.window.loc,
            size: cut.window.size,
            part: None,
            stretched: None,
            spans: None,
            moves: false,
            fixed: Some(*area),
            cut: Some(*cut),
            last: None,
            sheet: None,
            clip: None,
            weight: 1.0,
            old: None,
            room: 0,
            look: Look::PLAIN,
            share: Share::Whole,
            turn: Transform::Normal,
            counted: false,
            card: false,
            copied: false,
            backdrop: false,
            real: false,
            wallpaper: false,
            capture: Capture::Shown,
            from: None,
            opaque: Vec::new(),
            holds: Vec::new(),
        });
    }
    Some(joined)
}

fn joined_corners<R>(
    renderer: &mut R,
    window: &mut [Imported<R::TextureId>],
    cut: &Cut,
    spares: &mut Spares<R::TextureId>,
    onto: &Onto,
) -> Vec<Imported<R::TextureId>>
where
    R: Edges,
    R::TextureId: Clone,
{
    let round = onto.rounded(cut);
    let areas: Vec<Rectangle<i32, Physical>> = round
        .corners()
        .into_iter()
        .filter(|area| onto.within(*area, *area).is_some())
        .collect();
    let mut pieces = Vec::with_capacity(window.len());
    let mut backdrops: Vec<(Rectangle<i32, Physical>, bool)> = Vec::new();
    let mut moving = Vec::new();
    let mut holds: Vec<Held> = Vec::new();
    for picture in window.iter_mut() {
        let piece = picture.piece(onto);
        let piece = piece.filter(|piece| areas.iter().any(|area| meets(piece.dst, *area)));
        if picture.backdrop {
            backdrops.extend(piece.as_ref().map(|piece| (piece.dst, picture.real)));
        }
        let corner = piece.is_some();
        moving.extend(
            piece
                .as_ref()
                .filter(|_| picture.moves)
                .map(|piece| piece.dst),
        );
        picture.share = Share::Middle { corner };
        let reaches = piece.as_ref().map(|piece| piece.dst);
        holds.extend(reaches.into_iter().flat_map(|dst| picture.held(dst)));
        pieces.extend(piece);
    }
    let seen = round.area.intersection(onto.shown());
    if let [only] = pieces.as_slice()
        && seen.is_some_and(|seen| only.dst.contains_rect(seen))
    {
        let mut reaching = window
            .iter_mut()
            .filter(|picture| picture.share == Share::Middle { corner: true });
        if let Some(only) = reaching.next() {
            only.share = Share::Whole;
        }
        return Vec::new();
    }
    let mut read = false;
    let corners = joined_in(renderer, spares, &areas, &pieces, cut, &mut read);
    if let Some(first) = window.first_mut() {
        first.copied |= read;
    }
    let Some(mut corners) = corners else {
        each_by_itself(window);
        return Vec::new();
    };
    let capture = window.first().map_or(Capture::Shown, |first| first.capture);
    for (corner, area) in corners.iter_mut().zip(&areas) {
        corner.capture = capture;
        corner.moves = moving.iter().any(|dst| meets(*dst, *area));
        corner.holds = holds.iter().filter_map(|held| held.within(*area)).collect();
        for (_, real) in backdrops.iter().filter(|(dst, _)| meets(*dst, *area)) {
            corner.backdrop = true;
            corner.real |= real;
        }
    }
    corners
}

fn each_by_itself<T>(window: &mut [Imported<T>]) {
    for picture in window {
        if picture.share == (Share::Middle { corner: true }) {
            picture.share = if picture.backdrop {
                Share::Middle { corner: false }
            } else {
                Share::Whole
            };
        }
    }
}

impl<T: Texture + Clone> Imported<T> {
    fn is_a_picture(&self) -> bool {
        matches!(self.paint, Paint::Texture(_) | Paint::Pane(_))
    }

    fn shows_behind(
        &mut self,
        blurred: &Blurred<T>,
        dst: Rectangle<i32, Physical>,
        card: Option<Rectangle<i32, Physical>>,
    ) {
        let Blurred { texture, over } = blurred;
        let over = card.filter(|card| !card.is_empty()).unwrap_or(*over);
        let whole = texture.size().to_f64();
        let across = whole.w / f64::from(over.size.w);
        let down = whole.h / f64::from(over.size.h);
        let from = (dst.loc - over.loc).to_f64();
        self.part = Some(Rectangle::new(
            (from.x * across, from.y * down).into(),
            (f64::from(dst.size.w) * across, f64::from(dst.size.h) * down).into(),
        ));
        self.paint = Paint::Texture(texture.clone());
        self.fixed = Some(dst);
        self.look = Look {
            opacity: self.cut.map_or(1.0, |cut| cut.come),
            ..Look::PLAIN
        };
        self.backdrop = true;
    }

    fn piece(&self, onto: &Onto) -> Option<Piece<T>> {
        let Paint::Texture(texture) = &self.paint else {
            return None;
        };
        let (dst, _) = self.stands(onto)?;
        Some(Piece {
            texture: texture.clone(),
            src: self.src(texture, onto),
            dst,
            turn: self.turned(onto),
            look: self.look,
            card: self.card,
        })
    }
}

impl<T> Imported<T> {
    fn is_overruled(&self) -> bool {
        matches!(self.paint, Paint::Backdrop(behind) if behind.by == By::Overruled)
    }

    fn pixels(&self, onto: &Onto) -> Pixels {
        self.kept_of(self.whole(onto), |area| onto.sized(area))
    }

    fn kept_of(&self, whole: Pixels, sized: impl Fn(Rectangle<f64, Logical>) -> Pixels) -> Pixels {
        let Some(clip) = self.clip else {
            return whole;
        };
        match &self.paint {
            Paint::Backdrop(behind) => clip.cuts_a_part(whole, behind.whole, sized),
            _ => clip.cuts(whole, sized),
        }
    }

    fn whole(&self, onto: &Onto) -> Pixels {
        let area = Rectangle::new(self.at, self.size);
        match &self.spans {
            Some(spans) => onto.spanned(spans),
            None => onto.stretched(area, self.stretched),
        }
    }

    fn clipped(&self, onto: &Onto) -> Onto {
        self.sheet.map_or(*onto, |sheet| onto.on(sheet))
    }

    fn lies_behind(&self, behind: &Behind, onto: &Onto) -> Option<Rectangle<i32, Physical>> {
        let frame = onto.seen(onto.sized(behind.within))?;
        let part = match self.stretched {
            Some(_) => onto.seen(self.pixels(onto))?,
            None => onto.parted(self.at, self.size, behind.whole)?,
        };
        part.intersection(frame)?
            .intersection(self.clipped(onto).shown())
    }

    fn stands(&self, onto: &Onto) -> Option<(Rectangle<i32, Physical>, Rectangle<i32, Physical>)> {
        match self.fixed {
            Some(area) => Some((area, onto.within(area, area)?)),
            None => onto.drawn(self.pixels(onto)),
        }
    }

    fn turned(&self, onto: &Onto) -> Transform {
        match self.fixed {
            Some(_) => Transform::Normal,
            None => combined(self.turn, onto.turned()),
        }
    }

    fn part(&self, texture: &impl Texture) -> Rectangle<f64, Buffer> {
        self.part
            .unwrap_or_else(|| Rectangle::from_size(texture.size()).to_f64())
    }

    fn src(&self, texture: &impl Texture, onto: &Onto) -> Rectangle<f64, Buffer> {
        let part = self.part(texture);
        if self.clip.is_none() || self.fixed.is_some() {
            return part;
        }
        before::seen_of(part, self.turn, self.whole(onto), self.pixels(onto))
    }
}

impl<T> Imported<T> {
    pub fn was_read(&self) -> bool {
        self.copied
    }
}

pub fn standing<'a, T>(
    ready: &'a [Imported<T>],
    onto: &'a Onto,
) -> impl Iterator<Item = &'a Imported<T>> {
    ready.iter().filter(|picture| {
        let onto = picture.clipped(onto);
        let round = picture.cut.filter(|cut| cut.radius > 0.0);
        let round = round.filter(|_| picture.share != Share::Whole);
        picture.stands(&onto).is_some_and(|(dst, part)| {
            let seen = Rectangle::new(dst.loc + part.loc, part.size);
            round.is_none_or(|cut| meets(seen, onto.rounded(&cut).area))
        })
    })
}

pub fn before_the_pointer<T>(ready: &[Imported<T>]) -> (&[Imported<T>], &[Imported<T>]) {
    let last = ready.iter().rposition(|picture| picture.counted);
    ready.split_at(last.map_or(0, |last| last + 1))
}

fn needs_an_edge<R: Edges>(picture: &Picture, part: Rectangle<f64, Buffer>, onto: &Onto) -> bool {
    if picture.part.is_none() && R::REPEATS_THE_EDGE {
        return false;
    }
    let pixels = onto.stretched(picture.bounds(), picture.stretched);
    let seen = part.size.to_logical(1.0, picture.turn);
    pixels.wide > seen.w || pixels.high > seen.h || !on_whole_pixels(part)
}

fn on_whole_pixels(part: Rectangle<f64, Buffer>) -> bool {
    let lengths = [part.loc.x, part.loc.y, part.size.w, part.size.h];
    lengths.iter().all(|length| length.fract() == 0.0)
}

fn placed_at<T>(picture: &Picture, paint: Paint<T>) -> Imported<T> {
    Imported {
        opaque: picture.opaque.clone(),
        ..outlined(picture, paint)
    }
}

fn outlined<T>(picture: &Picture, paint: Paint<T>) -> Imported<T> {
    let bounds = picture.bounds();
    Imported {
        spans: None,
        paint,
        at: bounds.loc,
        size: bounds.size,
        part: picture.part,
        stretched: picture.stretched,
        moves: picture.moves,
        fixed: None,
        cut: picture.cut,
        last: picture.last,
        sheet: picture.sheet,
        clip: picture.clip,
        weight: picture.share,
        old: None,
        room: 0,
        look: picture.cut.map_or(Look::PLAIN, |cut| Look {
            opacity: cut.look.opacity * picture.share,
            ..cut.look
        }),
        share: Share::Whole,
        turn: picture.turn,
        counted: picture.counted,
        card: picture.card().is_some(),
        copied: false,
        backdrop: false,
        real: false,
        wallpaper: picture.wallpaper,
        capture: picture.capture,
        from: None,
        opaque: Vec::new(),
        holds: Vec::new(),
    }
}

pub(super) fn reads<R: Edges>(renderer: &mut R, picture: &Dmabuf) -> bool {
    renderer.taken_over(picture).is_ok()
}

fn area_of(size: Size<i32, Buffer>) -> u64 {
    let side = |length: i32| u64::from(length.max(0).unsigned_abs());
    side(size.w).saturating_mul(side(size.h))
}

fn loaded<R>(
    renderer: &mut R,
    picture: &Picture,
    earlier: Option<Kept<R::TextureId>>,
) -> Result<(R::TextureId, u64), String>
where
    R: Edges,
    R::Error: Display,
{
    if let Source::Surface(_, buffer) = &picture.source
        && let Some(earlier) = earlier.filter(Kept::can_change)
        && let Some(texture) = earlier.texture
        && let Some(parts) = picture.changes.since(earlier.given)
        && renderer.changed(&texture, buffer, &parts)
    {
        let pixels = parts.iter().map(|part| area_of(part.size)).sum::<u64>();
        return Ok((texture, pixels.saturating_mul(PIXEL_BYTES)));
    }
    let texture = uploaded(renderer, &picture.source)?;
    let pixels = area_of(texture.size());
    Ok((texture, pixels.saturating_mul(PIXEL_BYTES)))
}

fn uploaded<R>(renderer: &mut R, source: &Source) -> Result<R::TextureId, String>
where
    R: Edges,
    R::Error: Display,
{
    let buffer = match source {
        Source::Surface(_, buffer) => buffer,
        Source::Arrow(arrow) => {
            return renderer
                .import_memory(
                    &arrow.pixels,
                    Fourcc::Argb8888,
                    Size::from((arrow.width, arrow.height)),
                    false,
                )
                .map_err(|e| format!("cannot draw the pointer: {e}"));
        }
        Source::Border(_)
        | Source::Halo(_)
        | Source::Backdrop(_)
        | Source::Closed(_)
        | Source::Beneath(..)
        | Source::Old(..)
        | Source::Shade(_) => {
            return Err("a border or a shadow has no picture to upload".into());
        }
    };
    if let Ok(picture) = get_dmabuf(buffer) {
        return renderer.taken_over(picture);
    }
    let whole = with_buffer_contents(buffer, |_, _, data| data.stride % PIXEL == 0)
        .map_err(|e| format!("cannot read a picture an app gave: {e}"))?;
    if !whole {
        return Err(format!(
            "an app gave a picture whose rows are not a whole number of pixels ({PIXEL} bytes) apart"
        ));
    }
    renderer
        .import_shm_buffer(buffer, None, &[])
        .map_err(|e| format!("cannot draw a picture an app gave: {e}"))
}

const REACH: f64 = 16_777_216.0;

#[derive(Clone, Copy, Debug)]
struct Pixels {
    left: f64,
    top: f64,
    wide: f64,
    high: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Onto {
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub turn: Turn,
    pub flipped: bool,
    pub within: Option<counter::Rect>,
    pub only: Option<Rectangle<i32, Physical>>,
}

impl Onto {
    pub fn upright(width: i32, height: i32) -> Onto {
        Onto {
            width,
            height,
            scale: 1.0,
            turn: Turn::Upright,
            flipped: false,
            within: None,
            only: None,
        }
    }

    pub fn copying(
        width: i32,
        height: i32,
        turn: Turn,
        flipped: bool,
        picture: bach_model::Size,
        spot: bach_model::Size,
    ) -> Option<Onto> {
        if spot.width == 0 || spot.height == 0 {
            return None;
        }
        let (left, top, wide, high) = counter::within(turn, width, height, Some(picture));
        let scale = f64::from(wide) / f64::from(spot.width);
        let reach =
            |side: u32, most: i32| (f64::from(side) * scale).round().min(f64::from(most)) as i32;
        Some(Onto {
            width,
            height,
            scale,
            turn,
            flipped,
            within: Some((left, top, reach(spot.width, wide), reach(spot.height, high))),
            only: None,
        })
    }

    fn area(&self) -> counter::Rect {
        let (wide, high) = counter::as_seen(self.turn, self.width, self.height);
        self.within.unwrap_or((0, 0, wide, high))
    }

    fn shown(&self) -> Rectangle<i32, Physical> {
        let (x, y, w, h) =
            counter::onto_the_screen(self.area(), self.turn, self.width, self.height);
        let shown = Rectangle::new((x, y).into(), (w, h).into());
        match self.only {
            Some(only) => shown.intersection(only).unwrap_or_default(),
            None => shown,
        }
    }

    fn on(&self, sheet: Sheet) -> Onto {
        let sheet = self.seen(match sheet {
            Sheet::Screen(sheet) => self.sheet(sheet),
            Sheet::Card(card) => self.sized(card),
        });
        let only = sheet.and_then(|sheet| sheet.intersection(self.shown()));
        Onto {
            only: Some(only.unwrap_or_default()),
            ..*self
        }
    }

    fn sheet(&self, sheet: Rectangle<f64, Logical>) -> Pixels {
        let (_, _, wide, high) = self.area();
        let turned = sheet.loc.y / sheet.size.h.max(1.0);
        let edge = |screens: f64| (screens * f64::from(high) + NEARLY).round();
        let top = edge(turned);
        Pixels {
            left: 0.0,
            top,
            wide: f64::from(wide),
            high: edge(turned + 1.0) - top,
        }
    }

    pub fn everywhere(&self) -> Onto {
        Onto {
            only: None,
            ..*self
        }
    }

    fn shows_any(&self) -> bool {
        !self.shown().is_empty()
    }

    pub(super) fn shows(&self, area: Rectangle<f64, Logical>) -> bool {
        self.drawn(self.sized(area)).is_some()
    }

    fn sized(&self, area: Rectangle<f64, Logical>) -> Pixels {
        let scaled = |units: f64| (units * self.scale).round();
        let length = |units: f64| {
            if units > 0.0 {
                scaled(units).max(1.0)
            } else {
                0.0
            }
        };
        Pixels {
            left: scaled(area.loc.x),
            top: scaled(area.loc.y),
            wide: length(area.size.w),
            high: length(area.size.h),
        }
    }

    fn parted(
        &self,
        at: smithay::utils::Point<f64, Logical>,
        size: Size<f64, Logical>,
        of: Rectangle<f64, Logical>,
    ) -> Option<Rectangle<i32, Physical>> {
        self.seen(self.stretched(Rectangle::new(at, size), Some(of)))
    }

    fn stretched(
        &self,
        area: Rectangle<f64, Logical>,
        of: Option<Rectangle<f64, Logical>>,
    ) -> Pixels {
        let Some(of) = of else {
            return self.sized(area);
        };
        let whole = self.sized(of);
        let across = |x: f64| ((x - of.loc.x) / of.size.w * whole.wide + NEARLY).round();
        let down = |y: f64| ((y - of.loc.y) / of.size.h * whole.high + NEARLY).round();
        let (left, top) = (across(area.loc.x), down(area.loc.y));
        Pixels {
            left: whole.left + left,
            top: whole.top + top,
            wide: across(area.loc.x + area.size.w) - left,
            high: down(area.loc.y + area.size.h) - top,
        }
    }

    fn spanned(&self, spans: &Spans) -> Pixels {
        let (left, top, right, bottom) = spans.edges(|at, (start, long)| {
            let span = self.sized(Rectangle::new((start, 0.0).into(), (long, 0.0).into()));
            span.left + ((at - start) / long.max(NEARLY) * span.wide + NEARLY).round()
        });
        Pixels {
            left,
            top,
            wide: (right - left).max(0.0),
            high: (bottom - top).max(0.0),
        }
    }

    fn seen(&self, pixels: Pixels) -> Option<Rectangle<i32, Physical>> {
        let (right, bottom) = (pixels.left + pixels.wide, pixels.top + pixels.high);
        let (_, _, wide, high) = self.area();
        if right <= pixels.left
            || bottom <= pixels.top
            || right <= 0.0
            || bottom <= 0.0
            || pixels.left >= f64::from(wide)
            || pixels.top >= f64::from(high)
        {
            return None;
        }
        Some(self.laid(pixels))
    }

    fn laid(&self, pixels: Pixels) -> Rectangle<i32, Physical> {
        let (from_left, from_top, wide, _) = self.area();
        let pixel = |value: f64| value.clamp(-REACH, REACH) as i32;
        let (x, y) = (pixel(pixels.left), pixel(pixels.top));
        let (w, h) = (
            pixel(pixels.left + pixels.wide) - x,
            pixel(pixels.top + pixels.high) - y,
        );
        let x = if self.flipped { wide - x - w } else { x };
        let (x, y, w, h) = counter::onto_the_screen(
            (x + from_left, y + from_top, w, h),
            self.turn,
            self.width,
            self.height,
        );
        Rectangle::new((x, y).into(), (w, h).into())
    }

    fn rounded(&self, cut: &Cut) -> Round {
        let area = self.laid(self.sized(cut.window));
        let half = f64::from(area.size.w.min(area.size.h).max(0)) / 2.0;
        Round {
            area,
            radius: (cut.radius * self.scale).min(half),
            look: Look::PLAIN,
        }
    }

    fn ring(&self, cut: &Cut, edge: &Edge) -> Ring {
        let thick = (edge.width * self.scale).round().max(1.0);
        Ring {
            inner: self.rounded(cut),
            thick: thick.min(REACH) as i32,
            colors: edge.colors.map(|color| color * cut.come),
            way: self.pointing(edge.angle),
        }
    }

    fn soft(&self, cut: &Cut, around: &Around) -> Soft {
        let of = match &around.edge {
            Some(edge) => self.ring(cut, edge),
            None => Ring {
                inner: self.rounded(cut),
                thick: 0,
                colors: [Color32F::BLACK; 2],
                way: (1.0, 0.0),
            },
        };
        let scaled = |units: f64| (units * self.scale).round();
        let (across, down) = self.towards((scaled(around.by.0), scaled(around.by.1)));
        let fade = |fade: Fade| Fade {
            size: fade.size * self.scale,
            color: fade.color * cut.come,
        };
        Soft {
            of,
            by: (across as i32, down as i32),
            shadow: fade(around.shadow),
            glow: fade(around.glow),
        }
    }

    fn pointing(&self, angle: f64) -> (f64, f64) {
        let (down, across) = angle.sin_cos();
        self.towards((across, down))
    }

    fn towards(&self, (across, down): (f64, f64)) -> (f64, f64) {
        let across = if self.flipped { -across } else { across };
        match self.turn {
            Turn::Upright => (across, down),
            Turn::Right => (down, -across),
            Turn::Left => (-down, across),
            Turn::UpsideDown => (-across, -down),
        }
    }

    fn drawn(
        &self,
        pixels: Pixels,
    ) -> Option<(Rectangle<i32, Physical>, Rectangle<i32, Physical>)> {
        let dst = self.seen(pixels)?;
        Some((dst, self.within(dst, dst)?))
    }

    fn within(
        &self,
        part: Rectangle<i32, Physical>,
        of: Rectangle<i32, Physical>,
    ) -> Option<Rectangle<i32, Physical>> {
        let part = (part.size.w > 0 && part.size.h > 0)
            .then(|| part.intersection(self.shown()))
            .flatten()
            .filter(|part| part.size.w > 0 && part.size.h > 0)?;
        Some(Rectangle::new(part.loc - of.loc, part.size))
    }

    fn turned(&self) -> Transform {
        screen_transform(self.turn, self.flipped)
    }
}

pub(super) fn screen_transform(turn: Turn, flipped: bool) -> Transform {
    let turned = match turn {
        Turn::Upright => Transform::Normal,
        Turn::Right => Transform::_270,
        Turn::Left => Transform::_90,
        Turn::UpsideDown => Transform::_180,
    };
    if flipped {
        flipped_after(turned)
    } else {
        turned
    }
}

fn flipped_after(turned: Transform) -> Transform {
    match turned {
        Transform::_90 => Transform::Flipped270,
        Transform::_180 => Transform::Flipped180,
        Transform::_270 => Transform::Flipped90,
        _ => Transform::Flipped,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub pictures: usize,
    pub motion: bool,
    pub refused: Option<String>,
    pub read_an_app: bool,
    pub halos: bool,
    pub blurs: bool,
    pub real_blurs: bool,
    pub shown: Vec<ObjectId>,
    pub(super) failed: Vec<ObjectId>,
}

impl Drawn {
    pub(super) fn whole(self) -> Result<(), String> {
        self.refused.map_or(Ok(()), Err)
    }

    pub fn stands<'a, T: 'a>(&mut self, standing: impl Iterator<Item = &'a Imported<T>>) {
        let drawn = std::mem::take(&mut self.shown);
        let is_lost = |id: &ObjectId| self.failed.contains(id) && !drawn.contains(id);
        self.pictures = 0;
        for picture in standing {
            let surface = picture.surface();
            if !surface.is_some_and(is_lost) {
                self.pictures += usize::from(picture.counted);
                self.shown.extend(surface.cloned());
            }
        }
    }

    pub fn with(mut self, above: Drawn) -> Drawn {
        self.shown.extend(above.shown);
        self.failed.extend(above.failed);
        Drawn {
            pictures: self.pictures + above.pictures,
            motion: self.motion | above.motion,
            refused: self.refused.or(above.refused),
            read_an_app: self.read_an_app | above.read_an_app,
            halos: self.halos | above.halos,
            blurs: self.blurs | above.blurs,
            real_blurs: self.real_blurs | above.real_blurs,
            shown: self.shown,
            failed: self.failed,
        }
    }
}

pub fn shows<R>(
    frame: &mut R::Frame<'_, '_>,
    imported: &[Imported<R::TextureId>],
    onto: Onto,
) -> Result<Drawn, String>
where
    R: Rounds,
    R::Error: Display,
{
    let mut drawn = Drawn::default();
    let mut bordered: Option<(WindowId, Ring)> = None;
    for picture in imported {
        drawn.read_an_app |= picture.copied;
        let onto = picture.clipped(&onto);
        let ring = bordered
            .as_ref()
            .filter(|(of, _)| picture.cut.is_some_and(|cut| cut.of == *of))
            .map(|(_, ring)| ring);
        let texture = match (&picture.paint, &picture.cut) {
            (Paint::Texture(texture), _) => texture,
            (Paint::Border(edge), Some(cut)) => {
                let ring = onto.ring(cut, edge);
                borders::<R>(frame, &onto, &ring)?;
                bordered = Some((cut.of, ring));
                continue;
            }
            (Paint::Halo(around), Some(cut)) => {
                let soft = onto.soft(cut, around);
                let around = soft.around();
                let parts = soft.parts();
                let parts: Vec<Rectangle<i32, Physical>> = parts
                    .into_iter()
                    .filter_map(|part| onto.within(part, around))
                    .collect();
                drawn.halos |= !parts.is_empty() && R::softened(frame, &soft, &parts);
                continue;
            }
            (Paint::Shade(color), _) => {
                if let Some((dst, part)) = picture.stands(&onto) {
                    frame
                        .draw_solid(dst, &[part], *color)
                        .map_err(|e| format!("cannot draw a plain card: {e}"))?;
                }
                continue;
            }
            (Paint::Border(_) | Paint::Halo(_), None)
            | (Paint::Backdrop(_) | Paint::Pane(_), _) => continue,
        };
        let Some((dst, part)) = picture.stands(&onto) else {
            continue;
        };
        let src = picture.src(texture, &onto);
        let turn = picture.turned(&onto);
        let round = picture.cut.as_ref().map(|cut| Round {
            look: picture.look,
            ..onto.rounded(cut).over(dst)
        });
        let (parts, corner) = match (&round, picture.share) {
            (Some(round), Share::Middle { corner }) => (between_corners(dst, part, round), corner),
            (_, Share::Joined { seen }) => (Vec::new(), seen),
            _ => (vec![part], false),
        };
        if parts.is_empty() {
            drawn.pictures += usize::from(picture.counted && corner);
            continue;
        }
        let cut = round
            .filter(|round| {
                let whole = picture.share == Share::Whole && round.radius > 0.0;
                whole || round.look != Look::PLAIN
            })
            .is_some_and(|round| {
                let ring = ring.filter(|_| round.radius > 0.0);
                R::rounded(frame, texture, src, (dst, &parts), turn, &round, ring)
            });
        let done = if cut {
            Ok(())
        } else {
            let fades = picture.cut.as_ref().filter(|cut| cut.always_fades);
            let alpha = fades.map_or(1.0, |_| picture.look.opacity);
            frame.render_texture_from_to(texture, src, dst, &parts, &[], turn, alpha)
        };
        match done {
            Ok(()) => {
                drawn.pictures += usize::from(picture.counted);
                drawn.shown.extend(picture.surface().cloned());
                let holds = picture.holds.iter();
                let holds = holds.filter(|held| held.lies_in(&parts, dst.loc));
                drawn.shown.extend(holds.map(|held| held.surface.clone()));
                drawn.read_an_app |= picture.card;
                drawn.motion |= picture.moves;
                drawn.blurs |= picture.backdrop;
                drawn.real_blurs |= picture.real;
            }
            Err(error) => {
                drawn.failed.extend(picture.surface().cloned());
                let holds = picture.holds.iter();
                drawn.failed.extend(holds.map(|held| held.surface.clone()));
                drawn
                    .refused
                    .get_or_insert_with(|| format!("cannot draw an app's picture: {error}"));
            }
        }
    }
    Ok(drawn)
}

fn between_corners(
    dst: Rectangle<i32, Physical>,
    part: Rectangle<i32, Physical>,
    round: &Round,
) -> Vec<Rectangle<i32, Physical>> {
    let moved = |area: Rectangle<i32, Physical>| Rectangle::new(area.loc - dst.loc, area.size);
    part.intersection(moved(round.area))
        .map(|part| part.subtract_rects(round.corners().map(moved)))
        .unwrap_or_default()
}

fn borders<R>(frame: &mut R::Frame<'_, '_>, onto: &Onto, ring: &Ring) -> Result<(), String>
where
    R: Rounds,
    R::Error: Display,
{
    let around = ring.around();
    let parts = |bands: [Rectangle<i32, Physical>; 4]| -> Vec<Rectangle<i32, Physical>> {
        bands
            .into_iter()
            .filter_map(|band| onto.within(band, around))
            .collect()
    };
    if ring.needs_the_card() && R::ringed(frame, ring, &parts(ring.bands())) {
        return Ok(());
    }
    let sides = parts(ring.sides());
    if sides.is_empty() {
        return Ok(());
    }
    frame
        .draw_solid(around, &sides, ring.colors[0])
        .map_err(|e| format!("cannot draw a border: {e}"))
}

fn combined(picture: Transform, screen: Transform) -> Transform {
    after(picture, screen)
}

const EVERY_WAY: [Transform; 8] = [
    Transform::Normal,
    Transform::_90,
    Transform::_180,
    Transform::_270,
    Transform::Flipped,
    Transform::Flipped90,
    Transform::Flipped180,
    Transform::Flipped270,
];

pub(super) fn undoing(screen: Transform) -> Transform {
    EVERY_WAY
        .into_iter()
        .find(|way| after(*way, screen) == Transform::Normal)
        .unwrap_or(Transform::Normal)
}

fn after(first: Transform, then: Transform) -> Transform {
    let area = Size::<i32, Logical>::from((3, 2));
    let between = first.transform_size(area);
    let corners = [(0, 0), (1, 0), (0, 1)].map(At::from);
    let both = corners
        .map(|corner| then.transform_point_in(first.transform_point_in(corner, &area), &between));
    EVERY_WAY
        .into_iter()
        .find(|way| corners.map(|corner| way.transform_point_in(corner, &area)) == both)
        .unwrap_or(Transform::Normal)
}

pub struct Canvas {
    renderer: PixmanRenderer,
    image: Image<'static, 'static>,
    size: Size<i32, Physical>,
    textures: Textures<PixmanTexture>,
    told: bool,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Result<Canvas, String> {
        let side =
            |length: u32| i32::try_from(length).map_err(|_| format!("{length} is too long a side"));
        let (width, height) = (side(width)?, side(height)?);
        let mut renderer =
            PixmanRenderer::new().map_err(|e| format!("cannot draw with the CPU: {e}"))?;
        let image = renderer
            .create_buffer(Fourcc::Argb8888, Size::<i32, Buffer>::from((width, height)))
            .map_err(|e| format!("cannot make a picture to draw on: {e}"))?;
        Ok(Canvas {
            renderer,
            image,
            size: Size::from((width, height)),
            textures: Textures::default(),
            told: false,
        })
    }

    pub fn draw(&mut self, server: &mut Server, corner: Point) -> Result<Option<String>, String> {
        let mut pictures = server.pictures(corner);
        pictures.extend(server.pointer(corner, 1.0));
        let onto = Onto::upright(self.size.w, self.size.h);
        let (ready, failed) = imported(&mut self.renderer, &pictures, &mut self.textures, &onto);
        let mut target = self
            .renderer
            .bind(&mut self.image)
            .map_err(|e| format!("cannot draw on the picture: {e}"))?;
        let mut frame = self
            .renderer
            .render(&mut target, self.size, Transform::Normal)
            .map_err(|e| format!("cannot start a frame: {e}"))?;
        frame
            .clear(Color32F::BLACK, &[Rectangle::from_size(self.size)])
            .map_err(|e| format!("cannot clear the frame: {e}"))?;
        let drawn = shows::<PixmanRenderer>(&mut frame, &ready, onto)?;
        let _sync = frame
            .finish()
            .map_err(|e| format!("cannot finish the frame: {e}"))?;
        let left_out = failed.or(drawn.refused);
        if left_out.is_some() && !self.told {
            self.told = true;
            return Ok(left_out);
        }
        Ok(None)
    }

    pub fn pixels(&mut self) -> Result<Vec<u8>, String> {
        let unread = |e| format!("cannot read the picture: {e}");
        let target = self.renderer.bind(&mut self.image).map_err(unread)?;
        let whole = Rectangle::from_size(Size::<i32, Buffer>::from((self.size.w, self.size.h)));
        let copied = self
            .renderer
            .copy_framebuffer(&target, whole, Fourcc::Abgr8888)
            .map_err(unread)?;
        let pixels = self.renderer.map_texture(&copied).map_err(unread)?;
        Ok(pixels.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheets_of_two_workspaces_meet_on_one_line_and_cover_the_screen() {
        for (turn, flipped) in [(Turn::Upright, false), (Turn::Right, true)] {
            for (height, scale, units) in [(767, 1.25, 614.0), (1365, 1.5, 910.0)] {
                let onto = Onto {
                    scale,
                    turn,
                    flipped,
                    ..match turn {
                        Turn::Upright => Onto::upright(1024, height),
                        _ => Onto::upright(height, 1024),
                    }
                };
                for step in 0..=400 {
                    let by = f64::from(step) / 400.0 * units;
                    let cut = |y: f64| {
                        let sheet = Rectangle::new((0.0, y).into(), (800.0, units).into());
                        onto.on(Sheet::Screen(sheet)).shown()
                    };
                    let both = [cut(-by), cut(units - by)];
                    let room = |area: Rectangle<i32, Physical>| area.size.w * area.size.h;
                    assert!(!both[0].overlaps(both[1]), "{step} {both:?}");
                    assert_eq!(room(both[0]) + room(both[1]), height * 1024, "{step}");
                }
            }
        }
    }
}

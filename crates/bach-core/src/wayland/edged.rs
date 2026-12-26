use std::fmt::Display;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::pixman::{PixmanRenderer, PixmanTexture};
use smithay::backend::renderer::{
    Bind, Color32F, Frame, ImportDma, ImportMem, ImportMemWl, Offscreen, Renderer, Texture,
};
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::utils::{Buffer, Physical, Point, Rectangle, Size, Transform};

use super::drawn::{Imported, Onto, shows};
use super::rounded::{Look, Round, Rounds, smeared};
use crate::backend::gpu;

pub(super) const MOST_PIXELS: u64 = 32 << 20;
const MOST_CORNER_PIXELS: u64 = 8 << 20;
const DRAWS_A_CORNER_WAITS: u32 = 16;

pub trait Edges: Rounds + ImportMemWl + ImportMem {
    const REPEATS_THE_EDGE: bool;

    fn edged(
        &mut self,
        texture: &Self::TextureId,
        part: Rectangle<i32, Buffer>,
        read: &mut bool,
    ) -> Result<Self::TextureId, String>;

    fn taken_over(&mut self, picture: &Dmabuf) -> Result<Self::TextureId, String>;

    fn changed(
        &mut self,
        texture: &Self::TextureId,
        picture: &WlBuffer,
        parts: &[Rectangle<i32, Buffer>],
    ) -> bool;

    fn joined(
        &mut self,
        earlier: Option<Self::TextureId>,
        area: Rectangle<i32, Physical>,
        pieces: &[Piece<Self::TextureId>],
        read: &mut bool,
    ) -> Result<Self::TextureId, String>;

    fn blurred(
        &mut self,
        picture: &Self::TextureId,
        from: Point<i32, Buffer>,
        area: Rectangle<i32, Physical>,
        spread: f64,
    ) -> Result<Blurred<Self::TextureId>, String>;

    fn stood(
        &mut self,
        earlier: Option<Self::TextureId>,
        pictures: &[Imported<Self::TextureId>],
        onto: &Onto,
        read: &mut bool,
    ) -> Result<Self::TextureId, String>;
}

#[derive(Clone)]
pub struct Blurred<T> {
    pub(super) texture: T,
    pub(super) over: Rectangle<i32, Physical>,
}

struct Spare<T> {
    texture: T,
    size: Size<i32, Physical>,
    waited: u32,
}

pub(super) struct Spares<T> {
    all: Vec<Spare<T>>,
    most: u64,
    lacks: bool,
}

impl<T> Default for Spares<T> {
    fn default() -> Spares<T> {
        Spares::holding(MOST_CORNER_PIXELS)
    }
}

impl<T> Spares<T> {
    pub(super) fn holding(most: u64) -> Spares<T> {
        Spares {
            all: Vec::new(),
            most,
            lacks: false,
        }
    }

    pub(super) fn next_draw(&mut self) {
        for spare in &mut self.all {
            spare.waited += 1;
        }
        self.all
            .retain(|spare| spare.waited <= DRAWS_A_CORNER_WAITS);
        self.lacks = false;
    }

    pub(super) fn most(&self) -> u64 {
        self.most
    }

    pub(super) fn has_failed(&mut self) {
        self.lacks = true;
    }

    pub(super) fn lacks(&self) -> bool {
        self.lacks
    }

    pub(super) fn room(&self) -> u64 {
        self.all.iter().map(|spare| pixels(spare.size)).sum()
    }

    pub(super) fn has_room_for(&self, corners: &[Rectangle<i32, Physical>]) -> bool {
        let used = self.all.iter().filter(|spare| spare.waited == 0);
        let used: u64 = used.map(|spare| pixels(spare.size)).sum();
        let more: u64 = corners.iter().map(|corner| pixels(corner.size)).sum();
        used.saturating_add(more) <= self.most
    }

    pub(super) fn takes(&mut self, size: Size<i32, Physical>) -> Option<T> {
        let fits = |spare: &Spare<T>| spare.waited > 0 && spare.size == size;
        if let Some(at) = self.all.iter().position(fits) {
            return Some(self.all.swap_remove(at).texture);
        }
        while self.room().saturating_add(pixels(size)) > self.most {
            let oldest = (0..self.all.len())
                .filter_map(|at| self.all.get(at).map(|spare| (spare.waited, at)))
                .filter(|(waited, _)| *waited > 0)
                .max()?;
            self.all.swap_remove(oldest.1);
        }
        None
    }

    pub(super) fn keeps(&mut self, texture: T, size: Size<i32, Physical>) {
        self.all.push(Spare {
            texture,
            size,
            waited: 0,
        });
    }

    #[cfg(test)]
    pub(super) fn textures(&self) -> impl Iterator<Item = &T> {
        self.all.iter().map(|spare| &spare.texture)
    }
}

pub(super) fn pixels(size: Size<i32, Physical>) -> u64 {
    let side = |length: i32| u64::from(length.max(0).unsigned_abs());
    side(size.w).saturating_mul(side(size.h))
}

pub(super) fn meets(one: Rectangle<i32, Physical>, other: Rectangle<i32, Physical>) -> bool {
    one.intersection(other)
        .is_some_and(|both| both.size.w > 0 && both.size.h > 0)
}

pub struct Piece<T> {
    pub(super) texture: T,
    pub(super) src: Rectangle<f64, Buffer>,
    pub(super) dst: Rectangle<i32, Physical>,
    pub(super) turn: Transform,
    pub(super) look: Look,
    pub(super) card: bool,
}

impl Edges for PixmanRenderer {
    const REPEATS_THE_EDGE: bool = false;

    fn edged(
        &mut self,
        texture: &PixmanTexture,
        part: Rectangle<i32, Buffer>,
        read: &mut bool,
    ) -> Result<PixmanTexture, String> {
        let size = size_of(texture, part)?;
        let mut copy: Image<'static, 'static> = self
            .create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))
            .map_err(failed)?;
        {
            let mut target = self.bind(&mut copy).map_err(failed)?;
            let mut frame = self
                .render(&mut target, size, Transform::Normal)
                .map_err(failed)?;
            copies(&mut frame, texture, part, size, read)?;
            let _sync = frame.finish().map_err(failed)?;
        }
        Ok(PixmanTexture::from(copy))
    }

    fn taken_over(&mut self, _picture: &Dmabuf) -> Result<PixmanTexture, String> {
        Err(
            "only the graphics card can read a picture it drew, and this screen is drawn by the CPU"
                .to_string(),
        )
    }

    fn changed(
        &mut self,
        _texture: &PixmanTexture,
        _picture: &WlBuffer,
        _parts: &[Rectangle<i32, Buffer>],
    ) -> bool {
        false
    }

    fn joined(
        &mut self,
        _earlier: Option<PixmanTexture>,
        _area: Rectangle<i32, Physical>,
        _pieces: &[Piece<PixmanTexture>],
        _read: &mut bool,
    ) -> Result<PixmanTexture, String> {
        Err("the CPU cuts no corners".to_string())
    }

    fn blurred(
        &mut self,
        _picture: &PixmanTexture,
        _from: Point<i32, Buffer>,
        _area: Rectangle<i32, Physical>,
        _spread: f64,
    ) -> Result<Blurred<PixmanTexture>, String> {
        Err("the CPU blurs nothing".to_string())
    }

    fn stood(
        &mut self,
        _earlier: Option<PixmanTexture>,
        _pictures: &[Imported<PixmanTexture>],
        _onto: &Onto,
        _read: &mut bool,
    ) -> Result<PixmanTexture, String> {
        Err("the CPU looks behind no window".to_string())
    }
}

impl Edges for GlesRenderer {
    const REPEATS_THE_EDGE: bool = true;

    fn edged(
        &mut self,
        texture: &GlesTexture,
        part: Rectangle<i32, Buffer>,
        read: &mut bool,
    ) -> Result<GlesTexture, String> {
        let size = size_of(texture, part)?;
        self.cleanup_texture_cache().map_err(failed)?;
        let mut copy: GlesTexture = self
            .create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))
            .map_err(failed)?;
        gpu::painted_ahead(self, &mut copy, size, |frame| {
            copies(frame, texture, part, size, read)
        })?;
        Ok(copy)
    }

    fn taken_over(&mut self, picture: &Dmabuf) -> Result<GlesTexture, String> {
        self.import_dmabuf(picture, None).map_err(|e| {
            format!("the graphics card cannot read a picture an app drew with it: {e}")
        })
    }

    fn changed(
        &mut self,
        texture: &GlesTexture,
        picture: &WlBuffer,
        parts: &[Rectangle<i32, Buffer>],
    ) -> bool {
        gpu::loaded_in_part(self, texture, picture, parts)
    }

    fn joined(
        &mut self,
        earlier: Option<GlesTexture>,
        area: Rectangle<i32, Physical>,
        pieces: &[Piece<GlesTexture>],
        read: &mut bool,
    ) -> Result<GlesTexture, String> {
        let failed = |e| format!("cannot join the pictures in a window's corner: {e}");
        let room = Size::<i32, Buffer>::from((area.size.w, area.size.h));
        let mut corner = match earlier.filter(|earlier| earlier.size() == room) {
            Some(earlier) => earlier,
            None => {
                self.cleanup_texture_cache().map_err(failed)?;
                self.create_buffer(Fourcc::Abgr8888, room).map_err(failed)?
            }
        };
        gpu::painted_ahead(self, &mut corner, area.size, |frame| {
            frame
                .clear(Color32F::TRANSPARENT, &[Rectangle::from_size(area.size)])
                .map_err(failed)?;
            for piece in pieces.iter().filter(|piece| meets(piece.dst, area)) {
                let Some(part) = piece.dst.intersection(area) else {
                    continue;
                };
                let dst = Rectangle::new(piece.dst.loc - area.loc, piece.dst.size);
                let part = Rectangle::new(part.loc - piece.dst.loc, part.size);
                *read |= piece.card;
                if piece.look != Look::PLAIN {
                    let round = Round {
                        area: dst,
                        radius: 0.0,
                        look: piece.look,
                    };
                    let (texture, src, onto) = (&piece.texture, piece.src, (dst, &[part][..]));
                    if <GlesRenderer as Rounds>::rounded(
                        frame, texture, src, onto, piece.turn, &round, None,
                    ) {
                        continue;
                    }
                    return Err("cannot draw a see-through picture into a corner".to_string());
                }
                Frame::render_texture_from_to(
                    frame,
                    &piece.texture,
                    piece.src,
                    dst,
                    &[part],
                    &[],
                    piece.turn,
                    1.0,
                )
                .map_err(failed)?;
            }
            Ok(())
        })?;
        Ok(corner)
    }

    fn blurred(
        &mut self,
        picture: &GlesTexture,
        from: Point<i32, Buffer>,
        area: Rectangle<i32, Physical>,
        spread: f64,
    ) -> Result<Blurred<GlesTexture>, String> {
        if !self.smears() {
            return Err("the graphics card has no program to blur with".to_string());
        }
        self.cleanup_texture_cache()
            .map_err(|e| format!("cannot blur a picture: {e}"))?;
        let (halvings, rest) = halved(spread);
        let mut size = half(area.size);
        let mut small = self.shrunk(picture, from, area.size)?;
        for _ in 1..halvings {
            small = self.shrunk(&small, Point::default(), size)?;
            size = half(size);
        }
        for (way, margin) in [((1.0, 0.0), 0), ((0.0, 1.0), MARGIN)] {
            let room = with_margin(size, margin);
            let mut next = self.room(room)?;
            gpu::painted_ahead(self, &mut next, room, |frame| {
                smeared(frame, &small, margin, way, rest)
            })?;
            small = next;
        }
        let texel = 1 << halvings;
        let room = with_margin(size, MARGIN);
        let corner = area.loc - Point::from((MARGIN * texel, MARGIN * texel));
        Ok(Blurred {
            texture: small,
            over: Rectangle::new(corner, (room.w * texel, room.h * texel).into()),
        })
    }

    fn stood(
        &mut self,
        earlier: Option<GlesTexture>,
        pictures: &[Imported<GlesTexture>],
        onto: &Onto,
        read: &mut bool,
    ) -> Result<GlesTexture, String> {
        let failed = |e| format!("cannot draw what lies behind a window: {e}");
        let size = Size::<i32, Physical>::from((onto.width, onto.height));
        let mut canvas = match earlier {
            Some(earlier) => earlier,
            None => {
                self.cleanup_texture_cache().map_err(failed)?;
                self.room(size)?
            }
        };
        gpu::painted_ahead(self, &mut canvas, size, |frame| {
            let area = onto.only.unwrap_or(Rectangle::from_size(size));
            frame.clear(Color32F::BLACK, &[area]).map_err(failed)?;
            let drawn = shows::<GlesRenderer>(frame, pictures, *onto)?;
            *read |= drawn.read_an_app;
            drawn.whole()
        })?;
        Ok(canvas)
    }
}

trait Room {
    fn room(&mut self, size: Size<i32, Physical>) -> Result<GlesTexture, String>;

    fn shrunk(
        &mut self,
        picture: &GlesTexture,
        from: Point<i32, Buffer>,
        size: Size<i32, Physical>,
    ) -> Result<GlesTexture, String>;
}

impl Room for GlesRenderer {
    fn shrunk(
        &mut self,
        picture: &GlesTexture,
        from: Point<i32, Buffer>,
        size: Size<i32, Physical>,
    ) -> Result<GlesTexture, String> {
        let failed = |e| format!("cannot shrink a picture to blur it: {e}");
        let room = half(size);
        let mut small = self.room(room)?;
        gpu::painted_ahead(self, &mut small, room, |frame| {
            let whole = [Rectangle::from_size(room)];
            frame.clear(Color32F::BLACK, &whole).map_err(failed)?;
            for (top, tall, y, high) in halves(size.h) {
                for (left, wide, x, narrow) in halves(size.w) {
                    let src = Rectangle::new(from + Point::from((left, top)), (wide, tall).into());
                    let dst = Rectangle::new((x, y).into(), (narrow, high).into());
                    let all = [Rectangle::from_size(dst.size)];
                    let (src, turn) = (src.to_f64(), Transform::Normal);
                    Frame::render_texture_from_to(frame, picture, src, dst, &all, &[], turn, 1.0)
                        .map_err(failed)?;
                }
            }
            Ok(())
        })?;
        Ok(small)
    }

    fn room(&mut self, size: Size<i32, Physical>) -> Result<GlesTexture, String> {
        self.create_buffer(Fourcc::Abgr8888, Size::from((size.w, size.h)))
            .map_err(|e| format!("no room to blur a picture: {e}"))
    }
}

const MOST_HALVINGS: u32 = 6;
const MARGIN: i32 = 1;

pub(super) fn room_to_blur(area: Rectangle<i32, Physical>, spread: f64) -> u64 {
    let (halvings, _) = halved(spread);
    let small = (0..halvings).fold(area.size, |size, _| half(size));
    pixels(with_margin(small, MARGIN))
}

pub(super) fn on_the_grid(
    area: Rectangle<i32, Physical>,
    of: Rectangle<i32, Physical>,
    spread: f64,
) -> Rectangle<i32, Physical> {
    let texel = 1 << halved(spread).0;
    let past = |at: i32, from: i32| (at - from).rem_euclid(texel);
    let (left, top) = (past(area.loc.x, of.loc.x), past(area.loc.y, of.loc.y));
    Rectangle::new(
        area.loc - Point::from((left, top)),
        area.size + Size::from((left, top)),
    )
}

fn with_margin(size: Size<i32, Physical>, margin: i32) -> Size<i32, Physical> {
    (size.w + 2 * margin, size.h + 2 * margin).into()
}

fn halved(spread: f64) -> (u32, f64) {
    let mut halvings = 1;
    while halvings < MOST_HALVINGS && spread / f64::from(2_u32 << halvings) >= 2.0 {
        halvings += 1;
    }
    let small = spread / f64::from(1_u32 << halvings);
    (halvings, (small * small - 0.25).max(0.0).sqrt())
}

fn half(size: Size<i32, Physical>) -> Size<i32, Physical> {
    let half = |side: i32| (side / 2 + side % 2).max(1);
    (half(size.w), half(size.h)).into()
}

fn halves(length: i32) -> impl Iterator<Item = (i32, i32, i32, i32)> {
    let (small, last) = (length / 2, length % 2);
    let pairs = length - last;
    [(0, pairs, 0, small), (pairs, last, small, last)]
        .into_iter()
        .filter(|(_, long, _, _)| *long > 0)
}

fn failed(why: impl Display) -> String {
    format!("cannot copy a picture an app cut: {why}")
}

fn size_of(
    texture: &impl Texture,
    part: Rectangle<i32, Buffer>,
) -> Result<Size<i32, Physical>, String> {
    let whole = Rectangle::from_size(texture.size());
    if part.size.w < 1 || part.size.h < 1 || !whole.contains_rect(part) {
        return Err(failed("it has no such part"));
    }
    Ok((part.size.w + 2, part.size.h + 2).into())
}

pub(super) fn room_for(part: Rectangle<i32, Buffer>) -> u64 {
    let side = |length: i32| u64::from(length.max(0).unsigned_abs()) + 2;
    side(part.size.w).saturating_mul(side(part.size.h))
}

pub(super) fn around(part: Rectangle<f64, Buffer>) -> Rectangle<i32, Buffer> {
    let (left, top) = (part.loc.x.floor(), part.loc.y.floor());
    let right = (part.loc.x + part.size.w).ceil();
    let bottom = (part.loc.y + part.size.h).ceil();
    Rectangle::new(
        (left as i32, top as i32).into(),
        ((right - left) as i32, (bottom - top) as i32).into(),
    )
}

fn copies<F>(
    frame: &mut F,
    texture: &F::TextureId,
    part: Rectangle<i32, Buffer>,
    size: Size<i32, Physical>,
    read: &mut bool,
) -> Result<(), String>
where
    F: Frame,
    F::Error: Display,
{
    frame
        .clear(Color32F::TRANSPARENT, &[Rectangle::from_size(size)])
        .map_err(failed)?;
    for (from_y, to_y, tall) in along(part.loc.y, part.size.h) {
        for (from_x, to_x, across) in along(part.loc.x, part.size.w) {
            let from = Rectangle::new((from_x, from_y).into(), (across, tall).into());
            let to = Rectangle::new((to_x, to_y).into(), (across, tall).into());
            frame
                .render_texture_from_to(
                    texture,
                    from.to_f64(),
                    to,
                    &[Rectangle::from_size(to.size)],
                    &[],
                    Transform::Normal,
                    1.0,
                )
                .map_err(failed)?;
            *read = true;
        }
    }
    Ok(())
}

fn along(start: i32, length: i32) -> [(i32, i32, i32); 3] {
    [
        (start, 0, 1),
        (start, 1, length),
        (start + length - 1, length + 1, 1),
    ]
}

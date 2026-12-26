use std::collections::HashMap;
use std::sync::Arc;

use bach_model::Outgrown;
use smithay::backend::renderer::Texture;
use smithay::utils::{Buffer, Logical, Physical, Rectangle, Size, Transform};

use super::super::Server;
use super::super::edged::{Edges, around, room_for};
use super::closed::Left;
use super::hidden::{covers, hides};
use super::{
    Behind, By, Carried, Cut, Given, Held, Imported, Key, Onto, Paint, Picture, Pixels, Source,
    Textures, length, outlined, within,
};

const MOST_SCALE: f64 = 8.0;
const NEAR: f64 = 1.0 / 256.0;
const THIN: f64 = 1.0 / 256.0;
const EDGE: f64 = 1.0 / 256.0;
const GRID: f64 = 4096.0;
const MOST_BLURS: usize = 256;
const MOST_PARTS: usize = 16;
const MOST_BOUNDS: usize = 8;
const CLOSE: f64 = 4.0;
const GAP: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Beside {
    Over,
    Right,
    Below,
    Corner,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clip {
    frame: Rectangle<f64, Logical>,
    beside: Option<(Beside, Size<f64, Logical>)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Resized {
    carried: Carried,
    scale: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
struct Portion([f64; 4]);

#[derive(Clone, Debug)]
struct Blur {
    part: Portion,
    spans: Spans,
}

#[derive(Clone, Copy, Debug)]
struct Bound {
    at: f64,
    span: (f64, f64),
}

#[derive(Clone, Debug)]
pub(super) struct Spans([Vec<Bound>; 4]);

#[derive(Clone)]
pub(super) struct Seen {
    given: Given,
    turn: Transform,
    size: Size<f64, Logical>,
}

pub(super) struct Before<T> {
    number: u64,
    texture: T,
    size: Size<i32, Physical>,
    pub(super) covers: bool,
    of: Vec<Shows>,
    blurs: Vec<Blur>,
    gives: Vec<(Seen, Portion)>,
}

#[derive(Debug, PartialEq)]
struct Shows {
    of: Option<(Key, u64)>,
    part: Option<Rectangle<f64, Buffer>>,
    turn: Transform,
    area: Rectangle<f64, Logical>,
}

impl Carried {
    pub(super) fn resized(&self) -> Option<Resized> {
        let grown = self.grows.filter(|share| *share > 0.0).unwrap_or(1.0);
        let frame = Size::<f64, Logical>::from((self.to.size.w / grown, self.to.size.h / grown));
        let near = |one: f64, other: f64| (one - other).abs() < NEAR;
        let fits = near(frame.w, self.from.size.w) && near(frame.h, self.from.size.h);
        if fits && self.before.is_none_or(|old| old.fresh >= 1.0) {
            return None;
        }
        let own = self.from.size;
        let most = self.before.map_or(own, |old| {
            let size = length(old.size);
            if old.fresh <= 0.0 {
                return size;
            }
            Size::from((size.w.max(own.w), size.h.max(own.h)))
        });
        let fills = |to: f64, frame: f64, most: f64| {
            (frame / most.max(1.0)).max(1.0) * (to / frame.max(1.0))
        };
        Some(Resized {
            carried: *self,
            scale: (
                fills(self.to.size.w, frame.w, most.w),
                fills(self.to.size.h, frame.h, most.h),
            ),
        })
    }
}

impl Resized {
    fn scaled(&self, size: Size<f64, Logical>) -> Rectangle<f64, Logical> {
        let (across, down) = self.scale;
        Rectangle::new(self.carried.to.loc, (size.w * across, size.h * down).into())
    }

    pub(super) fn places(&self, picture: &mut Picture) {
        let whole = self.scaled(self.carried.from.size);
        let natural = Carried {
            to: whole,
            ..self.carried
        };
        let was = picture.bounds();
        let bounds = natural.takes(was);
        picture.exact = Some(bounds);
        picture.stretched = Some(whole);
        picture.clip = Some(Clip {
            frame: whole.intersection(self.carried.to).unwrap_or(whole),
            beside: None,
        });
        for part in &mut picture.opaque {
            *part = within(*part, was.size, bounds.size);
        }
        picture.opaque.retain(|part| !part.is_empty());
        if let Source::Backdrop(behind) = &mut picture.source {
            behind.whole = natural.takes(behind.whole);
            behind.within = self.carried.to;
        }
    }

    pub(super) fn beside_the_old(
        &self,
        cut: Cut,
        behind: Option<Behind>,
        beneath: &mut Vec<Picture>,
        parts: &mut Vec<Picture>,
    ) {
        let Some(old) = self.carried.before else {
            return;
        };
        let live = parts.iter().filter_map(Picture::gives);
        let live = live.map(|seen| (seen.given.key.clone(), seen));
        let live: Arc<HashMap<Key, Seen>> = Arc::new(live.collect());
        if old.fresh <= 0.0 {
            beneath.clear();
            parts.clear();
        }
        let own = self.scaled(self.carried.from.size).size;
        let area = self.scaled(length(old.size));
        let placed = |source, beside: Option<Beside>, share: f64| {
            let mut picture = super::beside(Some(cut), area, source);
            picture.clip = Some(Clip {
                frame: self.carried.to,
                beside: beside.map(|side| (side, own)),
            });
            picture.share = share as f32;
            picture.moves = self.carried.moves;
            picture
        };
        let mut shows = |beside: Option<Beside>, share: f64| {
            if let Some(behind) = behind.filter(|_| share >= 1.0) {
                let source = Source::Beneath(cut.of, behind);
                beneath.push(placed(source, beside, share));
            }
            parts.push(placed(Source::Old(cut.of, live.clone()), beside, share));
        };
        if old.fresh <= 0.0 {
            shows(None, 1.0);
            return;
        }
        shows(Some(Beside::Right), 1.0);
        shows(Some(Beside::Below), 1.0);
        if (area.size.w > own.w) != (area.size.h > own.h) {
            shows(Some(Beside::Corner), 1.0);
        }
        if old.fresh < 1.0 {
            shows(Some(Beside::Over), 1.0 - old.fresh);
        }
    }
}

impl Clip {
    fn shows_its_own(&self) -> bool {
        !matches!(self.beside, Some((Beside::Over | Beside::Corner, _)))
    }

    pub(super) fn carried(self, carried: &Carried) -> Clip {
        let across = carried.to.size.w / carried.from.size.w.max(1.0);
        let down = carried.to.size.h / carried.from.size.h.max(1.0);
        Clip {
            frame: carried.takes(self.frame),
            beside: self
                .beside
                .map(|(side, own)| (side, (own.w * across, own.h * down).into())),
        }
    }

    fn bounds(&self, spans: &mut Spans, old: Rectangle<f64, Logical>) {
        if let Some((side, own)) = self.beside {
            let own = Rectangle::new(self.frame.loc, own);
            let beside = Spans::of(own, own);
            match side {
                Beside::Over => {
                    spans.takes(2, &beside, 2);
                    spans.takes(3, &beside, 3);
                }
                Beside::Right => spans.takes(0, &beside, 2),
                Beside::Below => {
                    spans.takes(2, &beside, 2);
                    spans.takes(1, &beside, 3);
                }
                Beside::Corner => {
                    let all = Spans::of(old, old);
                    let wider = old.loc.x + old.size.w > own.loc.x + own.size.w;
                    let higher = old.loc.y + old.size.h > own.loc.y + own.size.h;
                    let filled = if old.size.w > own.size.w { 1 } else { 0 };
                    for edge in [filled, filled + 2] {
                        if let Some(bounds) = spans.0.get_mut(edge) {
                            bounds.clear();
                        }
                    }
                    for (start, more) in [(0, wider), (1, higher)] {
                        let (near, far) = if more {
                            (&beside, &all)
                        } else {
                            (&all, &beside)
                        };
                        spans.takes(start, near, start + 2);
                        spans.takes(start + 2, far, start + 2);
                    }
                }
            }
        }
        spans.cut(&Spans::of(self.frame, self.frame));
    }

    fn reaches(&self, old: Rectangle<f64, Logical>, part: Rectangle<f64, Logical>) -> bool {
        let Some((Beside::Corner, own)) = self.beside else {
            return true;
        };
        let (end, edge) = (part.loc + part.size, old.loc + old.size);
        if old.size.w > own.w {
            end.y >= edge.y - EDGE
        } else {
            end.x >= edge.x - EDGE
        }
    }

    pub(super) fn cuts_a_part(
        &self,
        part: Pixels,
        old: Rectangle<f64, Logical>,
        sized: impl Fn(Rectangle<f64, Logical>) -> Pixels,
    ) -> Pixels {
        let Some((Beside::Corner, own)) = self.beside else {
            return self.cuts(part, sized);
        };
        let corner = self.cuts(sized(old), sized);
        let reach = if old.size.w > own.w {
            Pixels {
                top: corner.top,
                high: corner.high,
                ..part
            }
        } else {
            Pixels {
                left: corner.left,
                wide: corner.wide,
                ..part
            }
        };
        let (left, top) = (reach.left.max(corner.left), reach.top.max(corner.top));
        let right = (reach.left + reach.wide).min(corner.left + corner.wide);
        let bottom = (reach.top + reach.high).min(corner.top + corner.high);
        Pixels {
            left,
            top,
            wide: (right - left).max(0.0),
            high: (bottom - top).max(0.0),
        }
    }

    pub(super) fn cuts(
        &self,
        whole: Pixels,
        sized: impl Fn(Rectangle<f64, Logical>) -> Pixels,
    ) -> Pixels {
        let frame = sized(self.frame);
        let (mut left, mut top) = (frame.left, frame.top);
        let (mut right, mut bottom) = (frame.left + frame.wide, frame.top + frame.high);
        if let Some((side, own)) = self.beside {
            let own = sized(Rectangle::new(self.frame.loc, own));
            let (across, down) = (own.left + own.wide, own.top + own.high);
            match side {
                Beside::Over => (right, bottom) = (right.min(across), bottom.min(down)),
                Beside::Right => left = left.max(across),
                Beside::Below => (right, top) = (right.min(across), top.max(down)),
                Beside::Corner => {
                    let (end, low) = (whole.left + whole.wide, whole.top + whole.high);
                    let (left, top) = (left.max(end.min(across)), top.max(low.min(down)));
                    return Pixels {
                        left,
                        top,
                        wide: (right.min(end.max(across)) - left).max(0.0),
                        high: (bottom.min(low.max(down)) - top).max(0.0),
                    };
                }
            }
        }
        left = left.max(whole.left);
        top = top.max(whole.top);
        right = right.min(whole.left + whole.wide);
        bottom = bottom.min(whole.top + whole.high);
        Pixels {
            left,
            top,
            wide: (right - left).max(0.0),
            high: (bottom - top).max(0.0),
        }
    }
}

pub(super) fn seen_of(
    part: Rectangle<f64, Buffer>,
    turn: Transform,
    whole: Pixels,
    seen: Pixels,
) -> Rectangle<f64, Buffer> {
    let upright = part.size.to_logical(1.0, turn);
    let across = upright.w / whole.wide.max(1.0);
    let down = upright.h / whole.high.max(1.0);
    let (x, w) = kept_inside(
        (seen.left - whole.left) * across,
        seen.wide * across,
        upright.w,
    );
    let (y, h) = kept_inside((seen.top - whole.top) * down, seen.high * down, upright.h);
    let seen: Rectangle<f64, Logical> = Rectangle::new((x, y).into(), (w, h).into());
    let seen = seen.to_buffer(1.0, turn.invert(), &upright);
    Rectangle::new(part.loc + seen.loc, seen.size)
}

fn kept_inside(from: f64, long: f64, end: f64) -> (f64, f64) {
    if from < end {
        return (from, long);
    }
    (end - 0.5, THIN)
}

impl<T> Before<T> {
    pub(super) fn counts(&self) -> (u64, u64) {
        (self.number, self.room())
    }

    fn room(&self) -> u64 {
        let side = |length: i32| u64::from(length.max(0).unsigned_abs());
        side(self.size.w).saturating_mul(side(self.size.h))
    }

    #[cfg(test)]
    pub(super) fn texture(&self) -> &T {
        &self.texture
    }
}

impl<T: Clone> Before<T> {
    pub(super) fn blurs(
        &self,
        picture: &Picture,
        behind: Behind,
    ) -> impl Iterator<Item = Imported<T>> {
        let area = picture.bounds();
        let within = picture.clip.map_or(area, |clip| clip.frame);
        self.blurs.iter().filter_map(move |blur| {
            let part = blur.part.of(area);
            if picture.clip.is_some_and(|clip| !clip.reaches(area, part)) {
                return None;
            }
            let behind = Behind {
                whole: area,
                within,
                ..behind
            };
            let spans = blur.spans.through(
                |share| shared(share, area.loc.x, area.size.w),
                |share| shared(share, area.loc.y, area.size.h),
            );
            Some(Imported {
                at: part.loc,
                size: part.size,
                stretched: Some(area),
                spans: Some(Arc::new(spans)),
                old: Some(self.counts()),
                ..outlined(picture, Paint::Backdrop(behind))
            })
        })
    }
}

impl<T: Texture + Clone> Before<T> {
    pub(super) fn placed(
        &self,
        picture: &Picture,
        live: &HashMap<Key, Seen>,
        onto: &Onto,
    ) -> Imported<T> {
        let whole = Rectangle::from_size(picture.size.to_i32_ceil());
        let opaque = if self.covers { vec![whole] } else { Vec::new() };
        let mut placed = Imported {
            old: Some(self.counts()),
            opaque,
            ..outlined(picture, Paint::Texture(self.texture.clone()))
        };
        if picture.clip.is_none_or(|clip| clip.shows_its_own()) {
            let area = picture.bounds();
            let gives = self.gives.iter();
            let gives = gives
                .filter(|(seen, _)| live.get(&seen.given.key).is_some_and(|live| live.is(seen)));
            let holds = gives.filter_map(|(seen, share)| {
                let Key::Surface(surface) = &seen.given.key else {
                    return None;
                };
                let part = share.of(area);
                let part = Imported {
                    at: part.loc,
                    size: part.size,
                    stretched: Some(area),
                    ..placed.clone()
                };
                Some(Held {
                    surface: surface.clone(),
                    area: part.piece(onto)?.dst,
                })
            });
            placed.holds = holds.collect();
        }
        placed
    }
}

enum Copied<T> {
    Done(Before<T>),
    Later,
    Stale,
    Never,
}

impl Server {
    pub fn keeps_the_resized<R: Edges>(
        &mut self,
        renderer: &mut R,
        textures: &mut Textures<R::TextureId>,
    ) where
        R::TextureId: Clone,
    {
        let motions = &self.motions;
        textures
            .before
            .retain(|id, before| motions.before(*id) == Some(before.number));
        self.motions
            .keeps_only(|id| textures.before.contains_key(&id));
        let outgrown = self.motions.outgrown();
        let outgrown: Vec<Outgrown> = outgrown.chain(self.motions.may_be_stale()).collect();
        for outgrown in outgrown {
            let holds = |piece: &Imported<R::TextureId>| match &piece.from {
                Some(from) => match &from.key {
                    Key::Surface(surface) => self.still_holds(surface, from.given, piece.card),
                    Key::Arrow(_) => false,
                },
                None => !piece.card,
            };
            match textures.copies_before(renderer, outgrown, holds) {
                Copied::Done(before) => {
                    textures.before.insert(outgrown.id, before);
                    self.motions.kept(outgrown, true);
                }
                Copied::Later => {}
                Copied::Stale => {
                    textures.before.remove(&outgrown.id);
                    self.motions.lost(outgrown);
                }
                Copied::Never => self.motions.kept(outgrown, false),
            }
        }
    }
}

impl<T> Textures<T> {
    #[cfg(test)]
    pub(in super::super) fn kept_before(&self) -> usize {
        self.before.len()
    }

    #[cfg(test)]
    pub(in super::super) fn blurs_before(&self) -> usize {
        self.before.values().map(|before| before.blurs.len()).sum()
    }

    #[cfg(test)]
    pub(in super::super) fn come_from_the_card(&mut self) {
        self.left.values_mut().for_each(Left::comes_from_the_card);
    }
}

impl<T: Texture + Clone> Textures<T> {
    fn copies_before<R: Edges<TextureId = T>>(
        &mut self,
        renderer: &mut R,
        outgrown: Outgrown,
        holds: impl Fn(&Imported<T>) -> bool,
    ) -> Copied<T> {
        let Some(left) = self.left.get(&outgrown.id).filter(|left| !left.has_gone()) else {
            return Copied::Later;
        };
        let size = length(outgrown.size);
        if left.last().natural != length(outgrown.shows) {
            return Copied::Later;
        }
        let pieces = left.own_pieces(size, outgrown.mixed);
        if pieces.is_empty() {
            return Copied::Later;
        }
        let of: Vec<Shows> = pieces.iter().map(Imported::shows_now).collect();
        let earlier = self.before.get(&outgrown.id);
        let earlier = earlier.filter(|before| before.number == outgrown.number);
        if earlier.is_some_and(|before| before.of == of) {
            return Copied::Later;
        }
        let (behind, mut pieces): (Vec<_>, Vec<_>) = pieces
            .into_iter()
            .partition(|piece| matches!(piece.paint, Paint::Backdrop(_)));
        if !pieces.iter().all(holds) {
            return earlier.map_or(Copied::Later, |_| Copied::Stale);
        }
        let texels = |piece: &Imported<T>| match &piece.paint {
            Paint::Texture(texture) => {
                let part = piece.part(texture).size.to_logical(1.0, piece.turn);
                (part.w / piece.size.w.max(1.0)).max(part.h / piece.size.h.max(1.0))
            }
            _ => 0.0,
        };
        let scale = pieces.iter().map(texels).fold(0.0, f64::max);
        let scale = scale.clamp(1.0, MOST_SCALE);
        let onto = Onto {
            scale,
            ..Onto::upright(
                (size.w * scale).round() as i32,
                (size.h * scale).round() as i32,
            )
        };
        let area = Rectangle::from_size(Size::<i32, Physical>::from((onto.width, onto.height)));
        let mut before = Before {
            number: outgrown.number,
            of,
            blurs: blurs(&behind, size),
            gives: gives(&pieces, self.before.get(&outgrown.id), size),
            size: area.size,
            covers: hides(area, &covers(&pieces, &onto)),
            texture: match pieces.first().map(|piece| &piece.paint) {
                Some(Paint::Texture(texture)) => texture.clone(),
                _ => return Copied::Never,
            },
        };
        self.before
            .retain(|id, before| *id != outgrown.id || before.number != outgrown.number);
        let mut takes = self.room().saturating_add(before.room());
        if takes > self.most {
            return Copied::Never;
        }
        let mut read = false;
        for piece in &mut pieces {
            let Some(part) = piece.needs_an_edge(&onto) else {
                continue;
            };
            let Paint::Texture(texture) = &piece.paint else {
                continue;
            };
            let of = around(part);
            takes = takes.saturating_add(room_for(of));
            if takes > self.most {
                return Copied::Never;
            }
            let mut copied = false;
            let edged = renderer.edged(texture, of, &mut copied);
            self.read |= copied && piece.card;
            let Ok(edged) = edged else {
                return Copied::Never;
            };
            let inside = part.loc - of.loc.to_f64() + smithay::utils::Point::from((1.0, 1.0));
            piece.paint = Paint::Texture(edged);
            piece.part = Some(Rectangle::new(inside, part.size));
            piece.card = false;
        }
        let pieces: Vec<_> = pieces
            .iter()
            .filter_map(|piece| piece.piece(&onto))
            .collect();
        let joined = renderer.joined(None, area, &pieces, &mut read);
        self.read |= read;
        match joined {
            Ok(texture) => {
                before.texture = texture;
                Copied::Done(before)
            }
            Err(_) => Copied::Never,
        }
    }
}

impl<T> Imported<T> {
    fn unrounded(&self) -> Pixels {
        let whole = unrounded(Rectangle::new(self.at, self.size));
        self.kept_of(whole, unrounded)
    }

    fn shows_now(&self) -> Shows {
        let from = self.from.as_ref();
        Shows {
            of: from.map(|from| (from.key.clone(), from.given)),
            part: from.map_or(self.part, |from| from.part),
            turn: self.turn,
            area: Rectangle::new(self.at, self.size),
        }
    }
}

impl<T: Texture> Imported<T> {
    fn needs_an_edge(&self, onto: &Onto) -> Option<Rectangle<f64, Buffer>> {
        let Paint::Texture(texture) = &self.paint else {
            return None;
        };
        let whole = Rectangle::from_size(texture.size()).to_f64();
        let has_one = self.room > 0 && self.from.is_some();
        let part = self.part.filter(|part| *part != whole && !has_one)?;
        let pixels = self.whole(onto);
        let texels = part.size.to_logical(1.0, self.turn);
        let grows = pixels.wide > texels.w + THIN || pixels.high > texels.h + THIN;
        grows.then_some(part)
    }
}

fn shared(share: f64, start: f64, long: f64) -> f64 {
    ((start + share * long) * GRID).round() / GRID
}

impl Portion {
    fn new(part: Pixels, of: Size<f64, Logical>) -> Portion {
        let (wide, high) = (of.w.max(THIN), of.h.max(THIN));
        Portion([
            part.left / wide,
            part.top / high,
            (part.left + part.wide) / wide,
            (part.top + part.high) / high,
        ])
    }

    fn of(self, area: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
        let Portion([left, top, right, bottom]) = self;
        let across = |share: f64| shared(share, area.loc.x, area.size.w);
        let down = |share: f64| shared(share, area.loc.y, area.size.h);
        let (left, top) = (across(left), down(top));
        let size = (across(right) - left, down(bottom) - top);
        Rectangle::new((left, top).into(), size.into())
    }
}

impl Bound {
    fn is(&self, other: &Bound) -> bool {
        let near = |one: f64, other: f64| (one - other).abs() < THIN;
        let starts = near(self.at, other.at) && near(self.span.0, other.span.0);
        starts && (near(self.span.1, other.span.1) || near(self.at, self.span.0))
    }

    fn rounds_as(&self, other: &Bound) -> bool {
        let near = |one: f64, other: f64| (one - other).abs() < THIN;
        let starts = |bound: &Bound| near(bound.at, bound.span.0);
        let ends = |bound: &Bound| near(bound.at, bound.span.0 + bound.span.1);
        let from_one = near(self.span.0, other.span.0);
        let same = from_one && near(self.span.1, other.span.1);
        let both_end = from_one && ends(self) && ends(other);
        same || both_end || (starts(self) && starts(other))
    }
}

impl Spans {
    fn of(area: Rectangle<f64, Logical>, whole: Rectangle<f64, Logical>) -> Spans {
        let across = (whole.loc.x, whole.size.w);
        let down = (whole.loc.y, whole.size.h);
        let bound = |at: f64, span: (f64, f64)| vec![Bound { at, span }];
        Spans([
            bound(area.loc.x, across),
            bound(area.loc.y, down),
            bound(area.loc.x + area.size.w, across),
            bound(area.loc.y + area.size.h, down),
        ])
    }

    fn takes(&mut self, edge: usize, from: &Spans, other: usize) {
        if let (Some(bounds), Some(more)) = (self.0.get_mut(edge), from.0.get(other)) {
            bounds.extend(more);
        }
    }

    fn cut(&mut self, by: &Spans) {
        for edge in 0..4 {
            self.takes(edge, by, edge);
        }
    }

    fn near(self, edges: [f64; 4]) -> Spans {
        let mut edges = edges.into_iter().enumerate();
        Spans(self.0.map(|bounds| {
            let (at, edge) = edges.next().unwrap_or_default();
            let mut close = bounds;
            close.retain(|bound| (bound.at - edge).abs() < CLOSE);
            close.sort_by(|one, other| {
                let order = one.at.total_cmp(&other.at);
                if at >= 2 { order } else { order.reverse() }
            });
            let mut kept: Vec<Bound> = Vec::new();
            for bound in close {
                if !kept.iter().any(|one| one.rounds_as(&bound)) {
                    kept.push(bound);
                }
            }
            if kept.is_empty() {
                kept.push(Bound {
                    at: edge,
                    span: (edge, 0.0),
                });
            }
            kept.truncate(MOST_BOUNDS);
            kept
        }))
    }

    fn is_empty(&self) -> bool {
        let Spans([left, top, right, bottom]) = self;
        let never = |starts: &[Bound], ends: &[Bound]| {
            starts.iter().any(|start| {
                ends.iter().any(|end| {
                    let long = end.at - start.at;
                    long < -GAP || (long < THIN && start.rounds_as(end))
                })
            })
        };
        never(left, right) || never(top, bottom)
    }

    pub(super) fn edges(&self, at: impl Fn(f64, (f64, f64)) -> f64) -> (f64, f64, f64, f64) {
        let Spans([left, top, right, bottom]) = self;
        let put = |bounds: &[Bound], bound: f64, stricter: fn(f64, f64) -> f64| {
            let places = bounds.iter().map(|bound| at(bound.at, bound.span));
            places.fold(bound, stricter)
        };
        (
            put(left, f64::NEG_INFINITY, f64::max),
            put(top, f64::NEG_INFINITY, f64::max),
            put(right, f64::INFINITY, f64::min),
            put(bottom, f64::INFINITY, f64::min),
        )
    }

    fn through(&self, across: impl Fn(f64) -> f64, down: impl Fn(f64) -> f64) -> Spans {
        let Spans([left, top, right, bottom]) = self;
        let goes = |bounds: &[Bound], way: &dyn Fn(f64) -> f64| {
            let bounds = bounds.iter().map(|bound| {
                let (start, long) = bound.span;
                let (start, end) = (way(start), way(start + long));
                Bound {
                    at: way(bound.at),
                    span: (start, end - start),
                }
            });
            bounds.collect()
        };
        Spans([
            goes(left, &across),
            goes(top, &down),
            goes(right, &across),
            goes(bottom, &down),
        ])
    }

    pub(super) fn carried(&self, carried: &Carried) -> Spans {
        let at = |x: f64, y: f64| carried.takes(Rectangle::new((x, y).into(), (0.0, 0.0).into()));
        self.through(|x| at(x, 0.0).loc.x, |y| at(0.0, y).loc.y)
    }
}

impl Seen {
    pub(super) fn new(given: Given, turn: Transform, size: Size<f64, Logical>) -> Seen {
        Seen { given, turn, size }
    }

    fn is(&self, other: &Seen) -> bool {
        let near = |one: f64, other: f64| (one - other).abs() < THIN;
        let sized = near(self.size.w, other.size.w) && near(self.size.h, other.size.h);
        sized && self.given == other.given && self.turn == other.turn
    }
}

impl<T> Imported<T> {
    fn blurs(&self, size: Size<f64, Logical>) -> Option<(Pixels, Spans)> {
        let Paint::Backdrop(behind) = &self.paint else {
            return None;
        };
        let area = Rectangle::new(self.at, self.size);
        let own = || Spans::of(area, self.stretched.unwrap_or(behind.whole));
        let mut spans = self.spans.as_deref().cloned().unwrap_or_else(own);
        if let Some(clip) = &self.clip {
            clip.bounds(&mut spans, behind.whole);
        }
        let copy = Rectangle::from_size(size);
        spans.cut(&Spans::of(copy, copy));
        if spans.is_empty() {
            return None;
        }
        let part = self.unrounded().inside(size);
        Some((part, spans.near(part.edges())))
    }
}

fn blurs<T>(pieces: &[Imported<T>], size: Size<f64, Logical>) -> Vec<Blur> {
    let (wide, high) = (size.w.max(THIN), size.h.max(THIN));
    let blurs = joined(pieces.iter().filter_map(|piece| piece.blurs(size)));
    let blurs = blurs.into_iter().map(|(part, spans)| Blur {
        part: Portion::new(part, size),
        spans: spans.through(|x| x / wide, |y| y / high),
    });
    blurs.collect()
}

fn gives<T: Texture>(
    pieces: &[Imported<T>],
    earlier: Option<&Before<T>>,
    size: Size<f64, Logical>,
) -> Vec<(Seen, Portion)> {
    let mut gives: HashMap<Key, (Seen, Vec<Pixels>)> = HashMap::new();
    let mut adds = |seen: Seen, part: Pixels| {
        let part = part.inside(size);
        if part.wide <= 0.0 || part.high <= 0.0 {
            return;
        }
        match gives.get_mut(&seen.given.key) {
            Some((one, parts)) if one.is(&seen) => {
                let with = |(at, other): (usize, &Pixels)| Some((at, other.with(&part)?));
                match parts.iter().enumerate().find_map(with) {
                    Some((at, both)) => {
                        parts.swap_remove(at);
                        parts.push(both);
                    }
                    None if parts.len() < MOST_PARTS => parts.push(part),
                    None => {}
                }
            }
            Some(one) if one.0.given.given < seen.given.given => *one = (seen, vec![part]),
            Some(_) => {}
            None => drop(gives.insert(seen.given.key.clone(), (seen, vec![part]))),
        }
    };
    for piece in pieces {
        if let Some(from) = &piece.from {
            let seen = Seen::new(from.clone(), piece.turn, piece.size);
            adds(seen, piece.unrounded());
            continue;
        }
        let own = piece.clip.is_none_or(|clip| clip.shows_its_own());
        let Some(earlier) = earlier.filter(|_| own && piece.old.is_some()) else {
            continue;
        };
        let area = Rectangle::new(piece.at, piece.size);
        for (seen, share) in &earlier.gives {
            let part = piece.kept_of(unrounded(share.of(area)), unrounded);
            adds(seen.clone(), part);
        }
    }
    let shares = gives.into_values().flat_map(|(seen, parts)| {
        let parts = parts.into_iter();
        parts.map(move |part| (seen.clone(), Portion::new(part, size)))
    });
    shares.collect()
}

fn unrounded(area: Rectangle<f64, Logical>) -> Pixels {
    Pixels {
        left: area.loc.x,
        top: area.loc.y,
        wide: area.size.w,
        high: area.size.h,
    }
}

fn joined(parts: impl Iterator<Item = (Pixels, Spans)>) -> Vec<(Pixels, Spans)> {
    let mut apart: Vec<(Pixels, Spans)> = Vec::new();
    for (mut part, mut spans) in parts.filter(|(_, spans)| !spans.is_empty()) {
        while let Some((at, both, all)) = apart
            .iter()
            .enumerate()
            .find_map(|(at, one)| meets(one, (&part, &spans)).map(|(both, all)| (at, both, all)))
        {
            apart.swap_remove(at);
            (part, spans) = (both, all);
        }
        apart.push((part, spans));
    }
    if apart.len() > MOST_BLURS {
        apart.retain(|(part, _)| part.wide > THIN && part.high > THIN);
    }
    if apart.len() > MOST_BLURS {
        apart.clear();
    }
    apart
}

fn meets(
    (one, ones): &(Pixels, Spans),
    (other, others): (&Pixels, &Spans),
) -> Option<(Pixels, Spans)> {
    let both = one.with(other)?;
    let near = |one: f64, other: f64| (one - other).abs() < THIN;
    let (Spans(ones), Spans(others)) = (ones, others);
    let mut mine = one.edges().into_iter().zip(ones).enumerate();
    let agree = mine.all(|(at, (edge, bounds))| {
        let theirs = other.edges().into_iter().zip(others).enumerate();
        let mut same_way = theirs.filter(|(way, _)| way % 2 == at % 2);
        same_way.all(|(way, (to, more))| {
            let alike = bounds.len() == more.len() && (way == at || bounds.len() == 1);
            let found = |bound: &Bound| more.iter().any(|one| one.is(bound));
            !near(edge, to) || (alike && bounds.iter().all(found))
        })
    });
    if !agree {
        return None;
    }
    let mut spans = ones.clone();
    let edges = both.edges().into_iter().zip(one.edges());
    for ((bounds, theirs), (edge, own)) in spans.iter_mut().zip(others).zip(edges) {
        if !near(edge, own) {
            bounds.clone_from(theirs);
        }
    }
    Some((both, Spans(spans)))
}

impl Pixels {
    fn inside(&self, size: Size<f64, Logical>) -> Pixels {
        let (left, top) = (self.left.max(0.0), self.top.max(0.0));
        Pixels {
            left,
            top,
            wide: ((self.left + self.wide).min(size.w) - left).max(0.0),
            high: ((self.top + self.high).min(size.h) - top).max(0.0),
        }
    }

    fn edges(&self) -> [f64; 4] {
        let (right, bottom) = (self.left + self.wide, self.top + self.high);
        [self.left, self.top, right, bottom]
    }

    fn with(&self, other: &Pixels) -> Option<Pixels> {
        let near = |one: f64, other: f64| (one - other).abs() < THIN;
        let meets = |one: (f64, f64), other: (f64, f64)| {
            near(one.0 + one.1, other.0) || near(other.0 + other.1, one.0)
        };
        let (across, down) = ((self.left, self.wide), (self.top, self.high));
        let (others_across, others_down) = ((other.left, other.wide), (other.top, other.high));
        let same =
            |one: (f64, f64), other: (f64, f64)| near(one.0, other.0) && near(one.1, other.1);
        let beside = same(down, others_down) && meets(across, others_across);
        let below = same(across, others_across) && meets(down, others_down);
        (beside || below).then(|| Pixels {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            wide: self.wide + if beside { other.wide } else { 0.0 },
            high: self.high + if below { other.high } else { 0.0 },
        })
    }
}

impl<T: Clone> Left<T> {
    fn own_pieces(&self, size: Size<f64, Logical>, mixed: bool) -> Vec<Imported<T>> {
        let last = self.last();
        let is_a_picture = |piece: &&Imported<T>| matches!(piece.paint, Paint::Texture(_));
        let new = |piece: &&Imported<T>| is_a_picture(piece) && piece.old.is_none();
        let Some(first) = self.pieces().find(new) else {
            return Vec::new();
        };
        let drawn = first.stretched.unwrap_or(last.window).size;
        let whole = Size::from((
            size.w * drawn.w / last.natural.w.max(1.0),
            size.h * drawn.h / last.natural.h.max(1.0),
        ));
        let natural = Carried {
            from: Rectangle::new(last.window.loc, whole),
            to: Rectangle::from_size(size),
            moves: false,
            grows: None,
            before: None,
        };
        let own = |piece: &&Imported<T>| {
            let counts = is_a_picture(piece)
                || matches!(piece.paint, Paint::Backdrop(behind) if behind.by != By::Manager);
            counts && (mixed || piece.old.is_none())
        };
        self.pieces()
            .filter(own)
            .map(|piece| {
                let bounds = natural.takes(Rectangle::new(piece.at, piece.size));
                let backdrop = match piece.paint {
                    Paint::Backdrop(behind) => Some(behind),
                    _ => None,
                };
                let whole = backdrop.map_or(last.window, |behind| behind.whole);
                let of = piece.stretched.unwrap_or(whole);
                let is_new = piece.old.is_none();
                let clip = match piece.clip.filter(|_| !is_new) {
                    Some(clip) => Some(Clip {
                        frame: natural.to,
                        ..clip.carried(&natural)
                    }),
                    None => (is_new && mixed).then(|| Clip {
                        frame: natural.takes(of),
                        beside: None,
                    }),
                };
                let spans = piece.spans.as_ref();
                let mut opaque = piece.opaque.clone();
                for part in &mut opaque {
                    *part = within(*part, piece.size, bounds.size);
                }
                Imported {
                    at: bounds.loc,
                    size: bounds.size,
                    stretched: (is_new || backdrop.is_some()).then(|| natural.takes(of)),
                    spans: spans.map(|spans| Arc::new(spans.carried(&natural))),
                    paint: backdrop.map_or_else(
                        || piece.paint.clone(),
                        |behind| {
                            Paint::Backdrop(Behind {
                                whole: natural.takes(behind.whole),
                                ..behind
                            })
                        },
                    ),
                    clip,
                    sheet: None,
                    cut: None,
                    look: super::Look {
                        opacity: piece.weight,
                        ..super::Look::PLAIN
                    },
                    opaque,
                    ..piece.clone()
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part([left, top, wide, high]: [i32; 4]) -> Pixels {
        let [left, top, wide, high] = [left, top, wide, high].map(f64::from);
        Pixels {
            left,
            top,
            wide,
            high,
        }
    }

    #[test]
    fn parts_that_make_one_rectangle_are_one_and_too_many_are_none() {
        let whole = [[0, 0, 30, 10], [30, 0, 10, 20], [0, 10, 30, 10]];
        let joined = |parts: &[Pixels]| -> Vec<Pixels> {
            let whole = Rectangle::from_size((40.0, 20.0).into());
            let parts = parts.iter().map(|part| {
                let area =
                    Rectangle::new((part.left, part.top).into(), (part.wide, part.high).into());
                (*part, Spans::of(area, whole))
            });
            joined(parts).into_iter().map(|(part, _)| part).collect()
        };
        let joined_up = joined(&whole.map(part));
        let [one] = joined_up.as_slice() else {
            panic!("{joined_up:?}");
        };
        assert_eq!(
            [one.left, one.top, one.wide, one.high],
            [0.0, 0.0, 40.0, 20.0]
        );
        assert!(joined(&[[5, 5, 0, 9], [5, 5, 9, 0]].map(part)).is_empty());
        let apart = |count: i32| {
            let parts: Vec<Pixels> = (0..count).map(|at| part([at * 3, 0, 1, 1])).collect();
            joined(&parts).len()
        };
        assert_eq!((apart(256), apart(257)), (256, 0));
    }
}

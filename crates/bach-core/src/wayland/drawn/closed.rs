use std::sync::Arc;

use bach_model::{Closing, WindowId, premultiplied};
use smithay::backend::renderer::{Color32F, Texture};
use smithay::utils::{Logical, Point, Rectangle};

use super::super::Server;
use super::super::edged::{Edges, around, room_for};
use super::super::rounded::Look;
use super::{
    At, Capture, Carried, Cut, Given, Imported, Key, Paint, Picture, Source, Textures, beside,
    framed, shaded, solid, within,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Closed {
    pub(super) of: WindowId,
    to: Rectangle<f64, Logical>,
    come: f32,
    look: Look,
    border: Option<[Color32F; 2]>,
    glow: Option<Color32F>,
    unseen: bool,
    real: bool,
}

pub(super) struct Left<T> {
    last: Cut,
    pieces: Vec<Imported<T>>,
    gone: Option<u64>,
}

pub(super) fn picture(closing: &Closing, corner: At, real: bool) -> Picture {
    let to = framed(closing.frame, corner);
    let tints = closing.tints;
    let closed = Closed {
        of: closing.id,
        to,
        come: tints.come as f32,
        look: Look {
            light: tints.light as f32,
            opacity: tints.opacity as f32,
        },
        border: tints
            .border
            .map(|colors| colors.map(|color| shaded(color, 1.0))),
        glow: tints
            .halo
            .map(|halo| shaded(premultiplied(solid(halo).color), tints.glow)),
        unseen: closing.unseen,
        real,
    };
    beside(None, to, Source::Closed(closed))
}

impl Server {
    pub fn keeps_the_closed<R: Edges>(
        &mut self,
        renderer: &mut R,
        textures: &mut Textures<R::TextureId>,
    ) where
        R::TextureId: Clone,
    {
        if !self.motions.closes() {
            return;
        }
        let leaves = |id| self.motions.leaves(id);
        textures.lets_go(renderer, leaves, |from, by_the_card| match &from.key {
            Key::Surface(surface) => self.still_holds(surface, from.given, by_the_card),
            Key::Arrow(_) => false,
        });
        self.motions.closes_only(|id| textures.has_let_go(id));
    }
}

impl<T> Left<T> {
    pub(super) fn of(last: Cut) -> Left<T> {
        Left {
            last,
            pieces: Vec::new(),
            gone: None,
        }
    }

    pub(super) fn last(&self) -> &Cut {
        &self.last
    }

    pub(super) fn has_gone(&self) -> bool {
        self.gone.is_some()
    }

    pub(super) fn gone_for(&self, close: Option<u64>) -> bool {
        self.gone == close
    }

    #[cfg(test)]
    pub(super) fn comes_from_the_card(&mut self) {
        self.pieces.iter_mut().for_each(|piece| piece.card = true);
    }

    pub(super) fn pieces(&self) -> impl Iterator<Item = &Imported<T>> {
        self.pieces.iter()
    }

    #[cfg(test)]
    pub(super) fn textures(&self) -> impl Iterator<Item = &T> {
        self.pieces.iter().filter_map(|piece| match &piece.paint {
            Paint::Texture(texture) => Some(texture),
            _ => None,
        })
    }
}

impl<T: Clone> Left<T> {
    pub(super) fn keeps(&mut self, piece: &Imported<T>) {
        self.pieces.push(Imported {
            last: None,
            sheet: None,
            copied: false,
            counted: false,
            moves: true,
            ..piece.clone()
        });
    }

    pub(super) fn shows(&self, closed: &Closed) -> impl Iterator<Item = Imported<T>> {
        let pieces = self.pieces.iter().filter(|piece| !piece.is_overruled());
        pieces.cloned().map(|piece| self.placed(piece, closed))
    }

    pub(super) fn lets_go<R>(
        &mut self,
        renderer: &mut R,
        close: u64,
        room: (&mut u64, u64),
        holds: &impl Fn(&Given, bool) -> bool,
        read: &mut bool,
    ) -> bool
    where
        R: Edges<TextureId = T>,
        T: Texture,
    {
        if self.gone.is_none() {
            let copied = self.copies(renderer, room, holds, read);
            self.gone = copied.map(|()| close);
        }
        self.has_gone()
    }

    fn copies<R>(
        &mut self,
        renderer: &mut R,
        (room, most): (&mut u64, u64),
        holds: &impl Fn(&Given, bool) -> bool,
        read: &mut bool,
    ) -> Option<()>
    where
        R: Edges<TextureId = T>,
        T: Texture,
    {
        let held = |piece: &Imported<T>| {
            let from = piece.from.as_ref();
            from.map_or(!piece.card, |from| holds(from, piece.card))
        };
        if !self.pieces.iter().all(held) {
            return None;
        }
        let mut taken = *room;
        for piece in &mut self.pieces {
            let Paint::Texture(texture) = &piece.paint else {
                continue;
            };
            if !piece.card && (piece.part.is_none() || piece.room > 0) {
                continue;
            }
            let part = piece.part(texture);
            let texels = around(part);
            let takes = room_for(texels);
            taken = taken.checked_add(takes).filter(|taken| *taken <= most)?;
            let mut copied = false;
            let copy = renderer.edged(texture, texels, &mut copied);
            *read |= copied && piece.card;
            let inside = part.loc - texels.loc.to_f64() + Point::from((1.0, 1.0));
            piece.part = Some(Rectangle::new(inside, part.size));
            piece.paint = Paint::Texture(copy.ok()?);
            piece.card = false;
            piece.room = takes;
            piece.from = None;
        }
        *room = taken;
        Some(())
    }

    fn placed(&self, mut piece: Imported<T>, closed: &Closed) -> Imported<T> {
        let last = self.last;
        let carried = Carried {
            from: last.window,
            to: closed.to,
            moves: true,
            grows: None,
            before: None,
        };
        let look = Look {
            opacity: closed.look.opacity * closed.come,
            ..closed.look
        };
        piece.clip = piece.clip.map(|clip| clip.carried(&carried));
        let bounds = carried.takes(Rectangle::new(piece.at, piece.size));
        if closed.look.opacity < 1.0 {
            piece.opaque.clear();
        }
        for part in &mut piece.opaque {
            *part = within(*part, piece.size, bounds.size);
        }
        piece.opaque.retain(|part| !part.is_empty());
        piece.at = bounds.loc;
        piece.size = bounds.size;
        if piece.stretched.is_some() || carried.from.size != carried.to.size {
            let of = piece.stretched.map(|of| carried.takes(of));
            piece.stretched = Some(of.unwrap_or(carried.to));
        }
        let spans = piece.spans.take();
        piece.spans = spans.map(|spans| Arc::new(spans.carried(&carried)));
        match &mut piece.paint {
            Paint::Backdrop(behind) => {
                behind.whole = carried.takes(behind.whole);
                behind.within = carried.takes(behind.within);
                behind.real &= closed.real;
            }
            Paint::Border(edge) => edge.colors = closed.border.unwrap_or(edge.colors),
            Paint::Halo(around) => {
                if let Some(edge) = &mut around.edge {
                    edge.colors = closed.border.unwrap_or(edge.colors);
                }
                around.glow.color = closed.glow.unwrap_or(around.glow.color);
            }
            _ => {}
        }
        piece.from = None;
        piece.holds.clear();
        piece.look = Look {
            opacity: look.opacity * piece.weight,
            ..look
        };
        if closed.unseen {
            piece.capture = Capture::Black;
        }
        piece.cut = Some(Cut {
            window: closed.to,
            look,
            opened: closed.look,
            come: closed.come,
            ..last
        });
        piece
    }
}

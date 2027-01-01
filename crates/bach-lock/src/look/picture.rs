use std::rc::Rc;

use bach_kit::window::Dots;
use tiny_skia::Pixmap;

use super::around::{Place, Spot};
use super::backdrop::Backdrop;

pub(super) struct Stamp {
    pub left: i32,
    pub top: i32,
    pub pixmap: Pixmap,
}

impl Stamp {
    fn area(&self, size: (u32, u32)) -> Option<Dots> {
        let along = |start: i32, length: u32, most: u32| {
            let from = i64::from(start).clamp(0, i64::from(most));
            let to = (i64::from(start) + i64::from(length)).clamp(0, i64::from(most));
            let from = u32::try_from(from).ok()?;
            let length = u32::try_from(to).ok()?.checked_sub(from)?;
            (length > 0).then_some((from, length))
        };
        let (x, width) = along(self.left, self.pixmap.width(), size.0)?;
        let (y, height) = along(self.top, self.pixmap.height(), size.1)?;
        Some(Dots {
            x,
            y,
            width,
            height,
        })
    }

    fn lies_over(&self, area: Dots, out: &mut [u8]) {
        let row = area.width as usize * 4;
        let own = self.pixmap.width() as usize * 4;
        let (Ok(x), Ok(y)) = (i32::try_from(area.x), i32::try_from(area.y)) else {
            return;
        };
        let (right, down) = (self.left.saturating_sub(x), self.top.saturating_sub(y));
        let past = |distance: i32| usize::try_from(distance).unwrap_or(0);
        let rows = out.chunks_exact_mut(row).skip(past(down));
        let own_rows = self
            .pixmap
            .data()
            .chunks_exact(own)
            .skip(past(down.saturating_neg()));
        for (under, over) in rows.zip(own_rows) {
            let under = under.as_chunks_mut::<4>().0.iter_mut().skip(past(right));
            let over = over
                .as_chunks::<4>()
                .0
                .iter()
                .skip(past(right.saturating_neg()));
            for ([blue, green, red, _], &[r, g, b, alpha]) in under.zip(over) {
                if alpha == 0 {
                    continue;
                }
                let left = 255 - u32::from(alpha);
                let joined = |under: u8, over: u8| {
                    let kept = (u32::from(under) * left + 127) / 255;
                    u8::try_from(kept + u32::from(over)).unwrap_or(u8::MAX)
                };
                *blue = joined(*blue, b);
                *green = joined(*green, g);
                *red = joined(*red, r);
            }
        }
    }
}

#[derive(Clone)]
pub struct Picture {
    pub(super) size: (u32, u32),
    pub(super) backdrop: Rc<Backdrop>,
    pub(super) stamps: Vec<Rc<Stamp>>,
    pub(super) spots: Rc<[(Option<Spot>, Place)]>,
    pub(super) first: Option<usize>,
}

impl Picture {
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        let mut spots = self.spots.iter();
        spots.find(|(_, place)| place.holds(x, y))?.0
    }

    pub fn whole(&self) -> Dots {
        Dots::whole(self.size)
    }

    pub fn changed_since(&self, before: Option<&Self>) -> Vec<Dots> {
        let Some(before) = before
            .filter(|before| before.size == self.size)
            .filter(|before| Rc::ptr_eq(&before.backdrop, &self.backdrop))
        else {
            return vec![self.whole()];
        };
        let missing = |stamp: &&Rc<Stamp>, there: &[Rc<Stamp>]| {
            !there.iter().any(|other| Rc::ptr_eq(stamp, other))
        };
        let gone = before
            .stamps
            .iter()
            .filter(|stamp| missing(stamp, &self.stamps));
        let new = self
            .stamps
            .iter()
            .filter(|stamp| missing(stamp, &before.stamps));
        let mut areas = Vec::new();
        for area in gone.chain(new).filter_map(|stamp| stamp.area(self.size)) {
            if !areas.contains(&area) {
                areas.push(area);
            }
        }
        areas
    }

    pub fn dots(&self, area: Dots) -> Vec<u8> {
        let mut out = self.backdrop.spread(self.size, area);
        if !out.is_empty() {
            for stamp in &self.stamps {
                stamp.lies_over(area, &mut out);
            }
        }
        out
    }
}

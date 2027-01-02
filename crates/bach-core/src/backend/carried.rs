use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer as _, Fourcc};
use smithay::backend::renderer::{Bind, ExportMem};
use smithay::utils::{Buffer, Physical, Rectangle, Size};

use crate::backend::beside::{Changes, PIXEL, copies};
use crate::backend::dumb::{Label, Memory};
use crate::backend::showing::Part;

#[derive(Debug, PartialEq, Eq)]
struct Copy {
    rows: Vec<u8>,
    number: Option<u64>,
    changed: Part,
}

struct Reading {
    copy: Copy,
    lacks: Part,
    number: u64,
    changed: Part,
}

#[derive(Default)]
struct Copies {
    free: Vec<Copy>,
    away: Option<u64>,
    changes: Changes,
}

impl Copies {
    fn picks(&mut self, whole: Part, changed: Part) -> Reading {
        let number = self.changes.adds(changed);
        let newest = (0..self.free.len())
            .max_by_key(|index| self.free.get(*index).and_then(|copy| copy.number));
        let copy = match newest {
            Some(index) => self.free.swap_remove(index),
            None => Copy {
                rows: vec![0; whole.width * whole.height * PIXEL],
                number: None,
                changed: Part::default(),
            },
        };
        Reading {
            lacks: self.changes.since(copy.number).unwrap_or(whole),
            copy,
            number,
            changed,
        }
    }

    fn sends(&mut self, copy: Copy) -> (Vec<u8>, Part) {
        self.away = copy.number;
        (copy.rows, copy.changed)
    }

    fn back(&mut self, whole: Part, rows: Vec<u8>) {
        if rows.len() == whole.width * whole.height * PIXEL {
            self.free.push(Copy {
                rows,
                number: self.away.take(),
                changed: Part::default(),
            });
        }
    }
}

pub struct Carried<R: ExportMem> {
    sheet: Dmabuf,
    label: Label,
    memory: Memory,
    copies: Copies,
    asked: Option<(R::TextureMapping, Reading)>,
    ready: Option<Copy>,
    unseen: bool,
    painted: bool,
}

impl<R> Carried<R>
where
    R: ExportMem + Bind<Dmabuf>,
    R::Error: std::fmt::Display,
{
    pub fn onto(sheet: Dmabuf) -> Self {
        Self {
            sheet,
            label: Label::default(),
            memory: Memory::default(),
            copies: Copies::default(),
            asked: None,
            ready: None,
            unseen: true,
            painted: false,
        }
    }

    pub fn next_buffer_with<T>(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> T,
    ) -> (Dmabuf, T) {
        (self.sheet.clone(), reads(&mut self.memory, &self.label))
    }

    pub fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        says(&mut self.memory, &self.label);
    }

    pub fn forgets(&mut self) {
        self.memory.forgets();
        let asked = self.asked.take().map(|(_, reading)| reading.copy);
        self.copies.free.extend(asked);
        self.copies.free.extend(self.ready.take());
    }

    pub fn holds(&mut self, unseen: bool) {
        self.unseen = unseen;
        self.painted = false;
    }

    pub fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        self.painted.then(|| (self.sheet.clone(), self.unseen))
    }

    pub fn asks(
        &mut self,
        renderer: &mut R,
        only: Option<Rectangle<i32, Physical>>,
    ) -> Result<(), String> {
        self.painted = true;
        let whole = part_of(self.sheet.size());
        let changed = region(only, self.sheet.size()).map(of);
        let reading = self.copies.picks(whole, changed.unwrap_or_default());
        let copied = self.copied(renderer, reading.lacks);
        match copied {
            Ok(copy) => self.asked = Some((copy, reading)),
            Err(why) => {
                self.copies.free.push(reading.copy);
                return Err(why);
            }
        }
        Ok(())
    }

    fn copied(&mut self, renderer: &mut R, part: Part) -> Result<R::TextureMapping, String> {
        let target = renderer
            .bind(&mut self.sheet)
            .map_err(|e| format!("cannot read a finished picture: {e}"))?;
        renderer
            .copy_framebuffer(&target, read_from(part), Fourcc::Argb8888)
            .map_err(|e| format!("cannot copy a finished picture: {e}"))
    }

    pub fn takes(&mut self, renderer: &mut R) -> Result<(), String> {
        let (read, reading) = self.asked.take().ok_or("no picture was copied")?;
        let Reading {
            copy: Copy { mut rows, .. },
            lacks,
            number,
            changed,
        } = reading;
        let stride = part_of(self.sheet.size()).width * PIXEL;
        let pixels = renderer
            .map_texture(&read)
            .map_err(|e| format!("cannot read the copy of a finished picture: {e}"))?;
        copies(
            (pixels, lacks.width * PIXEL, (0, 0)),
            (&mut rows, stride),
            lacks,
        );
        self.ready = Some(Copy {
            rows,
            number: Some(number),
            changed,
        });
        Ok(())
    }

    pub fn sends(&mut self) -> Option<(Vec<u8>, Part)> {
        let ready = self.ready.take()?;
        Some(self.copies.sends(ready))
    }

    pub fn back(&mut self, rows: Vec<u8>) {
        self.copies.back(part_of(self.sheet.size()), rows);
    }
}

fn region(
    only: Option<Rectangle<i32, Physical>>,
    size: Size<i32, Buffer>,
) -> Option<Rectangle<i32, Buffer>> {
    let whole = Rectangle::from_size(size);
    let Some(only) = only else {
        return Some(whole);
    };
    let only = Rectangle::new(
        (only.loc.x, only.loc.y).into(),
        (only.size.w, only.size.h).into(),
    );
    whole.intersection(only)
}

pub fn at(part: Part) -> Rectangle<i32, Physical> {
    let Rectangle { loc, size } = read_from(part);
    Rectangle::new((loc.x, loc.y).into(), (size.w, size.h).into())
}

fn read_from(part: Part) -> Rectangle<i32, Buffer> {
    let whole = |number: usize| i32::try_from(number).unwrap_or(0);
    Rectangle::new(
        (whole(part.x), whole(part.y)).into(),
        (whole(part.width).max(1), whole(part.height).max(1)).into(),
    )
}

pub fn part(only: Rectangle<i32, Physical>, size: Size<i32, Buffer>) -> Part {
    region(Some(only), size).map(of).unwrap_or_default()
}

fn of(region: Rectangle<i32, Buffer>) -> Part {
    let whole = |number: i32| usize::try_from(number).unwrap_or(0);
    Part {
        x: whole(region.loc.x),
        y: whole(region.loc.y),
        width: whole(region.size.w),
        height: whole(region.size.h),
    }
}

pub fn part_of(size: Size<i32, Buffer>) -> Part {
    of(Rectangle::from_size(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_in_which_nothing_changed_has_an_empty_part() {
        let size = Size::from((1920, 1080));
        let at = |only: Option<((i32, i32), (i32, i32))>| {
            let only = only.map(|(loc, size)| Rectangle::new(loc.into(), size.into()));
            region(only, size).map(of)
        };
        let of = |x, y, width, height| {
            Some(Part {
                x,
                y,
                width,
                height,
            })
        };
        assert_eq!(at(None), of(0, 0, 1920, 1080));
        assert_eq!(at(Some(((1900, 10), (50, 20)))), of(1900, 10, 20, 20));
        assert_eq!(at(Some(((0, 0), (0, 0)))), None);
        assert_eq!(read_from(Part::default()).size, Size::from((1, 1)));
    }

    #[test]
    fn a_copy_that_was_passed_over_gets_what_changed_meanwhile_too() {
        let row = |y, height| Part {
            x: 0,
            y,
            width: 4,
            height,
        };
        let whole = row(0, 9);
        let mut copies = Copies::default();
        let reads = |copies: &mut Copies, changed: Part| {
            let Reading {
                mut copy,
                lacks,
                number,
                changed,
            } = copies.picks(whole, changed);
            (copy.number, copy.changed) = (Some(number), changed);
            (copy, lacks)
        };
        let (first, lacks) = reads(&mut copies, row(0, 1));
        assert_eq!(lacks, whole);
        let (rows, _) = copies.sends(first);
        let (second, lacks) = reads(&mut copies, row(2, 1));
        assert_eq!(lacks, whole);
        copies.back(whole, rows);
        let (rows, changed) = copies.sends(second);
        assert_eq!(changed, row(2, 1));
        let (third, lacks) = reads(&mut copies, row(4, 1));
        assert_eq!(lacks, row(2, 3));
        copies.back(whole, rows);
        copies.free.push(third);
        let (fourth, lacks) = reads(&mut copies, row(8, 1));
        assert_eq!(lacks, row(8, 1));
        let held = copies.free.len();
        let (_, _) = copies.sends(fourth);
        copies.back(whole, vec![0; 4]);
        assert_eq!(copies.free.len(), held);
    }
}

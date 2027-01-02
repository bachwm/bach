use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer as _, Fourcc};
use smithay::backend::renderer::{Bind, ExportMem};
use smithay::utils::{Buffer, Physical, Rectangle, Size};

use crate::backend::beside::{PIXEL, copies};
use crate::backend::dumb::{Label, Memory};
use crate::backend::showing::Part;

pub struct Carried<R: ExportMem> {
    sheet: Dmabuf,
    label: Label,
    memory: Memory,
    rows: Option<Vec<u8>>,
    asked: Option<(R::TextureMapping, Part)>,
    unseen: Option<bool>,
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
            rows: None,
            asked: None,
            unseen: None,
        }
    }

    pub fn next_buffer_with<T>(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> T,
    ) -> (Dmabuf, T) {
        if self.rows.is_none() {
            self.memory.forgets();
        }
        (self.sheet.clone(), reads(&mut self.memory, &self.label))
    }

    pub fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        says(&mut self.memory, &self.label);
    }

    pub fn forgets(&mut self) {
        self.memory.forgets();
        self.asked = None;
    }

    pub fn holds(&mut self, unseen: bool) {
        self.unseen = Some(unseen);
    }

    pub fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        Some((self.sheet.clone(), self.unseen?))
    }

    pub fn asks(
        &mut self,
        renderer: &mut R,
        only: Option<Rectangle<i32, Physical>>,
    ) -> Result<(), String> {
        let region = region(only, self.sheet.size());
        let one_dot = Rectangle::from_size((1, 1).into());
        let target = renderer
            .bind(&mut self.sheet)
            .map_err(|e| format!("cannot read a finished picture: {e}"))?;
        let copy = renderer
            .copy_framebuffer(&target, region.unwrap_or(one_dot), Fourcc::Argb8888)
            .map_err(|e| format!("cannot copy a finished picture: {e}"))?;
        self.asked = Some((copy, region.map(part).unwrap_or_default()));
        Ok(())
    }

    pub fn taken(&mut self, renderer: &mut R) -> Result<(Vec<u8>, Part), String> {
        let (copy, part) = self.asked.take().ok_or("no picture was copied")?;
        let size = part_of(self.sheet.size());
        let stride = size.width * PIXEL;
        let mut rows = self
            .rows
            .take()
            .unwrap_or_else(|| vec![0; stride * size.height]);
        let pixels = renderer
            .map_texture(&copy)
            .map_err(|e| format!("cannot read the copy of a finished picture: {e}"))?;
        copies(
            (pixels, part.width * PIXEL, (0, 0)),
            (&mut rows, stride),
            part,
        );
        Ok((rows, part))
    }

    pub fn back(&mut self, rows: Vec<u8>) {
        let size = part_of(self.sheet.size());
        if rows.len() == size.width * size.height * PIXEL {
            self.rows = Some(rows);
        }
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

fn part(region: Rectangle<i32, Buffer>) -> Part {
    let whole = |number: i32| usize::try_from(number).unwrap_or(0);
    Part {
        x: whole(region.loc.x),
        y: whole(region.loc.y),
        width: whole(region.size.w),
        height: whole(region.size.h),
    }
}

fn part_of(size: Size<i32, Buffer>) -> Part {
    part(Rectangle::from_size(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_in_which_nothing_changed_has_an_empty_part() {
        let size = Size::from((1920, 1080));
        let at = |only: Option<((i32, i32), (i32, i32))>| {
            let only = only.map(|(loc, size)| Rectangle::new(loc.into(), size.into()));
            region(only, size).map(part)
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
    }
}

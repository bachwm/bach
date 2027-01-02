use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer as _, Fourcc};
use smithay::backend::renderer::{Bind, ExportMem};
use smithay::utils::{Buffer, Physical, Rectangle};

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
        let whole = Rectangle::from_size(self.sheet.size());
        let region: Rectangle<i32, Buffer> = match only {
            Some(only) => Rectangle::new(
                (only.loc.x, only.loc.y).into(),
                (only.size.w, only.size.h).into(),
            )
            .intersection(whole)
            .ok_or("the part that changed is not on the screen")?,
            None => whole,
        };
        let target = renderer
            .bind(&mut self.sheet)
            .map_err(|e| format!("cannot read a finished picture: {e}"))?;
        let copy = renderer
            .copy_framebuffer(&target, region, Fourcc::Argb8888)
            .map_err(|e| format!("cannot copy a finished picture: {e}"))?;
        self.asked = Some((copy, part(region)));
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

fn part(region: Rectangle<i32, Buffer>) -> Part {
    let whole = |number: i32| usize::try_from(number).unwrap_or(0);
    Part {
        x: whole(region.loc.x),
        y: whole(region.loc.y),
        width: whole(region.size.w),
        height: whole(region.size.h),
    }
}

fn part_of(size: smithay::utils::Size<i32, Buffer>) -> Part {
    part(Rectangle::from_size(size))
}

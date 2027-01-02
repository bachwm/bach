use std::time::{Duration, Instant};

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::gbm::GbmDevice;
use smithay::backend::allocator::{Buffer as _, Fourcc, Modifier};
use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Bind as _, Blit as _, ImportDma, TextureFilter};
use smithay::utils::{Physical, Rectangle, Size, Transform};

use crate::backend::beside::Changes;
use crate::backend::carried::{at, part, part_of};
use crate::backend::dumb::{Label, Memory, Unshown};
use crate::backend::gpu;
use crate::backend::showing::Part;

const PATIENCE: Duration = Duration::from_secs(1);
const LOOK_AGAIN: Duration = Duration::from_micros(200);

struct Lent {
    buffer: Dmabuf,
    number: Option<u64>,
}

type Makes = Box<dyn Fn() -> Result<Dmabuf, String>>;

pub struct Fetched {
    sheet: Dmabuf,
    label: Label,
    memory: Memory,
    makes: Makes,
    changes: Changes,
    free: Option<Lent>,
    ready: Option<(Lent, Part)>,
    away: Option<Lent>,
    unseen: bool,
    painted: bool,
}

impl Fetched {
    pub fn from(sheet: Dmabuf, makes: Makes) -> Result<Self, String> {
        let first = Lent {
            buffer: makes()?,
            number: None,
        };
        Ok(Self {
            sheet,
            label: Label::default(),
            memory: Memory::default(),
            makes,
            changes: Changes::default(),
            free: Some(first),
            ready: None,
            away: None,
            unseen: true,
            painted: false,
        })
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
        if let Some((lent, _)) = self.ready.take() {
            self.free = Some(lent);
        }
    }

    pub fn holds(&mut self, unseen: bool) {
        self.unseen = unseen;
        self.painted = false;
    }

    pub fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        self.painted.then(|| (self.sheet.clone(), self.unseen))
    }

    pub fn copies(
        &mut self,
        renderer: &mut GlesRenderer,
        only: Option<Rectangle<i32, Physical>>,
    ) -> Result<(), String> {
        self.painted = true;
        let mut from = self.sheet.clone();
        let (mut to, lacks) = self.picks(only)?;
        let from = renderer
            .bind(&mut from)
            .map_err(|e| format!("cannot read a finished picture: {e}"))?;
        let mut to = renderer
            .bind(&mut to)
            .map_err(|e| format!("cannot draw into a picture to fetch: {e}"))?;
        renderer
            .blit(&from, &mut to, at(lacks), at(lacks), TextureFilter::Nearest)
            .map(drop)
            .map_err(|e| format!("cannot copy a finished picture: {e}"))
    }

    fn picks(&mut self, only: Option<Rectangle<i32, Physical>>) -> Result<(Dmabuf, Part), String> {
        let whole = part_of(self.sheet.size());
        let changed = only.map_or(whole, |only| part(only, self.sheet.size()));
        let lent = match self.free.take() {
            Some(lent) => lent,
            None => Lent {
                buffer: (self.makes)()?,
                number: None,
            },
        };
        let number = Some(self.changes.adds(changed));
        let lacks = self.changes.since(lent.number).unwrap_or(whole);
        let buffer = lent.buffer.clone();
        self.ready = Some((Lent { number, ..lent }, changed));
        Ok((buffer, lacks))
    }

    pub fn sends(&mut self) -> Option<(Dmabuf, Part)> {
        let (lent, changed) = self.ready.take()?;
        let buffer = lent.buffer.clone();
        self.away = Some(lent);
        Some((buffer, changed))
    }

    pub fn back(&mut self, buffer: &Dmabuf, fetched: bool) {
        let back = self.away.take_if(|lent| lent.buffer == *buffer);
        self.free = back.filter(|_| fetched).or(self.free.take());
    }
}

pub struct Fetcher {
    pub drawing: gpu::Drawing,
    pub gbm: GbmDevice<DrmDeviceFd>,
}

impl Fetcher {
    pub fn on(fd: &DrmDeviceFd) -> Result<Self, String> {
        let gbm = GbmDevice::new(fd.clone())
            .map_err(|e| format!("cannot reach the buffers of the graphics card: {e}"))?;
        let drawing = gpu::Drawing::with(gbm.clone(), |_| Ok(()))?;
        Ok(Self { drawing, gbm })
    }

    pub fn reads(&self, code: Fourcc) -> bool {
        let readable = self.drawing.readable();
        let mut readable = readable.iter().filter(|format| format.code == code);
        readable.any(|format| format.modifier == Modifier::Linear)
    }

    pub fn fetches(
        &mut self,
        from: &Dmabuf,
        to: &mut Dmabuf,
        changed: Part,
        still: &dyn Fn() -> bool,
    ) -> Result<(), Unshown> {
        if self.drawing.reset()? != gpu::Reset::None {
            return Err("its graphics driver was restarted".to_string().into());
        }
        let renderer = self.drawing.renderer();
        let picture = renderer
            .import_dmabuf(from, None)
            .map_err(|e| format!("cannot read the picture of the other card: {e}"))?;
        let size = Size::<i32, Physical>::from((from.size().w, from.size().h));
        let whole = Rectangle::from_size(size);
        let begun = Instant::now();
        let done = gpu::painted(
            renderer,
            to,
            size,
            |frame| {
                frame
                    .render_texture_from_to(
                        &picture,
                        Rectangle::from_size(from.size()).to_f64(),
                        whole,
                        &[at(changed)],
                        &[whole],
                        Transform::Normal,
                        1.0,
                        None,
                        &[],
                    )
                    .map_err(|e| format!("cannot fetch the picture of the other card: {e}"))
            },
            gpu::fence,
        )
        .map_err(|unpainted| match unpainted {
            gpu::Unpainted::Failed(why) => why,
            gpu::Unpainted::NoFence => gpu::NO_SYNC.to_string(),
        })?;
        while !done.is_reached() {
            if !still() {
                return Err(Unshown::Busy);
            }
            if begun.elapsed() > PATIENCE {
                return Err(gpu::UNFINISHED.to_string().into());
            }
            std::thread::sleep(LOOK_AGAIN);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use smithay::backend::allocator::dmabuf::DmabufFlags;

    use super::*;

    fn buffer() -> Result<Dmabuf, String> {
        let size = Size::<i32, smithay::utils::Buffer>::from((8, 8));
        let (code, rows, flags) = (Fourcc::Xrgb8888, Modifier::Linear, DmabufFlags::empty());
        let mut buffer = Dmabuf::builder(size, code, rows, flags);
        let file = std::fs::File::open("/dev/null").map_err(|e| e.to_string())?;
        assert!(buffer.add_plane(std::os::fd::OwnedFd::from(file), 0, 32));
        buffer.build().ok_or_else(|| "no buffer".to_string())
    }

    fn fetched() -> Fetched {
        Fetched::from(buffer().unwrap(), Box::new(buffer)).unwrap()
    }

    fn row(y: usize, height: usize) -> Part {
        Part {
            x: 0,
            y,
            width: 8,
            height,
        }
    }

    fn sends(fetched: &mut Fetched, changed: Part) -> (Dmabuf, Part) {
        let (picked, lacks) = fetched.picks(Some(at(changed))).unwrap();
        let (sent, says) = fetched.sends().unwrap();
        assert!(picked == sent);
        assert_eq!(says, changed);
        (sent, lacks)
    }

    #[test]
    fn a_buffer_that_was_passed_over_gets_what_changed_meanwhile_too() {
        let mut fetched = fetched();
        let (first, lacks) = sends(&mut fetched, row(0, 1));
        assert_eq!(lacks, row(0, 8));
        let (second, lacks) = {
            let picked = fetched.picks(Some(at(row(2, 1)))).unwrap();
            fetched.back(&first, true);
            fetched.sends().unwrap();
            picked
        };
        assert!(first != second);
        assert_eq!(lacks, row(0, 8));
        let (third, lacks) = sends(&mut fetched, row(4, 1));
        assert!(third == first);
        assert_eq!(lacks, row(2, 3));
    }

    #[test]
    fn a_buffer_whose_reading_was_given_up_is_not_drawn_into_again() {
        let mut fetched = fetched();
        let (first, _) = sends(&mut fetched, row(0, 8));
        fetched.back(&first, false);
        let (second, lacks) = sends(&mut fetched, row(0, 1));
        assert!(first != second);
        assert_eq!(lacks, row(0, 8));
    }

    #[test]
    fn a_picture_whose_drawing_fails_is_not_shown_to_screenshots() {
        let mut fetched = fetched();
        fetched.holds(true);
        fetched.painted = true;
        assert!(fetched.last_drawn().is_some_and(|(_, unseen)| unseen));
        fetched.holds(false);
        assert!(fetched.last_drawn().is_none());
    }
}

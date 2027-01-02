use std::time::{Duration, Instant};

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::gbm::GbmDevice;
use smithay::backend::allocator::{Buffer as _, Fourcc, Modifier};
use smithay::backend::drm::DrmDeviceFd;
use smithay::backend::renderer::ImportDma;
use smithay::utils::{Physical, Rectangle, Size, Transform};

use crate::backend::carried::{at, part, part_of};
use crate::backend::dumb::{Label, Memory, Unshown};
use crate::backend::gpu;
use crate::backend::showing::Part;

const PATIENCE: Duration = Duration::from_secs(1);
const LOOK_AGAIN: Duration = Duration::from_micros(200);

struct Sheet {
    buffer: Dmabuf,
    label: Label,
}

type Makes = Box<dyn Fn() -> Result<Dmabuf, String>>;

pub struct Fetched {
    makes: Makes,
    free: Vec<Sheet>,
    next: Option<Sheet>,
    away: Option<Sheet>,
    newest: Label,
    changed: Part,
    memory: Memory,
    last: Option<Dmabuf>,
    unseen: Option<bool>,
}

impl Fetched {
    pub fn new(makes: Makes) -> Result<Self, String> {
        let first = Sheet {
            buffer: makes()?,
            label: Label::default(),
        };
        Ok(Self {
            makes,
            free: vec![first],
            next: None,
            away: None,
            newest: Label::default(),
            changed: Part::default(),
            memory: Memory::default(),
            last: None,
            unseen: None,
        })
    }

    pub fn next_buffer(
        &mut self,
        reads: impl Fn(&mut Memory, &Label) -> Option<Rectangle<i32, Physical>>,
    ) -> Result<(Dmabuf, Option<Rectangle<i32, Physical>>), String> {
        let sheet = match self.next.take().or_else(|| self.free.pop()) {
            Some(sheet) => sheet,
            None => Sheet {
                buffer: (self.makes)()?,
                label: Label::default(),
            },
        };
        let whole = part_of(sheet.buffer.size());
        let only = reads(&mut self.memory, &sheet.label);
        let changed = reads(&mut self.memory, &self.newest);
        self.changed = changed.map_or(whole, |changed| part(changed, sheet.buffer.size()));
        let buffer = sheet.buffer.clone();
        self.last = Some(buffer.clone());
        self.next = Some(sheet);
        Ok((buffer, only))
    }

    pub fn drawn(&mut self, only: Option<Rectangle<i32, Physical>>) {
        if let (None, Some(sheet)) = (only, &self.next) {
            self.changed = part_of(sheet.buffer.size());
        }
    }

    pub fn remembers(&mut self, says: impl Fn(&mut Memory, &Label)) {
        says(&mut self.memory, &self.newest);
        if let Some(sheet) = &self.next {
            says(&mut self.memory, &sheet.label);
        }
    }

    pub fn forgets(&mut self) {
        self.memory.forgets();
    }

    pub fn holds(&mut self, unseen: bool) {
        self.unseen = Some(unseen);
    }

    pub fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        Some((self.last.clone()?, self.unseen?))
    }

    pub fn sends(&mut self) -> Option<(Dmabuf, Part)> {
        let sheet = self.next.take()?;
        let buffer = sheet.buffer.clone();
        self.away = Some(sheet);
        Some((buffer, self.changed))
    }

    pub fn back(&mut self, buffer: &Dmabuf) {
        self.free
            .extend(self.away.take_if(|sheet| sheet.buffer == *buffer));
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
    use std::rc::Rc;

    use smithay::backend::allocator::dmabuf::DmabufFlags;

    use super::*;

    fn fetched() -> Fetched {
        let makes = || {
            let size = Size::<i32, smithay::utils::Buffer>::from((8, 8));
            let (code, rows, flags) = (Fourcc::Xrgb8888, Modifier::Linear, DmabufFlags::empty());
            let mut buffer = Dmabuf::builder(size, code, rows, flags);
            let file = std::fs::File::open("/dev/null").map_err(|e| e.to_string())?;
            assert!(buffer.add_plane(std::os::fd::OwnedFd::from(file), 0, 32));
            buffer.build().ok_or_else(|| "no buffer".to_string())
        };
        Fetched::new(Box::new(makes)).unwrap()
    }

    fn draws(fetched: &mut Fetched, row: i32) -> Option<Rectangle<i32, Physical>> {
        let only = |memory: &mut Memory, label: &Label| {
            let old = memory.takes::<i32>(label)?;
            let (top, last) = (row.min(*old), row.max(*old));
            let high = if top == last { 0 } else { last - top + 1 };
            Some(Rectangle::new((0, top).into(), (8, high).into()))
        };
        let (_, only) = fetched.next_buffer(only).unwrap();
        fetched.drawn(only);
        fetched.remembers(|memory, label| memory.says(label, Rc::new(row)));
        only
    }

    fn sent(fetched: &mut Fetched) -> (Dmabuf, usize) {
        let (buffer, changed) = fetched.sends().unwrap();
        (buffer, changed.height)
    }

    #[test]
    fn a_picture_says_what_changed_since_the_last_one_and_not_since_its_own_buffer() {
        let mut fetched = fetched();
        assert_eq!(draws(&mut fetched, 1), None);
        let (first, changed) = sent(&mut fetched);
        assert_eq!(changed, 8);
        assert_eq!(draws(&mut fetched, 2), None);
        fetched.back(&first);
        let (second, _) = sent(&mut fetched);
        assert!(first != second);
        let same_as_in_its_buffer = draws(&mut fetched, 1).unwrap();
        assert_eq!(same_as_in_its_buffer.size.h, 0);
        fetched.back(&second);
        let (third, changed) = sent(&mut fetched);
        assert!(third == first);
        assert_eq!(changed, 2);
    }

    #[test]
    fn a_picture_that_was_thrown_away_is_followed_by_a_whole_one() {
        let mut fetched = fetched();
        draws(&mut fetched, 1);
        let (first, _) = sent(&mut fetched);
        fetched.back(&first);
        draws(&mut fetched, 2);
        fetched.forgets();
        assert_eq!(draws(&mut fetched, 2), None);
        assert_eq!(sent(&mut fetched).1, 8);
    }
}

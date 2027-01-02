use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::rc::Rc;

use smithay::backend::allocator::dmabuf::{AsDmabuf, Dmabuf};
use smithay::backend::allocator::dumb::{DumbAllocator, DumbBuffer};
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBuffer};
use smithay::backend::allocator::{Allocator, Buffer, Format, Fourcc, Modifier, Slot, Swapchain};
use smithay::backend::drm::dumb::{DumbFramebuffer, framebuffer_from_dumb_buffer};
use smithay::backend::drm::gbm::{GbmFramebuffer, framebuffer_from_bo};
use smithay::backend::drm::{DrmDeviceFd, DrmError, DrmSurface, PlaneConfig, PlaneState};
use smithay::reexports::drm::Device as _;
use smithay::reexports::drm::DriverCapability;
use smithay::reexports::drm::buffer::Buffer as _;
use smithay::reexports::drm::control::dumbbuffer::DumbMapping;
use smithay::reexports::drm::control::{Device as _, Mode as DrmMode, framebuffer, plane};
use smithay::reexports::rustix::io::Errno;
use smithay::utils::{Rectangle, Transform};

use crate::backend::kms;
use crate::flip::Dark;

const FORMATS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];
const FENCE: &str = "IN_FENCE_FD";
const FENCE_REFUSED: &str =
    "a frame that is not finished can only go into a page flip of a screen that takes fences";
pub const BUSY: &str = "the card is still busy with an earlier request";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unshown {
    Busy,
    Failed(String),
}

impl Unshown {
    fn told(error: &io::Error) -> Self {
        if error.raw_os_error() == Some(Errno::BUSY.raw_os_error()) {
            Unshown::Busy
        } else {
            Unshown::Failed(error.to_string())
        }
    }

    fn from_smithay(error: &DrmError) -> Self {
        match error {
            DrmError::Access(access) if Self::told(&access.source) == Unshown::Busy => {
                Unshown::Busy
            }
            _ => Unshown::Failed(error.to_string()),
        }
    }
}

impl From<String> for Unshown {
    fn from(why: String) -> Self {
        Unshown::Failed(why)
    }
}

impl fmt::Display for Unshown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unshown::Busy => f.write_str(BUSY),
            Unshown::Failed(why) => f.write_str(why),
        }
    }
}

pub trait Kind {
    type Allocator: Allocator<Buffer = Self::Buffer>;
    type Buffer: Buffer + AsDmabuf;
    type Framebuffer: AsRef<framebuffer::Handle> + 'static;

    fn framebuffer(fd: &DrmDeviceFd, buffer: &Self::Buffer) -> Result<Self::Framebuffer, String>;
}

pub struct Rows;

impl Kind for Rows {
    type Allocator = DumbAllocator;
    type Buffer = DumbBuffer;
    type Framebuffer = DumbFramebuffer;

    fn framebuffer(fd: &DrmDeviceFd, buffer: &DumbBuffer) -> Result<DumbFramebuffer, String> {
        framebuffer_from_dumb_buffer(fd, buffer, false).map_err(|e| e.to_string())
    }
}

pub struct Gbm;

impl Kind for Gbm {
    type Allocator = GbmAllocator<DrmDeviceFd>;
    type Buffer = GbmBuffer;
    type Framebuffer = GbmFramebuffer;

    fn framebuffer(fd: &DrmDeviceFd, buffer: &GbmBuffer) -> Result<GbmFramebuffer, String> {
        framebuffer_from_bo(fd, buffer, true).map_err(|e| e.to_string())
    }
}

pub type DumbSurface = Surface<Rows>;
pub type GbmSurface = Surface<Gbm>;

pub enum Kms {
    Own(kms::Screen<kms::OnCard>),
    Smithay(DrmSurface),
}

impl Kms {
    pub fn pending_mode(&self) -> DrmMode {
        match self {
            Kms::Own(screen) => screen.pending_mode(),
            Kms::Smithay(surface) => surface.pending_mode(),
        }
    }

    pub fn plane(&self) -> plane::Handle {
        match self {
            Kms::Own(screen) => screen.plane(),
            Kms::Smithay(surface) => surface.plane(),
        }
    }

    pub fn formats(&self) -> &FormatSet {
        match self {
            Kms::Own(screen) => screen.formats(),
            Kms::Smithay(surface) => &surface.plane_info().formats,
        }
    }

    pub fn use_mode(&mut self, mode: DrmMode) -> Result<(), String> {
        match self {
            Kms::Own(screen) => {
                screen.use_mode(mode);
                Ok(())
            }
            Kms::Smithay(surface) => surface.use_mode(mode).map_err(|e| e.to_string()),
        }
    }

    pub fn switch_off(&mut self, now: bool) -> Result<Dark, String> {
        match self {
            Kms::Own(screen) => screen.switch_off(now).map_err(|e| e.to_string()),
            Kms::Smithay(surface) => surface
                .clear()
                .map(|()| Dark::Now)
                .map_err(|e| e.to_string()),
        }
    }

    pub fn flips(&self) -> bool {
        match self {
            Kms::Own(screen) => screen.flips(),
            Kms::Smithay(surface) => !surface.commit_pending(),
        }
    }

    fn shown_by_the_test(&self) -> bool {
        matches!(self, Kms::Smithay(surface) if surface.is_legacy())
    }

    fn atomic(&self) -> bool {
        match self {
            Kms::Own(_) => true,
            Kms::Smithay(surface) => !surface.is_legacy(),
        }
    }
}

pub struct Surface<K: Kind> {
    drm: Kms,
    fd: DrmDeviceFd,
    swapchain: Swapchain<K::Allocator>,
    offer: Offer,
    allocator: Box<dyn Fn() -> K::Allocator>,
    pictures: Pictures<Slot<K::Buffer>>,
    before: Kept<Before<K>>,
    takes_fences: bool,
    memory: Memory,
}

#[derive(Default)]
pub struct Label(RefCell<Option<(u64, Rc<dyn Any>)>>);

#[derive(Default)]
pub struct Memory(u64);

impl Memory {
    pub fn takes<T: 'static>(&self, label: &Label) -> Option<Rc<T>> {
        let (then, scene) = label.0.take()?;
        (then == self.0).then(|| scene.downcast().ok()).flatten()
    }

    pub fn says<T: 'static>(&self, label: &Label, scene: Rc<T>) {
        label.0.replace(Some((self.0, scene)));
    }

    pub fn forgets(&mut self) {
        self.0 += 1;
    }
}

type Before<K> = (
    Swapchain<<K as Kind>::Allocator>,
    Pictures<Slot<<K as Kind>::Buffer>>,
);

#[derive(Debug)]
pub struct Kept<T>(Option<T>);

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Kept<T> {
    pub fn keep(&mut self, kept: T) {
        self.0 = Some(kept);
    }

    pub fn shown(&mut self) {
        self.0 = None;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pictures<T> {
    next: Option<T>,
    pending: Option<T>,
    current: Option<T>,
    unseen: Unseen,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Unseen {
    next: Option<bool>,
    pending: Option<bool>,
    current: Option<bool>,
}

impl<T> Default for Pictures<T> {
    fn default() -> Self {
        Self {
            next: None,
            pending: None,
            current: None,
            unseen: Unseen::default(),
        }
    }
}

impl<T> Pictures<T> {
    pub fn tested(&mut self, shown: bool) {
        if shown {
            self.current = self.next.take();
            self.unseen.current = self.unseen.next.take();
        }
    }

    pub fn drawn(&mut self, unseen: bool) {
        self.unseen.next = Some(unseen);
    }

    pub fn queued(&mut self) -> Option<&T> {
        let queued = self.next.take()?;
        self.unseen.pending = self.unseen.next.take();
        Some(self.pending.insert(queued))
    }

    pub fn shown(&mut self) {
        if let Some(shown) = self.pending.take() {
            self.current = Some(shown);
            self.unseen.current = self.unseen.pending.take();
        }
    }

    pub fn latest(&self) -> Option<(&T, Option<bool>)> {
        match (&self.pending, &self.current) {
            (Some(pending), _) => Some((pending, self.unseen.pending)),
            (None, Some(current)) => Some((current, self.unseen.current)),
            (None, None) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub code: Fourcc,
    pub modifiers: Vec<Modifier>,
}

pub fn offered(plane: &FormatSet) -> Result<Vec<Offer>, String> {
    let offered: Vec<Offer> = FORMATS
        .into_iter()
        .filter(|code| {
            plane.iter().any(|format| {
                format.code == *code
                    && matches!(format.modifier, Modifier::Linear | Modifier::Invalid)
            })
        })
        .map(|code| Offer {
            code,
            modifiers: vec![Modifier::Linear],
        })
        .collect();
    if offered.is_empty() {
        Err(
            "its screen takes none of the pixel formats CPU drawing writes as plain rows"
                .to_string(),
        )
    } else {
        Ok(offered)
    }
}

pub fn shared(plane: &FormatSet, drawn: &FormatSet) -> Result<Vec<Offer>, String> {
    let offered: Vec<Offer> = FORMATS
        .into_iter()
        .filter_map(|code| {
            let both: Vec<Modifier> = plane
                .iter()
                .filter(|format| format.code == code && drawn.contains(format))
                .map(|format| format.modifier)
                .collect();
            let rows = Format {
                code,
                modifier: Modifier::Linear,
            };
            let unnamed = Format {
                code,
                modifier: Modifier::Invalid,
            };
            let modifiers = if both.is_empty() && plane.contains(&rows) && drawn.contains(&unnamed)
            {
                vec![Modifier::Invalid]
            } else {
                both
            };
            (!modifiers.is_empty()).then_some(Offer { code, modifiers })
        })
        .collect();
    if offered.is_empty() {
        Err("its screen takes none of the pixel formats the GPU draws".to_string())
    } else {
        Ok(offered)
    }
}

pub fn first_working<C, T>(
    candidates: &[C],
    mut attempt: impl FnMut(&C) -> Result<T, String>,
) -> Result<T, String> {
    let mut failures = Vec::new();
    for candidate in candidates {
        match attempt(candidate) {
            Ok(found) => return Ok(found),
            Err(failure) => failures.push(failure),
        }
    }
    if failures.is_empty() {
        Err("nothing to try".to_string())
    } else {
        Err(failures.join("; "))
    }
}

fn chain<K: Kind>(
    allocator: &dyn Fn() -> K::Allocator,
    (width, height): (u16, u16),
    offer: &Offer,
) -> Swapchain<K::Allocator> {
    Swapchain::new(
        allocator(),
        u32::from(width),
        u32::from(height),
        offer.code,
        offer.modifiers.clone(),
    )
}

fn takes_fences(drm: &Kms, fd: &DrmDeviceFd) -> bool {
    if !drm.atomic()
        || !fd
            .get_driver_capability(DriverCapability::SyncObj)
            .is_ok_and(|told| told != 0)
    {
        return false;
    }
    let Ok(properties) = fd.get_properties(drm.plane()) else {
        return false;
    };
    let (handles, _) = properties.as_props_and_values();
    handles.iter().any(|handle| {
        fd.get_property(*handle)
            .is_ok_and(|info| info.name().to_str() == Ok(FENCE))
    })
}

impl<K: Kind> Surface<K>
where
    <K::Allocator as Allocator>::Error: std::fmt::Display,
    <K::Buffer as AsDmabuf>::Error: std::fmt::Display,
{
    pub fn new(
        drm: Kms,
        fd: DrmDeviceFd,
        offered: &[Offer],
        allocator: impl Fn() -> K::Allocator + 'static,
        mut drawable: impl FnMut(&mut Dmabuf) -> Result<(), String>,
    ) -> Result<Self, String> {
        let shown_by_the_test = drm.shown_by_the_test();
        let size = drm.pending_mode().size();
        let allocator: Box<dyn Fn() -> K::Allocator> = Box::new(allocator);
        let first = offered.first().ok_or("nothing to try")?;
        let takes_fences = takes_fences(&drm, &fd);
        let mut surface = Self {
            swapchain: chain::<K>(&*allocator, size, first),
            offer: first.clone(),
            allocator,
            drm,
            fd,
            pictures: Pictures::default(),
            before: Kept::default(),
            takes_fences,
            memory: Memory::default(),
        };
        first_working(offered, |offer| {
            let code = offer.code;
            surface.pictures.next = None;
            surface.swapchain = chain::<K>(&*surface.allocator, size, offer);
            surface.offer = offer.clone();
            let mut buffer = surface.next_buffer().map_err(|e| format!("{code}: {e}"))?;
            drawable(&mut buffer).map_err(|e| format!("{code}: {e}"))?;
            surface
                .tested()
                .map_err(|e| format!("{code}: the screen refuses it: {e}"))
        })?;
        surface.pictures.tested(shown_by_the_test);
        Ok(surface)
    }

    pub fn surface(&self) -> &Kms {
        &self.drm
    }

    pub fn surface_mut(&mut self) -> &mut Kms {
        &mut self.drm
    }

    fn tested(&mut self) -> Result<(), String> {
        let framebuffer = self.framebuffer();
        if let Kms::Own(screen) = &mut self.drm {
            return screen.test(framebuffer?).map_err(|e| e.to_string());
        }
        match &self.drm {
            Kms::Own(_) => Err("the screen changed hands".to_string()),
            Kms::Smithay(surface) => {
                let state = self.plane_state(None)?;
                surface.test_state([state], true).map_err(|e| e.to_string())
            }
        }
    }

    fn framebuffer(&self) -> Result<framebuffer::Handle, String> {
        let slot = self.pictures.next.as_ref().ok_or("no frame was drawn")?;
        slot.userdata()
            .get::<K::Framebuffer>()
            .map(|framebuffer| *framebuffer.as_ref())
            .ok_or_else(|| "a buffer lost its framebuffer".to_string())
    }

    fn switched_on(&mut self, fence: Option<&OwnedFd>) -> Result<(), Unshown> {
        match &mut self.drm {
            Kms::Own(_) => {
                let framebuffer = self.framebuffer()?;
                let Kms::Own(screen) = &mut self.drm else {
                    return Err(Unshown::Failed("the screen changed hands".to_string()));
                };
                screen
                    .switch_on(framebuffer, fence.map(AsFd::as_fd))
                    .map_err(|e| Unshown::told(&e))
            }
            Kms::Smithay(_) => {
                let state = self.plane_state(fence)?;
                let Kms::Smithay(surface) = &self.drm else {
                    return Err(Unshown::Failed("the screen changed hands".to_string()));
                };
                surface
                    .commit([state], true)
                    .map_err(|e| Unshown::from_smithay(&e))
            }
        }
    }

    fn flipped(&self, fence: Option<&OwnedFd>) -> Result<(), Unshown> {
        match &self.drm {
            Kms::Own(screen) => screen
                .flip(self.framebuffer()?, fence.map(AsFd::as_fd))
                .map_err(|e| Unshown::told(&e)),
            Kms::Smithay(surface) => {
                let state = self.plane_state(fence)?;
                surface
                    .page_flip([state], true)
                    .map_err(|e| Unshown::from_smithay(&e))
            }
        }
    }

    pub fn takes_fences(&self) -> bool {
        self.takes_fences
    }

    pub fn flips(&self) -> bool {
        self.drm.flips()
    }

    pub fn format(&self) -> Fourcc {
        self.offer.code
    }

    pub fn show_the_pending_mode(
        &mut self,
        unseen: bool,
        drawn: impl FnOnce(&mut Dmabuf) -> Result<(), String>,
    ) -> Result<(), String> {
        let size = self.drm.pending_mode().size();
        let chain = chain::<K>(&*self.allocator, size, &self.offer);
        let before = (
            std::mem::replace(&mut self.swapchain, chain),
            std::mem::take(&mut self.pictures),
        );
        let shown = self
            .next_buffer()
            .and_then(|mut buffer| drawn(&mut buffer))
            .and_then(|()| {
                self.pictures.drawn(unseen);
                self.switched_on(None).map_err(|e| e.to_string())
            });
        match shown {
            Ok(()) => {
                if let Some(slot) = self.pictures.queued() {
                    self.swapchain.submitted(slot);
                }
                self.before.keep(before);
                Ok(())
            }
            Err(why) => {
                (self.swapchain, self.pictures) = before;
                Err(why)
            }
        }
    }

    pub fn next_buffer_with<T>(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> T,
    ) -> Result<(Dmabuf, T), String> {
        if self.pictures.next.is_none() {
            self.pictures.next = self
                .swapchain
                .acquire()
                .map_err(|e| format!("cannot allocate a buffer: {e}"))?;
        }
        let slot = self
            .pictures
            .next
            .as_ref()
            .ok_or("every buffer is still in use")?;
        let label = slot.userdata().get_or_insert(Label::default);
        let read = reads(&mut self.memory, label);
        if slot.userdata().get::<Dmabuf>().is_none() {
            let dmabuf = slot
                .export()
                .map_err(|e| format!("cannot share a buffer with the drawing: {e}"))?;
            slot.userdata().insert_if_missing(|| dmabuf);
        }
        if slot.userdata().get::<K::Framebuffer>().is_none() {
            let framebuffer = K::framebuffer(&self.fd, slot)
                .map_err(|e| format!("cannot hand a buffer to the screen: {e}"))?;
            slot.userdata().insert_if_missing(|| framebuffer);
        }
        slot.userdata()
            .get::<Dmabuf>()
            .cloned()
            .map(|buffer| (buffer, read))
            .ok_or_else(|| "a buffer lost its shared copy".to_string())
    }

    pub fn next_buffer(&mut self) -> Result<Dmabuf, String> {
        let clears = |memory: &mut Memory, label: &Label| drop(memory.takes::<()>(label));
        self.next_buffer_with(clears).map(|(buffer, ())| buffer)
    }

    pub fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        if let Some(slot) = &self.pictures.next {
            let label = slot.userdata().get_or_insert(Label::default);
            says(&mut self.memory, label);
        }
    }

    pub fn forgets(&mut self) {
        self.memory.forgets();
    }

    fn plane_state<'a>(&self, fence: Option<&'a OwnedFd>) -> Result<PlaneState<'a>, String> {
        let slot = self.pictures.next.as_ref().ok_or("no frame was drawn")?;
        let Some(framebuffer) = slot.userdata().get::<K::Framebuffer>() else {
            return Err("a buffer lost its framebuffer".to_string());
        };
        let (width, height) = self.drm.pending_mode().size();
        let size = (i32::from(width), i32::from(height));
        Ok(PlaneState {
            handle: self.drm.plane(),
            config: Some(PlaneConfig {
                src: Rectangle::from_size(size.into()).to_f64(),
                dst: Rectangle::from_size(size.into()),
                transform: Transform::Normal,
                alpha: 1.0,
                damage_clips: None,
                fb: *framebuffer.as_ref(),
                fence: fence.map(AsFd::as_fd),
            }),
        })
    }

    pub fn queue_buffer(&mut self, fence: Option<OwnedFd>) -> Result<(), Unshown> {
        let flips = self.flips();
        if fence.is_some() && !(flips && self.takes_fences) {
            return Err(Unshown::Failed(FENCE_REFUSED.to_string()));
        }
        if flips {
            self.flipped(fence.as_ref())?;
        } else {
            self.switched_on(fence.as_ref())?;
        }
        if let Some(slot) = self.pictures.queued() {
            self.swapchain.submitted(slot);
        }
        Ok(())
    }

    pub fn frame_submitted(&mut self) {
        self.pictures.shown();
        self.before.shown();
    }

    pub fn holds(&mut self, unseen: bool) {
        self.pictures.drawn(unseen);
    }

    pub fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        let (slot, unseen) = self.pictures.latest()?;
        Some((slot.userdata().get::<Dmabuf>().cloned()?, unseen?))
    }
}

pub struct Black {
    framebuffer: DumbFramebuffer,
    _buffer: DumbBuffer,
}

impl Black {
    pub fn new(fd: &DrmDeviceFd, (width, height): (u16, u16)) -> Result<Self, String> {
        let buffer = DumbAllocator::new(fd.clone())
            .create_buffer(
                u32::from(width),
                u32::from(height),
                Fourcc::Xrgb8888,
                &[Modifier::Linear],
            )
            .map_err(|e| format!("cannot make a black picture: {e}"))?;
        let mut handle = *buffer.handle();
        fd.map_dumb_buffer(&mut handle)
            .map_err(|e| format!("cannot write a black picture: {e}"))?
            .fill(0);
        Ok(Self {
            framebuffer: Rows::framebuffer(fd, &buffer)?,
            _buffer: buffer,
        })
    }
}

impl Surface<Gbm> {
    pub fn queue_black(&mut self, black: &Black) -> Result<(), Unshown> {
        let Kms::Own(screen) = &mut self.drm else {
            return Err(Unshown::Failed(
                "the screen takes no black picture".to_string(),
            ));
        };
        let framebuffer = *black.framebuffer.as_ref();
        if screen.flips() {
            screen.flip(framebuffer, None)
        } else {
            screen.switch_on(framebuffer, None)
        }
        .map_err(|e| Unshown::told(&e))
    }
}

type Mapped = RefCell<DumbMapping<'static>>;

impl Surface<Rows> {
    pub fn written(&mut self, writes: impl FnOnce(&mut [u8], usize)) -> Result<(), String> {
        let slot = self.pictures.next.as_ref().ok_or("no buffer was taken")?;
        let pitch = usize::try_from(slot.handle().pitch()).map_err(|e| e.to_string())?;
        if slot.userdata().get::<Mapped>().is_none() {
            let mapping = self
                .fd
                .map_dumb_buffer(Box::leak(Box::new(*slot.handle())))
                .map_err(|e| format!("cannot write into a buffer: {e}"))?;
            slot.userdata().insert_if_missing(|| RefCell::new(mapping));
        }
        let mapped = slot.userdata().get::<Mapped>();
        let mapped = mapped.ok_or("a buffer lost its memory")?;
        let mut bytes = mapped.try_borrow_mut().map_err(|e| e.to_string())?;
        writes(&mut bytes, pitch);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_says_once_what_was_drawn_on_it_and_nothing_after_all_was_forgotten() {
        let (mut memory, label) = (Memory::default(), Label::default());
        assert_eq!(memory.takes::<u8>(&label), None);
        memory.says(&label, Rc::new(7_u8));
        assert_eq!(memory.takes(&label), Some(Rc::new(7_u8)));
        assert_eq!(memory.takes::<u8>(&label), None);
        memory.says(&label, Rc::new(8_u8));
        memory.forgets();
        assert_eq!(memory.takes::<u8>(&label), None);
        memory.says(&label, Rc::new(9_u8));
        assert_eq!(memory.takes::<u16>(&label), None);
    }

    #[test]
    fn only_a_busy_card_is_told_apart_from_a_failed_frame() {
        let busy = io::Error::from_raw_os_error(Errno::BUSY.raw_os_error());
        assert_eq!(Unshown::told(&busy), Unshown::Busy);
        assert_eq!(Unshown::Busy.to_string(), BUSY);
        for other in [Errno::INVAL, Errno::ACCESS, Errno::NODEV, Errno::NOSPC] {
            let error = io::Error::from_raw_os_error(other.raw_os_error());
            assert_eq!(Unshown::told(&error), Unshown::Failed(error.to_string()));
        }
    }

    #[test]
    fn a_refused_first_format_falls_through_to_the_next() {
        let mut tried = Vec::new();
        let found = first_working(&[1, 2, 3], |candidate| {
            tried.push(*candidate);
            if *candidate == 2 {
                Ok(*candidate)
            } else {
                Err(format!("{candidate} refused"))
            }
        });
        assert_eq!(found, Ok(2));
        assert_eq!(tried, vec![1, 2]);
    }

    #[test]
    fn when_every_format_is_refused_all_reasons_are_reported() {
        let found: Result<u8, String> =
            first_working(&[1, 2], |candidate| Err(format!("{candidate} refused")));
        assert_eq!(found, Err("1 refused; 2 refused".to_string()));
    }

    #[test]
    fn a_picture_that_was_only_tested_is_the_first_one_shown() {
        let mut pictures = Pictures {
            next: Some(7),
            ..Pictures::default()
        };
        pictures.tested(false);
        assert_eq!(
            pictures,
            Pictures {
                next: Some(7),
                ..Pictures::default()
            }
        );
        assert_eq!(pictures.queued(), Some(&7));
        pictures.shown();
        assert_eq!(
            pictures,
            Pictures {
                current: Some(7),
                ..Pictures::default()
            }
        );
    }

    #[test]
    fn a_picture_the_test_itself_put_on_the_screen_is_the_one_in_use() {
        let mut pictures = Pictures {
            next: Some(7),
            ..Pictures::default()
        };
        pictures.tested(true);
        assert_eq!(
            pictures,
            Pictures {
                current: Some(7),
                ..Pictures::default()
            }
        );
        assert_eq!(pictures.queued(), None);
    }

    #[test]
    fn a_picture_stays_in_use_until_the_next_one_is_shown() {
        let mut pictures = Pictures {
            next: Some(2),
            current: Some(1),
            ..Pictures::default()
        };
        assert_eq!(pictures.queued(), Some(&2));
        assert_eq!(pictures.current, Some(1));
        assert_eq!(pictures.queued(), None);
        assert_eq!(pictures.pending, Some(2));
        pictures.shown();
        pictures.shown();
        assert_eq!(
            pictures,
            Pictures {
                current: Some(2),
                ..Pictures::default()
            }
        );
    }

    #[test]
    fn each_picture_keeps_what_was_said_of_it_when_it_was_drawn() {
        let mut pictures = Pictures {
            next: Some(1),
            ..Pictures::default()
        };
        assert_eq!(pictures.latest(), None);
        pictures.tested(true);
        assert_eq!(pictures.latest(), Some((&1, None)));
        pictures.next = Some(2);
        pictures.drawn(true);
        assert_eq!(pictures.latest(), Some((&1, None)));
        pictures.queued();
        assert_eq!(pictures.latest(), Some((&2, Some(true))));
        pictures.shown();
        assert_eq!(pictures.latest(), Some((&2, Some(true))));
        pictures.next = Some(3);
        pictures.drawn(false);
        assert_eq!(
            pictures.latest(),
            Some((&2, Some(true))),
            "a clean picture that is drawn and not yet handed to the screen is not the latest"
        );
        pictures.queued();
        assert_eq!(pictures.latest(), Some((&3, Some(false))));
        pictures.next = Some(4);
        assert_eq!(pictures.queued(), Some(&4));
        assert_eq!(
            pictures.latest(),
            Some((&4, None)),
            "a picture nobody spoke for carries no word of an earlier one"
        );
        pictures.shown();
        assert_eq!(pictures.latest(), Some((&4, None)));
    }

    fn set(formats: &[(Fourcc, Modifier)]) -> FormatSet {
        formats
            .iter()
            .map(|(code, modifier)| Format {
                code: *code,
                modifier: *modifier,
            })
            .collect()
    }

    #[test]
    fn gpu_buffers_take_a_layout_that_the_screen_and_the_gpu_both_know() {
        let tiled = Modifier::I915_y_tiled;
        let plane = set(&[
            (Fourcc::Xrgb8888, Modifier::Linear),
            (Fourcc::Xrgb8888, tiled),
            (Fourcc::Argb8888, Modifier::Linear),
            (Fourcc::Nv12, Modifier::Linear),
        ]);
        let drawn = set(&[
            (Fourcc::Xrgb8888, tiled),
            (Fourcc::Xrgb8888, Modifier::Invalid),
            (Fourcc::Abgr8888, Modifier::Linear),
            (Fourcc::Nv12, Modifier::Linear),
        ]);
        assert_eq!(
            shared(&plane, &drawn),
            Ok(vec![Offer {
                code: Fourcc::Xrgb8888,
                modifiers: vec![tiled],
            }])
        );
    }

    #[test]
    fn a_screen_or_a_gpu_that_names_no_layout_gets_the_driver_s_own() {
        let unnamed = set(&[(Fourcc::Xrgb8888, Modifier::Invalid)]);
        assert_eq!(
            shared(&unnamed, &unnamed),
            Ok(vec![Offer {
                code: Fourcc::Xrgb8888,
                modifiers: vec![Modifier::Invalid],
            }])
        );
        let rows = set(&[(Fourcc::Argb8888, Modifier::Linear)]);
        let gpu = set(&[(Fourcc::Argb8888, Modifier::Invalid)]);
        assert_eq!(
            shared(&rows, &gpu),
            Ok(vec![Offer {
                code: Fourcc::Argb8888,
                modifiers: vec![Modifier::Invalid],
            }])
        );
    }

    #[test]
    fn with_no_layout_in_common_the_gpu_does_not_draw_that_screen() {
        let plane = set(&[(Fourcc::Xrgb8888, Modifier::I915_y_tiled)]);
        let drawn = set(&[
            (Fourcc::Xrgb8888, Modifier::Invalid),
            (Fourcc::Xrgb8888, Modifier::I915_x_tiled),
        ]);
        assert!(shared(&plane, &drawn).is_err());
        assert!(shared(&set(&[]), &drawn).is_err());
    }

    #[test]
    fn cpu_drawing_takes_plain_rows_only() {
        let plane = set(&[
            (Fourcc::Xrgb8888, Modifier::I915_y_tiled),
            (Fourcc::Argb8888, Modifier::Invalid),
        ]);
        assert_eq!(
            offered(&plane),
            Ok(vec![Offer {
                code: Fourcc::Argb8888,
                modifiers: vec![Modifier::Linear],
            }])
        );
        assert!(offered(&set(&[(Fourcc::Xrgb8888, Modifier::I915_y_tiled)])).is_err());
    }

    #[test]
    fn with_nothing_to_try_it_fails() {
        let found: Result<u8, String> = first_working(&[] as &[u8], |_| Ok(0));
        assert!(found.is_err());
    }

    struct Counted<'a>(&'a std::cell::Cell<u32>);

    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn the_buffers_of_the_old_mode_stay_until_the_new_mode_has_shown_its_frame() {
        let dropped = std::cell::Cell::new(0);
        let mut before = Kept::default();
        before.keep(Counted(&dropped));
        assert_eq!(dropped.get(), 0);
        before.shown();
        assert_eq!(dropped.get(), 1);
        before.shown();
        assert_eq!(dropped.get(), 1);
    }
}

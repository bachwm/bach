use std::cell::Cell;
use std::io;
use std::os::fd::BorrowedFd;
use std::rc::Rc;

use smithay::backend::allocator::format::FormatSet;
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, PlaneClaim};
use smithay::reexports::drm::control::atomic::AtomicModeReq;
use smithay::reexports::drm::control::{
    AtomicCommitFlags, Device as ControlDevice, Mode as DrmMode, connector, crtc, framebuffer,
    plane, property,
};

use crate::backend::trial::{self, Wiring};
use crate::flip::Dark;

pub const SWITCH_ON: AtomicCommitFlags = AtomicCommitFlags::ALLOW_MODESET
    .union(AtomicCommitFlags::NONBLOCK)
    .union(AtomicCommitFlags::PAGE_FLIP_EVENT);
pub const FLIP: AtomicCommitFlags =
    AtomicCommitFlags::NONBLOCK.union(AtomicCommitFlags::PAGE_FLIP_EVENT);
pub const QUESTION: AtomicCommitFlags =
    AtomicCommitFlags::ALLOW_MODESET.union(AtomicCommitFlags::TEST_ONLY);
pub const SWITCH_OFF: AtomicCommitFlags = AtomicCommitFlags::ALLOW_MODESET
    .union(AtomicCommitFlags::NONBLOCK)
    .union(AtomicCommitFlags::PAGE_FLIP_EVENT);
pub const SWITCH_OFF_NOW: AtomicCommitFlags = AtomicCommitFlags::ALLOW_MODESET;

pub fn all_dark_later(fd: &DrmDeviceFd) -> Result<Vec<crtc::Handle>, String> {
    let all = fd
        .resource_handles()
        .map_err(|e| format!("cannot read what the display has: {e}"))?;
    let mut lit = Vec::new();
    for crtc in all.crtcs() {
        let info = fd
            .get_crtc(*crtc)
            .map_err(|e| format!("cannot tell whether {crtc:?} is off: {e}"))?;
        if info.mode().is_some() {
            lit.push(*crtc);
        }
    }
    if lit.is_empty() {
        return Ok(lit);
    }
    let request = trial::everything_dark(fd, &lit, all.connectors())?;
    fd.atomic_commit(SWITCH_OFF, request)
        .map_err(|e| format!("the display refuses to switch off while Bach goes on: {e}"))?;
    Ok(lit)
}

pub type Unfreed = Rc<Cell<Vec<u64>>>;

pub trait Kernel {
    type Mode: Copy + PartialEq;

    fn size(mode: &Self::Mode) -> (u16, u16);
    fn blob(&self, mode: &Self::Mode) -> io::Result<u64>;
    fn free(&self, blob: u64) -> io::Result<()>;
    fn others(&self) -> io::Result<Vec<connector::Handle>>;
    fn commit(&self, how: AtomicCommitFlags, request: Request<'_>) -> io::Result<()>;
}

pub enum Request<'a> {
    Lit {
        others: &'a [connector::Handle],
        blob: u64,
        size: (u16, u16),
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'a>>,
    },
    Flipped {
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'a>>,
    },
    Dark,
}

pub struct OnCard {
    fd: DrmDeviceFd,
    wiring: Wiring,
}

impl OnCard {
    fn built(&self, request: Request<'_>) -> io::Result<AtomicModeReq> {
        match request {
            Request::Lit {
                others,
                blob,
                size,
                framebuffer,
                fence,
            } => self.wiring.lit(
                others,
                property::Value::Blob(blob),
                size,
                framebuffer,
                fence,
            ),
            Request::Flipped { framebuffer, fence } => self.wiring.flipped(framebuffer, fence),
            Request::Dark => self.wiring.dark(),
        }
    }
}

impl Kernel for OnCard {
    type Mode = DrmMode;

    fn size(mode: &DrmMode) -> (u16, u16) {
        mode.size()
    }

    fn blob(&self, mode: &DrmMode) -> io::Result<u64> {
        self.fd.create_property_blob(mode).map(u64::from)
    }

    fn free(&self, blob: u64) -> io::Result<()> {
        self.fd.destroy_property_blob(blob)
    }

    fn others(&self) -> io::Result<Vec<connector::Handle>> {
        self.wiring.others(&self.fd).map_err(io::Error::other)
    }

    fn commit(&self, how: AtomicCommitFlags, request: Request<'_>) -> io::Result<()> {
        let request = self.built(request)?;
        self.fd.atomic_commit(how, request)
    }
}

pub struct Screen<K: Kernel> {
    kernel: K,
    plane: plane::Handle,
    formats: FormatSet,
    wanted: K::Mode,
    shown: Option<Shown<K::Mode>>,
    unfreed: Unfreed,
    _claim: Option<PlaneClaim>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown<M> {
    mode: M,
    blob: u64,
}

pub fn on_card(
    drm: &DrmDevice,
    fd: &DrmDeviceFd,
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: DrmMode,
    unfreed: &Unfreed,
) -> Result<Screen<OnCard>, String> {
    let planes = drm
        .planes(&crtc)
        .map_err(|e| format!("cannot read the planes of the display: {e}"))?;
    let (plane, claim) = planes
        .primary
        .iter()
        .find_map(|plane| {
            drm.claim_plane(plane.handle, crtc)
                .map(|claim| (plane, claim))
        })
        .ok_or("no plane of the display is free for it")?;
    let wiring = Wiring::read(fd, connector, crtc, plane.handle)?;
    let kernel = OnCard {
        fd: fd.clone(),
        wiring,
    };
    let mut screen = Screen::new(
        kernel,
        plane.handle,
        plane.formats.clone(),
        mode,
        unfreed.clone(),
    );
    screen._claim = Some(claim);
    Ok(screen)
}

impl<K: Kernel> Screen<K> {
    pub fn new(
        kernel: K,
        plane: plane::Handle,
        formats: FormatSet,
        wanted: K::Mode,
        unfreed: Unfreed,
    ) -> Self {
        Self {
            kernel,
            plane,
            formats,
            wanted,
            shown: None,
            unfreed,
            _claim: None,
        }
    }

    pub fn plane(&self) -> plane::Handle {
        self.plane
    }

    pub fn formats(&self) -> &FormatSet {
        &self.formats
    }

    pub fn pending_mode(&self) -> K::Mode {
        self.wanted
    }

    pub fn use_mode(&mut self, mode: K::Mode) {
        self.wanted = mode;
    }

    pub fn flips(&self) -> bool {
        self.shown.is_some_and(|shown| shown.mode == self.wanted)
    }

    pub fn test(&mut self, framebuffer: framebuffer::Handle) -> io::Result<()> {
        let blob = self.blob()?;
        let others = self.kernel.others();
        let answer = others.and_then(|others| {
            self.kernel.commit(
                QUESTION,
                Request::Lit {
                    others: &others,
                    blob,
                    size: K::size(&self.wanted),
                    framebuffer,
                    fence: None,
                },
            )
        });
        let freed = self.free(blob);
        answer.and(freed)
    }

    pub fn switch_on(
        &mut self,
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<()> {
        let blob = self.blob()?;
        let answer = self.kernel.others().and_then(|others| {
            self.kernel.commit(
                SWITCH_ON,
                Request::Lit {
                    others: &others,
                    blob,
                    size: K::size(&self.wanted),
                    framebuffer,
                    fence,
                },
            )
        });
        if let Err(answer) = answer {
            let _ = self.free(blob);
            return Err(answer);
        }
        let before = self.shown.replace(Shown {
            mode: self.wanted,
            blob,
        });
        if let Some(before) = before {
            let _ = self.free(before.blob);
        }
        Ok(())
    }

    pub fn flip(
        &self,
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<()> {
        if !self.flips() {
            return Err(io::Error::other(
                "a frame cannot be flipped onto a screen that does not show its mode yet",
            ));
        }
        self.kernel
            .commit(FLIP, Request::Flipped { framebuffer, fence })
    }

    pub fn switch_off(&mut self, now: bool) -> io::Result<Dark> {
        let later = !now && self.shown.is_some();
        let how = if later { SWITCH_OFF } else { SWITCH_OFF_NOW };
        self.kernel.commit(how, Request::Dark)?;
        self.forget();
        Ok(if later { Dark::Later } else { Dark::Now })
    }

    fn forget(&mut self) {
        if let Some(shown) = self.shown.take() {
            let _ = self.free(shown.blob);
        }
    }

    fn blob(&mut self) -> io::Result<u64> {
        self.freed_before()?;
        self.kernel.blob(&self.wanted)
    }

    fn free(&mut self, blob: u64) -> io::Result<()> {
        self.kernel.free(blob).inspect_err(|_| {
            let mut unfreed = self.unfreed.take();
            unfreed.push(blob);
            self.unfreed.set(unfreed);
        })
    }

    fn freed_before(&mut self) -> io::Result<()> {
        let mut last = None;
        let mut unfreed = self.unfreed.take();
        unfreed.retain(|blob| self.kernel.free(*blob).map_err(|e| last = Some(e)).is_err());
        let left = unfreed.len();
        self.unfreed.set(unfreed);
        match last {
            None => Ok(()),
            Some(error) => Err(io::Error::other(format!(
                "{left} mode records from before could not be given back to the kernel: {error}"
            ))),
        }
    }
}

impl<K: Kernel> Drop for Screen<K> {
    fn drop(&mut self) {
        self.forget();
        let _ = self.freed_before();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeSet;

    use rustix::io::Errno;

    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Sent {
        Lit {
            how: AtomicCommitFlags,
            blob: u64,
            size: (u16, u16),
            fence: bool,
        },
        Flipped {
            how: AtomicCommitFlags,
            fence: bool,
        },
        Dark(AtomicCommitFlags),
    }

    #[derive(Default)]
    struct Fake {
        blobs: RefCell<BTreeSet<u64>>,
        made: Cell<u64>,
        sent: RefCell<Vec<Sent>>,
        refuses: Cell<bool>,
        keeps: Cell<u32>,
    }

    impl Kernel for &Fake {
        type Mode = (u16, u16);

        fn size(mode: &(u16, u16)) -> (u16, u16) {
            *mode
        }

        fn blob(&self, _mode: &(u16, u16)) -> io::Result<u64> {
            let id = self.made.get() + 1;
            self.made.set(id);
            self.blobs.borrow_mut().insert(id);
            Ok(id)
        }

        fn free(&self, blob: u64) -> io::Result<()> {
            if self.keeps.get() > 0 {
                self.keeps.set(self.keeps.get() - 1);
                return Err(Errno::NOMEM.into());
            }
            if self.blobs.borrow_mut().remove(&blob) {
                Ok(())
            } else {
                Err(Errno::NOENT.into())
            }
        }

        fn others(&self) -> io::Result<Vec<connector::Handle>> {
            Ok(Vec::new())
        }

        fn commit(&self, how: AtomicCommitFlags, request: Request<'_>) -> io::Result<()> {
            let sent = match request {
                Request::Lit {
                    blob, size, fence, ..
                } => Sent::Lit {
                    how,
                    blob,
                    size,
                    fence: fence.is_some(),
                },
                Request::Flipped { fence, .. } => Sent::Flipped {
                    how,
                    fence: fence.is_some(),
                },
                Request::Dark => Sent::Dark(how),
            };
            self.sent.borrow_mut().push(sent);
            if self.refuses.get() {
                return Err(Errno::INVAL.into());
            }
            Ok(())
        }
    }

    fn mode(width: u16, height: u16) -> (u16, u16) {
        (width, height)
    }

    fn screen(fake: &Fake) -> Screen<&Fake> {
        on_the_card(fake, &Unfreed::default())
    }

    fn on_the_card<'a>(fake: &'a Fake, unfreed: &Unfreed) -> Screen<&'a Fake> {
        Screen::new(
            fake,
            plane::Handle::from(std::num::NonZeroU32::new(31).unwrap()),
            FormatSet::default(),
            mode(1920, 1080),
            unfreed.clone(),
        )
    }

    fn framebuffer() -> framebuffer::Handle {
        framebuffer::Handle::from(std::num::NonZeroU32::new(77).unwrap())
    }

    #[test]
    fn a_screen_is_switched_on_without_waiting_and_with_a_completion_to_come() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        assert!(!screen.flips());
        screen.switch_on(framebuffer(), None).unwrap();
        assert_eq!(
            *fake.sent.borrow(),
            [Sent::Lit {
                how: SWITCH_ON,
                blob: 1,
                size: (1920, 1080),
                fence: false,
            }]
        );
        assert!(SWITCH_ON.contains(AtomicCommitFlags::NONBLOCK));
        assert!(SWITCH_ON.contains(AtomicCommitFlags::PAGE_FLIP_EVENT));
        assert!(screen.flips());
    }

    #[test]
    fn frames_after_the_first_are_flipped_without_waiting_and_never_before_it() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        assert!(screen.flip(framebuffer(), None).is_err());
        assert!(fake.sent.borrow().is_empty());
        screen.switch_on(framebuffer(), None).unwrap();
        screen.flip(framebuffer(), None).unwrap();
        assert_eq!(
            fake.sent.borrow().last(),
            Some(&Sent::Flipped {
                how: FLIP,
                fence: false,
            })
        );
        assert!(!FLIP.contains(AtomicCommitFlags::ALLOW_MODESET));
    }

    #[test]
    fn a_lit_screen_holds_exactly_one_mode_in_the_kernel_through_its_changes() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        screen.switch_on(framebuffer(), None).unwrap();
        for (width, height) in [(800, 600), (1024, 768), (1920, 1080)] {
            screen.use_mode(mode(width, height));
            assert!(!screen.flips());
            screen.switch_on(framebuffer(), None).unwrap();
            assert!(screen.flips());
            assert_eq!(fake.blobs.borrow().len(), 1);
        }
        screen.switch_off(false).unwrap();
        assert_eq!(fake.sent.borrow().last(), Some(&Sent::Dark(SWITCH_OFF)));
        assert!(fake.blobs.borrow().is_empty());
        assert!(!screen.flips());
    }

    #[test]
    fn a_screen_is_switched_off_without_waiting_unless_its_crtc_is_needed_at_once() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        screen.switch_on(framebuffer(), None).unwrap();
        assert_eq!(screen.switch_off(false).unwrap(), Dark::Later);
        assert_eq!(fake.sent.borrow().last(), Some(&Sent::Dark(SWITCH_OFF)));
        assert!(SWITCH_OFF.contains(AtomicCommitFlags::NONBLOCK));
        assert!(SWITCH_OFF.contains(AtomicCommitFlags::PAGE_FLIP_EVENT));
        screen.switch_on(framebuffer(), None).unwrap();
        assert_eq!(screen.switch_off(true).unwrap(), Dark::Now);
        assert_eq!(fake.sent.borrow().last(), Some(&Sent::Dark(SWITCH_OFF_NOW)));
        assert!(!SWITCH_OFF_NOW.contains(AtomicCommitFlags::NONBLOCK));
        assert!(fake.blobs.borrow().is_empty());
    }

    #[test]
    fn a_refused_switch_on_leaves_no_new_mode_behind_and_keeps_what_is_shown() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        screen.switch_on(framebuffer(), None).unwrap();
        let shown: Vec<u64> = fake.blobs.borrow().iter().copied().collect();
        screen.use_mode(mode(800, 600));
        fake.refuses.set(true);
        assert!(screen.switch_on(framebuffer(), None).is_err());
        assert_eq!(
            fake.blobs.borrow().iter().copied().collect::<Vec<_>>(),
            shown
        );
        screen.use_mode(mode(1920, 1080));
        assert!(screen.flips());
    }

    #[test]
    fn a_test_asks_and_gives_its_mode_back_whatever_the_answer() {
        for refuses in [false, true] {
            let fake = Fake::default();
            fake.refuses.set(refuses);
            let mut screen = screen(&fake);
            assert_eq!(screen.test(framebuffer()).is_err(), refuses);
            assert_eq!(
                *fake.sent.borrow(),
                [Sent::Lit {
                    how: QUESTION,
                    blob: 1,
                    size: (1920, 1080),
                    fence: false,
                }]
            );
            assert!(fake.blobs.borrow().is_empty());
            assert!(!screen.flips());
        }
    }

    #[test]
    fn a_screen_that_is_dropped_gives_its_mode_back() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        screen.switch_on(framebuffer(), None).unwrap();
        assert_eq!(fake.blobs.borrow().len(), 1);
        drop(screen);
        assert!(fake.blobs.borrow().is_empty());
    }

    #[test]
    fn a_screen_whose_mode_bach_never_set_is_switched_off_with_no_completion_asked() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        assert_eq!(screen.switch_off(false).unwrap(), Dark::Now);
        assert_eq!(fake.sent.borrow().last(), Some(&Sent::Dark(SWITCH_OFF_NOW)));
        assert!(!SWITCH_OFF_NOW.contains(AtomicCommitFlags::PAGE_FLIP_EVENT));
    }

    #[test]
    fn a_failed_switch_off_keeps_the_mode_it_shows() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        screen.switch_on(framebuffer(), None).unwrap();
        fake.refuses.set(true);
        assert!(screen.switch_off(false).is_err());
        assert_eq!(fake.blobs.borrow().len(), 1);
        assert!(screen.flips());
    }

    #[test]
    fn a_mode_record_the_kernel_did_not_take_back_is_given_back_before_another_is_made() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        fake.keeps.set(2);
        assert!(screen.test(framebuffer()).is_err());
        assert_eq!(*fake.blobs.borrow(), BTreeSet::from([1]));
        assert!(screen.test(framebuffer()).is_err());
        assert_eq!(fake.made.get(), 1);
        assert!(screen.test(framebuffer()).is_ok());
        assert_eq!(fake.made.get(), 2);
        assert!(fake.blobs.borrow().is_empty());
    }

    #[test]
    fn while_an_old_mode_record_stays_with_the_kernel_no_new_one_is_made() {
        let fake = Fake::default();
        let mut screen = screen(&fake);
        fake.keeps.set(3);
        assert!(screen.test(framebuffer()).is_err());
        assert!(screen.test(framebuffer()).is_err());
        assert!(screen.switch_on(framebuffer(), None).is_err());
        assert_eq!(fake.made.get(), 1);
        assert_eq!(*fake.blobs.borrow(), BTreeSet::from([1]));
        assert!(!screen.flips());
        drop(screen);
        assert!(fake.blobs.borrow().is_empty());
    }

    #[test]
    fn a_mode_record_left_by_a_screen_that_is_gone_stops_the_next_screen_on_the_card_from_making_one()
     {
        let fake = Fake::default();
        let card = Unfreed::default();
        let mut first = on_the_card(&fake, &card);
        fake.keeps.set(4);
        assert!(first.test(framebuffer()).is_err());
        drop(first);
        assert_eq!(*fake.blobs.borrow(), BTreeSet::from([1]));
        let mut second = on_the_card(&fake, &card);
        assert!(second.test(framebuffer()).is_err());
        assert!(second.switch_on(framebuffer(), None).is_err());
        assert_eq!(fake.made.get(), 1);
        assert!(second.test(framebuffer()).is_ok());
        assert_eq!(fake.made.get(), 2);
        assert!(fake.blobs.borrow().is_empty());
    }
}

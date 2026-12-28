#![allow(unsafe_code)]

use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};

use rustix::io::Errno;
use rustix::ioctl::{Opcode, Updater, ioctl, opcode};
use smithay::backend::drm::{DrmDeviceFd, WeakDrmDeviceFd};
use smithay::reexports::drm::control::{Device, syncobj};
use smithay::wayland::drm_syncobj::supports_syncobj_eventfd;

use crate::wayland;

const FILE_TO_HANDLE: Opcode = opcode::read_write::<FileToHandle>(b'd', 0xC2);
const FROM_A_FENCE: u32 = 1;

#[repr(C)]
struct FileToHandle {
    handle: u32,
    flags: u32,
    file: RawFd,
    pad: u32,
}

pub struct Timelines {
    card: WeakDrmDeviceFd,
}

impl Timelines {
    pub fn of(card: &DrmDeviceFd) -> Option<Timelines> {
        supports_syncobj_eventfd(card).then(|| Timelines {
            card: card.downgrade(),
        })
    }

    fn with<T>(
        &self,
        timeline: BorrowedFd<'_>,
        does: impl FnOnce(&DrmDeviceFd, syncobj::Handle) -> io::Result<T>,
    ) -> io::Result<T> {
        let card = self.card.upgrade().ok_or(wayland::GONE)?;
        let handle = card.fd_to_syncobj(timeline, false).map_err(gone)?;
        let done = does(&card, handle);
        let _ = card.destroy_syncobj(handle);
        done.map_err(gone)
    }
}

fn gone(error: io::Error) -> io::Error {
    if error.raw_os_error() == Some(Errno::NODEV.raw_os_error()) {
        return wayland::GONE.into();
    }
    error
}

fn carries(card: &DrmDeviceFd, carrier: syncobj::Handle, fence: BorrowedFd<'_>) -> io::Result<()> {
    let mut asked = FileToHandle {
        handle: carrier.into(),
        flags: FROM_A_FENCE,
        file: fence.as_raw_fd(),
        pad: 0,
    };
    unsafe { ioctl(card.as_fd(), Updater::<FILE_TO_HANDLE, _>::new(&mut asked)) }?;
    Ok(())
}

impl wayland::Timelines for Timelines {
    fn knows(&self, timeline: BorrowedFd<'_>) -> bool {
        let asked = self.with(timeline, |_, _| Ok(()));
        !asked.is_err_and(|error| error.kind() == io::ErrorKind::InvalidInput)
    }

    fn tells(&self, timeline: BorrowedFd<'_>, point: u64, told: BorrowedFd<'_>) -> io::Result<()> {
        self.with(timeline, |card, timeline| {
            card.syncobj_eventfd(timeline, point, told, false)
        })
    }

    fn reaches(
        &self,
        timeline: BorrowedFd<'_>,
        point: u64,
        once: Option<BorrowedFd<'_>>,
    ) -> io::Result<()> {
        self.with(timeline, |card, timeline| {
            let Some(fence) = once else {
                return card.syncobj_timeline_signal(&[timeline], &[point]);
            };
            let carrier = card.create_syncobj(false)?;
            let done = carries(card, carrier, fence)
                .and_then(|()| card.syncobj_timeline_transfer(carrier, timeline, 0, point));
            let _ = card.destroy_syncobj(carrier);
            done
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{File, OpenOptions};
    use std::os::fd::OwnedFd;
    use std::time::{Duration, Instant};

    use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
    use smithay::backend::allocator::Fourcc;
    use smithay::backend::allocator::gbm::GbmDevice;
    use smithay::backend::renderer::gles::GlesTexture;
    use smithay::backend::renderer::{Bind, Color32F, Frame, Offscreen, Renderer};
    use smithay::utils::{DeviceFd, Rectangle, Transform};

    use super::Timelines;
    use super::*;
    use crate::backend::gpu::{self, Drawing, Drawn};
    use crate::wayland::Timelines as _;

    const SIDE: i32 = 4096;
    const LAYERS: usize = 3000;
    const SOON: Duration = Duration::from_secs(10);

    fn card() -> DrmDeviceFd {
        let node = std::env::var("BACH_CARD").unwrap();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(node)
            .unwrap();
        DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file)))
    }

    fn timeline(card: &DrmDeviceFd) -> (syncobj::Handle, OwnedFd) {
        let handle = card.create_syncobj(false).unwrap();
        (handle, card.syncobj_to_fd(handle, false).unwrap())
    }

    fn asks(timelines: &Timelines, line: impl AsFd, point: u64) -> io::Result<OwnedFd> {
        let told = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        timelines.tells(line.as_fd(), point, told.as_fd())?;
        Ok(told)
    }

    fn told(file: impl AsFd, within: Duration) -> bool {
        let mut asked = [PollFd::new(&file, PollFlags::IN)];
        let within = Timespec::try_from(within).unwrap();
        poll(&mut asked, Some(&within)).unwrap() == 1
    }

    #[test]
    #[ignore = "needs a graphics card, whose file BACH_CARD names"]
    fn a_card_tells_when_a_point_is_reached_and_not_before() {
        let card = card();
        let timelines = Timelines::of(&card).unwrap();
        let (handle, line) = timeline(&card);
        assert!(timelines.knows(line.as_fd()));
        let other = File::open("/dev/null").unwrap();
        assert!(!timelines.knows(other.as_fd()));
        let begun = asks(&timelines, &line, 0).unwrap();
        assert!(!told(&begun, Duration::ZERO));
        let second = asks(&timelines, &line, 2).unwrap();
        timelines.reaches(line.as_fd(), 1, None).unwrap();
        assert!(told(&begun, SOON));
        assert!(!told(&second, Duration::from_millis(50)));
        timelines.reaches(line.as_fd(), 2, None).unwrap();
        assert!(told(&second, SOON));
        let past = asks(&timelines, &line, 1).unwrap();
        assert!(told(&past, SOON));
        card.destroy_syncobj(handle).unwrap();
        let kept = asks(&timelines, &line, 3).unwrap();
        timelines.reaches(line.as_fd(), 3, None).unwrap();
        assert!(told(&kept, SOON));
        let failed = |asked: io::Result<OwnedFd>| asked.unwrap_err().kind();
        let strange = failed(asks(&timelines, &other, 1));
        assert_eq!(strange, io::ErrorKind::InvalidInput);
        drop(card);
        let gone = failed(asks(&timelines, &line, 1));
        assert_eq!(gone, wayland::GONE);
        assert!(timelines.knows(line.as_fd()));
    }

    #[test]
    #[ignore = "needs a graphics card, whose file BACH_CARD names"]
    fn a_point_is_reached_once_the_card_has_read_the_picture() {
        let card = card();
        let timelines = Timelines::of(&card).unwrap();
        let (_, line) = timeline(&card);
        let mut drawing = Drawing::on(GbmDevice::new(card.clone()).unwrap()).unwrap();
        let renderer = drawing.renderer();
        assert!(gpu::tells_when_read(renderer));
        let size = (SIDE, SIDE).into();
        let mut picture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, size).unwrap();
        let mut target = renderer.bind(&mut picture).unwrap();
        let area = Rectangle::from_size((SIDE, SIDE).into());
        let mut frame = renderer
            .render(&mut target, area.size, Transform::Normal)
            .unwrap();
        for _ in 0..LAYERS {
            let clear = Color32F::new(0.1, 0.2, 0.3, 0.5);
            frame.draw_solid(area, &[area], clear).unwrap();
        }
        let _ = frame.finish().unwrap();
        drop(target);
        let asked = Instant::now();
        let Drawn::Fenced(read) = gpu::read(renderer) else {
            panic!("the card was done at once or gave no fence");
        };
        let point = asks(&timelines, &line, 5).unwrap();
        timelines
            .reaches(line.as_fd(), 5, Some(read.as_fd()))
            .unwrap();
        let took = asked.elapsed();
        assert!(!told(&point, Duration::ZERO) && !told(&read, Duration::ZERO));
        assert!(told(&point, SOON));
        assert!(told(&read, Duration::ZERO));
        println!("asked in {took:?}, reached after {:?}", asked.elapsed());
    }
}

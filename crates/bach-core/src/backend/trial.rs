use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};

use rustix::io::Errno;
use smithay::backend::allocator::{Fourcc, Modifier};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd};
use smithay::reexports::drm::buffer::{self, Buffer, PlanarBuffer};
use smithay::reexports::drm::control::atomic::AtomicModeReq;
use smithay::reexports::drm::control::dumbbuffer::DumbBuffer;
use smithay::reexports::drm::control::{
    AtomicCommitFlags, Device as ControlDevice, FbCmd2Flags, Mode as DrmMode, ResourceHandle,
    connector, crtc, framebuffer, plane, property,
};

use crate::adapter::Unlit;
use crate::backend::dumb;

const UPRIGHT: u64 = 1;
const OPAQUE: u64 = 0xffff;
const NO_FENCE: i64 = -1;
pub const ONE_AT_A_TIME: &str = "this card can be asked about one screen at a time only";
const QUESTION: AtomicCommitFlags =
    AtomicCommitFlags::ALLOW_MODESET.union(AtomicCommitFlags::TEST_ONLY);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handed<M, B, F> {
    Mode(M),
    Buffer(B),
    Framebuffer(F),
}

pub type Thing<C> = Handed<<C as Card>::Mode, <C as Card>::Buffer, <C as Card>::Framebuffer>;

pub trait Card {
    type Mode: Copy;
    type Buffer: Copy;
    type Framebuffer: Copy;

    fn mode(&mut self) -> Result<Self::Mode, String>;
    fn buffer(&mut self, format: Fourcc) -> Result<Self::Buffer, String>;
    fn framebuffer(&mut self, buffer: Self::Buffer) -> Result<Self::Framebuffer, String>;
    fn ask(
        &mut self,
        how: AtomicCommitFlags,
        mode: Self::Mode,
        framebuffer: Self::Framebuffer,
    ) -> io::Result<()>;
    fn take_back(&mut self, handed: Thing<Self>) -> io::Result<()>;
}

pub fn does_not_fit(answer: &io::Error) -> bool {
    Errno::from_io_error(answer)
        .is_some_and(|errno| [Errno::INVAL, Errno::NOSPC, Errno::RANGE].contains(&errno))
}

fn give_back<C: Card>(
    card: &mut C,
    left: &mut Vec<Thing<C>>,
    why: &mut Vec<String>,
    handed: Thing<C>,
) {
    let Err(answer) = card.take_back(handed) else {
        return;
    };
    let what = match handed {
        Handed::Mode(_) => "the mode",
        Handed::Buffer(_) => "the buffer",
        Handed::Framebuffer(_) => "the framebuffer",
    };
    why.push(format!(
        "{what} handed to the display for its test could not be taken back: {answer}"
    ));
    left.push(handed);
}

fn clear<C: Card>(card: &mut C, left: &mut Vec<Thing<C>>) -> Result<(), Unlit> {
    let mut why = Vec::new();
    for earlier in std::mem::take(left) {
        give_back(card, left, &mut why, earlier);
    }
    if left.is_empty() {
        return Ok(());
    }
    Err(Unlit::Failed(format!(
        "no new test while what an earlier one handed to the display is still there: {}",
        why.join("; ")
    )))
}

fn conclude(mut why: Vec<String>, answer: Result<(), Unlit>) -> Result<(), Unlit> {
    if why.is_empty() {
        return answer;
    }
    if let Err(Unlit::Refused(said) | Unlit::Failed(said)) = answer {
        why.insert(0, said);
    }
    Err(Unlit::Failed(why.join("; ")))
}

pub fn fits<C: Card>(
    card: &mut C,
    left: &mut Vec<Thing<C>>,
    formats: &[Fourcc],
) -> Result<(), Unlit> {
    clear(card, left)?;
    let mut why = Vec::new();
    let answer = match card.mode() {
        Ok(mode) => {
            let answer = in_a_format(card, left, &mut why, mode, formats);
            give_back(card, left, &mut why, Handed::Mode(mode));
            answer
        }
        Err(e) => Err(Unlit::Failed(e)),
    };
    conclude(why, answer)
}

pub fn beside<C: Card>(
    lowered: &mut C,
    left: &mut Vec<Thing<C>>,
    format: Fourcc,
    new: impl FnOnce(&mut C, &mut Vec<Thing<C>>, C::Mode, C::Framebuffer) -> Result<(), Unlit>,
) -> Result<(), Unlit> {
    clear(lowered, left)?;
    let mut why = Vec::new();
    let answer = match lowered.mode() {
        Ok(mode) => {
            let answer = with_a_picture(lowered, left, &mut why, format, |card, left, picture| {
                new(card, left, mode, picture)
            });
            give_back(lowered, left, &mut why, Handed::Mode(mode));
            answer
        }
        Err(e) => Err(Unlit::Failed(e)),
    };
    conclude(why, answer)
}

fn with_a_picture<C: Card>(
    card: &mut C,
    left: &mut Vec<Thing<C>>,
    why: &mut Vec<String>,
    format: Fourcc,
    inside: impl FnOnce(&mut C, &mut Vec<Thing<C>>, C::Framebuffer) -> Result<(), Unlit>,
) -> Result<(), Unlit> {
    let buffer = card.buffer(format).map_err(|e| format!("{format}: {e}"))?;
    let said = match card.framebuffer(buffer) {
        Ok(framebuffer) => {
            let said = inside(card, left, framebuffer);
            give_back(card, left, why, Handed::Framebuffer(framebuffer));
            said
        }
        Err(e) => Err(Unlit::Failed(format!("{format}: {e}"))),
    };
    give_back(card, left, why, Handed::Buffer(buffer));
    said
}

fn in_a_format<C: Card>(
    card: &mut C,
    left: &mut Vec<Thing<C>>,
    why: &mut Vec<String>,
    mode: C::Mode,
    formats: &[Fourcc],
) -> Result<(), Unlit> {
    let mut answers = Vec::new();
    let mut refused = true;
    for format in formats {
        let answer = in_one_format(card, left, why, mode, *format);
        if !why.is_empty() {
            return answer;
        }
        match answer {
            Ok(()) => return Ok(()),
            Err(Unlit::Refused(said)) => answers.push(said),
            Err(Unlit::Failed(said)) => {
                refused = false;
                answers.push(said);
            }
        }
    }
    if answers.is_empty() {
        Err(Unlit::Failed("no pixel format to test with".to_string()))
    } else if refused {
        Err(Unlit::Refused(answers.join("; ")))
    } else {
        Err(Unlit::Failed(answers.join("; ")))
    }
}

fn in_one_format<C: Card>(
    card: &mut C,
    left: &mut Vec<Thing<C>>,
    why: &mut Vec<String>,
    mode: C::Mode,
    format: Fourcc,
) -> Result<(), Unlit> {
    with_a_picture(card, left, why, format, |card, _, framebuffer| {
        card.ask(QUESTION, mode, framebuffer).map_err(|answer| {
            let said = format!("{format}: the display's test says: {answer}");
            if does_not_fit(&answer) {
                Unlit::Refused(said)
            } else {
                Unlit::Failed(said)
            }
        })
    })
}

pub type Left = Vec<Handed<property::Value<'static>, DumbBuffer, framebuffer::Handle>>;

pub fn new_screen(
    drm: &DrmDevice,
    fd: &DrmDeviceFd,
    left: &mut Left,
    connector: connector::Handle,
    crtc: crtc::Handle,
    mode: &DrmMode,
) -> Result<(), Unlit> {
    if !drm.is_atomic() {
        return Ok(());
    }
    let planes = drm
        .planes(&crtc)
        .map_err(|e| format!("cannot read the planes of the display: {e}"))?;
    let (plane, _claim) = planes
        .primary
        .iter()
        .find_map(|plane| {
            drm.claim_plane(plane.handle, crtc)
                .map(|claim| (plane, claim))
        })
        .ok_or("no plane of the display is free for it")?;
    let formats: Vec<Fourcc> = dumb::offered(&plane.formats)?
        .into_iter()
        .map(|offer| offer.code)
        .collect();
    on_a_plane(fd, left, connector, crtc, plane.handle, &formats, mode)
}

pub fn lit_screen(
    drm: &DrmDevice,
    fd: &DrmDeviceFd,
    left: &mut Left,
    (connector, crtc, plane): (connector::Handle, crtc::Handle, plane::Handle),
    format: Fourcc,
    mode: &DrmMode,
) -> Result<(), Unlit> {
    if !drm.is_atomic() {
        return Ok(());
    }
    on_a_plane(fd, left, connector, crtc, plane, &[format], mode)
}

pub fn beside_a_lower_screen(
    drm: &DrmDevice,
    fd: &DrmDeviceFd,
    left: &mut Left,
    (connector, crtc, mode): (connector::Handle, crtc::Handle, &DrmMode),
    (lit, held, plane): (connector::Handle, crtc::Handle, plane::Handle),
    format: Fourcc,
    lower: &DrmMode,
) -> Result<(), Unlit> {
    if !drm.is_atomic() {
        return Err(Unlit::Failed(ONE_AT_A_TIME.to_string()));
    }
    if crtc == held {
        return Err(Unlit::Failed(
            "the new screen and the lit one cannot be tested on one CRTC".to_string(),
        ));
    }
    let planes = drm
        .planes(&crtc)
        .map_err(|e| format!("cannot read the planes of the display: {e}"))?;
    let (free, _claim) = planes
        .primary
        .iter()
        .find_map(|plane| {
            drm.claim_plane(plane.handle, crtc)
                .map(|claim| (plane, claim))
        })
        .ok_or("no plane of the display is free for it")?;
    let formats: Vec<Fourcc> = dumb::offered(&free.formats)?
        .into_iter()
        .map(|offer| offer.code)
        .collect();
    let new = Part::read(fd, connector, crtc, free.handle, mode)?;
    let mut lowered = Kernel {
        fd,
        part: Part::read(fd, lit, held, plane, lower)?,
        beside: None,
    };
    beside(
        &mut lowered,
        left,
        format,
        |lowered, left, mode, picture| {
            let mut card = Kernel {
                fd,
                part: new,
                beside: Some((&lowered.part, mode, picture)),
            };
            fits(&mut card, left, &formats)
        },
    )
}

fn on_a_plane(
    fd: &DrmDeviceFd,
    left: &mut Left,
    connector: connector::Handle,
    crtc: crtc::Handle,
    plane: plane::Handle,
    formats: &[Fourcc],
    mode: &DrmMode,
) -> Result<(), Unlit> {
    let mut card = Kernel {
        fd,
        part: Part::read(fd, connector, crtc, plane, mode)?,
        beside: None,
    };
    fits(&mut card, left, formats)
}

pub struct Wiring {
    connector: connector::Handle,
    crtc: crtc::Handle,
    plane: plane::Handle,
    of_the_connector: Names,
    of_the_crtc: Names,
    of_the_plane: Names,
}

impl Wiring {
    pub fn read(
        fd: &DrmDeviceFd,
        connector: connector::Handle,
        crtc: crtc::Handle,
        plane: plane::Handle,
    ) -> Result<Wiring, String> {
        Ok(Wiring {
            connector,
            crtc,
            plane,
            of_the_connector: named(fd, connector)?,
            of_the_crtc: named(fd, crtc)?,
            of_the_plane: named(fd, plane)?,
        })
    }

    pub fn others(&self, fd: &DrmDeviceFd) -> Result<Vec<connector::Handle>, String> {
        match find(&self.of_the_connector, "CRTC_ID") {
            Some(bound) => others(fd, bound, self.connector, self.crtc),
            None => Ok(Vec::new()),
        }
    }

    pub fn lit(
        &self,
        others: &[connector::Handle],
        mode: property::Value<'static>,
        size: (u16, u16),
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<AtomicModeReq> {
        let mut request = AtomicModeReq::new();
        self.lights(&mut request, others, mode, size, framebuffer, fence)?;
        Ok(request)
    }

    fn lights(
        &self,
        request: &mut AtomicModeReq,
        others: &[connector::Handle],
        mode: property::Value<'static>,
        (width, height): (u16, u16),
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<()> {
        let (width, height) = (u64::from(width), u64::from(height));
        let bound = must(&self.of_the_connector, "CRTC_ID")?;
        request.add_property(
            self.connector,
            bound,
            property::Value::CRTC(Some(self.crtc)),
        );
        for other in others {
            request.add_property(*other, bound, property::Value::CRTC(None));
        }
        request.add_property(self.crtc, must(&self.of_the_crtc, "MODE_ID")?, mode);
        request.add_property(
            self.crtc,
            must(&self.of_the_crtc, "ACTIVE")?,
            property::Value::Boolean(true),
        );
        if let Some(vrr) = find(&self.of_the_crtc, "VRR_ENABLED") {
            request.add_property(self.crtc, vrr, property::Value::Boolean(false));
        }
        request.add_property(
            self.plane,
            must(&self.of_the_plane, "CRTC_ID")?,
            property::Value::CRTC(Some(self.crtc)),
        );
        for (name, value) in [
            ("SRC_X", 0),
            ("SRC_Y", 0),
            ("SRC_W", width << 16),
            ("SRC_H", height << 16),
            ("CRTC_W", width),
            ("CRTC_H", height),
        ] {
            request.add_property(
                self.plane,
                must(&self.of_the_plane, name)?,
                property::Value::UnsignedRange(value),
            );
        }
        for name in ["CRTC_X", "CRTC_Y"] {
            request.add_property(
                self.plane,
                must(&self.of_the_plane, name)?,
                property::Value::SignedRange(0),
            );
        }
        if let Some(rotation) = find(&self.of_the_plane, "rotation") {
            request.add_property(self.plane, rotation, property::Value::Bitmask(UPRIGHT));
        }
        if let Some(alpha) = find(&self.of_the_plane, "alpha") {
            request.add_property(self.plane, alpha, property::Value::UnsignedRange(OPAQUE));
        }
        if let Some(damage) = find(&self.of_the_plane, "FB_DAMAGE_CLIPS") {
            request.add_property(self.plane, damage, property::Value::Blob(0));
        }
        self.shows(request, framebuffer, fence)
    }

    pub fn flipped(
        &self,
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<AtomicModeReq> {
        let mut request = AtomicModeReq::new();
        self.shows(&mut request, framebuffer, fence)?;
        Ok(request)
    }

    fn shows(
        &self,
        request: &mut AtomicModeReq,
        framebuffer: framebuffer::Handle,
        fence: Option<BorrowedFd<'_>>,
    ) -> io::Result<()> {
        request.add_property(
            self.plane,
            must(&self.of_the_plane, "FB_ID")?,
            property::Value::Framebuffer(Some(framebuffer)),
        );
        let fence = fence.map_or(NO_FENCE, |fence| i64::from(fence.as_raw_fd()));
        match find(&self.of_the_plane, "IN_FENCE_FD") {
            Some(property) => {
                request.add_property(self.plane, property, property::Value::SignedRange(fence));
            }
            None if fence != NO_FENCE => {
                return Err(io::Error::other("the display takes no fence with a frame"));
            }
            None => {}
        }
        Ok(())
    }

    pub fn dark(&self) -> io::Result<AtomicModeReq> {
        let mut request = AtomicModeReq::new();
        request.add_property(
            self.connector,
            must(&self.of_the_connector, "CRTC_ID")?,
            property::Value::CRTC(None),
        );
        request.add_property(
            self.crtc,
            must(&self.of_the_crtc, "ACTIVE")?,
            property::Value::Boolean(false),
        );
        request.add_property(
            self.crtc,
            must(&self.of_the_crtc, "MODE_ID")?,
            property::Value::Unknown(0),
        );
        request.add_property(
            self.plane,
            must(&self.of_the_plane, "FB_ID")?,
            property::Value::Framebuffer(None),
        );
        request.add_property(
            self.plane,
            must(&self.of_the_plane, "CRTC_ID")?,
            property::Value::CRTC(None),
        );
        Ok(request)
    }
}

pub fn everything_dark(
    fd: &DrmDeviceFd,
    lit: &[crtc::Handle],
    connectors: &[connector::Handle],
) -> Result<AtomicModeReq, String> {
    let needed = |names: &Names, name| must(names, name).map_err(|e| e.to_string());
    let mut request = AtomicModeReq::new();
    for connector in connectors {
        let bound = needed(&named(fd, *connector)?, "CRTC_ID")?;
        request.add_property(*connector, bound, property::Value::CRTC(None));
    }
    let planes = fd
        .plane_handles()
        .map_err(|e| format!("cannot read the planes of the display: {e}"))?;
    for plane in planes {
        let names = named(fd, plane)?;
        let (bound, shows) = (needed(&names, "CRTC_ID")?, needed(&names, "FB_ID")?);
        request.add_property(plane, bound, property::Value::CRTC(None));
        request.add_property(plane, shows, property::Value::Framebuffer(None));
    }
    for crtc in lit {
        let names = named(fd, *crtc)?;
        let (active, mode) = (needed(&names, "ACTIVE")?, needed(&names, "MODE_ID")?);
        request.add_property(*crtc, active, property::Value::Boolean(false));
        request.add_property(*crtc, mode, property::Value::Unknown(0));
    }
    Ok(request)
}

type Names = Vec<(Vec<u8>, property::Handle)>;

fn named<T: ResourceHandle + std::fmt::Debug>(fd: &DrmDeviceFd, of: T) -> Result<Names, String> {
    let set = fd
        .get_properties(of)
        .map_err(|e| format!("cannot read what {of:?} can be told: {e}"))?;
    let mut names = Vec::new();
    for (property, _) in set.iter() {
        let info = fd
            .get_property(*property)
            .map_err(|e| format!("cannot read a property of {of:?}: {e}"))?;
        names.push((info.name().to_bytes().to_vec(), *property));
    }
    Ok(names)
}

fn others(
    fd: &DrmDeviceFd,
    bound: property::Handle,
    connector: connector::Handle,
    crtc: crtc::Handle,
) -> Result<Vec<connector::Handle>, String> {
    let all = fd
        .resource_handles()
        .map_err(|e| format!("cannot read what the display has: {e}"))?;
    let mut others = Vec::new();
    for other in all.connectors() {
        if *other == connector {
            continue;
        }
        let set = fd
            .get_properties(*other)
            .map_err(|e| format!("cannot read what {other:?} is set to: {e}"))?;
        if on_this_crtc(
            set.iter().map(|(property, value)| (*property, *value)),
            bound,
            crtc,
        ) {
            others.push(*other);
        }
    }
    Ok(others)
}

pub fn on_this_crtc<P: PartialEq>(
    set: impl IntoIterator<Item = (P, u64)>,
    bound: P,
    crtc: crtc::Handle,
) -> bool {
    set.into_iter()
        .any(|(property, value)| property == bound && value == u64::from(u32::from(crtc)))
}

fn find(names: &Names, name: &str) -> Option<property::Handle> {
    names
        .iter()
        .find(|(known, _)| known == name.as_bytes())
        .map(|(_, property)| *property)
}

fn must(names: &Names, name: &str) -> io::Result<property::Handle> {
    find(names, name).ok_or_else(|| io::Error::other(format!("the display has no {name} to set")))
}

struct Part {
    wiring: Wiring,
    mode: DrmMode,
    others_on_the_crtc: Vec<connector::Handle>,
}

struct Kernel<'a> {
    fd: &'a DrmDeviceFd,
    part: Part,
    beside: Option<(&'a Part, property::Value<'static>, framebuffer::Handle)>,
}

impl Part {
    fn read(
        fd: &DrmDeviceFd,
        connector: connector::Handle,
        crtc: crtc::Handle,
        plane: plane::Handle,
        mode: &DrmMode,
    ) -> Result<Part, String> {
        let wiring = Wiring::read(fd, connector, crtc, plane)?;
        let others_on_the_crtc = wiring.others(fd)?;
        Ok(Part {
            wiring,
            mode: *mode,
            others_on_the_crtc,
        })
    }

    fn set(
        &self,
        request: &mut AtomicModeReq,
        mode: property::Value<'static>,
        framebuffer: framebuffer::Handle,
    ) -> io::Result<()> {
        self.wiring.lights(
            request,
            &self.others_on_the_crtc,
            mode,
            self.mode.size(),
            framebuffer,
            None,
        )
    }
}

const BITS: u32 = 32;

#[derive(Clone, Copy, Debug)]
pub struct Plain {
    size: (u32, u32),
    format: Fourcc,
    pitch: u32,
    handle: buffer::Handle,
}

impl PlanarBuffer for Plain {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn format(&self) -> Fourcc {
        self.format
    }

    fn modifier(&self) -> Option<Modifier> {
        Some(Modifier::Linear)
    }

    fn pitches(&self) -> [u32; 4] {
        [self.pitch, 0, 0, 0]
    }

    fn handles(&self) -> [Option<buffer::Handle>; 4] {
        [Some(self.handle), None, None, None]
    }

    fn offsets(&self) -> [u32; 4] {
        [0, 0, 0, 0]
    }
}

pub fn depth(format: Fourcc) -> Option<u32> {
    match format {
        Fourcc::Xrgb8888 => Some(24),
        Fourcc::Argb8888 => Some(32),
        _ => None,
    }
}

pub fn first_or_else<T>(
    first: impl FnOnce() -> io::Result<T>,
    otherwise: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    first().or_else(|_| otherwise())
}

impl Card for Kernel<'_> {
    type Mode = property::Value<'static>;
    type Buffer = DumbBuffer;
    type Framebuffer = framebuffer::Handle;

    fn mode(&mut self) -> Result<Self::Mode, String> {
        self.fd
            .create_property_blob(&self.part.mode)
            .map_err(|e| format!("cannot hand the mode to the display for its test: {e}"))
    }

    fn buffer(&mut self, format: Fourcc) -> Result<DumbBuffer, String> {
        let (width, height) = self.part.mode.size();
        self.fd
            .create_dumb_buffer((u32::from(width), u32::from(height)), format, BITS)
            .map_err(|e| format!("cannot allocate a buffer for the test: {e}"))
    }

    fn framebuffer(&mut self, buffer: DumbBuffer) -> Result<framebuffer::Handle, String> {
        let plain = Plain {
            size: buffer.size(),
            format: buffer.format(),
            pitch: buffer.pitch(),
            handle: buffer.handle(),
        };
        first_or_else(
            || {
                self.fd
                    .add_planar_framebuffer(&plain, FbCmd2Flags::MODIFIERS)
            },
            || {
                let depth = depth(plain.format).ok_or_else(|| {
                    io::Error::other(format!(
                        "no older call is known for the pixel format {}",
                        plain.format
                    ))
                })?;
                self.fd.add_framebuffer(&buffer, depth, BITS)
            },
        )
        .map_err(|e| format!("cannot hand the test's buffer to the screen: {e}"))
    }

    fn ask(
        &mut self,
        how: AtomicCommitFlags,
        mode: Self::Mode,
        framebuffer: framebuffer::Handle,
    ) -> io::Result<()> {
        let mut request = AtomicModeReq::new();
        self.part.set(&mut request, mode, framebuffer)?;
        if let Some((lowered, mode, picture)) = &self.beside {
            lowered.set(&mut request, *mode, *picture)?;
        }
        self.fd.atomic_commit(how, request)
    }

    fn take_back(&mut self, handed: Thing<Self>) -> io::Result<()> {
        match handed {
            Handed::Mode(mode) => self.fd.destroy_property_blob(mode.into()),
            Handed::Buffer(buffer) => self.fd.destroy_dumb_buffer(buffer),
            Handed::Framebuffer(framebuffer) => self.fd.destroy_framebuffer(framebuffer),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::*;

    const BOTH: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];

    type Thing3 = Handed<i32, i32, i32>;

    struct Fake {
        answers: Vec<Option<Errno>>,
        no_mode: bool,
        no_buffer: bool,
        no_framebuffer: bool,
        stuck: fn(&Thing3) -> Option<Errno>,
        made: i32,
        there: Vec<Thing3>,
        formats: Vec<(i32, Fourcc)>,
        asked: Vec<(Fourcc, i32)>,
    }

    impl Card for Fake {
        type Mode = i32;
        type Buffer = i32;
        type Framebuffer = i32;

        fn mode(&mut self) -> Result<i32, String> {
            if self.no_mode {
                return Err("no mode".to_string());
            }
            self.made += 1;
            self.there.push(Handed::Mode(self.made));
            Ok(self.made)
        }

        fn buffer(&mut self, format: Fourcc) -> Result<i32, String> {
            if self.no_buffer {
                return Err("no buffer".to_string());
            }
            self.made += 1;
            self.there.push(Handed::Buffer(self.made));
            self.formats.push((self.made, format));
            Ok(self.made)
        }

        fn framebuffer(&mut self, buffer: i32) -> Result<i32, String> {
            assert!(self.there.contains(&Handed::Buffer(buffer)));
            if self.no_framebuffer {
                return Err("no framebuffer".to_string());
            }
            let format = self.formats.iter().find(|(of, _)| *of == buffer).unwrap().1;
            self.made += 1;
            self.there.push(Handed::Framebuffer(self.made));
            self.formats.push((self.made, format));
            Ok(self.made)
        }

        fn ask(&mut self, how: AtomicCommitFlags, mode: i32, framebuffer: i32) -> io::Result<()> {
            assert!(
                how.contains(AtomicCommitFlags::TEST_ONLY),
                "asked with a commit that is carried out: {how:?}"
            );
            assert_eq!(
                how,
                AtomicCommitFlags::ALLOW_MODESET | AtomicCommitFlags::TEST_ONLY
            );
            assert!(self.there.contains(&Handed::Mode(mode)));
            assert!(self.there.contains(&Handed::Framebuffer(framebuffer)));
            let format = self
                .formats
                .iter()
                .find(|(of, _)| *of == framebuffer)
                .unwrap()
                .1;
            self.asked.push((format, mode));
            match self.answers.get(self.asked.len() - 1).copied().flatten() {
                None => Ok(()),
                Some(errno) => Err(io::Error::from(errno)),
            }
        }

        fn take_back(&mut self, handed: Thing3) -> io::Result<()> {
            assert!(self.there.contains(&handed), "{handed:?} is not there");
            if let Some(errno) = (self.stuck)(&handed) {
                return Err(io::Error::from(errno));
            }
            self.there.retain(|held| *held != handed);
            Ok(())
        }
    }

    fn answering(answers: &[Option<Errno>]) -> Fake {
        Fake {
            answers: answers.to_vec(),
            no_mode: false,
            no_buffer: false,
            no_framebuffer: false,
            stuck: |_| None,
            made: 0,
            there: Vec::new(),
            formats: Vec::new(),
            asked: Vec::new(),
        }
    }

    fn once(card: &mut Fake, formats: &[Fourcc]) -> Result<(), Unlit> {
        let mut left = Vec::new();
        let answer = fits(card, &mut left, formats);
        assert_eq!(left, []);
        assert_eq!(card.there, [], "something was left with the display");
        answer
    }

    fn two(card: &mut Fake, left: &mut Vec<Thing3>) -> (Result<(), Unlit>, Option<(i32, i32)>) {
        let mut given = None;
        let answer = beside(card, left, Fourcc::Argb8888, |card, left, mode, picture| {
            assert!(card.there.contains(&Handed::Mode(mode)));
            assert!(card.there.contains(&Handed::Framebuffer(picture)));
            assert_eq!(
                card.formats
                    .iter()
                    .find(|(of, _)| *of == picture)
                    .unwrap()
                    .1,
                Fourcc::Argb8888
            );
            given = Some((mode, picture));
            fits(card, left, &BOTH)
        });
        (answer, given)
    }

    #[test]
    fn the_lower_mode_and_its_picture_are_there_while_the_new_screen_is_tested_and_gone_after() {
        for (answers, fitting) in [
            (vec![None], true),
            (vec![Some(Errno::INVAL), None], true),
            (vec![Some(Errno::INVAL), Some(Errno::NOSPC)], false),
        ] {
            let mut card = answering(&answers);
            let mut left = Vec::new();
            let (answer, given) = two(&mut card, &mut left);
            assert_eq!(given, Some((1, 3)));
            match answer {
                Ok(()) => assert!(fitting),
                Err(Unlit::Refused(_)) => assert!(!fitting),
                failed => panic!("{failed:?}"),
            }
            assert_eq!(card.asked.len(), answers.len());
            assert_eq!(left, []);
            assert_eq!(card.there, [], "something was left with the display");
        }
    }

    #[test]
    fn an_answer_the_display_cannot_give_about_the_pair_is_a_failure() {
        let mut card = answering(&[Some(Errno::INVAL), Some(Errno::NOMEM)]);
        let mut left = Vec::new();
        let (answer, _) = two(&mut card, &mut left);
        assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
        assert_eq!(card.there, []);
    }

    #[test]
    fn without_the_lower_screens_mode_or_picture_the_new_screen_is_not_tested() {
        let lacking: [fn(&mut Fake); 3] = [
            |card| card.no_mode = true,
            |card| card.no_buffer = true,
            |card| card.no_framebuffer = true,
        ];
        for lack in lacking {
            let mut card = answering(&[None]);
            lack(&mut card);
            let mut left = Vec::new();
            let (answer, given) = two(&mut card, &mut left);
            assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
            assert_eq!(given, None);
            assert_eq!(card.asked, []);
            assert_eq!(left, []);
            assert_eq!(card.there, [], "something was left with the display");
        }
    }

    #[test]
    fn a_pair_test_that_leaves_something_with_the_display_counts_as_failed_whatever_it_said() {
        for stuck in STUCK {
            let mut card = Fake {
                stuck,
                ..answering(&[None])
            };
            let mut left = Vec::new();
            let (answer, _) = two(&mut card, &mut left);
            let Err(Unlit::Failed(why)) = answer else {
                panic!("{answer:?}");
            };
            assert!(why.contains("could not be taken back"), "{why}");
            assert!(!left.is_empty());
            let mut there = card.there.clone();
            there.sort_by_key(|thing| format!("{thing:?}"));
            left.sort_by_key(|thing| format!("{thing:?}"));
            assert_eq!(left, there);

            let made = card.made;
            let (again, given) = two(&mut card, &mut left);
            let Err(Unlit::Failed(why)) = again else {
                panic!("{again:?}");
            };
            assert!(why.contains("no new test"), "{why}");
            assert_eq!(given, None);
            assert_eq!(card.made, made, "more was handed to the display");
        }
    }

    #[test]
    fn what_an_earlier_test_left_is_taken_back_before_a_pair_is_tested() {
        let mut card = Fake {
            stuck: |handed| matches!(handed, Handed::Buffer(_)).then_some(Errno::BUSY),
            ..answering(&[None])
        };
        let mut left = Vec::new();
        assert!(fits(&mut card, &mut left, &BOTH).is_err());
        assert_eq!(left.len(), 1);
        card.stuck = |_| None;
        let (answer, given) = two(&mut card, &mut left);
        assert_eq!(answer, Ok(()));
        assert!(given.is_some());
        assert_eq!(left, []);
        assert_eq!(card.there, []);
    }

    #[test]
    fn a_mode_that_passes_fits_and_leaves_nothing_behind() {
        let mut card = answering(&[None]);
        assert_eq!(once(&mut card, &BOTH), Ok(()));
        assert_eq!(card.asked, vec![(Fourcc::Xrgb8888, 1)]);
    }

    #[test]
    fn a_mode_every_format_is_refused_at_is_refused_and_leaves_nothing_behind() {
        for errno in [Errno::INVAL, Errno::NOSPC, Errno::RANGE] {
            let mut card = answering(&[Some(errno), Some(Errno::INVAL)]);
            let answer = once(&mut card, &BOTH);
            assert!(matches!(answer, Err(Unlit::Refused(_))), "{answer:?}");
            assert_eq!(
                card.asked,
                vec![(Fourcc::Xrgb8888, 1), (Fourcc::Argb8888, 1)]
            );
        }
    }

    #[test]
    fn a_format_the_display_refuses_falls_through_to_the_next() {
        let mut card = answering(&[Some(Errno::INVAL), None]);
        assert_eq!(once(&mut card, &BOTH), Ok(()));
        assert_eq!(card.asked.len(), 2);
    }

    #[test]
    fn one_format_that_went_wrong_makes_the_whole_answer_a_failure() {
        for answers in [
            [Some(Errno::ACCESS), Some(Errno::INVAL)],
            [Some(Errno::INVAL), Some(Errno::BUSY)],
        ] {
            let mut card = answering(&answers);
            let answer = once(&mut card, &BOTH);
            assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
        }
    }

    #[test]
    fn both_reasons_are_reported() {
        let mut card = answering(&[Some(Errno::INVAL), Some(Errno::NOSPC)]);
        let Err(Unlit::Refused(why)) = once(&mut card, &BOTH) else {
            panic!("not refused");
        };
        assert!(why.contains("XR24") && why.contains("AR24"), "{why}");
        assert!(why.contains("; "), "{why}");
    }

    #[test]
    fn a_mode_the_display_does_not_take_for_the_test_is_a_failure() {
        let mut card = Fake {
            no_mode: true,
            ..answering(&[])
        };
        assert_eq!(
            once(&mut card, &BOTH),
            Err(Unlit::Failed("no mode".to_string()))
        );
        assert!(card.asked.is_empty());
    }

    #[test]
    fn a_test_without_a_buffer_or_a_framebuffer_is_a_failure_and_leaves_nothing_behind() {
        for (no_buffer, no_framebuffer) in [(true, false), (false, true)] {
            let mut card = Fake {
                no_buffer,
                no_framebuffer,
                ..answering(&[])
            };
            let answer = once(&mut card, &BOTH);
            assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
            assert!(card.asked.is_empty());
        }
    }

    #[test]
    fn with_no_format_to_test_with_it_fails_and_gives_the_mode_back() {
        let mut card = answering(&[]);
        let answer = once(&mut card, &[]);
        assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
    }

    const STUCK: [fn(&Thing3) -> Option<Errno>; 3] = [
        |handed| matches!(handed, Handed::Mode(_)).then_some(Errno::INVAL),
        |handed| matches!(handed, Handed::Buffer(_)).then_some(Errno::INVAL),
        |handed| matches!(handed, Handed::Framebuffer(_)).then_some(Errno::INVAL),
    ];

    #[test]
    fn a_test_that_leaves_something_with_the_display_counts_as_failed_whatever_it_said() {
        for (which, stuck) in STUCK.into_iter().enumerate() {
            for answers in [[None, None], [Some(Errno::INVAL), Some(Errno::INVAL)]] {
                let asked = if which == 0 && answers[0].is_some() {
                    2
                } else {
                    1
                };
                let mut card = Fake {
                    stuck,
                    ..answering(&answers)
                };
                let mut left = Vec::new();
                let answer = fits(&mut card, &mut left, &BOTH);
                let Err(Unlit::Failed(why)) = answer else {
                    panic!("{answer:?}");
                };
                assert!(why.contains("could not be taken back"), "{why}");
                assert_eq!(left.len(), 1);
                assert_eq!(left, card.there);
                assert_eq!(card.asked.len(), asked, "no format after a leftover");
            }
        }
    }

    #[test]
    fn while_something_stays_with_the_display_nothing_more_is_handed_to_it() {
        for stuck in STUCK {
            let mut card = Fake {
                stuck,
                ..answering(&[None, None])
            };
            let mut left = Vec::new();
            fits(&mut card, &mut left, &BOTH).unwrap_err();
            let (stayed, made) = (card.there.clone(), card.made);
            for _ in 0..3 {
                let answer = fits(&mut card, &mut left, &BOTH);
                assert!(matches!(answer, Err(Unlit::Failed(_))), "{answer:?}");
                assert_eq!(left, stayed);
                assert_eq!(card.there, stayed);
                assert_eq!(card.made, made);
                assert_eq!(card.asked.len(), 1);
            }

            card.stuck = |_| None;
            assert_eq!(fits(&mut card, &mut left, &BOTH), Ok(()));
            assert_eq!(left, []);
            assert_eq!(card.there, []);
            assert_eq!(card.asked.len(), 2);
        }
    }

    #[test]
    fn whatever_the_answer_says_a_thing_that_was_not_taken_back_is_kept_in_mind() {
        const SAYING: [fn(&Thing3) -> Option<Errno>; 5] = [
            |_| Some(Errno::NOENT),
            |_| Some(Errno::PERM),
            |_| Some(Errno::NODEV),
            |_| Some(Errno::IO),
            |_| Some(Errno::INTR),
        ];
        for stuck in SAYING {
            let mut card = Fake {
                stuck,
                ..answering(&[None, None])
            };
            let mut left = Vec::new();
            fits(&mut card, &mut left, &BOTH).unwrap_err();
            assert_eq!(left.len(), 3);
            assert!(card.there.iter().all(|thing| left.contains(thing)));
            let made = card.made;
            fits(&mut card, &mut left, &BOTH).unwrap_err();
            assert_eq!(left.len(), 3);
            assert!(card.there.iter().all(|thing| left.contains(thing)));
            assert_eq!(card.made, made);
        }
    }

    #[test]
    fn the_framebuffer_is_asked_for_the_newer_way_first_and_the_older_way_only_after_a_no() {
        let mut older = 0;
        let made = first_or_else(
            || Ok(1),
            || {
                older += 1;
                Ok(2)
            },
        );
        assert_eq!((made.ok(), older), (Some(1), 0));

        let made = first_or_else(
            || Err(io::Error::from(Errno::INVAL)),
            || {
                older += 1;
                Ok(2)
            },
        );
        assert_eq!((made.ok(), older), (Some(2), 1));

        let made: io::Result<i32> = first_or_else(
            || Err(io::Error::from(Errno::INVAL)),
            || Err(io::Error::from(Errno::NOMEM)),
        );
        assert_eq!(
            made.unwrap_err().raw_os_error(),
            io::Error::from(Errno::NOMEM).raw_os_error()
        );
    }

    #[test]
    fn the_tests_buffer_is_described_as_one_plain_plane_in_rows() {
        let handle = buffer::Handle::from(NonZeroU32::new(9).unwrap());
        let plain = Plain {
            size: (3840, 2160),
            format: Fourcc::Xrgb8888,
            pitch: 15360,
            handle,
        };
        assert_eq!(PlanarBuffer::size(&plain), (3840, 2160));
        assert_eq!(PlanarBuffer::format(&plain), Fourcc::Xrgb8888);
        assert_eq!(plain.modifier(), Some(Modifier::Linear));
        assert_eq!(plain.pitches(), [15360, 0, 0, 0]);
        assert_eq!(plain.handles(), [Some(handle), None, None, None]);
        assert_eq!(plain.offsets(), [0, 0, 0, 0]);
    }

    #[test]
    fn the_older_call_knows_the_two_formats_bach_draws_in() {
        assert_eq!(depth(Fourcc::Xrgb8888), Some(24));
        assert_eq!(depth(Fourcc::Argb8888), Some(32));
        assert_eq!(depth(Fourcc::Rgb565), None);
    }

    #[test]
    fn another_connector_counts_as_on_the_crtc_only_by_its_crtc_property() {
        let crtc = crtc::Handle::from(NonZeroU32::new(51).unwrap());
        assert!(on_this_crtc([(1, 0), (2, 51)], 2, crtc));
        assert!(!on_this_crtc([(1, 51), (2, 0)], 2, crtc));
        assert!(!on_this_crtc([(1, 51), (2, 52)], 2, crtc));
        assert!(!on_this_crtc([(1, 51)], 2, crtc));
        assert!(!on_this_crtc::<i32>([], 2, crtc));
    }

    #[test]
    fn only_the_kernels_three_answers_for_a_state_that_cannot_be_count_as_does_not_fit() {
        for errno in [Errno::INVAL, Errno::NOSPC, Errno::RANGE] {
            assert!(does_not_fit(&io::Error::from(errno)), "{errno:?}");
        }
        for errno in [
            Errno::ACCESS,
            Errno::BUSY,
            Errno::NOENT,
            Errno::NOMEM,
            Errno::INTR,
            Errno::AGAIN,
            Errno::PERM,
            Errno::NODEV,
            Errno::IO,
        ] {
            assert!(!does_not_fit(&io::Error::from(errno)), "{errno:?}");
        }
        assert!(!does_not_fit(&io::Error::other("no number")));
    }
}

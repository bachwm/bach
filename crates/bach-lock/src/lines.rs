use std::env;
use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd, RawFd};

use rustix::io::Errno;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};
use rustix::process::{PidfdFlags, PidfdGetfdFlags, getpid, pidfd_getfd, pidfd_open};

const LONGEST: usize = 1_024;
const HANDLES: usize = 2;

pub struct Line(OwnedFd);

pub enum Heard {
    Nothing,
    Said(String, Vec<OwnedFd>),
    Closed,
}

impl From<OwnedFd> for Line {
    fn from(handle: OwnedFd) -> Self {
        Self(handle)
    }
}

impl AsFd for Line {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

pub fn handed(named_by: &str) -> Result<OwnedFd, String> {
    let number = env::var(named_by)
        .ok()
        .and_then(|number| number.parse::<RawFd>().ok())
        .filter(|number| *number >= 0)
        .ok_or("Bach starts this program, and nobody else does")?;
    pidfd_open(getpid(), PidfdFlags::empty())
        .and_then(|own| pidfd_getfd(own, number, PidfdGetfdFlags::empty()))
        .map_err(|e| format!("cannot take the line to Bach: {e}"))
}

impl Line {
    pub fn says(&self, parts: &[&[u8]]) -> Result<(), String> {
        self.hands(parts, None)
    }

    pub fn hands(&self, parts: &[&[u8]], handle: Option<BorrowedFd<'_>>) -> Result<(), String> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut with = SendAncillaryBuffer::new(&mut space);
        let handles: Vec<_> = handle.into_iter().collect();
        if !handles.is_empty() && !with.push(SendAncillaryMessage::ScmRights(&handles)) {
            return Err("a handle has no room on a line".to_string());
        }
        let parts: Vec<_> = parts.iter().map(|part| IoSlice::new(part)).collect();
        let flags = SendFlags::NOSIGNAL | SendFlags::DONTWAIT;
        loop {
            match sendmsg(&self.0, &parts, &mut with, flags) {
                Ok(_) => return Ok(()),
                Err(Errno::INTR) => {}
                Err(e) => return Err(format!("cannot say anything on a line: {e}")),
            }
        }
    }

    pub fn hears(&self) -> Result<Heard, String> {
        let mut bytes = [0; LONGEST];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(HANDLES))];
        let mut handed = RecvAncillaryBuffer::new(&mut space);
        let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
        let into = &mut [IoSliceMut::new(&mut bytes)];
        let length = match recvmsg(&self.0, into, &mut handed, flags) {
            Ok(came) => came.bytes,
            Err(Errno::AGAIN | Errno::INTR) => return Ok(Heard::Nothing),
            Err(Errno::CONNRESET) => return Ok(Heard::Closed),
            Err(e) => return Err(format!("cannot hear a line: {e}")),
        };
        let handles: Vec<_> = handed
            .drain()
            .filter_map(|message| match message {
                RecvAncillaryMessage::ScmRights(handles) => Some(handles),
                _ => None,
            })
            .flatten()
            .collect();
        if length == 0 {
            return Ok(Heard::Closed);
        }
        let said = String::from_utf8_lossy(bytes.get(..length).unwrap_or_default()).into_owned();
        Ok(Heard::Said(said, handles))
    }
}

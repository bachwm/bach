use std::io::{self, ErrorKind, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use bach_secret::Secret;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendFlags, recv, recvmsg, send,
};
use rustix::time::Timespec;

use crate::rules::Time;
use crate::words::MESSAGE;

const MESSAGES_A_SECOND: u32 = 100;

pub fn sends(line: impl AsFd, message: &str) -> Result<(), Errno> {
    let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
    send(line, message.as_bytes(), flags).map(drop)
}

fn is_closed(line: &OwnedFd) -> bool {
    let mut polled = [PollFd::new(line, PollFlags::empty())];
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let _ = poll(&mut polled, Some(&now));
    polled
        .iter()
        .any(|fd| fd.revents().contains(PollFlags::HUP))
}

pub fn until_bach_goes(served: io::Result<()>) -> io::Result<()> {
    match served {
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            ) =>
        {
            Ok(())
        }
        served => served,
    }
}

pub enum FromBach {
    Nothing,
    Gone,
    Message(Vec<u8>, Option<OwnedFd>),
}

pub fn hears_bach(line: &OwnedFd) -> io::Result<FromBach> {
    let mut message = [0; MESSAGE];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut handed = RecvAncillaryBuffer::new(&mut space);
    let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
    let into = &mut [IoSliceMut::new(&mut message)];
    let came = match recvmsg(line, into, &mut handed, flags) {
        Ok(came) => came.bytes,
        Err(Errno::AGAIN | Errno::INTR) => return Ok(FromBach::Nothing),
        Err(error) => return Err(error.into()),
    };
    if came == 0 {
        return Ok(FromBach::Gone);
    }
    let handle = handed.drain().find_map(|handed| match handed {
        RecvAncillaryMessage::ScmRights(mut handles) => handles.next(),
        _ => None,
    });
    let message = message.get(..came).unwrap_or_default().to_vec();
    Ok(FromBach::Message(message, handle))
}

pub struct Program {
    number: u64,
    line: OwnedFd,
    second: Time,
    messages: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Nothing,
    Interrupted,
    Gone,
    Message,
}

impl Program {
    pub fn new(number: u64, line: OwnedFd, now: Time) -> Program {
        Program {
            number,
            line,
            second: now,
            messages: 0,
        }
    }

    pub fn number(&self) -> u64 {
        self.number
    }

    pub fn is_told(&self, message: &str) -> Result<(), Errno> {
        sends(&self.line, message)
    }

    pub fn says(&mut self, typed: &mut Secret, now: Time) -> Result<Heard, &'static str> {
        let flags = RecvFlags::DONTWAIT | RecvFlags::TRUNC;
        let came = typed.filled(|room| recv(&self.line, room, flags).map(|(_, whole)| whole));
        let gone = match came {
            Ok(0) => is_closed(&self.line),
            Ok(_) => false,
            Err(Errno::AGAIN) => return Ok(Heard::Nothing),
            Err(Errno::INTR) => return Ok(Heard::Interrupted),
            Err(_) => true,
        };
        if gone {
            return Ok(Heard::Gone);
        }
        if now.saturating_sub(self.second) >= 1_000 {
            self.second = now;
            self.messages = 0;
        }
        self.messages += 1;
        if self.messages > MESSAGES_A_SECOND {
            Err("it sent more than 100 messages in a second")
        } else if typed.bytes().len() > MESSAGE {
            Err("it sent a message that is too long")
        } else {
            Ok(Heard::Message)
        }
    }
}

impl AsFd for Program {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.line.as_fd()
    }
}

#[cfg(test)]
pub mod tests {
    use std::io::IoSlice;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use rustix::net::{
        AddressFamily, SendAncillaryBuffer, SendAncillaryMessage, SocketFlags, SocketType, sendmsg,
        socketpair,
    };

    use super::*;

    pub const PATIENCE: Duration = Duration::from_secs(20);

    pub fn pair() -> (OwnedFd, OwnedFd) {
        socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .expect("a pair of sockets")
    }

    pub fn hears(line: &OwnedFd) -> Option<String> {
        let begun = Instant::now();
        let mut bytes = [0; 2 * MESSAGE];
        loop {
            match recv(line, &mut bytes[..], RecvFlags::DONTWAIT) {
                Ok((0, _)) | Err(Errno::CONNRESET) => return None,
                Ok((came, _)) => {
                    return Some(String::from_utf8(bytes[..came].to_vec()).expect("a text"));
                }
                Err(Errno::AGAIN) => assert!(begun.elapsed() < PATIENCE, "nothing came"),
                Err(error) => panic!("{error}"),
            }
            sleep(Duration::from_millis(2));
        }
    }

    pub fn hands_over(line: &OwnedFd, message: &str, handle: &OwnedFd) {
        let handles = [handle.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut handed = SendAncillaryBuffer::new(&mut space);
        assert!(handed.push(SendAncillaryMessage::ScmRights(&handles)));
        let message = [IoSlice::new(message.as_bytes())];
        sendmsg(line, &message, &mut handed, SendFlags::empty()).expect("handed over");
    }
}

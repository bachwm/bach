use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::{Duration, Instant};

use rustix::event::epoll;
use rustix::io::Errno;
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, SocketFlags, SocketType, recv, recvmsg, sendmsg, socketpair,
};

pub(super) const MESSAGE_MOST: usize = 1024;
pub(super) const MESSAGES_A_SECOND: u32 = 100;
pub(super) const SILENT_FOR: Duration = Duration::from_secs(15);
const HANDLES_MOST: usize = 2;
const SHOWN_MOST: usize = 64;

pub(super) struct Line {
    ours: Option<OwnedFd>,
    runs: bool,
    takes_handles: bool,
    handed: Option<OwnedFd>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Said {
    Nothing,
    Text(String),
    Unread,
    Closed,
}

impl Line {
    pub(super) fn pair() -> Result<(Line, OwnedFd), String> {
        let (ours, theirs) = pair()?;
        let line = Line {
            ours: Some(ours),
            runs: false,
            takes_handles: false,
            handed: None,
        };
        Ok((line, theirs))
    }

    pub(super) fn runs(&mut self) {
        self.runs = true;
    }

    pub(super) fn takes_handles(&mut self) {
        self.takes_handles = true;
    }

    pub(super) fn handed(&mut self) -> Option<OwnedFd> {
        self.handed.take()
    }

    pub(super) fn says(&self, text: &str, handles: &[BorrowedFd<'_>]) -> bool {
        let Some(ours) = &self.ours else {
            return false;
        };
        let mut space =
            [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(HANDLES_MOST))];
        let mut with = SendAncillaryBuffer::new(&mut space);
        if !handles.is_empty() && !with.push(SendAncillaryMessage::ScmRights(handles)) {
            return false;
        }
        let bytes = [std::io::IoSlice::new(text.as_bytes())];
        let flags = SendFlags::NOSIGNAL | SendFlags::DONTWAIT;
        loop {
            match sendmsg(ours, &bytes, &mut with, flags) {
                Err(Errno::INTR) => {}
                sent => return sent.is_ok(),
            }
        }
    }

    pub(super) fn hears(&mut self) -> Said {
        let said = self.reads();
        match said {
            Said::Text(_) | Said::Unread => self.runs = true,
            Said::Closed => self.ours = None,
            Said::Nothing => {}
        }
        if said == Said::Closed && !self.runs {
            return Said::Nothing;
        }
        said
    }

    fn reads(&mut self) -> Said {
        self.handed = None;
        let Some(ours) = &self.ours else {
            return Said::Closed;
        };
        let mut space = [0; MESSAGE_MOST];
        let flags = RecvFlags::DONTWAIT | RecvFlags::TRUNC;
        loop {
            let came = match self.takes_handles {
                true => with_a_handle(ours, &mut space, flags, &mut self.handed),
                false => recv(ours, &mut space, flags).map(|(_, whole)| whole),
            };
            return match came {
                Err(Errno::INTR) => continue,
                Err(Errno::AGAIN) => Said::Nothing,
                Ok(0) | Err(_) => Said::Closed,
                Ok(whole) => space
                    .get(..whole)
                    .and_then(|bytes| std::str::from_utf8(bytes).ok())
                    .map_or(Said::Unread, |text| Said::Text(text.to_string())),
            };
        }
    }
}

fn with_a_handle(
    ours: &OwnedFd,
    space: &mut [u8],
    flags: RecvFlags,
    handed: &mut Option<OwnedFd>,
) -> rustix::io::Result<usize> {
    let mut room = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut with = RecvAncillaryBuffer::new(&mut room);
    let bytes = &mut [std::io::IoSliceMut::new(space)];
    let came = recvmsg(ours, bytes, &mut with, flags | RecvFlags::CMSG_CLOEXEC)?;
    *handed = with.drain().find_map(|message| match message {
        RecvAncillaryMessage::ScmRights(mut handles) => handles.next(),
        _ => None,
    });
    Ok(came.bytes)
}

pub(super) fn pair() -> Result<(OwnedFd, OwnedFd), String> {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .map_err(|error| format!("cannot make a line: {error}"))
}

pub(super) struct Lines(Result<OwnedFd, String>);

impl Default for Lines {
    fn default() -> Lines {
        let made = epoll::create(epoll::CreateFlags::CLOEXEC);
        Lines(made.map_err(|error| format!("cannot listen to lines: {error}")))
    }
}

impl Lines {
    pub(super) fn listens(&self, line: &Line) -> Result<(), String> {
        let all = self.0.as_ref().map_err(Clone::clone)?;
        let ours = line.ours.as_ref().ok_or("the line is closed")?;
        let data = epoll::EventData::new_u64(0);
        epoll::add(all, ours, data, epoll::EventFlags::IN)
            .map_err(|error| format!("cannot listen to a line: {error}"))
    }

    pub(super) fn waits(&self) -> Option<BorrowedFd<'_>> {
        self.0.as_ref().ok().map(AsFd::as_fd)
    }
}

pub(super) struct Pace {
    since: Instant,
    heard: u32,
}

impl Pace {
    pub(super) fn new(now: Instant) -> Pace {
        Pace {
            since: now,
            heard: 0,
        }
    }

    pub(super) fn keeps(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.since) >= Duration::from_secs(1) {
            *self = Pace::new(now);
        }
        self.heard = self.heard.saturating_add(1);
        self.heard <= MESSAGES_A_SECOND
    }
}

pub(super) fn shown(text: &str) -> String {
    shown_up_to(text, SHOWN_MOST)
}

pub(super) fn shown_up_to(text: &str, most: usize) -> String {
    text.chars()
        .map(|letter| match letter {
            '`' => '\'',
            letter if letter.is_control() => ' ',
            letter => letter,
        })
        .take(most)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use rustix::pipe::pipe;

    use super::*;

    #[test]
    fn at_most_one_handle_is_kept_of_all_that_come_and_only_until_the_next_word() {
        let (mut line, theirs) = Line::pair().unwrap();
        line.takes_handles();
        let program = Line {
            ours: Some(theirs),
            runs: true,
            takes_handles: false,
            handed: None,
        };
        let (reads, writes) = pipe().unwrap();
        let is_held = || {
            let mut byte = [0];
            rustix::io::ioctl_fionbio(&reads, true).unwrap();
            rustix::io::read(&reads, &mut byte) == Err(Errno::AGAIN)
        };
        assert!(program.says("ready", &[writes.as_fd(), writes.as_fd()]));
        drop(writes);
        assert_eq!(line.hears(), Said::Text("ready".to_string()));
        let kept = line.handed().unwrap();
        assert!(line.handed().is_none());
        assert!(is_held());
        drop(kept);
        assert!(!is_held());

        let (other, given) = pipe().unwrap();
        assert!(program.says("ready", &[given.as_fd()]));
        drop(given);
        assert!(program.says("ready", &[]));
        assert_eq!(line.hears(), Said::Text("ready".to_string()));
        assert_eq!(line.hears(), Said::Text("ready".to_string()));
        assert!(line.handed().is_none());
        assert_eq!(rustix::io::read(&other, &mut [0]), Ok(0));
    }
}

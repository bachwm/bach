use std::os::fd::{BorrowedFd, OwnedFd};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use super::lock::ENDED_WITHIN;
use crate::starter::{KILL_AFTER, TERM_AFTER};

const LOOKS_EVERY: Duration = Duration::from_millis(50);

pub trait Runner {
    fn process(&self) -> u32;
    fn has_ended(&self) -> bool;
    fn is_to_end(&self);
    fn is_killed(&self);
}

pub struct Process {
    number: u32,
    handle: OwnedFd,
}

impl Process {
    pub fn behind(stream: BorrowedFd<'_>) -> Result<Process, Errno> {
        Process::numbered(rustix::net::sockopt::socket_peercred(stream)?.pid)
    }

    pub(in crate::wayland) fn numbered(process: Pid) -> Result<Process, Errno> {
        let handle = pidfd_open(process, PidfdFlags::empty())?;
        Ok(Process {
            number: process.as_raw_nonzero().get().unsigned_abs(),
            handle,
        })
    }

    fn signals(&self, signal: Signal) {
        let _ = pidfd_send_signal(&self.handle, signal);
    }
}

impl Runner for Process {
    fn process(&self) -> u32 {
        self.number
    }

    fn has_ended(&self) -> bool {
        let mut looked = [PollFd::new(&self.handle, PollFlags::IN)];
        poll(&mut looked, Some(&Timespec::default())).is_ok_and(|ready| ready > 0)
    }

    fn is_to_end(&self) {
        self.signals(Signal::TERM);
    }

    fn is_killed(&self) {
        self.signals(Signal::KILL);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    LetGo,
    Told(Instant),
    Killed,
}

pub(super) struct Leaving {
    runner: Box<dyn Runner>,
    since: Instant,
    stage: Stage,
    next: Instant,
}

impl Leaving {
    pub(super) fn after(runner: Box<dyn Runner>, now: Instant) -> Option<Leaving> {
        (!runner.has_ended()).then(|| Leaving {
            runner,
            since: now,
            stage: Stage::LetGo,
            next: now + LOOKS_EVERY,
        })
    }

    #[cfg(test)]
    pub(super) fn since(&self) -> Instant {
        self.since
    }

    pub(super) fn next(&self) -> Instant {
        self.next
    }

    pub(super) fn is_over(&mut self, now: Instant) -> bool {
        let gone = now.saturating_duration_since(self.since);
        if self.runner.has_ended() {
            return true;
        }
        if gone >= ENDED_WITHIN {
            if self.stage != Stage::Killed {
                self.runner.is_killed();
            }
            return true;
        }
        match self.stage {
            Stage::LetGo if gone >= TERM_AFTER => {
                self.runner.is_to_end();
                self.stage = Stage::Told(now + KILL_AFTER);
            }
            Stage::Told(until) if now >= until => {
                self.runner.is_killed();
                self.stage = Stage::Killed;
            }
            _ => {}
        }
        self.next = now + LOOKS_EVERY;
        false
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "only a real process shows what the kernel does with the signals"
)]
mod tests {
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Child, Command};

    use rustix::process::{WaitOptions, waitpid};

    use super::*;

    fn sleeps() -> (Child, Process) {
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        let process = Process::numbered(Pid::from_child(&child)).unwrap();
        (child, process)
    }

    fn ends_within_a_second(process: &Process) -> bool {
        let mut looked = [PollFd::new(&process.handle, PollFlags::IN)];
        let second = Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        };
        poll(&mut looked, Some(&second)).unwrap() == 1
    }

    #[test]
    fn who_asks_over_the_socket_is_the_process_that_is_followed() {
        let (ours, _theirs) = UnixStream::pair().unwrap();
        let asks = Process::behind(ours.as_fd()).unwrap();
        assert_eq!(asks.process(), std::process::id());
        assert!(!asks.has_ended());
    }

    #[test]
    fn a_process_ends_when_it_is_told_to_and_one_that_stands_still_when_it_is_killed() {
        let (mut child, process) = sleeps();
        assert_eq!(process.process(), child.id());
        assert!(!process.has_ended());
        process.is_to_end();
        assert!(ends_within_a_second(&process) && process.has_ended());
        assert_eq!(child.wait().unwrap().signal(), Some(15));
        process.is_killed();

        let (mut child, process) = sleeps();
        process.signals(Signal::STOP);
        let stopped = waitpid(Some(Pid::from_child(&child)), WaitOptions::UNTRACED);
        assert!(stopped.unwrap().is_some_and(|(_, how)| how.stopped()));
        process.is_to_end();
        std::thread::sleep(Duration::from_millis(50));
        assert!(!process.has_ended());
        process.is_killed();
        assert!(ends_within_a_second(&process));
        assert_eq!(child.wait().unwrap().signal(), Some(9));
    }
}

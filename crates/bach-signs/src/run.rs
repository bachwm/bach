use std::io::{ErrorKind, Read};
use std::os::fd::{AsFd, BorrowedFd};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, PidfdFlags, Signal, kill_process_group, pidfd_open};

pub struct Run {
    child: Child,
    collected: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Limits<'a> {
    pub patience: Duration,
    pub bytes: usize,
    pub other_end: Option<BorrowedFd<'a>>,
}

impl Run {
    pub fn started(command: &mut Command) -> Option<(Run, ChildStdout)> {
        use std::os::unix::process::CommandExt;

        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .ok()?;
        let out = child.stdout.take();
        let run = Run {
            child,
            collected: false,
        };
        Some((run, out?))
    }

    pub(crate) fn answer(command: &mut Command, limits: Limits<'_>) -> Option<Vec<u8>> {
        let until = Instant::now() + limits.patience;
        let (mut run, mut out) = Run::started(command)?;
        let mut told = Vec::new();
        let mut piece = [0; 4096];
        loop {
            comes(out.as_fd(), until, limits.other_end)?;
            match out.read(&mut piece) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
                Ok(0) => break,
                Ok(read) => told.extend_from_slice(piece.get(..read).unwrap_or_default()),
            }
            if told.len() > limits.bytes {
                return None;
            }
        }
        let child = pidfd_open(run.process()?, PidfdFlags::empty()).ok()?;
        comes(child.as_fd(), until, limits.other_end)?;
        run.ends()?.success().then_some(told)
    }

    fn ends(&mut self) -> Option<ExitStatus> {
        if self.collected {
            return None;
        }
        if let Some(group) = self.process() {
            let _ = kill_process_group(group, Signal::KILL);
        }
        let _ = self.child.kill();
        self.collected = true;
        self.child.wait().ok()
    }

    fn process(&self) -> Option<Pid> {
        i32::try_from(self.child.id()).ok().and_then(Pid::from_raw)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.ends();
    }
}

fn comes(what: BorrowedFd<'_>, until: Instant, other_end: Option<BorrowedFd<'_>>) -> Option<()> {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let left = Timespec::try_from(left).ok()?;
        let mut waits = vec![PollFd::from_borrowed_fd(what, PollFlags::IN)];
        waits.extend(other_end.map(|end| PollFd::from_borrowed_fd(end, PollFlags::empty())));
        match poll(&mut waits, Some(&left)) {
            Err(Errno::INTR) => {}
            Err(_) | Ok(0) => return None,
            Ok(_) => {
                let gone = waits.get(1).is_some_and(|end| !end.revents().is_empty());
                return (!gone).then_some(());
            }
        }
    }
}

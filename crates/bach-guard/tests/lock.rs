#[cfg(test)]
mod lock {
    use std::fs::{File, read_to_string};
    use std::io::IoSlice;
    use std::mem::MaybeUninit;
    use std::os::fd::{AsFd, AsRawFd, OwnedFd};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::net::{
        AddressFamily, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
        SocketFlags, SocketType, recv, send, sendmsg, socketpair,
    };
    use rustix::process::geteuid;

    const PATIENCE: Duration = Duration::from_secs(20);

    fn pair() -> (OwnedFd, OwnedFd) {
        let kind = (AddressFamily::UNIX, SocketType::SEQPACKET);
        socketpair(kind.0, kind.1, SocketFlags::CLOEXEC, None).expect("a pair of sockets")
    }

    fn hears(line: &OwnedFd) -> String {
        let patience = Timespec::try_from(PATIENCE).expect("a time");
        let mut polled = [PollFd::new(line, PollFlags::IN)];
        assert_eq!(poll(&mut polled, Some(&patience)), Ok(1), "nothing came");
        let mut bytes = [0; 2_048];
        let (came, _) = recv(line, &mut bytes[..], RecvFlags::empty()).expect("a message");
        String::from_utf8(bytes[..came].to_vec()).expect("a text")
    }

    fn hears_until(line: &OwnedFd, last: &str) {
        let begun = Instant::now();
        loop {
            let said = hears(line);
            if said == last {
                return;
            }
            assert!(!said.is_empty(), "the line closed before `{last}` came");
            assert!(begun.elapsed() < PATIENCE, "`{last}` never came");
        }
    }

    fn says(line: &OwnedFd, message: &str) {
        send(line, message.as_bytes(), SendFlags::NOSIGNAL).expect("said");
    }

    fn guard() -> (Child, OwnedFd, OwnedFd) {
        let mut guard = Command::new(env!("CARGO_BIN_EXE_bach-guard"));
        guard.arg("--lock");
        started(guard)
    }

    fn started(mut guard: Command) -> (Child, OwnedFd, OwnedFd) {
        let (bach, theirs) = pair();
        let guard = guard
            .stdin(Stdio::from(theirs))
            .spawn()
            .expect("the guard starts");
        assert_eq!(hears(&bach), "here");
        says(&bach, "lock 1 1");
        let (program, theirs) = pair();
        let handles = [theirs.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut handed = SendAncillaryBuffer::new(&mut space);
        assert!(handed.push(SendAncillaryMessage::ScmRights(&handles)));
        let message = [IoSlice::new(b"program 1")];
        sendmsg(&bach, &message, &mut handed, SendFlags::empty()).expect("handed over");
        hears_until(&program, "ask");
        (guard, bach, program)
    }

    #[test]
    fn the_guard_goes_by_its_name_also_when_it_is_started_from_an_open_file() {
        let file = File::open(env!("CARGO_BIN_EXE_bach-guard")).expect("the program");
        let mut guard = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
        guard.arg("--lock");
        let (mut guard, bach, _program) = started(guard);
        let name = read_to_string(format!("/proc/{}/comm", guard.id())).expect("a name");
        assert_eq!(name, "bach-guard\n");
        drop(bach);
        assert!(guard.wait().expect("an end").success());
    }

    #[test]
    fn the_guard_ends_with_its_line_to_bach() {
        let (mut guard, bach, program) = guard();
        drop(bach);
        assert!(guard.wait().expect("an end").success());
        assert_eq!(hears(&program), "");
    }

    #[test]
    fn the_guard_works_also_where_no_memory_may_be_kept_out_of_the_swap_space() {
        let mut guard = Command::new("sh");
        guard
            .args([
                "-c",
                "ulimit -l 0 && exec \"$0\" --lock",
                env!("CARGO_BIN_EXE_bach-guard"),
            ])
            .stderr(Stdio::piped());
        let (guard, bach, _program) = started(guard);
        drop(bach);
        let ended = guard.wait_with_output().expect("an end");
        assert!(ended.status.success());
        let said = String::from_utf8_lossy(&ended.stderr);
        let is_the_limit_for_us = !geteuid().is_root();
        assert!(
            said.contains("may get into the swap space") || !is_the_limit_for_us,
            "{said}"
        );
    }

    #[test]
    fn the_guard_starts_its_own_program_as_the_checker() {
        let installed = ["/etc/pam.d", "/usr/lib/pam.d"]
            .iter()
            .any(|folder| Path::new(folder).join("bach-lock").exists());
        if installed {
            return;
        }
        let (mut guard, bach, program) = guard();
        says(&program, "password any");
        assert_eq!(hears(&program), "checking");
        assert_eq!(
            hears(&program),
            "unable there is no service file `bach-lock` for PAM"
        );
        assert_eq!(hears(&program), "wait 2");
        drop(bach);
        guard.wait().expect("an end");
    }
}

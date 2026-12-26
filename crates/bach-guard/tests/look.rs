#[cfg(test)]
mod look {
    use std::os::fd::OwnedFd;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::net::{AddressFamily, RecvFlags, SocketFlags, SocketType, recv, socketpair};

    const PATIENCE: Duration = Duration::from_secs(20);

    fn hears(line: &OwnedFd) -> String {
        let patience = Timespec::try_from(PATIENCE).expect("a time");
        let mut polled = [PollFd::new(line, PollFlags::IN)];
        assert_eq!(poll(&mut polled, Some(&patience)), Ok(1), "nothing came");
        let mut bytes = [0; 2_048];
        let (came, _) = recv(line, &mut bytes[..], RecvFlags::empty()).expect("a message");
        String::from_utf8(bytes[..came].to_vec()).expect("a text")
    }

    #[test]
    fn it_says_on_its_line_alone_whether_a_password_can_be_checked_here() {
        let kind = (AddressFamily::UNIX, SocketType::SEQPACKET);
        let (bach, theirs) =
            socketpair(kind.0, kind.1, SocketFlags::CLOEXEC, None).expect("a pair of sockets");
        let ended = Command::new(env!("CARGO_BIN_EXE_bach-guard"))
            .arg("--look")
            .stdin(Stdio::from(theirs))
            .output()
            .expect("the guard runs");
        assert!(ended.status.success(), "{:?}", ended.status);
        assert!(ended.stdout.is_empty() && ended.stderr.is_empty());
        let installed = ["/etc/pam.d", "/usr/lib/pam.d"]
            .iter()
            .any(|folder| Path::new(folder).join("bach-lock").exists());
        let mut said = Vec::new();
        while let word = hears(&bach)
            && !word.is_empty()
        {
            said.push(word);
        }
        if installed {
            let last = said.last().expect("a word");
            assert!(last == "ready" || last.starts_with("unable "), "{said:?}");
        } else {
            let why = "unable there is no service file `bach-lock` for PAM";
            assert_eq!(said, [why]);
        }
    }

    #[test]
    fn a_line_that_nobody_reads_ends_it() {
        let kind = (AddressFamily::UNIX, SocketType::SEQPACKET);
        let (bach, theirs) =
            socketpair(kind.0, kind.1, SocketFlags::CLOEXEC, None).expect("a pair of sockets");
        drop(bach);
        let ended = Command::new(env!("CARGO_BIN_EXE_bach-guard"))
            .arg("--look")
            .stdin(Stdio::from(theirs))
            .output()
            .expect("the guard runs");
        assert_eq!(ended.status.code(), Some(1));
    }
}

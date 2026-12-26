#[cfg(test)]
mod tests {
    use std::io::{IoSlice, Read, Write};
    use std::mem::MaybeUninit;
    use std::os::fd::AsFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const LONGEST: Duration = Duration::from_secs(10);
    const ANSWER: &str = "the lock is handed to the program that bachctl runs; it has 10 seconds\ntold WAYLAND_DISPLAY=wayland-7\ntold XDG_RUNTIME_DIR=/run/user/7\nend of answer\n";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bachctl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn hands_over(mut stream: &UnixStream, handed: &UnixStream) {
        let mut request = [0; 64];
        let read = stream.read(&mut request).unwrap();
        assert_eq!(&request[..read], b"lock take plain\n");
        let fds = [handed.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
        assert!(ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&fds)));
        let sent = rustix::net::sendmsg(
            stream,
            &[IoSlice::new(ANSWER.as_bytes())],
            &mut ancillary,
            rustix::net::SendFlags::empty(),
        )
        .unwrap();
        stream.write_all(&ANSWER.as_bytes()[sent..]).unwrap();
    }

    fn within<T>(
        child: &mut Child,
        what: &str,
        mut looks: impl FnMut(&mut Child) -> Option<T>,
    ) -> T {
        let until = Instant::now() + LONGEST;
        while Instant::now() < until {
            if let Some(found) = looks(child) {
                return found;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let ended = child.wait();
        let mut said = String::new();
        if let Some(mut errors) = child.stderr.take() {
            let _ = errors.read_to_string(&mut said);
        }
        panic!("{what} did not happen: bachctl ended {ended:?} and said {said:?}");
    }

    fn taken_with(name: &str, program: &[&str]) -> (u32, u32, String, String, Option<i32>) {
        let folder = folder(name);
        let path = folder.join("bach.sock");
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_bachctl"))
            .args(["lock", "take", "--socket"])
            .arg(&path)
            .args(program)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (stream, _) = within(&mut child, "a request", |_| listener.accept().ok());
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(LONGEST)).unwrap();
        let asks = rustix::net::sockopt::socket_peercred(stream.as_fd()).unwrap();
        let asks = asks.pid.as_raw_nonzero().get().unsigned_abs();
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        hands_over(&stream, &theirs);
        drop((stream, theirs));
        let ended = within(&mut child, "its end", |child| child.try_wait().unwrap());
        let (mut heard, mut said) = (String::new(), String::new());
        ours.read_to_string(&mut heard).unwrap();
        let mut errors = child.stderr.take().unwrap();
        errors.read_to_string(&mut said).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        (child.id(), asks, heard, said, ended.code())
    }

    #[test]
    fn the_process_that_asks_bach_for_the_lock_becomes_the_lock_program() {
        let says = "echo \"$$ $WAYLAND_DISPLAY\" >&\"$WAYLAND_SOCKET\"; exit 3";
        let (process, asks, heard, said, code) = taken_with("becomes", &["bash", "-c", says]);
        assert_eq!(asks, process);
        assert_eq!(heard, format!("{process} wayland-7\n"));
        assert!(said.starts_with("bachctl: the lock is handed to the program"));
        assert_eq!(code, Some(3));
    }

    #[test]
    fn a_lock_program_that_is_not_there_gives_the_connection_back_with_a_word() {
        let (_, _, heard, said, code) = taken_with("missing", &["/nowhere/my-lock"]);
        assert_eq!(heard, "");
        assert!(said.contains("cannot run /nowhere/my-lock"), "{said}");
        assert_eq!(code, Some(1));
    }
}

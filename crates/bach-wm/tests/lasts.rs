#[cfg(test)]
mod lasts {
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, socket_with};

    const WAIT: Duration = Duration::from_secs(10);

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bach-wm-lasts-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn lasts_with(paths: &[&Path]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_bach-wm"))
            .arg("--lasts-with")
            .args(paths)
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn within<T>(mut done: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(done) = done() {
                return done;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn code(program: &mut Child) -> Option<i32> {
        within(|| program.try_wait().unwrap()).code()
    }

    fn goes_on(program: &mut Child) {
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(program.try_wait().unwrap(), None);
    }

    #[test]
    fn the_program_of_the_session_ends_with_bach() {
        let dir = scratch("ends");
        let path = dir.join("wayland-7");
        assert_eq!(code(&mut lasts_with(&[&path])), Some(1));
        assert_eq!(code(&mut lasts_with(&[])), Some(2));
        assert_eq!(code(&mut lasts_with(&[&path, &path])), Some(2));
        let bach = UnixListener::bind(&path).unwrap();
        bach.set_nonblocking(true).unwrap();
        let mut program = lasts_with(&[&path]);
        let (line, _) = within(|| bach.accept().ok());
        goes_on(&mut program);
        drop(line);
        assert_eq!(code(&mut program), Some(0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn full(path: &Path) -> (UnixListener, UnixStream) {
        let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
        let bach = socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None).unwrap();
        rustix::net::bind(&bach, &SocketAddrUnix::new(path).unwrap()).unwrap();
        rustix::net::listen(&bach, 0).unwrap();
        let first = UnixStream::connect(path).unwrap();
        (UnixListener::from(bach), first)
    }

    #[test]
    fn it_waits_for_a_busy_bach_and_ends_when_that_one_goes() {
        let dir = scratch("busy");
        let path = dir.join("answers");
        let (bach, _first) = full(&path);
        let mut program = lasts_with(&[&path]);
        goes_on(&mut program);
        let first = within(|| bach.accept().ok());
        let second = within(|| bach.accept().ok());
        goes_on(&mut program);
        drop((first, second));
        assert_eq!(code(&mut program), Some(0));
        let path = dir.join("goes");
        let (bach, _first) = full(&path);
        let mut program = lasts_with(&[&path]);
        goes_on(&mut program);
        drop(bach);
        assert_eq!(code(&mut program), Some(1));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

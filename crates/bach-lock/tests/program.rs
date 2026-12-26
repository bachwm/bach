#[cfg(test)]
mod program {
    use std::fs;
    use std::io::{IoSlice, Read};
    use std::mem::MaybeUninit;
    use std::os::fd::{AsFd, AsRawFd, OwnedFd};
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitStatus, Stdio};
    use std::time::{Duration, Instant};

    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::net::{
        AddressFamily, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
        SocketFlags, SocketType, recv, sendmsg, socketpair,
    };

    const LONGEST: Duration = Duration::from_secs(30);

    fn pair() -> (OwnedFd, OwnedFd) {
        let (flags, kind) = (SocketFlags::CLOEXEC, SocketType::SEQPACKET);
        socketpair(AddressFamily::UNIX, kind, flags, None).unwrap()
    }

    struct Started {
        program: Child,
        line: OwnedFd,
    }

    #[derive(Clone, Copy)]
    struct Kind {
        name: &'static str,
        file: &'static str,
        line: &'static str,
        contract: &'static str,
        starts: &'static str,
    }

    const LOCK: Kind = Kind {
        name: "bach-lock",
        file: env!("CARGO_BIN_EXE_bach-lock"),
        line: "BACH_LOCK_LINE",
        contract: "guarded 1",
        starts: "lock 1",
    };
    const LOGIN: Kind = Kind {
        name: "bach-login",
        file: env!("CARGO_BIN_EXE_bach-login"),
        line: "BACH_LOGIN_LINE",
        contract: "login 1",
        starts: "start",
    };

    impl Started {
        fn at(home: &str) -> Self {
            Self::a(LOCK, home)
        }

        fn a(kind: Kind, home: &str) -> Self {
            let file = fs::File::open(kind.file).unwrap();
            let (line, its) = pair();
            let program = Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()))
                .env_clear()
                .env(kind.line, "0")
                .env("HOME", home)
                .stdin(Stdio::from(its))
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let started = Self { program, line };
            assert_eq!(started.hears(), kind.contract);
            started
        }

        fn hears(&self) -> String {
            let mut bytes = [0; 2_048];
            let longest = Timespec::try_from(LONGEST).unwrap();
            let mut wanted = [PollFd::new(&self.line, PollFlags::IN)];
            assert_eq!(poll(&mut wanted, Some(&longest)), Ok(1));
            let (length, _) = recv(&self.line, &mut bytes, RecvFlags::DONTWAIT).unwrap();
            String::from_utf8(bytes[..length].to_vec()).unwrap()
        }

        fn says(&self, text: &str, handles: &[&dyn AsFd]) {
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(3))];
            let mut with = SendAncillaryBuffer::new(&mut space);
            let handles: Vec<_> = handles.iter().map(|handle| handle.as_fd()).collect();
            if !handles.is_empty() {
                assert!(with.push(SendAncillaryMessage::ScmRights(&handles)));
            }
            let text = [IoSlice::new(text.as_bytes())];
            sendmsg(&self.line, &text, &mut with, SendFlags::NOSIGNAL).unwrap();
        }

        fn ends(mut self) -> (ExitStatus, String) {
            let begun = Instant::now();
            while self.program.try_wait().unwrap().is_none() {
                assert!(begun.elapsed() < LONGEST);
                std::thread::sleep(Duration::from_millis(2));
            }
            let mut said = String::new();
            let mut from = self.program.stderr.take().unwrap();
            from.read_to_string(&mut said).unwrap();
            (self.program.wait().unwrap(), said)
        }
    }

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let name = format!("bach-lock-program-{name}-{}", std::process::id());
            let home = std::env::temp_dir().join(name);
            fs::create_dir_all(home.join(".config/bach")).unwrap();
            Self(home)
        }

        fn path(&self) -> &str {
            self.0.to_str().unwrap()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn it_prepares_says_what_troubles_it_and_ends() {
        let home = Home::new("prepares");
        let picture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/two-colours.jpg");
        let settings = [
            (format!("version 1\nbackground \"{picture}\"\n"), None),
            (
                String::from("version 1\nbackground \"~/none.jpg\"\n"),
                Some("none.jpg cannot be read"),
            ),
            (
                String::from("version 1\nblur 3\n"),
                Some("lock.kdl, line 2: "),
            ),
        ];
        let kept = home.0.join(".cache/bach-lock/background");
        for (text, trouble) in settings {
            fs::write(home.0.join(".config/bach/lock.kdl"), text).unwrap();
            let started = Started::at(home.path());
            started.says("a word of a later Bach", &[]);
            started.says("prepare", &[]);
            if let Some(trouble) = trouble {
                let said = started.hears();
                assert!(
                    said.starts_with("trouble ") && said.contains(trouble),
                    "{said}"
                );
            }
            assert_eq!(started.hears(), "ready");
            let is_a_picture = fs::metadata(&kept).unwrap().len() > 20_000;
            assert_eq!(is_a_picture, trouble.is_none());
            let (how, said) = started.ends();
            assert!(how.success() && said.is_empty(), "{how} {said}");
        }
    }

    #[test]
    fn each_ends_when_bach_speaks_another_contract_or_is_gone() {
        for kind in [LOCK, LOGIN] {
            let started = Started::a(kind, "/");
            started.says("refused other 2, other 3", &[]);
            let (how, said) = started.ends();
            assert_eq!(how.code(), Some(1));
            let why = "this Bach speaks another contract: other 2, other 3";
            assert_eq!(said, format!("{}: {why}\n", kind.name));
            let Started { program, line } = Started::a(kind, "/");
            drop(line);
            let (line, _) = pair();
            let (how, said) = Started { program, line }.ends();
            assert!(how.success() && said.is_empty(), "{how} {said}");
        }
    }

    #[test]
    fn each_says_why_it_cannot_begin() {
        let gone = || UnixStream::pair().unwrap().0;
        let (guard, _its) = pair();
        for (kind, with) in [(LOCK, "the lock"), (LOGIN, "the start")] {
            let starts: [(&[&dyn AsFd], String); 3] = [
                (&[], format!("two handles were to come with {with}, not 0")),
                (
                    &[&guard],
                    format!("two handles were to come with {with}, not 1"),
                ),
                (&[&gone(), &guard], "Bach did not answer: ".to_string()),
            ];
            for (handles, why) in starts {
                let started = Started::a(kind, "/");
                started.says("a word of a later Bach", &[]);
                started.says(kind.starts, handles);
                let (how, said) = started.ends();
                assert_eq!(how.code(), Some(1));
                assert!(said.contains(&format!("{}: {why}", kind.name)), "{said}");
            }
        }
    }

    #[test]
    fn each_is_started_by_bach_alone_and_nobody_looks_into_it() {
        for kind in [LOCK, LOGIN] {
            for line in [None, Some(""), Some("x"), Some("77"), Some("-1")] {
                let mut program = Command::new(kind.file);
                program.env_remove(kind.line).stdin(Stdio::null());
                if let Some(line) = line {
                    program.env(kind.line, line);
                }
                let ended = program.output().unwrap();
                assert_eq!(ended.status.code(), Some(1), "{line:?}");
                let says = format!("{}: ", kind.name);
                assert!(ended.stderr.starts_with(says.as_bytes()), "{line:?}");
            }
            let started = Started::a(kind, "/");
            let name = fs::read_to_string(format!("/proc/{}/comm", started.program.id()));
            assert_eq!(name.unwrap(), format!("{}\n", kind.name));
            let own = format!("/proc/{}/environ", started.program.id());
            assert_eq!(fs::metadata(own).unwrap().uid(), 0);
            drop(started.line);
        }
    }
}

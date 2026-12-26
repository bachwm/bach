#[cfg(test)]
mod login {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};
    use std::time::Duration;

    use rustix::fs::{Mode, OFlags, open};
    use rustix::net::sockopt::{Timeout, set_socket_timeout};
    use rustix::net::{
        AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType, recv, send, socketpair,
    };
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    use rustix::time::{ClockId, clock_gettime};

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let name = format!("bach login's {name} {}", std::process::id());
            let path = std::env::temp_dir().join(name);
            fs::create_dir(&path).expect("a new folder");
            let profile = "touch \"$HOME/mark\"\nexport FROM_PROFILE=yes\nset -- other words\n";
            fs::write(path.join(".profile"), profile).expect("a profile");
            let shell = path.join("a shell");
            fs::write(&shell, "#!/bin/sh\necho \"shell $# $FROM_PROFILE\"\n").expect("a shell");
            fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).expect("its rights");
            Home(path)
        }

        fn begins(&self, guard: &Path, words: &[&str]) -> Output {
            Command::new(guard)
                .args(words)
                .env("HOME", &self.0)
                .env("SHELL", self.0.join("a shell"))
                .output()
                .expect("the guard starts")
        }

        fn has_a_mark(&self) -> bool {
            self.0.join("mark").exists()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn asleep(more: i64) -> String {
        let milliseconds = |clock| {
            let now = clock_gettime(clock);
            now.tv_sec * 1_000 + now.tv_nsec / 1_000_000
        };
        let slept = (0..100).find_map(|_| {
            let awake = milliseconds(ClockId::Monotonic);
            let boot = milliseconds(ClockId::Boottime);
            (milliseconds(ClockId::Monotonic) - awake <= 1).then_some(boot - awake)
        });
        (slept.expect("two clocks read within a millisecond, once in 100 times") + more).to_string()
    }

    const GUARD: &str = env!("CARGO_BIN_EXE_bach-guard");

    #[test]
    fn a_session_begins_with_the_profile_and_from_any_path() {
        let home = Home::new("good");
        let moved = home.0.join("it's here");
        fs::copy(GUARD, &moved).expect("a copy");
        for guard in [Path::new(GUARD), &moved] {
            let ended = home.begins(guard, &["--begin", &asleep(0), "shell"]);
            assert_eq!(
                String::from_utf8_lossy(&ended.stdout),
                "shell 0 yes\n",
                "{}",
                String::from_utf8_lossy(&ended.stderr)
            );
            assert!(ended.status.success());
        }
        assert!(home.has_a_mark());
    }

    #[test]
    fn nothing_begins_after_a_sleep_neither_the_profile_nor_the_session() {
        let home = Home::new("slept");
        for step in ["--begin", "--begun"] {
            let ended = home.begins(Path::new(GUARD), &[step, &asleep(90_000), "shell"]);
            assert!(!ended.status.success());
            assert!(ended.stdout.is_empty());
            let said = String::from_utf8_lossy(&ended.stderr);
            assert!(said.contains("the computer slept"), "{said}");
        }
        assert!(!home.has_a_mark());
    }

    #[test]
    fn the_text_login_says_why_it_cannot_run() {
        let mut login = Command::new(GUARD);
        login.args(["--login", "--text"]).env_remove("GREETD_SOCK");
        let ended = login.output().expect("the guard starts");
        assert!(!ended.status.success());
        assert!(String::from_utf8_lossy(&ended.stderr).contains("greetd"));
    }

    #[test]
    fn a_login_is_tried_only_at_a_terminal_and_not_knowing_is_no_yes() {
        let tried = |name: &str| {
            Command::new(GUARD)
                .args(["--try", name])
                .stdin(Stdio::null())
                .output()
                .expect("the guard starts")
        };
        for name in ["root", "nobody by this name", ""] {
            let ended = tried(name);
            assert_eq!(ended.status.code(), Some(2));
            assert!(ended.stdout.is_empty());
            let said = String::from_utf8_lossy(&ended.stderr).into_owned();
            assert_eq!(said, "a password is asked for only at a terminal\n");
        }
    }

    #[test]
    fn only_our_login_and_the_one_to_take_its_place_are_tried() {
        for (service, says) in [
            (
                "bach-login.new",
                "a password is asked for only at a terminal",
            ),
            ("login", "usage:"),
            ("../../tmp/bach-login", "usage:"),
        ] {
            let ended = Command::new(GUARD)
                .args(["--try", "root", service])
                .stdin(Stdio::null())
                .output()
                .expect("the guard starts");
            assert_eq!(ended.status.code(), Some(2));
            assert!(String::from_utf8_lossy(&ended.stderr).contains(says));
        }
    }

    #[test]
    fn nobody_is_asked_where_the_question_cannot_be_seen() {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let ours = openpt(flags).expect("a terminal");
        grantpt(&ours).expect("its rights");
        unlockpt(&ours).expect("open to all");
        let name = ptsname(&ours, Vec::new()).expect("its name");
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let console = open(&name, flags, Mode::empty()).expect("its other end");
        let ended = Command::new(GUARD)
            .args(["--try", "root"])
            .stdin(console)
            .output()
            .expect("the guard starts");
        assert_eq!(ended.status.code(), Some(2));
        assert!(ended.stdout.is_empty());
        let said = String::from_utf8_lossy(&ended.stderr).into_owned();
        assert_eq!(said, "a password is asked for only at a terminal\n");
    }

    #[test]
    fn the_guard_of_the_drawn_login_speaks_to_bach_over_its_standard_input() {
        let (bach, line) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .expect("a pair of sockets");
        set_socket_timeout(&bach, Timeout::Recv, Some(Duration::from_secs(20))).expect("a limit");
        let mut guard = Command::new(GUARD)
            .arg("--login")
            .env_remove("GREETD_SOCK")
            .stdin(line)
            .spawn()
            .expect("the guard starts");
        let hears = || {
            let mut message = [0; 1_024];
            let (came, _) = recv(&bach, &mut message[..], RecvFlags::empty()).expect("a word");
            String::from_utf8_lossy(&message[..came]).into_owned()
        };
        assert_eq!(hears(), "here");
        let begin = b"login remembers /x/bach-guard";
        send(&bach, begin, SendFlags::empty()).expect("room");
        let why = hears();
        let no_greetd = why.starts_with("failed ") && why.contains("greetd");
        assert!(no_greetd || why.starts_with("unable "), "{why}");
        drop(bach);
        assert!(guard.wait().expect("an end").success());
    }
}

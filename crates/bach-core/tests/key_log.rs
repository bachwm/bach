#[cfg(test)]
mod key_log {
    use std::io::{Read, pipe};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use rustix::io::{Errno, ioctl_fionbio, write};

    const MODES: [&str; 2] = ["--tty", "--login"];
    const LEFT_OUT: &str = "WAYLAND_DEBUG would write each key into the log";
    const NO_SEAT: &str = "cannot take over the seat";
    const FAILED: i32 = 1;
    const WITHIN: Duration = Duration::from_secs(20);
    const STEP: Duration = Duration::from_millis(10);

    #[expect(
        clippy::disallowed_methods,
        reason = "a test starts Bach itself, where no seat answers, so it never comes near a screen"
    )]
    fn told_to_log(mode: &str, says: impl Into<Stdio>) -> Child {
        let nowhere = std::env::temp_dir().join(format!("bach-key-log-{}", std::process::id()));
        let no_bus = format!("unix:path={}", nowhere.join("bus").display());
        Command::new(env!("CARGO_BIN_EXE_bach"))
            .arg(mode)
            .env("WAYLAND_DEBUG", "1")
            .env("LIBSEAT_BACKEND", "seatd")
            .env("SEATD_SOCK", nowhere.join("seat"))
            .env("DBUS_SYSTEM_BUS_ADDRESS", no_bus)
            .env("XDG_RUNTIME_DIR", &nowhere)
            .env("XDG_CONFIG_HOME", &nowhere)
            .env("XDG_STATE_HOME", &nowhere)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(says)
            .spawn()
            .unwrap()
    }

    fn ends_without_a_seat(mode: &str, mut bach: Child) {
        let until = Instant::now() + WITHIN;
        let ended = loop {
            match bach.try_wait().unwrap() {
                Some(ended) => break ended,
                None if Instant::now() < until => std::thread::sleep(STEP),
                None => {
                    bach.kill().unwrap();
                    bach.wait().unwrap();
                    panic!("{mode}: it still runs");
                }
            }
        };
        assert_eq!(ended.code(), Some(FAILED), "{mode}");
    }

    #[test]
    fn bach_says_once_that_it_logs_no_keys_and_goes_on_without_the_variable() {
        for mode in MODES {
            let (mut said, says) = pipe().unwrap();
            ends_without_a_seat(mode, told_to_log(mode, says));
            let mut all = String::new();
            said.read_to_string(&mut all).unwrap();
            assert_eq!(all.matches(LEFT_OUT).count(), 1, "{mode}: {all}");
            assert!(all.contains(NO_SEAT), "{mode}: {all}");
        }
    }

    #[test]
    fn bach_ends_although_nobody_reads_what_it_says() {
        let others = ["--no-such-option", "--starter", "--listener"];
        for mode in MODES.into_iter().chain(others) {
            let (_unread, says) = pipe().unwrap();
            ioctl_fionbio(&says, true).unwrap();
            while write(&says, &[b'x'; 4096]) != Err(Errno::AGAIN) {}
            while write(&says, b"x") != Err(Errno::AGAIN) {}
            ioctl_fionbio(&says, false).unwrap();
            ends_without_a_seat(mode, told_to_log(mode, says));
        }
    }
}

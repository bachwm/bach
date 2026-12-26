#[cfg(test)]
#[path = "../src/backend/test_bus.rs"]
mod test_bus;

#[cfg(test)]
mod tests {
    use std::os::fd::{AsFd, OwnedFd};
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use bach_core::starter::{Ending, Heard, Helper, Starter};
    use rustix::event::{PollFd, PollFlags, poll};
    use rustix::net::{AddressFamily, RecvFlags, SocketFlags, SocketType, recv, socketpair};
    use rustix::time::Timespec;
    use zbus::Connection;
    use zbus::connection::Builder;

    use crate::test_bus::{Bus, folder};

    const BACH: &str = env!("CARGO_BIN_EXE_bach");
    const ADDRESS: &str = "DBUS_SESSION_BUS_ADDRESS";
    const WITHIN: Duration = Duration::from_secs(10);
    const NAME: &str = "org.freedesktop.ScreenSaver";
    const PATH: &str = "/org/freedesktop/ScreenSaver";
    const MIB: usize = 1024 * 1024;
    const ABORTED: i32 = 6;

    fn line() -> (OwnedFd, OwnedFd) {
        let (family, kind) = (AddressFamily::UNIX, SocketType::SEQPACKET);
        socketpair(family, kind, SocketFlags::CLOEXEC, None).unwrap()
    }

    fn ready(file: &impl AsFd, until: Instant) {
        let left = until.saturating_duration_since(Instant::now());
        let wait = Timespec::try_from(left).unwrap();
        let mut fds = [PollFd::new(file, PollFlags::IN)];
        assert_ne!(poll(&mut fds, Some(&wait)).unwrap(), 0, "nothing was told");
    }

    fn told(line: &OwnedFd) -> String {
        ready(line, Instant::now() + WITHIN);
        let mut bytes = [0; 1024];
        let (length, _) = recv(line, &mut bytes, RecvFlags::empty()).unwrap();
        String::from_utf8(bytes[..length].to_vec()).unwrap()
    }

    fn heard(starter: &mut Starter) -> Heard {
        let until = Instant::now() + WITHIN;
        loop {
            ready(starter, until);
            if let Some(first) = starter.heard().unwrap().into_iter().next() {
                return first;
            }
        }
    }

    fn starts_listening(starter: &mut Starter) -> (u64, u32, OwnedFd) {
        let (ours, theirs) = line();
        let id = starter
            .start_helper(Helper::Listener, theirs.as_fd())
            .unwrap();
        drop(theirs);
        let Heard::Started { id: started, pid } = heard(starter) else {
            panic!("it did not start");
        };
        assert_eq!(started, id);
        assert_eq!(told(&ours), "hears");
        (id, pid, ours)
    }

    fn app(address: &str) -> Connection {
        zbus::block_on(Builder::address(address).build()).unwrap()
    }

    fn asks(app: &Connection, name: &str) -> zbus::Result<u32> {
        let body = (name, "a video");
        let asked = app.call_method(Some(NAME), PATH, Some(NAME), "Inhibit", &body);
        zbus::block_on(asked)?.body().deserialize()
    }

    fn takes_back(app: &Connection, number: u32) -> zbus::Result<()> {
        let asked = app.call_method(Some(NAME), PATH, Some(NAME), "UnInhibit", &number);
        zbus::block_on(asked).map(drop)
    }

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the listener finds the session bus in the environment, so this test runs itself in a process of its own"
    )]
    fn it_runs_apart_from_bach_and_a_message_that_is_too_large_ends_only_it() {
        let Ok(address) = std::env::var("BACH_TEST_BUS") else {
            let bus = Bus::start(folder());
            let name =
                "tests::it_runs_apart_from_bach_and_a_message_that_is_too_large_ends_only_it";
            let own = std::env::current_exe().unwrap();
            let status = Command::new(own)
                .args(["--exact", name, "--nocapture"])
                .env("BACH_TEST_BUS", bus.address())
                .env(ADDRESS, bus.address())
                .status();
            assert!(status.unwrap().success());
            return;
        };
        let mut starter = Starter::launch_from(Path::new(BACH)).unwrap();
        let (id, pid, line) = starts_listening(&mut starter);
        let of = |what: &str| std::fs::read_to_string(format!("/proc/{pid}/{what}")).unwrap();
        assert_eq!(of("comm"), "bach-listener\n");
        assert_eq!(of("cmdline"), "bach\0--listener\0");
        let player = app(&address);
        let number = asks(&player, "player").unwrap();
        let own = std::process::id();
        let begins = |number: u32| format!("asks\n{number}\n{own}\nplayer\n");
        let said = told(&line);
        assert!(said.starts_with(&begins(number)), "{said:?}");
        assert!(asks(&player, &"x".repeat(100 * MIB)).is_err());
        let how = Ending::Signal(ABORTED);
        assert_eq!(heard(&mut starter), Heard::Ended { id, how });
        let (again, _, line) = starts_listening(&mut starter);
        assert_ne!(again, id);
        let next = asks(&player, "player").unwrap();
        let said = told(&line);
        assert!(said.starts_with(&begins(next)), "{said:?}");
        assert_ne!(next, number);
        assert!(takes_back(&player, number).is_err());
        takes_back(&player, next).unwrap();
        assert_eq!(told(&line), format!("stops\n{next}"));
        drop(line);
        let how = Ending::Code(0);
        assert_eq!(heard(&mut starter), Heard::Ended { id: again, how });
        assert!(starter.stop().unwrap().success());
    }

    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs the listener by hand, as a person would"
    )]
    fn it_refuses_to_run_by_hand() {
        let ran = Command::new(BACH)
            .arg("--listener")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!ran.status.success());
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(said.contains("is started by Bach itself"), "{said}");
    }
}

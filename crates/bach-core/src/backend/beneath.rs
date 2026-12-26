use std::ffi::OsStr;
use std::fs;
use std::ops::RangeInclusive;
use std::os::fd::OwnedFd;

use rustix::fs::{Mode, OFlags, open};
use rustix::io::Errno;
use rustix::termios::{
    InputModes, LocalModes, OptionalActions, QueueSelector, tcflush, tcgetattr, tcsetattr,
};

const TERMINAL: &str = "/dev/tty";
const CONSOLES: RangeInclusive<u32> = 1..=63;
const FIRST_DEVICE: u32 = 4 << 8;
const SIGNALS_A_BREAK: InputModes = InputModes::BRKINT;
const SHOWS_OR_SIGNALS: LocalModes = LocalModes::ECHO
    .union(LocalModes::ECHONL)
    .union(LocalModes::ISIG);

pub struct Beneath {
    console: OwnedFd,
    input: InputModes,
    local: LocalModes,
}

impl Beneath {
    pub fn found(named: Option<&OsStr>) -> Result<Self, String> {
        let stat = fs::read("/proc/self/stat").unwrap_or_default();
        let path = path(&stat, named).ok_or("Bach does not know which one it is")?;
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        open(&path, flags, Mode::empty())
            .and_then(Self::quieted)
            .map_err(|error| format!("{path}: {error}"))
    }

    fn quieted(console: OwnedFd) -> Result<Self, Errno> {
        let mut beneath = Self {
            console,
            input: InputModes::empty(),
            local: LocalModes::empty(),
        };
        beneath.forgets()?;
        Ok(beneath)
    }

    pub fn forgets(&mut self) -> Result<(), Errno> {
        let quieted = self.quiets();
        tcflush(&self.console, QueueSelector::IFlush)?;
        quieted
    }

    fn quiets(&mut self) -> Result<(), Errno> {
        let mut now = tcgetattr(&self.console)?;
        let input = now.input_modes & SIGNALS_A_BREAK;
        let local = now.local_modes & SHOWS_OR_SIGNALS;
        if input.is_empty() && local.is_empty() {
            return Ok(());
        }
        now.input_modes.remove(input);
        now.local_modes.remove(local);
        self.input |= input;
        self.local |= local;
        tcsetattr(&self.console, OptionalActions::Now, &now)
    }

    fn gives_back(&self) -> Result<(), Errno> {
        tcflush(&self.console, QueueSelector::IFlush)?;
        let mut now = tcgetattr(&self.console)?;
        now.input_modes |= self.input;
        now.local_modes |= self.local;
        tcsetattr(&self.console, OptionalActions::Now, &now)
    }
}

impl Drop for Beneath {
    fn drop(&mut self) {
        let _ = self.gives_back();
    }
}

fn path(stat: &[u8], named: Option<&OsStr>) -> Option<String> {
    if terminal(stat).is_some_and(|device| CONSOLES.contains(&device.wrapping_sub(FIRST_DEVICE))) {
        return Some(TERMINAL.to_string());
    }
    let named: u32 = named?.to_str()?.parse().ok()?;
    CONSOLES
        .contains(&named)
        .then(|| format!("{TERMINAL}{named}"))
}

fn terminal(stat: &[u8]) -> Option<u32> {
    let name_ends = stat.iter().rposition(|byte| *byte == b')')?;
    let after = std::str::from_utf8(stat.get(name_ends + 1..)?).ok()?;
    after.split_ascii_whitespace().nth(4)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rustix::io::{ioctl_fionread, read, write};
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

    use super::*;

    fn keyboard_and_console() -> (OwnedFd, OwnedFd) {
        let keyboard = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC);
        let keyboard = keyboard.unwrap();
        grantpt(&keyboard).unwrap();
        unlockpt(&keyboard).unwrap();
        let name = ptsname(&keyboard, Vec::new()).unwrap();
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        (keyboard, open(name, flags, Mode::empty()).unwrap())
    }

    fn set(console: &OwnedFd, input: InputModes, local: LocalModes) {
        let mut modes = tcgetattr(console).unwrap();
        modes.input_modes = input;
        modes.local_modes = local;
        tcsetattr(console, OptionalActions::Now, &modes).unwrap();
    }

    fn modes(console: &OwnedFd) -> (InputModes, LocalModes) {
        let modes = tcgetattr(console).unwrap();
        (modes.input_modes, modes.local_modes)
    }

    fn waits(console: &OwnedFd, wanted: u64) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if ioctl_fionread(console).unwrap() == wanted {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    fn shown(keyboard: &OwnedFd) -> usize {
        rustix::io::ioctl_fionbio(keyboard, true).unwrap();
        read(keyboard, &mut [0; 64][..]).unwrap_or(0)
    }

    #[test]
    fn what_is_typed_on_the_console_beneath_is_not_shown_there_and_is_thrown_away() {
        let (keyboard, console) = keyboard_and_console();
        let watcher = console.try_clone().unwrap();
        write(&keyboard, b"early\n").unwrap();
        assert!(waits(&watcher, 6));
        assert!(shown(&keyboard) > 0);
        let mut beneath = Beneath::quieted(console).unwrap();
        assert_eq!(ioctl_fionread(&watcher).unwrap(), 0);
        write(&keyboard, b"secret\n").unwrap();
        assert!(waits(&watcher, 7));
        assert_eq!(shown(&keyboard), 0);
        beneath.forgets().unwrap();
        assert_eq!(ioctl_fionread(&watcher).unwrap(), 0);
        write(&keyboard, b"late\n").unwrap();
        assert!(waits(&watcher, 5));
        drop(beneath);
        assert_eq!(ioctl_fionread(&watcher).unwrap(), 0);
        assert_eq!(shown(&keyboard), 0);
    }

    #[test]
    fn no_key_there_sends_a_signal_until_the_settings_come_back_at_the_end() {
        let (_keyboard, console) = keyboard_and_console();
        let watcher = console.try_clone().unwrap();
        let input = InputModes::BRKINT | InputModes::ICRNL | InputModes::IXON;
        let kept = LocalModes::ICANON | LocalModes::IEXTEN;
        let local = kept | LocalModes::ECHO | LocalModes::ECHONL | LocalModes::ISIG;
        set(&watcher, input, local);
        let mut beneath = Beneath::quieted(console).unwrap();
        let quiet = (InputModes::ICRNL | InputModes::IXON, kept);
        assert_eq!(modes(&watcher), quiet);
        set(&watcher, input, kept | LocalModes::ISIG);
        beneath.forgets().unwrap();
        assert_eq!(modes(&watcher), quiet);
        drop(beneath);
        assert_eq!(modes(&watcher), (input, local));
    }

    #[test]
    fn what_was_off_before_stays_off() {
        let (_keyboard, console) = keyboard_and_console();
        let watcher = console.try_clone().unwrap();
        let (input, local) = (InputModes::ICRNL, LocalModes::ICANON | LocalModes::ISIG);
        set(&watcher, input, local);
        drop(Beneath::quieted(console).unwrap());
        assert_eq!(modes(&watcher), (input, local));
    }

    #[test]
    fn the_console_beneath_is_bachs_own_terminal_or_the_one_its_session_names() {
        let on = |device: &str| format!("7 (bach (core)) S 1 7 7 {device} 7 0");
        let found =
            |device: &str, named: Option<&str>| path(on(device).as_bytes(), named.map(OsStr::new));
        for own in ["1025", "1026", "1087"] {
            assert_eq!(found(own, None).as_deref(), Some("/dev/tty"));
            assert_eq!(found(own, Some("5")).as_deref(), Some("/dev/tty"));
        }
        for other in ["0", "1024", "1088", "34816", "-1", "x"] {
            assert_eq!(found(other, None), None);
            assert_eq!(found(other, Some("2")).as_deref(), Some("/dev/tty2"));
            for wrong in ["0", "64", "-1", "+", "", "1/../sda"] {
                assert_eq!(found(other, Some(wrong)), None);
            }
        }
        assert_eq!(path(b"", None), None);
        assert_eq!(
            path(b"7 (x", Some(OsStr::new("3"))).as_deref(),
            Some("/dev/tty3")
        );
    }
}

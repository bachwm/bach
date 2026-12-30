use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use super::POLL;

pub const RUNS_IN: &str = "python3";
const READS: &str = "import fcntl, os, struct, sys, time\nfor module in list(sys.modules.values()):\n    if getattr(module, '__file__', None):\n        print(module.__file__)";
const PLUGGED: &str = r#"
import fcntl, os, struct, sys, time
def plugged(name):
    keyboard = os.open("/dev/uinput", os.O_WRONLY)
    fcntl.ioctl(keyboard, 0x40045564, 1)
    for key in range(1, 195):
        fcntl.ioctl(keyboard, 0x40045565, key)
    os.write(keyboard, struct.pack("80sHHHHI256i", os.fsencode(name), 3, 1, 1, 1, 0, *[0] * 256))
    fcntl.ioctl(keyboard, 0x5501)
    return keyboard
keyboards = [plugged(name) for name in sys.argv[1:]]
for line in sys.stdin:
    how, at, *keys = line.split()
    if how == "done":
        print(how, flush=True)
        continue
    keyboard = keyboards[int(at)]
    keys = [int(key) for key in keys]
    downs = [(key, 1) for key in keys if how != "up"]
    ups = [(key, 0) for key in reversed(keys) if how != "down"]
    for key, down in downs + ups:
        os.write(keyboard, struct.pack("llHHi", 0, 0, 1, key, down) + struct.pack("llHHi", 0, 0, 0, 0, 0))
        time.sleep(0.05)
"#;
pub const NAMED: &str = "Bach test keyboard";
pub const TRIED: &str = "194";
const HEARD_WITHIN: Duration = Duration::from_secs(8);
const DONE_WITHIN: Timespec = Timespec {
    tv_sec: 30,
    tv_nsec: 0,
};

pub fn what_it_reads() -> Result<Vec<PathBuf>, String> {
    let told = Command::new(RUNS_IN)
        .args(["-c", READS])
        .output()
        .map_err(|e| format!("cannot start {RUNS_IN}: {e}"))?;
    let files = String::from_utf8_lossy(&told.stdout);
    let files: Vec<PathBuf> = files.lines().map(PathBuf::from).collect();
    match files.as_slice() {
        [] => Err(format!("{RUNS_IN} does not say which files it reads")),
        _ => Ok(files),
    }
}

pub struct Keyboard {
    child: Child,
    asks: ChildStdin,
    says: ChildStdout,
}

impl Keyboard {
    pub fn heard_by(heard: impl Fn() -> bool) -> Result<Keyboard, String> {
        Keyboard::heard_by_pressing(&[TRIED], POLL.saturating_mul(2), heard)
    }

    pub fn heard_by_pressing(
        keys: &[&str],
        again_after: Duration,
        heard: impl Fn() -> bool,
    ) -> Result<Keyboard, String> {
        let mut keyboard = Keyboard::plugged()?;
        keyboard.press_until(keys, again_after, || Ok(heard()))?;
        Ok(keyboard)
    }

    pub fn plugged() -> Result<Keyboard, String> {
        Keyboard::plugged_as(&[OsStr::new(NAMED)])
    }

    pub fn plugged_as(names: &[&OsStr]) -> Result<Keyboard, String> {
        let mut child = Command::new(RUNS_IN)
            .args(["-c", PLUGGED])
            .args(names)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the test's keyboard: {e}"))?;
        let asks = child
            .stdin
            .take()
            .ok_or("the test's keyboard cannot be asked anything")?;
        let says = child
            .stdout
            .take()
            .ok_or("the test's keyboard cannot say anything")?;
        Ok(Keyboard { child, asks, says })
    }

    pub fn press_until(
        &mut self,
        keys: &[&str],
        again_after: Duration,
        mut heard: impl FnMut() -> Result<bool, String>,
    ) -> Result<(), String> {
        let started = Instant::now();
        let mut next = started;
        while !heard()? {
            if started.elapsed() >= HEARD_WITHIN {
                return Err(format!(
                    "nobody heard the keys {keys:?} of the test's keyboard within {} seconds",
                    HEARD_WITHIN.as_secs()
                ));
            }
            if Instant::now() >= next {
                self.press(keys)?;
                next = Instant::now() + again_after;
            }
            sleep(POLL);
        }
        Ok(())
    }

    pub fn press(&mut self, keys: &[&str]) -> Result<(), String> {
        self.press_on(0, keys)
    }

    pub fn press_on(&mut self, keyboard: usize, keys: &[&str]) -> Result<(), String> {
        self.moves("press", keyboard, keys)
    }

    pub fn holds(&mut self, keys: &[&str]) -> Result<(), String> {
        self.moves("down", 0, keys)
    }

    pub fn lets_go(&mut self, keys: &[&str]) -> Result<(), String> {
        self.moves("up", 0, keys)
    }

    pub fn has_pressed(&mut self) -> Result<(), String> {
        self.moves("done", 0, &[])?;
        let mut waits = [PollFd::new(&self.says, PollFlags::IN)];
        let ready = poll(&mut waits, Some(&DONE_WITHIN))
            .map_err(|e| format!("cannot wait for the test's keyboard: {e}"))?;
        if ready == 0 {
            return Err(format!(
                "the test's keyboard did not press all its keys within {} s",
                DONE_WITHIN.tv_sec
            ));
        }
        let mut done = [0; 5];
        self.says
            .read_exact(&mut done)
            .map_err(|e| format!("the test's keyboard is gone: {e}"))
    }

    fn moves(&mut self, how: &str, keyboard: usize, keys: &[&str]) -> Result<(), String> {
        writeln!(self.asks, "{how} {keyboard} {}", keys.join(" "))
            .and_then(|()| self.asks.flush())
            .map_err(|e| format!("cannot move {keys:?} on the test's keyboard: {e}"))
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

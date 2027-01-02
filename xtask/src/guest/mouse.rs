use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::POLL;

const MOUSE: &str = r#"
import fcntl, os, struct, sys, time
mouse = os.open("/dev/uinput", os.O_WRONLY)
for kind in (1, 2):
    fcntl.ioctl(mouse, 0x40045564, kind)
for button in (272, 273, 274):
    fcntl.ioctl(mouse, 0x40045565, button)
for axis in (0, 1, 8):
    fcntl.ioctl(mouse, 0x40045566, axis)
os.write(mouse, struct.pack("80sHHHHI256i", b"Bach test mouse", 3, 1, 2, 1, 0, *[0] * 256))
fcntl.ioctl(mouse, 0x5501)
for line in sys.stdin:
    for kind, code, value in ((2, 0, 1), (1, 272, 1), (1, 272, 0)):
        os.write(mouse, struct.pack("llHHi", 0, 0, kind, code, value) + struct.pack("llHHi", 0, 0, 0, 0, 0))
        time.sleep(0.05)
"#;
const PEN: &str = r#"
import fcntl, os, struct, sys, time
pen = os.open("/dev/uinput", os.O_WRONLY)
for kind in (1, 3):
    fcntl.ioctl(pen, 0x40045564, kind)
for button in (320, 330, 331):
    fcntl.ioctl(pen, 0x40045565, button)
for axis, most, in_a_millimetre in ((0, 16000, 100), (1, 10000, 100), (24, 8191, 0)):
    fcntl.ioctl(pen, 0x401c5504, struct.pack("HHiiiiii", axis, 0, 0, 0, most, 0, 0, in_a_millimetre))
fcntl.ioctl(pen, 0x405c5503, struct.pack("HHHH80sI", 3, 1, 2, 1, b"Bach test tablet", 0))
fcntl.ioctl(pen, 0x5501)
comes = ((1, 320, 1), (3, 0, 8000), (3, 1, 5000))
taps = (((3, 24, 4000), (1, 330, 1)), ((3, 24, 0), (1, 330, 0)))
presses = (((1, 331, 1),), ((1, 331, 0),))
goes = ((1, 320, 0),)
for line in sys.stdin:
    for told in (comes, *taps, *presses, goes):
        for kind, code, value in (*told, (0, 0, 0)):
            os.write(pen, struct.pack("llHHi", 0, 0, kind, code, value))
        time.sleep(0.05)
"#;
const TABLET_BUTTONS: &str = r#"
import fcntl, os, struct, sys, time
buttons = os.open("/dev/uinput", os.O_WRONLY)
for kind in (1, 3):
    fcntl.ioctl(buttons, 0x40045564, kind)
for button in (256, 257, 331):
    fcntl.ioctl(buttons, 0x40045565, button)
for axis in (0, 1):
    fcntl.ioctl(buttons, 0x401c5504, struct.pack("HHiiiiii", axis, 0, 0, 0, 1, 0, 0, 0))
fcntl.ioctl(buttons, 0x405c5503, struct.pack("HHHH80sI", 3, 1, 2, 1, b"Bach test tablet buttons", 0))
fcntl.ioctl(buttons, 0x5501)
for line in sys.stdin:
    for down in (1, 0):
        os.write(buttons, struct.pack("llHHi", 0, 0, 1, 256, down) + struct.pack("llHHi", 0, 0, 0, 0, 0))
        time.sleep(0.05)
"#;
const WANDERS: &str = r#"
import fcntl, os, struct, time
mouse = os.open("/dev/uinput", os.O_WRONLY)
for kind in (1, 2):
    fcntl.ioctl(mouse, 0x40045564, kind)
fcntl.ioctl(mouse, 0x40045565, 272)
for axis in (0, 1):
    fcntl.ioctl(mouse, 0x40045566, axis)
os.write(mouse, struct.pack("80sHHHHI256i", b"Bach test mouse", 3, 1, 2, 1, 0, *[0] * 256))
fcntl.ioctl(mouse, 0x5501)
time.sleep(2)
for right, down in ((4000, 0), (0, -4000), *[(-13, 9)] * 40):
    os.write(mouse, struct.pack("llHHi", 0, 0, 2, 0, right) + struct.pack("llHHi", 0, 0, 2, 1, down) + struct.pack("llHHi", 0, 0, 0, 0, 0))
    time.sleep(0.03)
time.sleep(1)
"#;
const HEARD_WITHIN: Duration = Duration::from_secs(8);
const AGAIN_AFTER: Duration = Duration::from_millis(500);

pub struct Mouse {
    name: &'static str,
    child: Child,
    asks: ChildStdin,
}

impl Mouse {
    pub fn plugged() -> Result<Mouse, String> {
        Mouse::made_by("mouse", MOUSE)
    }

    pub fn as_a_pen() -> Result<Mouse, String> {
        Mouse::made_by("pen", PEN)
    }

    pub fn as_the_buttons_of_a_tablet() -> Result<Mouse, String> {
        Mouse::made_by("tablet buttons", TABLET_BUTTONS)
    }

    fn made_by(name: &'static str, script: &str) -> Result<Mouse, String> {
        let mut child = Command::new("python3")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the test's {name}: {e}"))?;
        let asks = child
            .stdin
            .take()
            .ok_or_else(|| format!("the test's {name} cannot be asked anything"))?;
        Ok(Mouse { name, child, asks })
    }

    pub fn wanders() -> Result<(), String> {
        let told = Command::new("python3")
            .args(["-c", WANDERS])
            .status()
            .map_err(|e| format!("cannot move the test's mouse: {e}"))?;
        told.success()
            .then_some(())
            .ok_or_else(|| format!("the test's mouse did not move: {told}"))
    }

    pub fn clicks_until(&mut self, heard: impl Fn() -> bool, or: &str) -> Result<(), String> {
        let started = Instant::now();
        let mut next = started;
        while !heard() {
            if started.elapsed() >= HEARD_WITHIN {
                return Err(format!(
                    "{or} within {} seconds of clicks with the test's {}",
                    HEARD_WITHIN.as_secs(),
                    self.name
                ));
            }
            if Instant::now() >= next {
                writeln!(self.asks, "click")
                    .and_then(|()| self.asks.flush())
                    .map_err(|e| format!("cannot click with the test's {}: {e}", self.name))?;
                next = Instant::now() + AGAIN_AFTER;
            }
            sleep(POLL);
        }
        Ok(())
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

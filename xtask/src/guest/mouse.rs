use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::POLL;

const PLUGGED: &str = r#"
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
const HEARD_WITHIN: Duration = Duration::from_secs(8);
const AGAIN_AFTER: Duration = Duration::from_millis(500);

pub struct Mouse {
    child: Child,
    asks: ChildStdin,
}

impl Mouse {
    pub fn plugged() -> Result<Mouse, String> {
        let mut child = Command::new("python3")
            .args(["-c", PLUGGED])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the test's mouse: {e}"))?;
        let asks = child
            .stdin
            .take()
            .ok_or("the test's mouse cannot be asked anything")?;
        Ok(Mouse { child, asks })
    }

    pub fn clicks_left_until(&mut self, heard: impl Fn() -> bool, or: &str) -> Result<(), String> {
        let started = Instant::now();
        let mut next = started;
        while !heard() {
            if started.elapsed() >= HEARD_WITHIN {
                return Err(format!(
                    "{or} within {} seconds of clicks with the left button of the test's mouse",
                    HEARD_WITHIN.as_secs()
                ));
            }
            if Instant::now() >= next {
                writeln!(self.asks, "click")
                    .and_then(|()| self.asks.flush())
                    .map_err(|e| format!("cannot click with the test's mouse: {e}"))?;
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

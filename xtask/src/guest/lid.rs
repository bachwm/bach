use std::io::Write;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::keyboard::Keyboard;
use super::{
    OFF_IN_STATUS, POLL, SETTLE, STEADY, SWITCHED_OFF, answered_with, bachctl, plug, save_settings,
    say, status, unsaid, window_drawn,
};
use crate::logind::{Asked, Lock, StandIn, THE_BUTTON, THE_LID, Told, leaves, no_more};

pub const CLOSED: &str = "the lid is closed";
const IN_STATUS: &str = "lid: closed; it keeps no screen dark";
const PULLED_OUT_AND_GIVEN_UP: Duration = Duration::from_secs(12);
const STILL_HELD_FOR: Duration = Duration::from_secs(3);
const THE_LID_SLEEPS: &str =
    "lid-closed-on-battery sleep\nlid-closed-on-charger sleep\nlid-closed-with-monitors sleep\n";
const THE_BUTTON_SLEEPS: &str = "power-button sleep\n";
const JUST_PULLED_OUT: &str = "the only monitor was pulled out a moment ago";
const ALONE: &str = "the lid is closed and no monitor is left beside it";
const CLOSES_BESIDE_ONE: &str = "the lid closed beside a monitor";
const RESTS: Duration = Duration::from_secs(32);
const POWER_BUTTON: &str = "116";
const PRESSED_AGAIN_AFTER: Duration = Duration::from_secs(1);
const PLUGGED: &str = r#"
import fcntl, os, struct, sys
lid = os.open("/dev/uinput", os.O_WRONLY)
fcntl.ioctl(lid, 0x40045564, 5)
fcntl.ioctl(lid, 0x4004556d, 0)
os.write(lid, struct.pack("80sHHHHI256i", b"Bach test lid", 0x19, 0, 5, 0, 0, *[0] * 256))
fcntl.ioctl(lid, 0x5501)
for line in sys.stdin:
    closed = int(line.strip() == "closed")
    os.write(lid, struct.pack("llHHi", 0, 0, 5, 0, closed) + struct.pack("llHHi", 0, 0, 0, 0, 0))
"#;

struct Lid {
    child: Child,
    asks: ChildStdin,
}

impl Lid {
    fn plugged() -> Result<Lid, String> {
        let mut child = Command::new("python3")
            .args(["-c", PLUGGED])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start the test's lid: {e}"))?;
        let asks = child
            .stdin
            .take()
            .ok_or("the test's lid cannot be asked anything")?;
        Ok(Lid { child, asks })
    }

    fn is(&mut self, closed: bool) -> Result<(), String> {
        writeln!(self.asks, "{}", if closed { "closed" } else { "open" })
            .and_then(|()| self.asks.flush())
            .map_err(|e| format!("cannot move the test's lid: {e}"))
    }
}

impl Drop for Lid {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn becomes(bach: &Path, when: &str, seen: impl Fn(&str) -> bool) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        if seen(&told) {
            return Ok(());
        }
        if started.elapsed() > SETTLE {
            return Err(format!("{when}:\n{told}"));
        }
        sleep(POLL);
    }
}

fn still_left_to_bach(lid: &Asked, when: &str) -> Result<(), String> {
    match lid.lock(STEADY) {
        Lock::Held => Ok(()),
        end => Err(format!("{when}: bach gave the lid back to logind: {end:?}")),
    }
}

fn opens(bach: &Path, lid: &mut Lid) -> Result<(), String> {
    lid.is(false)?;
    becomes(
        bach,
        "the status does not say that the lid is open",
        |told| !told.contains("lid: closed"),
    )
}

fn opening_lights_the_screens(bach: &Path, lid: &mut Lid, left: &Asked) -> Result<(), String> {
    lid.is(true)?;
    becomes(
        bach,
        "the status does not say that the lid is closed",
        |told| told.lines().any(|line| line == IN_STATUS),
    )?;
    let told = bachctl(bach, &["screens", "off"])?;
    answered_with("screens off", &told, SWITCHED_OFF)?;
    becomes(
        bach,
        "the screens are not dark under the closed lid",
        |told| unsaid(told, &OFF_IN_STATUS).is_empty(),
    )?;
    still_left_to_bach(left, "the screens went dark under the closed lid")?;
    lid.is(false)?;
    becomes(
        bach,
        "opening the lid did not light the screens again",
        |told| !told.contains("screens lit: 0\n") && !told.contains("lid: closed"),
    )
}

fn a_pulled_out_monitor_gives_the_lid_back(logind: &StandIn, left: &Asked) -> Result<(), String> {
    plug(&[(0, false)])?;
    match left.lock(STILL_HELD_FOR) {
        Lock::Held => {}
        end => {
            return Err(format!(
                "{JUST_PULLED_OUT}: bach gave the lid back to logind at once: {end:?}"
            ));
        }
    }
    match left.lock(PULLED_OUT_AND_GIVEN_UP) {
        Lock::LetGo(_) => {}
        end => {
            return Err(format!(
                "the only monitor is gone for good and bach did not give the lid back to logind: {end:?}"
            ));
        }
    }
    no_more(logind, "while no monitor is plugged in")?;
    plug(&[(0, true)])
}

pub fn closed_beside_a_monitor(
    bach: &Path,
    logind: &StandIn,
    settings: &str,
    woke: Instant,
) -> Result<(), String> {
    no_more(logind, "on a machine without a lid")?;
    let mut lid = Lid::plugged()?;
    let left = leaves(
        logind,
        THE_LID,
        SETTLE,
        STEADY,
        "a lid came beside a monitor",
    )?;
    opening_lights_the_screens(bach, &mut lid, &left)?;
    lid.is(true)?;
    a_pulled_out_monitor_gives_the_lid_back(logind, &left)?;
    let left = leaves(
        logind,
        THE_LID,
        SETTLE,
        STEADY,
        "the monitor was plugged in again",
    )?;
    window_drawn(bach)?;
    still_left_to_bach(&left, "the monitor was plugged in again")?;
    say(
        "vm-guest: Bach kept logind from the closed lid while a monitor was plugged in, and opening the lid lit the dark screens",
    );
    sleeps_by_the_settings(bach, logind, &mut lid, &left, settings, woke)
}

fn sleeps_by_the_settings(
    bach: &Path,
    logind: &StandIn,
    lid: &mut Lid,
    beside_a_monitor: &Asked,
    settings: &str,
    woke: Instant,
) -> Result<(), String> {
    let when = "the settings say what a closed lid does";
    let mut settings = format!("{settings}{THE_LID_SLEEPS}");
    save_settings(&settings)?;
    let _ours = leaves(logind, THE_LID, SETTLE, STEADY, when)?;
    if beside_a_monitor.lock(SETTLE) == Lock::Held {
        return Err(format!("{when}: bach holds two locks for the lid"));
    }
    sleep(RESTS.saturating_sub(woke.elapsed()));
    logind.told(&[], POLL, "the lid is closed beside a monitor")?;
    plug(&[(0, false)])?;
    sleep(STILL_HELD_FOR);
    logind.told(&[], POLL, JUST_PULLED_OUT)?;
    logind.told(&[Told::Suspend], PULLED_OUT_AND_GIVEN_UP, ALONE)?;
    plug(&[(0, true)])?;
    window_drawn(bach)?;
    let when = "the settings say what the power button does";
    settings.push_str(THE_BUTTON_SLEEPS);
    save_settings(&settings)?;
    let _button = leaves(logind, THE_BUTTON, SETTLE, STEADY, when)?;
    let mut keyboard = Keyboard::plugged()?;
    keyboard.press_until(&[POWER_BUTTON], PRESSED_AGAIN_AFTER, || {
        Ok(!logind.heard(1, POLL).is_empty())
    })?;
    logind.heard(usize::MAX, PRESSED_AGAIN_AFTER);
    keyboard.press(&[POWER_BUTTON])?;
    let told = logind.heard(usize::MAX, PRESSED_AGAIN_AFTER);
    if told != [Told::Suspend] {
        return Err(format!("{when}: bach told logind {told:?} after one press"));
    }
    opens(bach, lid)?;
    lid.is(true)?;
    logind.told(&[Told::Suspend], RESTS, CLOSES_BESIDE_ONE)?;
    opens(bach, lid)?;
    say(
        "vm-guest: Bach asked logind for a sleep when no monitor was left beside the closed lid, when the power button was pressed and when the lid closed beside a monitor",
    );
    Ok(())
}

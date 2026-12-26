use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use super::{PICTURE_MAKER, POLL, RUNTIME, SETTLE, SOCKET, say, status};
use crate::recorder::{self, Seen};

const CAPTURED: &str = "screens an app captures: ";
const WINDOW_CAPTURED: &str = "windows an app captures: 1";
const LIT_BY_THE_CARD: &str = "card-picture: lit pixels ";
const FEW: &str = "5";
const MORE: u64 = 5;
const RESTS_FOR: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Default)]
struct Told {
    last: Option<Seen>,
    stopped: bool,
}

pub(super) struct Black(u64);

pub(super) struct Recording {
    child: Child,
    line: &'static str,
    told: Arc<Mutex<Told>>,
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn recorder(words: &[&str]) -> Result<Command, String> {
    let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let mut command = Command::new(this);
    command.arg("wayland-capture").args(words);
    Ok(for_bach(command))
}

fn for_bach(mut command: Command) -> Command {
    command
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET);
    command
}

impl Recording {
    pub(super) fn start() -> Result<Recording, String> {
        Recording::of(&[], CAPTURED)
    }

    pub(super) fn of_a_window() -> Result<Recording, String> {
        Recording::of(&["--window"], WINDOW_CAPTURED)
    }

    fn of(words: &[&str], line: &'static str) -> Result<Recording, String> {
        let mut child = recorder(words)?
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the recorder: {e}"))?;
        let told = Arc::new(Mutex::new(Told::default()));
        let heard = Arc::clone(&told);
        if let Some(out) = child.stdout.take() {
            spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    let Ok(mut told) = heard.lock() else { break };
                    match recorder::pictures(&line) {
                        Some(seen) => told.last = Some(seen),
                        None => say(&format!("wayland-capture| {line}")),
                    }
                    told.stopped |= line == recorder::STOPPED;
                }
            });
        }
        Ok(Recording { child, line, told })
    }

    fn told(&self) -> Told {
        self.told.lock().map(|told| *told).unwrap_or_default()
    }

    fn until(&self, wanted: &str, enough: impl Fn(&Told) -> bool) -> Result<Told, String> {
        let until = Instant::now() + SETTLE;
        loop {
            let told = self.told();
            if enough(&told) {
                say(&format!("vm-guest: {wanted}"));
                return Ok(told);
            }
            if Instant::now() >= until {
                return Err(format!(
                    "not within {} seconds: {wanted}; the recorder last said {:?}",
                    SETTLE.as_secs(),
                    told.last
                ));
            }
            sleep(POLL);
        }
    }

    pub(super) fn shows_the_screen(&self) -> Result<(), String> {
        self.until("a recorder gets pictures of the screen", |told| {
            told.last
                .is_some_and(|seen| seen.pictures > 1 && seen.lit.is_some_and(|lit| lit > 0))
        })
        .map(drop)
    }

    pub(super) fn shows_the_window(&self) -> Result<(), String> {
        let before = self.told().last.map_or(0, |seen| seen.pictures);
        self.until("a recorder gets pictures of a window", |told| {
            told.last.is_some_and(|seen| {
                seen.pictures > before + 1 && seen.lit.is_some_and(|lit| lit > 0)
            })
        })
        .map(drop)
    }

    pub(super) fn rests(&self) -> Result<(), String> {
        sleep(RESTS_FOR);
        let pictures = |told: Told| told.last.map_or(0, |seen| seen.pictures);
        let before = pictures(self.told());
        sleep(RESTS_FOR);
        let after = pictures(self.told());
        if before == after {
            say("vm-guest: a recorder gets no picture of a window while the screens are off");
            return Ok(());
        }
        Err(format!(
            "a recorder got {} pictures of a window while the screens were off",
            after.saturating_sub(before)
        ))
    }

    pub(super) fn window_is_black(&self) -> Result<Black, String> {
        let first = self.until(
            "a recorder of a window gets a black picture once locked",
            |told| told.last.is_some_and(|seen| seen.lit == Some(0)),
        )?;
        Ok(Black(first.last.map_or(0, |seen| seen.ever_lit)))
    }

    pub(super) fn is_black(&self) -> Result<Black, String> {
        let pictures = |told: &Told| told.last.map_or(0, |seen| seen.pictures);
        let before = pictures(&self.told());
        let first = self.until("a recorder gets a black picture once locked", |told| {
            told.last
                .is_some_and(|seen| seen.pictures > before + 1 && seen.lit == Some(0))
        })?;
        let ever_lit = first.last.map_or(0, |seen| seen.ever_lit);
        self.until(
            "a recorder gets more pictures of a locked session",
            |told| pictures(told) >= pictures(&first) + MORE,
        )?;
        let black = Black(ever_lit);
        self.stayed_black(&black)?;
        Ok(black)
    }

    pub(super) fn stayed_black(&self, Black(before): &Black) -> Result<(), String> {
        let told = self.told().last.ok_or("the recorder said nothing")?;
        if told.ever_lit == *before {
            say("vm-guest: every picture a recorder got of the locked session was black");
            return Ok(());
        }
        Err(format!(
            "a recorder got {} pictures of a locked session that were not black",
            told.ever_lit.saturating_sub(*before)
        ))
    }

    pub(super) fn is_over(&self) -> Result<(), String> {
        self.until(
            "a recorder is told that the screen it recorded went away",
            |told| told.stopped,
        )
        .map(drop)
    }

    pub(super) fn ends_with_its_line_in_the_status(self, bach: &Path) -> Result<(), String> {
        let line = self.line;
        let said = |wanted: bool| {
            let until = Instant::now() + SETTLE;
            loop {
                let told = status(bach)?;
                if told.contains(line) == wanted {
                    return Ok(());
                }
                if Instant::now() >= until {
                    return Err(format!(
                        "bachctl status {} {line:?}: {told:?}",
                        if wanted { "does not say" } else { "still says" }
                    ));
                }
                sleep(POLL);
            }
        };
        said(true)?;
        drop(self);
        said(false)
    }
}

pub fn lit_by_the_card(printed: &str) -> Option<usize> {
    let told = printed
        .lines()
        .find_map(|line| line.strip_prefix(LIT_BY_THE_CARD))?;
    told.trim().parse().ok()
}

pub(super) fn with_a_picture_of_the_card(bach: &Path) -> Result<(), String> {
    let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let maker = bach.with_file_name("examples").join(PICTURE_MAKER);
    let mut command = Command::new(&maker);
    command
        .arg("--recorded")
        .arg(this)
        .args(["wayland-capture", "--pictures", FEW, "--card"]);
    let told = for_bach(command)
        .output()
        .map_err(|e| format!("cannot start {}: {e}", maker.display()))?;
    let printed = String::from_utf8_lossy(&told.stdout);
    match lit_by_the_card(&printed) {
        Some(lit) if lit > 0 && told.status.success() => {
            say("vm-guest: a recorder got the screen in a picture of the graphics card");
            Ok(())
        }
        _ => Err(format!(
            "no recorder got the screen in a picture of the graphics card: {printed} {}",
            String::from_utf8_lossy(&told.stderr)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_a_recorder_got_on_the_card_are_read() {
        let told = format!(
            "wayland-capture: pictures 5, lit pixels unread, not black so far 0\n{LIT_BY_THE_CARD}9\n"
        );
        assert_eq!(lit_by_the_card(&told), Some(9));
        assert_eq!(lit_by_the_card("wayland-capture: stopped\n"), None);
    }
}

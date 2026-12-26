use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::thread::spawn;
use std::time::{Duration, Instant};

use super::keyboard::Keyboard;
use super::{RUNTIME, SOCKET, say};
use crate::delay::READY;

const LASTS: Duration = Duration::from_secs(4);
const ANSWERS_WITHIN: Duration = Duration::from_secs(15);
const A_LETTER: [&str; 1] = ["30"];
const PRESSED: usize = 5;
const LINES: usize = 32;

struct Delay {
    child: Child,
    lines: Receiver<String>,
}

impl Delay {
    fn start() -> Result<Delay, String> {
        let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
        let mut child = Command::new(this)
            .args(["wayland-delay", "--seconds", &LASTS.as_secs().to_string()])
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the app that measures the delay: {e}"))?;
        let out = child.stdout.take();
        let (said, lines) = sync_channel(LINES);
        let delay = Delay { child, lines };
        let out = out.ok_or("the lines of the app that measures the delay cannot be read")?;
        spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                say(&format!("wayland-delay| {line}"));
                if said.try_send(line).is_err() {
                    return;
                }
            }
        });
        Ok(delay)
    }

    fn ready(&self) -> Result<(), String> {
        match self.lines.recv_timeout(ANSWERS_WITHIN) {
            Ok(line) if line.starts_with(READY) => Ok(()),
            Ok(line) => Err(format!(
                "the app that measures the delay said {line:?}, not {READY:?}"
            )),
            Err(_) => Err(
                "the app that measures the delay never heard that its first picture was on the screen"
                    .to_string(),
            ),
        }
    }

    fn answer(&self) -> Result<Vec<String>, String> {
        let until = Instant::now() + LASTS + ANSWERS_WITHIN;
        let mut lines = Vec::new();
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => lines.push(line),
                Err(RecvTimeoutError::Disconnected) => return Ok(lines),
                Err(RecvTimeoutError::Timeout) => {
                    return Err("the app that measures the delay did not end".to_string());
                }
            }
        }
    }
}

impl Drop for Delay {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn keys_are_told_on_the_screen(keyboard: &mut Keyboard) -> Result<(), String> {
    let delay = Delay::start()?;
    delay.ready()?;
    for _ in 0..PRESSED {
        keyboard.press(&A_LETTER)?;
    }
    all_seen(&delay.answer()?, PRESSED)?;
    say("vm-guest: an app was told when the picture it drew for a key was on the screen");
    Ok(())
}

fn all_seen(answer: &[String], pressed: usize) -> Result<(), String> {
    let wanted = format!("{pressed} keys");
    let at = answer.iter().position(|line| *line == wanted);
    let rows = at.and_then(|at| answer.get(at.saturating_add(1)..at.saturating_add(3)));
    let slowest = |row: &String| {
        let mut words = row.split_whitespace().rev();
        let number = (words.next() == Some("ms")).then(|| words.next());
        number
            .flatten()
            .and_then(|number| number.parse::<f64>().ok())
    };
    match rows.map(|rows| rows.iter().filter_map(slowest).collect::<Vec<f64>>()) {
        Some(times) if times.len() == 2 => Ok(()),
        _ => Err(format!(
            "an app was not told when what it drew for each of {pressed} keys was on the screen: {answer:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_that_was_pressed_must_have_been_on_the_screen() {
        let answer = |keys: &str, heard: &str, shown: &str| -> Vec<String> {
            [
                "The screen shows a new picture every 16.7 ms.",
                "",
                "                usual    95 of 100 within   slowest",
                keys,
                &format!("  the app heard after     0.4 ms    0.9 ms   {heard}"),
                &format!("  on the screen after    17.0 ms   20.0 ms   {shown}"),
                "0 clicks",
            ]
            .map(String::from)
            .to_vec()
        };
        assert_eq!(all_seen(&answer("5 keys", "1.1 ms", "21.0 ms"), 5), Ok(()));
        for wrong in [
            answer("4 keys", "1.1 ms", "21.0 ms"),
            answer("5 keys", "1.1 ms", "never"),
            vec!["5 keys".to_string()],
            Vec::new(),
        ] {
            assert!(all_seen(&wrong, 5).is_err(), "{wrong:?}");
        }
    }
}

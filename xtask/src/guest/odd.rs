use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::POLL;
use super::guarded::ENTER;
use super::keyboard::Keyboard;
use crate::guarded;

const LONGEST: [u8; 79] = [b'x'; 79];
const NAMES: [&[u8]; 6] = [
    b"%n%s%x%n%s%n",
    b"\x1b[2J\x1b]0;open\x07\r\n\"",
    b" ",
    &LONGEST,
    b"\xff\xfe\xc3",
    b"../../../../etc/shadow",
];
const TYPED_WITHIN: Duration = Duration::from_secs(3);
const TAKEN_WITHIN: Duration = Duration::from_secs(10);

pub struct Odd(Keyboard);

impl Odd {
    pub fn plugged(bach: u32) -> Result<Odd, String> {
        let before = devices_of(bach)?;
        let keyboards = Keyboard::plugged_as(&NAMES.map(OsStr::from_bytes))?;
        let started = Instant::now();
        loop {
            let taken = devices_of(bach)?.saturating_sub(before);
            if taken == NAMES.len() {
                return Ok(Odd(keyboards));
            }
            if started.elapsed() > TAKEN_WITHIN {
                return Err(format!(
                    "Bach took {taken} of the {} keyboards with odd names within {} s",
                    NAMES.len(),
                    TAKEN_WITHIN.as_secs()
                ));
            }
            sleep(POLL);
        }
    }

    pub fn type_together(&mut self, word: &str) -> Result<(), String> {
        let keys = guarded::keys_of(word).ok_or("the test cannot type its own password")?;
        if keys.len() < NAMES.len() {
            return Err(format!(
                "{} letters are too few for {} keyboards",
                keys.len(),
                NAMES.len()
            ));
        }
        for (key, keyboard) in keys.iter().zip((0..NAMES.len()).cycle()) {
            self.0.press_on(keyboard, &[&key.to_string()])?;
        }
        sleep(TYPED_WITHIN);
        Ok(())
    }

    pub fn enter(&mut self) -> Result<(), String> {
        self.0.press(&[ENTER])
    }
}

fn devices_of(pid: u32) -> Result<usize, String> {
    let folder = format!("/proc/{pid}/fd");
    let handles = fs::read_dir(&folder).map_err(|e| format!("cannot read {folder}: {e}"))?;
    Ok(handles
        .filter_map(|handle| fs::read_link(handle.ok()?.path()).ok())
        .filter(|to| to.starts_with("/dev/input"))
        .count())
}

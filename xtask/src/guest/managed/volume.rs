use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Instant;

use super::super::keyboard::{Keyboard, TRIED};
use super::super::unused::goes_dark;
use super::super::{Lock, OFF_IN_STATUS, POLL, SETTLE, chord, say, status, unsaid};
use crate::locker;

const MUTE: &str = "113";
const NEXT_SONG: &str = "163";
const LETTER: &str = "30";
const RAN: &str = "/run/bach-vm-volume";
const AT_THE_LOCK: &str = "the volume key was pressed at the lock";
const IN_THE_DARK: &str = "the volume key was pressed on dark, locked screens";

pub fn settings() -> String {
    format!(
        "version 1\nkeys {{\n    bind \"XF86AudioMute\" run \"sh\" \"-c\" \"echo mute >> {RAN}\" while-locked=yes\n    bind \"XF86AudioNext\" run \"sh\" \"-c\" \"echo next >> {RAN}\"\n}}\n"
    )
}

fn ran(wanted: &[&str], when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let text = fs::read_to_string(RAN).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        if lines == wanted {
            return Ok(());
        }
        if started.elapsed() >= SETTLE {
            return Err(format!(
                "{when}: its program was to have run as {wanted:?}, and there is {lines:?}"
            ));
        }
        sleep(POLL);
    }
}

fn only_the_others(heard: &[String]) -> Result<(), String> {
    let mut wanted = chord(&[NEXT_SONG]);
    wanted.extend(chord(&[LETTER]));
    if heard == wanted {
        return Ok(());
    }
    Err(format!(
        "{AT_THE_LOCK}: the lock program heard the keys {heard:?} and not {wanted:?}"
    ))
}

fn light(bach: &Path) -> Result<(), String> {
    let started = Instant::now();
    while unsaid(&status(bach)?, &OFF_IN_STATUS).is_empty() {
        if started.elapsed() >= SETTLE {
            return Err(format!("{IN_THE_DARK}: the screens stay dark"));
        }
        sleep(POLL);
    }
    Ok(())
}

pub fn works_while_locked(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let _ = fs::remove_file(RAN);
    let mut lock = Lock::start()?;
    lock.heard(locker::LOCKED, "before the volume key was pressed")?;
    let started = Instant::now();
    while !lock.hears_keys() {
        if started.elapsed() >= SETTLE {
            return Err("the lock program heard no key before the volume key".to_string());
        }
        keyboard.press(&[TRIED])?;
        sleep(POLL);
    }
    for key in [NEXT_SONG, MUTE, LETTER] {
        keyboard.press(&[key])?;
    }
    only_the_others(&lock.keys_until_the_end_of(&[LETTER]))?;
    ran(&["mute"], AT_THE_LOCK)?;
    goes_dark(bach, IN_THE_DARK)?;
    keyboard.press(&[MUTE])?;
    ran(&["mute", "mute"], IN_THE_DARK)?;
    light(bach)?;
    lock.unlock()?;
    say(
        "vm-guest: a volume key ran its program at the lock and on dark screens, and the lock program heard only the other keys",
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_program_must_hear_every_key_but_the_volume_key() {
        let heard =
            |keys: &[&str]| -> Vec<String> { keys.iter().flat_map(|key| chord(&[key])).collect() };
        assert_eq!(only_the_others(&heard(&[NEXT_SONG, LETTER])), Ok(()));
        assert!(only_the_others(&heard(&[NEXT_SONG, MUTE, LETTER])).is_err());
        assert!(only_the_others(&heard(&[LETTER])).is_err());
    }
}

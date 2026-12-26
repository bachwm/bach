use std::fs;
use std::path::Path;
use std::process::Child;
use std::thread::sleep;

use super::guarded::{
    HASH, ONE_PROBLEM, finds_a_fault, kept_secret, password_is, told_of_the_lock,
};
use super::keyboard::Keyboard;
use super::lock_screen::{LOCKS_WITHIN, ONE_EACH, READY, is_locked, opens};
use super::locked::{
    HELD_BY_OURS, LOCK_KEY, NO_LOCK, STAYS_FOR, another_is_refused, gone, held_by_ours,
    misrecorded, opened, read_anew, refused,
};
use super::{
    App, BLACK_BOX, Ending, Lock, NO_BUS, ended, forget_layouts, lock_shown, plug, say, session,
    status, window_drawn, write_settings,
};
use crate::locker;

const RUN: u64 = 90;
const RESTARTS: usize = 5;
const NO_LINE: &str = "version 1\nwindow-manager none\n";
const SETTINGS_SAY: &str = "settings for the lock: ";
const UNASKED: &str = "the password of this account could open its lock when Bach last found that out; `lock none` there switches that off";
const LOCK_NONE: &str =
    "Bach does not lock by itself: `lock none` in config.kdl or safe mode switches that off";
const SWITCHED_OFF: &str = "Bach does not lock by itself: the password of this account is switched off; a `lock` block in config.kdl locks all the same";
const ASKED: &str =
    "Bach asked its password guard and its own lock whether the next lock would work.";
const RECORDED: [&str; 5] = [
    "Bach locks by itself all the same, because the password of this account can open its lock",
    "a lock program locked the session",
    "the session is locked: the lock key was pressed",
    "the password was right: the guard opened the session",
    "Bach does not lock by itself",
];

fn goes_by(bach: &Path, line: &str) -> Result<(), String> {
    let told = status(bach)?;
    let mut lines = told.lines();
    let says = lines.find_map(|says| says.strip_prefix(SETTINGS_SAY));
    match says == Some(line) {
        true => Ok(()),
        false => Err(format!(
            "`bachctl status` says {says:?} of the settings for the lock and not {line:?}"
        )),
    }
}

fn locks_nothing(bach: &Path, keyboard: &mut Keyboard, why: &str) -> Result<(), String> {
    told_of_the_lock(bach, why, "Bach was not to lock by itself")?;
    refused(bach, &["lock"], why)?;
    keyboard.press(&LOCK_KEY)?;
    sleep(STAYS_FOR);
    match is_locked(bach) {
        true => Err(format!("the lock key locked, although {why:?}")),
        false => Ok(()),
    }
}

fn lives(bach: &Path, child: &mut Child) -> Result<(), String> {
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, READY)?;
    let when = "the settings have no `lock` line";
    told_of_the_lock(bach, UNASKED, when)?;
    goes_by(bach, "no line")?;
    let mut theirs = Lock::start()?;
    theirs.heard(locker::LOCKED, when)?;
    theirs.unlock()?;
    opened(bach, READY)?;

    let mut keyboard = Keyboard::heard_by_pressing(&LOCK_KEY, LOCKS_WITHIN, || is_locked(bach))?;
    let when = "the lock key was pressed and the settings have no `lock` line";
    let ours = held_by_ours(bach, None, RESTARTS, when)?;
    lock_shown(bach, HELD_BY_OURS, 1, ONE_EACH, &[], when)?;
    another_is_refused("while Bach's own lock, which nobody asked for, holds the lock")?;
    app.answered(when)?;
    opens(bach, &mut keyboard, READY)?;
    gone(ours)?;

    read_anew(bach, NO_LOCK)?;
    goes_by(bach, "lock none")?;
    locks_nothing(bach, &mut keyboard, LOCK_NONE)?;

    password_is(&format!("!{HASH}"))?;
    read_anew(bach, NO_LINE)?;
    locks_nothing(bach, &mut keyboard, SWITCHED_OFF)?;
    let when = "the password of the account was switched off";
    finds_a_fault(bach, &[SWITCHED_OFF], when)?;
    password_is(HASH)?;
    let when = "the account had its password again";
    finds_a_fault(bach, &[ASKED, ONE_PROBLEM], when)?;
    opened(bach, READY)?;
    keyboard.press(&LOCK_KEY)?;
    let again = held_by_ours(bach, Some(ours), RESTARTS, when)?;
    lock_shown(bach, HELD_BY_OURS, 1, ONE_EACH, &[], when)?;
    opens(bach, &mut keyboard, READY)?;
    gone(again)?;
    app.answered(when)?;
    say(
        "vm-guest: without a `lock` line Bach locked by itself while the password could open its lock, let another lock program come first, and locked nothing with `lock none` or for an account without a password",
    );
    app.stop()
}

pub fn unasked(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(NO_LINE)?;
    let run = session(bach, RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        lives(bach, child)
    });
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => {
                problems.extend(misrecorded(&recording, &RECORDED));
                problems.extend(kept_secret(&recording));
            }
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        problems.extend(kept_secret(&run.printed));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

use std::fs;
use std::path::Path;
use std::process::Child;

use super::guarded::{ONE_PROBLEM, finds_a_fault, kept_secret};
use super::keyboard::Keyboard;
use super::lock_screen::{LOCKS_WITHIN, ONE_EACH, is_locked, opens};
use super::locked::{
    HELD, HELD_INSTEAD, LOCK_KEY, READY, gone, held, held_instead, locks, misrecorded,
    never_two_at_once, opened, read_anew, settings_of, still_held, unlocks,
    words_of_the_test_program,
};
use super::without::{four_minutes, says};
use super::{
    App, BLACK_BOX, Ending, NO_BUS, answered_with, bachctl, ended, forget_layouts, lock_shown,
    plug, say, send, session, window_drawn, write_settings,
};
use crate::locker;

const RUN: u64 = 120;
const NO_PROGRAM: &str = "/run/bach-vm-no-such-guarded-lock";
const LEFT_FOR_OURS: usize = 0;
const RESTARTS: usize = 3;
const READY_WITH_OURS: &str = "lock: degraded: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with Bach's own lock, because its lock program `/run/bach-vm-no-such-guarded-lock` would fail: it could not start: ";
const IS_MISSING: &str = "; `/run/bach-vm-no-such-guarded-lock` did not fit: it could not start: ";
const OURS_TAKEN: &str = "Bach's own lock is being started; the session stays locked meanwhile, and `bachctl status` says whether it has the lock\n";
const OURS_MAY_FOLLOW: &str =
    "if it keeps failing, the settings let Bach's own lock take its place.";
const RECORDED: [&str; 5] = [
    "the lock program would fail at the next lock",
    "starting Bach's own lock, which stands in for the lock program",
    "the lock program closed its connection: the session stays locked",
    "Bach's own lock starts in ",
    "the password was right: the guard opened the session",
];

fn a_missing_one() -> String {
    settings_of(&format!(
        "    program \"{NO_PROGRAM}\"\n    contract \"guarded 1\"\n    restarts {LEFT_FOR_OURS}\n"
    ))
}

fn a_plain_one() -> Result<String, String> {
    let program = words_of_the_test_program()?;
    Ok(settings_of(&format!(
        "    program {program}\n    contract \"plain\"\n    fallback yes\n    restarts {RESTARTS}\n"
    )))
}

fn lives(bach: &Path, child: &mut Child) -> Result<(), String> {
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, READY_WITH_OURS)?;
    let mut keyboard = Keyboard::heard_by_pressing(&LOCK_KEY, LOCKS_WITHIN, || is_locked(bach))?;
    let when = "the lock program of the settings is not there";
    let first = held_instead(bach, None, LEFT_FOR_OURS, when)?;
    let shown = lock_shown(bach, HELD_INSTEAD, 1, ONE_EACH, &[], when)?;
    says(bach, &[IS_MISSING], when)?;
    let in_four_minutes = four_minutes(&a_missing_one());
    read_anew(bach, &in_four_minutes)?;
    let when = "the settings of a lock program that is not there were saved during the lock";
    still_held(bach, first, when)?;
    says(bach, &[IS_MISSING], when)?;
    let told = bachctl(bach, &["lock", "take"])?;
    answered_with("lock take", &told, OURS_TAKEN)?;
    let when = "`bachctl lock take` came after settings that name the missing lock program again";
    let ours = held_instead(bach, Some(first), LEFT_FOR_OURS, when)?;
    lock_shown(bach, HELD_INSTEAD, 1, ONE_EACH, &shown, when)?;
    says(bach, &[IS_MISSING], when)?;
    let ready = READY_WITH_OURS.replace("5 minutes", "4 minutes");
    opens(bach, &mut keyboard, &ready)?;
    gone(ours)?;
    app.answered(when)?;

    read_anew(bach, &a_plain_one()?)?;
    opened(bach, READY)?;
    let when = "Bach's own lock may take the place of the lock program";
    finds_a_fault(bach, &[OURS_MAY_FOLLOW, ONE_PROBLEM], when)?;
    locks(bach)?;
    let when = "`bachctl lock` asked for the lock";
    let first = held(bach, None, RESTARTS, when)?;
    let shown = lock_shown(bach, HELD, 1, locker::PICTURES, &[], when)?;
    send(first, "KILL")?;
    let when = "the lock program was killed";
    let second = held(bach, Some(first), RESTARTS - 1, when)?;
    let shown = lock_shown(bach, HELD, 1, locker::PICTURES, &shown, when)?;
    send(second, "KILL")?;
    let when = "the lock program was killed a second time";
    let ours = held_instead(bach, Some(second), RESTARTS - 2, when)?;
    lock_shown(bach, HELD_INSTEAD, 1, ONE_EACH, &shown, when)?;
    app.answered(when)?;
    opens(bach, &mut keyboard, READY)?;
    gone(ours)?;

    locks(bach)?;
    let when = "the session was locked again after Bach's own lock had stood in";
    let last = held(bach, None, RESTARTS, when)?;
    unlocks()?;
    opened(bach, READY)?;
    gone(last)?;
    never_two_at_once()?;
    app.answered(when)?;
    say(
        "vm-guest: Bach's own lock stood in for a lock program that was missing and for one that failed twice, and the right password opened the session",
    );
    app.stop()
}

pub fn stand_in(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(&a_missing_one())?;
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
                if recording.contains(NO_PROGRAM) {
                    problems
                        .push("the black box names the lock program that is missing".to_string());
                }
            }
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        problems.extend(kept_secret(&run.printed));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_name_a_program_that_is_missing_and_one_that_bachs_own_lock_may_replace() {
        assert_eq!(
            a_missing_one(),
            "version 1\nwindow-manager none\nkeyboard {\n    layout \"us,ru\"\n    options \"grp:alt_shift_toggle\"\n}\nlock {\n    program \"/run/bach-vm-no-such-guarded-lock\"\n    contract \"guarded 1\"\n    restarts 0\n}\n"
        );
        let saved = "    restarts 0\n    after-minutes 4\n}\n";
        assert!(four_minutes(&a_missing_one()).ends_with(saved));
        let plain = a_plain_one().unwrap();
        assert!(plain.contains("\n    contract \"plain\"\n    fallback yes\n    restarts 3\n"));
        assert!(READY_WITH_OURS.contains(NO_PROGRAM) && IS_MISSING.contains(NO_PROGRAM));
    }
}

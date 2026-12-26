use std::path::Path;
use std::process::Child;
use std::thread::sleep;
use std::time::Instant;

use super::guarded::settings;
use super::lock_screen::in_a_folder_of_its_own;
use super::locked::{
    GAVE_UP, HEARD_WITHIN, READY, ended_with, killed, lock_lines, locks, opened, read_anew,
    settings_of, taken_by_hand, unlocks,
};
use super::{
    App, Drew, Ending, NO_BUS, POLL, ended, forget_layouts, lock_shown, plug, say, send, session,
    status, window_drawn, write_settings,
};
use crate::locker;

const RUN: u64 = 60;
const RESTARTS: usize = 0;
const COMMAND: &str = " failed and no restart is left: `bachctl lock take PROGRAM` brings one in";

struct Without {
    what: &'static str,
    folder: &'static str,
    with: &'static str,
    open: &'static str,
    early: &'static [&'static str],
    gave_up: &'static str,
    by_hand: &'static str,
    why: &'static str,
}

const NO_GUARD: &str = "lock: degraded: Bach's password guard could not start: `bach-guard` beside bach could not be used when Bach started: No such file or directory (os error 2)";

const ITS_GUARD: Without = Without {
    what: "without its guard",
    folder: "/run/bach-vm-without-the-guard",
    with: "bach-lock",
    open: READY,
    early: &[NO_GUARD],
    gave_up: GAVE_UP,
    by_hand: "lock: locked by the lock program of `bachctl lock take`; none follows it, because no restart is left, process ",
    why: NO_GUARD,
};

const ITS_OWN_LOCK: Without = Without {
    what: "without its own lock",
    folder: "/run/bach-vm-without-its-own-lock",
    with: "bach-guard",
    open: "lock: degraded: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it, but its own lock would fail, because it could not start: `bach-lock` beside bach could not be used when Bach started: No such file or directory (os error 2)",
    early: &[],
    gave_up: "lock: degraded: locked by Bach; its own lock failed",
    by_hand: "lock: degraded: locked by the lock program of `bachctl lock take`; none follows it, because no restart is left, process ",
    why: "; Bach's own lock did not fit: it could not start: `bach-lock` beside bach could not be used when Bach started: No such file or directory (os error 2)",
};

pub fn four_minutes(settings: &str) -> String {
    let block = settings.strip_suffix("}\n").unwrap_or(settings);
    format!("{block}    after-minutes 4\n}}\n")
}

pub fn says(bach: &Path, wanted: &[&str], when: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        let lines: Vec<&str> = lock_lines(&told).collect();
        let lacks = |says: &&&str| !lines.iter().any(|line| line.contains(**says));
        let lacking: Vec<&&str> = wanted.iter().filter(lacks).collect();
        if lacking.is_empty() {
            return Ok(());
        }
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "{when}: `bachctl status` does not say {lacking:?} of the lock: {lines:?}"
            ));
        }
        sleep(POLL);
    }
}

fn held(
    bach: &Path,
    by: &Child,
    without: &Without,
    since: &[Drew],
    when: &str,
) -> Result<Vec<Drew>, String> {
    let line = format!("{}{}", without.by_hand, by.id());
    let shown = lock_shown(bach, &line, 1, locker::PICTURES, since, when)?;
    says(bach, &[without.why], when)?;
    Ok(shown)
}

fn lives(bach: &Path, child: &mut Child, without: &Without, settings: &str) -> Result<(), String> {
    let (gave_up, why) = (without.gave_up, without.why);
    let when = |what: &str| format!("{} {what}", without.what);
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, without.open)?;
    says(bach, without.early, &when("Bach started"))?;
    locks(bach)?;
    let at_once = when("Bach gave up on the lock at once");
    let shown = lock_shown(bach, gave_up, 1, 0, &[], &at_once)?;
    says(bach, &[COMMAND, why], &at_once)?;
    read_anew(bach, &four_minutes(settings))?;
    let saved = when("the settings were saved during the lock");
    says(bach, &[COMMAND, why], &saved)?;
    let mut first = taken_by_hand(bach)?;
    let by_hand = when("a lock program run by hand took the lock");
    let shown = held(bach, &first, without, &shown, &by_hand)?;
    send(first.id(), "KILL")?;
    let gone = when("the lock program run by hand was killed");
    killed(&mut first, &gone)?;
    let shown = lock_shown(bach, gave_up, 1, 0, &shown, &gone)?;
    says(bach, &[COMMAND, why], &gone)?;
    let mut second = taken_by_hand(bach)?;
    let again = when("a second lock program run by hand took the lock");
    held(bach, &second, without, &shown, &again)?;
    unlocks()?;
    opened(bach, &without.open.replace("5 minutes", "4 minutes"))?;
    ended_with(&mut second, 0, &again)?;
    app.answered(&again)?;
    says(bach, without.early, &when("the session was open again"))?;
    say(&format!(
        "vm-guest: {} Bach stayed locked, said why, and said which command brings in a lock program that opens the session",
        without.what
    ));
    app.stop()
}

fn run(bach: &Path, without: &Without, settings: &str) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(settings)?;
    let bach = &in_a_folder_of_its_own(bach, without.folder, &[without.with])?;
    let run = session(bach, RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        lives(bach, child, without, settings)
    });
    Ok(ended(run, "a stop signal"))
}

pub fn its_guard(bach: &Path) -> Result<Vec<String>, String> {
    run(bach, &ITS_GUARD, &settings(&[], RESTARTS)?)
}

pub fn its_own_lock(bach: &Path) -> Result<Vec<String>, String> {
    let restarts = format!("    restarts {RESTARTS}\n");
    run(bach, &ITS_OWN_LOCK, &settings_of(&restarts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_are_saved_with_other_minutes_and_nothing_else() {
        let own = settings_of("    restarts 0\n");
        assert!(own.ends_with("\nlock {\n    restarts 0\n}\n"));
        let saved = "\nlock {\n    restarts 0\n    after-minutes 4\n}\n";
        assert!(four_minutes(&own).ends_with(saved));
        let named = settings(&[], RESTARTS).unwrap();
        let saved = "    contract \"guarded 1\"\n    restarts 0\n    after-minutes 4\n}\n";
        assert!(four_minutes(&named).ends_with(saved));
    }
}

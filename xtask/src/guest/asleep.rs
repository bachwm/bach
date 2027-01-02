use std::fs;
use std::path::Path;
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::guarded::found_well;
use super::keyboard::Keyboard;
use super::lid;
use super::locked::{
    FOLDER, RESTARTS, gone, hears_keys, held, lock_line, locks, misrecorded, opened, unlocks,
    with_the_test_program,
};
use super::unused::only_the_lock;
use super::{
    App, BLACK_BOX, BUS_ADDRESS, BUS_CONFIG_BEFORE_MEMORY, BUS_SOCKET, Ending, KEPT, LET_GO_WITHIN,
    NO_BUS, POLL, SETTLE, SLEEP_RUN, STEADY, ended, ends_by_itself, forget_layouts, freeze,
    installed, left_behind, parse_state, plug, read_state, say, send, session, session_told, shows,
    status, window_drawn, write, write_settings,
};
use crate::logind::{
    Asked, Bus, OTHER_CONSOLE, OTHER_SESSION, StandIn, Told, lets_go, waiting_after_wake,
    waiting_at_start,
};

const RUN: u64 = 180;
const A_NEXT_ONE_WOULD_HAVE_IT: Duration = Duration::from_secs(1);
const NEVER_BY_TIME: &str = "lock: open; Ctrl+Alt+Shift+l or `bachctl lock` locks it with `";
pub const GOES: &str = "the session is locked: the machine goes to sleep";
pub const SLEPT: &str = "the session is locked: the machine slept";
const LOGIND_LOCKED: &str = "the session is locked: logind asked for it";
const LOGIND_UNLOCKS: &str = "logind asked to open the session, which only a lock program can do";
const NOT_LOCKED: &str = "did not say that they are locked: console ";
const LOOKED_WITHIN: Duration = Duration::from_secs(10);
const TOLD_AT_THE_LOGIN: &str = "BACH_LOGIN_SLEPT";
const NOBODY_KNOWS: &str = "nobody knows whether the session has to be locked now";
const BARED: &str = "may have shown the open session for a moment when it woke up";
const ASKED_ALL: &str = "Bach asked its password guard, the lock program and its own lock whether the next lock would work";

pub fn settings() -> Result<String, String> {
    let settings = with_the_test_program()?;
    let never = settings.replacen("lock {\n", "lock {\n    after-minutes 0\n", 1);
    if never == settings {
        return Err(format!("the settings have no `lock` block: {settings}"));
    }
    Ok(never)
}

pub fn prepared() -> Result<(), String> {
    fs::create_dir_all(FOLDER).map_err(|e| format!("cannot create {FOLDER}: {e}"))?;
    write_settings(&settings()?)
}

pub fn since_the_login(bach: &Path) -> Vec<String> {
    let told = [(TOLD_AT_THE_LOGIN, "0")];
    let when = "bach started after a login and a sleep";
    let run = session_told(
        bach,
        &[],
        &told,
        SLEEP_RUN,
        Ending::Signal("TERM"),
        NO_BUS,
        |_| locked_after(bach, None, false, when).map(drop),
    );
    let mut problems = ended(run, "a stop signal");
    problems.extend(nobody_knows(bach, &told).err());
    problems
}

fn nobody_knows(bach: &Path, told: &[(&str, &str)]) -> Result<(), String> {
    fs::remove_file(KEPT).map_err(|e| format!("cannot remove {KEPT}: {e}"))?;
    write_settings("lock {\n")?;
    let (code, printed) = ends_by_itself(bach, told)?;
    let mut problems = left_behind();
    if code != Some(1) || !printed.contains(NOBODY_KNOWS) {
        problems.push(format!(
            "bach started after a login and a sleep, could not read its settings and ended with {code:?}, not with 1 and the reason"
        ));
    }
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    say(
        "vm-guest: after a login and a sleep bach starts locked, and without its settings not at all",
    );
    Ok(())
}

pub fn locked_after(bach: &Path, not: Option<u32>, bared: bool, when: &str) -> Result<u32, String> {
    let pid = held(bach, not, RESTARTS, when)?;
    only_the_lock(bach, when)?;
    let told = status(bach)?;
    if told.contains(BARED) == bared {
        return Ok(pid);
    }
    Err(format!(
        "{when}: `bachctl status` should {}say that the screens may have shown the open session:\n{told}",
        if bared { "" } else { "not " }
    ))
}

fn announced_twice(logind: &StandIn, bach: u32) -> Result<Instant, String> {
    let announced = freeze(bach).and_then(|()| {
        logind.announce(true)?;
        logind.announce(true)
    });
    send(bach, "CONT")?;
    announced
}

fn dark_and_let_go(announced: Instant, lock: &Asked, when: &str) -> Result<(), String> {
    lets_go(announced, lock, LET_GO_WITHIN).map_err(|problem| format!("{when}: {problem}"))?;
    shows(&parse_state(&read_state()?), &[])
        .map_err(|problem| format!("{when}, when Bach let the sleep go ahead: {problem}"))
}

fn locked_while_it_sleeps(bach: &Path, when: &str) -> Result<(), String> {
    let told = status(bach)?;
    match lock_line(&told) {
        Some(line) if line.starts_with("lock: locked by Bach") => Ok(()),
        line => Err(format!(
            "{when}: Bach does not hold the lock by itself until the wake-up: {line:?}"
        )),
    }
}

fn locks_told(logind: &StandIn, when: &str) -> Result<(), String> {
    let other = Told::LockSession(OTHER_SESSION.to_string());
    logind.told(&[Told::Hint(true), other], SETTLE, when)
}

fn names_the_open_login(bach: &Path, when: &str) -> Result<(), String> {
    let wanted = format!("{NOT_LOCKED}{OTHER_CONSOLE}");
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        if told.lines().any(|line| line.ends_with(&wanted)) {
            return Ok(());
        }
        if started.elapsed() > LOOKED_WITHIN {
            return Err(format!(
                "{when}: `bachctl status` does not name the login that stayed open:\n{told}"
            ));
        }
        sleep(POLL);
    }
}

fn logind_locks_and_cannot_unlock(
    bach: &Path,
    logind: &StandIn,
    before: u32,
) -> Result<(), String> {
    let when = "logind asked to lock the session";
    logind.says("Lock")?;
    let pid = held(bach, Some(before), RESTARTS, when)?;
    locks_told(logind, when)?;
    logind.says("Unlock")?;
    sleep(STEADY);
    let still = held(bach, None, RESTARTS, "logind asked to open the session")?;
    if still != pid {
        return Err(format!(
            "logind asked to open the session, and lock program {still} came in place of {pid}"
        ));
    }
    unlocks()?;
    opened(bach, NEVER_BY_TIME)?;
    logind.told(&[Told::Hint(false)], SETTLE, "the session was opened")?;
    gone(pid)
}

fn lives(bach: &Path, child: &mut Child, logind: &StandIn) -> Result<(), String> {
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, NEVER_BY_TIME)?;
    let lock = waiting_at_start(logind, SETTLE, STEADY)?;
    logind.told(&[Told::Hint(false)], SETTLE, "bach started")?;
    found_well(bach, ASKED_ALL, "nothing was wrong with the lock")?;

    let when = "a sleep was announced twice while the session was open";
    dark_and_let_go(announced_twice(logind, child.id())?, &lock, when)?;
    let first = held(bach, None, RESTARTS, when)?;
    logind.announce(false)?;
    sleep(A_NEXT_ONE_WOULD_HAVE_IT);
    if locked_after(bach, None, false, when)? != first {
        return Err(format!(
            "{when}: lock program {first}, which had heard no key, was replaced"
        ));
    }
    locks_told(logind, when)?;
    names_the_open_login(bach, when)?;
    let lock = waiting_after_wake(logind, SETTLE, STEADY)?;
    unlocks()?;
    opened(bach, NEVER_BY_TIME)?;
    gone(first)?;
    app.answered("the session was locked for a sleep")?;
    logind.told(&[Told::Hint(false)], SETTLE, "the session was opened")?;

    let when = "a sleep was announced while a lock program that had heard a key held the lock";
    locks(bach)?;
    let before = held(bach, Some(first), RESTARTS, "`bachctl lock` asked for it")?;
    drop(Keyboard::heard_by(|| hears_keys(before))?);
    dark_and_let_go(logind.announce(true)?, &lock, when)?;
    locked_while_it_sleeps(bach, when)?;
    gone(before).map_err(|_| format!("{when}: lock program {before} still runs"))?;
    sleep(A_NEXT_ONE_WOULD_HAVE_IT);
    locked_while_it_sleeps(bach, when)?;
    let woke = logind.announce(false)?;
    let after = locked_after(bach, Some(before), false, when)?;
    let _lock = waiting_after_wake(logind, SETTLE, STEADY)?;
    unlocks()?;
    opened(bach, NEVER_BY_TIME)?;
    gone(after)?;
    app.answered("the lock program was started anew after a sleep")?;
    let told = [
        Told::Hint(true),
        Told::LockSession(OTHER_SESSION.to_string()),
        Told::Hint(false),
    ];
    logind.told(
        &told,
        SETTLE,
        "the session was locked, slept and was opened",
    )?;
    logind_locks_and_cannot_unlock(bach, logind, after)?;
    say(
        "vm-guest: Bach locked the session before a sleep, ended a lock program that had heard a key before one and started another after the wake-up",
    );
    lid::closed_beside_a_monitor(bach, logind, &settings()?, woke)?;
    app.answered("the lid was closed, its monitor pulled out and put back")?;
    app.stop()
}

pub fn asleep(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    prepared()?;
    let _ = fs::remove_file(BUS_SOCKET);
    write(
        Path::new(BUS_CONFIG_BEFORE_MEMORY),
        &crate::logind::config(BUS_ADDRESS),
    )?;
    let bus = Bus::start(
        &installed("dbus-daemon")?,
        Path::new(BUS_CONFIG_BEFORE_MEMORY),
    )?;
    let run = StandIn::start(BUS_ADDRESS).and_then(|logind| {
        session(bach, RUN, Ending::Signal("TERM"), BUS_ADDRESS, |child| {
            lives(bach, child, &logind)
        })
    });
    bus.stop();
    let _ = fs::remove_file(BUS_SOCKET);
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(misrecorded(
                &recording,
                &[GOES, LOGIND_LOCKED, LOGIND_UNLOCKS, lid::CLOSED],
            )),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_never_lock_by_time() {
        assert_eq!(
            settings()
                .unwrap()
                .matches("lock {\n    after-minutes 0\n    program ")
                .count(),
            1
        );
    }
}

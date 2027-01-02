use std::fs;
use std::path::Path;
use std::process::Child;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::asker::{Asker, SessionBus};
use super::keyboard::{Keyboard, NAMED};
use super::locked::{
    A_LETTER, HELD, NO_LOCK, RESTARTS, gone, hears_keys, hears_only, held, held_within, lock_line,
    misrecorded, opened, read_anew, seat_given_up, seat_taken_back, unlocks, with_the_test_program,
};
use super::managed::looks::brightest;
use super::managed::{Mover, listener_of, starter_of};
use super::{
    App, BLACK_BOX, Ending, NO_BUS, OFF_IN_STATUS, POLL, SETTLE, SWITCHED_OFF, SWITCHED_ON,
    active_vt, answered_with, bachctl, chord, desktop_shown, ended, forget_layouts, lock_shown,
    plug, say, send, session, status, switch, unsaid, window_drawn, write_settings,
};
use crate::{locker, mover};

const RUN: u64 = 260;
const MINUTE: Duration = Duration::from_secs(60);
const LATEST: Duration = Duration::from_secs(8);
const AWAY_FIRST: Duration = Duration::from_secs(20);
const HELD_FOR: Duration = Duration::from_secs(63);
const DIM_AFTER: Duration = Duration::from_secs(33);
const ASKED: &str = "an app asked to keep the screens on";
const HELD_OFF: &str = "\nlock: held off by ";
const OVERDUE: &str = " ago it was due, after a minute without use,";
const KEPT_ON: &str = "\nscreens: kept on by ";
const NONE_HOLDS: &str = "\nlock: no app can hold it off\n";
const STAYS_OPEN: &str =
    "nobody used the machine for a minute and the session is not locked, because ";
const SOON: &str =
    "lock: open; a minute without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with `";
const WAKES: [&str; 1] = ["28"];
const FILM: &str = "film-player";
const NOT_HEARD: &str = "\nscreens: apps that ask over D-Bus to keep the screens on are ";
const NOTHING_BY_TIME: &str = "version 1\nwindow-manager none\nscreens-off-after-minutes 0\n";
const RECORDED: [&str; 7] = [
    "the session is locked: the screens go off",
    "and the session is not locked, because an app asked to keep the screens on",
    "the program that listens for them ended: it was ended by signal 9",
    "apps that ask over D-Bus to keep the screens on are heard by Bach now",
    "apps that ask over D-Bus to keep the screens on are heard by another program and not by Bach",
    "the session is locked: nobody used the machine",
    "the password was right: the guard opened the session",
];

fn settings() -> Result<String, String> {
    let settings = with_the_test_program()?;
    let sooner = settings.replacen("lock {\n", "lock {\n    after-minutes 1\n", 1);
    if sooner == settings {
        return Err(format!("the settings have no `lock` block: {settings}"));
    }
    Ok(sooner)
}

fn stricter() -> Result<String, String> {
    let settings = settings()?;
    let minutes = "    after-minutes 1\n";
    let stricter = format!("{minutes}    held-off-by nothing\n");
    Ok(settings.replacen(minutes, &stricter, 1))
}

fn told_soon(bach: &Path, wanted: &[&str], when: &str) -> Result<(), String> {
    told_and_not(bach, wanted, None, when)
}

fn told_and_not(
    bach: &Path,
    wanted: &[&str],
    unwanted: Option<&str>,
    when: &str,
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        let missing = unsaid(&told, wanted);
        let still = unwanted.filter(|unwanted| told.contains(unwanted));
        let wrong = match (missing.as_slice(), still) {
            ([], None) => return Ok(()),
            ([], Some(still)) => format!("still says {still:?}"),
            _ => format!("does not say {missing:?}"),
        };
        if started.elapsed() > SETTLE {
            return Err(format!("{when}, the status {wrong}:\n{told}"));
        }
        sleep(POLL);
    }
}

fn dark(bach: &Path, when: &str) -> Result<(), String> {
    told_soon(
        bach,
        &OFF_IN_STATUS,
        &format!("{when}: the screens are not dark"),
    )
}

pub fn goes_dark(bach: &Path, when: &str) -> Result<(), String> {
    let told = bachctl(bach, &["screens", "off"])?;
    answered_with("screens off", &told, SWITCHED_OFF)?;
    dark(bach, when)
}

pub fn only_the_lock(bach: &Path, when: &str) -> Result<(), String> {
    let shown = lock_shown(bach, HELD, 1, locker::PICTURES, &[], when)?;
    match desktop_shown(&[], &shown).as_slice() {
        [] => Ok(()),
        open => Err(format!(
            "{when}: the screens of connectors {open:?} drew a frame that was not locked"
        )),
    }
}

fn the_waking_key_is_not_heard(bach: &Path) -> Result<Keyboard, String> {
    let when = "the screens were switched off while the session was open";
    goes_dark(bach, when)?;
    let pid = held(bach, None, RESTARTS, when)?;
    let mut keyboard = Keyboard::heard_by(|| hears_keys(pid))?;
    keyboard.press(&A_LETTER)?;
    hears_only(pid, &chord(&A_LETTER))?;
    let when = "a key lit the screens again";
    only_the_lock(bach, when)?;
    goes_dark(bach, "the screens were switched off at the lock")?;
    keyboard.holds(&WAKES)?;
    only_the_lock(bach, when)?;
    keyboard.lets_go(&WAKES)?;
    keyboard.press(&A_LETTER)?;
    hears_only(pid, &[chord(&A_LETTER), chord(&A_LETTER)].concat())?;
    unlocks()?;
    opened(bach, SOON)?;
    gone(pid)?;
    Ok(keyboard)
}

fn stays_open_without_the_block(bach: &Path) -> Result<(), String> {
    read_anew(bach, NO_LOCK)?;
    let when = "the screens were switched off with no `lock` block";
    goes_dark(bach, when)?;
    let told = bachctl(bach, &["screens", "on"])?;
    answered_with("screens on", &told, SWITCHED_ON)?;
    window_drawn(bach)?;
    let told = status(bach)?;
    if let Some(line) = lock_line(&told).filter(|line| line.contains("locked")) {
        return Err(format!("{when}: {line}"));
    }
    read_anew(bach, &settings()?)
}

fn an_app_asks(bach: &Path) -> Result<(Mover, String, String), String> {
    let awake = Mover::start(&["--still", "--awake"])?;
    let named = format!("`{}` (process {})", mover::APP_ID, awake.process());
    let held = format!("{HELD_OFF}{named}, which asks to keep the screens on\n");
    told_soon(bach, &[&held], ASKED)?;
    Ok((awake, named, held))
}

fn stays_open_while_an_app_asks(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let (awake, named, held) = an_app_asks(bach)?;
    keyboard.press(&A_LETTER)?;
    let used = format!(" s ago: a key of `{NAMED}`\n");
    told_soon(bach, &[&used], "a key was pressed")?;
    sleep(HELD_FOR);
    let told = status(bach)?;
    if !lock_line(&told).is_some_and(|line| line.starts_with(SOON)) || !told.contains(&held) {
        return Err(format!(
            "{ASKED}, but a minute later it does not hold the lock off:\n{told}"
        ));
    }
    drop(awake);
    let overdue = format!("{OVERDUE} and {named} held it off\n");
    let when = "the app that kept the screens on is gone";
    told_and_not(bach, &[&overdue], Some(HELD_OFF), when)
}

fn hears_an_app_that_asks_over_the_bus(bach: &Path, core: u32) -> Result<(), String> {
    let held = format!(
        "{HELD_OFF}`{FILM}` (program `xtask`, process {}), which asks to keep the screens on\n",
        std::process::id()
    );
    let film = Asker::asks(FILM, SETTLE)?;
    let when = "an app asked over D-Bus to keep the screens on";
    told_and_not(bach, &[&held], Some(NOT_HEARD), when)?;
    send(listener_of(starter_of(core)?)?, "KILL")?;
    let when = "the program that listens for apps over D-Bus was killed";
    told_and_not(bach, &[], Some(HELD_OFF), when)?;
    let again = Asker::asks(FILM, SETTLE)?;
    let when = "an app asked over D-Bus after the program that listens was started again";
    told_and_not(bach, &[&held], Some(NOT_HEARD), when)?;
    film.goes()?;
    again.goes()?;
    let when = "the app that asked over D-Bus is gone";
    told_and_not(bach, &[], Some(HELD_OFF), when)
}

fn says_who_hears_the_apps_instead(bach: &Path) -> Result<(), String> {
    read_anew(bach, NOTHING_BY_TIME)?;
    let own = std::process::id();
    let another = format!("{NOT_HEARD}heard by `xtask` (process {own}) and not by Bach\n");
    let hears = Asker::hears_instead_of_bach()?;
    let when = "another program hears the apps that ask over D-Bus, and Bach does nothing by time";
    told_soon(bach, &[&another], when)?;
    hears.goes()?;
    let when = "the program that heard the apps instead of Bach is gone";
    told_and_not(bach, &[], Some(NOT_HEARD), when)?;
    read_anew(bach, &settings()?)
}

fn locks_although_an_app_asks(bach: &Path) -> Result<(), String> {
    let (awake, named, _) = an_app_asks(bach)?;
    read_anew(bach, &stricter()?)?;
    let when = "the settings say that nothing holds the lock off";
    let pid = held_within(bach, HELD, None, RESTARTS, LATEST, when)?;
    let shown = lock_shown(bach, HELD, 1, locker::PICTURES, &[], when)?;
    lock_shown(bach, HELD, 1, locker::PICTURES, &shown, when)?;
    unlocks()?;
    opened(bach, SOON)?;
    gone(pid)?;
    let lit = format!("{KEPT_ON}{named}, which asks to keep the screens on\n");
    told_and_not(bach, &[NONE_HOLDS, &lit], Some(HELD_OFF), when)?;
    drop(awake);
    read_anew(bach, &settings()?)
}

fn open_while_away(bach: &Path) -> Result<(), String> {
    let told = status(bach)?;
    match lock_line(&told) {
        Some(line) if line.starts_with(SOON) => Ok(()),
        line => Err(format!(
            "right after another console was shown the session is not open: {line:?}"
        )),
    }
}

fn half_as_bright(bach: &Path, before: u8, used: Instant) -> Result<(), String> {
    sleep(DIM_AFTER.saturating_sub(used.elapsed()));
    let now = brightest(bach)?;
    if before == 0 || now.abs_diff(before / 2) > 1 {
        return Err(format!(
            "{DIM_AFTER:?} after it was used last the screen shows {now} as its brightest value, and {before} right after that use, which is not half as bright"
        ));
    }
    say("vm-guest: the picture was half as bright less than half a minute before the lock");
    Ok(())
}

fn locks_while_away(bach: &Path, keyboard: &mut Keyboard) -> Result<u32, String> {
    let asks = Mover::start(&["--still", "--idle"])?;
    keyboard.press(&A_LETTER)?;
    let used = Instant::now();
    let bright = brightest(bach)?;
    let when = "nobody used the machine for a minute while another console was shown";
    let home = active_vt()?;
    let other = home.saturating_add(1);
    switch(other)?;
    let away = seat_given_up(bach).and_then(|()| {
        sleep(AWAY_FIRST);
        open_while_away(bach)?;
        asks.says(mover::UNUSED, "another console was shown for a while")
    });
    switch(home)?;
    away.and_then(|()| seat_taken_back(bach))?;
    asks.says(mover::IN_USE, "the console came back")?;
    drop(asks);
    half_as_bright(bach, bright, used)?;
    switch(other)?;
    let away = seat_given_up(bach)
        .and_then(|()| {
            let left = (MINUTE + LATEST).saturating_sub(used.elapsed());
            held_within(bach, HELD, None, RESTARTS, left, when)
        })
        .map(|pid| (pid, used.elapsed()));
    switch(home)?;
    let (pid, after) = away?;
    if after + POLL < MINUTE {
        return Err(format!(
            "the session was locked {after:?} after it was used last, not after a minute"
        ));
    }
    let when = "the console came back after the session was locked behind it";
    only_the_lock(bach, when)?;
    Ok(pid)
}

fn lives(bach: &Path, child: &mut Child) -> Result<(), String> {
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, SOON)?;
    let mut keyboard = the_waking_key_is_not_heard(bach)?;
    app.answered("the session was locked because its screens went off")?;
    stays_open_without_the_block(bach)?;
    stays_open_while_an_app_asks(bach, &mut keyboard)?;
    hears_an_app_that_asks_over_the_bus(bach, child.id())?;
    says_who_hears_the_apps_instead(bach)?;
    locks_although_an_app_asks(bach)?;
    let pid = locks_while_away(bach, &mut keyboard)?;
    app.answered("the session was locked because nobody used it")?;
    unlocks()?;
    opened(bach, SOON)?;
    gone(pid)?;
    let told = status(bach)?;
    if told.contains(OVERDUE) {
        return Err(format!(
            "the session was locked since, and the status still says that the lock was held off:\n{told}"
        ));
    }
    say(
        "vm-guest: Bach locked the session by itself before its screens went dark and after a minute without use, also behind another console, and not while an app kept the screens on, through Wayland or over D-Bus, which it named, unless the settings say that nothing holds the lock off",
    );
    app.stop()
}

pub fn unused(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(&settings()?)?;
    let bus = SessionBus::start()?;
    let run = session(bach, RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        lives(bach, child)
    });
    bus.stop();
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => {
                problems.extend(misrecorded(&recording, &RECORDED));
                if [mover::APP_ID, FILM]
                    .iter()
                    .any(|name| recording.contains(name))
                {
                    problems.push("the black box names an app that held the lock off".to_string());
                }
            }
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        let named = format!("{STAYS_OPEN}`{}` (process ", mover::APP_ID);
        if !run.printed.contains(&named) {
            problems.push(format!("bach did not say {named:?}"));
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_ask_for_a_lock_after_a_minute() {
        let settings = settings().unwrap();
        assert_eq!(
            settings
                .matches("lock {\n    after-minutes 1\n    program ")
                .count(),
            1
        );
        let stricter = stricter().unwrap();
        let lines = "lock {\n    after-minutes 1\n    held-off-by nothing\n    program ";
        assert_eq!(stricter.matches(lines).count(), 1);
    }
}

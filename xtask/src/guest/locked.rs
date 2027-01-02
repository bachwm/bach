use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::delayed::keys_are_told_on_the_screen;
use super::keyboard::{Keyboard, TRIED};
use super::managed::starter_of;
use super::mouse::Mouse;
use super::{
    App, BLACK_BOX, COMMANDED_MODE, Drew, Ending, Lock, NO_BUS, OWN_MODE, POLL, RUNTIME, SETTLE,
    active_vt, answered_with, bachctl, chord, drew, ended, forget_layouts, freeze, lock_shown,
    make, modes_running, plug, read_state, say, send, session, state_told, status, switch,
    window_drawn, write_settings,
};
use crate::{guarded, locker};

const KEPT_RUN: u64 = 120;
const MISSING_RUN: u64 = 60;
const BY_HAND_RUN: u64 = 60;
pub const FOLDER: &str = "/run/bach-vm-lock";
const LEFT_HANDED: &str = "mouse {\n    left-handed yes\n}\n";
const TABLET: &str = "tablet {\n    button 1 \"s\"\n}\n";
const KEY_OF_THE_BUTTON: [&str; 1] = ["31"];
const LEFT: &str = "272";
const RIGHT: &str = "273";
const NO_PROGRAM: &str = "/run/bach-vm-no-such-lock";
pub const NO_LOCK: &str = "version 1\nwindow-manager none\nlock none\n";
pub const RESTARTS: usize = 2;
pub const READY: &str =
    "lock: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with `";
pub const HELD: &str = "lock: locked by its lock program `";
pub const HELD_BY_OURS: &str = "lock: locked by Bach's own lock, ";
pub const HELD_INSTEAD: &str = "lock: degraded: locked by Bach's own lock, which stands in for ";
const HELD_BY_HAND: &str = "lock: degraded: locked by the lock program of `bachctl lock take`; none follows it, because Bach can start no program any more, because its starter is gone";
const OPEN_WITH_NO_STARTER: &str = "lock: degraded: open; ";
pub const GAVE_UP: &str = "lock: degraded: locked by Bach; its lock program `";
const KILLED: i32 = 9;
const HELD_WITHIN: Duration = Duration::from_secs(12);
pub const HEARD_WITHIN: Duration = Duration::from_secs(12);
pub const STAYS_FOR: Duration = Duration::from_millis(1_500);
const PRESSED_AGAIN_AFTER: Duration = Duration::from_secs(2);
const CONSOLES_CLOSED: &str = "    console-keys no\n";
const GONE_WITHIN: Duration = Duration::from_secs(3);
const LOCKED: &str = "the session is locked, and every lit screen shows it\n";
const TAKEN: &str = "the lock program of the settings is being started anew; the session stays locked meanwhile, and `bachctl status` says whether the program has the lock\n";
const NOT_LOCKED: &str = "refused: the session is not locked; `bachctl lock` locks it";
const NO_STARTER: &str = "refused: Bach can start no program any more, because its starter is gone; name a lock program and bachctl starts it";
const HANDED: [&str; 2] = [
    "`bachctl lock take` asks for the lock for a program run by hand",
    "the lock was handed to a program run by hand, process ",
];
const NO_BLOCK: &str =
    "Bach does not lock by itself: `lock none` in config.kdl or safe mode switches that off";
const READ_AGAIN: &str = "the settings file is read again now;";
pub const A_LETTER: [&str; 1] = ["30"];
const CTRL: &str = "29";
const ALT: &str = "56";
pub const EMERGENCY: [&str; 4] = ["29", "56", "42", "28"];
const CHANGES_LAYOUT: [&str; 2] = ["56", "42"];
pub const LOCK_KEY: [&str; 4] = ["29", "56", "42", "38"];
const RETURN: &str = "28 ";
const STARTS: &str = "starting the lock program";
const SEAT_ACTIVE: &str = "session: active";
const RECORDED: [&str; 14] = [
    "the session is locked: `bachctl lock` asked for it",
    "the session is locked: the lock key was pressed",
    STARTS,
    "the lock program runs as process ",
    "the lock program has the lock",
    "a program asked for the lock and was refused",
    "the emergency key starts the lock program anew",
    "the lock program closed its line to Bach: the session stays locked",
    "how the lock program ended: ",
    "the lock program is started again in 1 s",
    "no start of the lock program is left",
    "`bachctl lock take` asked for the lock program anew",
    "the password was right: the guard opened the session",
    VOID,
];
const VOID: &str = "the password was right, but the display was not Bach's own";

pub fn locked(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    make(Path::new(FOLDER))?;
    super::guarded::knows_one_password()?;
    let alone = &super::guarded::without_our_lock(bach)?;
    let mut problems = kept(alone)?;
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(missing(alone)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(by_hand(alone)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::guarded::guarded(alone)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::lock_screen::lock_screen(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::stand_in::stand_in(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::unasked::unasked(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::without::its_guard(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(super::without::its_own_lock(bach)?);
    Ok(problems)
}

pub fn settings_with(program: &[&str], contract: &str, restarts: usize) -> String {
    let words: Vec<String> = program.iter().map(|word| format!("\"{word}\"")).collect();
    let program = format!("    program {}\n", words.join(" "));
    let contract = format!("    contract \"{contract}\"\n");
    settings_of(&format!("{program}{contract}    restarts {restarts}\n"))
}

pub fn settings_of(lock: &str) -> String {
    format!(
        "version 1\nwindow-manager none\nkeyboard {{\n    layout \"us,ru\"\n    options \"grp:alt_shift_toggle\"\n}}\nlock {{\n{lock}}}\n"
    )
}

pub fn with_the_test_program() -> Result<String, String> {
    let words = the_test_program()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Ok(settings_with(&words, guarded::CONTRACT, RESTARTS))
}

fn with_the_consoles_closed() -> Result<String, String> {
    let words = words_of_the_test_program()?;
    Ok(settings_of(&format!(
        "    program {words}\n    contract \"{}\"\n    restarts {RESTARTS}\n{CONSOLES_CLOSED}",
        guarded::CONTRACT
    )))
}

pub fn words_of_the_test_program() -> Result<String, String> {
    let words = the_test_program()?.map(|word| format!("\"{word}\""));
    Ok(words.join(" "))
}

fn the_test_program() -> Result<[String; 5], String> {
    let this = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let (keys, folder) = (locker::TELLS_KEYS, locker::IN_A_FOLDER);
    let this = this.display().to_string();
    Ok([this.as_str(), "wayland-lock", keys, folder, FOLDER].map(str::to_string))
}

pub fn lock_lines(status: &str) -> impl Iterator<Item = &str> {
    status.lines().filter(|line| line.starts_with("lock: "))
}

pub fn lock_line(status: &str) -> Option<&str> {
    lock_lines(status).next()
}

pub fn process(line: &str) -> Option<u32> {
    let (_, after) = line.split_once(", process ")?;
    after.split(';').next()?.trim().parse().ok()
}

pub fn left(line: &str) -> Option<usize> {
    let told: String = line.split('`').step_by(2).collect();
    if told.contains("no restart is left") {
        return Some(0);
    }
    let words: Vec<&str> = told.split_whitespace().collect();
    words.windows(2).find_map(|pair| match pair {
        [count, word] if word.starts_with("restart") => count.parse().ok(),
        _ => None,
    })
}

pub fn held(bach: &Path, not: Option<u32>, restarts: usize, when: &str) -> Result<u32, String> {
    held_within(bach, HELD, not, restarts, HELD_WITHIN, when)
}

pub fn held_by_ours(
    bach: &Path,
    not: Option<u32>,
    restarts: usize,
    when: &str,
) -> Result<u32, String> {
    held_within(bach, HELD_BY_OURS, not, restarts, HELD_WITHIN, when)
}

pub fn held_instead(
    bach: &Path,
    not: Option<u32>,
    restarts: usize,
    when: &str,
) -> Result<u32, String> {
    held_within(bach, HELD_INSTEAD, not, restarts, HELD_WITHIN, when)
}

pub fn held_within(
    bach: &Path,
    whose: &str,
    not: Option<u32>,
    restarts: usize,
    longest: Duration,
    when: &str,
) -> Result<u32, String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        let line = lock_line(&told).unwrap_or("no line about the lock");
        let runs = process(line).filter(|pid| Some(*pid) != not);
        if let Some(pid) = runs.filter(|_| line.starts_with(whose)) {
            return if left(line) == Some(restarts) {
                Ok(pid)
            } else {
                Err(format!("{when}: not {restarts} restarts are left: {line}"))
            };
        }
        if started.elapsed() > longest {
            return Err(format!(
                "{when}: the lock program that Bach starts did not hold the lock within {} s: {line}",
                longest.as_secs()
            ));
        }
        sleep(POLL);
    }
}

pub fn still_held(bach: &Path, pid: u32, when: &str) -> Result<(), String> {
    let told = status(bach)?;
    let is_held = |line: &str| {
        let holders = [HELD, HELD_BY_OURS, HELD_INSTEAD];
        holders.iter().any(|holder| line.starts_with(holder))
    };
    match lock_line(&told) {
        Some(line) if is_held(line) && process(line) == Some(pid) => Ok(()),
        line => Err(format!(
            "{when}: the lock program {pid} no longer holds the lock: {line:?}"
        )),
    }
}

pub fn locks(bach: &Path) -> Result<(), String> {
    answered_with("lock", &bachctl(bach, &["lock"])?, LOCKED)?;
    let told = status(bach)?;
    let screens = drew(&told);
    if screens.is_empty() || screens.iter().any(|screen| !screen.shows_lock) {
        return Err(format!(
            "`bachctl lock` was answered before every lit screen showed the lock: {told:?}"
        ));
    }
    Ok(())
}

pub fn refused(bach: &Path, words: &[&str], wanted: &str) -> Result<(), String> {
    match bachctl(bach, words) {
        Err(why) if why.contains(wanted) => Ok(()),
        said => Err(format!(
            "bachctl {} was not {wanted:?}: {said:?}",
            words.join(" ")
        )),
    }
}

pub fn another_is_refused(when: &str) -> Result<(), String> {
    let mut other = Lock::start()?;
    other.heard(locker::FINISHED, when)?;
    if other
        .said
        .lock()
        .is_ok_and(|said| said.lines.contains(&locker::LOCKED))
    {
        return Err(format!(
            "a lock program that Bach did not start was told that it has the lock {when}"
        ));
    }
    other.kill()
}

pub fn read_anew(bach: &Path, text: &str) -> Result<(), String> {
    write_settings(text)?;
    let told = bachctl(bach, &["config", "reload"])?;
    if !told.starts_with(READ_AGAIN) {
        return Err(format!("bachctl config reload said {told:?}"));
    }
    sleep(STAYS_FOR);
    Ok(())
}

pub fn lines_of(said: &str, pid: u32) -> Vec<&str> {
    let first = format!("{}{pid}", locker::RUNS);
    said.lines()
        .skip_while(|line| *line != first)
        .skip(1)
        .take_while(|line| !line.starts_with(locker::RUNS))
        .collect()
}

pub fn keys_in<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(locker::KEY))
        .filter(|key| !key.starts_with(TRIED))
        .collect()
}

#[derive(Clone, Copy)]
enum Began {
    WithNoKeyDown,
    WithTheLockKey,
}

fn since<'a, 'b>(began: Began, keys: &'b [&'a str]) -> &'b [&'a str] {
    match began {
        Began::WithNoKeyDown => keys,
        Began::WithTheLockKey => without_what_was_held(keys),
    }
}

fn without_what_was_held<'a, 'b>(keys: &'b [&'a str]) -> &'b [&'a str] {
    let [held @ .., _] = LOCK_KEY;
    let let_go = chord(&held).split_off(held.len());
    let last = |count: usize| let_go.iter().skip(let_go.len() - count);
    (0..=let_go.len())
        .rev()
        .filter_map(|count| Some((count, keys.split_at_checked(count)?)))
        .find(|(count, (before, _))| before.iter().eq(last(*count)))
        .map_or(keys, |(_, (_, after))| after)
}

pub fn said() -> Result<String, String> {
    let path = Path::new(FOLDER).join(locker::SAID);
    fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

pub fn hears_keys(pid: u32) -> bool {
    let tried = format!("{}{TRIED}{}", locker::KEY, locker::UP);
    said().is_ok_and(|said| lines_of(&said, pid).contains(&tried.as_str()))
}

fn hears_what_is_typed(pid: u32, keyboard: &mut Keyboard) -> Result<(), String> {
    keyboard.press(&A_LETTER)?;
    hears(pid, &chord(&A_LETTER), Began::WithNoKeyDown)
}

fn the_mouse_changes_hands(bach: &Path, pid: u32) -> Result<(), String> {
    let plain = with_the_test_program()?;
    read_anew(bach, &format!("{plain}{LEFT_HANDED}"))?;
    let mut mouse = Mouse::plugged()?;
    hears_buttons(
        pid,
        &mut mouse,
        &[RIGHT],
        "with a left-handed mouse in the settings",
    )?;
    read_anew(bach, &plain)?;
    hears_buttons(
        pid,
        &mut mouse,
        &[LEFT],
        "after the `mouse` block was taken out of the settings",
    )
}

fn a_pen_counts_as_a_mouse(pid: u32) -> Result<(), String> {
    let mut pen = Mouse::as_a_pen()?;
    let when = "after a pen tapped and its lower button was pressed";
    hears_buttons(pid, &mut pen, &[LEFT, RIGHT], when)
}

fn a_button_of_a_tablet_presses_its_key(bach: &Path, pid: u32) -> Result<(), String> {
    read_anew(bach, &format!("{}{TABLET}", with_the_test_program()?))?;
    let wanted = chord(&KEY_OF_THE_BUTTON);
    let heard = || {
        said().is_ok_and(|said| {
            let keys = keys_in(&lines_of(&said, pid));
            keys.iter().rev().take(wanted.len()).eq(wanted.iter().rev())
        })
    };
    let or = "the lock program did not hear the key of a tablet's first button";
    Mouse::as_the_buttons_of_a_tablet()?.clicks_until(heard, or)
}

fn hears_buttons(pid: u32, mouse: &mut Mouse, buttons: &[&str], when: &str) -> Result<(), String> {
    let moves = |button: &&str| {
        [locker::DOWN, locker::UP].map(|moved| format!("{}{button}{moved}", locker::BUTTON))
    };
    let wanted: Vec<String> = buttons.iter().flat_map(moves).collect();
    let heard = || {
        said().is_ok_and(|said| {
            let mut lines = lines_of(&said, pid);
            lines.retain(|line| line.starts_with(locker::BUTTON));
            let last = lines.iter().rev().take(wanted.len());
            last.eq(wanted.iter().rev())
        })
    };
    let or = format!("{when} the lock program did not hear {buttons:?}");
    mouse.clicks_until(heard, &or)
}

pub fn hears_only(pid: u32, wanted: &[String]) -> Result<(), String> {
    hears(pid, wanted, Began::WithNoKeyDown)
}

fn hears(pid: u32, wanted: &[String], began: Began) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let said = said()?;
        let heard = keys_in(&lines_of(&said, pid));
        if since(began, &heard) == wanted {
            return Ok(());
        }
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "the lock program that Bach started heard the keys {heard:?} and not {wanted:?}"
            ));
        }
        sleep(POLL);
    }
}

fn no_program_heard_the_return() -> Result<(), String> {
    let said = said()?;
    let lines: Vec<&str> = said.lines().collect();
    if keys_in(&lines).iter().any(|key| key.starts_with(RETURN)) {
        return Err("a lock program heard the Return of the emergency key".to_string());
    }
    Ok(())
}

fn locked_by_the_key(bach: &Path, keyboard: &mut Keyboard) -> Result<u32, String> {
    keyboard.press(&LOCK_KEY)?;
    let when = "the lock key was pressed";
    let locker = held(bach, None, RESTARTS, when)?;
    let shown = lock_shown(bach, HELD, 2, locker::PICTURES, &[], when)?;
    let when = "the lock key was pressed at the lock";
    let began = Began::WithTheLockKey;
    hears_all_but_the_last(bach, locker, keyboard, (&LOCK_KEY, began), when)?;
    lock_shown(bach, HELD, 2, locker::PICTURES, &shown, when)?;
    Ok(locker)
}

fn hears_all_but_the_last(
    bach: &Path,
    pid: u32,
    keyboard: &mut Keyboard,
    (keys, began): (&[&str; 4], Began),
    when: &str,
) -> Result<(), String> {
    let [first, second, third, _] = keys;
    keyboard.press(keys)?;
    keyboard.press(&A_LETTER)?;
    let mut wanted = chord(&[first, second, third]);
    wanted.extend(chord(&A_LETTER));
    hears(pid, &wanted, began)?;
    still_held(bach, pid, when)
}

pub fn never_two_at_once() -> Result<(), String> {
    let said = said()?;
    match said
        .lines()
        .find_map(|line| line.strip_prefix(locker::BESIDE))
    {
        Some(before) => Err(format!(
            "the lock program {before} still ran when the next one was started"
        )),
        None => Ok(()),
    }
}

fn recorded(words: &str) -> Result<usize, String> {
    let recording = fs::read_to_string(BLACK_BOX)
        .map_err(|e| format!("cannot read the black box {BLACK_BOX}: {e}"))?;
    Ok(recording.matches(words).count())
}

fn recorded_since(before: usize, words: &str, when: &str) -> Result<(), String> {
    let started = Instant::now();
    while recorded(words)? <= before {
        if started.elapsed() > HEARD_WITHIN {
            return Err(format!(
                "{when}: Bach did not record {words:?} within {} s",
                HEARD_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
    Ok(())
}

pub fn unlocks() -> Result<(), String> {
    let asked = Path::new(FOLDER).join(locker::ASKED);
    let whole = asked.with_extension("whole");
    fs::write(&whole, locker::UNLOCK)
        .and_then(|()| fs::rename(&whole, &asked))
        .map_err(|e| format!("cannot ask the lock program to unlock: {e}"))
}

fn layouts_are_told(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let two = serde_json::json!([
        {"layout": "us", "variant": null, "name": "English (US)"},
        {"layout": "ru", "variant": null, "name": "Russian"},
    ]);
    for active in [1, 0] {
        keyboard.press(&CHANGES_LAYOUT)?;
        let wanted = serde_json::json!({"layouts": two, "active": active});
        let started = Instant::now();
        loop {
            let told = state_told(bach)?;
            if told.get("keyboard") == Some(&wanted) {
                break;
            }
            if started.elapsed() > HEARD_WITHIN {
                return Err(format!(
                    "Alt+Shift changed the keyboard layout, and `bachctl state` should tell {wanted}: {:?}",
                    told.get("keyboard")
                ));
            }
            sleep(POLL);
        }
    }
    say("vm-guest: `bachctl state` told each change of the keyboard layout");
    Ok(())
}

pub fn opened(bach: &Path, wanted: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let told = status(bach)?;
        let line = lock_line(&told).unwrap_or_default();
        if line.starts_with(wanted) && drew(&told).iter().all(|screen| !screen.shows_lock) {
            return window_drawn(bach);
        }
        if started.elapsed() > HELD_WITHIN {
            return Err(format!(
                "the session was not open again within {} s after its lock program unlocked it: {line:?}",
                HELD_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

pub fn gone(pid: u32) -> Result<(), String> {
    let path = format!("/proc/{pid}");
    let started = Instant::now();
    while Path::new(&path).exists() {
        if started.elapsed() > GONE_WITHIN {
            return Err(format!(
                "the lock program {pid} still ran {} s after Bach had stopped",
                GONE_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
    Ok(())
}

fn other_modes(bach: &Path, before: Vec<Drew>) -> Result<Vec<Drew>, String> {
    let trial = ["output", "1", "mode", COMMANDED_MODE];
    let mut shown = before;
    for (words, runs) in [
        (trial.as_slice(), [OWN_MODE, COMMANDED_MODE]),
        (&["revert"], [OWN_MODE, OWN_MODE]),
    ] {
        bachctl(bach, words)?;
        let started = Instant::now();
        loop {
            let mut modes = modes_running(&read_state()?);
            modes.sort_unstable();
            if modes == runs {
                break;
            }
            if started.elapsed() > SETTLE {
                return Err(format!(
                    "the screens run in {modes:?} and not in {runs:?} after `bachctl {}` at the lock",
                    words.join(" ")
                ));
            }
            sleep(POLL);
        }
        let when = "a lit screen got another mode while the session is locked";
        shown = lock_shown(bach, HELD, 2, locker::PICTURES, &shown, when)?;
    }
    Ok(shown)
}

fn emergency(
    bach: &Path,
    keyboard: &mut Keyboard,
    running: u32,
    before: &[Drew],
) -> Result<(u32, Vec<Drew>), String> {
    freeze(running)?;
    keyboard.press(&EMERGENCY)?;
    let when = "the emergency key was pressed at the lock";
    let next = held(bach, Some(running), RESTARTS - 1, when)?;
    let shown = lock_shown(bach, HELD, 2, locker::PICTURES, before, when)?;
    no_program_heard_the_return()?;
    never_two_at_once()?;
    Ok((next, shown))
}

fn given_up(bach: &Path, keyboard: &mut Keyboard, before: &[Drew]) -> Result<Vec<Drew>, String> {
    let when = "no restart of the lock program is left";
    let shown = lock_shown(bach, GAVE_UP, 2, 0, before, when)?;
    another_is_refused("after Bach gave up on its lock program")?;
    keyboard.press(&EMERGENCY)?;
    sleep(STAYS_FOR);
    lock_shown(
        bach,
        GAVE_UP,
        2,
        0,
        &shown,
        "the emergency key was pressed after Bach gave up on its lock program",
    )
}

fn stays_locked_while_away(bach: &Path, running: u32) -> Result<(), String> {
    let when = "the right password came while another console was shown";
    let home = active_vt()?;
    switch(home.saturating_add(1))?;
    let void = seat_given_up(bach)
        .and_then(|()| unlocks())
        .and_then(|()| recorded_since(0, VOID, when));
    switch(home)?;
    void?;
    lock_shown(bach, HELD, 2, locker::PICTURES, &[], when)?;
    still_held(bach, running, when)
}

pub fn seat_given_up(bach: &Path) -> Result<(), String> {
    seat_is(
        bach,
        false,
        "Bach did not say that another console is shown",
    )
}

pub fn seat_taken_back(bach: &Path) -> Result<(), String> {
    seat_is(
        bach,
        true,
        "Bach did not say that its console is shown again",
    )
}

fn to_console(number: u32) -> Result<[String; 3], String> {
    let key = match number {
        1..=10 => number + 58,
        11..=12 => number + 76,
        _ => return Err(format!("no key leads to the text console {number}")),
    };
    Ok([CTRL, ALT, &key.to_string()].map(str::to_string))
}

struct Consoles {
    home: u32,
    other: u32,
    keys: [String; 3],
    keyboard: Keyboard,
}

impl Consoles {
    fn chord(&self) -> Vec<String> {
        chord(&self.keys.each_ref().map(String::as_str))
    }

    fn found() -> Result<Consoles, String> {
        let home = active_vt()?;
        let other = home.saturating_add(1);
        Ok(Consoles {
            home,
            other,
            keys: to_console(other)?,
            keyboard: Keyboard::plugged()?,
        })
    }

    fn are_reached(&mut self, bach: &Path, when: &str) -> Result<(), String> {
        let keys = self.keys.each_ref().map(String::as_str);
        let there = || Ok(active_vt()? == self.other);
        let reached = self
            .keyboard
            .press_until(&keys, PRESSED_AGAIN_AFTER, there)
            .map_err(|_| format!("{when}: the keys for another console led nowhere"))
            .and_then(|()| seat_given_up(bach));
        switch(self.home)?;
        reached?;
        seat_taken_back(bach)
    }

    fn are_closed(&mut self, bach: &Path, when: &str) -> Result<(), String> {
        let keys = self.keys.each_ref().map(String::as_str);
        self.keyboard.press(&keys)?;
        sleep(STAYS_FOR);
        let shown = active_vt()?;
        if shown != self.home {
            switch(self.home)?;
            return Err(format!(
                "{when}: the keys for another console led to console {shown}, although the `lock` block closes the consoles"
            ));
        }
        seat_taken_back(bach)
    }
}

fn seat_is(bach: &Path, ours: bool, or: &str) -> Result<(), String> {
    let started = Instant::now();
    while status(bach)?.lines().any(|line| line == SEAT_ACTIVE) != ours {
        if started.elapsed() > SETTLE {
            return Err(or.to_string());
        }
        sleep(POLL);
    }
    Ok(())
}

fn lives(bach: &Path, child: &mut Child, last: &mut Option<u32>) -> Result<(), String> {
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, READY)?;
    locks(bach)?;
    let when = "`bachctl lock` asked for the lock";
    let first = held(bach, None, RESTARTS, when)?;
    let shown = lock_shown(bach, HELD, 2, locker::PICTURES, &[], when)?;
    app.answered(when)?;
    let shown = other_modes(bach, shown)?;
    let mut keyboard = Keyboard::heard_by(|| hears_keys(first))?;
    hears_what_is_typed(first, &mut keyboard)?;
    the_mouse_changes_hands(bach, first)?;
    a_pen_counts_as_a_mouse(first)?;
    a_button_of_a_tablet_presses_its_key(bach, first)?;
    another_is_refused("while the lock program that Bach started holds the lock")?;
    read_anew(bach, NO_LOCK)?;
    another_is_refused("after the `lock` block was taken out of the settings")?;
    let when = "the `lock` block was taken out of the settings";
    still_held(bach, first, when)?;
    read_anew(bach, &with_the_test_program()?)?;
    let shown = lock_shown(bach, HELD, 2, locker::PICTURES, &shown, when)?;
    let (second, shown) = emergency(bach, &mut keyboard, first, &shown)?;
    send(second, "KILL")?;
    let when = "the lock program was killed";
    let third = held(bach, Some(second), 0, when)?;
    let shown = lock_shown(bach, HELD, 2, locker::PICTURES, &shown, when)?;
    app.answered(when)?;
    let when = "the emergency key was pressed while no restart was left";
    let pressed = (&EMERGENCY, Began::WithNoKeyDown);
    hears_all_but_the_last(bach, third, &mut keyboard, pressed, when)?;
    send(third, "KILL")?;
    let shown = given_up(bach, &mut keyboard, &shown)?;
    answered_with("lock take", &bachctl(bach, &["lock", "take"])?, TAKEN)?;
    let when = "`bachctl lock take` asked for the lock program anew";
    let fourth = held(bach, Some(third), RESTARTS, when)?;
    lock_shown(bach, HELD, 2, locker::PICTURES, &shown, when)?;
    unlocks()?;
    opened(bach, READY)?;
    gone(fourth)?;
    app.answered("the lock program opened the session")?;
    keys_are_told_on_the_screen(&mut keyboard)?;
    layouts_are_told(bach, &mut keyboard)?;
    refused(bach, &["lock", "take"], NOT_LOCKED)?;
    let fifth = locked_by_the_key(bach, &mut keyboard)?;
    drop(keyboard);
    stays_locked_while_away(bach, fifth)?;
    *last = Some(fifth);
    never_two_at_once()?;
    say(
        "vm-guest: Bach locked the session, started its lock program again after each end, gave up when no restart was left, and only the right password opened it",
    );
    app.stop()
}

fn kept(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, true), (2, false)])?;
    forget_layouts()?;
    write_settings(&with_the_test_program()?)?;
    let mut last = None;
    let run = session(bach, KEPT_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        lives(bach, child, &mut last)
    });
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(misrecorded(&recording, &RECORDED)),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        problems.extend(last.and_then(|pid| gone(pid).err()));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

fn missing(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(&settings_of(&format!(
        "    program \"{NO_PROGRAM}\"\n    contract \"{}\"\n    restarts 1\n{CONSOLES_CLOSED}",
        guarded::CONTRACT
    )))?;
    let run = session(bach, MISSING_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        let mut app = App::start(child)?;
        app.window_answered()?;
        window_drawn(bach)?;
        let mut consoles = Consoles::found()?;
        consoles.are_reached(bach, "the session is open")?;
        locks(bach)?;
        let when = "the lock program of the settings is not there";
        let shown = lock_shown(bach, GAVE_UP, 1, 0, &[], when)?;
        consoles.are_closed(bach, when)?;
        another_is_refused(when)?;
        let starts = recorded(STARTS)?;
        answered_with("lock take", &bachctl(bach, &["lock", "take"])?, TAKEN)?;
        let when = "`bachctl lock take` asked for a lock program that is not there";
        recorded_since(starts, STARTS, when)?;
        let shown = lock_shown(bach, GAVE_UP, 1, 0, &shown, when)?;
        read_anew(bach, &with_the_consoles_closed()?)?;
        let shown = lock_shown(
            bach,
            GAVE_UP,
            1,
            0,
            &shown,
            "the settings name one that is there",
        )?;
        answered_with("lock take", &bachctl(bach, &["lock", "take"])?, TAKEN)?;
        let when = "`bachctl lock take` started a lock program that is there";
        let first = held(bach, None, RESTARTS, when)?;
        lock_shown(bach, HELD, 1, locker::PICTURES, &shown, when)?;
        read_anew(bach, &with_the_test_program()?)?;
        let when = "the settings lost the line about the consoles at the lock";
        consoles.are_closed(bach, when)?;
        hears_only(first, &consoles.chord())?;
        unlocks()?;
        opened(bach, READY)?;
        locks(bach)?;
        let when = "the session was locked with a block that says nothing of the consoles";
        let second = held(bach, Some(first), RESTARTS, when)?;
        consoles.are_reached(bach, when)?;
        still_held(bach, second, when)?;
        unlocks()?;
        opened(bach, READY)?;
        read_anew(bach, NO_LOCK)?;
        refused(bach, &["lock"], NO_BLOCK)?;
        app.answered("Bach has no lock program any more")?;
        app.stop()
    });
    Ok(ended(run, "a stop signal"))
}

pub fn taken_by_hand(bach: &Path) -> Result<Child, String> {
    let bachctl = bach.with_file_name("bachctl");
    Command::new(&bachctl)
        .args(["lock", "take"])
        .args(the_test_program()?)
        .env_clear()
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", bachctl.display()))
}

fn held_by(program: &Child) -> String {
    format!("{HELD_BY_HAND}, process {}", program.id())
}

pub fn killed(program: &mut Child, when: &str) -> Result<(), String> {
    match ended_within(program, GONE_WITHIN)? {
        Some(ended) if ended.signal() == Some(KILLED) => Ok(()),
        Some(ended) => Err(format!(
            "{when}: that program ended {ended}, not by the signal {KILLED}"
        )),
        None => Err(format!("{when}: that program still ran")),
    }
}

pub fn ended_with(program: &mut Child, code: i32, when: &str) -> Result<(), String> {
    match ended_within(program, HELD_WITHIN)? {
        Some(ended) if ended.code() == Some(code) => Ok(()),
        Some(ended) => Err(format!(
            "{when}: `bachctl lock take` with a program ended {ended}, not with code {code}"
        )),
        None => Err(format!(
            "{when}: `bachctl lock take` with a program did not end"
        )),
    }
}

fn ended_within(program: &mut Child, longest: Duration) -> Result<Option<ExitStatus>, String> {
    let until = Instant::now() + longest;
    loop {
        let ended = program
            .try_wait()
            .map_err(|e| format!("cannot look after a lock program run by hand: {e}"))?;
        if ended.is_some() {
            return Ok(ended);
        }
        if Instant::now() >= until {
            let _ = program.kill();
            let _ = program.wait();
            return Ok(None);
        }
        sleep(POLL);
    }
}

fn by_hand(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(&with_the_test_program()?)?;
    let run = session(bach, BY_HAND_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        let core = child.id();
        let mut app = App::start(child)?;
        app.window_answered()?;
        let starter = starter_of(core)?;
        window_drawn(bach)?;
        opened(bach, READY)?;
        let when = "nothing was locked when a program was to take the lock";
        ended_with(&mut taken_by_hand(bach)?, 1, when)?;
        locks(bach)?;
        let when = "Bach's starter was killed at the lock";
        let first = held(bach, None, RESTARTS, "`bachctl lock` asked for the lock")?;
        send(starter, "KILL")?;
        send(first, "KILL")?;
        let shown = lock_shown(bach, GAVE_UP, 1, 0, &[], when)?;
        refused(bach, &["lock", "take"], NO_STARTER)?;
        let when = "a program run by hand took the lock without Bach's starter";
        let mut hangs = taken_by_hand(bach)?;
        let shown = lock_shown(bach, HELD_BY_HAND, 1, locker::PICTURES, &shown, when)?;
        let when = "a lock program run by hand that stands still was replaced";
        send(hangs.id(), "STOP")?;
        let mut second = taken_by_hand(bach)?;
        let shown = lock_shown(bach, &held_by(&second), 1, locker::PICTURES, &shown, when)?;
        killed(&mut hangs, when)?;
        app.answered(when)?;
        send(second.id(), "KILL")?;
        let when = "the lock program run by hand was killed";
        killed(&mut second, when)?;
        let shown = lock_shown(bach, GAVE_UP, 1, 0, &shown, when)?;
        app.answered(when)?;
        let mut taking = taken_by_hand(bach)?;
        let when = "another program run by hand took the lock";
        lock_shown(bach, &held_by(&taking), 1, locker::PICTURES, &shown, when)?;
        unlocks()?;
        opened(bach, OPEN_WITH_NO_STARTER)?;
        ended_with(&mut taking, 0, "the program run by hand opened the session")?;
        never_two_at_once()?;
        app.answered("the lock program run by hand opened the session")?;
        say("vm-guest: with its starter gone, only a lock program run by hand opened the session");
        app.stop()
    });
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(misrecorded(&recording, &HANDED)),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

pub fn misrecorded(recording: &str, wanted: &[&str]) -> Vec<String> {
    let mut problems: Vec<String> = wanted
        .iter()
        .filter(|line| !recording.contains(**line))
        .map(|line| format!("the black box does not hold {line:?}"))
        .collect();
    if ["wayland-lock", guarded::COMMAND, FOLDER]
        .iter()
        .any(|name| recording.contains(name))
    {
        problems.push("the black box names the lock program of the settings".to_string());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: [(&str, Option<u32>, Option<usize>); 8] = [
        (
            "lock: locked by its lock program `x wayland-lock`, 2 restarts are left, process 41; its key is Ctrl+Alt+Shift+l",
            Some(41),
            Some(2),
        ),
        (
            "lock: locked by its lock program `x`, 1 restart is left, process 7; the next lock starts `y`; its key is Pause",
            Some(7),
            Some(1),
        ),
        (
            "lock: locked by Bach; its lock program `x` is started again in 1 s, no restart is left",
            None,
            Some(0),
        ),
        (
            "lock: degraded: locked by Bach; its lock program `x` failed and no restart is left: `bachctl lock take` starts it again",
            None,
            Some(0),
        ),
        (
            "lock: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with `x`",
            None,
            None,
        ),
        (
            "lock: locked by Bach's own lock, 2 restarts are left, process 9; its key is Pause",
            Some(9),
            Some(2),
        ),
        (
            "lock: degraded: locked by Bach's own lock, which stands in for `3 restarts`, 1 restart is left, process 8; `3 restarts` did not fit: it could not start",
            Some(8),
            Some(1),
        ),
        (
            "lock: degraded: locked by Bach; Bach's own lock starts in 2 s in place of `x`, no restart is left",
            None,
            Some(0),
        ),
    ];

    #[test]
    fn a_lock_program_may_hear_the_keys_let_go_that_were_held_when_it_came_but_not_the_letter() {
        let typed = ["29 down", "29 up"];
        for (heard, left) in [
            (
                &["42 up", "56 up", "29 up", "29 down", "29 up"][..],
                &typed[..],
            ),
            (&["29 up", "29 down", "29 up"], &typed),
            (&typed, &typed),
            (&["42 up", "56 up", "29 up"], &[]),
            (&["42 up"], &["42 up"]),
            (&["56 up", "42 up", "29 up"], &["56 up", "42 up", "29 up"]),
            (&[], &[]),
            (&["38 up", "42 up"], &["38 up", "42 up"]),
            (&["42 up", "38 up"], &["42 up", "38 up"]),
            (&["56 up", "29 up", "38 up"], &["38 up"]),
            (&["28 up"], &["28 up"]),
        ] {
            assert_eq!(since(Began::WithTheLockKey, heard), left, "{heard:?}");
            assert_eq!(since(Began::WithNoKeyDown, heard), heard);
        }
    }

    #[test]
    fn the_line_about_the_lock_is_found_and_read() {
        for (line, runs, restarts) in LINES {
            let status = format!("session: active\n{line}\nwindow manager: none\n");
            assert_eq!(lock_line(&status), Some(line));
            assert_eq!((process(line), left(line)), (runs, restarts), "{line}");
        }
        assert_eq!(lock_line("session: active\n"), None);
        assert!(LINES[0].0.starts_with(HELD) && LINES[3].0.starts_with(GAVE_UP));
        assert!(LINES[4].0.starts_with(READY));
        assert!(LINES[5].0.starts_with(HELD_BY_OURS) && LINES[6].0.starts_with(HELD_INSTEAD));
    }

    #[test]
    fn what_each_lock_program_heard_is_told_apart() {
        let said = "wayland-lock: process 4\nwayland-lock: key 194 down\nwayland-lock: key 194 up\nwayland-lock: key 30 down\nwayland-lock: process 41\nwayland-lock: locked\nwayland-lock: key 30 up\n";
        assert_eq!(keys_in(&lines_of(said, 4)), ["30 down"]);
        assert_eq!(
            lines_of(said, 41),
            ["wayland-lock: locked", "wayland-lock: key 30 up"]
        );
        assert!(lines_of(said, 5).is_empty());
    }

    #[test]
    fn the_settings_that_name_a_lock_program_can_be_used() {
        let text = settings_with(
            &["/bin/xtask", "wayland-lock", "--in", FOLDER],
            guarded::CONTRACT,
            2,
        );
        assert_eq!(
            text,
            "version 1\nwindow-manager none\nkeyboard {\n    layout \"us,ru\"\n    options \"grp:alt_shift_toggle\"\n}\nlock {\n    program \"/bin/xtask\" \"wayland-lock\" \"--in\" \"/run/bach-vm-lock\"\n    contract \"guarded 1\"\n    restarts 2\n}\n"
        );
    }

    #[test]
    fn a_black_box_without_the_life_of_the_lock_program_or_with_its_name_is_a_problem() {
        let whole = RECORDED.join("\n");
        assert!(misrecorded(&whole, &RECORDED).is_empty());
        assert_eq!(misrecorded("", &RECORDED).len(), RECORDED.len());
        let named = format!("{whole}\nstarting the lock program `/bin/xtask wayland-lock`");
        assert_eq!(misrecorded(&named, &RECORDED).len(), 1);
    }
}

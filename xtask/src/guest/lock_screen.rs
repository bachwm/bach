use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::guarded::{ENTER, HeldCheck, NOT_IT, PASSWORD, kept_secret, told_of_the_lock, types};
use super::keyboard::Keyboard;
use super::locked::{
    HELD_BY_OURS, LOCK_KEY, gone, held_by_ours, lock_line, locks, misrecorded, opened, settings_of,
    still_held,
};
use super::managed::rests;
use super::odd::Odd;
use super::unused::goes_dark;
use super::{
    App, BLACK_BOX, CACHE, Ending, LOCKED_BACK, LOCKED_PLUG, LOCKED_UNPLUG, NO_BUS, POLL,
    SETTINGS_HOME, Step, active_vt, ended, forget_layouts, link, lock_shown, make, plug, quiet,
    say, send, session, status, take, window_drawn, write, write_settings,
};

const NAME: &str = "bach-lock";
const FILES: [&str; 2] = ["bach-guard", NAME];
const PROGRAMS: &str = "/run/bach-vm-programs";
const ENDS_AT_ONCE: &str = "#!/bin/sh\nexit 0\n";
const RUN: u64 = 170;
const RESTARTS: usize = 2;
pub const ONE_EACH: usize = 1;
const OPEN: [&str; 2] = ["lock: open; ", "lock: degraded: open; "];
pub const READY: &str = "lock: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with Bach's own lock";
const WALLPAPER: &[u8] = include_bytes!("../../../crates/bach-lock/tests/two-colours.jpg");
const PICTURE: &str = "/run/bach-vm-wallpaper.jpg";
const PLAIN_BYTES_MOST: u64 = 20_000;
const NOT_THERE: &str = "lock: Bach's own lock says: the background /run/bach-vm-wallpaper.jpg cannot be read: No such file or directory (os error 2)";
pub const LOCKS_WITHIN: Duration = Duration::from_secs(2);
const REFUSED_FOR: Duration = Duration::from_secs(4);
const HOLDS_FOR: Duration = Duration::from_secs(3);
const OPENS_WITHIN: Duration = Duration::from_secs(12);
const MOST_GROWN: u64 = 1_024;
const RECORDED: [&str; 5] = [
    "Bach's own lock told a trouble while it prepared",
    "the session is locked: the lock key was pressed",
    "starting Bach's own lock",
    ": the session stays locked",
    "the password was right: the guard opened the session",
];

pub fn in_a_folder_of_its_own(bach: &Path, folder: &str, with: &[&str]) -> Result<PathBuf, String> {
    let folder = Path::new(folder);
    make(folder)?;
    for name in with {
        let (from, to) = (bach.with_file_name(name), folder.join(name));
        fs::copy(&from, &to)
            .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))?;
    }
    link(&bach.with_file_name("bachctl"), &folder.join("bachctl"))?;
    let core = folder.join("bach");
    write(&core, "")?;
    quiet(Command::new("mount").arg("--bind").arg(bach).arg(&core))?;
    Ok(core)
}

fn others_take_their_places() -> Result<(), String> {
    for name in FILES {
        another_takes_the_place_of(&Path::new(PROGRAMS).join(name))?;
    }
    Ok(())
}

pub fn another_takes_the_place_of(place: &Path) -> Result<(), String> {
    let other = place.with_extension("new");
    write(&other, ENDS_AT_ONCE)?;
    fs::set_permissions(&other, Permissions::from_mode(0o755))
        .and_then(|()| fs::rename(&other, place))
        .map_err(|e| format!("cannot replace {}: {e}", place.display()))
}

fn their_places_are_empty() -> Result<(), String> {
    for name in FILES {
        let place = Path::new(PROGRAMS).join(name);
        fs::remove_file(&place).map_err(|e| format!("cannot remove {}: {e}", place.display()))?;
    }
    Ok(())
}

fn wants_a_wallpaper() -> Result<(), String> {
    let look = Path::new(SETTINGS_HOME).join("bach/lock.kdl");
    fs::write(&look, format!("version 1\nbackground \"{PICTURE}\"\n"))
        .map_err(|e| format!("cannot write {}: {e}", look.display()))
}

pub fn is_locked(bach: &Path) -> bool {
    let told = status(bach).unwrap_or_default();
    lock_line(&told).is_some_and(|line| !OPEN.iter().any(|open| line.starts_with(open)))
}

fn resident(pid: u32) -> Result<u64, String> {
    let path = format!("/proc/{pid}/statm");
    let told = fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let pages = told.split(' ').nth(1).and_then(|pages| pages.parse().ok());
    pages
        .map(|pages: u64| pages * 4)
        .ok_or_else(|| format!("{path} holds {told:?}"))
}

fn holds_enter(bach: &Path, pid: u32, keyboard: &mut Keyboard) -> Result<(), String> {
    let before = resident(pid)?;
    keyboard.holds(&[ENTER])?;
    sleep(HOLDS_FOR);
    keyboard.lets_go(&[ENTER])?;
    for _ in 0..20 {
        keyboard.press(&[ENTER])?;
    }
    sleep(HOLDS_FOR);
    still_held(bach, pid, "Enter was held and pressed in an empty field")?;
    let grown = resident(pid)?.saturating_sub(before);
    if grown > MOST_GROWN {
        return Err(format!(
            "the lock screen grew by {grown} kB while Enter was held in an empty field"
        ));
    }
    Ok(())
}

pub fn opens(bach: &Path, keyboard: &mut Keyboard, ready: &str) -> Result<(), String> {
    types(keyboard, PASSWORD)?;
    comes_open(bach, ready)
}

fn comes_open(bach: &Path, ready: &str) -> Result<(), String> {
    let started = Instant::now();
    while is_locked(bach) {
        if started.elapsed() > OPENS_WITHIN {
            return Err(format!(
                "the right password did not open the session within {} s: {:?}",
                OPENS_WITHIN.as_secs(),
                lock_line(&status(bach)?)
            ));
        }
        sleep(POLL);
    }
    opened(bach, ready)
}

fn opens_after_a_ctrl_lit_the_screens(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    goes_dark(bach, "the screens were switched off at Bach's own lock")?;
    let [ctrl, ..] = LOCK_KEY;
    keyboard.holds(&[ctrl])?;
    let when = "Ctrl lit the dark screens and was let go once they showed the lock";
    lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &[], when)?;
    keyboard.lets_go(&[ctrl])?;
    opens(bach, keyboard, READY).map_err(|problem| format!("{when}: {problem}"))
}

fn lives(bach: &Path, child: &mut Child) -> Result<(), String> {
    let home = active_vt()?;
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    opened(bach, READY)?;
    told_of_the_lock(bach, NOT_THERE, "its wallpaper is not there")?;
    fs::write(PICTURE, WALLPAPER).map_err(|e| format!("cannot write {PICTURE}: {e}"))?;
    others_take_their_places()?;

    let mut keyboard = Keyboard::heard_by_pressing(&LOCK_KEY, LOCKS_WITHIN, || is_locked(bach))?;
    let when = "other files were in the places of Bach's own lock and the lock key was pressed";
    let first = held_by_ours(bach, None, RESTARTS, when)?;
    let mut shown = lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &[], when)?;
    app.answered(when)?;
    let check = HeldCheck::of(child.id(), || types(&mut keyboard, NOT_IT))?;
    let mut covers = |step: &Step| {
        take(step, home, child)?;
        let lit = step.lit.map_or(0, <[usize]>::len);
        shown = lock_shown(bach, HELD_BY_OURS, lit, ONE_EACH, &shown, step.what)?;
        Ok::<_, String>(())
    };
    covers(&LOCKED_UNPLUG)?;
    covers(&LOCKED_PLUG)?;
    check.goes_on(LOCKED_PLUG.what)?;
    covers(&LOCKED_BACK)?;
    sleep(REFUSED_FOR);
    still_held(
        bach,
        first,
        "a wrong password was typed and screens came and went",
    )?;
    holds_enter(bach, first, &mut keyboard)?;

    send(first, "KILL")?;
    let when = "the lock screen was killed";
    let second = held_by_ours(bach, Some(first), RESTARTS - 1, when)?;
    lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &shown, when)?;
    their_places_are_empty()?;
    opens(bach, &mut keyboard, READY)?;
    gone(second)?;
    app.answered("the right password opened the session")?;

    let kept = Path::new(CACHE).join(NAME).join("background");
    let started = Instant::now();
    while !fs::metadata(&kept).is_ok_and(|kept| kept.len() > PLAIN_BYTES_MOST) {
        if started.elapsed() > OPENS_WITHIN {
            return Err(format!("the wallpaper is not in {}", kept.display()));
        }
        sleep(POLL);
    }
    locks(bach)?;
    let when = "the session was locked again, with a wallpaper";
    let third = held_by_ours(bach, None, RESTARTS, when)?;
    lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &[], when)?;
    rests(bach)?;
    opens_after_a_ctrl_lit_the_screens(bach, &mut keyboard)?;
    gone(third)?;
    app.answered(when)?;

    locks(bach)?;
    let when = "the session was locked for keyboards with odd names";
    let fourth = held_by_ours(bach, None, RESTARTS, when)?;
    let shown = lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &[], when)?;
    rests(bach)?;
    let mut odd = Odd::plugged(child.id())?;
    still_held(bach, fourth, "keyboards with odd names were plugged in")?;
    lock_shown(bach, HELD_BY_OURS, 2, ONE_EACH, &shown, when)?;
    odd.type_together(PASSWORD)?;
    still_held(bach, fourth, "the password was typed without Enter")?;
    odd.enter()?;
    comes_open(bach, READY)?;
    drop(odd);
    gone(fourth)?;
    app.answered("keyboards with odd names opened the session")?;
    say(
        "vm-guest: Bach's own lock covered screens that came and went, came back after it was killed, ran also after its files were gone, stood through keyboards with odd names, and only the right password opened it",
    );
    app.stop()
}

pub fn lock_screen(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, false), (1, true), (2, true)])?;
    forget_layouts()?;
    write_settings(&settings_of(&format!("    restarts {RESTARTS}\n")))?;
    wants_a_wallpaper()?;
    let bach = &in_a_folder_of_its_own(bach, PROGRAMS, &FILES)?;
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
                if [NAME, PICTURE].iter().any(|name| recording.contains(name)) {
                    problems.push("the black box names the lock screen or its picture".to_string());
                }
            }
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
        problems.extend(kept_secret(&run.printed));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

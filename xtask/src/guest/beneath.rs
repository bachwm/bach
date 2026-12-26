use std::fs::{self, File};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::io::ioctl_fionread;

use super::guarded::{kept_secret, knows_one_password};
use super::keyboard::Keyboard;
use super::lock_screen::{LOCKS_WITHIN, is_locked, opens};
use super::locked::{LOCK_KEY, held_by_ours, locks, settings_of, still_held};
use super::{
    App, BLACK_BOX, Ending, NO_BUS, POLL, RUNTIME, Session, active_vt, ended, enough, exited,
    frozen, how_bach_starts, left_by_a_crash, quiet, say, send, session_of, starting, status,
    window_drawn, write, write_settings,
};

const RUN: u64 = 90;
const RESTARTS: usize = 2;
const READY: &str = "lock: open; 5 minutes without use, Ctrl+Alt+Shift+l or `bachctl lock` locks it with Bach's own lock";
pub const NOT_ITS_OWN: i32 = 0o400 | 0o4000;
const LOUD: [&str; 3] = ["echo", "isig", "brkint"];
const KEYBOARD_MODE: &str = "import array, fcntl, os, sys; mode = array.array('i', [0]); fcntl.ioctl(os.open(sys.argv[1], os.O_RDWR | os.O_NOCTTY), 0x4B44, mode); print(mode[0])";
const TAKES_NO_KEYS: &str = "4";
pub const GIVES_THE_KEYS_BACK: [&str; 3] = ["56", "99", "19"];
const CTRL: &str = "29";
const C: &str = "46";
const WITH_CTRL: [&str; 4] = [C, "44", "43", "101"];
const ENDS: [&str; 2] = ["INT", "QUIT"];
const STOPS: [&str; 3] = ["TSTP", "TTIN", "TTOU"];
const WITHIN: Duration = Duration::from_secs(3);
const KEY_LOG: &str = "WAYLAND_DEBUG";
const NO_KEY_LOG: &str = "WAYLAND_DEBUG would write each key into the log";
const OF_THE_KEY_LOG: &str = "wl_keyboard";
const CRASH_FILES: &str = "/proc/sys/kernel/core_pattern";
const CRASHED: &str = "/run/bach-vm-crashed";
const ABORTED: i32 = 6;

struct Console {
    vt: u32,
    path: String,
    held: File,
}

impl Console {
    fn loud() -> Result<Console, String> {
        let vt = active_vt()?;
        let path = format!("/dev/tty{vt}");
        let mut opens = File::options();
        let held = opens
            .read(true)
            .write(true)
            .custom_flags(NOT_ITS_OWN)
            .open(&path)
            .map_err(|e| format!("cannot open {path}: {e}"))?;
        quiet(Command::new("stty").args(["-F", &path, "sane", "-icanon"]))?;
        let console = Console { vt, path, held };
        match loud_settings(&console.path)?.as_slice() {
            all if all == LOUD => Ok(console),
            some => Err(format!("{} has only {some:?} of {LOUD:?}", console.path)),
        }
    }

    fn takes_keys(&self) -> Result<bool, String> {
        let told = Command::new("python3")
            .args(["-c", KEYBOARD_MODE, &self.path])
            .output()
            .map_err(|e| format!("cannot start python3: {e}"))?;
        match String::from_utf8_lossy(&told.stdout).trim() {
            "" => Err("the kernel does not tell whether the console takes keys".to_string()),
            mode => Ok(mode != TAKES_NO_KEYS),
        }
    }

    fn holds_nothing(&self, when: &str) -> Result<(), String> {
        let waits =
            || ioctl_fionread(&self.held).map_err(|e| format!("cannot ask what waits there: {e}"));
        within(
            || Ok(waits()? == 0),
            || format!("{when}: what was typed still waits on the text console beneath Bach"),
        )?;
        let screen = format!("/dev/vcs{}", self.vt);
        let shown = fs::read(&screen).map_err(|e| format!("cannot read {screen}: {e}"))?;
        match kept_secret(&String::from_utf8_lossy(&shown)) {
            Some(_) => Err(format!(
                "{when}: the text console beneath Bach shows the password"
            )),
            None => Ok(()),
        }
    }

    fn is_quiet(&self, when: &str) -> Result<(), String> {
        match loud_settings(&self.path)?.as_slice() {
            [] => Ok(()),
            loud => Err(format!(
                "{when}: the text console beneath Bach still has {loud:?} on"
            )),
        }
    }
}

pub fn loud_settings(console: &str) -> Result<Vec<&'static str>, String> {
    let told = Command::new("stty")
        .args(["-F", console, "-a"])
        .output()
        .map_err(|e| format!("cannot start stty: {e}"))?;
    let told = String::from_utf8_lossy(&told.stdout).into_owned();
    let words: Vec<&str> = told.split_whitespace().collect();
    let is_on = |name: &&str| words.contains(name);
    let is_off = |name: &&str| words.contains(&format!("-{name}").as_str());
    match LOUD.iter().find(|name| is_on(name) == is_off(name)) {
        Some(name) => Err(format!("stty does not tell whether {name} is on: {told:?}")),
        None => Ok(LOUD.into_iter().filter(is_on).collect()),
    }
}

fn within(is: impl Fn() -> Result<bool, String>, or: impl Fn() -> String) -> Result<(), String> {
    let started = Instant::now();
    while !is()? {
        if started.elapsed() > WITHIN {
            return Err(or());
        }
        sleep(POLL);
    }
    Ok(())
}

fn on_the_console(bach: &Path, console: &Console, seconds: u64) -> Result<Command, String> {
    let plain = how_bach_starts(bach, &[], seconds, NO_BUS);
    let mut command = Command::new("setsid");
    command
        .arg("--ctty")
        .arg(plain.get_program())
        .args(plain.get_args());
    for (name, value) in plain.get_envs() {
        if let Some(value) = value {
            command.env(name, value);
        }
    }
    let input = console.held.try_clone();
    let input = input.map_err(|e| format!("cannot hand {} on: {e}", console.path))?;
    command.env(KEY_LOG, "1").stdin(input);
    Ok(command)
}

fn lives(bach: &Path, child: &mut Child, console: &Console) -> Result<(), String> {
    let core = child.id();
    let mut app = App::start(child)?;
    app.window_answered()?;
    window_drawn(bach)?;
    console.is_quiet("the session is open")?;
    let mut keyboard = Keyboard::heard_by_pressing(&LOCK_KEY, LOCKS_WITHIN, || is_locked(bach))?;
    let locker = held_by_ours(bach, None, RESTARTS, "the lock key was pressed")?;
    keyboard.press(&GIVES_THE_KEYS_BACK)?;
    within(
        || console.takes_keys(),
        || "Alt+SysRq+R did not give the keys back to the text console".to_string(),
    )?;
    for key in WITH_CTRL {
        keyboard.press(&[CTRL, key])?;
    }
    for name in ENDS {
        send(core, name)?;
    }
    sleep(WITHIN);
    let when = "the Ctrl keys of the text console were pressed and INT and QUIT were sent";
    if exited(child)? {
        return Err(format!("{when}: Bach ended at the lock"));
    }
    still_held(bach, locker, when)?;
    console.is_quiet(when)?;
    app.answered(when)?;
    opens(bach, &mut keyboard, READY)?;
    console.holds_nothing("the password was typed at the lock")?;
    keyboard.press(&[CTRL, C])?;
    sleep(WITHIN);
    status(bach)?;
    app.answered("Ctrl+C was pressed in the open session")?;
    say(
        "vm-guest: the text console beneath Bach took the keys, and showed, kept and signalled nothing",
    );
    app.stop()
}

fn typed_nowhere(bach: &Path) -> Result<Vec<String>, String> {
    let console = Console::loud()?;
    let ending = Ending::Signal("INT");
    let seconds = starting::lifetime(RUN, &ending);
    let command = on_the_console(bach, &console, seconds)?;
    let run = session_of(command, seconds, ending, |child| {
        lives(bach, child, &console)
    });
    let mut problems = Vec::new();
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        problems.extend(kept_secret(&run.printed));
        if !run.printed.contains(NO_KEY_LOG) {
            problems.push(format!("Bach did not say that it leaves {KEY_LOG} out"));
        }
        if run.printed.contains(OF_THE_KEY_LOG) {
            problems.push("Bach wrote each key into its log".to_string());
        }
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => problems.extend(kept_secret(&recording)),
            Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

fn a_crash_leaves_a_file() -> Result<(), String> {
    write(
        Path::new(CRASH_FILES),
        &format!("|/usr/bin/touch {CRASHED}"),
    )?;
    let mut other = Command::new("sleep")
        .arg("60")
        .spawn()
        .map_err(|e| format!("cannot start sleep: {e}"))?;
    send(other.id(), "ABRT")?;
    other
        .wait()
        .map_err(|e| format!("cannot wait for sleep: {e}"))?;
    within(
        || Ok(Path::new(CRASHED).exists()),
        || "the crash of another program left no memory file".to_string(),
    )?;
    fs::remove_file(CRASHED).map_err(|e| format!("cannot remove {CRASHED}: {e}"))
}

fn sockets_are_taken_away() -> Result<(), String> {
    let entries = fs::read_dir(RUNTIME).map_err(|e| format!("cannot list {RUNTIME}: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("wayland-") || name.starts_with("bach-") {
            let path = entry.path();
            fs::remove_file(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn crashed(run: Result<Session, String>) -> Vec<String> {
    let run = match run {
        Ok(run) => run,
        Err(problem) => return vec![problem],
    };
    if let Some(problem) = run.problem {
        return vec![problem];
    }
    match run.status {
        Ok(status) if status.signal() == Some(ABORTED) => Vec::new(),
        Ok(status) => vec![format!("a crash of the locked Bach ended it with {status}")],
        Err(problem) => vec![problem],
    }
}

fn goes_on(bach: &Path, child: &mut Child) -> Result<(), String> {
    App::start(child)?.window_answered()?;
    locks(bach)?;
    let locker = held_by_ours(bach, None, RESTARTS, "Bach locked before its crash")?;
    for name in STOPS {
        send(child.id(), name)?;
    }
    sleep(WITHIN);
    if frozen(child.id()) {
        return Err("TSTP, TTIN and TTOU were sent: Bach stands still at the lock".to_string());
    }
    still_held(bach, locker, "TSTP, TTIN and TTOU were sent")
}

fn no_file_of_a_crash(bach: &Path) -> Result<Vec<String>, String> {
    let usual = fs::read_to_string(CRASH_FILES);
    let usual = usual.map_err(|e| format!("cannot read {CRASH_FILES}: {e}"))?;
    a_crash_leaves_a_file()?;
    let ending = Ending::Signal("ABRT");
    let seconds = starting::lifetime(RUN, &ending);
    let mut command = how_bach_starts(bach, &[], seconds, NO_BUS);
    command.process_group(0);
    let run = session_of(command, seconds, ending, |child| goes_on(bach, child));
    let mut problems = crashed(run);
    sleep(WITHIN);
    if Path::new(CRASHED).exists() {
        problems.push("a Bach that crashed while it was locked left a memory file".to_string());
    }
    if problems.is_empty() {
        say(
            "vm-guest: a locked Bach went on after TSTP, TTIN and TTOU, and left no memory file when it crashed",
        );
    }
    write(Path::new(CRASH_FILES), usual.trim_end())?;
    sockets_are_taken_away()?;
    problems.extend(left_by_a_crash());
    Ok(problems)
}

pub fn beneath(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    knows_one_password()?;
    write_settings(&settings_of(&format!("    restarts {RESTARTS}\n")))?;
    let mut problems = typed_nowhere(bach)?;
    enough(first_problem, &problems)?;
    problems.extend(no_file_of_a_crash(bach)?);
    Ok(problems)
}

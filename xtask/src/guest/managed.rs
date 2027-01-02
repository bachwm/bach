use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

pub mod looks;
mod main_screen;
mod volume;

use super::delayed::keys_are_told_on_the_screen;
use super::keyboard::Keyboard;
use super::lock_screen::{another_takes_the_place_of, in_a_folder_of_its_own};
use super::{
    App, BLACK_BOX, Drew, Ending, Lock, NO_BUS, POLL, RUNTIME, SETTLE, SOCKET, answered_with,
    bachctl, drew, ended, finish, forget_layouts, freeze, lines_of, plug, say, send, session,
    whole, write_settings, x11,
};
use crate::locker;
use crate::mover::{ASK, SEEN};
use crate::wm;
use crate::wm::Round;

const MANAGED_RUN: u64 = 60;
const UNMANAGED: &str = "version 1\nwindow-manager none\n";
const IN_CONTROL: &str = "window manager: in control";
const GAVE_UP: &str = "window manager: degraded: given up after 5 failures";
const IN_CONTROL_WITHIN: Duration = Duration::from_secs(12);
const GIVEN_UP_WITHIN: Duration = Duration::from_secs(20);
const SETTINGS_READ_WITHIN: Duration = Duration::from_secs(5);
const BREAKS: &str = "--break-after";
const REPORTED: &str = "/run/bach-vm-wm-told";
const PAUSES: [&str; 3] = [
    "the window manager is started again in 1 s",
    "the window manager is started again in 2 s",
    "the window manager is started again in 4 s",
];
const PAUSED_AT_LEAST: Duration = Duration::from_secs(7);
const BROKE: &str = "the window manager broke a rule of the protocol";
const RESTART_ASKED: &str = "`bachctl wm restart` asked for the window manager anew";
const GIVE_UP_AFTER: usize = 5;
const BUSY_RUN: u64 = 60;
const HOLD_MS: &str = "300";
const WHOLE_SCREEN: (u32, u32) = (1024, 768);
const ASKS_AT_REST: usize = 3;
const ANSWERED_AT_REST_WITHIN: Duration = Duration::from_secs(2);
const SEEN_WITHIN: Duration = Duration::from_secs(15);
const RESTARTS_RUN: u64 = 400;
const ANSWERED_EVERY: usize = 100;
const QUICK_POLL: Duration = Duration::from_millis(10);
const GROWN_AT_MOST_KB: u64 = 1_024;
const REAPED_WITHIN: Duration = Duration::from_secs(2);
const GONE: i32 = 3;
const LISTENER: &str = "--listener";
const PARTS: [&str; 2] = ["--starter", LISTENER];
const LATE: &str = "the window manager did not finish a round within 1 s and is let go";
const HALF_OF_A_SCREEN: (u32, u32) = (512, 768);
const ROOM_OF_A_SCREEN: (u32, u32) = (1024, 768);
const ONE_SCREEN: &str = "1024x768+0+0";
const PROBE_WINDOW: &str = "1x1";
const PROCESS: &str = "process: ";
const STARTS: usize = 5;
const BEFORE_TAKEN: usize = 3;
const TAKEN: &str = "window manager: taken over by hand";
const TAKEN_KILLED: i32 = 128 + 9;
const ENDED_WITHIN: Duration = Duration::from_secs(5);
const RESTARTED: &str = "the running window manager is ended and a new one is started\n";
const BACH_WM: &str = "bach-wm";
const NOTHING_NAMED: &str = "version 1\n";
const UPDATED: &str = "/run/bach-vm-updated";
const BACH_WM_RUN: u64 = 85;
const FROZEN_ENDS_WITHIN: Duration = Duration::from_secs(10);
const BACH_WM_TILES: [(u32, u32); 2] = [(496, 744), (495, 744)];
const BAR: u32 = 24;
const BACH_WM_TILES_UNDER_A_BAR: [(u32, u32); 2] = [(496, 744 - BAR), (495, 744 - BAR)];
const SETTLED: Duration = Duration::from_secs(1);
const RESTS_FOR: Duration = Duration::from_secs(2);
const DRAWN_AT_REST: u64 = 2;
const DRAWN_AGAIN_WITHIN: Duration = Duration::from_secs(5);
const MOVES_FOR: Duration = Duration::from_secs(2);
const DRAWN_WHILE_MOVING: u64 = 20;
const MOST_OF_A_SCREEN: f64 = 25.0;
const RESTART_KEYS: [&str; 4] = ["29", "56", "42", "19"];
const RESTART_PRESSED: &str = "Ctrl+Alt+Shift+R was pressed while the session is locked";
const RECORDED: [&str; 9] = [
    "starting the window manager",
    "the window manager took control",
    "`bachctl wm take` hands the window manager's connection to a program run by hand",
    "the window manager taken by hand took control",
    "the window manager taken by hand ended",
    "the window manager's last rounds:",
    "`bachctl wm restart` asked for the window manager anew",
    "the window manager broke a rule of the protocol",
    "the window manager failed 5 times in a row",
];

const SESSION: [(&str, Option<&str>); 5] = [
    ("XDG_SESSION_TYPE", Some("wayland")),
    ("XDG_CURRENT_DESKTOP", Some("Bach")),
    ("ELECTRON_OZONE_PLATFORM_HINT", Some("auto")),
    ("DISPLAY", Some(x11::ADDRESS)),
    (
        "BACH_SOCKET",
        Some("/run/bach-vm-runtime/bach-wayland-1.sock"),
    ),
];

pub fn managed(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    x11::put_programs()?;
    let mut problems = lives(bach)?;
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(x11::opens(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(busy(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(bach_wm(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(main_screen::takes_the_workspaces(bach)?);
    if first_problem && !problems.is_empty() {
        return Ok(problems);
    }
    problems.extend(looks::drawn(bach)?);
    Ok(problems)
}

fn bach_wm(bach: &Path) -> Result<Vec<String>, String> {
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(UNMANAGED)?;
    looks::write_wm_settings(Some(&volume::settings()))?;
    let program = bach.with_file_name(BACH_WM);
    let bach = &in_a_folder_of_its_own(bach, UPDATED, &[BACH_WM])?;
    let beside = bach.with_file_name(BACH_WM);
    let run = session(bach, BACH_WM_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        let mut one = App::start(child)?;
        one.window_answered()?;
        let mut two = App::start(child)?;
        two.window_answered()?;
        let mut apps = [&mut one, &mut two];
        both_answered(&mut apps, "both windows opened")?;
        write_settings(NOTHING_NAMED)?;
        let first = in_control(bach, None)?;
        tiled_by_bach_wm(&apps, BACH_WM_TILES)?;
        let bar = Bar::start()?;
        let under = tiled_by_bach_wm(&apps, BACH_WM_TILES_UNDER_A_BAR)?;
        another_takes_the_place_of(&beside)?;
        send(first, "KILL")?;
        let second = the_same_build_controls(bach, first)?;
        both_answered(&mut apps, "bach-wm crashed and was started again")?;
        kept(
            bach,
            second,
            &apps,
            under,
            "after bach-wm crashed under a bar and was started again",
        )?;
        bar.stop()?;
        let tiled = tiled_by_bach_wm(&apps, BACH_WM_TILES)?;
        restarted(bach)?;
        let third = the_same_build_controls(bach, second)?;
        both_answered(&mut apps, "bach-wm was restarted by hand")?;
        kept(
            bach,
            third,
            &apps,
            tiled,
            "after bach-wm was restarted by hand",
        )?;
        let mut keyboard = restart_keys_do_nothing_while_locked(bach, third)?;
        both_answered(&mut apps, RESTART_PRESSED)?;
        volume::works_while_locked(bach, &mut keyboard)?;
        both_answered(
            &mut apps,
            "a volume key was pressed while the session is locked",
        )?;
        one.stop()?;
        a_frozen_app_is_ended(two, &program)?;
        rests_until_something_changes(bach, &mut keyboard)
    });
    looks::write_wm_settings(None)?;
    Ok(ended(run, "a stop signal"))
}

fn the_same_build_controls(bach: &Path, before: u32) -> Result<u32, String> {
    let pid = in_control(bach, Some(before))
        .map_err(|why| format!("another file took the place of bach-wm: {why}"))?;
    let called = fs::read_to_string(format!("/proc/{pid}/comm"))
        .map_err(|e| format!("cannot read what bach-wm {pid} is called: {e}"))?;
    if called.trim_end() != BACH_WM {
        return Err(format!("bach-wm {pid} is called {called:?}"));
    }
    say("vm-guest: bach-wm came back although another file took its place on the disk");
    Ok(pid)
}

fn a_frozen_app_is_ended(mut app: App, bach_wm: &Path) -> Result<(), String> {
    freeze(app.child.id())?;
    looks::asks(bach_wm, &["kill"])?;
    let started = Instant::now();
    while !app.gone()? {
        if started.elapsed() >= FROZEN_ENDS_WITHIN {
            return Err(format!(
                "a frozen app was still there {} s after bach-wm was asked to kill it",
                FROZEN_ENDS_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
    app.stop()?;
    say("vm-guest: a frozen app was ended when bach-wm was asked to kill it");
    Ok(())
}

fn rests_until_something_changes(bach: &Path, keyboard: &mut Keyboard) -> Result<(), String> {
    let mut still = Mover::start(&["--still", "--asked"])?;
    rests(bach)?;
    for _ in 0..ASKS_AT_REST {
        still.is_seen()?;
    }
    say("vm-guest: a screen that rested was drawn for an app that asked when it was seen");
    let resting = rests(bach)?;
    let bar = Bar::start()?;
    draws_the_bar(bach, &resting)?;
    bar.stop()?;
    keys_are_told_on_the_screen(keyboard)?;
    draws_only_what_moves(bach)
}

pub fn rests(bach: &Path) -> Result<Vec<Drew>, String> {
    let started = Instant::now();
    let mut before = drew(&bachctl(bach, &["status"])?);
    loop {
        sleep(RESTS_FOR);
        let after = drew(&bachctl(bach, &["status"])?);
        let Some(problem) = kept_drawing(&before, &after) else {
            say("vm-guest: a screen on which nothing changed was not drawn again and again");
            return Ok(after);
        };
        if started.elapsed() >= SEEN_WITHIN {
            return Err(problem);
        }
        before = after;
    }
}

pub fn kept_drawing(before: &[Drew], after: &[Drew]) -> Option<String> {
    if after.iter().all(|screen| screen.pictures == 0) {
        return Some("bachctl status names no lit screen that shows a window".to_string());
    }
    after.iter().find_map(|screen| {
        let was = before.iter().find(|old| old.connector == screen.connector);
        let more = screen.frames.saturating_sub(was.map_or(0, |old| old.frames));
        (more > DRAWN_AT_REST).then(|| {
            format!(
                "the screen of connector {} was drawn {more} times in {} s while nothing on it changed",
                screen.connector,
                RESTS_FOR.as_secs()
            )
        })
    })
}

fn draws_the_bar(bach: &Path, resting: &[Drew]) -> Result<(), String> {
    let pictures = |drawn: &[Drew]| drawn.iter().map(|screen| screen.pictures).sum::<usize>();
    let started = Instant::now();
    loop {
        let told = bachctl(bach, &["status"])?;
        if pictures(&drew(&told)) > pictures(resting) {
            say("vm-guest: the screen that rested was drawn again for the bar");
            return Ok(());
        }
        if started.elapsed() >= DRAWN_AGAIN_WITHIN {
            return Err(format!(
                "a screen that rested was not drawn again within {} s of a bar's start; bachctl status said {told:?}",
                DRAWN_AGAIN_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

fn draws_only_what_moves(bach: &Path) -> Result<(), String> {
    let _moves = Mover::start(&["--part"])?;
    let started = Instant::now();
    let mut before = parts(&bachctl(bach, &["status"])?);
    loop {
        sleep(MOVES_FOR);
        let after = parts(&bachctl(bach, &["status"])?);
        let Some(problem) = drew_too_much(&before, &after) else {
            say("vm-guest: for a small change only a small part of the screen was drawn");
            return Ok(());
        };
        if started.elapsed() >= SEEN_WITHIN {
            return Err(problem);
        }
        before = after;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub place: u64,
    pub frames: u64,
    pub whole: f64,
}

pub fn parts(status: &str) -> Vec<Part> {
    let told = |line: &str| {
        let (place, rest) = line.trim_start().strip_prefix("place ")?.split_once(": ")?;
        let (frames, rest) = rest.split_once(" frames drawn, ")?;
        let (whole, _) = rest
            .strip_prefix("as much as ")?
            .split_once(" whole ones, ")?;
        Some(Part {
            place: place.parse().ok()?,
            frames: frames.parse().ok()?,
            whole: whole.parse().ok()?,
        })
    };
    status.lines().filter_map(told).collect()
}

pub fn drew_too_much(before: &[Part], after: &[Part]) -> Option<String> {
    let [now] = after else {
        return Some(format!(
            "bachctl status says of {} screens how much of them was drawn, not of the one that is lit",
            after.len()
        ));
    };
    let was = before.iter().find(|old| old.place == now.place);
    let (frames, whole) = was.map_or((0, 0.0), |old| (old.frames, old.whole));
    let more = now.frames.saturating_sub(frames);
    if more < DRAWN_WHILE_MOVING {
        return Some(format!(
            "the screen was drawn only {more} times in {} s while a square moved on it",
            MOVES_FOR.as_secs()
        ));
    }
    let share = 100.0 * (now.whole - whole) / more as f64;
    (share > MOST_OF_A_SCREEN)
        .then(|| format!("{share:.0} % of the screen was drawn for each step of a small square"))
}

pub(super) struct Mover {
    child: Child,
    told: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Mover {
    pub(super) fn start(how: &[&str]) -> Result<Mover, String> {
        let mut child = Command::new(this_program()?)
            .arg("wayland-mover")
            .args(how)
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start wayland-mover: {e}"))?;
        Ok(Mover {
            told: child.stdin.take(),
            lines: lines_of(child.stdout.take(), ASKS_AT_REST),
            child,
        })
    }

    pub(super) fn process(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn says(&self, wanted: &str, when: &str) -> Result<(), String> {
        match self.lines.recv_timeout(SETTLE) {
            Ok(line) if line == wanted => Ok(()),
            said => Err(format!(
                "{when}, an app that asks whether the machine is used heard {said:?}, not {wanted:?}"
            )),
        }
    }

    fn is_seen(&mut self) -> Result<(), String> {
        let told = self.told.as_mut();
        told.ok_or("the still window hears nothing".to_string())
            .and_then(|told| writeln!(told, "{ASK}").map_err(|e| e.to_string()))
            .map_err(|e| format!("cannot ask the still window whether it was seen: {e}"))?;
        match self.lines.recv_timeout(ANSWERED_AT_REST_WITHIN) {
            Ok(line) if line == SEEN => Ok(()),
            Ok(line) => Err(format!(
                "the still window on a screen that rested said {line:?}"
            )),
            Err(_) => Err(format!(
                "an app on a screen that rested was not told within {} s that it was seen",
                ANSWERED_AT_REST_WITHIN.as_secs()
            )),
        }
    }
}

impl Drop for Mover {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn restart_keys_do_nothing_while_locked(bach: &Path, running: u32) -> Result<Keyboard, String> {
    let mut lock = Lock::start()?;
    lock.heard(locker::LOCKED, "with bach-wm in control")?;
    let mut keyboard = Keyboard::heard_by(|| lock.hears_keys())?;
    keyboard.press(&RESTART_KEYS)?;
    let heard = lock.keys_until_the_end_of(&RESTART_KEYS);
    if in_control(bach, None)? != running {
        return Err(format!("bach-wm was started anew when {RESTART_PRESSED}"));
    }
    whole(&RESTART_KEYS, &heard, RESTART_PRESSED)?;
    lock.unlock()?;
    Ok(keyboard)
}

fn last_size(app: &App) -> Result<Option<(u32, u32)>, String> {
    Ok(app
        .sized
        .lock()
        .map_err(|_| "the Wayland client's lines cannot be read".to_string())?
        .map(|(size, _)| size))
}

pub(super) struct Bar(Child);

impl Bar {
    pub(super) fn start() -> Result<Bar, String> {
        let mut child = Command::new(this_program()?)
            .args(["wayland-bar", &BAR.to_string()])
            .env("XDG_RUNTIME_DIR", RUNTIME)
            .env("WAYLAND_DISPLAY", SOCKET)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the bar: {e}"))?;
        let out = child.stdout.take();
        let bar = Bar(child);
        let out = out.ok_or("the bar's lines cannot be read")?;
        let (said, hears) = mpsc::sync_channel(1);
        spawn(move || {
            let mut said = Some(said);
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                say(&format!("wayland-bar| {line}"));
                if let Some(said) = said.take() {
                    let _ = said.send(line);
                }
            }
        });
        let wanted = format!("{}{}x{BAR}", crate::bar::STANDS, ROOM_OF_A_SCREEN.0);
        match hears.recv_timeout(SEEN_WITHIN) {
            Ok(line) if line == wanted => Ok(bar),
            Ok(line) => Err(format!("the bar said {line:?}, not {wanted:?}")),
            Err(_) => Err(format!(
                "the bar did not stand within {} s",
                SEEN_WITHIN.as_secs()
            )),
        }
    }

    pub(super) fn stop(mut self) -> Result<(), String> {
        match self.0.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(ended)) => Err(format!("the bar ended by itself: {ended}")),
            Err(e) => Err(format!("cannot look at the bar: {e}")),
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn tiled_by_bach_wm(
    apps: &[&mut App; 2],
    wanted: [(u32, u32); 2],
) -> Result<[(u32, u32); 2], String> {
    let started = Instant::now();
    loop {
        let sizes = [last_size(apps[0])?, last_size(apps[1])?];
        if let [Some(first), Some(second)] = sizes
            && wanted.contains(&first)
            && wanted.contains(&second)
            && first != second
        {
            say(&format!(
                "vm-guest: bach-wm tiled the two windows side by side ({}x{} and {}x{})",
                first.0, first.1, second.0, second.1
            ));
            return Ok([first, second]);
        }
        if started.elapsed() > SEEN_WITHIN {
            return Err(format!(
                "bach-wm did not tile the two windows side by side as {wanted:?} within {} s: they were told {sizes:?}",
                SEEN_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

fn kept(
    bach: &Path,
    pid: u32,
    apps: &[&mut App; 2],
    tiled: [(u32, u32); 2],
    what: &str,
) -> Result<(), String> {
    sleep(SETTLED);
    let sizes = [last_size(apps[0])?, last_size(apps[1])?];
    if sizes != [Some(tiled[0]), Some(tiled[1])] {
        return Err(format!(
            "the windows were told {sizes:?} {what}, not the {tiled:?} they had"
        ));
    }
    let shown = bachctl(bach, &["wm"])?;
    if !shown.starts_with(IN_CONTROL) || process(&shown) != Some(pid) {
        return Err(format!(
            "bach-wm {pid} was no longer in control a second {what}: {}",
            shown.lines().next().unwrap_or_default()
        ));
    }
    Ok(())
}

pub fn settings_with(program: &Path, flags: &[&str]) -> String {
    let mut line = format!(
        "version 1\nwindow-manager \"{}\" \"wayland-wm\" \"--report\" \"{REPORTED}\"",
        program.display()
    );
    for flag in flags {
        let _ = write!(line, " \"{flag}\"");
    }
    line.push('\n');
    line
}

pub(super) fn this_program() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))
}

fn hears_of_the_session(pid: u32) -> Result<(), String> {
    let path = format!("/proc/{pid}/environ");
    let environ = fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let wrong = misled(&environ);
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("; "))
    }
}

pub fn misled(environ: &[u8]) -> Vec<String> {
    let environ = String::from_utf8_lossy(environ);
    let value = |name: &str| {
        environ
            .split('\0')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
    };
    SESSION
        .iter()
        .filter(|(name, wanted)| value(name) != *wanted)
        .map(|(name, wanted)| {
            format!(
                "the window manager was started with {name} as {:?}, not {wanted:?}",
                value(name)
            )
        })
        .collect()
}

pub fn process(shown: &str) -> Option<u32> {
    shown
        .lines()
        .find_map(|line| line.strip_prefix(PROCESS)?.trim().parse().ok())
}

fn in_control(bach: &Path, not: Option<u32>) -> Result<u32, String> {
    in_control_every(bach, not, POLL)
}

fn in_control_every(bach: &Path, not: Option<u32>, every: Duration) -> Result<u32, String> {
    let started = Instant::now();
    loop {
        let shown = bachctl(bach, &["wm"])?;
        let over = started.elapsed() > IN_CONTROL_WITHIN;
        let controls = shown.starts_with(IN_CONTROL);
        match process(&shown) {
            Some(pid) if controls && !over && Some(pid) != not => return Ok(pid),
            _ if !over => sleep(every),
            Some(pid) if controls && Some(pid) == not => {
                return Err(format!(
                    "the window manager was still process {pid} after {} s",
                    IN_CONTROL_WITHIN.as_secs()
                ));
            }
            _ if controls => {
                return Err(format!(
                    "bachctl wm showed no process number within {} s: {shown}",
                    IN_CONTROL_WITHIN.as_secs()
                ));
            }
            _ => {
                return Err(format!(
                    "the test window manager was not in control within {} s: {}",
                    IN_CONTROL_WITHIN.as_secs(),
                    shown.lines().next().unwrap_or_default()
                ));
            }
        }
    }
}

fn reported(count: usize) -> Result<(), String> {
    reported_every(count, POLL)
}

fn reported_every(count: usize, every: Duration) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let seen = reports()?
            .iter()
            .filter(|line| wm::told(line).is_some())
            .count();
        if seen >= count {
            return Ok(());
        }
        if started.elapsed() > IN_CONTROL_WITHIN {
            return Err(format!(
                "the test window manager said what it was told {seen} times, not {count}, within {} s",
                IN_CONTROL_WITHIN.as_secs()
            ));
        }
        sleep(every);
    }
}

fn round_seen(after: usize, wanted: impl Fn(&Round) -> bool, what: &str) -> Result<usize, String> {
    let started = Instant::now();
    loop {
        let lines = reports()?;
        if lines
            .iter()
            .skip(after)
            .filter_map(|line| wm::round(line))
            .any(|round| wanted(&round))
        {
            return Ok(lines.len());
        }
        if started.elapsed() > SEEN_WITHIN {
            return Err(format!(
                "the test window manager had no round {what} within {} s",
                SEEN_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

fn screen_seen(
    after: usize,
    identity: Option<&str>,
    what: &str,
) -> Result<(usize, String), String> {
    let started = Instant::now();
    loop {
        let lines = reports()?;
        let found = lines.iter().enumerate().skip(after).find_map(|(at, line)| {
            let (name, said) = wm::screen(line)?;
            (identity.is_none_or(|identity| identity == name)).then_some((at, name, said))
        });
        match found {
            Some((at, name, said)) if said == what => return Ok((at + 1, name.to_string())),
            Some((_, name, said)) => {
                return Err(format!(
                    "the test window manager was told the screen {name:?} {said}, not {what}"
                ));
            }
            None if started.elapsed() > SEEN_WITHIN => {
                return Err(format!(
                    "the test window manager was not told a screen {what} within {} s",
                    SEEN_WITHIN.as_secs()
                ));
            }
            None => sleep(POLL),
        }
    }
}

fn forget_reports() -> Result<(), String> {
    match fs::remove_file(REPORTED) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot remove {REPORTED}: {error}")),
    }
}

fn reports() -> Result<Vec<String>, String> {
    match fs::read_to_string(REPORTED) {
        Ok(text) => Ok(text.lines().map(ToString::to_string).collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("cannot read {REPORTED}: {error}")),
    }
}

fn given_up(bach: &Path, started: Instant) -> Result<(), String> {
    loop {
        let shown = bachctl(bach, &["wm"])?;
        if shown.starts_with(GAVE_UP) && started.elapsed() < PAUSED_AT_LEAST {
            return Err(format!(
                "Bach gave up after {} ms, sooner than the pauses of 1, 2 and 4 s between its five tries",
                started.elapsed().as_millis()
            ));
        }
        if started.elapsed() > GIVEN_UP_WITHIN {
            return Err(format!(
                "Bach did not give up on a window manager that breaks a rule within {} s: {}",
                GIVEN_UP_WITHIN.as_secs(),
                shown.lines().next().unwrap_or_default()
            ));
        }
        if shown.starts_with(GAVE_UP) {
            return Ok(());
        }
        sleep(POLL);
    }
}

fn read_again(bach: &Path, word: &str) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let shown = bachctl(bach, &["wm"])?;
        if shown.contains(word) {
            return Ok(());
        }
        if started.elapsed() > SETTINGS_READ_WITHIN {
            return Err(format!(
                "bachctl wm did not show the saved window manager's {word} within {} s: {shown}",
                SETTINGS_READ_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
}

fn restarted(bach: &Path) -> Result<(), String> {
    answered_with("wm restart", &bachctl(bach, &["wm", "restart"])?, RESTARTED)
}

fn taken_by_hand(bach: &Path, program: &Path) -> Result<std::process::Child, String> {
    let control = bach.with_file_name("bachctl");
    let child = std::process::Command::new(&control)
        .args(["wm", "take"])
        .arg(program)
        .args(["wayland-wm", "--report", REPORTED])
        .env_clear()
        .env("XDG_RUNTIME_DIR", RUNTIME)
        .env("WAYLAND_DISPLAY", SOCKET)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", control.display()))?;
    let started = Instant::now();
    loop {
        let shown = bachctl(bach, &["wm"])?;
        if shown.starts_with(TAKEN) {
            return Ok(child);
        }
        if started.elapsed() > IN_CONTROL_WITHIN {
            return Err(format!(
                "`bachctl wm take` did not take over within {} s: {}",
                IN_CONTROL_WITHIN.as_secs(),
                shown.lines().next().unwrap_or_default()
            ));
        }
        sleep(POLL);
    }
}

fn taken_killed(mut bachctl: std::process::Child) -> Result<(), String> {
    let ran = children(bachctl.id())?;
    let [program] = ran.as_slice() else {
        let _ = bachctl.kill();
        return Err(format!(
            "`bachctl wm take` ran {} programs, not the one window manager",
            ran.len()
        ));
    };
    send(*program, "KILL")?;
    let ended = finish(&mut bachctl, Instant::now() + ENDED_WITHIN)?;
    match ended.code() {
        Some(TAKEN_KILLED) => Ok(()),
        _ => Err(format!(
            "`bachctl wm take` ended {ended} after its window manager was killed, not with code {TAKEN_KILLED}"
        )),
    }
}

fn both_answered(apps: &mut [&mut App; 2], what: &str) -> Result<(), String> {
    for app in apps {
        app.answered(what)?;
    }
    Ok(())
}

fn lives(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    write_settings(UNMANAGED)?;
    let program = this_program()?;
    forget_reports()?;
    let run = session(bach, MANAGED_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        let mut one = App::start(child)?;
        one.window_answered()?;
        let mut two = App::start(child)?;
        two.window_answered()?;
        let mut apps = [&mut one, &mut two];
        both_answered(&mut apps, "both windows opened")?;
        write_settings(&settings_with(&program, &[]))?;
        let first = in_control(bach, None)?;
        let taken = Instant::now();
        hears_of_the_session(first)?;
        for app in &mut apps {
            app.window_sized(HALF_OF_A_SCREEN, "of half the screen", taken)?;
            app.window_told(ROOM_OF_A_SCREEN, "of the whole screen", taken)?;
        }
        both_answered(&mut apps, "the window manager took over")?;
        reported(1)?;
        send(first, "KILL")?;
        let second = in_control(bach, Some(first))?;
        both_answered(
            &mut apps,
            "the window manager crashed and was started again",
        )?;
        reported(2)?;
        restarted(bach)?;
        let third = in_control(bach, Some(second))?;
        both_answered(&mut apps, "the window manager was restarted by hand")?;
        reported(BEFORE_TAKEN)?;
        let taking = taken_by_hand(bach, &program)?;
        reported(BEFORE_TAKEN + 1)?;
        both_answered(&mut apps, "a window manager was taken by hand")?;
        taken_killed(taking)?;
        in_control(bach, Some(third))?;
        both_answered(
            &mut apps,
            "the window manager taken by hand was killed and the configured one came back",
        )?;
        reported(STARTS)?;
        write_settings(&settings_with(&program, &[BREAKS, "0"]))?;
        read_again(bach, BREAKS)?;
        let broken = Instant::now();
        restarted(bach)?;
        given_up(bach, broken)?;
        both_answered(&mut apps, "a window manager broke a rule five times")?;
        for app in &mut apps {
            app.window_sized(
                HALF_OF_A_SCREEN,
                "kept from before the broken rounds",
                broken,
            )?;
        }
        one.stop()?;
        two.stop()
    });
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match reports() {
            Ok(lines) => problems.extend(untold(&lines.join("\n"))),
            Err(error) => problems.push(error),
        }
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) => {
                problems.extend(unrecorded(&recording, &program));
                problems.extend(unretried(&recording));
            }
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

fn busy(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    forget_reports()?;
    let program = this_program()?;
    write_settings(&settings_with(&program, &["--busy", "--hold", HOLD_MS]))?;
    let run = session(bach, BUSY_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        let mut one = App::start(child)?;
        one.window_answered()?;
        let mut two = App::start(child)?;
        two.window_answered()?;
        let held = in_control(bach, None)?;
        let begun = Instant::now();
        round_seen(0, |round| round.windows == 2, "with both windows")?;
        one.window_sized(HALF_OF_A_SCREEN, "of half the screen", begun)?;
        let (seen, _) = screen_seen(0, None, "new")?;
        plug(&[(1, true)])?;
        let (seen, second) = screen_seen(seen, None, "new")?;
        let seen = round_seen(seen, |round| round.outputs == 2, "with a second screen")?;
        one.answered("a screen was plugged in during the rounds")?;
        plug(&[(1, false)])?;
        let (seen, _) = screen_seen(seen, Some(&second), "held")?;
        plug(&[(1, true)])?;
        let (seen, _) = screen_seen(seen, Some(&second), "lit")?;
        one.answered("a screen came back within its grace period")?;
        plug(&[(1, false)])?;
        let (seen, _) = screen_seen(seen, Some(&second), "held")?;
        let (seen, _) = screen_seen(seen, Some(&second), "removed")?;
        let seen = round_seen(
            seen,
            |round| round.outputs == 1,
            "after the second screen went",
        )?;
        one.answered("a screen was unplugged during the rounds")?;
        let closed = Instant::now();
        two.stop()?;
        round_seen(seen, |round| round.windows == 1, "after a window closed")?;
        one.window_sized_anew(WHOLE_SCREEN, "of the whole screen, once alone", closed)?;
        if in_control(bach, None)? != held {
            return Err(
                "the window manager was replaced while windows and screens came and went"
                    .to_string(),
            );
        }
        let now = reports()?.len();
        round_seen(now, |_| true, "to freeze in")?;
        send(held, "STOP")?;
        let stopped = Instant::now();
        one.answered("the window manager stopped answering")?;
        if in_control(bach, None)? != held {
            return Err(format!(
                "the app was answered only {} ms after the window manager froze, once it was replaced",
                stopped.elapsed().as_millis()
            ));
        }
        in_control(bach, Some(held))?;
        if stopped.elapsed() > IN_CONTROL_WITHIN {
            return Err(format!(
                "a frozen window manager was replaced only after {} s",
                stopped.elapsed().as_secs()
            ));
        }
        one.answered("a frozen window manager was replaced")?;
        one.stop()
    });
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        match reports() {
            Ok(lines) => problems.extend(unsteady(&lines)),
            Err(error) => problems.push(error),
        }
        match fs::read_to_string(BLACK_BOX) {
            Ok(recording) if !recording.contains(LATE) => {
                problems.push(format!("the black box does not hold {LATE:?}"));
            }
            Ok(_) => {}
            Err(error) => {
                problems.push(format!("cannot read the black box {BLACK_BOX}: {error}"));
            }
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub handles: usize,
    pub threads: u64,
    pub resident_kb: u64,
}

fn look(pid: u32) -> Result<Look, String> {
    let status = fs::read_to_string(format!("/proc/{pid}/status"))
        .map_err(|e| format!("cannot read the status of process {pid}: {e}"))?;
    let handles = fs::read_dir(format!("/proc/{pid}/fd"))
        .map_err(|e| format!("cannot list the handles of process {pid}: {e}"))?
        .count();
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|number| number.parse().ok())
            .ok_or_else(|| format!("the status of process {pid} has no {name}"))
    };
    Ok(Look {
        handles,
        threads: field("Threads:")?,
        resident_kb: field("VmRSS:")?,
    })
}

pub struct Stat {
    pub pid: u32,
    pub parent: u32,
    pub state: char,
}

pub fn stat(text: &str) -> Option<Stat> {
    let (pid, rest) = text.split_once(" (")?;
    let (_, rest) = rest.rsplit_once(") ")?;
    let mut words = rest.split_whitespace();
    let state = words.next()?.chars().next()?;
    let parent = words.next()?.parse().ok()?;
    Some(Stat {
        pid: pid.trim().parse().ok()?,
        parent,
        state,
    })
}

fn processes() -> Result<Vec<Stat>, String> {
    let entries = fs::read_dir("/proc").map_err(|e| format!("cannot list /proc: {e}"))?;
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list /proc: {e}"))?;
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|name| name.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        match fs::read_to_string(entry.path().join("stat")) {
            Ok(text) => found
                .push(stat(&text).ok_or_else(|| {
                    format!("the stat of process {pid} cannot be read: {text:?}")
                })?),
            Err(error) if gone(&error) => {}
            Err(error) => return Err(format!("cannot read the stat of process {pid}: {error}")),
        }
    }
    Ok(found)
}

fn gone(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(GONE)
}

fn part(pid: u32) -> Option<String> {
    let line = fs::read_to_string(format!("/proc/{pid}/cmdline")).ok()?;
    let mut words = line.split_terminator('\0').skip(1);
    let word = words.next().filter(|word| PARTS.contains(word))?;
    words.next().is_none().then(|| word.to_string())
}

pub fn parts_that_run() -> Result<Vec<String>, String> {
    let alive = processes()?.into_iter().filter(|one| one.state != 'Z');
    let parts = alive.filter_map(|one| Some((part(one.pid)?, one.pid)));
    Ok(parts
        .map(|(word, pid)| format!("bach {word} (process {pid})"))
        .collect())
}

pub fn listener_of(starter: u32) -> Result<u32, String> {
    let mut found = children(starter)?;
    found.retain(|child| part(*child).as_deref() == Some(LISTENER));
    match found.as_slice() {
        [listener] => Ok(*listener),
        other => Err(format!(
            "one program should listen for apps that ask over D-Bus, not {other:?}"
        )),
    }
}

pub fn children(pid: u32) -> Result<Vec<u32>, String> {
    Ok(processes()?
        .into_iter()
        .filter(|one| one.parent == pid && one.state != 'Z')
        .map(|one| one.pid)
        .collect())
}

fn zombies(of: &[u32]) -> Result<Vec<u32>, String> {
    let started = Instant::now();
    loop {
        let left: Vec<u32> = processes()?
            .into_iter()
            .filter(|one| one.state == 'Z' && of.contains(&one.parent))
            .map(|one| one.pid)
            .collect();
        if left.is_empty() || started.elapsed() > REAPED_WITHIN {
            return Ok(left);
        }
        sleep(POLL);
    }
}

pub fn grown(what: &str, before: Look, after: Look) -> Vec<String> {
    let mut problems = Vec::new();
    if after.handles != before.handles {
        problems.push(format!(
            "{what} held {} handles after the restarts, not the {} it held before",
            after.handles, before.handles
        ));
    }
    if after.threads != before.threads {
        problems.push(format!(
            "{what} ran {} threads after the restarts, not the {} it ran before",
            after.threads, before.threads
        ));
    }
    if after.resident_kb > before.resident_kb.saturating_add(GROWN_AT_MOST_KB) {
        problems.push(format!(
            "{what} grew from {} kB to {} kB over the restarts, more than {GROWN_AT_MOST_KB} kB",
            before.resident_kb, after.resident_kb
        ));
    }
    problems
}

pub fn starter_of(bach: u32) -> Result<u32, String> {
    match children(bach)?.as_slice() {
        [starter] => Ok(*starter),
        other => Err(format!(
            "bach should have one child, its starter, not {other:?}"
        )),
    }
}

pub fn restarts(bach: &Path, restarts: usize) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(&[(0, true), (1, false), (2, false)])?;
    forget_layouts()?;
    forget_reports()?;
    let program = this_program()?;
    write_settings(&settings_with(&program, &["--quiet"]))?;
    let mut leaks = Vec::new();
    let run = session(bach, RESTARTS_RUN, Ending::Signal("INT"), NO_BUS, |child| {
        let core = child.id();
        let mut one = App::start(child)?;
        one.window_answered()?;
        let mut two = App::start(child)?;
        two.window_answered()?;
        let mut apps = [&mut one, &mut two];
        let mut running = in_control(bach, None)?;
        reported(1)?;
        restarted(bach)?;
        running = in_control(bach, Some(running))?;
        reported(2)?;
        both_answered(&mut apps, "the window manager was restarted once")?;
        let starter = starter_of(core)?;
        let before = (look(core)?, look(starter)?);
        let started = Instant::now();
        for count in 1..=restarts {
            restarted(bach)?;
            running = in_control_every(bach, Some(running), QUICK_POLL)?;
            reported_every(count + 2, QUICK_POLL)?;
            if count % ANSWERED_EVERY == 0 {
                both_answered(&mut apps, &format!("{count} restarts"))?;
            }
        }
        say(&format!(
            "vm-guest: {restarts} restarts took {} ms, {} ms each",
            started.elapsed().as_millis(),
            started.elapsed().as_millis() / restarts.max(1) as u128
        ));
        both_answered(&mut apps, "the last restart")?;
        leaks.extend(grown("bach", before.0, look(core)?));
        leaks.extend(grown("the starter", before.1, look(starter)?));
        let listener = listener_of(starter)?;
        let mut others = children(starter)?;
        others.retain(|child| *child != listener);
        if others.as_slice() != [running] {
            leaks.push(format!(
                "the starter runs {others:?} beside the program that listens, not only the window manager {running}"
            ));
        }
        let left = zombies(&[core, starter])?;
        if !left.is_empty() {
            leaks.push(format!("processes {left:?} ended and were never reaped"));
        }
        one.stop()?;
        two.stop()
    });
    if let Ok(run) = &run
        && run.problem.is_none()
    {
        problems.append(&mut leaks);
        match reports() {
            Ok(lines) => {
                problems.extend(replaced(&lines, restarts));
                problems.extend(unsteady(&lines));
            }
            Err(error) => problems.push(error),
        }
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

pub fn unsteady(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.starts_with(wm::DURING))
        .map(|line| {
            format!("Bach changed what the window manager sees while its round was open: {line}")
        })
        .collect()
}

pub fn untold(printed: &str) -> Vec<String> {
    let told: Vec<(Vec<String>, Vec<String>)> = printed.lines().filter_map(wm::told).collect();
    let mut problems = Vec::new();
    if told.len() != STARTS {
        problems.push(format!(
            "the test window manager said what it was told {} times, not once for each of its {STARTS} starts that took control",
            told.len()
        ));
    }
    for (windows, outputs) in &told {
        if windows != &[PROBE_WINDOW, PROBE_WINDOW] || outputs != &[ONE_SCREEN] {
            problems.push(format!(
                "the test window manager was told windows {windows:?} and outputs {outputs:?}, not two of {PROBE_WINDOW} and {ONE_SCREEN}"
            ));
        }
    }
    problems
}

pub fn replaced(lines: &[String], restarts: usize) -> Vec<String> {
    let told: Vec<(Vec<String>, Vec<String>)> =
        lines.iter().filter_map(|line| wm::told(line)).collect();
    let mut problems = Vec::new();
    if told.len() != restarts + 2 {
        problems.push(format!(
            "the test window managers said what they were told {} times, not {}",
            told.len(),
            restarts + 2
        ));
    }
    for (restart, (windows, outputs)) in told.iter().enumerate().skip(1) {
        if windows != &[PROBE_WINDOW, PROBE_WINDOW] || outputs != &[ONE_SCREEN] {
            let which = match restart {
                1 => "the warm-up restart".to_string(),
                n => format!("restart {}", n - 1),
            };
            problems.push(format!(
                "the window manager of {which} was told windows {windows:?} and outputs {outputs:?}, not two of {PROBE_WINDOW} and {ONE_SCREEN}"
            ));
        }
    }
    problems
}

pub fn unretried(recording: &str) -> Vec<String> {
    let Some((_, last)) = recording.rsplit_once(RESTART_ASKED) else {
        return vec![format!("the black box does not hold {RESTART_ASKED:?}")];
    };
    let mut problems = Vec::new();
    let broke = last.matches(BROKE).count();
    if broke != GIVE_UP_AFTER {
        problems.push(format!(
            "the black box holds {broke} window managers let go for a broken rule after the last restart by hand, not {GIVE_UP_AFTER}"
        ));
    }
    let mut rest = last;
    for pause in PAUSES {
        match rest.split_once(pause) {
            Some((_, after)) => rest = after,
            None => problems.push(format!(
                "the black box does not hold {pause:?} in its place after the last restart by hand"
            )),
        }
    }
    problems
}

pub fn unrecorded(recording: &str, program: &Path) -> Vec<String> {
    let mut problems: Vec<String> = RECORDED
        .iter()
        .filter(|line| !recording.contains(*line))
        .map(|line| format!("the black box does not hold {line:?}"))
        .collect();
    let named = program.display().to_string();
    if recording.contains(&named) || recording.contains("wayland-wm") {
        problems.push("the black box names the window manager's program".to_string());
    }
    problems
}

#[cfg(test)]
mod tests;

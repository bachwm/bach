use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chroot, symlink};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

use crate::locker;
use crate::logind::{Bus, StandIn, lets_sleep, no_more, waiting_after_wake, waiting_at_start};
use crate::long_run::{self, Sample};
use crate::probe;

use keyboard::{Keyboard, TRIED};

mod app;
mod asker;
mod asking;
mod asleep;
mod beneath;
mod card;
mod configured;
mod delayed;
pub(crate) mod guarded;
mod keyboard;
mod leftovers;
mod lid;
mod lock_screen;
mod locked;
mod locking;
mod login;
mod logout_menu;
mod managed;
mod mouse;
mod nonsense;
mod odd;
mod printed;
mod profiles;
mod recorded;
mod screenshots;
mod sessions;
mod settings_window;
mod sleeping;
mod stand_in;
mod starting;
mod tried;
mod two_cards;
mod unasked;
mod unused;
mod without;
mod x11;

pub use app::*;
pub use asking::*;
pub use card::*;
pub use configured::*;
pub use leftovers::*;
pub use locking::*;
pub use printed::*;
pub use sessions::*;
pub use sleeping::*;

pub const MARKER: &str = "bach.vm_test=1";
pub const ANNOUNCED: &str = "--announced";
pub const LONG: &str = "--long";
pub const THOUSAND_RESTARTS: &str = "--thousand-restarts";
pub const FEW_RESTARTS: usize = 100;
pub const MANY_RESTARTS: usize = 1_000;

pub fn restarts(words: &[String]) -> usize {
    if words.iter().any(|word| word == THOUSAND_RESTARTS) {
        MANY_RESTARTS
    } else {
        FEW_RESTARTS
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Plugging,
    Settings,
    Commanded,
    Sleep,
    Announced,
    Managed,
    Restarts,
    Locked,
    Unused,
    Login,
    Cards,
}

impl Part {
    pub const ALL: [Part; 11] = [
        Part::Plugging,
        Part::Settings,
        Part::Commanded,
        Part::Sleep,
        Part::Announced,
        Part::Managed,
        Part::Restarts,
        Part::Locked,
        Part::Unused,
        Part::Login,
        Part::Cards,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Part::Plugging => "--plugging",
            Part::Settings => "--settings",
            Part::Commanded => "--commanded",
            Part::Sleep => "--sleep",
            Part::Announced => ANNOUNCED,
            Part::Managed => "--managed",
            Part::Restarts => "--restarts",
            Part::Locked => "--locked",
            Part::Unused => "--unused",
            Part::Login => "--login",
            Part::Cards => "--cards",
        }
    }

    pub fn what(self) -> &'static str {
        match self {
            Part::Plugging => "plugging, VT switches, the card going away and coming back",
            Part::Settings => "the settings Bach keeps and the places it gives",
            Part::Commanded => "changes asked with bachctl, and kept across a restart",
            Part::Sleep => "monitor settings, and a sleep that nobody announces",
            Part::Announced => {
                "the text console beneath Bach, and a sleep that logind announces, with a screen unplugged on the way in"
            }
            Part::Managed => "the test window manager taking over two app windows",
            Part::Restarts => "restarts of the window manager",
            Part::Locked => "the lock program that Bach starts and keeps",
            Part::Unused => "a session that locks by itself when nobody uses it",
            Part::Login => "the login with the real greetd",
            Part::Cards => "monitors on two graphics cards",
        }
    }

    pub fn named(word: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|part| part.word() == word)
    }

    pub fn read(words: &[String]) -> Result<Part, String> {
        let said: Vec<Part> = Part::ALL
            .into_iter()
            .filter(|part| words.iter().any(|word| word == part.word()))
            .collect();
        match said.as_slice() {
            [part] => Ok(*part),
            _ => Err(format!(
                "the guest needs exactly one part of {:?}, not {words:?}",
                Part::ALL.map(Part::word)
            )),
        }
    }
}

const CONFIGFS: &str = "/sys/kernel/config";
const DEBUGFS: &str = "/sys/kernel/debug";
const DEVICE: &str = "/sys/kernel/config/vkms/bach";
const DEVICE_NAME: &str = "bach";
const CRTCS: usize = 2;
const CRTCS_MANAGED: usize = 3;
const PLUGGED: [bool; 3] = [false, true, true];
const LONG_RUN: u64 = 120;
const SHORT_RUN: u64 = 8;
const REREADING_RUN: u64 = 40;
const QUICK: Duration = Duration::from_millis(2500);
const BETWEEN: Duration = Duration::from_millis(7000);
const BETWEEN_AT_MOST: Duration = Duration::from_millis(8500);
const AWAY: Duration = Duration::from_millis(9500);
const PAST_THE_KEPT_GRACE: Duration = Duration::from_millis(1000);
const LAYOUTS: &str = "/run/bach-vm-state/bach/layouts";
const KEPT_CHANGES: &str = "/run/bach-vm-state/bach/kept-changes";
const SETTINGS_HOME: &str = "/run/bach-vm-config";
const SETTINGS_FIRST: &str =
    "version 1\n\n// shorter than the built-in 6000\ngrace-period-ms 500\nwindow-manager none\n";
const SETTINGS_MISTAKEN: &str = "version 1\ngrace-period-ms soon\n";
const ASKED_OF_THE_LIT: &str = "800x600";
const NO_MANAGER: &str = "version 1\nwindow-manager none";
const SETTINGS_READ: &str = "settings read from /run/bach-vm-config/bach/config.kdl";
const AWAKE: &str = "version 1\nscreens-off-after-minutes 0\nwindow-manager none\n";
const LOCK_SERVICES: [&str; 2] = ["/etc/pam.d/bach-lock", "/usr/lib/pam.d/bach-lock"];
const REMEMBERED_WITHIN: Duration = Duration::from_secs(20);
const RUNTIME: &str = "/run/bach-vm-runtime";
const BLACK_BOX: &str = "/run/bach-vm-state/bach/blackbox";
const KERNEL_LOG: &str = "/dev/kmsg";
const WITHOUT_WAITING: i32 = 0o4000;
const RECORD_SIZE: usize = 16 * 1024;
const RECORDS_READ: usize = 200_000;
const LAST_LINES: usize = 40;
const LINE_TOLD: usize = 300;
const SOCKET: &str = "wayland-1";
const ANSWERED_WITHIN: Duration = Duration::from_secs(3);
const PACED_FOR: Duration = Duration::from_secs(1);
const ROOM_OF_A_SCREEN: (u32, u32) = (1024, 768);
const SCREEN_MODE: &str = "1024x768";
const SHOTS: &str = "/tmp/bach-shots";
const IN_MEMORY: &str = "BACH_VM_IN_MEMORY";
const SEATD_SOCKET: &str = "/run/seatd.sock";
const NO_BUS: &str = "unix:path=/run/bach-vm-no-system-bus";
const LET_GO_WITHIN: Duration = Duration::from_secs(5);
const CONSOLE_MODE: &str = "import array, fcntl; mode = array.array('i', [0]); fcntl.ioctl(open('/dev/tty0'), 0x4B3B, mode); print(mode[0])";
const GRAPHICS: i64 = 1;
const BLOBS_SETTLE: Duration = Duration::from_secs(3);
pub const MODES_LEFT: &str = "bach leaves modes behind in the kernel";
const NO_CARD_REMARK: &str = "there is no graphics card yet; waiting for one";
const NOTHING_RUN: u64 = 60;
const UNPLUGGED: [(usize, bool); 3] = [(0, false), (1, false), (2, false)];
const REPORT: &str = "/dev/ttyS1";
const UPTIME: &str = "/proc/uptime";
const RESET: &str = "/proc/sysrq-trigger";
const DENIED_REMARK: &str = "the seat gave the display back, but the kernel says it is not Bach's";
const LIT_TWICE: &str = "screens lit since the start: 2;";
const PASSED: &str = "vm-guest: passed";
const FAILED: &str = "vm-guest: failed";

static SLEPT: AtomicBool = AtomicBool::new(false);
const SETTLE: Duration = Duration::from_secs(8);
const READ_AGAIN_RECORDED: &str = " from File, read again #";
const NOT_READ_AS_ASKED: &str =
    "bach did not say that it read its settings file again when bachctl asked";
const STEADY: Duration = Duration::from_millis(1500);
const NAP: Duration = Duration::from_secs(1);
const STEPS: [Step; 17] = [
    Step {
        what: "a lit screen is unplugged",
        changes: &[(1, false)],
        moves: &[],
        lit: Some(&[2]),
    },
    Step {
        what: "another screen is plugged in",
        changes: &[(0, true)],
        moves: &[],
        lit: Some(&[0, 2]),
    },
    Step {
        what: "a third screen is plugged in and has to wait",
        changes: &[(1, true)],
        moves: &[],
        lit: Some(&[0, 2]),
    },
    Step {
        what: "every screen is unplugged",
        changes: &[(0, false), (1, false), (2, false)],
        moves: &[],
        lit: Some(&[]),
    },
    Step {
        what: "one screen comes back",
        changes: &[(2, true)],
        moves: &[],
        lit: Some(&[2]),
    },
    Step {
        what: "a screen is unplugged and plugged back in at once",
        changes: &[(2, false), (2, true)],
        moves: &[],
        lit: Some(&[2]),
    },
    Step {
        what: "the session switches to another VT",
        changes: &[],
        moves: &[Move::Away],
        lit: None,
    },
    Step {
        what: "the screen is swapped for another while the session is away",
        changes: &[(2, false), (0, true)],
        moves: &[],
        lit: None,
    },
    Step {
        what: "the session switches back",
        changes: &[],
        moves: &[Move::Home],
        lit: Some(&[0]),
    },
    Step {
        what: "the session switches away, back, away and back at once",
        changes: &[],
        moves: &[Move::Away, Move::Home, Move::Away, Move::Home],
        lit: Some(&[0]),
    },
    Step {
        what: "the session switches to another VT once more",
        changes: &[],
        moves: &[Move::Away],
        lit: None,
    },
    Step {
        what: "the seat gives the display back and takes it away again before bach hears of either",
        changes: &[],
        moves: &[
            Move::Freeze,
            Move::Home,
            Move::Given,
            Move::Away,
            Move::Taken,
            Move::Thaw,
        ],
        lit: None,
    },
    Step {
        what: "the session switches back after that",
        changes: &[],
        moves: &[Move::Home],
        lit: Some(&[0]),
    },
    Step {
        what: "the graphics card goes away",
        changes: &[],
        moves: &[Move::CardGone],
        lit: None,
    },
    Step {
        what: "the graphics card comes back",
        changes: &[],
        moves: &[Move::CardBack],
        lit: Some(&[0]),
    },
    Step {
        what: "the graphics card goes away once more",
        changes: &[],
        moves: &[Move::CardGone],
        lit: None,
    },
    Step {
        what: "the graphics card comes back while the seat answers nothing for three seconds",
        changes: &[],
        moves: &[Move::SeatDeaf, Move::CardBack, Move::SeatHears],
        lit: Some(&[0]),
    },
];
const SECOND_START: Step = Step {
    what: "bach starts again with another screen",
    changes: &[(0, false), (1, true)],
    moves: &[],
    lit: Some(&[1]),
};
const PULLED: Step = Step {
    what: "the only screen is unplugged",
    changes: &[(1, false)],
    moves: &[],
    lit: Some(&[]),
};
const BACK_SOON: Step = Step {
    what: "it is plugged back in before its place is given up",
    changes: &[(1, true)],
    moves: &[],
    lit: Some(&[1]),
};
const BACK_PAST_THE_KEPT_GRACE: Step = Step {
    what: "it is plugged back in later than the grace period of the settings Bach kept and sooner than the built-in one",
    changes: &[(1, true)],
    moves: &[],
    lit: Some(&[1]),
};
const BACK_BETWEEN: Step = Step {
    what: "it is plugged back in later than the built-in grace period and sooner than the one in the settings file",
    changes: &[(1, true)],
    moves: &[],
    lit: Some(&[1]),
};
const BACK_LATE: Step = Step {
    what: "it is plugged back in after its place was given up",
    changes: &[(1, true)],
    moves: &[],
    lit: Some(&[1]),
};
const NO_CARD: Step = Step {
    what: "bach starts with no graphics card",
    changes: &[],
    moves: &[],
    lit: None,
};
const NO_SCREEN: Step = Step {
    what: "a graphics card appears with no screen plugged in",
    changes: &[],
    moves: &[Move::CardBack, Move::Given],
    lit: Some(&[]),
};
const FIRST_SCREEN: Step = Step {
    what: "the first screen is plugged in",
    changes: &[(0, true)],
    moves: &[],
    lit: Some(&[0]),
};
const BESIDE: Step = Step {
    what: "another screen is plugged in after it",
    changes: &[(0, true)],
    moves: &[],
    lit: Some(&[0, 1]),
};
const DRAWS_WITH_THE_GPU: &str = "bach: drawing with the GPU (";
const TAKES_CARD_PICTURES: &str = "apps can hand over pictures that the graphics card drew";
const DRAWN_BY_THE_CPU: &str = "is drawn by the CPU, not by the GPU";
const CPU_FROM_NOW: &str = "drawing with the CPU from now on";
const STATUS_BY_THE_GPU: &str = "\ndrawing: the GPU (";
const GPU_SCREEN_ALONE: &str =
    "bach did not leave one screen the GPU draws lit when the settings switched the other off";
const GPU_MODE_NOT_CHANGED: &str =
    "bach did not give a screen the GPU draws the mode the settings it read again ask for";
const GPU_MODE_NOT_BACK: &str = "bach did not give a screen the GPU draws its own mode back when the settings stopped asking another";
const BOTH_BY_THE_GPU: Step = Step {
    what: "bach starts with two screens and is told to draw with the GPU",
    changes: &[(0, true), (1, true)],
    moves: &[],
    lit: Some(&[0, 1]),
};
const DOCK_GONE: [(usize, bool); 1] = [(2, false)];
const NOT_KEPT: &str = "the changes made with bachctl were not kept in time; they are put back";
const COMMAND_KEPT: &str = "the changes made with bachctl are kept";
const AFTER_THE_SAVE: Step = Step {
    what: "the settings file is saved anew and switches the first screen off",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
const AFTER_THE_MODE: Step = Step {
    what: "the settings file is saved anew and asks another mode of the lit screen",
    changes: &[],
    moves: &[],
    lit: Some(&[1]),
};
const ACTIVE_VT: &str = "/sys/class/tty/tty0/active";
const ACTIVATE_VT: &str =
    "import fcntl, sys; fcntl.ioctl(open('/dev/tty0', 'w'), 0x5606, int(sys.argv[1]))";
const QUIT_KEYS: [&str; 3] = ["29", "56", "14"];
const POLL: Duration = Duration::from_millis(100);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Move {
    Away,
    Home,
    Freeze,
    Thaw,
    Given,
    Taken,
    CardGone,
    CardBack,
    SeatDeaf,
    SeatHears,
}

struct Step {
    what: &'static str,
    changes: &'static [(usize, bool)],
    moves: &'static [Move],
    lit: Option<&'static [usize]>,
}

pub fn is_test_guest(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|token| token == MARKER)
}

pub fn outcome(report: &str) -> Result<(), String> {
    let mut lines = report.lines().map(str::trim);
    if let Some(failed) = lines.clone().find(|line| line.starts_with(FAILED)) {
        return Err(failed.to_string());
    }
    if lines.any(|line| line == PASSED) {
        Ok(())
    } else {
        Err("the VM ended without saying whether the test passed".to_string())
    }
}

pub fn needed(ldd: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut files = Vec::new();
    for line in ldd.lines().map(str::trim) {
        let (name, found) = match line.split_once(" => ") {
            Some((name, found)) => (name, found),
            None => (line, line),
        };
        let name = name.split(" (").next().unwrap_or_default().trim();
        let found = found.split(" (").next().unwrap_or_default().trim();
        if !found.starts_with('/') {
            if line.contains(" => ") {
                return Err(format!("a library is missing: {line}"));
            }
            continue;
        }
        let expected = if name.starts_with('/') { name } else { found };
        files.push((PathBuf::from(expected), PathBuf::from(found)));
    }
    Ok(files)
}

pub fn uptime(text: &str) -> Option<Duration> {
    let seconds: f64 = text.split_whitespace().next()?.parse().ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

pub fn asleep(up_before: Duration, up_after: Duration, awake: Duration) -> Duration {
    up_after.saturating_sub(up_before).saturating_sub(awake)
}

pub fn run(bach: &Path, part: Part, first_problem: bool, restarts: usize) -> Result<(), String> {
    in_the_test_vm()?;
    let result = if std::env::var_os(IN_MEMORY).is_some() {
        match part {
            Part::Login => login::through_a_sleep(bach),
            _ => through_a_sleep(part == Part::Announced),
        }
    } else {
        guarded(bach, part, first_problem, restarts)
    };
    if result.is_err() && !first_problem {
        say_what_led_to_it();
    }
    tell(&result);
    if SLEPT.load(Ordering::Relaxed) {
        sleep(Duration::from_millis(500));
        let _ = fs::write(RESET, "b");
    }
    result
}

pub fn long(bach: &Path, seconds: u64) -> Result<(), String> {
    in_the_test_vm()?;
    let result = lasting(bach, seconds);
    tell(&result);
    result
}

fn in_the_test_vm() -> Result<(), String> {
    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    if is_test_guest(&cmdline) {
        Ok(())
    } else {
        Err("vm-guest only runs inside the test VM; use cargo xtask vm-test".to_string())
    }
}

fn tell(result: &Result<(), String>) {
    report(&told(result));
}

pub fn told(result: &Result<(), String>) -> String {
    match result {
        Ok(()) => PASSED.to_string(),
        Err(message) => format!("{FAILED}: {}", message.replace('\n', " | ")),
    }
}

fn say_what_led_to_it() {
    let recorded = fs::read_to_string(BLACK_BOX)
        .map(|recording| last_lines(recording.lines()))
        .map_err(|error| format!("cannot read the black box {BLACK_BOX}: {error}"));
    for (whose, last) in [("kernel", kernel_log()), ("black box", recorded)] {
        match last {
            Ok(lines) => lines
                .iter()
                .for_each(|line| say(&format!("{whose}| {line}"))),
            Err(problem) => say(&format!("vm-guest: {problem}")),
        }
    }
}

fn kernel_log() -> Result<Vec<String>, String> {
    let mut log = fs::OpenOptions::new()
        .read(true)
        .custom_flags(WITHOUT_WAITING)
        .open(KERNEL_LOG)
        .map_err(|error| format!("cannot open {KERNEL_LOG}: {error}"))?;
    let mut record = vec![0; RECORD_SIZE];
    let mut lines = Vec::new();
    for _ in 0..RECORDS_READ {
        match log.read(&mut record) {
            Ok(0) => break,
            Ok(length) => {
                let text = String::from_utf8_lossy(record.get(..length).unwrap_or_default());
                lines.extend(kernel_line(&text));
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => break,
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {}
            Err(error) => return Err(format!("cannot read {KERNEL_LOG}: {error}")),
        }
    }
    Ok(last_lines(lines.iter().map(String::as_str)))
}

pub fn kernel_line(record: &str) -> Option<String> {
    let (head, message) = record.split_once(';')?;
    let since_start: u64 = head.split(',').nth(2)?.parse().ok()?;
    let message = message.lines().next()?;
    Some(format!(
        "[{}.{:06}] {message}",
        since_start / 1_000_000,
        since_start % 1_000_000
    ))
}

pub fn last_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut last = VecDeque::with_capacity(LAST_LINES);
    for line in lines {
        if last.len() == LAST_LINES {
            last.pop_front();
        }
        last.push_back(line);
    }
    last.into_iter()
        .map(|line| line.chars().take(LINE_TOLD).collect())
        .collect()
}

fn say(line: &str) {
    if SLEPT.load(Ordering::Relaxed) {
        report(line);
    } else {
        println!("{line}");
    }
}

fn report(line: &str) {
    if let Ok(mut port) = fs::OpenOptions::new().write(true).open(REPORT) {
        let _ = writeln!(port, "{line}");
    }
}

fn without_a_display() -> Result<(), String> {
    let uid = fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .map_err(|e| format!("cannot tell who runs this: {e}"))?;
    if uid != 0 {
        return Err("vm-guest has to run as root inside the VM".to_string());
    }
    if !cards()?.is_empty() {
        return Err(
            "this machine already has a display device, so it is not the test VM".to_string(),
        );
    }
    Ok(())
}

fn lasting(bach: &Path, seconds: u64) -> Result<(), String> {
    without_a_display()?;
    mount("configfs", CONFIGFS)?;
    mount("debugfs", DEBUGFS)?;
    runtime()?;
    without_the_lock_of_this_machine()?;
    screens(CRTCS)?;
    let udevd = udev()?;
    write_settings(AWAKE)?;
    let result = seat(Path::new("seatd"), "root").and_then(|seatd| {
        let result = watched(bach, seconds);
        stop(seatd);
        result
    });
    stop(udevd);
    result
}

fn watched(bach: &Path, seconds: u64) -> Result<(), String> {
    let plugged = as_planned(connected()?)?;
    let mut looks = Vec::new();
    let mut drawn_on = 0;
    let started = Instant::now();
    let session = session(bach, seconds, Ending::TimeLimit, NO_BUS, |child| {
        drawn_on = first_lit(child, &plugged)?.len();
        for at in long_run::looks(seconds) {
            let due = started + Duration::from_secs(at);
            loop {
                if exited(child)? {
                    return Err(format!(
                        "bach stopped after {}, long before its time limit",
                        long_run::clock(started.elapsed().as_secs())
                    ));
                }
                let left = due.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                sleep(left.min(NAP));
            }
            let shown = lit(&parse_state(&read_state()?))?;
            verdict(&shown, &plugged, CRTCS)
                .map_err(|problem| format!("after {}: {problem}", long_run::clock(at)))?;
            let seen = look(child.id(), started)?;
            if long_run::in_time(at, seen.at) {
                say(&long_run::line(&seen));
                looks.push(seen);
            } else {
                say(&format!(
                    "vm-guest: long run: the look due at {} came at {} and does not count",
                    long_run::clock(at),
                    long_run::clock(seen.at)
                ));
            }
        }
        Ok(())
    });
    let printed = session
        .as_ref()
        .map(|run| run.printed.clone())
        .unwrap_or_default();
    let mut problems = complaints(session, "the time limit");
    if problems.is_empty() {
        problems.extend(long_run::drew(&printed, seconds, drawn_on).err());
        match long_run::verdict(&looks, seconds) {
            Ok(told) => say(&format!(
                "vm-guest: long run of {}: {told}",
                long_run::clock(seconds)
            )),
            Err(problem) => problems.push(problem),
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn look(bach: u32, started: Instant) -> Result<Sample, String> {
    let path = format!("/proc/{bach}/status");
    let status = fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let path = format!("/proc/{bach}/fd");
    let files = fs::read_dir(&path)
        .map_err(|e| format!("cannot list {path}: {e}"))?
        .count();
    long_run::sample(
        started.elapsed().as_secs(),
        &status,
        u64::try_from(files).unwrap_or(u64::MAX),
    )
}

pub fn as_planned(plugged: Vec<String>) -> Result<Vec<String>, String> {
    let expected = named(
        &PLUGGED
            .iter()
            .enumerate()
            .filter_map(|(index, plugged)| plugged.then_some(index))
            .collect::<Vec<_>>(),
    );
    if plugged == expected {
        Ok(plugged)
    } else {
        Err(format!(
            "VKMS shows {plugged:?} plugged in, not {expected:?}"
        ))
    }
}

fn first_lit(child: &mut Child, plugged: &[String]) -> Result<Vec<String>, String> {
    let started = Instant::now();
    let mut shown = Vec::new();
    while started.elapsed() < SETTLE {
        shown = lit(&parse_state(&read_state()?))?;
        if verdict(&shown, plugged, CRTCS).is_ok() || exited(child)? {
            break;
        }
        sleep(POLL);
    }
    verdict(&shown, plugged, CRTCS)?;
    say(&format!(
        "vm-guest: {} of {} screens lit: {}",
        shown.len(),
        plugged.len().min(CRTCS),
        shown.join(", ")
    ));
    Ok(shown)
}

fn guarded(bach: &Path, part: Part, first_problem: bool, restarts: usize) -> Result<(), String> {
    without_a_display()?;
    mount("configfs", CONFIGFS)?;
    mount("debugfs", DEBUGFS)?;
    runtime()?;
    without_the_lock_of_this_machine()?;
    match part {
        Part::Managed => screens(CRTCS_MANAGED)?,
        Part::Cards => two_cards::cards_with_one_screen()?,
        _ => screens(CRTCS)?,
    }
    let udevd = udev()?;
    let awake = match part {
        Part::Login => check(bach, part, first_problem, restarts),
        _ => seat(Path::new("seatd"), "root").and_then(|seatd| {
            let result = check(bach, part, first_problem, restarts);
            stop(seatd);
            result
        }),
    };
    let result = awake.and_then(|()| match part {
        Part::Sleep | Part::Announced | Part::Login => into_memory(bach, part, first_problem),
        Part::Plugging
        | Part::Settings
        | Part::Commanded
        | Part::Managed
        | Part::Restarts
        | Part::Locked
        | Part::Unused
        | Part::Cards => Ok(()),
    });
    stop(udevd);
    result
}

fn place_what_it_needs(
    root: &Path,
    program: &Path,
    folders: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let listed = Command::new("ldd")
        .arg(program)
        .output()
        .map_err(|e| format!("cannot start ldd: {e}"))?;
    for (expected, found) in needed(&String::from_utf8_lossy(&listed.stdout))? {
        place(root, &found, &expected)?;
        if let Some(folder) = expected.parent()
            && !folders.iter().any(|known| known == folder)
        {
            folders.push(folder.to_path_buf());
        }
    }
    Ok(())
}

fn write_inside(root: &Path, file: &str, text: &str) -> Result<(), String> {
    let file = inside(root, Path::new(file));
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    write(&file, text)
}

fn inside(root: &Path, path: &Path) -> PathBuf {
    root.join(path.strip_prefix("/").unwrap_or(path))
}

fn place(root: &Path, from: &Path, to: &Path) -> Result<(), String> {
    let to = inside(root, to);
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)
            .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    fs::copy(from, &to)
        .map(drop)
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

fn place_all(root: &Path, folder: &Path) -> Result<(), String> {
    let listing =
        fs::read_dir(folder).map_err(|e| format!("cannot list {}: {e}", folder.display()))?;
    for entry in listing {
        let path = entry
            .map_err(|e| format!("cannot list {}: {e}", folder.display()))?
            .path();
        if path.is_dir() {
            place_all(root, &path)?;
        } else if path.is_file() {
            place(root, &path, &path)?;
        }
    }
    Ok(())
}

pub fn installed(name: &str) -> Result<PathBuf, String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|folder| folder.join(name))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| format!("{name} is not installed"))
}

fn up() -> Result<Duration, String> {
    let text = fs::read_to_string(UPTIME).map_err(|e| format!("cannot read {UPTIME}: {e}"))?;
    uptime(&text).ok_or_else(|| format!("{UPTIME} holds no time: {text:?}"))
}

fn stop(mut helper: Child) {
    let _ = helper.kill();
    let _ = helper.wait();
}

pub fn enough(first_problem: bool, problems: &[String]) -> Result<(), String> {
    if first_problem && !problems.is_empty() {
        Err(problems.join("; "))
    } else {
        Ok(())
    }
}

fn check(bach: &Path, part: Part, first_problem: bool, restarts: usize) -> Result<(), String> {
    let problems = match part {
        Part::Plugging => plugging(bach, first_problem)?,
        Part::Settings => kept_and_placed(bach, first_problem)?,
        Part::Commanded => asked_with_bachctl(bach, first_problem)?,
        Part::Sleep => set_up_by_the_file(bach, first_problem)?,
        Part::Announced => beneath::beneath(bach, first_problem)?,
        Part::Managed => managed::managed(bach, first_problem)?,
        Part::Restarts => managed::restarts(bach, restarts)?,
        Part::Locked => locked::locked(bach, first_problem)?,
        Part::Unused => by_itself(bach, first_problem)?,
        Part::Login => login::login(bach)?,
        Part::Cards => two_cards::two_cards(bach, first_problem)?,
    };
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

fn plugging(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    let stop = |problems: &[String]| enough(first_problem, problems);
    let plugged = as_planned(connected()?)?;
    let home = active_vt()?;
    let mut problems = turned_away(bach)?;
    stop(&problems)?;
    write_settings(SETTINGS_FIRST)?;
    let first = session(bach, LONG_RUN, Ending::Signal("TERM"), NO_BUS, |child| {
        first_lit(child, &plugged)?;
        if console()? != GRAPHICS {
            return Err("the console is not in graphics mode while bach draws on it".to_string());
        }
        let mut app = App::start(child)?;
        app.window_answered()?;
        app.answered("bach lit the first screens")?;
        window_drawn(bach)?;
        app.paced_by_a_screen()?;
        let shown = lit(&parse_state(&read_state()?))?;
        shots_taken(bach, shown.len())?;
        app.outputs_told(&probe::outputs_line(
            shown.iter().map(|name| format!("{name} {SCREEN_MODE}")),
        ))?;
        asks_late()?;
        nonsense::sent()?;
        nothing_to_retry(bach)?;
        screens_off_and_on(bach, home, child, &mut app)?;
        app.answered("the screens were switched off and on again")?;
        locked_through(bach, home, child)?;
        app.answered("the session was unlocked")?;
        window_drawn(bach)?;
        let mut held = Vec::new();
        let mut sockets = PLUGGED;
        let there = listed_and_plugged(&Example::told(&["list"])?);
        let mut example = Some(Example::watches()?);
        STEPS.iter().try_for_each(|step| {
            take(step, home, child)?;
            if let Some(example) = example.take() {
                example.says_unplugged(&there)?;
            }
            app.answered(step.what)?;
            asked(bach, step)?;
            nothing_piles_up(&mut held, &mut sockets, step)
        })?;
        app.stop()
    });
    let unremarked = first
        .as_ref()
        .is_ok_and(|run| run.problem.is_none() && !run.printed.contains(DENIED_REMARK));
    let unread = first
        .as_ref()
        .is_ok_and(|run| !run.printed.contains(SETTINGS_READ));
    let unlocked_left = first
        .as_ref()
        .is_ok_and(|run| run.problem.is_none() && !run.printed.contains(LOCK_LEFT));
    let still = first
        .as_ref()
        .ok()
        .filter(|run| run.problem.is_none())
        .map(|run| stood_still(&run.printed))
        .unwrap_or_default();
    let unwritten = first
        .as_ref()
        .ok()
        .filter(|run| run.problem.is_none())
        .map(|run| nonsense::unwritten(&run.printed))
        .unwrap_or_default();
    problems.extend(ended(first, "a stop signal"));
    problems.extend(unwritten);
    match fs::read_to_string(BLACK_BOX) {
        Ok(recording) => problems.extend(unrecorded(&recording)),
        Err(error) => problems.push(format!("cannot read the black box {BLACK_BOX}: {error}")),
    }
    if unremarked {
        problems.push(
            "bach did not say that the kernel denied a display the seat gave back".to_string(),
        );
    }
    if unread {
        problems.push("bach did not say that it read its settings file".to_string());
    }
    if unlocked_left {
        problems.push(LOCK_LEFT_UNSAID.to_string());
    }
    problems.extend(still);
    problems.extend(unkept(&kept_copy(), SETTINGS_FIRST, "at its first start"));
    stop(&problems)?;
    plug(&UNPLUGGED)?;
    take_the_card_away()?;
    let bare = session(bach, NOTHING_RUN, Ending::Logout, NO_BUS, |child| {
        listening(child, &format!("when {}", NO_CARD.what))?;
        [NO_CARD, NO_SCREEN, FIRST_SCREEN]
            .iter()
            .try_for_each(|step| take(step, home, child))
    });
    let silent = bare
        .as_ref()
        .is_ok_and(|run| run.problem.is_none() && !run.printed.contains(NO_CARD_REMARK));
    problems.extend(ended(bare, "a logout"));
    if silent {
        problems.push("bach did not say that it waits for a graphics card".to_string());
    }
    Ok(problems)
}

fn drawn_by_the_gpu(bach: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    plug(BOTH_BY_THE_GPU.changes)?;
    forget_layouts()?;
    let sockets = parse_state(&read_state()?);
    let socket = |index: usize| {
        sockets
            .connectors
            .get(index)
            .map(|(name, _)| name.clone())
            .ok_or_else(|| format!("the card has no connector {index}"))
    };
    let (first, second) = (socket(0)?, socket(1)?);
    write_settings(SETTINGS)?;
    let (alone, resized) = (saved_anew(&first, &second), another_mode(&first, &second));
    let running = |wanted: bool, what: &str| {
        let started = Instant::now();
        loop {
            let modes = read_state().map(|state| modes_running(&state));
            let asked = modes
                .as_ref()
                .is_ok_and(|modes| *modes == [ASKED_OF_THE_LIT]);
            if modes.is_ok_and(|modes| modes.len() == 1) && asked == wanted {
                return Ok(());
            }
            if started.elapsed() >= SETTLE {
                return Err(format!("{what} within {} seconds", SETTLE.as_secs()));
            }
            sleep(POLL);
        }
    };
    let mut status = String::new();
    let run = session_told(
        bach,
        &["--draw", "gpu"],
        &[],
        REREADING_RUN,
        Ending::Signal("INT"),
        NO_BUS,
        |child| {
            reach(&BOTH_BY_THE_GPU, child)?;
            status = bachctl(bach, &["status"])?;
            let mut app = App::start_with_a_picture_of_the_card(child, bach)?;
            app.window_answered()?;
            drawn_on(
                bach,
                |drawn| drawn.iter().any(|pictures| *pictures > 0),
                "a lit screen draws an app's picture of the graphics card",
                "no lit screen drew an app's picture of the graphics card",
            )?;
            let window = recorded::Recording::of_a_window()?;
            window.shows_the_window()?;
            window.ends_with_its_line_in_the_status(bach)?;
            app.stop()?;
            loads_each_picture_once(bach)?;
            shots_taken(bach, 2)?;
            let recording = recorded::Recording::start()?;
            recording.shows_the_screen()?;
            drop(recording);
            recorded::with_a_picture_of_the_card(bach)?;
            save_settings(&alone)?;
            reach(&AFTER_THE_SAVE, child)?;
            running(false, GPU_SCREEN_ALONE)?;
            let before = blobs()?;
            save_settings(&resized)?;
            running(true, GPU_MODE_NOT_CHANGED)?;
            reach(&AFTER_THE_MODE, child)?;
            save_settings(&alone)?;
            running(false, GPU_MODE_NOT_BACK)?;
            reach(&AFTER_THE_SAVE, child)?;
            no_more_blobs(
                before,
                "a screen the GPU draws changed its mode and changed it back",
            )
        },
    );
    if let Ok(run) = &run {
        problems.extend(not_by_the_gpu(&run.printed, &status));
    }
    problems.extend(ended(run, "a stop signal"));
    Ok(problems)
}

pub fn not_by_the_gpu(printed: &str, status: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if !printed.contains(DRAWS_WITH_THE_GPU) {
        problems.push("bach did not say that it draws with the GPU".to_string());
    }
    if printed.contains(DRAWN_BY_THE_CPU) {
        problems.push(
            "bach drew a screen with the CPU although the GPU's drawing was there".to_string(),
        );
    }
    if printed.contains(CPU_FROM_NOW) {
        problems.push("bach gave up drawing with the GPU".to_string());
    }
    if !printed.contains(TAKES_CARD_PICTURES) {
        problems.push(
            "bach did not say that apps can hand over pictures of the graphics card".to_string(),
        );
    }
    if !status.contains(STATUS_BY_THE_GPU) {
        problems.push("bachctl status does not say that bach draws with the GPU".to_string());
    }
    problems
}

fn by_itself(bach: &Path, first_problem: bool) -> Result<Vec<String>, String> {
    guarded::knows_one_password()?;
    let mut problems = asleep::asleep(bach)?;
    if !first_problem || problems.is_empty() {
        problems.extend(unused::unused(bach)?);
    }
    Ok(problems)
}

const LOCK_LEFT: &str = "the lock program went away while the session is locked";
const LOCK_LEFT_UNSAID: &str =
    "bach did not say that the lock program went away while the session was locked";
const LOCK_HELD: &str = "lock: locked by its lock program\n";
fn without_the_lock_of_this_machine() -> Result<(), String> {
    LOCK_SERVICES
        .iter()
        .filter(|service| Path::new(service).exists())
        .try_for_each(|service| quiet(Command::new("mount").args(["--bind", "/dev/null", service])))
}

fn console() -> Result<i64, String> {
    let told = Command::new("python3")
        .args(["-c", CONSOLE_MODE])
        .output()
        .map_err(|e| format!("cannot start python3: {e}"))?;
    String::from_utf8_lossy(&told.stdout)
        .trim()
        .parse()
        .map_err(|_| "the kernel does not tell the mode of the console".to_string())
}

fn replug(child: &mut Child) -> Result<bool, String> {
    reach(&SECOND_START, child)?;
    let pulled = Instant::now();
    plug(PULLED.changes)?;
    reach(&PULLED, child)?;
    plug(BACK_SOON.changes)?;
    reach(&BACK_SOON, child)?;
    let took = pulled.elapsed();
    if took >= QUICK {
        say(&format!(
            "vm-guest: the replug took {} ms, too long to tell whether the place was kept",
            took.as_millis()
        ));
        return Ok(false);
    }
    let pulled = Instant::now();
    plug(PULLED.changes)?;
    reach(&PULLED, child)?;
    sleep(BETWEEN);
    plug(BACK_BETWEEN.changes)?;
    reach(&BACK_BETWEEN, child)?;
    let took = pulled.elapsed();
    if took >= BETWEEN_AT_MOST {
        say(&format!(
            "vm-guest: the second replug took {} ms, too long to tell whether the place was kept",
            took.as_millis()
        ));
        return Ok(false);
    }
    plug(PULLED.changes)?;
    reach(&PULLED, child)?;
    sleep(AWAY);
    plug(BACK_LATE.changes)?;
    reach(&BACK_LATE, child)?;
    plug(BESIDE.changes)?;
    reach(&BESIDE, child)?;
    let stood = Instant::now();
    while !remembers_both(&fs::read(LAYOUTS).unwrap_or_default()) {
        if stood.elapsed() >= REMEMBERED_WITHIN {
            return Err(format!(
                "bach did not write where the two screens stand into its memory within {} seconds",
                REMEMBERED_WITHIN.as_secs()
            ));
        }
        sleep(POLL);
    }
    Ok(true)
}

fn replug_past_the_kept_grace(child: &mut Child) -> Result<bool, String> {
    reach(&SECOND_START, child)?;
    let pulled = Instant::now();
    plug(PULLED.changes)?;
    reach(&PULLED, child)?;
    sleep(PAST_THE_KEPT_GRACE);
    plug(BACK_PAST_THE_KEPT_GRACE.changes)?;
    reach(&BACK_PAST_THE_KEPT_GRACE, child)?;
    let took = pulled.elapsed();
    if took >= QUICK {
        say(&format!(
            "vm-guest: the replug took {} ms, too long to tell whose grace period was used",
            took.as_millis()
        ));
        return Ok(false);
    }
    Ok(true)
}

const NOT_TAKEN: &str =
    " settings read again and not taken: Mistakes(1); the settings stay as they are #";

fn active_vt() -> Result<u32, String> {
    let text =
        fs::read_to_string(ACTIVE_VT).map_err(|e| format!("cannot read {ACTIVE_VT}: {e}"))?;
    text.trim()
        .strip_prefix("tty")
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| format!("{ACTIVE_VT} names no VT: {text:?}"))
}

fn switch(vt: u32) -> Result<(), String> {
    quiet(Command::new("python3").args(["-c", ACTIVATE_VT, &vt.to_string()]))?;
    let started = Instant::now();
    while active_vt()? != vt {
        if started.elapsed() >= SETTLE {
            return Err(format!("the switch to VT {vt} did not happen"));
        }
        sleep(POLL);
    }
    Ok(())
}

fn named(indexes: &[usize]) -> Vec<String> {
    let mut names: Vec<String> = indexes
        .iter()
        .map(|index| format!("Virtual-{}", index + 1))
        .collect();
    names.sort();
    names
}

fn udev() -> Result<Child, String> {
    let daemon = [
        "/usr/lib/systemd/systemd-udevd",
        "/lib/systemd/systemd-udevd",
    ]
    .into_iter()
    .find(|path| Path::new(path).is_file())
    .ok_or("systemd-udevd is not installed")?;
    let child = Command::new(daemon)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {daemon}: {e}"))?;
    quiet(Command::new("udevadm").args(["trigger", "--action=add"]))?;
    quiet(Command::new("udevadm").args(["settle", "--timeout=10"]))?;
    Ok(child)
}

fn seat(seatd: &Path, group: &str) -> Result<Child, String> {
    let _ = fs::remove_file(SEATD_SOCKET);
    let child = Command::new(seatd)
        .args(["-g", group])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start seatd: {e}"))?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        if Path::new(SEATD_SOCKET).exists() {
            return Ok(child);
        }
        sleep(Duration::from_millis(50));
    }
    Err("seatd did not start".to_string())
}

fn mount(kind: &str, target: &str) -> Result<(), String> {
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    if mounts
        .lines()
        .any(|line| line.split(' ').nth(1) == Some(target))
    {
        return Ok(());
    }
    quiet(Command::new("mount").args(["-t", kind, "none", target]))
}

fn quiet(command: &mut Command) -> Result<(), String> {
    let status = command
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed ({status})"))
    }
}

fn make(path: &Path) -> Result<(), String> {
    fs::create_dir(path).map_err(|e| format!("cannot create {}: {e}", path.display()))
}

fn write(path: &Path, value: &str) -> Result<(), String> {
    fs::write(path, value).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn link(target: &Path, at: &Path) -> Result<(), String> {
    symlink(target, at).map_err(|e| format!("cannot link {}: {e}", at.display()))
}

#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::io::IoSlice;
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bach_config::{MAX_OUTPUT_NAME_BYTES, Switch, Turned};
use bach_model::{GRACE, Grace, Point, Scale, Setting, Turn, Wanted};

use crate::wayland::Process;

pub mod changing;
mod json;
pub mod leaving;
pub mod profiles;
#[cfg(test)]
mod reading;
#[cfg(test)]
pub(crate) mod speaking;
pub mod spoken;
pub mod state;
pub mod tablets;
pub mod windows;

pub use bach_status::*;
use spoken::Speakers;

pub const ACCEPT_PER_TURN: usize = 4;
pub const ANSWER_PER_TURN: usize = 4;
pub const NAME_PREFIX: &str = "bach-";
pub const NAME_SUFFIX: &str = ".sock";
pub const ASKING_AT_ONCE: usize = 8;
pub const REQUEST_LONGEST: usize = 512;
pub const REQUEST_WITHIN: Duration = Duration::from_secs(1);
pub const UNKNOWN: &str = "Bach does not know this request\n";
pub const DONE: &str = "end of answer\n";
pub const UNCLEAR_WHO: &str = "name the monitor by the number of its place or by the name Bach gives it, as `bachctl status` shows them";
pub const NO_WM: &str = "this Bach runs no window manager: it has no Wayland socket";
pub const UNCLEAR_WM: &str = "Bach answers `wm`, `wm restart` and `wm take`";
pub const UNCLEAR_LOCK: &str =
    "Bach answers `lock`, `lock check`, `lock take` and `lock take plain`";
pub const NOTHING_TO_LOCK: &str = "this Bach takes no Wayland clients, so there is nothing to lock";
pub const NEVER_LOCKS: &str = "lock none";
pub const LOCK_NONE: &str = "`lock none` in config.kdl or safe mode switches that off";
pub const A_BLOCK_LOCKS: &str = "a `lock` block in config.kdl locks all the same";
pub const LOCKS_UNASKED: &str = "the settings have no `lock` line, and Bach locks by itself all the same, because the password of this account can open its lock";
pub const NO_LOCK_TO_TAKE: &str = "the settings have no `lock` block, and Bach's own lock could not be started; name a lock program, as in `bachctl lock take swaylock`";
pub const NOT_LOCKED: &str = "the session is not locked; `bachctl lock` locks it";
pub const NO_STARTER: &str = "Bach can start no program any more, because its starter is gone; name a lock program and bachctl starts it, as in `bachctl lock take swaylock`; the session stays locked";
pub const LOCK_HANDED: &str = "the lock is handed to the program that bachctl runs; it has 10 seconds to ask for it, and the session stays locked until that program opens it";
pub const LOCK_NOT_HANDED: &str = "the lock was not handed over, because something else took it meanwhile; the session stays locked, and `bachctl status` says who has the lock";
pub const LOCK_NOT_MADE: &str = "the lock was not handed over, and the session stays locked";
pub const LOCK_TAKEN_AGAIN: &str =
    "another `bachctl lock take` came before this one was answered; the session stays locked";
pub const LOCK_NOT_STARTED: &str = "the lock program could not be started; the session stays locked, and `bachctl status` says what Bach does next";
pub const LOCK_TAKEN_LATER: &str = "the machine is going to sleep; the lock program is started anew when it wakes up, and the session stays locked meanwhile";
pub const LOCK_TAKEN: &str = "the lock program of the settings is being started anew; the session stays locked meanwhile, and `bachctl status` says whether the program has the lock";
pub const OWN_LOCK_TAKEN: &str = "Bach's own lock is being started; the session stays locked meanwhile, and `bachctl status` says whether it has the lock";
pub const LOCK_SHOWN: &str = "the session is locked, and every lit screen shows it";
pub const LOCK_NOT_SHOWN: &str =
    "the session is locked and stays so, but not every lit screen showed the lock within 5 seconds";
pub const LOCK_OPENED: &str =
    "the session was locked and opened again before every lit screen showed the lock";
pub const LOCK_ASKED_BY_MANY: &str = "the session is locked, but too many programs wait to hear when every lit screen shows it; ask again in a moment";
pub const LOCK_NOT_CHECKED: &str =
    "the session is locked, and Bach can ask whether a lock would work only while it is open";
pub const LOCK_CHECKED_LATE: &str =
    "not every answer came within 45 seconds; `bachctl status` says what Bach knows";
pub const LOCK_CHECKED_BY_MANY: &str =
    "too many programs wait to hear whether the next lock would work; ask again in a moment";
pub const LOCK_SHOWN_WITHIN: Duration = Duration::from_secs(5);
pub const LOCKING_AT_ONCE: usize = 8;
pub const LOCK_CHECKED_WITHIN: Duration = Duration::from_secs(45);
pub const CHECKING_AT_ONCE: usize = 8;
pub const UNCLEAR_CONFIG: &str =
    "Bach answers `config show` and `config reload`; `bachctl config check` needs no Bach";
pub const SAFE_MODE_IGNORES: &str =
    "in safe mode Bach ignores the settings file and the copies of the settings that worked";
pub const NOTHING_WATCHED: &str = "Bach has no settings file to read in this run: neither XDG_CONFIG_HOME nor HOME names a folder, or its copies of the settings could not be kept";
pub const NOT_ASKED: &str = "Bach cannot be asked to read the settings file again in this run; it still reads the file again at each save";
pub const UNCLEAR_SETTING: &str =
    "say what to change: mode, scale, turned, flipped, position, screen, mirror or main";
pub const UNCLEAR_MODE: &str =
    "`mode` takes one text, as in `mode 2560x1440` or `mode 2560x1440@144`";
pub const UNCLEAR_SCALE: &str = "`scale` takes one of 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75 and 3";
pub const UNCLEAR_TURN: &str = "`turned` takes right, left, upside-down or upright";
pub const UNCLEAR_POSITION: &str = "`position` takes `x=` and `y=`, each one whole number from -1000000 to 1000000, as in `position x=2560 y=0`";
pub const UNCLEAR_SCREEN: &str = "`screen` takes off or on";
pub const UNCLEAR_MIRROR: &str = "`mirror` takes the name of the monitor to copy, or none";
pub const UNCLEAR_FLIP: &str = "`flipped` takes yes or no";
pub const UNCLEAR_MAIN: &str =
    "`main` takes only yes; to have another main screen, name that monitor";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Place(u64),
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Status,
    OutputRetry,
    ScreensOff,
    ScreensOn,
    Output(Who, Setting),
    Keep,
    Revert,
    ConfigShow,
    ConfigReload,
    Wm,
    WmRestart,
    WmTake,
    Lock,
    LockCheck,
    LockTake,
    LockTakeByHand,
    Screenshot,
    State,
    Windows,
    Logout(leaving::Leaving),
    Try(changing::Tried),
    Profiles,
    Profile(profiles::Asked),
    Unclear(&'static str),
}

pub fn request(line: &[u8]) -> Option<Request> {
    match line {
        b"status" => Some(Request::Status),
        b"output retry" => Some(Request::OutputRetry),
        b"screens off" => Some(Request::ScreensOff),
        b"screens on" => Some(Request::ScreensOn),
        b"keep" => Some(Request::Keep),
        b"revert" => Some(Request::Revert),
        b"config show" => Some(Request::ConfigShow),
        b"config reload" => Some(Request::ConfigReload),
        b"wm" => Some(Request::Wm),
        b"wm restart" => Some(Request::WmRestart),
        b"wm take" => Some(Request::WmTake),
        b"lock" => Some(Request::Lock),
        b"lock check" => Some(Request::LockCheck),
        b"lock take" => Some(Request::LockTake),
        b"lock take plain" => Some(Request::LockTakeByHand),
        b"screenshot" => Some(Request::Screenshot),
        b"profile" => Some(Request::Profiles),
        _ => {
            let line = std::str::from_utf8(line).ok()?;
            if let Some(line) = line.strip_prefix("profile ") {
                return Some(match profiles::asked(line) {
                    Some(asked) => Request::Profile(asked),
                    None => Request::Unclear(profiles::UNCLEAR),
                });
            }
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["output"] => Some(Request::Unclear(UNCLEAR_WHO)),
                ["output", who] => Some(Request::Unclear(match monitor(who) {
                    Some(_) => UNCLEAR_SETTING,
                    None => UNCLEAR_WHO,
                })),
                ["output", who, rest @ ..] => Some(output(who, rest)),
                ["config", ..] => Some(Request::Unclear(UNCLEAR_CONFIG)),
                ["wm", ..] => Some(Request::Unclear(UNCLEAR_WM)),
                ["lock", ..] => Some(Request::Unclear(UNCLEAR_LOCK)),
                _ => None,
            }
        }
    }
}

fn output(who: &str, rest: &[&str]) -> Request {
    let Some(who) = monitor(who) else {
        return Request::Unclear(UNCLEAR_WHO);
    };
    match setting(rest) {
        Ok(setting) => Request::Output(who, setting),
        Err(unclear) => Request::Unclear(unclear),
    }
}

fn monitor(word: &str) -> Option<Who> {
    let digits = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    if digits {
        return word
            .parse::<u64>()
            .ok()
            .filter(|place| *place > 0)
            .map(Who::Place);
    }
    let plain = (1..=MAX_OUTPUT_NAME_BYTES).contains(&word.len())
        && word.chars().all(|letter| !letter.is_control());
    plain.then(|| Who::Named(word.to_string()))
}

pub(crate) fn setting(words: &[&str]) -> Result<Setting, &'static str> {
    match words {
        ["mode", text] => bach_config::mode_written(text)
            .map(|mode| {
                Setting::Mode(Wanted {
                    width: mode.width,
                    height: mode.height,
                    refresh_mhz: mode.refresh_mhz,
                })
            })
            .ok_or(UNCLEAR_MODE),
        ["mode", ..] => Err(UNCLEAR_MODE),
        ["scale", text] => bach_config::scale_written(text)
            .and_then(Scale::new)
            .map(Setting::Scale)
            .ok_or(UNCLEAR_SCALE),
        ["scale", ..] => Err(UNCLEAR_SCALE),
        ["turned", "upright"] => Ok(Setting::Turn(Turn::Upright)),
        ["turned", text] => bach_config::turned_written(text)
            .map(|turned| {
                Setting::Turn(match turned {
                    Turned::Right => Turn::Right,
                    Turned::Left => Turn::Left,
                    Turned::UpsideDown => Turn::UpsideDown,
                })
            })
            .ok_or(UNCLEAR_TURN),
        ["turned", ..] => Err(UNCLEAR_TURN),
        ["position", x, y] => {
            let at = |word: &str, key: &str| {
                word.strip_prefix(key)
                    .and_then(bach_config::coordinate_written)
            };
            match (at(x, "x="), at(y, "y=")) {
                (Some(x), Some(y)) => Ok(Setting::Position(Point { x, y })),
                _ => Err(UNCLEAR_POSITION),
            }
        }
        ["position", ..] => Err(UNCLEAR_POSITION),
        ["screen", text] => match bach_config::switch_written(text) {
            Some(Switch::Off) => Ok(Setting::Off(true)),
            Some(Switch::On) => Ok(Setting::Off(false)),
            None => Err(UNCLEAR_SCREEN),
        },
        ["screen", ..] => Err(UNCLEAR_SCREEN),
        ["mirror", "none"] => Ok(Setting::Mirror(None)),
        ["mirror", name] => match monitor(name) {
            Some(Who::Named(name)) => Ok(Setting::Mirror(Some(name))),
            _ => Err(UNCLEAR_MIRROR),
        },
        ["mirror", ..] => Err(UNCLEAR_MIRROR),
        ["flipped", text] => bach_config::flipped_written(text)
            .map(Setting::Flip)
            .ok_or(UNCLEAR_FLIP),
        ["flipped", ..] => Err(UNCLEAR_FLIP),
        ["main", "yes"] => Ok(Setting::Main),
        ["main", ..] => Err(UNCLEAR_MAIN),
        _ => Err(UNCLEAR_SETTING),
    }
}

pub fn answered(text: &str) -> String {
    format!("{text}\n{DONE}")
}

pub fn settings_shown(used: Standing, grace: Grace, places: &[String]) -> String {
    let grace = match grace {
        Grace::Set(grace_ms) => format!("{grace_ms} (from the settings)"),
        Grace::Usual => format!("{GRACE} (the built-in value)"),
    };
    let mut text = format!("settings: {}\ngrace-period-ms {grace}\n", standing(used));
    for line in places {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(DONE);
    text
}

pub fn reading_again() -> String {
    format!(
        "the settings file is read again now; `bachctl status` tells whether Bach took it, and `bachctl config check` lists any mistakes\n{DONE}"
    )
}

pub fn reload_answer(asked: Option<Result<bool, &str>>) -> String {
    match asked {
        Some(Ok(true)) => reading_again(),
        Some(Ok(false)) => unclear(NOT_ASKED),
        Some(Err(why)) => unclear(why),
        None => unclear(NOTHING_WATCHED),
    }
}

pub fn not_watching(error: &str) -> String {
    format!(
        "the thread that watches the settings file did not start ({error}); Bach does not read the file again in this run"
    )
}

pub fn unclear(why: &str) -> String {
    format!("refused: {why}\n{DONE}")
}

pub fn failed(why: &str) -> String {
    format!("failed: {why}\n{DONE}")
}

pub fn retried(aside: usize) -> String {
    let told = match aside {
        0 => "no monitor is put aside; there is nothing to try again".to_string(),
        1 => "1 monitor that was put aside is tried again now".to_string(),
        more => format!("{more} monitors that were put aside are tried again now"),
    };
    format!("{told}\n{DONE}")
}

pub fn switched(off: bool, changed: bool) -> String {
    let told = match (off, changed) {
        (true, true) => {
            "the screens are asked off; `bachctl screens on` or a key press lights them again"
        }
        (true, false) => "the screens were asked off already",
        (false, true) => "the screens are asked on again",
        (false, false) => "the screens were not asked off",
    };
    format!("{told}\n{DONE}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Whole,
    More,
    TooLong,
}

pub fn hear(line: &mut Vec<u8>, more: &[u8]) -> Heard {
    let end = more.iter().position(|byte| *byte == b'\n');
    line.extend(more.iter().take(end.unwrap_or(more.len())));
    if line.len() > REQUEST_LONGEST {
        Heard::TooLong
    } else if end.is_some() {
        Heard::Whole
    } else {
        Heard::More
    }
}

pub fn wm_taken(told: &[(&str, String)]) -> String {
    handed(
        "the window manager's connection is handed to bachctl; the program it runs is the window manager until it ends",
        told,
    )
}

pub fn lock_taken(told: &[(&str, String)]) -> String {
    handed(LOCK_HANDED, told)
}

fn handed(said: &str, told: &[(&str, String)]) -> String {
    let mut text = said.to_string();
    let fits = |value: &String| !value.chars().any(char::is_control);
    if told.iter().all(|(_, value)| fits(value)) {
        for (name, value) in told {
            let _ = write!(text, "\ntold {name}={value}");
        }
    }
    answered(&text)
}

pub const NO_SERVER: &str = "this Bach takes no Wayland clients, so it draws no windows";
pub const SHOT_LOCKED: &str = "the session is locked";
pub const SHOT_UNSEEN: &str = "a window hidden from capture is on a screen";
pub const SHOT_NOTHING: &str = "no screen is lit";
pub const SHOT_HANDED: &str = "the screens' pictures are handed to bachctl";
pub const SHOT_BUSY: &str = "another screenshot is being taken";
pub const SHOT_SLOW: &str = "the graphics card did not finish copying the pictures in time";
pub const SHOT_MOST: u64 = 512 * 1024 * 1024;
pub const KEPT_LONGEST: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    pub screen: usize,
    pub place: Option<u64>,
    pub width: i32,
    pub height: i32,
    pub at: u64,
}

impl Shot {
    pub fn bytes(&self) -> u64 {
        let side = |side: i32| u64::try_from(side).unwrap_or(0);
        side(self.width)
            .saturating_mul(side(self.height))
            .saturating_mul(4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Latest {
    Nothing,
    Withheld,
    Picture { width: i32, height: i32 },
}

pub fn shots_of(screens: &[(Option<u64>, Latest)]) -> Result<Vec<Shot>, String> {
    if screens.is_empty() {
        return Err(SHOT_NOTHING.to_string());
    }
    let mut shots = Vec::new();
    let mut total: u64 = 0;
    for (index, (place, latest)) in screens.iter().enumerate() {
        let screen = index + 1;
        let (width, height) = match *latest {
            Latest::Nothing => {
                return Err(format!(
                    "screen {screen} has drawn no picture yet; ask again in a moment"
                ));
            }
            Latest::Withheld => {
                return Err(format!(
                    "the last picture of screen {screen} was drawn while the session was locked or with a window hidden from capture in it; ask again in a moment"
                ));
            }
            Latest::Picture { width, height } => (width, height),
        };
        let shot = Shot {
            screen,
            place: *place,
            width,
            height,
            at: total,
        };
        if shot.bytes() == 0 {
            return Err(format!("the last picture of screen {screen} has no size"));
        }
        total = total.saturating_add(shot.bytes());
        if total > SHOT_MOST {
            return Err(format!(
                "the pictures of screens 1 to {screen} are bigger than {} MiB together",
                SHOT_MOST / (1024 * 1024)
            ));
        }
        shots.push(shot);
    }
    Ok(shots)
}

pub fn shot(shots: &[Shot]) -> String {
    let mut text = format!("{SHOT_HANDED}\n");
    for shot in shots {
        let place = shot
            .place
            .map_or("-".to_string(), |place| place.to_string());
        let _ = writeln!(
            text,
            "screen {} place {place} {}x{} rgba",
            shot.screen, shot.width, shot.height
        );
    }
    text.push_str(DONE);
    text
}

pub fn not_shot(why: &str) -> String {
    unclear(&format!("no screenshot: {why}"))
}

pub fn shot_remark(screens: usize) -> String {
    format!("the pictures of {screens} screens were copied for a screenshot bachctl asked for")
}

pub fn capture_remark(places: &std::collections::BTreeSet<u64>) -> String {
    if places.is_empty() {
        return "no app captures a screen any more".to_string();
    }
    let places: Vec<String> = places.iter().map(u64::to_string).collect();
    format!(
        "an app captures the screens of places {}",
        places.join(", ")
    )
}

pub fn window_capture_remark(windows: usize) -> String {
    match windows {
        0 => "no app captures a window any more".to_string(),
        1 => "an app captures a window".to_string(),
        more => format!("apps capture {more} windows"),
    }
}

pub fn wm_not_taken(why: &str) -> String {
    unclear(&format!(
        "the window manager's connection could not be made: {why}"
    ))
}

pub fn wm_restarted(configured: bool, ended: bool, failed: Option<&str>) -> String {
    match (configured, ended, failed) {
        (true, true, None) => {
            answered("the running window manager is ended and a new one is started")
        }
        (true, false, None) => answered("the window manager is started"),
        (true, true, Some(why)) => unclear(&format!(
            "the running window manager is ended, but a new one could not be started: {why}"
        )),
        (true, false, Some(why)) => {
            unclear(&format!("the window manager could not be started: {why}"))
        }
        (false, true, _) => {
            answered("the window manager is ended; none is started, since the settings name none")
        }
        (false, false, _) => answered("the settings name no window manager; nothing to start"),
    }
}

pub fn socket_path(runtime: &Path, wayland: &str) -> PathBuf {
    runtime.join(format!("{NAME_PREFIX}{wayland}{NAME_SUFFIX}"))
}

pub struct Control {
    listener: UnixListener,
    path: PathBuf,
    entry: (u64, u64),
    asking: Vec<Asking>,
    kept: Option<Asking>,
    locking: Vec<Asking>,
    checking: Vec<Asking>,
    taking: Option<Asking>,
    speakers: Speakers,
}

struct Asking {
    stream: UnixStream,
    since: Instant,
    line: Vec<u8>,
    rest: Vec<u8>,
}

enum Listened {
    Asked,
    Silent,
    Gone,
}

impl Asking {
    fn listen(&mut self) -> Listened {
        let mut more = [0_u8; REQUEST_LONGEST + 1];
        match self.stream.read(&mut more) {
            Ok(0) => Listened::Gone,
            Ok(read) => {
                let more = more.get(..read).unwrap_or_default();
                let mut rest = more.splitn(2, |byte| *byte == b'\n').skip(1);
                self.rest = rest.next().unwrap_or_default().to_vec();
                match hear(&mut self.line, more) {
                    Heard::Whole => Listened::Asked,
                    Heard::More => Listened::Silent,
                    Heard::TooLong => Listened::Gone,
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Listened::Silent
            }
            Err(_) => Listened::Gone,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Nothing,
    Stale,
    Live,
    Other(String),
}

pub fn look(path: &Path) -> Found {
    let shown = path.display();
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Found::Nothing,
        Err(error) => return Found::Other(format!("cannot look at {shown}: {error}")),
    };
    if !meta.file_type().is_socket() {
        return Found::Other(format!(
            "something that is not a socket sits at {shown}, and Bach leaves it alone"
        ));
    }
    let probe = rustix::net::socket_with(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        rustix::net::SocketFlags::NONBLOCK | rustix::net::SocketFlags::CLOEXEC,
        None,
    )
    .and_then(|socket| {
        let address = rustix::net::SocketAddrUnix::new(path)?;
        rustix::net::connect(&socket, &address)
    });
    match probe {
        Ok(()) => Found::Live,
        Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INPROGRESS) => Found::Live,
        Err(rustix::io::Errno::CONNREFUSED) => Found::Stale,
        Err(error) => Found::Other(format!("cannot tell whether {shown} is in use: {error}")),
    }
}

impl Control {
    pub fn bind(path: PathBuf) -> Result<Control, String> {
        let shown = path.display();
        match look(&path) {
            Found::Nothing => {}
            Found::Stale => std::fs::remove_file(&path)
                .map_err(|e| format!("cannot take away the dead socket {shown}: {e}"))?,
            Found::Live => return Err(format!("{shown} is in use by another Bach")),
            Found::Other(why) => return Err(why),
        }
        let listener =
            UnixListener::bind(&path).map_err(|e| format!("cannot open {shown}: {e}"))?;
        let meta =
            std::fs::symlink_metadata(&path).map_err(|e| format!("cannot look at {shown}: {e}"))?;
        let control = Control {
            listener,
            entry: (meta.dev(), meta.ino()),
            path: path.clone(),
            asking: Vec::new(),
            kept: None,
            locking: Vec::new(),
            checking: Vec::new(),
            taking: None,
            speakers: Speakers::new(),
        };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("cannot keep {shown} to its owner: {e}"))?;
        control
            .listener
            .set_nonblocking(true)
            .map_err(|e| format!("cannot make {shown} non-blocking: {e}"))?;
        Ok(control)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn listening(&self) -> io::Result<UnixListener> {
        self.listener.try_clone()
    }

    #[cfg(test)]
    pub fn keeps(&self) -> bool {
        self.kept.is_some()
    }

    pub fn answer_kept(
        &mut self,
        answer: impl FnOnce() -> Answer,
        clock: impl FnOnce() -> Instant,
    ) -> bool {
        let Some(kept) = self.kept.take() else {
            return false;
        };
        let answer = answer();
        clock().saturating_duration_since(kept.since) < KEPT_LONGEST
            && reply(kept.stream, answer).is_ok()
    }

    pub fn lock_seen(&mut self, seen: LockSeen, now: Instant) {
        for asking in std::mem::take(&mut self.locking) {
            let until = asking.since + LOCK_SHOWN_WITHIN;
            let late = match seen {
                LockSeen::Shown { since } => since >= until,
                LockSeen::NotYet | LockSeen::Open => now >= until,
            };
            let told = match seen {
                LockSeen::Shown { .. } if late => failed(LOCK_NOT_SHOWN),
                LockSeen::Shown { .. } => answered(LOCK_SHOWN),
                LockSeen::Open => failed(LOCK_OPENED),
                LockSeen::NotYet if late => failed(LOCK_NOT_SHOWN),
                LockSeen::NotYet => {
                    self.locking.push(asking);
                    continue;
                }
            };
            let _ = reply(asking.stream, told.into());
        }
    }

    pub fn checks_until(&self) -> Option<Instant> {
        let since = self.checking.iter().map(|asking| asking.since).min();
        since.map(|since| since + LOCK_CHECKED_WITHIN)
    }

    pub fn lock_checked(
        &mut self,
        checked: impl FnOnce() -> LockChecked,
        status: impl FnOnce() -> String,
        now: Instant,
    ) {
        if self.checking.is_empty() {
            return;
        }
        let answer = match checked() {
            LockChecked::Asked(who) => Some(format!("{who}\n{}{DONE}", status())),
            LockChecked::Not(why) => Some(failed(&why)),
            LockChecked::NotYet => None,
        };
        for asking in std::mem::take(&mut self.checking) {
            let late = now >= asking.since + LOCK_CHECKED_WITHIN;
            let too_late = || late.then(|| failed(LOCK_CHECKED_LATE));
            match answer.clone().or_else(too_late) {
                Some(told) => {
                    let _ = reply(asking.stream, told.into());
                }
                None => self.checking.push(asking),
            }
        }
    }

    pub fn lock_handed(&mut self, answer: impl FnOnce() -> Answer) -> Option<Process> {
        let taking = self.taking.take()?;
        match Process::behind(taking.stream.as_fd()) {
            Ok(process) => reply(taking.stream, answer()).ok().map(|()| process),
            Err(error) => {
                let why =
                    format!("{LOCK_NOT_MADE}: Bach cannot see the process that asks: {error}");
                let _ = reply(taking.stream, failed(&why).into());
                None
            }
        }
    }

    pub fn lock_not_handed(&mut self, why: &str) {
        if let Some(taking) = self.taking.take() {
            let _ = reply(taking.stream, failed(why).into());
        }
    }

    pub fn serve(&mut self, now: Instant, mut answer: impl FnMut(Request) -> Said) -> Served {
        let mut served = Served::default();
        if self
            .kept
            .as_ref()
            .is_some_and(|kept| now.saturating_duration_since(kept.since) >= KEPT_LONGEST)
        {
            self.kept = None;
            served.unanswered += 1;
        }
        let owner = rustix::process::getuid();
        for _ in 0..ACCEPT_PER_TURN {
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => {
                    served.failed = Some(error.to_string());
                    break;
                }
            };
            let allowed = rustix::net::sockopt::socket_peercred(stream.as_fd())
                .is_ok_and(|peer| peer.uid == owner);
            if !allowed {
                served.refused += 1;
                continue;
            }
            if stream.set_nonblocking(true).is_err() {
                served.unanswered += 1;
                continue;
            }
            if self.asking.len() >= ASKING_AT_ONCE {
                self.asking.remove(0);
                served.unanswered += 1;
            }
            self.asking.push(Asking {
                stream,
                since: now,
                line: Vec::new(),
                rest: Vec::new(),
            });
        }
        let mut held = Vec::new();
        let mut replies = 0;
        for mut asking in std::mem::take(&mut self.asking) {
            if now.saturating_duration_since(asking.since) >= REQUEST_WITHIN {
                served.unanswered += 1;
                continue;
            }
            if replies >= ANSWER_PER_TURN {
                held.push(asking);
                continue;
            }
            match asking.listen() {
                Listened::Asked if spoken::greets(&asking.line) => {
                    replies += 1;
                    let Asking {
                        stream, line, rest, ..
                    } = asking;
                    if self.speakers.greet(stream, &line, rest, now) {
                        served.greeted += 1;
                    } else {
                        served.turned_away += 1;
                    }
                }
                Listened::Asked => {
                    replies += 1;
                    let known = request(&asking.line);
                    let heard = known.is_some();
                    let checked_by_many = self.checking.len() >= CHECKING_AT_ONCE;
                    let said = match known {
                        None => format!("{UNKNOWN}{DONE}").into(),
                        Some(Request::LockCheck) if checked_by_many => {
                            failed(LOCK_CHECKED_BY_MANY).into()
                        }
                        Some(known) => answer(known),
                    };
                    let said = match said {
                        Said::Now(said) => said,
                        Said::Told(told) => told.into(),
                        Said::Tried(done) => changing::answer(done).into(),
                        Said::Locking if self.locking.len() < LOCKING_AT_ONCE => {
                            asking.since = now;
                            self.locking.push(asking);
                            served.kept += 1;
                            continue;
                        }
                        Said::Locking => failed(LOCK_ASKED_BY_MANY).into(),
                        Said::Checking => {
                            asking.since = now;
                            self.checking.push(asking);
                            served.kept += 1;
                            continue;
                        }
                        Said::Taking => {
                            asking.since = now;
                            if let Some(before) = self.taking.replace(asking) {
                                let _ = reply(before.stream, failed(LOCK_TAKEN_AGAIN).into());
                            }
                            served.kept += 1;
                            continue;
                        }
                        Said::Later => {
                            asking.since = now;
                            if self.kept.replace(asking).is_some() {
                                served.unanswered += 1;
                            }
                            served.kept += 1;
                            continue;
                        }
                    };
                    match (reply(asking.stream, said), heard) {
                        (Ok(()), true) => served.answered += 1,
                        (Ok(()), false) => served.unknown += 1,
                        (Err(_), _) => served.unanswered += 1,
                    }
                }
                Listened::Silent => held.push(asking),
                Listened::Gone => served.unanswered += 1,
            }
        }
        self.asking = held;
        self.speakers.serve(now, &mut answer);
        served.waiting = self.asking.len().saturating_add(self.speakers.count());
        served
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        let ours = std::fs::symlink_metadata(&self.path)
            .is_ok_and(|meta| (meta.dev(), meta.ino()) == self.entry);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Served {
    pub answered: usize,
    pub unknown: usize,
    pub refused: usize,
    pub unanswered: usize,
    pub kept: usize,
    pub greeted: usize,
    pub turned_away: usize,
    pub waiting: usize,
    pub failed: Option<String>,
}

pub struct Answer {
    pub text: String,
    pub handed: Option<OwnedFd>,
}

impl From<String> for Answer {
    fn from(text: String) -> Answer {
        Answer { text, handed: None }
    }
}

pub enum Said {
    Now(Answer),
    Told(String),
    Tried(Result<changing::Done, changing::No>),
    Later,
    Locking,
    Checking,
    Taking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockSeen {
    Shown { since: Instant },
    NotYet,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockChecked {
    Asked(String),
    NotYet,
    Not(String),
}

impl From<Answer> for Said {
    fn from(answer: Answer) -> Said {
        Said::Now(answer)
    }
}

impl From<String> for Said {
    fn from(text: String) -> Said {
        Said::Now(text.into())
    }
}

fn reply(mut stream: UnixStream, answer: Answer) -> io::Result<()> {
    let bytes = answer.text.as_bytes();
    let sent = match &answer.handed {
        None => 0,
        Some(handed) => {
            let fds = [handed.as_fd()];
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
            if !ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&fds)) {
                return Err(io::Error::other("no room to hand over the connection"));
            }
            rustix::net::sendmsg(
                &stream,
                &[IoSlice::new(bytes)],
                &mut ancillary,
                rustix::net::SendFlags::NOSIGNAL,
            )?
        }
    };
    if answer.handed.is_some() && sent == 0 {
        return Err(io::Error::from(io::ErrorKind::WriteZero));
    }
    stream.write_all(bytes.get(sent..).unwrap_or_default())?;
    stream.shutdown(std::net::Shutdown::Both)
}

#[cfg(test)]
mod tests;

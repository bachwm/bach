mod choosing;
mod crab;
mod doctor;
mod init;
mod json;
mod leaving;
mod login;
mod logout;
mod look;
mod map;

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, IoSliceMut, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

use bach_status::{END, Status};
use doctor::shown;
use leaving::Places;
use look::Look;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags};
use rustix::termios::tcgetwinsize;

const USAGE: &str = "usage: bachctl status [--socket PATH]\n       bachctl doctor [--all] [--socket PATH]\n       bachctl doctor report [--socket PATH]\n       bachctl state|watch [--version N] [--socket PATH]\n       bachctl output retry [--socket PATH]\n       bachctl output PLACE|NAME mode WxH[@HZ] | scale S | turned right|left|upside-down|upright\n                                 | position x=X y=Y | screen off|on | flipped yes|no\n                                 | mirror NAME|none | main yes [--socket PATH]\n       bachctl keep|revert [--socket PATH]\n       bachctl profile [--socket PATH]\n       bachctl profile use NAME|--automatic [--socket PATH]\n       bachctl profile save|show|delete NAME [--socket PATH]\n       bachctl profile rename NAME NEW-NAME [--socket PATH]\n       bachctl config init\n       bachctl config check [FILE]\n       bachctl config show|reload [--socket PATH]\n       bachctl screens off|on [--socket PATH]\n       bachctl wm [restart] [--socket PATH]\n       bachctl wm take [--socket PATH] PROGRAM [ARGS...]\n       bachctl lock [check|take] [--socket PATH]\n       bachctl lock take [--contract plain] [--socket PATH] PROGRAM [ARGS...]\n       bachctl logout [--anyway] [--socket PATH]\n       bachctl screenshot [FOLDER] [--socket PATH]\n       bachctl choose [--socket PATH]\n       bachctl login setup gui|tui\n       bachctl crab\n       bachctl --version";
const WAIT: Duration = Duration::from_secs(2);
const LOCK_WAIT: Duration = Duration::from_secs(8);
const LONGEST: u64 = 64 * 1024;
const STATE_LONGEST: u64 = 1024 * 1024;
const OTHER_BACH: &str = "the Bach that runs is of another version than this bachctl, so its answer cannot be read; save your work, leave Bach and start it again";
const FIRST_SOCKET: &str = "wayland-1";
const SOCKETS_MOST: usize = 64;
const STATUS: &str = "status\n";
const STATUS_WAIT: Duration = Duration::from_secs(1);
const RETRY: &str = "output retry\n";
const SCREENS_OFF: &str = "screens off\n";
const SCREENS_ON: &str = "screens on\n";
const DONE: &str = "end of answer\n";
const REFUSED: &str = "refused: ";
const FAILED: &str = "failed: ";
const CONFIG_ASKED: [&str; 2] = ["show", "reload"];
const NAME_LONGEST: usize = 128;
const NO_PROFILE_NAME: &str = "this cannot be the name of a screen profile: a name is 1 to 32 letters, digits, spaces, `.`, `_`, `+` and `-`";
const SETTINGS_FILE: &str = "bach/config.kdl";
const O_NONBLOCK: i32 = 0o4000;
const DOES_NOT_KNOW: &str = " does not know this request\n";
const TAKE: &str = "wm take\n";
const LOCK: &str = "lock\n";
const LOCK_TAKE: &str = "lock take\n";
const LOCK_TAKE_PLAIN: &str = "lock take plain\n";
const PLAIN: &str = "plain";
const LOCK_HANDED: &str = "the lock is handed to the program that bachctl runs";
const HANDED: &str = "the window manager's connection is handed to bachctl";
const TOLD: [&str; 7] = [
    "BACH_SOCKET",
    "WAYLAND_DISPLAY",
    "XDG_RUNTIME_DIR",
    "DISPLAY",
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
    "ELECTRON_OZONE_PLATFORM_HINT",
];
const NOT_KEPT: [&str; 3] = ["WAYLAND_DISPLAY", "DISPLAY", "BACH_SOCKET"];
const STATE: &str = "state\n";
const NO_SUCH_VERSION: &str = "{\"refused\":{\"code\":\"version\",";
const WATCH: &str = "watch\n";
const NEXT: &str = "next\n";
const STATE_BEGINS: &str = "{\"state\":";
const FIRST_VERSION: u32 = 1;
const VERSION_DIGITS: usize = 9;
const SCREENSHOT: &str = "screenshot\n";
const SHOT_HANDED: &str = "the screens' pictures are handed to bachctl";
const SHOT_WAIT: Duration = Duration::from_secs(10);
const SHOT_SIDE: u32 = 16384;
const SHOTS_MOST: usize = 16;
const SHOT_BYTES_MOST: u64 = 512 * 1024 * 1024;
const SHOT_NAMES_TRIED: u32 = 16;

struct Handing {
    request: &'static str,
    said: &'static str,
    what: &'static str,
    thing: &'static str,
    within: Duration,
}

const TAKING: Handing = Handing {
    request: TAKE,
    said: HANDED,
    what: "the window manager's connection",
    thing: "connection",
    within: WAIT,
};

const TAKING_THE_LOCK: Handing = Handing {
    request: LOCK_TAKE_PLAIN,
    said: LOCK_HANDED,
    what: "the lock",
    thing: "connection",
    within: LOCK_WAIT,
};

const SHOOTING: Handing = Handing {
    request: SCREENSHOT,
    said: SHOT_HANDED,
    what: "the screens' pictures",
    thing: "pictures",
    within: SHOT_WAIT,
};
const FIRST_READ: usize = 4096;
const MEASURED_FOR: Duration = Duration::from_secs(5);
const STEPS: u32 = 10;
const BAR: u16 = 42;
const NEW_ISSUE: &str = "https://github.com/bachwm/bach/issues/new?template=bug.md";

#[derive(Debug, PartialEq, Eq)]
enum Ask {
    Status(Option<PathBuf>),
    Doctor(bool, Option<PathBuf>),
    Report(Option<PathBuf>),
    State(u32, Option<PathBuf>),
    Watch(u32, Option<PathBuf>),
    Retry(Option<PathBuf>),
    Screens(bool, Option<PathBuf>),
    Lock(Option<PathBuf>),
    LockCheck(Option<PathBuf>),
    Line(String, Option<PathBuf>),
    Logout(bool, Option<PathBuf>),
    Check(Option<PathBuf>),
    Take(Option<PathBuf>, String, Vec<String>),
    TakeTheLock(Option<PathBuf>, String, Vec<String>),
    Screenshot(PathBuf, Option<PathBuf>),
    Choose(Option<PathBuf>),
    Login(login::Kind),
    Init,
    Crab,
    MayGo,
    Help,
}

impl Ask {
    fn reaches(&self) -> Option<Option<PathBuf>> {
        match self {
            Ask::State(_, given)
            | Ask::Watch(_, given)
            | Ask::Retry(given)
            | Ask::Screens(_, given)
            | Ask::Lock(given)
            | Ask::Line(_, given)
            | Ask::Logout(_, given)
            | Ask::Take(given, ..)
            | Ask::TakeTheLock(given, ..)
            | Ask::Screenshot(_, given)
            | Ask::Choose(given) => Some(given.clone()),
            Ask::Status(_)
            | Ask::Doctor(..)
            | Ask::Report(_)
            | Ask::LockCheck(_)
            | Ask::Check(_)
            | Ask::Init
            | Ask::Crab
            | Ask::MayGo
            | Ask::Login(_)
            | Ask::Help => None,
        }
    }
}

fn parse(args: &[String]) -> Result<Ask, String> {
    if let [first, second, rest @ ..] = args
        && first == "wm"
        && second == "take"
    {
        let (given, command) = match rest {
            [flag, path, command @ ..] if flag == "--socket" => {
                (Some(PathBuf::from(path)), command)
            }
            command => (None, command),
        };
        return match command {
            [program, args @ ..] if !program.is_empty() && !program.starts_with("--") => {
                Ok(Ask::Take(given, program.clone(), args.to_vec()))
            }
            _ => Err(USAGE.to_string()),
        };
    }
    if let [first, second, rest @ ..] = args
        && first == "lock"
        && second == "take"
    {
        return lock_taken_by(rest);
    }
    let (words, given) = match args {
        [words @ .., flag, path] if flag == "--socket" => (words, Some(PathBuf::from(path))),
        words => (words, None),
    };
    match words {
        [word] if word == "status" => Ok(Ask::Status(given)),
        [word] if word == "doctor" => Ok(Ask::Doctor(false, given)),
        [word, flag] if word == "doctor" && flag == "--all" => Ok(Ask::Doctor(true, given)),
        [first, second] if first == "doctor" && second == "report" => Ok(Ask::Report(given)),
        [word] if word == "state" => Ok(Ask::State(FIRST_VERSION, given)),
        [word] if word == "watch" => Ok(Ask::Watch(FIRST_VERSION, given)),
        [word, flag, version] if word == "watch" && flag == "--version" => {
            Ok(Ask::Watch(version_written(version)?, given))
        }
        [word, flag, version] if word == "state" && flag == "--version" => {
            Ok(Ask::State(version_written(version)?, given))
        }
        [first, second] if first == "output" && second == "retry" => Ok(Ask::Retry(given)),
        [first, second] if first == "screens" && second == "off" => Ok(Ask::Screens(true, given)),
        [first, second] if first == "screens" && second == "on" => Ok(Ask::Screens(false, given)),
        [word] if word == "keep" || word == "revert" => Ok(Ask::Line(format!("{word}\n"), given)),
        [word] if word == "wm" => Ok(Ask::Line("wm\n".to_string(), given)),
        [word] if word == "lock" => Ok(Ask::Lock(given)),
        [first, second] if first == "lock" && second == "check" => Ok(Ask::LockCheck(given)),
        [word] if word == "logout" => Ok(Ask::Logout(false, given)),
        [word, flag] if word == "logout" && flag == "--anyway" => Ok(Ask::Logout(true, given)),
        [word] if word == "choose" => Ok(Ask::Choose(given)),
        [word] if word == "screenshot" => Ok(Ask::Screenshot(PathBuf::from("."), given)),
        [word, folder]
            if word == "screenshot" && !folder.is_empty() && !folder.starts_with("--") =>
        {
            Ok(Ask::Screenshot(PathBuf::from(folder), given))
        }
        [first, second] if first == "wm" && second == "restart" => {
            Ok(Ask::Line("wm restart\n".to_string(), given))
        }
        [first, rest @ ..] if first == "profile" => Ok(Ask::Line(profile_line(rest)?, given)),
        [first, second] if first == "config" && CONFIG_ASKED.contains(&second.as_str()) => {
            Ok(Ask::Line(format!("config {second}\n"), given))
        }
        [first, second] if given.is_none() && first == "config" && second == "init" => {
            Ok(Ask::Init)
        }
        [first, second] if given.is_none() && first == "config" && second == "check" => {
            Ok(Ask::Check(None))
        }
        [first, second, file]
            if given.is_none() && first == "config" && second == "check" && !file.is_empty() =>
        {
            Ok(Ask::Check(Some(PathBuf::from(file))))
        }
        [first, who, kind, values @ ..] if first == "output" && !values.is_empty() => {
            let all = [who.as_str(), kind.as_str()]
                .into_iter()
                .chain(values.iter().map(String::as_str));
            let mut line = String::from("output");
            for word in all {
                if word.is_empty() || word.contains(char::is_whitespace) || word.starts_with("--") {
                    return Err(USAGE.to_string());
                }
                line.push(' ');
                line.push_str(word);
            }
            line.push('\n');
            Ok(Ask::Line(line, given))
        }
        [first, second, kind] if given.is_none() && first == "login" && second == "setup" => {
            let kind = login::Kind::named(kind).ok_or_else(|| USAGE.to_string())?;
            Ok(Ask::Login(kind))
        }
        [word] if given.is_none() && word == "crab" => Ok(Ask::Crab),
        [word] if given.is_none() && word == "may-go" => Ok(Ask::MayGo),
        [flag] if given.is_none() && (flag == "--help" || flag == "-h") => Ok(Ask::Help),
        _ => Err(USAGE.to_string()),
    }
}

fn profile_line(words: &[String]) -> Result<String, String> {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (asked, names) = match words.as_slice() {
        [] => return Ok("profile\n".to_string()),
        ["use", "--automatic"] => return Ok("profile automatic\n".to_string()),
        [asked @ ("use" | "save" | "show" | "delete"), names @ ..] if names.len() == 1 => {
            (asked, names)
        }
        [asked @ "rename", names @ ..] if names.len() == 2 => (asked, names),
        _ => return Err(USAGE.to_string()),
    };
    let mut line = format!("profile {asked}");
    for name in names {
        if name.is_empty() || name.starts_with("--") {
            return Err(USAGE.to_string());
        }
        if name.contains('"') || name.contains(char::is_control) || name.len() > NAME_LONGEST {
            return Err(NO_PROFILE_NAME.to_string());
        }
        line.push_str(&format!(" \"{name}\""));
    }
    line.push('\n');
    Ok(line)
}

fn lock_taken_by(mut words: &[String]) -> Result<Ask, String> {
    let (mut given, mut contract) = (None, None);
    while let [flag, value, rest @ ..] = words {
        let known = match flag.as_str() {
            "--socket" => given.replace(PathBuf::from(value)).is_none(),
            "--contract" => contract.replace(value).is_none(),
            _ => break,
        };
        if !known {
            return Err(USAGE.to_string());
        }
        words = rest;
    }
    if let Some(contract) = contract.filter(|contract| *contract != PLAIN) {
        return Err(format!(
            "bachctl cannot hand the lock over with the contract `{contract}`, only with `{PLAIN}`: the program checks the password itself"
        ));
    }
    match words {
        [] if contract.is_none() => Ok(Ask::Line(LOCK_TAKE.to_string(), given)),
        [program, args @ ..] if !program.is_empty() && !program.starts_with("--") => {
            Ok(Ask::TakeTheLock(given, program.clone(), args.to_vec()))
        }
        _ => Err(USAGE.to_string()),
    }
}

fn version_written(word: &str) -> Result<u32, String> {
    let plain = (1..=VERSION_DIGITS).contains(&word.len())
        && word.bytes().all(|byte| byte.is_ascii_digit())
        && !word.starts_with('0');
    word.parse()
        .ok()
        .filter(|_| plain)
        .ok_or_else(|| USAGE.to_string())
}

fn socket(runtime: Option<OsString>, wayland: Option<OsString>) -> Result<PathBuf, String> {
    let runtime = runtime
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("XDG_RUNTIME_DIR is not set; give the socket with --socket PATH")?;
    let wayland = match wayland.filter(|name| !name.is_empty()) {
        None => return the_one_running(runtime),
        Some(name) => name
            .into_string()
            .ok()
            .filter(|name| !name.contains('/'))
            .ok_or(
                "WAYLAND_DISPLAY is not a plain socket name; give the socket with --socket PATH",
            )?,
    };
    Ok(runtime.join(format!("bach-{wayland}.sock")))
}

fn the_one_running(runtime: PathBuf) -> Result<PathBuf, String> {
    let first = runtime.join(format!("bach-{FIRST_SOCKET}.sock"));
    let mut sockets = sockets_in(&runtime);
    if sockets.len() > 1 {
        sockets = within(&runtime, WAIT, move || {
            sockets.retain(|path| UnixStream::connect(path).is_ok());
            Ok(sockets)
        })?;
    }
    match sockets.as_slice() {
        [] => Ok(first),
        [one] => Ok(one.clone()),
        several => {
            let mut text = "more than one Bach runs here; name one with --socket:".to_string();
            for path in several {
                text.push_str(&format!("\n  --socket {}", path.display()));
            }
            Err(text)
        }
    }
}

fn sockets_in(runtime: &Path) -> Vec<PathBuf> {
    let mut sockets: Vec<PathBuf> = std::fs::read_dir(runtime)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let number = name
                .to_str()
                .and_then(|name| name.strip_prefix("bach-wayland-")?.strip_suffix(".sock"));
            number.is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
            }) && entry.file_type().is_ok_and(|kind| kind.is_socket())
        })
        .map(|entry| entry.path())
        .take(SOCKETS_MOST)
        .collect();
    sockets.sort();
    sockets
}

fn settings_file() -> Result<PathBuf, String> {
    let folder = bach_file::of_settings(|name| std::env::var_os(name));
    let file = folder.map(|folder| folder.join(SETTINGS_FILE));
    file.ok_or_else(|| {
        "neither XDG_CONFIG_HOME nor HOME names a folder; give the file with `bachctl config check FILE`"
            .to_string()
    })
}

fn check(path: &Path) -> Result<String, String> {
    let shown = path.display();
    let bytes = bach_file::read(path)?.ok_or_else(|| format!("{shown}: no such file"))?;
    match bach_config::read(&bytes) {
        Ok(_) => Ok(format!("{shown}: the settings are fine\n")),
        Err(errors) => {
            let least = if errors.len() >= bach_config::MAX_ERRORS {
                "at least "
            } else {
                ""
            };
            let mistakes = match errors.len() {
                1 => "1 mistake".to_string(),
                count => format!("{least}{count} mistakes"),
            };
            let mut text = format!("the settings file has {mistakes}:\n");
            for error in &errors {
                text.push_str(&format!("{shown}:{error}\n"));
            }
            Err(text.trim_end().to_string())
        }
    }
}

fn knows_not(answer: &str) -> bool {
    let line = answer.strip_suffix(DONE).unwrap_or(answer);
    line.lines().count() == 1 && line.ends_with(DOES_NOT_KNOW)
}

fn refused(text: &str, asked: bool) -> bool {
    asked
        && [REFUSED, FAILED]
            .iter()
            .any(|start| text.starts_with(start))
}

fn ask_within(
    path: &Path,
    request: &str,
    end: &'static str,
    wait: Duration,
) -> Result<String, String> {
    let owned = path.to_path_buf();
    let request = request.to_string();
    within(path, wait, move || read_answer(&owned, &request, end))
}

fn within<T: Send + 'static>(
    path: &Path,
    wait: Duration,
    asks: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let told = beside(asks)?;
    told.recv_timeout(wait)
        .unwrap_or_else(|_| Err(silent(path, wait)))
}

fn beside<T: Send + 'static>(
    asks: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Receiver<Result<T, String>>, String> {
    let (tell, told) = sync_channel(1);
    std::thread::Builder::new()
        .name("bachctl-ask".to_string())
        .spawn(move || {
            let _ = tell.send(asks());
        })
        .map_err(|e| format!("cannot start asking: {e}"))?;
    Ok(told)
}

fn silent(path: &Path, wait: Duration) -> String {
    format!(
        "Bach at {} did not answer within {} seconds",
        path.display(),
        wait.as_secs_f32()
    )
}

fn read_answer(path: &Path, request: &str, end: &str) -> Result<String, String> {
    let mut stream = UnixStream::connect(path).map_err(|e| {
        format!(
            "cannot reach Bach at {}: {e}; is it running?",
            path.display()
        )
    })?;
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("Bach did not take the request: {e}"))?;
    let mut text = String::new();
    stream
        .take(LONGEST.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(|e| format!("Bach did not answer: {e}"))?;
    if text.is_empty() {
        return Err("Bach closed the connection without an answer".to_string());
    }
    if text.len() as u64 > LONGEST {
        return Err(format!(
            "Bach's answer is longer than {LONGEST} bytes; it is not shown"
        ));
    }
    if knows_not(&text) {
        return Err(format!(
            "Bach does not know the request `{}`",
            request.trim_end()
        ));
    }
    text.strip_suffix(end)
        .map(str::to_string)
        .ok_or_else(|| "Bach's answer was cut short".to_string())
}

fn state(path: &Path, version: u32) -> Result<String, String> {
    let owned = path.to_path_buf();
    within(path, WAIT, move || {
        let mut talk = Talk::begin(&owned, version)?;
        talk.asks(STATE)
    })
}

fn status_told(path: &Path, wait: Duration) -> Result<Status, String> {
    read(&ask_within(path, STATUS, END, wait)?)
}

fn read(told: &str) -> Result<Status, String> {
    Status::read(told).ok_or_else(|| OTHER_BACH.to_string())
}

fn status(path: &Path, look: Option<&Look>) -> Result<String, String> {
    let status = status_told(path, WAIT)?;
    let drawn = look.and_then(|look| {
        let state = state(path, FIRST_VERSION).ok()?;
        map::drawn(look, &state, &status)
    });
    Ok(drawn.unwrap_or_else(|| status.text()))
}

fn watch(path: &Path, version: u32, mut out: impl Write + AsFd) -> Result<(), String> {
    let owned = path.to_path_buf();
    let (mut talk, mut line) = within(path, WAIT, move || {
        let mut talk = Talk::begin(&owned, version)?;
        let line = talk.asks(WATCH)?;
        Ok((talk, line))
    })?;
    loop {
        match out.write_all(line.as_bytes()).and_then(|()| out.flush()) {
            Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
            written => written.map_err(|e| format!("cannot print the state: {e}"))?,
        }
        talk.tells(NEXT)?;
        let Some(next) = talk.hears_while_read(&out)? else {
            return Ok(());
        };
        line = next;
    }
}

struct Talk {
    stream: BufReader<UnixStream>,
}

impl Talk {
    fn begin(path: &Path, version: u32) -> Result<Talk, String> {
        Talk::begin_within(path, version, None)
    }

    fn begin_within(path: &Path, version: u32, within: Option<Duration>) -> Result<Talk, String> {
        let stream = UnixStream::connect(path).map_err(|e| {
            format!(
                "cannot reach Bach at {}: {e}; is it running?",
                path.display()
            )
        })?;
        stream
            .set_read_timeout(within)
            .map_err(|e| format!("cannot wait for Bach: {e}"))?;
        let mut talk = Talk {
            stream: BufReader::new(stream),
        };
        let answer = talk.says(&format!("bach-control {version}\n"))?;
        if answer.starts_with(&format!("{{\"bach-control\":{version},")) {
            return Ok(talk);
        }
        if knows_not(&answer) {
            return Err(
                "this Bach is older than `bach-control` and cannot tell its state".to_string(),
            );
        }
        let why = answer.trim_end();
        Err(if answer.starts_with(NO_SUCH_VERSION) {
            format!("Bach does not speak bach-control {version}: {why}")
        } else {
            format!("Bach refused the connection: {why}")
        })
    }

    fn asks(&mut self, request: &str) -> Result<String, String> {
        self.says(request).and_then(state_line)
    }

    fn comes(&self, out: &impl AsFd) -> Result<bool, String> {
        if !self.stream.buffer().is_empty() {
            return Ok(true);
        }
        loop {
            let mut both = [
                PollFd::new(self.stream.get_ref(), PollFlags::IN),
                PollFd::new(out, PollFlags::empty()),
            ];
            match poll(&mut both, None) {
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(format!("cannot wait for Bach: {error}")),
                Ok(_) => {
                    let [_, out] = both;
                    return Ok(out.revents().is_empty());
                }
            }
        }
    }

    fn tells(&mut self, request: &str) -> Result<(), String> {
        self.stream
            .get_mut()
            .write_all(request.as_bytes())
            .map_err(|e| format!("Bach did not take the request: {e}"))
    }

    fn says(&mut self, request: &str) -> Result<String, String> {
        self.tells(request)?;
        self.hears()
    }

    fn hears(&mut self) -> Result<String, String> {
        let mut answer = Vec::new();
        while self.hears_more(&mut answer)? {}
        whole(answer)
    }

    fn hears_while_read(&mut self, out: &impl AsFd) -> Result<Option<String>, String> {
        let mut answer = Vec::new();
        loop {
            if !self.comes(out)? {
                return Ok(None);
            }
            if !self.hears_more(&mut answer)? {
                return whole(answer).and_then(state_line).map(Some);
            }
        }
    }

    fn hears_more(&mut self, answer: &mut Vec<u8>) -> Result<bool, String> {
        let part = match self.stream.fill_buf() {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => return Ok(true),
            part => part.map_err(|e| format!("Bach did not answer: {e}"))?,
        };
        let end = part.iter().position(|byte| *byte == b'\n');
        let taken = end.map_or(part.len(), |at| at.saturating_add(1));
        answer.extend(part.iter().take(taken));
        self.stream.consume(taken);
        Ok(taken > 0 && end.is_none() && answer.len() as u64 <= STATE_LONGEST)
    }
}

fn whole(answer: Vec<u8>) -> Result<String, String> {
    if answer.is_empty() {
        return Err("Bach closed the connection without an answer".to_string());
    }
    if answer.last() != Some(&b'\n') || answer.len() as u64 > STATE_LONGEST {
        return Err("Bach's answer was cut short or too long".to_string());
    }
    String::from_utf8(answer).map_err(|_| "Bach's answer is not text".to_string())
}

fn state_line(answer: String) -> Result<String, String> {
    if answer.starts_with(STATE_BEGINS) {
        Ok(answer)
    } else {
        Err(format!("Bach told no state: {}", answer.trim_end()))
    }
}

fn handed_over(path: &Path, handing: &'static Handing) -> Result<(String, OwnedFd), String> {
    let wait = handing.within;
    let (tell, told) = std::sync::mpsc::sync_channel(1);
    let owned = path.to_path_buf();
    std::thread::Builder::new()
        .name("bachctl-ask".to_string())
        .spawn(move || {
            let _ = tell.send(handed(&owned, handing));
        })
        .map_err(|e| format!("cannot start asking: {e}"))?;
    told.recv_timeout(wait).unwrap_or_else(|_| {
        Err(format!(
            "Bach at {} did not hand {} over within {} seconds",
            path.display(),
            handing.what,
            wait.as_secs_f32()
        ))
    })
}

fn handed(path: &Path, handing: &Handing) -> Result<(String, OwnedFd), String> {
    let mut stream = UnixStream::connect(path).map_err(|e| {
        format!(
            "cannot reach Bach at {}: {e}; is it running?",
            path.display()
        )
    })?;
    stream
        .set_read_timeout(Some(handing.within))
        .map_err(|e| format!("cannot wait for Bach: {e}"))?;
    stream
        .write_all(handing.request.as_bytes())
        .map_err(|e| format!("Bach did not take the request: {e}"))?;
    let mut first = vec![0_u8; FIRST_READ];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let got = rustix::io::retry_on_intr(|| {
        rustix::net::recvmsg(
            &stream,
            &mut [IoSliceMut::new(&mut first)],
            &mut ancillary,
            RecvFlags::CMSG_CLOEXEC,
        )
    })
    .map_err(|e| format!("Bach did not answer: {e}"))?;
    let mut handed = None;
    for message in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(fds) = message {
            for fd in fds {
                if handed.is_none() {
                    handed = Some(fd);
                }
            }
        }
    }
    first.truncate(got.bytes);
    let mut rest = Vec::new();
    stream
        .take(LONGEST)
        .read_to_end(&mut rest)
        .map_err(|e| format!("Bach did not answer: {e}"))?;
    first.extend(rest);
    let text = String::from_utf8_lossy(&first).into_owned();
    if text.is_empty() {
        return Err("Bach closed the connection without an answer".to_string());
    }
    if knows_not(&text) {
        return Err(format!(
            "Bach does not know `{}`",
            handing.request.trim_end()
        ));
    }
    let Some(whole) = text.strip_suffix(DONE) else {
        return Err(format!(
            "Bach's answer was cut short; this much came:\n{text}"
        ));
    };
    if refused(whole, true) {
        return Err(whole.trim_end().to_string());
    }
    if !whole.starts_with(handing.said) {
        return Err(format!(
            "Bach did not say that it handed {} over; it said:\n{}",
            handing.what,
            whole.trim_end()
        ));
    }
    let handed =
        handed.ok_or_else(|| format!("Bach answered but handed over no {}", handing.thing))?;
    Ok((whole.to_string(), handed))
}

fn told(text: &str) -> Vec<(&str, &str)> {
    let told: Vec<(&str, &str)> = text
        .lines()
        .filter_map(|line| line.strip_prefix("told ")?.split_once('='))
        .filter(|(name, _)| TOLD.contains(name))
        .collect();
    let names = |name: &str| told.iter().any(|(told, _)| *told == name);
    if names("WAYLAND_DISPLAY") && names("XDG_RUNTIME_DIR") {
        told
    } else {
        Vec::new()
    }
}

fn taker(
    program: &str,
    args: &[String],
    handed: &OwnedFd,
    told: &[(&str, &str)],
) -> Result<std::process::Command, String> {
    rustix::io::fcntl_setfd(handed, rustix::io::FdFlags::empty())
        .map_err(|e| format!("cannot leave the connection open for {program}: {e}"))?;
    let mut command = std::process::Command::new(program);
    for name in NOT_KEPT {
        command.env_remove(name);
    }
    command
        .args(args)
        .envs(told.iter().copied())
        .env("WAYLAND_SOCKET", handed.as_raw_fd().to_string());
    Ok(command)
}

type Runs = fn(&str, &[String], OwnedFd, &[(&str, &str)]) -> Result<ExitStatus, String>;

fn become_the_taker(
    program: &str,
    args: &[String],
    handed: OwnedFd,
    told: &[(&str, &str)],
) -> Result<ExitStatus, String> {
    let error = taker(program, args, &handed, told)?.exec();
    Err(format!("cannot run {program}: {error}"))
}

fn run_taken(
    program: &str,
    args: &[String],
    handed: OwnedFd,
    told: &[(&str, &str)],
) -> Result<ExitStatus, String> {
    let mut child = taker(program, args, &handed, told)?
        .spawn()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    drop(handed);
    child
        .wait()
        .map_err(|e| format!("cannot wait for {program}: {e}"))
}

fn exit_of(status: ExitStatus) -> ExitCode {
    let code = status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal))
        .unwrap_or(1);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn take(
    (handing, runs): (&'static Handing, Runs),
    given: Option<PathBuf>,
    program: &str,
    args: &[String],
) -> ExitCode {
    let bach = Some(given.clone());
    let taken = at(given)
        .and_then(|path| handed_over(&path, handing))
        .and_then(|(text, handed)| {
            eprintln!("bachctl: {}", text.lines().next().unwrap_or_default());
            runs(program, args, handed, &told(&text))
        });
    match taken {
        Ok(status) => exit_of(status),
        Err(error) => {
            eprintln!("bachctl: {error}");
            tell_another_build(bach);
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shot {
    screen: u32,
    place: Option<u32>,
    width: u32,
    height: u32,
}

fn shots(text: &str) -> Result<Vec<Shot>, String> {
    let mut shots = Vec::new();
    for line in text.lines().skip(1) {
        let words: Vec<&str> = line.split(' ').collect();
        let [first, screen, word, place, size, kind] = words.as_slice() else {
            return Err(format!("Bach named a picture bachctl cannot read: {line}"));
        };
        let size = size.split_once('x');
        let read = (|| {
            if *first != "screen" || *word != "place" || *kind != "rgba" {
                return None;
            }
            let (width, height) = size?;
            let shot = Shot {
                screen: screen.parse().ok()?,
                place: match *place {
                    "-" => None,
                    place => Some(place.parse().ok()?),
                },
                width: width.parse().ok()?,
                height: height.parse().ok()?,
            };
            let fits =
                (1..=SHOT_SIDE).contains(&shot.width) && (1..=SHOT_SIDE).contains(&shot.height);
            fits.then_some(shot)
        })();
        let shot =
            read.ok_or_else(|| format!("Bach named a picture bachctl cannot read: {line}"))?;
        if shots.len() == SHOTS_MOST {
            return Err(format!("Bach named more than {SHOTS_MOST} pictures"));
        }
        shots.push(shot);
    }
    if shots.is_empty() {
        return Err("Bach handed over no picture".to_string());
    }
    Ok(shots)
}

fn shot_bytes(shot: Shot) -> u64 {
    u64::from(shot.width) * u64::from(shot.height) * 4
}

fn rgb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|pixel| pixel.iter().take(3).copied())
        .collect()
}

fn fresh(folder: &Path, name: &str) -> Result<(PathBuf, std::fs::File), String> {
    let mut last = None;
    for tried in 0..SHOT_NAMES_TRIED {
        let path = folder.join(format!(".{name}.{}-{tried}.part", std::process::id()));
        let made = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match made {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last = Some(error);
            }
            Err(error) => {
                return Err(format!(
                    "cannot make a new file in {}: {error}",
                    folder.display()
                ));
            }
        }
    }
    Err(format!(
        "cannot make a new file in {}: {}",
        folder.display(),
        last.map_or_else(|| "every name is taken".to_string(), |e| e.to_string())
    ))
}

fn encoded(file: std::fs::File, shot: Shot, rgba: &[u8]) -> Result<(), String> {
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), shot.width, shot.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&rgb(rgba))
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

fn written(folder: &Path, shot: Shot, rgba: &[u8]) -> Result<PathBuf, String> {
    let name = format!("bach-screen-{}.png", shot.screen);
    let path = folder.join(&name);
    let (part, file) = fresh(folder, &name)?;
    let put = encoded(file, shot, rgba)
        .and_then(|()| std::fs::rename(&part, &path).map_err(|e| e.to_string()));
    match put {
        Ok(()) => Ok(path),
        Err(why) => {
            let _ = std::fs::remove_file(&part);
            Err(format!("cannot write {}: {why}", path.display()))
        }
    }
}

fn laid_out(shots: &[Shot], holds: u64) -> Result<Vec<(Shot, u64)>, String> {
    let mut total: u64 = 0;
    let mut laid = Vec::new();
    for shot in shots {
        laid.push((*shot, total));
        total = total
            .checked_add(shot_bytes(*shot))
            .filter(|total| *total <= SHOT_BYTES_MOST)
            .ok_or_else(|| {
                format!(
                    "Bach named pictures of more than {} MiB together; none is written",
                    SHOT_BYTES_MOST / (1024 * 1024)
                )
            })?;
    }
    if holds < total {
        return Err(format!(
            "Bach handed over {holds} bytes where its pictures need {total}; none is written"
        ));
    }
    Ok(laid)
}

fn saved(folder: &Path, text: &str, handed: OwnedFd) -> Result<String, String> {
    use std::os::unix::fs::FileExt;
    let shots = shots(text)?;
    let file = std::fs::File::from(handed);
    let holds = file
        .metadata()
        .map_err(|e| format!("cannot look at what Bach handed over: {e}"))?
        .len();
    let mut said = String::new();
    for (shot, offset) in laid_out(&shots, holds)? {
        let bytes = usize::try_from(shot_bytes(shot))
            .map_err(|_| format!("the picture of screen {} is too big", shot.screen))?;
        let mut rgba = vec![0_u8; bytes];
        file.read_exact_at(&mut rgba, offset)
            .map_err(|e| format!("cannot read the picture of screen {}: {e}", shot.screen))?;
        let path = written(folder, shot, &rgba).map_err(|why| {
            if said.is_empty() {
                why
            } else {
                format!("{why}\nwritten before that:\n{}", said.trim_end())
            }
        })?;
        let place = shot
            .place
            .map_or("no place".to_string(), |place| format!("place {place}"));
        said.push_str(&format!(
            "screen {} ({place}, {}x{}): {}\n",
            shot.screen,
            shot.width,
            shot.height,
            path.display()
        ));
    }
    Ok(said)
}

fn screenshot(folder: &Path, given: Option<PathBuf>) -> Result<String, String> {
    let (text, handed) = handed_over(&at(given)?, &SHOOTING)?;
    saved(folder, &text, handed)
}

fn at(given: Option<PathBuf>) -> Result<PathBuf, String> {
    given.map(Ok).unwrap_or_else(|| {
        socket(
            std::env::var_os("XDG_RUNTIME_DIR"),
            std::env::var_os("WAYLAND_DISPLAY"),
        )
    })
}

fn tell_another_build(bach: Option<Option<PathBuf>>) {
    let Some(path) = bach.and_then(|given| at(given).ok()) else {
        return;
    };
    match status_told(&path, STATUS_WAIT) {
        Ok(status) => {
            if let Some(builds) = doctor::builds(&status) {
                eprintln!("bachctl: {builds}: after an update, leave Bach and start it again");
            }
        }
        Err(why) if why == OTHER_BACH => eprintln!("bachctl: {why}"),
        Err(_) => {}
    }
}

fn looks() -> Option<Look> {
    Look::of(&std::io::stdout(), |name| std::env::var_os(name))
}

fn printed(text: &str, is_well: bool) -> ExitCode {
    let written = std::io::stdout().write_all(text.as_bytes());
    match written.is_ok() && is_well {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn doctor(all: bool, given: Option<PathBuf>) -> ExitCode {
    let report = doctor::run(given);
    let text = looks().map_or_else(|| report.text(), |look| report.drawn(&look, all));
    printed(&text, !report.has_problems())
}

fn opens_a_new_issue() -> bool {
    let is_set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    (is_set("WAYLAND_DISPLAY") || is_set("DISPLAY"))
        && Command::new("xdg-open")
            .arg(NEW_ISSUE)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .is_ok()
}

fn bar(done: u32, marks: [&str; 2]) -> String {
    let [full, empty] = marks.map(|mark| mark.repeat(2));
    let full = full.repeat(usize::try_from(done).unwrap_or_default());
    let empty = empty.repeat(usize::try_from(STEPS.saturating_sub(done)).unwrap_or_default());
    format!("\rMeasuring performance {full}{empty}")
}

fn measures() {
    let mut out = std::io::stderr();
    let fits = tcgetwinsize(&out).is_ok_and(|size| size.ws_col > BAR);
    let look = Look::of(&out, |name| std::env::var_os(name));
    let marks = look.map_or(["#", "-"], |_| ["█", "░"]);
    for done in 0..STEPS {
        if fits {
            let _ = out.write_all(bar(done, marks).as_bytes());
        }
        std::thread::sleep(MEASURED_FOR / STEPS);
    }
    if fits {
        let blank = bar(STEPS, marks).replace(|mark| mark != '\r', " ");
        let _ = out.write_all(format!("{blank}\r").as_bytes());
    }
}

fn report(given: Option<PathBuf>) -> ExitCode {
    let written = doctor::reports(given, measures);
    let (place, put) = match &written.file {
        Ok(path) => (
            format!("This report is in {}", path.display()),
            "drag that file into it",
        ),
        Err(why) => (
            format!("This report could not be saved: {why}"),
            "copy the report into it",
        ),
    };
    let issue = match opens_a_new_issue() {
        true => {
            format!("A new issue opens in your browser; {put}. If no page opens, use this link:")
        }
        false => format!("Open this link, write the issue, and {put}:"),
    };
    let text = format!(
        "{}\n{place}\nLook through it first, because everybody can read an issue.\n{issue}\n{NEW_ISSUE}\n",
        written.text
    );
    printed(&text, written.file.is_ok())
}

fn lock_check(given: Option<PathBuf>) -> ExitCode {
    let checked = doctor::checks_the_lock(given);
    let text = looks().map_or_else(|| checked.text(), |look| checked.drawn(&look));
    printed(&text, checked.is_well())
}

fn main() -> ExitCode {
    if let Some(ended) = bach_version::asked("bachctl") {
        return ended;
    }
    let args: Result<Vec<String>, String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| USAGE.to_string()))
        .collect();
    let asked = args.and_then(|args| parse(&args));
    let runs = asked.as_ref().ok().and_then(Ask::reaches);
    match &asked {
        Ok(Ask::Take(given, program, args)) => {
            return take((&TAKING, run_taken), given.clone(), program, args);
        }
        Ok(Ask::TakeTheLock(given, program, args)) => {
            return take(
                (&TAKING_THE_LOCK, become_the_taker),
                given.clone(),
                program,
                args,
            );
        }
        Ok(Ask::Doctor(all, given)) => return doctor(*all, given.clone()),
        Ok(Ask::Report(given)) => return report(given.clone()),
        Ok(Ask::LockCheck(given)) => return lock_check(given.clone()),
        _ => {}
    }
    let result = asked.and_then(|asked| {
        let (given, request, end, wait) = match asked {
            Ask::Take(..)
            | Ask::TakeTheLock(..)
            | Ask::Doctor(..)
            | Ask::Report(..)
            | Ask::LockCheck(..) => {
                return Err(USAGE.to_string());
            }
            Ask::Screenshot(folder, given) => {
                return screenshot(&folder, given).map(|text| (text, false));
            }
            Ask::State(version, given) => {
                return at(given)
                    .and_then(|path| state(&path, version))
                    .map(|text| (text, false));
            }
            Ask::Watch(version, given) => {
                return at(given)
                    .and_then(|path| watch(&path, version, std::io::stdout()))
                    .map(|()| (String::new(), false));
            }
            Ask::Logout(anyway, given) => {
                return at(given)
                    .and_then(|path| logout::log_out(&path, anyway))
                    .map(|text| (text, false));
            }
            Ask::Choose(given) => {
                return choosing::choose(at(given)).map(|text| (text, false));
            }
            Ask::Login(kind) => return login::set_up(kind).map(|()| (String::new(), false)),
            Ask::Init => return init::begin().map(|text| (text, false)),
            Ask::Crab => return Err(crab::become_the_crab()),
            Ask::MayGo => {
                return Places::here()
                    .map_err(|e| format!("cannot find Bach's folder: {e}"))
                    .and_then(|places| places.may_go(std::io::stdin().lock()))
                    .map(|()| (String::new(), false));
            }
            Ask::Help => return Ok((format!("{USAGE}\n"), false)),
            Ask::Check(file) => {
                return file
                    .map(Ok)
                    .unwrap_or_else(settings_file)
                    .and_then(|path| check(&path))
                    .map(|text| (text, false));
            }
            Ask::Status(given) => {
                return at(given)
                    .and_then(|path| status(&path, looks().as_ref()))
                    .map(|text| (text, true));
            }
            Ask::Retry(given) => (given, RETRY.to_string(), DONE, WAIT),
            Ask::Screens(true, given) => (given, SCREENS_OFF.to_string(), DONE, WAIT),
            Ask::Screens(false, given) => (given, SCREENS_ON.to_string(), DONE, WAIT),
            Ask::Lock(given) => (given, LOCK.to_string(), DONE, LOCK_WAIT),
            Ask::Line(line, given) => (given, line, DONE, WAIT),
        };
        at(given)
            .and_then(|path| ask_within(&path, &request, end, wait))
            .map(|text| (text, true))
    });
    match result {
        Ok((text, asked)) => {
            let mut out = std::io::stdout().lock();
            if out.write_all(text.as_bytes()).is_err() {
                return ExitCode::FAILURE;
            }
            if refused(&text, asked) {
                tell_another_build(runs);
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bachctl: {error}");
            tell_another_build(runs);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNKNOWN: &str = "Bach does not know this request\nend of answer\n";
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::net::UnixListener;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn the_bar_fills_up_and_keeps_its_length() {
        let bars = [0, 5, STEPS].map(|done| bar(done, ["#", "-"]));
        assert_eq!(bars[1], "\rMeasuring performance ##########----------");
        assert!(bars.iter().all(|bar| bar.len() == usize::from(BAR) + 1));
    }

    #[test]
    fn only_the_commands_bachctl_knows_are_understood() {
        assert_eq!(parse(&words("status")), Ok(Ask::Status(None)));
        assert_eq!(
            parse(&words("status --socket /run/x.sock")),
            Ok(Ask::Status(Some(PathBuf::from("/run/x.sock"))))
        );
        assert_eq!(parse(&words("doctor")), Ok(Ask::Doctor(false, None)));
        assert_eq!(parse(&words("doctor --all")), Ok(Ask::Doctor(true, None)));
        assert_eq!(
            parse(&words("doctor --socket /run/x.sock")),
            Ok(Ask::Doctor(false, Some(PathBuf::from("/run/x.sock"))))
        );
        assert_eq!(parse(&words("doctor report")), Ok(Ask::Report(None)));
        assert!(parse(&words("doctor now")).is_err());
        assert_eq!(parse(&words("logout")), Ok(Ask::Logout(false, None)));
        assert_eq!(
            parse(&words("logout --anyway --socket /run/x.sock")),
            Ok(Ask::Logout(true, Some(PathBuf::from("/run/x.sock"))))
        );
        assert!(parse(&words("logout now")).is_err());
        assert_eq!(parse(&words("output retry")), Ok(Ask::Retry(None)));
        assert_eq!(
            parse(&words("output retry --socket /run/x.sock")),
            Ok(Ask::Retry(Some(PathBuf::from("/run/x.sock"))))
        );
        assert_eq!(parse(&words("screens off")), Ok(Ask::Screens(true, None)));
        assert_eq!(parse(&words("screens on")), Ok(Ask::Screens(false, None)));
        assert_eq!(
            parse(&words("screens on --socket /run/x.sock")),
            Ok(Ask::Screens(false, Some(PathBuf::from("/run/x.sock"))))
        );
        assert_eq!(parse(&words("--help")), Ok(Ask::Help));
        assert_eq!(parse(&words("crab")), Ok(Ask::Crab));
        assert_eq!(parse(&words("may-go")), Ok(Ask::MayGo));
        assert!(parse(&words("may-go now")).is_err());
        assert_eq!(parse(&words("crab --socket /x")), Err(USAGE.to_string()));
        for wrong in [
            "screens",
            "screens dim",
            "screen off",
            "screens off on",
            "screens off --socket",
            "reload",
            "output",
            "retry",
            "output retry now",
            "output retry --socket",
            "status --socket",
            "--help --socket /run/x.sock",
            "--socket /run/x.sock",
        ] {
            assert!(parse(&words(wrong)).is_err(), "{wrong}");
        }
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn state_takes_a_version_and_a_socket() {
        assert_eq!(parse(&words("state")), Ok(Ask::State(1, None)));
        assert_eq!(
            parse(&words("state --version 2 --socket /run/x.sock")),
            Ok(Ask::State(2, Some(PathBuf::from("/run/x.sock"))))
        );
        for wrong in [
            "state now",
            "state --version",
            "state --version 0",
            "state --version 01",
            "state --version one",
            "state --version -1",
            "state --version 1000000000",
            "state --version 1 2",
        ] {
            assert!(parse(&words(wrong)).is_err(), "{wrong}");
        }
    }

    fn state_from(name: &str, answers: &[&str]) -> (Result<String, String>, Vec<String>) {
        let folder =
            std::env::temp_dir().join(format!("bachctl-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let answers: Vec<String> = answers.iter().map(|line| (*line).to_string()).collect();
        let served = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut stream = BufReader::new(stream);
            let mut heard = Vec::new();
            for answer in answers {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                heard.push(line);
                stream.get_mut().write_all(answer.as_bytes()).unwrap();
            }
            heard
        });
        let told = state(&path, 1);
        let heard = served.join().unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        (told, heard)
    }

    #[test]
    fn status_is_drawn_only_in_a_terminal_and_only_when_the_state_can_be_read() {
        let look = Look {
            width: 80,
            coloured: false,
        };
        let active = Status {
            session: "active".to_string(),
            ..Status::default()
        };
        let (text, whole) = (active.text(), active.told());
        let greeting = "{\"bach-control\":1,\"speaks\":[1],\"run\":\"0\"}\n";
        let line = concat!(
            r#"{"state":{"monitors":[{"id":1,"place":1,"name":"A","standing":"lit","#,
            r#""shows":{"mode":{"width":800,"height":600,"mhz":60000},"#,
            r#""scale_percent":100,"x":0,"y":0}}]}}"#,
            "\n"
        );
        let told = |name: &str, look: Option<&Look>, state: &[&str]| {
            let folder =
                std::env::temp_dir().join(format!("bachctl-map-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("bach-wayland-1.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let talks = [vec![whole.as_str()], state.to_vec()];
            let told = std::thread::scope(|scope| {
                let _served = scope.spawn(|| {
                    for answers in talks.iter().filter(|answers| !answers.is_empty()) {
                        let (stream, _) = listener.accept().unwrap();
                        let mut stream = BufReader::new(stream);
                        for answer in answers {
                            stream.read_line(&mut String::new()).unwrap();
                            stream.get_mut().write_all(answer.as_bytes()).unwrap();
                        }
                    }
                });
                status(&path, look)
            });
            let _ = std::fs::remove_dir_all(&folder);
            told.unwrap()
        };
        assert_eq!(told("plain", None, &[]), text);
        assert_eq!(told("refused", Some(&look), &["{\"refused\":{}}\n"]), text);
        assert_eq!(told("broken", Some(&look), &[greeting, "nonsense\n"]), text);
        let drawn = told("drawn", Some(&look), &[greeting, line]);
        assert!(drawn.contains("│ 1  A "), "{drawn}");
        assert!(drawn.contains("\nsession: active\n"), "{drawn}");
    }

    #[test]
    fn state_is_told_as_bach_core_tells_it_in_the_version_that_was_asked() {
        let greeting = "{\"bach-control\":1,\"speaks\":[1,2],\"run\":\"0\"}\n";
        let line = "{\"state\":{\"monitors\":[]}}\n";
        let (told, heard) = state_from("told", &[greeting, line]);
        assert_eq!(told, Ok(line.to_string()));
        assert_eq!(heard, ["bach-control 1\n", "state\n"]);
    }

    #[test]
    fn watch_prints_each_state_in_its_version_and_ends_when_nobody_reads() {
        assert_eq!(parse(&words("watch")), Ok(Ask::Watch(1, None)));
        assert_eq!(
            parse(&words("watch --version 3 --socket /run/x.sock")),
            Ok(Ask::Watch(3, Some(PathBuf::from("/run/x.sock"))))
        );
        let folder = std::env::temp_dir().join(format!("bachctl-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let speaks = |answers: &[&str]| {
            let (stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            stream.set_write_timeout(Some(WAIT)).unwrap();
            rustix::net::sockopt::set_socket_send_buffer_size(&stream, 8_192).unwrap();
            let mut stream = BufReader::new(stream);
            let mut heard = String::new();
            for answer in answers {
                stream.read_line(&mut heard).unwrap();
                stream.get_mut().write_all(answer.as_bytes()).unwrap();
            }
            (heard, stream)
        };
        let greeting = "{\"bach-control\":1,\"speaks\":[1,2],\"run\":\"0\"}\n";
        let states = ["{\"state\":{\"a\":1}}\n", "{\"state\":{\"a\":2}}\n"];
        let watching = || {
            let (out, reads) = UnixStream::pair().unwrap();
            let path = path.clone();
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || tell.send(watch(&path, 1, out)));
            reads.set_read_timeout(Some(WAIT)).unwrap();
            (BufReader::new(reads), told)
        };
        let ends = |told: std::sync::mpsc::Receiver<_>| told.recv_timeout(WAIT).unwrap();

        let (mut reads, ended) = watching();
        let (mut heard, mut stream) = speaks(&[greeting, states[0], states[1]]);
        stream.read_line(&mut heard).unwrap();
        assert_eq!(heard, "bach-control 1\nwatch\nnext\nnext\n");
        let mut text = String::new();
        reads.read_line(&mut text).unwrap();
        reads.read_line(&mut text).unwrap();
        assert_eq!(text, states.concat());
        drop(reads);
        assert_eq!(ends(ended), Ok(()));
        assert_eq!(
            stream.read_line(&mut heard).unwrap(),
            0,
            "it let go of Bach"
        );

        let (mut reads, ended) = watching();
        let more_than_waits_unread = " ".repeat(200_000);
        let (_, mut stream) = speaks(&[greeting, states[0], &more_than_waits_unread]);
        reads.read_line(&mut text).unwrap();
        drop(reads);
        assert_eq!(ends(ended), Ok(()), "in the middle of a line");
        match stream.read_line(&mut heard) {
            Ok(read) => assert_eq!(read, 0),
            Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::ConnectionReset),
        }

        let (_reads, ended) = watching();
        let (_, stream) = speaks(&[greeting, states[0]]);
        drop(stream);
        assert!(ends(ended).is_err(), "Bach went away");

        let (mut reads, ended) = watching();
        speaks(&["{\"refused\":{\"code\":\"version\",\"text\":\"no\"},\"speaks\":[2]}\n"]);
        let why = ends(ended).unwrap_err();
        assert!(why.contains("does not speak bach-control 1"), "{why}");
        let mut text = String::new();
        reads.read_to_string(&mut text).unwrap();
        assert_eq!(text, "");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_bach_core_that_does_not_speak_the_version_gives_a_reason_and_no_line() {
        let refused = "{\"refused\":{\"code\":\"version\",\"text\":\"no\"},\"speaks\":[2]}\n";
        for (name, answer, reason) in [
            ("newer", refused, "does not speak bach-control 1"),
            (
                "busy",
                "{\"refused\":{\"code\":\"busy\",\"text\":\"no\"}}\n",
                "refused the connection",
            ),
            ("older", UNKNOWN, "older than `bach-control`"),
            ("short", "{\"bach-control\":1,", "cut short"),
            ("silent", "", "without an answer"),
        ] {
            let (told, heard) = state_from(name, &[answer]);
            let why = told.unwrap_err();
            assert!(why.contains(reason), "{name}: {why}");
            assert_eq!(heard, ["bach-control 1\n"]);
        }
        let greeting = "{\"bach-control\":1,\"speaks\":[1],\"run\":\"0\"}\n";
        let busy = "{\"refused\":{\"code\":\"limit\",\"text\":\"no\"}}\n";
        let (told, _) = state_from("limit", &[greeting, busy]);
        assert!(told.unwrap_err().contains("told no state"));
    }

    #[test]
    fn config_check_reads_a_file_and_config_show_asks_bach_core() {
        assert_eq!(parse(&words("config check")), Ok(Ask::Check(None)));
        assert_eq!(
            parse(&words("config check /tmp/x.kdl")),
            Ok(Ask::Check(Some(PathBuf::from("/tmp/x.kdl"))))
        );
        assert_eq!(
            parse(&words("config show")),
            Ok(Ask::Line("config show\n".to_string(), None))
        );
        assert_eq!(
            parse(&words("config show --socket /run/x.sock")),
            Ok(Ask::Line(
                "config show\n".to_string(),
                Some(PathBuf::from("/run/x.sock"))
            ))
        );
        assert_eq!(parse(&words("config init")), Ok(Ask::Init));
        for wrong in [
            "config",
            "config init a",
            "config init --socket /run/x.sock",
            "config check a b",
            "config check --socket /run/x.sock",
            "config check a --socket /run/x.sock",
            "config fmt",
        ] {
            assert_eq!(parse(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
        assert!(USAGE.contains("bachctl config check [FILE]"));
        assert!(USAGE.contains("bachctl config show"));
    }

    #[test]
    fn config_reload_asks_bach_core() {
        let line = "config reload\n".to_string();
        assert_eq!(
            parse(&words("config reload")),
            Ok(Ask::Line(line.clone(), None))
        );
        assert_eq!(
            parse(&words("config reload --socket /run/x.sock")),
            Ok(Ask::Line(line, Some(PathBuf::from("/run/x.sock"))))
        );
        for wrong in ["config reload now", "config rollback", "config rel"] {
            assert_eq!(parse(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
        assert!(USAGE.contains("bachctl config show|reload [--socket PATH]"));
    }

    #[test]
    fn only_an_answer_of_bach_core_is_refused() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("refused: draft.kdl");
        std::fs::write(&file, "version 1\n").unwrap();
        let fine = check(&file).unwrap();
        assert!(!refused(&fine, false), "{fine}");
        let relative = fine.replacen(&format!("{}/", folder.display()), "", 1);
        assert!(relative.starts_with(REFUSED), "{relative}");
        assert!(!refused(&relative, false), "{relative}");
        assert!(refused("refused: no such monitor\n", true));
        assert!(!refused("place 1: scale 2\n", true));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_checked_file_is_fine_or_its_mistakes_are_listed_with_their_lines() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("config.kdl");
        std::fs::write(&file, "version 1\noutput \"A\" { scale 1.5 }\n").unwrap();
        assert_eq!(
            check(&file),
            Ok(format!("{}: the settings are fine\n", file.display()))
        );
        std::fs::write(&file, "version 1\nscale 2\noutput \"A\" { scale 9 }\n").unwrap();
        let told = check(&file).unwrap_err();
        let lines: Vec<&str> = told.lines().collect();
        assert_eq!(lines[0], "the settings file has 2 mistakes:");
        assert!(lines[1].starts_with(&format!("{}:2:1: ", file.display())));
        assert!(lines[2].starts_with(&format!("{}:3:20: ", file.display())));
        std::fs::write(&file, "version 1\nscale 2\n").unwrap();
        assert!(
            check(&file)
                .unwrap_err()
                .starts_with("the settings file has 1 mistake:\n")
        );
        std::fs::write(&file, vec![b' '; bach_config::MAX_BYTES + 1]).unwrap();
        assert!(check(&file).unwrap_err().contains("larger than"));
        assert!(check(&folder).unwrap_err().ends_with("it is not a file"));
        assert!(
            check(&folder.join("none.kdl"))
                .unwrap_err()
                .ends_with("no such file")
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_profile_is_asked_for_with_its_name_in_quotes() {
        let asked = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
            match parse(&words) {
                Ok(Ask::Line(line, None)) => Ok(line),
                Ok(other) => panic!("{other:?}"),
                Err(error) => Err(error),
            }
        };
        for (words, line) in [
            (vec!["profile"], "profile\n"),
            (
                vec!["profile", "use", "At home"],
                "profile use \"At home\"\n",
            ),
            (vec!["profile", "use", "--automatic"], "profile automatic\n"),
            (vec!["profile", "save", "Desk"], "profile save \"Desk\"\n"),
            (vec!["profile", "show", "Desk"], "profile show \"Desk\"\n"),
            (
                vec!["profile", "delete", "Desk"],
                "profile delete \"Desk\"\n",
            ),
            (
                vec!["profile", "rename", "Desk", "At home"],
                "profile rename \"Desk\" \"At home\"\n",
            ),
        ] {
            assert_eq!(asked(&words), Ok(line.to_string()));
        }
        for words in [
            vec!["profile", "use"],
            vec!["profile", "use", ""],
            vec!["profile", "save", "--automatic"],
            vec!["profile", "At", "home"],
            vec!["profile", "use", "At", "home"],
            vec!["profile", "rename", "Desk"],
        ] {
            assert_eq!(asked(&words), Err(USAGE.to_string()), "{words:?}");
        }
        for name in ["a\"b", "a\nb", &"m".repeat(129)] {
            assert_eq!(
                asked(&["profile", "save", name]),
                Err(NO_PROFILE_NAME.to_string())
            );
        }
    }

    #[test]
    fn every_setting_of_bachctl_output_is_named_in_the_usage() {
        for setting in [
            "mode",
            "scale",
            "turned",
            "position",
            "screen",
            "flipped yes|no",
            "mirror",
            "main yes",
        ] {
            assert!(USAGE.contains(setting), "{setting}");
        }
        assert_eq!(parse(&words("output 3 flipped")), Err(USAGE.to_string()));
        assert_eq!(
            parse(&words("output 3 flipped yes")),
            Ok(Ask::Line("output 3 flipped yes\n".to_string(), None))
        );
    }

    #[test]
    fn wm_and_wm_restart_send_their_words_as_one_line() {
        let line = |text: &str| parse(&words(text));
        assert_eq!(line("wm"), Ok(Ask::Line("wm\n".to_string(), None)));
        assert_eq!(
            line("wm restart --socket /run/x.sock"),
            Ok(Ask::Line(
                "wm restart\n".to_string(),
                Some(PathBuf::from("/run/x.sock"))
            ))
        );
        for wrong in ["wm now", "wm restart now", "wm --socket"] {
            assert!(line(wrong).is_err(), "{wrong}");
        }
        assert!(USAGE.contains("bachctl wm [restart]"));
    }

    #[test]
    fn wm_take_keeps_every_word_after_the_program_for_the_program() {
        assert_eq!(
            parse(&words("wm take bach-wm --log x --socket /tmp/y")),
            Ok(Ask::Take(
                None,
                "bach-wm".to_string(),
                words("--log x --socket /tmp/y")
            ))
        );
        assert_eq!(
            parse(&words(
                "wm take --socket /run/x.sock ./target/debug/bach-wm"
            )),
            Ok(Ask::Take(
                Some(PathBuf::from("/run/x.sock")),
                "./target/debug/bach-wm".to_string(),
                Vec::new()
            ))
        );
        for wrong in [
            "wm take",
            "wm take --socket /run/x.sock",
            "wm take --socket",
            "wm take --verbose bach-wm",
        ] {
            assert!(parse(&words(wrong)).is_err(), "{wrong}");
        }
        assert!(USAGE.contains("bachctl wm take [--socket PATH] PROGRAM [ARGS...]"));
    }

    fn serve_once(
        path: &Path,
        sent: Vec<u8>,
        handed: Option<OwnedFd>,
    ) -> std::thread::JoinHandle<Vec<u8>> {
        let listener = UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            let mut byte = [0_u8];
            while asked.last() != Some(&b'\n') {
                stream.read_exact(&mut byte).unwrap();
                asked.push(byte[0]);
            }
            match handed {
                Some(handed) => {
                    let fds = [std::os::fd::AsFd::as_fd(&handed)];
                    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
                    let mut ancillary = rustix::net::SendAncillaryBuffer::new(&mut space);
                    assert!(ancillary.push(rustix::net::SendAncillaryMessage::ScmRights(&fds)));
                    let sent_now = rustix::net::sendmsg(
                        &stream,
                        &[std::io::IoSlice::new(&sent)],
                        &mut ancillary,
                        rustix::net::SendFlags::NOSIGNAL,
                    )
                    .unwrap();
                    stream.write_all(&sent[sent_now..]).unwrap();
                }
                None => stream.write_all(&sent).unwrap(),
            }
            asked
        })
    }

    #[test]
    fn wm_take_runs_the_program_on_the_connection_bach_core_hands_over_and_ends_with_its_code() {
        let folder = std::env::temp_dir().join(format!("bachctl-test-take-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let (ours, theirs) = UnixStream::pair().unwrap();
        let said = "the window manager's connection is handed to bachctl; the program it runs is the window manager until it ends\nend of answer\n";
        let server = serve_once(&path, said.as_bytes().to_vec(), Some(theirs.into()));
        let (text, handed) = handed_over(&path, &TAKING).unwrap();
        assert_eq!(server.join().unwrap(), TAKE.as_bytes());
        assert_eq!(
            text,
            "the window manager's connection is handed to bachctl; the program it runs is the window manager until it ends\n"
        );
        let status = run_taken(
            "bash",
            &words("-c")
                .into_iter()
                .chain([
                    "printf \"taken $WAYLAND_DISPLAY\" >&\"$WAYLAND_SOCKET\"; exit 3".to_string(),
                ])
                .collect::<Vec<_>>(),
            handed,
            &[("WAYLAND_DISPLAY", "wayland-7")],
        )
        .unwrap();
        assert_eq!(status.code(), Some(3), "{status:?}");
        assert_eq!(exit_of(status), ExitCode::from(3));
        let mut heard = String::new();
        (&ours).read_to_string(&mut heard).unwrap();
        assert_eq!(heard, "taken wayland-7");
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn run_told(program: &str, told: &[(&str, &str)]) -> String {
        let (mut ours, theirs) = UnixStream::pair().unwrap();
        let args = ["-c".to_string(), format!("{program} >&\"$WAYLAND_SOCKET\"")];
        let status = run_taken("bash", &args, theirs.into(), told).unwrap();
        assert!(status.success(), "{status:?}");
        let mut heard = String::new();
        ours.read_to_string(&mut heard).unwrap();
        heard
    }

    #[test]
    fn a_program_that_takes_over_is_told_the_session_bach_core_names() {
        let show = "echo \"$WAYLAND_DISPLAY ${DISPLAY-none} $XDG_RUNTIME_DIR $XDG_CURRENT_DESKTOP $BACH_SOCKET\"";
        let answer = format!(
            "{HANDED}\ntold WAYLAND_DISPLAY=wayland-2\ntold XDG_RUNTIME_DIR=/run/a=b c\ntold DISPLAY=:7\ntold XDG_CURRENT_DESKTOP=Bach\ntold BACH_SOCKET=/run/bach-wayland-2.sock\ntold LD_PRELOAD=/tmp/x.so\ntold\nother DISPLAY=:9\n"
        );
        assert_eq!(
            run_told(show, &told(&answer)),
            "wayland-2 :7 /run/a=b c Bach /run/bach-wayland-2.sock\n"
        );
        let unnamed = answer.replace("told BACH_SOCKET", "told BACH_OTHER");
        assert_eq!(
            run_told(show, &told(&unnamed)),
            "wayland-2 :7 /run/a=b c Bach \n"
        );
        assert_eq!(told(&answer).len(), 5);
        assert!(told(&answer).iter().all(|(name, _)| TOLD.contains(name)));
        for part in [
            "told WAYLAND_DISPLAY=wayland-2\ntold DISPLAY=:7\n",
            "told XDG_RUNTIME_DIR=/run\n",
        ] {
            assert_eq!(told(part), []);
        }
        assert_eq!(
            run_told(
                "echo \"${WAYLAND_DISPLAY-none} ${DISPLAY-none} ${BACH_SOCKET-none}\"",
                &told(HANDED)
            ),
            "none none none\n"
        );
    }

    #[test]
    fn a_short_way_to_a_folder_with_a_long_name_is_enough_to_reach_bach_core() {
        let base = std::env::temp_dir().join(format!("bachctl-long-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let long = base.join("n".repeat(120));
        std::fs::create_dir_all(&long).unwrap();
        let short = base.join("s");
        std::os::unix::fs::symlink(&long, &short).unwrap();
        let path = short.join("bach-wayland-1.sock");
        let (_ours, theirs) = UnixStream::pair().unwrap();
        let sent = format!("{HANDED}\n{DONE}").into_bytes();
        let server = serve_once(&path, sent, Some(theirs.into()));
        let answer = handed_over(&path, &TAKING);
        assert!(answer.is_ok(), "{answer:?}");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn screenshot_takes_a_folder_and_a_socket() {
        assert_eq!(
            parse(&words("screenshot")),
            Ok(Ask::Screenshot(PathBuf::from("."), None))
        );
        assert_eq!(
            parse(&words("screenshot /tmp/shots --socket /run/b.sock")),
            Ok(Ask::Screenshot(
                PathBuf::from("/tmp/shots"),
                Some(PathBuf::from("/run/b.sock"))
            ))
        );
        assert!(parse(&words("screenshot a b")).is_err());
        assert!(parse(&words("screenshot --now")).is_err());
    }

    #[test]
    fn only_pictures_named_in_full_and_of_a_bounded_size_are_read() {
        let said = format!("{SHOT_HANDED}\nscreen 1 place 2 3x2 rgba\nscreen 2 place - 1x1 rgba\n");
        assert_eq!(
            shots(&said),
            Ok(vec![
                Shot {
                    screen: 1,
                    place: Some(2),
                    width: 3,
                    height: 2
                },
                Shot {
                    screen: 2,
                    place: None,
                    width: 1,
                    height: 1
                },
            ])
        );
        for line in [
            "screen 1 place 2 0x2 rgba",
            "screen 1 place 2 16385x2 rgba",
            "screen 1 place 2 3x2 rgb",
            "screen one place 2 3x2 rgba",
            "screen 1 place 2 3x2",
        ] {
            assert!(
                shots(&format!("{SHOT_HANDED}\n{line}\n")).is_err(),
                "{line}"
            );
        }
        assert!(shots(&format!("{SHOT_HANDED}\n")).is_err());
        let many = "screen 1 place 1 1x1 rgba\n".repeat(SHOTS_MOST + 1);
        assert!(shots(&format!("{SHOT_HANDED}\n{many}")).is_err());
    }

    #[test]
    fn screenshot_writes_one_png_for_each_screen_bach_core_hands_over() {
        use rustix::fs::{MemfdFlags, memfd_create};
        let folder = std::env::temp_dir().join(format!("bachctl-test-shot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let pixels: Vec<u8> = vec![
            255, 0, 0, 0, 0, 255, 0, 9, 0, 0, 255, 255, 10, 20, 30, 0, 40, 50, 60, 0, 70, 80, 90,
            0, 1, 2, 3, 4,
        ];
        let file = std::fs::File::from(memfd_create("shot", MemfdFlags::CLOEXEC).unwrap());
        (&file).write_all(&pixels).unwrap();
        let said =
            format!("{SHOT_HANDED}\nscreen 1 place 2 3x2 rgba\nscreen 2 place - 1x1 rgba\n{DONE}");
        let server = serve_once(&path, said.into_bytes(), Some(file.into()));
        let text = screenshot(&folder, Some(path.clone())).unwrap();
        assert_eq!(server.join().unwrap(), SCREENSHOT.as_bytes());
        let first = folder.join("bach-screen-1.png");
        let second = folder.join("bach-screen-2.png");
        assert_eq!(
            text,
            format!(
                "screen 1 (place 2, 3x2): {}\nscreen 2 (no place, 1x1): {}\n",
                first.display(),
                second.display()
            )
        );
        for (png, size, rgb) in [
            (
                &first,
                (3, 2),
                vec![
                    255, 0, 0, 0, 255, 0, 0, 0, 255, 10, 20, 30, 40, 50, 60, 70, 80, 90,
                ],
            ),
            (&second, (1, 1), vec![1, 2, 3]),
        ] {
            let decoder =
                png::Decoder::new(std::io::BufReader::new(std::fs::File::open(png).unwrap()));
            let mut reader = decoder.read_info().unwrap();
            let mut read = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut read).unwrap();
            assert_eq!((info.width, info.height), size);
            assert_eq!(info.color_type, png::ColorType::Rgb);
            assert_eq!(&read[..info.buffer_size()], rgb.as_slice());
        }
        let _ = std::fs::remove_file(&path);
        let server = serve_once(
            &path,
            b"refused: no screenshot: the session is locked\nend of answer\n".to_vec(),
            None,
        );
        let refused = screenshot(&folder, Some(path.clone())).unwrap_err();
        assert!(refused.contains("the session is locked"), "{refused}");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn shot_folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn holding(pixels: &[u8]) -> OwnedFd {
        use rustix::fs::{MemfdFlags, memfd_create};
        let file = std::fs::File::from(memfd_create("shot", MemfdFlags::CLOEXEC).unwrap());
        (&file).write_all(pixels).unwrap();
        file.into()
    }

    #[test]
    fn a_screenshot_replaces_a_link_and_never_writes_through_it_and_is_kept_to_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let folder = shot_folder("shot-link");
        let document = folder.join("document.txt");
        std::fs::write(&document, b"a document that is not a screenshot").unwrap();
        let png = folder.join("bach-screen-1.png");
        std::os::unix::fs::symlink(&document, &png).unwrap();
        let said = format!("{SHOT_HANDED}\nscreen 1 place 1 1x1 rgba\n");
        saved(&folder, &said, holding(&[1, 2, 3, 4])).unwrap();
        assert_eq!(
            std::fs::read(&document).unwrap(),
            b"a document that is not a screenshot"
        );
        let meta = std::fs::symlink_metadata(&png).unwrap();
        assert!(meta.file_type().is_file());
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        std::fs::set_permissions(&png, std::fs::Permissions::from_mode(0o644)).unwrap();
        saved(&folder, &said, holding(&[5, 6, 7, 8])).unwrap();
        let meta = std::fs::symlink_metadata(&png).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_picture_that_cannot_be_written_leaves_the_old_one_and_no_part_behind() {
        let folder = shot_folder("shot-old");
        let png = folder.join("bach-screen-1.png");
        std::fs::create_dir(&png).unwrap();
        let said = format!("{SHOT_HANDED}\nscreen 1 place 1 1x1 rgba\n");
        let refused = saved(&folder, &said, holding(&[1, 2, 3, 4])).unwrap_err();
        assert!(refused.contains("cannot write"), "{refused}");
        assert!(png.is_dir());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_failure_at_a_later_screen_still_says_which_pictures_were_written() {
        let folder = shot_folder("shot-partly");
        std::fs::create_dir(folder.join("bach-screen-2.png")).unwrap();
        let said = format!("{SHOT_HANDED}\nscreen 1 place 1 1x1 rgba\nscreen 2 place 2 1x1 rgba\n");
        let refused = saved(&folder, &said, holding(&[1, 2, 3, 4, 5, 6, 7, 8])).unwrap_err();
        let first = folder.join("bach-screen-1.png");
        assert!(first.is_file());
        assert!(refused.starts_with("cannot write"), "{refused}");
        assert!(refused.contains("bach-screen-2.png"), "{refused}");
        assert!(
            refused.ends_with(&format!(
                "written before that:\nscreen 1 (place 1, 1x1): {}",
                first.display()
            )),
            "{refused}"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn pictures_too_big_together_or_not_all_handed_over_write_nothing() {
        let folder = shot_folder("shot-size");
        let big = format!("{SHOT_HANDED}\nscreen 1 place 1 16384x16384 rgba\n");
        let refused = saved(&folder, &big, holding(&[])).unwrap_err();
        assert!(refused.contains("more than 512 MiB"), "{refused}");
        let two = format!("{SHOT_HANDED}\nscreen 1 place 1 1x1 rgba\nscreen 2 place 2 2x1 rgba\n");
        let refused = saved(&folder, &two, holding(&[1, 2, 3, 4, 5, 6])).unwrap_err();
        assert!(
            refused.contains("handed over 6 bytes where its pictures need 12"),
            "{refused}"
        );
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let shot = |width, height| Shot {
            screen: 1,
            place: None,
            width,
            height,
        };
        assert_eq!(
            laid_out(&[shot(1, 1), shot(2, 1), shot(1, 3)], 24),
            Ok(vec![(shot(1, 1), 0), (shot(2, 1), 4), (shot(1, 3), 12)])
        );
        assert!(laid_out(&[shot(8192, 16384), shot(1, 1)], u64::MAX).is_err());
        assert!(laid_out(&[shot(8192, 16384)], 512 * 1024 * 1024).is_ok());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_wait_for_a_handover_covers_all_of_it_also_an_answer_that_trickles() {
        let folder = shot_folder("shot-slow");
        let path = folder.join("bach-wayland-1.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..40 {
                if stream.write_all(b"t").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        const IMPATIENT: Handing = Handing {
            within: Duration::from_millis(300),
            ..SHOOTING
        };
        let since = std::time::Instant::now();
        let late = handed_over(&path, &IMPATIENT).unwrap_err();
        assert!(since.elapsed() < Duration::from_millis(1500), "{late}");
        assert!(
            late.contains("did not hand the screens' pictures over within 0.3 seconds"),
            "{late}"
        );
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn wm_take_runs_nothing_when_bach_core_refuses_or_hands_over_no_connection() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-take-no-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let missing = handed_over(&path, &TAKING).unwrap_err();
        assert!(missing.contains("is it running?"), "{missing}");
        for (sent, said) in [
            (
                b"refused: this Bach runs no window manager: it has no Wayland socket\nend of answer\n".to_vec(),
                "refused: this Bach runs no window manager",
            ),
            (
                b"the window manager's connection is handed to bachctl\nend of answer\n".to_vec(),
                "handed over no connection",
            ),
            (UNKNOWN.as_bytes().to_vec(), "does not know"),
            (
                UNKNOWN.replace("Bach", "bach-core").into_bytes(),
                "does not know",
            ),
            (b"the window manager's conn".to_vec(), "cut short"),
        ] {
            let _ = std::fs::remove_file(&path);
            let server = serve_once(&path, sent, None);
            let refused = handed_over(&path, &TAKING).unwrap_err();
            assert!(refused.contains(said), "{refused}");
            server.join().unwrap();
        }
        let _ = std::fs::remove_file(&path);
        let (_ours, theirs) = UnixStream::pair().unwrap();
        let server = serve_once(
            &path,
            b"the running window manager is ended and a new one is started\nend of answer\n"
                .to_vec(),
            Some(theirs.into()),
        );
        let other = handed_over(&path, &TAKING).unwrap_err();
        assert!(other.contains("did not say that it handed"), "{other}");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_program_ended_by_a_signal_ends_bachctl_as_a_shell_would_say() {
        let status = std::process::Command::new("sh")
            .args(["-c", "kill -TERM $$"])
            .status()
            .unwrap();
        assert_eq!(exit_of(status), ExitCode::from(143));
    }

    #[test]
    fn a_change_keep_and_revert_send_their_words_as_one_line() {
        let line = |text: &str| parse(&words(text));
        assert_eq!(
            line("output 2 mode 1920x1080@60"),
            Ok(Ask::Line("output 2 mode 1920x1080@60\n".to_string(), None))
        );
        assert_eq!(
            line("output DEL-U2720Q-7XYZ position x=0 y=-1080 --socket /run/x.sock"),
            Ok(Ask::Line(
                "output DEL-U2720Q-7XYZ position x=0 y=-1080\n".to_string(),
                Some(PathBuf::from("/run/x.sock"))
            ))
        );
        assert_eq!(line("keep"), Ok(Ask::Line("keep\n".to_string(), None)));
        assert_eq!(line("revert"), Ok(Ask::Line("revert\n".to_string(), None)));
        for wrong in [
            "output 2",
            "output 2 mode",
            "keep now",
            "revert --socket",
            "output 2 mode --socket",
        ] {
            assert!(line(wrong).is_err(), "{wrong}");
        }
        let spaced = vec![
            "output".to_string(),
            "2".to_string(),
            "mirror".to_string(),
            "a name".to_string(),
        ];
        assert!(parse(&spaced).is_err());
        let broken = vec![
            "output".to_string(),
            "2".to_string(),
            "mode".to_string(),
            "1920x1080\nstatus".to_string(),
        ];
        assert!(parse(&broken).is_err());
    }

    #[test]
    fn output_retry_sends_its_own_line_and_shows_what_bach_core_says() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0_u8; 13];
            stream.read_exact(&mut asked).unwrap();
            stream
                .write_all(b"1 monitor that was put aside is tried again now\nend of answer\n")
                .unwrap();
            asked
        });
        assert_eq!(
            ask_within(&path, RETRY, DONE, WAIT).unwrap(),
            "1 monitor that was put aside is tried again now\n"
        );
        assert_eq!(&server.join().unwrap(), b"output retry\n");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn screens_off_and_on_send_their_own_lines_and_show_what_bach_core_says() {
        for (request, answer) in [
            (
                SCREENS_OFF,
                "the screens are asked off; `bachctl screens on` or a key press lights them again\n",
            ),
            (SCREENS_ON, "the screens are asked on again\n"),
        ] {
            let folder = std::env::temp_dir().join(format!(
                "bachctl-test-screens-{}-{}",
                request.len(),
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("bach-wayland-1.sock");
            let listener = UnixListener::bind(&path).unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = vec![0_u8; request.len()];
                stream.read_exact(&mut asked).unwrap();
                stream
                    .write_all(format!("{answer}end of answer\n").as_bytes())
                    .unwrap();
                asked
            });
            assert_eq!(ask_within(&path, request, DONE, WAIT).unwrap(), answer);
            assert_eq!(server.join().unwrap(), request.as_bytes());
            let _ = std::fs::remove_dir_all(&folder);
        }
    }

    #[test]
    fn the_socket_is_named_after_the_wayland_socket_in_the_runtime_folder() {
        assert_eq!(
            socket(Some("/run/user/1000".into()), Some("wayland-2".into())),
            Ok(PathBuf::from("/run/user/1000/bach-wayland-2.sock"))
        );
        for nothing in [None, Some("".into())] {
            assert_eq!(
                socket(Some("/run/no-such-folder".into()), nothing),
                Ok(PathBuf::from("/run/no-such-folder/bach-wayland-1.sock"))
            );
        }
        for wrong in ["../wayland-2", "/run/user/1000/wayland-2"] {
            let said = socket(Some("/run/user/1000".into()), Some(wrong.into())).unwrap_err();
            assert!(said.contains("--socket PATH"), "{said}");
        }
        let not_text = std::ffi::OsString::from_vec(vec![b'w', 0xff]);
        assert!(socket(Some("/run/user/1000".into()), Some(not_text)).is_err());
        assert!(socket(None, None).is_err());
        assert!(socket(Some("relative".into()), None).is_err());
    }

    #[test]
    fn on_another_console_the_one_bach_core_that_runs_is_found() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-found-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let found = || socket(Some(folder.clone().into()), None);
        let named = |name: &str| folder.join(name);
        let _other = UnixListener::bind(named("bach-wm-wayland-4.sock")).unwrap();
        std::fs::write(named("bach-wayland-3.sock"), "").unwrap();
        assert_eq!(found(), Ok(named("bach-wayland-1.sock")));
        let second = UnixListener::bind(named("bach-wayland-2.sock")).unwrap();
        assert_eq!(found(), Ok(named("bach-wayland-2.sock")));
        let ends = |listener: UnixListener, name: &str| {
            drop(listener);
            let since = std::time::Instant::now();
            while UnixStream::connect(named(name)).is_ok() {
                assert!(since.elapsed() < Duration::from_secs(10), "{name}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let first = UnixListener::bind(named("bach-wayland-1.sock")).unwrap();
        ends(first, "bach-wayland-1.sock");
        assert_eq!(found(), Ok(named("bach-wayland-2.sock")));
        let _twelfth = UnixListener::bind(named("bach-wayland-12.sock")).unwrap();
        let said = found().unwrap_err();
        for name in ["bach-wayland-2.sock", "bach-wayland-12.sock"] {
            let line = format!("\n  --socket {}", named(name).display());
            assert!(said.contains(&line), "{said}");
        }
        assert!(!said.contains("wayland-1.sock"), "{said}");
        assert_eq!(
            socket(Some(folder.clone().into()), Some("wayland-7".into())),
            Ok(named("bach-wayland-7.sock"))
        );
        ends(second, "bach-wayland-2.sock");
        assert_eq!(found(), Ok(named("bach-wayland-12.sock")));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn lock_waits_longer_than_other_requests_and_fails_when_bach_core_says_so() {
        assert_eq!(parse(&words("lock")), Ok(Ask::Lock(None)));
        assert_eq!(
            parse(&words("lock --socket /run/x.sock")),
            Ok(Ask::Lock(Some(PathBuf::from("/run/x.sock"))))
        );
        assert_eq!(
            parse(&words("lock take")),
            Ok(Ask::Line("lock take\n".to_string(), None))
        );
        assert_eq!(parse(&words("lock check")), Ok(Ask::LockCheck(None)));
        assert_eq!(
            parse(&words("lock check --socket /run/x.sock")),
            Ok(Ask::LockCheck(Some(PathBuf::from("/run/x.sock"))))
        );
        for wrong in ["lock now", "lock --socket", "unlock", "lock check now"] {
            assert!(parse(&words(wrong)).is_err(), "{wrong}");
        }
        assert!(LOCK_WAIT > WAIT);
        assert!(refused(
            "failed: the session is locked and stays so\n",
            true
        ));
        assert!(refused(
            "refused: the settings have no `lock` block\n",
            true
        ));
        assert!(!refused("the session is locked\n", true));
        assert!(!refused("failed: a line of a status\n", false));
    }

    #[test]
    fn lock_take_starts_the_program_of_the_settings_or_hands_the_lock_to_the_one_it_names() {
        let named = |line: &str, socket: Option<&str>, program: &str, args: &str| {
            assert_eq!(
                parse(&words(line)),
                Ok(Ask::TakeTheLock(
                    socket.map(PathBuf::from),
                    program.to_string(),
                    words(args)
                )),
                "{line}"
            );
        };
        let alone = Ok(Ask::TakeTheLock(None, "swaylock".to_string(), Vec::new()));
        assert_eq!(parse(&words("lock take swaylock")), alone);
        named(
            "lock take --contract plain ./my-lock --socket /tmp/y take",
            None,
            "./my-lock",
            "--socket /tmp/y take",
        );
        for flags in [
            "--socket /run/x.sock --contract plain",
            "--contract plain --socket /run/x.sock",
        ] {
            let line = format!("lock take {flags} hyprlock -v");
            named(&line, Some("/run/x.sock"), "hyprlock", "-v");
        }
        assert_eq!(
            parse(&words("lock take --socket /run/x.sock")),
            Ok(Ask::Line(
                "lock take\n".to_string(),
                Some(PathBuf::from("/run/x.sock"))
            ))
        );
        for wrong in [
            "lock take --socket",
            "lock take --contract",
            "lock take --contract plain",
            "lock take --contract plain --contract plain swaylock",
            "lock take --socket /a --socket /b swaylock",
            "lock take --verbose swaylock",
            "lock --contract plain take swaylock",
        ] {
            assert_eq!(parse(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
        assert!(parse(&["lock", "take", ""].map(String::from)).is_err());
        let guarded = ["lock", "take", "--contract", "guarded 1", "./my-lock"];
        assert_eq!(
            parse(&guarded.map(String::from)).unwrap_err(),
            "bachctl cannot hand the lock over with the contract `guarded 1`, only with `plain`: the program checks the password itself"
        );
    }

    #[test]
    fn lock_take_waits_for_the_handover_as_long_as_for_a_lock_and_hears_a_failure() {
        let folder =
            std::env::temp_dir().join(format!("bachctl-test-take-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        assert_eq!(TAKING_THE_LOCK.within, LOCK_WAIT);
        let (_ours, theirs) = UnixStream::pair().unwrap();
        let said = format!("{LOCK_HANDED}; it has 10 seconds\n");
        let sent = format!("{said}{DONE}").into_bytes();
        let server = serve_once(&path, sent, Some(theirs.into()));
        let (text, _handed) = handed_over(&path, &TAKING_THE_LOCK).unwrap();
        assert_eq!(text, said);
        assert_eq!(server.join().unwrap(), LOCK_TAKE_PLAIN.as_bytes());
        for said in [
            "failed: the lock was not handed over",
            "refused: the session is not locked",
        ] {
            let _ = std::fs::remove_file(&path);
            let server = serve_once(&path, format!("{said}\n{DONE}").into_bytes(), None);
            assert_eq!(
                handed_over(&path, &TAKING_THE_LOCK).unwrap_err(),
                said.to_string()
            );
            server.join().unwrap();
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_answer_is_read_to_the_end_and_a_missing_bach_core_is_said_plainly() {
        let folder = std::env::temp_dir().join(format!("bachctl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let missing = ask_within(&path, STATUS, END, WAIT).unwrap_err();
        assert!(missing.contains("is it running?"), "{missing}");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = [0_u8; 7];
            stream.read_exact(&mut asked).unwrap();
            stream
                .write_all(b"bach status\nsession: active\nend of status\n")
                .unwrap();
            asked
        });
        assert_eq!(
            ask_within(&path, STATUS, END, WAIT).unwrap(),
            "bach status\nsession: active\n"
        );
        assert_eq!(&server.join().unwrap(), b"status\n");
        for (sent, said) in [
            (b"bach status\nsession: act".to_vec(), "cut short"),
            (UNKNOWN.as_bytes().to_vec(), "does not know"),
            (
                UNKNOWN.replace("Bach", "bach-core").into_bytes(),
                "does not know",
            ),
            (
                [b"x".repeat(64 * 1024), END.as_bytes().to_vec()].concat(),
                "longer than",
            ),
        ] {
            std::fs::remove_file(&path).unwrap();
            let listener = UnixListener::bind(&path).unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = [0_u8; 7];
                stream.read_exact(&mut asked).unwrap();
                let _ = stream.write_all(&sent);
            });
            let refused = ask_within(&path, STATUS, END, WAIT).unwrap_err();
            assert!(refused.contains(said), "{refused}");
            assert!(!refused.contains("session"), "{refused}");
            server.join().unwrap();
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_bach_core_that_never_answers_or_answers_slowly_costs_at_most_the_wait() {
        let folder = std::env::temp_dir().join(format!("bachctl-test-slow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("bach-wayland-1.sock");
        let silent = UnixListener::bind(&path).unwrap();
        let wait = Duration::from_millis(500);
        let started = std::time::Instant::now();
        let said = ask_within(&path, STATUS, END, wait).unwrap_err();
        assert!(said.contains("did not answer within"), "{said}");
        assert!(started.elapsed() < wait * 3);
        drop(silent);
        std::fs::remove_file(&path).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..100 {
                if stream.write_all(b"x").is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let started = std::time::Instant::now();
        assert!(ask_within(&path, STATUS, END, wait).is_err());
        assert!(started.elapsed() < wait * 3);
        let _ = std::fs::remove_dir_all(&folder);
    }
}

use std::ffi::OsString;
use std::fs::Metadata;
use std::io::{ErrorKind, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType, connect, socket_with};

use crate::say;
use crate::start::Starter;

pub const DBUS: &str = "dbus-update-activation-environment";
pub const SYSTEMD: &str = "systemctl";
pub const SYSTEMD_RUN: &str = "systemd-run";
pub const LASTS: &str = "--lasts-with";
pub const DISPLAY: &str = "WAYLAND_DISPLAY";
pub const TOLD: [&str; 5] = [
    DISPLAY,
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "DISPLAY",
    "BACH_SOCKET",
];
pub const STARTUP: Duration = Duration::from_secs(60);
pub const TOOL_WITHIN: Duration = Duration::from_secs(5);
pub const LOOKS_AGAIN: Duration = Duration::from_secs(5);
const PORTALS: &str = "*xdg-desktop-portal*.service";
const STANDING: &str = "bach-session.service";
const UNFINISHED: &str = "BACH_TAKES_OVER";
const UNFINISHED_SET: &str = "BACH_TAKES_OVER=1";
const UNIT: [&str; 9] = [
    "--user",
    "--quiet",
    "--collect",
    "--service-type=exec",
    "--unit=bach-session",
    "--property=BindsTo=graphical-session.target",
    "--property=Before=graphical-session.target",
    "--property=Wants=graphical-session-pre.target",
    "--property=After=graphical-session-pre.target",
];
const STOPS_WITHIN: u32 = 20;
const MAX_SAID: u64 = 1024 * 1024;
const LOOK_EVERY: Duration = Duration::from_millis(5);

#[derive(Clone, Debug)]
pub struct Own {
    named: Option<PathBuf>,
    running: PathBuf,
}

impl Own {
    pub fn program() -> Own {
        Own {
            named: std::env::current_exe().ok(),
            running: PathBuf::from(format!("/proc/{}/exe", std::process::id())),
        }
    }

    fn lasting(&self) -> &Path {
        self.named
            .as_deref()
            .filter(|named| is_one_file(named, &self.running))
            .unwrap_or(&self.running)
    }
}

fn is_one_file(one: &Path, other: &Path) -> bool {
    let file = |path: &Path| path.metadata().map(|found| (found.dev(), found.ino())).ok();
    file(one).is_some_and(|one| file(other) == Some(one))
}

#[derive(Clone, Debug)]
pub struct Session {
    pub variables: [(&'static str, OsString); 5],
    pub runtime: Option<PathBuf>,
    pub dbus: PathBuf,
    pub systemd: PathBuf,
    pub systemd_run: PathBuf,
    pub own: Own,
    pub looks_again: Duration,
}

#[derive(Debug)]
enum Named {
    NoSystemd,
    Bach,
    Unfinished,
    Nobody,
    Other { name: String, line: Option<OwnedFd> },
}

#[derive(Debug)]
enum Owed {
    Nothing,
    Later,
    Now(Named),
}

enum Standing {
    Stands,
    Stops,
    Ended,
}

#[derive(Debug)]
pub struct Untold {
    why: String,
    other: Option<Option<OwnedFd>>,
}

impl From<String> for Untold {
    fn from(why: String) -> Untold {
        Untold { why, other: None }
    }
}

impl Session {
    pub fn of(variable: impl Fn(&str) -> Option<OsString>, own: Own) -> Session {
        Session {
            variables: TOLD.map(|name| (name, variable(name).unwrap_or_default())),
            runtime: variable("XDG_RUNTIME_DIR").map(PathBuf::from),
            dbus: DBUS.into(),
            systemd: SYSTEMD.into(),
            systemd_run: SYSTEMD_RUN.into(),
            own,
            looks_again: LOOKS_AGAIN,
        }
    }

    fn display(&self) -> Option<&OsString> {
        self.variables
            .iter()
            .find(|(name, value)| *name == DISPLAY && !value.is_empty())
            .map(|(_, value)| value)
    }

    fn named(&self) -> Result<Named, String> {
        let mut asks = Command::new(&self.systemd);
        asks.args(["--user", "show-environment"]);
        let said = match says(asks, TOOL_WITHIN) {
            Ok(said) => said,
            Err(failed) if failed.missing => return Ok(Named::NoSystemd),
            Err(failed) => return Err(failed.why),
        };
        let Some(told) = said
            .lines()
            .find_map(|line| line.strip_prefix(DISPLAY)?.strip_prefix('='))
        else {
            return Ok(Named::Nobody);
        };
        let told = plain(told).ok_or_else(|| format!("systemd says {DISPLAY}={told}"))?;
        if self.display().is_some_and(|own| own == told) {
            let unfinished = said.lines().any(|line| line == UNFINISHED_SET);
            return Ok(if unfinished {
                Named::Unfinished
            } else {
                Named::Bach
            });
        }
        if told.is_empty() {
            return Ok(Named::Nobody);
        }
        let runtime = self.runtime.as_ref().ok_or("XDG_RUNTIME_DIR is not set")?;
        Ok(match reaches(&runtime.join(told))? {
            Reached::Nobody => Named::Nobody,
            Reached::Busy => Named::Other {
                name: told.to_string(),
                line: None,
            },
            Reached::Held(line) => Named::Other {
                name: told.to_string(),
                line: Some(line),
            },
        })
    }

    pub fn tell(&self) -> Result<(), Untold> {
        self.has_display()?;
        self.takes(self.named().map_err(unclear)?)
    }

    fn has_display(&self) -> Result<(), String> {
        self.display().map(|_| ()).ok_or_else(|| {
            format!(
                "{DISPLAY} is not set, so programs that D-Bus or systemd start will not find Bach"
            )
        })
    }

    fn takes(&self, named: Named) -> Result<(), Untold> {
        self.has_display()?;
        let systemd_runs = match named {
            Named::Other { name, line } => {
                return Err(Untold {
                    why: format!(
                        "another session of yours is running on {name}; programs that D-Bus or systemd start will open there and not in Bach until it ends"
                    ),
                    other: Some(line),
                });
            }
            Named::Bach | Named::Unfinished | Named::Nobody => true,
            Named::NoSystemd => false,
        };
        let first = ["--user", "import-environment", UNFINISHED];
        let systemd = systemd_runs.then(|| self.tells(&self.systemd, &first));
        let dbus = self.tells(&self.dbus, &[]);
        let systemd = systemd.map(|told| {
            let knows_bach = told.is_ok();
            let done = [
                told.map_err(|failed| not_found("systemd", &failed)),
                self.portals_end(),
                if knows_bach { self.stands() } else { Ok(()) },
            ];
            let failed: Vec<String> = done.into_iter().filter_map(Result::err).collect();
            if failed.is_empty() {
                self.asks(&["unset-environment", UNFINISHED])
            } else {
                Err(failed.join("; "))
            }
        });
        let dbus = dbus.map_err(|failed| not_found("D-Bus", &failed));
        let failed: Vec<String> = [dbus, systemd.unwrap_or(Ok(()))]
            .into_iter()
            .filter_map(Result::err)
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; ").into())
        }
    }

    fn tells(&self, tool: &Path, first: &[&str]) -> Result<(), Failed> {
        let mut command = Command::new(tool);
        command
            .args(first)
            .args(self.variables.iter().map(|(name, _)| name))
            .env(UNFINISHED, "1")
            .envs(self.variables.iter().cloned());
        finishes(command, TOOL_WITHIN)
    }

    fn asks(&self, words: &[&str]) -> Result<(), String> {
        let mut command = Command::new(&self.systemd);
        command.arg("--user").args(words);
        finishes(command, TOOL_WITHIN)
            .map_err(|failed| format!("{}: {}", words.join(" "), failed.why))
    }

    fn portals_end(&self) -> Result<(), String> {
        let failed: Vec<String> = ["stop", "reset-failed"]
            .into_iter()
            .filter_map(|verb| self.asks(&[verb, PORTALS]).err())
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "the portals of an earlier session may go on, and file dialogs may not open in Bach: {}",
                failed.join("; ")
            ))
        }
    }

    fn stands(&self) -> Result<(), String> {
        let display = self.display().zip(self.runtime.as_ref());
        let started = display
            .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_string())
            .and_then(|(display, runtime)| {
                let mut command = Command::new(&self.systemd_run);
                command
                    .args(UNIT)
                    .arg("--")
                    .arg(self.own.lasting())
                    .arg(LASTS);
                command.arg(runtime.join(display));
                finishes(command, TOOL_WITHIN).map_err(|failed| failed.why)
            });
        started
            .or_else(|why| self.asks(&["is-active", STANDING]).map_err(|_| why))
            .map_err(|why| {
                format!(
                    "systemd does not know that a graphical session runs, and portals and other services that wait for one may not start: {why}"
                )
            })
    }

    fn owed(&self) -> Result<Owed, String> {
        let named = match self.named()? {
            Named::Bach => match self.standing()? {
                Standing::Stands => return Ok(Owed::Nothing),
                Standing::Stops => return Ok(Owed::Later),
                Standing::Ended => self.named()?,
            },
            named => named,
        };
        Ok(match named {
            Named::NoSystemd => Owed::Nothing,
            named => Owed::Now(named),
        })
    }

    fn standing(&self) -> Result<Standing, String> {
        let mut asks = Command::new(&self.systemd);
        asks.args(["--user", "show", "--property=ActiveState", "--value"]);
        asks.arg(STANDING);
        let state = says(asks, TOOL_WITHIN)
            .map_err(|failed| format!("the state of {STANDING}: {}", failed.why))?;
        Ok(match state.trim() {
            "inactive" | "failed" => Standing::Ended,
            "deactivating" => Standing::Stops,
            _ => Standing::Stands,
        })
    }

    fn follows(&self, mut other: Option<OwnedFd>) {
        let mut stops = 0;
        loop {
            if let Some(line) = other.take() {
                breaks(&line);
            }
            std::thread::sleep(self.looks_again);
            let taken = match self.owed() {
                Ok(Owed::Nothing) => return,
                Ok(Owed::Later) => {
                    stops += 1;
                    if stops < STOPS_WITHIN {
                        continue;
                    }
                    Err(format!(
                        "{STANDING} does not finish stopping, so portals and other services that wait for a graphical session may not start"
                    )
                    .into())
                }
                Ok(Owed::Now(named)) => self.takes(named),
                Err(why) => Err(unclear(why).into()),
            };
            match taken {
                Ok(()) => {
                    say("programs that D-Bus or systemd start open in Bach from now on");
                    return;
                }
                Err(Untold {
                    other: Some(line), ..
                }) => other = line,
                Err(untold) => {
                    say(&untold.why);
                    return;
                }
            }
        }
    }

    fn goes_on(&self) {
        match self.owed() {
            Ok(Owed::Nothing) => {}
            Ok(Owed::Now(Named::Other { line, .. })) => self.follows(line),
            Ok(Owed::Later | Owed::Now(_)) => self.follows(None),
            Err(why) => say(&unclear(why)),
        }
    }
}

fn not_found(who: &str, failed: &Failed) -> String {
    format!(
        "programs that {who} starts will not find Bach: {}",
        failed.why
    )
}

fn unclear(why: String) -> String {
    format!(
        "it is not clear whether another session of yours is running, so programs that D-Bus or systemd start may not open in Bach: {why}"
    )
}

fn breaks(line: &impl AsFd) {
    while let Err(Errno::INTR) = poll(&mut [PollFd::new(line, PollFlags::empty())], None) {}
}

pub fn lasts_with(path: &Path) -> Result<(), String> {
    let line = std::fs::metadata(path)
        .and_then(|bach| holds(path, &bach))
        .map_err(|error| format!("cannot hold on to {}: {error}", path.display()))?;
    breaks(&line);
    Ok(())
}

fn holds(path: &Path, bach: &Metadata) -> std::io::Result<UnixStream> {
    let line = UnixStream::connect(path)?;
    let now = std::fs::metadata(path)?;
    let same = (now.dev(), now.ino()) == (bach.dev(), bach.ino());
    same.then_some(line)
        .ok_or_else(|| std::io::Error::other("another server took its place"))
}

fn plain(value: &str) -> Option<&str> {
    let inside = value
        .strip_prefix("$'")
        .and_then(|rest| rest.strip_suffix('\''));
    let value = inside.unwrap_or(value);
    let escaped = value.contains(['\'', '"', '\\', '$']);
    (!escaped).then_some(value)
}

enum Reached {
    Nobody,
    Busy,
    Held(OwnedFd),
}

fn reaches(path: &Path) -> Result<Reached, String> {
    let flags = SocketFlags::NONBLOCK | SocketFlags::CLOEXEC;
    let tried = SocketAddrUnix::new(path).and_then(|address| {
        let socket = socket_with(AddressFamily::UNIX, SocketType::STREAM, flags, None)?;
        connect(&socket, &address).map(|()| socket)
    });
    match tried {
        Ok(socket) => Ok(Reached::Held(socket)),
        Err(Errno::AGAIN) => Ok(Reached::Busy),
        Err(Errno::CONNREFUSED | Errno::NOENT) => Ok(Reached::Nobody),
        Err(error) => Err(format!("{} cannot be tried: {error}", path.display())),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Failed {
    why: String,
    missing: bool,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed {
            why,
            missing: false,
        }
    }
}

fn starts(command: &mut Command, out: Stdio) -> Result<Child, Failed> {
    command
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| Failed {
            why: format!("cannot start {}: {error}", shown(command)),
            missing: error.kind() == ErrorKind::NotFound,
        })
}

fn shown(command: &Command) -> String {
    command.get_program().display().to_string()
}

fn ended(child: &mut Child, until: Instant) -> Option<ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < until => std::thread::sleep(LOOK_EVERY),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn succeeds(child: &mut Child, name: &str, within: Duration, until: Instant) -> Result<(), Failed> {
    let status = ended(child, until)
        .ok_or_else(|| format!("{name} was not done in {} seconds", within.as_secs()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed: {status}").into())
    }
}

fn finishes(mut command: Command, within: Duration) -> Result<(), Failed> {
    let until = Instant::now() + within;
    let mut child = starts(&mut command, Stdio::null())?;
    succeeds(&mut child, &shown(&command), within, until)
}

fn says(mut command: Command, within: Duration) -> Result<String, Failed> {
    let until = Instant::now() + within;
    let name = shown(&command);
    let mut child = starts(&mut command, Stdio::piped())?;
    let (tells, told) = sync_channel(1);
    if let Some(out) = child.stdout.take() {
        std::thread::Builder::new()
            .name("bach-wm-hears".to_string())
            .spawn(move || {
                let mut said = String::new();
                let read = out.take(MAX_SAID).read_to_string(&mut said);
                let _ = tells.send(read.map(|_| said));
            })
            .map_err(|e| format!("cannot hear {name}: {e}"))
            .inspect_err(|_| {
                let _ = child.kill();
                let _ = child.wait();
            })?;
    }
    succeeds(&mut child, &name, within, until)?;
    let left = until.saturating_duration_since(Instant::now());
    match told.recv_timeout(left) {
        Ok(Ok(said)) if u64::try_from(said.len()).is_ok_and(|long| long < MAX_SAID) => Ok(said),
        Ok(Ok(_)) => Err(format!("{name} said too much").into()),
        Ok(Err(error)) => Err(format!("cannot read what {name} says: {error}").into()),
        Err(_) => Err(format!("{name} was not done in {} seconds", within.as_secs()).into()),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Begin {
    pub login: bool,
    pub programs: Vec<Vec<String>>,
}

pub fn begin(begin: Begin, session: Option<Session>, starter: Starter) -> Result<(), String> {
    if session.is_none() && begin.programs.is_empty() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("bach-wm-begins".to_string())
        .spawn(move || {
            let told = session
                .as_ref()
                .filter(|_| begin.login)
                .map(Session::tell)
                .and_then(Result::err);
            if let Some(untold) = &told {
                say(&untold.why);
            }
            for argv in begin.programs {
                if let Err(why) = starter.start_when_free(argv) {
                    say(&why);
                }
            }
            let Some(session) = session else {
                return;
            };
            match told.and_then(|untold| untold.other) {
                Some(line) => session.follows(line),
                None if !begin.login => session.goes_on(),
                None => {}
            }
        })
        .map(drop)
        .map_err(|e| format!("cannot make the thread that starts the session's programs: {e}"))
}

#[cfg(test)]
mod tests;

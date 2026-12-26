mod beside;
mod guard;
mod marked;
mod serve;
mod wire;

use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use bach_config::OWN_LOCK;
use bach_config::login::OWN_LOGIN;
use rustix::io::Errno;
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage,
    SendFlags, Shutdown, SocketFlags, SocketType, recvmsg, sendmsg, shutdown, socketpair,
};

pub use serve::{CHILDREN_MOST, KILL_AFTER, LOOSE_MOST, TERM_AFTER};

pub use wire::{Ending, HandedAs, Heard, Helper, Own};

pub const FLAG: &str = "--starter";
pub const GUARD: &str = "bach-guard";
pub const OWN_WM: &str = "bach-wm";
pub const OWN_SATELLITE: &str = "bach-xwayland-satellite";
pub const GREETD: &str = "GREETD_SOCK";
pub const LOGIN_STAGE: &str = "BACH_LOGIN_STAGE";
pub(crate) const BESIDE: Beside<'static> = Beside {
    guard: GUARD,
    lock: OWN_LOCK,
    login: OWN_LOGIN,
    kept: &[OWN_WM, OWN_SATELLITE],
};
const HEARD_AT_ONCE: usize = 64;
const LOOKS_EVERY: Duration = Duration::from_millis(10);

pub(crate) struct Beside<'a> {
    pub(crate) guard: &'a str,
    pub(crate) lock: &'a str,
    pub(crate) login: &'a str,
    pub(crate) kept: &'a [&'a str],
}

pub struct Starter {
    socket: OwnedFd,
    child: Child,
    next: u64,
    gone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Refused(String),
    Busy,
    Gone,
}

pub const TOLD: [(&str, &str); 3] = [
    ("XDG_SESSION_TYPE", "wayland"),
    ("XDG_CURRENT_DESKTOP", "Bach"),
    ("ELECTRON_OZONE_PLATFORM_HINT", "auto"),
];
pub(crate) const UNLESS_SET: (&str, &str) = ("QT_QPA_PLATFORMTHEME", "gtk3");
pub const CONTROL_SOCKET: &str = "BACH_SOCKET";
pub const SLEPT: &str = "BACH_LOGIN_SLEPT";
const NOT_TOLD: [&str; 5] = ["DISPLAY", CONTROL_SOCKET, GREETD, LOGIN_STAGE, SLEPT];

fn launching(exe: &Path) -> Command {
    let own = std::env::var_os(UNLESS_SET.0);
    launching_beside(exe, own.is_some_and(|own| !own.is_empty()))
}

fn launching_beside(exe: &Path, has_own: bool) -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "the starter marks every handle it is born with close-on-exec (ADR 0191)"
    )]
    let mut command = Command::new(exe);
    command.arg(FLAG).envs(TOLD);
    if !has_own {
        command.env(UNLESS_SET.0, UNLESS_SET.1);
    }
    for name in NOT_TOLD {
        command.env_remove(name);
    }
    command
}

impl Starter {
    pub fn launch() -> Result<Starter, String> {
        Starter::launch_from(&this_program()?)
    }

    pub fn launch_from(exe: &Path) -> Result<Starter, String> {
        Starter::launched(launching(exe))
    }

    pub fn launch_for_a_login(exe: &Path) -> Result<Starter, String> {
        let mut command = launching(exe);
        if let Some(greetd) = std::env::var_os(GREETD) {
            command.env(GREETD, greetd);
        }
        Starter::launched(command)
    }

    pub fn launch_apart(exe: &Path, runtime_folder: &Path) -> Result<Starter, String> {
        let mut command = launching(exe);
        command.env("XDG_RUNTIME_DIR", runtime_folder);
        Starter::launched(command)
    }

    pub fn launch_apart_for_a_login(exe: &Path, runtime_folder: &Path) -> Result<Starter, String> {
        let mut command = launching(exe);
        command.env("XDG_RUNTIME_DIR", runtime_folder);
        command.env(LOGIN_STAGE, runtime_folder);
        Starter::launched(command)
    }

    fn launched(mut command: Command) -> Result<Starter, String> {
        let (socket, theirs) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .map_err(|error| format!("cannot make the starter's connection: {error}"))?;
        let child = command
            .stdin(Stdio::from(theirs))
            .process_group(0)
            .spawn()
            .map_err(|error| format!("cannot start the starter: {error}"))?;
        Ok(Starter {
            socket,
            child,
            next: 1,
            gone: false,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn start(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
    ) -> Result<u64, Trouble> {
        self.start_as(program, args, env, &[], handed, wire::Kind::Loose)
    }

    pub fn start_bound(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
    ) -> Result<u64, Trouble> {
        self.start_as(program, args, env, &[], handed, wire::Kind::Bound)
    }

    pub fn start_without(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble> {
        let bound = wire::Kind::Bound;
        self.start_as(program, args, env, without, Some(handed), bound)
    }

    pub fn start_own(
        &mut self,
        own: Own,
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble> {
        let name = match own {
            Own::Lock => OWN_LOCK,
            Own::Login => OWN_LOGIN,
        };
        let own = wire::Kind::Own(own);
        self.start_as(name, &[], env, without, Some(handed), own)
    }

    pub fn start_helper(&mut self, helper: Helper, line: BorrowedFd<'_>) -> Result<u64, Trouble> {
        let id = self.next;
        self.asks(&wire::Asked::help(id, helper), Some(line))?;
        self.next = self.next.wrapping_add(1).max(1);
        Ok(id)
    }

    fn start_as(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        without: &[&str],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
        kind: wire::Kind,
    ) -> Result<u64, Trouble> {
        let id = self.next;
        let (handed_as, file) = handed.unzip();
        let ask = wire::Ask {
            id,
            program: program.to_string(),
            args: args.iter().map(ToString::to_string).collect(),
            env: env
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            without: without.iter().map(ToString::to_string).collect(),
            handed_as,
            kind,
        };
        let bytes = ask
            .encode()
            .map_err(|wrong| Trouble::Refused(format!("{wrong:?}")))?;
        self.asks(&bytes, file)?;
        self.next = self.next.wrapping_add(1).max(1);
        Ok(id)
    }

    pub fn end(&mut self, id: u64) -> Result<(), Trouble> {
        self.asks(&wire::Asked::end(id), None)
    }

    pub fn kill(&mut self, id: u64) -> Result<(), Trouble> {
        self.asks(&wire::Asked::kill(id), None)
    }

    fn asks(&mut self, bytes: &[u8], file: Option<BorrowedFd<'_>>) -> Result<(), Trouble> {
        if self.gone {
            return Err(Trouble::Gone);
        }
        let files: Vec<BorrowedFd<'_>> = file.into_iter().collect();
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = SendAncillaryBuffer::new(&mut space);
        if !files.is_empty() && !ancillary.push(SendAncillaryMessage::ScmRights(&files)) {
            return Err(Trouble::Refused("cannot attach the connection".to_string()));
        }
        loop {
            match sendmsg(
                &self.socket,
                &[IoSlice::new(bytes)],
                &mut ancillary,
                SendFlags::NOSIGNAL | SendFlags::DONTWAIT,
            ) {
                Ok(_) => return Ok(()),
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => return Err(Trouble::Busy),
                Err(_) => return Err(Trouble::Gone),
            }
        }
    }

    pub fn heard(&mut self) -> Result<Vec<Heard>, Trouble> {
        if self.gone {
            return Err(Trouble::Gone);
        }
        let mut heard = Vec::new();
        let mut bytes = vec![0; 1024];
        while heard.len() < HEARD_AT_ONCE {
            let mut ancillary = RecvAncillaryBuffer::default();
            match recvmsg(
                &self.socket,
                &mut [IoSliceMut::new(&mut bytes)],
                &mut ancillary,
                RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
            ) {
                Ok(message) if message.bytes == 0 => {
                    self.gone = true;
                    break;
                }
                Ok(message) => {
                    if let Some(Ok(one)) = bytes.get(..message.bytes).map(Heard::decode) {
                        heard.push(one);
                    }
                }
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => break,
                Err(_) => {
                    self.gone = true;
                    break;
                }
            }
        }
        if self.gone && heard.is_empty() {
            return Err(Trouble::Gone);
        }
        Ok(heard)
    }

    pub fn stop(mut self) -> std::io::Result<ExitStatus> {
        let _ = shutdown(&self.socket, Shutdown::Both);
        drop(self.socket);
        self.child.wait()
    }

    pub fn stop_within(mut self, most: Duration) -> Result<(), String> {
        let _ = shutdown(&self.socket, Shutdown::Both);
        drop(self.socket);
        let last = Instant::now() + most;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(format!("the starter did not end cleanly: {status}"));
                }
                Ok(None) => {}
                Err(error) => {
                    return Err(format!("cannot ask for the end of the starter: {error}"));
                }
            }
            let left = last.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(LOOKS_EVERY));
        }
        Err(format!(
            "the starter, process {}, did not end within {} seconds; it ends its programs and itself as soon as it runs again",
            self.child.id(),
            most.as_secs()
        ))
    }
}

impl AsFd for Starter {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}

pub(crate) fn this_program() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("cannot find Bach to start the starter: {error}"))
}

pub fn serve() -> Result<(), String> {
    serve_with(&BESIDE)
}

pub(crate) fn serve_with(names: &Beside<'_>) -> Result<(), String> {
    marked::mark_every_handle()?;
    let stdin = std::io::stdin();
    serve::serve(stdin.as_fd(), names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn qt_follows_gtk_unless_the_person_chose_something_else() {
        let (name, value) = (OsStr::new(UNLESS_SET.0), OsStr::new(UNLESS_SET.1));
        for (has_own, wanted) in [(false, Some(Some(value))), (true, None)] {
            let command = launching_beside(Path::new("bach"), has_own);
            let told = command.get_envs().find(|(one, _)| *one == name);
            assert_eq!(told.map(|(_, value)| value), wanted);
        }
    }

    #[test]
    fn the_starter_is_told_of_a_wayland_session_and_of_no_x_server_or_other_bach() {
        let command = launching(Path::new("bach"));
        let told: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        for (name, value) in TOLD {
            assert!(
                told.contains(&(OsStr::new(name), Some(OsStr::new(value)))),
                "{told:?}"
            );
        }
        assert!(
            told.contains(&(OsStr::new("DISPLAY"), None)),
            "a program would open its window on another session's X server: {told:?}"
        );
        assert!(told.contains(&(OsStr::new("BACH_LOGIN_SLEPT"), None)));
        assert!(
            told.contains(&(OsStr::new("BACH_SOCKET"), None)),
            "a program would ask another Bach: {told:?}"
        );
        assert!(
            told.contains(&(OsStr::new("GREETD_SOCK"), None)),
            "a program of a session could talk to greetd: {told:?}"
        );
    }
}

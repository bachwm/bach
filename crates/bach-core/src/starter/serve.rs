use std::fs::{self, File};
use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
#[cfg(test)]
use std::os::fd::AsFd;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::{Errno, FdFlags, fcntl_setfd};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
    SendFlags, SocketType, recvmsg, sendmsg, sockopt,
};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

use super::guard::{Guard, LOCKS, LOGS_IN, LOOKS};
use super::wire::{Ask, Asked, Ending, HandedAs, Heard, Helper, Kind, MESSAGE_MOST, Own, cut};
use super::{Beside, GUARD, beside};
use crate::listener;

pub const CHILDREN_MOST: usize = 64;
pub const LOOSE_MOST: usize = 48;
pub const TERM_AFTER: Duration = Duration::from_millis(500);
pub const KILL_AFTER: Duration = Duration::from_secs(1);
const CLOSE_ON_EXEC: u32 = 0o2_000_000;
const NAME_MOST: usize = 256;
const BACH: &str = "bach";
const THIS_PROGRAM: &str = "/proc/self/exe";

struct Programs {
    lock: Result<File, String>,
    login: Result<File, String>,
    kept: Vec<(String, File)>,
}

impl Programs {
    fn runs(&self, ask: &Ask) -> Result<String, String> {
        let own = match ask.kind {
            Kind::Loose => return Ok(ask.program.clone()),
            Kind::Bound => {
                let kept = self.kept.iter().find(|(name, _)| *name == ask.program);
                return Ok(
                    kept.map_or_else(|| ask.program.clone(), |(_, file)| beside::path_of(file))
                );
            }
            Kind::Own(Own::Lock) => &self.lock,
            Kind::Own(Own::Login) => &self.login,
        };
        own.as_ref().map(beside::path_of).map_err(Clone::clone)
    }
}

struct Running {
    id: u64,
    child: Child,
    pidfd: OwnedFd,
    stage: Stage,
    bound: bool,
    connected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Running,
    LetGo(Instant),
    Termed(Instant),
    Killed,
}

pub fn serve(socket: BorrowedFd<'_>, names: &Beside<'_>) -> Result<(), String> {
    match sockopt::socket_type(socket) {
        Ok(SocketType::SEQPACKET) => {}
        _ => return Err("bach --starter is started by Bach itself".to_string()),
    }
    let status = fs::read_to_string("/proc/thread-self/status")
        .map_err(|error| format!("the starter cannot read its own status: {error}"))?;
    if ignores_child_ends(&status) {
        return Err(
            "the starter was started with the end of its programs ignored, so it could not tell when they end"
                .to_string(),
        );
    }
    if blocks_signals(&status) {
        return Err(
            "the starter was started with signals blocked, which every program it starts would keep"
                .to_string(),
        );
    }
    let guard = Guard::beside_bach(names.guard);
    let own = Programs {
        lock: beside::bach(names.lock, Ok),
        login: beside::bach(names.login, Ok),
        kept: names
            .kept
            .iter()
            .filter_map(|name| Some((name.to_string(), beside::program(name)?)))
            .collect(),
    };
    let mut running: Vec<Running> = Vec::new();
    loop {
        let (asked, let_go, ended) = wait(socket, &running)?;
        if let_go {
            return finish(socket, running);
        }
        let mut told = Ok(());
        for index in ended.into_iter().rev() {
            if index < running.len() {
                let done = running.swap_remove(index);
                let heard = reaped(done)?;
                if told.is_ok() {
                    told = tell(socket, &heard);
                }
            }
        }
        press_late(&mut running, Instant::now());
        if told.is_err() {
            return finish(socket, running);
        }
        if asked {
            let told = match receive(socket)? {
                None => return finish(socket, running),
                Some(Err(heard)) => tell(socket, &heard),
                Some(Ok((Asked::Start(ask), handed))) => {
                    let heard = start(&ask, &own, handed, &mut running);
                    tell(socket, &heard)
                }
                Some(Ok((Asked::Help(id, helper), line))) => {
                    let heard = start_helper(id, helper, guard.as_ref(), line, &mut running);
                    tell(socket, &heard)
                }
                Some(Ok((Asked::End(id), _))) => {
                    end(id, &mut running, Instant::now());
                    Ok(())
                }
                Some(Ok((Asked::Kill(id), _))) => {
                    if let Some(run) = running.iter_mut().find(|run| run.id == id) {
                        kill(run);
                    }
                    Ok(())
                }
            };
            if told.is_err() {
                return finish(socket, running);
            }
        }
    }
}

fn end(id: u64, running: &mut [Running], now: Instant) {
    let Some(run) = running.iter_mut().find(|run| run.id == id) else {
        return;
    };
    if run.stage != Stage::Running {
        return;
    }
    if run.connected {
        run.stage = Stage::LetGo(now + TERM_AFTER);
    } else {
        term(run, now);
    }
}

fn term(run: &mut Running, now: Instant) {
    let _ = pidfd_send_signal(&run.pidfd, Signal::TERM);
    run.stage = Stage::Termed(now + KILL_AFTER);
}

fn kill(run: &mut Running) {
    let _ = pidfd_send_signal(&run.pidfd, Signal::KILL);
    run.stage = Stage::Killed;
}

fn press_late(running: &mut [Running], now: Instant) {
    for run in running.iter_mut() {
        match run.stage {
            Stage::LetGo(at) if at <= now => term(run, now),
            Stage::Termed(at) if at <= now => kill(run),
            _ => {}
        }
    }
}

fn press_due(running: &[Running]) -> Option<Instant> {
    running
        .iter()
        .filter_map(|run| match run.stage {
            Stage::LetGo(at) | Stage::Termed(at) => Some(at),
            Stage::Running | Stage::Killed => None,
        })
        .min()
}

fn finish(socket: BorrowedFd<'_>, mut running: Vec<Running>) -> Result<(), String> {
    loop {
        while let Ok(Some(received)) = receive_now(socket) {
            if let Ok((Asked::End(id), _)) = received {
                end(id, &mut running, Instant::now());
            }
        }
        let bound: Vec<u64> = running
            .iter()
            .filter(|run| run.bound)
            .map(|run| run.id)
            .collect();
        for id in bound {
            end(id, &mut running, Instant::now());
        }
        running.retain(|run| run.stage != Stage::Running);
        if running.is_empty() {
            return Ok(());
        }
        let (_, _, ended) = wait_on(None, &running)?;
        for index in ended.into_iter().rev() {
            if index < running.len() {
                let mut done = running.swap_remove(index);
                let _ = done.child.wait();
            }
        }
        press_late(&mut running, Instant::now());
    }
}

type Woken = (bool, bool, Vec<usize>);

fn wait(socket: BorrowedFd<'_>, running: &[Running]) -> Result<Woken, String> {
    wait_on(Some(socket), running)
}

fn wait_on(socket: Option<BorrowedFd<'_>>, running: &[Running]) -> Result<Woken, String> {
    let mut fds: Vec<PollFd<'_>> = socket
        .map(|socket| PollFd::from_borrowed_fd(socket, PollFlags::IN))
        .into_iter()
        .chain(
            running
                .iter()
                .map(|run| PollFd::new(&run.pidfd, PollFlags::IN)),
        )
        .collect();
    let first = press_due(running);
    loop {
        let timeout = first.map(|at| {
            let left = at.saturating_duration_since(Instant::now());
            Timespec {
                tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
                tv_nsec: i64::from(left.subsec_nanos()),
            }
        });
        match poll(&mut fds, timeout.as_ref()) {
            Ok(_) => break,
            Err(Errno::INTR) => {}
            Err(error) => return Err(format!("the starter cannot wait: {error}")),
        }
    }
    if socket.is_none() {
        let ended = fds
            .iter()
            .enumerate()
            .filter_map(|(index, fd)| (!fd.revents().is_empty()).then_some(index))
            .collect();
        return Ok((false, false, ended));
    }
    let mut ready = fds.iter().map(PollFd::revents);
    let ours = ready.next().unwrap_or(PollFlags::empty());
    let let_go = ours.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL);
    let asked = ours.contains(PollFlags::IN);
    let ended = ready
        .enumerate()
        .filter_map(|(index, ready)| (!ready.is_empty()).then_some(index))
        .collect();
    Ok((asked, let_go, ended))
}

type Received = Option<Result<(Asked, Option<OwnedFd>), Heard>>;

fn receive(socket: BorrowedFd<'_>) -> Result<Received, String> {
    receive_with(socket, RecvFlags::CMSG_CLOEXEC)
}

fn receive_now(socket: BorrowedFd<'_>) -> Result<Received, String> {
    receive_with(socket, RecvFlags::CMSG_CLOEXEC | RecvFlags::DONTWAIT)
}

fn receive_with(socket: BorrowedFd<'_>, flags: RecvFlags) -> Result<Received, String> {
    let mut bytes = vec![0; MESSAGE_MOST];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = RecvAncillaryBuffer::new(&mut space);
    let message = loop {
        match recvmsg(
            socket,
            &mut [IoSliceMut::new(&mut bytes)],
            &mut ancillary,
            flags,
        ) {
            Ok(message) => break message,
            Err(Errno::AGAIN) if flags.contains(RecvFlags::DONTWAIT) => return Ok(None),
            Err(Errno::INTR | Errno::AGAIN) => {}
            Err(_) => return Ok(None),
        }
    };
    if message.bytes == 0 {
        return Ok(None);
    }
    let mut files: Vec<OwnedFd> = Vec::new();
    for piece in ancillary.drain() {
        if let RecvAncillaryMessage::ScmRights(received) = piece {
            files.extend(received);
        }
    }
    let refused = |why: &str| {
        Ok(Some(Err(Heard::Failed {
            id: 0,
            why: why.to_string(),
        })))
    };
    if message
        .flags
        .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
    {
        return refused("the ask was longer than the starter takes");
    }
    let Some(bytes) = bytes.get(..message.bytes) else {
        return refused("the ask was longer than the starter takes");
    };
    let ask = match Asked::decode(bytes) {
        Ok(Asked::Start(ask)) => ask,
        Ok(asked @ Asked::Help(..)) if files.len() == 1 => {
            return Ok(Some(Ok((asked, files.pop()))));
        }
        Ok(Asked::Help(..)) => return refused("an ask for a helper came without its line"),
        Ok(asked @ (Asked::End(_) | Asked::Kill(_))) if files.is_empty() => {
            return Ok(Some(Ok((asked, None))));
        }
        Ok(Asked::End(_) | Asked::Kill(_)) => {
            return refused("an ask to end a program came with files");
        }
        Err(wrong) => return refused(&format!("the ask could not be read: {wrong:?}")),
    };
    let handed = files.pop();
    if !files.is_empty() || ask.handed_as.is_some() != handed.is_some() {
        return Ok(Some(Err(Heard::Failed {
            id: ask.id,
            why: "the ask came with the wrong files".to_string(),
        })));
    }
    Ok(Some(Ok((Asked::Start(ask), handed))))
}

fn start(ask: &Ask, own: &Programs, handed: Option<OwnedFd>, running: &mut Vec<Running>) -> Heard {
    let program = match own.runs(ask) {
        Ok(program) => program,
        Err(why) => return Heard::Failed { id: ask.id, why },
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "the starter holds no handle a program could keep (ADR 0191)"
    )]
    let mut command = Command::new(program);
    command
        .arg0(&ask.program)
        .args(&ask.args)
        .stdin(Stdio::null());
    for name in &ask.without {
        command.env_remove(name);
    }
    command.envs(ask.env.iter().map(|(key, value)| (key, value)));
    if let (Some(handed_as), Some(file)) = (&ask.handed_as, &handed) {
        if let Err(error) = fcntl_setfd(file, FdFlags::empty()) {
            return Heard::Failed {
                id: ask.id,
                why: format!("cannot hand the connection over: {error}"),
            };
        }
        let number = file.as_raw_fd().to_string();
        match handed_as {
            HandedAs::Variable(name) => command.env(name, number),
            HandedAs::Argument(flag) => command.arg(flag).arg(number),
        };
    }
    let run = Starting {
        id: ask.id,
        name: &ask.program,
        bound: ask.kind != Kind::Loose,
        connected: matches!(&ask.handed_as, Some(HandedAs::Variable(_))),
    };
    let starts = || command.process_group(0).spawn();
    spawn(starts, handed.as_ref(), &run, running)
}

fn start_helper(
    id: u64,
    helper: Helper,
    guard: Result<&Guard, &String>,
    line: Option<OwnedFd>,
    running: &mut Vec<Running>,
) -> Heard {
    let failed = |why: String| Heard::Failed { id, why };
    let Some(line) = line else {
        return failed("the helper got no line".to_string());
    };
    let run = |name| Starting {
        id,
        name,
        bound: true,
        connected: true,
    };
    let part = match helper {
        Helper::Listener => {
            return spawn(|| starts_listening(line), None, &run(BACH), running);
        }
        Helper::Guard => LOCKS,
        Helper::LoginGuard => LOGS_IN,
        Helper::Look => LOOKS,
    };
    match guard {
        Ok(guard) => spawn(|| guard.starts(part, &line), None, &run(GUARD), running),
        Err(why) => failed(why.clone()),
    }
}

fn starts_listening(line: OwnedFd) -> std::io::Result<Child> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the starter holds no handle a program could keep (ADR 0191)"
    )]
    Command::new(THIS_PROGRAM)
        .arg0(BACH)
        .arg(listener::FLAG)
        .stdin(Stdio::from(line))
        .process_group(0)
        .spawn()
}

fn quoted(name: &str) -> String {
    let command = bach_config::Command {
        program: name.to_string(),
        args: Vec::new(),
    };
    let shown = command.shown();
    let name = cut(&shown, NAME_MOST);
    let more = if name.len() < shown.len() { "…" } else { "" };
    format!("`{name}{more}`")
}

struct Starting<'a> {
    id: u64,
    name: &'a str,
    bound: bool,
    connected: bool,
}

fn spawn(
    starts: impl FnOnce() -> std::io::Result<Child>,
    handed: Option<&OwnedFd>,
    run: &Starting<'_>,
    running: &mut Vec<Running>,
) -> Heard {
    let id = run.id;
    let failed = |why: String| Heard::Failed { id, why };
    let loose = || running.iter().filter(|run| !run.bound).count();
    if running.len() >= CHILDREN_MOST {
        return failed(format!(
            "{CHILDREN_MOST} programs are already running from the starter"
        ));
    }
    if !run.bound && loose() >= LOOSE_MOST {
        return failed(format!(
            "{LOOSE_MOST} emergency terminals are already open, and the other places are kept for the lock"
        ));
    }
    match bare(handed.map(AsRawFd::as_raw_fd)) {
        Ok(leaking) if leaking.is_empty() => {}
        Ok(leaking) => {
            return failed(format!(
                "the starter holds handles a program would keep: {leaking:?}"
            ));
        }
        Err(error) => return failed(format!("the starter cannot look at its handles: {error}")),
    }
    let child = match starts() {
        Ok(child) => child,
        Err(error) => return failed(format!("cannot start {}: {error}", quoted(run.name))),
    };
    let pid = child.id();
    match pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
        Ok(pidfd) => {
            running.push(Running {
                id,
                child,
                pidfd,
                stage: Stage::Running,
                bound: run.bound,
                connected: run.connected,
            });
            Heard::Started { id, pid }
        }
        Err(error) => {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
            failed(format!("cannot follow the program it started: {error}"))
        }
    }
}

fn reaped(mut done: Running) -> Result<Heard, String> {
    let status = done
        .child
        .wait()
        .map_err(|error| format!("the starter lost the end of program {}: {error}", done.id))?;
    drop(done.pidfd);
    Ok(Heard::Ended {
        id: done.id,
        how: ending(status),
    })
}

fn ignores_child_ends(status: &str) -> bool {
    const CHILD_ENDED: u64 = 1 << 16;
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_none_or(|mask| mask & CHILD_ENDED != 0)
}

fn blocks_signals(status: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("SigBlk:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .is_none_or(|mask| mask != 0)
}

fn ending(status: ExitStatus) -> Ending {
    match (status.code(), status.signal()) {
        (Some(code), _) => Ending::Code(code),
        (None, Some(signal)) => Ending::Signal(signal),
        (None, None) => Ending::Code(-1),
    }
}

fn tell(socket: BorrowedFd<'_>, heard: &Heard) -> Result<(), String> {
    let bytes = heard.encode();
    let mut ancillary = SendAncillaryBuffer::default();
    loop {
        match sendmsg(
            socket,
            &[IoSlice::new(&bytes)],
            &mut ancillary,
            SendFlags::NOSIGNAL,
        ) {
            Ok(_) => return Ok(()),
            Err(Errno::INTR) => {}
            Err(error) => return Err(format!("the starter lost Bach: {error}")),
        }
    }
}

pub fn bare(keep: Option<RawFd>) -> std::io::Result<Vec<RawFd>> {
    bare_in(Path::new("/proc/self"), keep)
}

fn bare_in(process: &Path, keep: Option<RawFd>) -> std::io::Result<Vec<RawFd>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(process.join("fdinfo"))? {
        let entry = entry?;
        let Some(fd) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<RawFd>().ok())
        else {
            continue;
        };
        if fd <= 2 || Some(fd) == keep {
            continue;
        }
        let text = match fs::read_to_string(entry.path()) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(std::io::Error::new(
                    error.kind(),
                    format!("cannot read what handle {fd} is: {error}"),
                ));
            }
        };
        if !closes_on_exec(&text) {
            found.push(fd);
        }
    }
    found.sort_unstable();
    Ok(found)
}

fn closes_on_exec(fdinfo: &str) -> bool {
    fdinfo
        .lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .and_then(|flags| u32::from_str_radix(flags.trim(), 8).ok())
        .is_some_and(|flags| flags & CLOSE_ON_EXEC != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starter::BESIDE;
    use rustix::net::{AddressFamily, SocketFlags, socketpair};
    use std::time::Duration;

    #[test]
    fn a_starter_that_would_not_hear_its_programs_end_is_seen() {
        assert!(!ignores_child_ends(
            "Name:\tbach\nSigIgn:\t0000000000001000\nSigCgt:\t0\n"
        ));
        assert!(ignores_child_ends(
            "Name:\tbach\nSigIgn:\t0000000000011000\nSigCgt:\t0\n"
        ));
        assert!(ignores_child_ends("Name:\tbach\n"));
    }

    #[test]
    fn a_starter_whose_programs_would_keep_blocked_signals_is_seen() {
        assert!(!blocks_signals("Name:\tbach\nSigBlk:\t0000000000000000\n"));
        assert!(blocks_signals("Name:\tbach\nSigBlk:\t0000000000004000\n"));
        assert!(blocks_signals("Name:\tbach\n"));
    }

    #[test]
    fn a_handle_that_cannot_be_read_refuses_the_look() {
        let base = std::env::temp_dir().join(format!("bach-starter-fdinfo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("fdinfo").join("7")).unwrap();
        let error = bare_in(&base, None).unwrap_err();
        assert!(error.to_string().contains("handle 7"), "{error}");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn an_ask_still_waiting_when_bach_lets_go_starts_nothing() {
        let mark = std::env::temp_dir().join(format!("bach-starter-let-go-{}", std::process::id()));
        let _ = fs::remove_file(&mark);
        let (bach, starter) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let ask = Ask {
            id: 1,
            program: "touch".to_string(),
            args: vec![mark.to_string_lossy().into_owned()],
            env: Vec::new(),
            without: Vec::new(),
            handed_as: None,
            kind: Kind::Loose,
        };
        let bytes = ask.encode().unwrap();
        sendmsg(
            &bach,
            &[IoSlice::new(&bytes)],
            &mut SendAncillaryBuffer::default(),
            SendFlags::NOSIGNAL,
        )
        .unwrap();
        drop(bach);
        assert_eq!(serve(starter.as_fd(), &BESIDE), Ok(()));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!mark.exists());
    }

    #[test]
    fn the_flags_of_a_handle_tell_whether_it_closes_on_exec() {
        assert!(closes_on_exec("pos:\t0\nflags:\t02000002\nmnt_id:\t15\n"));
        assert!(!closes_on_exec("pos:\t0\nflags:\t0100002\nmnt_id:\t15\n"));
        assert!(!closes_on_exec("pos:\t0\nmnt_id:\t15\n"));
        assert!(!closes_on_exec("flags:\tzz\n"));
    }

    #[test]
    fn a_handle_without_the_mark_is_found_and_one_handed_over_is_not() {
        let (marked, _other) = socketpair(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let (unmarked, handed) = socketpair(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::empty(),
            None,
        )
        .unwrap();
        let found = bare(Some(handed.as_raw_fd())).unwrap();
        assert!(found.contains(&unmarked.as_raw_fd()));
        assert!(!found.contains(&handed.as_raw_fd()));
        assert!(!found.contains(&marked.as_raw_fd()));
        assert!(found.iter().all(|fd| *fd > 2));
    }
}

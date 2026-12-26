use std::fs;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use bach_config::OWN_LOCK;
use bach_config::login::OWN_LOGIN;
use bach_core::starter::{
    Ending, GREETD, GUARD, HandedAs, Heard, Helper, OWN_SATELLITE, OWN_WM, Own, Starter,
};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::{CWD, FileType, Mode, mknodat};
use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType, recv, send, socketpair,
};
use rustix::process::{
    PidfdFlags, PidfdGetfdFlags, Resource, Rlimit, getpid, getrlimit, pidfd_getfd, pidfd_open,
    setrlimit,
};
use rustix::time::Timespec;

const BACH: &str = env!("CARGO_BIN_EXE_bach");
const AGAIN: &str = "BACH_TEST_GUARD_AGAIN";
const TOLD: &str = "BACH_TEST_NOT_FOR_THE_GUARD";
const PATIENCE: Duration = Duration::from_secs(10);
const LEFT_WITH: u8 = 7;
const ANOTHER: u8 = 8;
const WORDS: [&str; 2] = ["one", "and two"];
const RAN: &str = "the-one-in-path-ran";
const OF_THE_STAGE: &str = "stage-guard";
const LOCK_OF_THE_STAGE: &str = "stage-lock";
const CONTRACT: [&str; 2] = ["BACH_LOCK_CONTRACT", "guarded 1"];
const LINE: &str = "BACH_LOCK_LINE";
const LOGIN_CONTRACT: [&str; 2] = ["BACH_LOGIN_CONTRACT", "login 1"];
const LOGIN_LINE: &str = "BACH_LOGIN_LINE";
const LOCKS: &str = "--lock";
const LOOKS: &str = "--look";
const LOGS_IN: &str = "--login";
const GREETD_LISTENS: &str = "/run/greetd-7.sock";
const LEFT_OUT: &str = "LC_TIME";
const LANGUAGE: [(&str, &str); 4] = [
    ("LANG", "C.UTF-8"),
    ("LANGUAGE", "de:en"),
    ("LC_ALL", "C"),
    ("LC_MESSAGES", "de_DE.UTF-8"),
];

type Outcome = Result<(), String>;
type Test = fn(&Path) -> Outcome;

#[derive(Clone, Copy)]
enum Beside {
    Guard,
    LoginGuard,
    Look,
    OwnLock,
    OwnLogin,
}

const TESTS: [(&str, Test); 19] = [
    (
        "bach-wm and Bach's xwayland-satellite stay the build that lay beside Bach at its start",
        kept_from_the_start,
    ),
    (
        "a bach-wm that is named with a folder is run as it stands",
        a_folder_names_the_file_that_is_there,
    ),
    (
        "without a program beside Bach the ones in PATH are run",
        what_is_not_beside_bach_comes_from_path,
    ),
    (
        "the guard gets its line and the language, also after another file took its place",
        |folder| what_lay_beside_bach_runs(Beside::Guard, folder, another_file_takes_its_place),
    ),
    (
        "the guard of the login gets the same and is the only one that is told where greetd listens",
        |folder| {
            let then = another_file_takes_its_place;
            what_lay_beside_bach_runs(Beside::LoginGuard, folder, then)
        },
    ),
    (
        "a session's starter knows nothing of greetd and so tells no program of it",
        only_a_login_knows_of_greetd,
    ),
    (
        "the guard that is asked beforehand gets the same, also after another file took its place",
        |folder| what_lay_beside_bach_runs(Beside::Look, folder, another_file_takes_its_place),
    ),
    (
        "the guard stays the same when somebody writes into its file",
        |folder| what_lay_beside_bach_runs(Beside::Guard, folder, somebody_writes_into_it),
    ),
    (
        "Bach's own lock gets its line and the environment, also after another file took its place",
        |folder| what_lay_beside_bach_runs(Beside::OwnLock, folder, another_file_takes_its_place),
    ),
    (
        "Bach's own lock runs also after its file was removed",
        |folder| what_lay_beside_bach_runs(Beside::OwnLock, folder, |file| fs::remove_file(file)),
    ),
    (
        "Bach's own login gets its line and the environment, also after another file took its place",
        |folder| what_lay_beside_bach_runs(Beside::OwnLogin, folder, another_file_takes_its_place),
    ),
    (
        "a guard that is not there is said and never looked for in PATH",
        |folder| {
            let bach = installed(folder)?;
            that_nothing_runs_is_said(Beside::Guard, &bach, "No such file")
        },
    ),
    (
        "a guard that is not there is said also when it is asked beforehand",
        |folder| {
            let bach = installed(folder)?;
            that_nothing_runs_is_said(Beside::Look, &bach, "No such file")
        },
    ),
    (
        "a lock of Bach's own that is not there is said and never looked for in PATH",
        |folder| {
            let bach = installed(folder)?;
            that_nothing_runs_is_said(Beside::OwnLock, &bach, "No such file")
        },
    ),
    (
        "a login of Bach's own that is not there is said and never looked for in PATH",
        |folder| {
            let bach = installed(folder)?;
            that_nothing_runs_is_said(Beside::OwnLogin, &bach, "No such file")
        },
    ),
    (
        "a guard that is no file is said and holds nobody up",
        |folder| a_pipe_is_not_started(Beside::Guard, folder),
    ),
    (
        "a lock of Bach's own that is no file is said and holds nobody up",
        |folder| a_pipe_is_not_started(Beside::OwnLock, folder),
    ),
    (
        "a guard larger than any file may become is said and ends nobody",
        |folder| {
            let bach = installed(folder)?;
            fs::write(folder.join(GUARD), [0; 8_192]).map_err(shown)?;
            let before = getrlimit(Resource::Fsize);
            let current = Some(4_096);
            setrlimit(Resource::Fsize, Rlimit { current, ..before }).map_err(shown)?;
            let outcome = that_nothing_runs_is_said(Beside::Guard, &bach, "no more than 4096");
            setrlimit(Resource::Fsize, before).map_err(shown)?;
            outcome
        },
    ),
    (
        "the stage has its own guard and lock and leaves those of a real lock alone",
        |folder| {
            let own = std::env::current_exe().map_err(shown)?;
            let stage = folder.join("lock-stage");
            for copy in ["lock-stage", OF_THE_STAGE, LOCK_OF_THE_STAGE] {
                fs::copy(&own, folder.join(copy)).map_err(shown)?;
            }
            for real in [GUARD, OWN_LOCK] {
                fs::write(folder.join(real), "not for the stage").map_err(shown)?;
            }
            for beside in [Beside::Guard, Beside::Look, Beside::OwnLock] {
                let mut starter = Starter::launch_from(&stage)?;
                runs(&mut starter)?;
                it_runs(beside, starter)?;
            }
            Ok(())
        },
    ),
];

fn main() -> Result<ExitCode, String> {
    let mut args = std::env::args();
    match args.next().as_deref() {
        Some(OWN_LOCK) => return stands_in_for_what_draws(CONTRACT[0], LINE),
        Some(OWN_LOGIN) => return stands_in_for_what_draws(LOGIN_CONTRACT[0], LOGIN_LINE),
        Some(OWN_WM | OWN_SATELLITE) => {
            let told: Vec<String> = args.collect();
            let whole = told == WORDS && handles()? == ["0", "1", "2"];
            return Ok(ExitCode::from(if whole { LEFT_WITH } else { 1 }));
        }
        _ => {}
    }
    match args.next().as_deref() {
        Some(flag @ (LOCKS | LOOKS | LOGS_IN)) => return stands_in(flag, args.count()),
        Some("--starter") => return Ok(bach_core::lock_stage(OF_THE_STAGE, LOCK_OF_THE_STAGE)),
        _ => {}
    }
    let Some(in_path) = std::env::var_os(AGAIN) else {
        let done = again().map_err(shown)?;
        return Ok(if done.success() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    };
    let ran = Path::new(&in_path).join(RAN);
    let mut code = ExitCode::SUCCESS;
    for (at, (name, test)) in TESTS.into_iter().enumerate() {
        let folder = std::env::temp_dir().join(format!("bach-guard-{}-{at}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).map_err(shown)?;
        let outcome = test(&folder);
        fs::remove_dir_all(&folder).map_err(shown)?;
        let outcome = outcome.and_then(|()| {
            let found = ran.exists();
            (!found).then_some(()).ok_or("one in PATH ran".into())
        });
        match outcome {
            Ok(()) => println!("test {name} ... ok"),
            Err(why) => {
                println!("test {name} ... FAILED: {why}");
                code = ExitCode::FAILURE;
            }
        }
    }
    Ok(code)
}

#[expect(
    clippy::disallowed_methods,
    reason = "this test program holds no D-Bus connection, so no descriptor can leak into the copy of itself that it starts (ADR 0032)"
)]
fn again() -> std::io::Result<std::process::ExitStatus> {
    let folder = std::env::temp_dir().join(format!("bach-guard-in-path-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder)?;
    let mark = folder.join(RAN);
    for name in [GUARD, OWN_LOCK, OWN_LOGIN, OWN_WM, OWN_SATELLITE] {
        let in_path = folder.join(name);
        fs::write(&in_path, format!("#!/bin/sh\n: >'{}'\n", mark.display()))?;
        fs::set_permissions(&in_path, fs::Permissions::from_mode(0o755))?;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::iter::once(folder.clone()).chain(std::env::split_paths(&path));
    let done = Command::new(std::env::current_exe()?)
        .env(AGAIN, &folder)
        .env(TOLD, "1")
        .env(LEFT_OUT, "C")
        .env(GREETD, GREETD_LISTENS)
        .env(
            "PATH",
            std::env::join_paths(path).map_err(std::io::Error::other)?,
        )
        .envs(LANGUAGE)
        .status();
    fs::remove_dir_all(&folder)?;
    done
}

fn stands_in(flag: &str, more: usize) -> Result<ExitCode, String> {
    let mut told: Vec<(String, String)> = std::env::vars().collect();
    told.sort();
    let handles = handles()?;
    let name = std::env::args().next().unwrap_or_default();
    says(
        std::io::stdin().as_fd(),
        &format!("{name} {flag} {more} {told:?} {handles:?}"),
    )
}

fn stands_in_for_what_draws(contract: &str, line: &str) -> Result<ExitCode, String> {
    let handles = handles()?;
    let more = std::env::args().skip(1).count();
    let told = [contract, TOLD, LEFT_OUT, GREETD].map(|name| std::env::var(name).ok());
    let number: RawFd = std::env::var(line).map_err(shown)?.parse().map_err(shown)?;
    let own = pidfd_open(getpid(), PidfdFlags::empty()).map_err(shown)?;
    let line = pidfd_getfd(own, number, PidfdGetfdFlags::empty()).map_err(shown)?;
    let others: Vec<String> = handles
        .into_iter()
        .filter(|handle| *handle != number.to_string())
        .collect();
    says(line.as_fd(), &format!("{more} {told:?} {others:?}"))
}

fn handles() -> Result<Vec<String>, String> {
    let mut handles = Vec::new();
    for entry in fs::read_dir("/proc/self/fd").map_err(shown)? {
        let entry = entry.map_err(shown)?;
        let shows = fs::read_link(entry.path()).map_err(shown)?;
        if !shows.starts_with("/proc") {
            handles.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    handles.sort();
    Ok(handles)
}

fn says(line: BorrowedFd<'_>, said: &str) -> Result<ExitCode, String> {
    send(line, said.as_bytes(), SendFlags::NOSIGNAL).map_err(shown)?;
    let mut end = [0; 16];
    recv(line, &mut end, RecvFlags::empty()).map_err(shown)?;
    Ok(ExitCode::from(LEFT_WITH))
}

fn only_a_login_knows_of_greetd(folder: &Path) -> Outcome {
    let bach = installed(folder)?;
    let looks = ["-c", "test -z \"${GREETD_SOCK+set}\""];
    for (mut starter, code) in [
        (Starter::launch_from(&bach)?, 0),
        (Starter::launch_for_a_login(&bach)?, 1),
    ] {
        for start in [Starter::start, Starter::start_bound] {
            let asked = start(&mut starter, "sh", &looks, &[], None);
            let id = asked.map_err(|trouble| format!("{trouble:?}"))?;
            let heard = listen(&mut starter, |heard| matches!(heard, Heard::Ended { .. }))?;
            let how = Ending::Code(code);
            if heard != (Heard::Ended { id, how }) {
                return Err(format!("{heard:?} and not {how:?}"));
            }
        }
        starter.stop().map_err(shown)?;
    }
    Ok(())
}

impl Beside {
    fn launches(self, bach: &Path) -> Result<Starter, String> {
        match self {
            Beside::LoginGuard | Beside::OwnLogin => Starter::launch_for_a_login(bach),
            Beside::Guard | Beside::Look | Beside::OwnLock => Starter::launch_from(bach),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Beside::Guard | Beside::LoginGuard | Beside::Look => GUARD,
            Beside::OwnLock => OWN_LOCK,
            Beside::OwnLogin => OWN_LOGIN,
        }
    }

    fn starts(self, starter: &mut Starter, line: BorrowedFd<'_>) -> Result<u64, String> {
        let mut starts_own = |own, [contract, spoken]: [&str; 2], line_as: &str| {
            starter.start_own(
                own,
                &[(contract, spoken)],
                &[LEFT_OUT, GREETD],
                (HandedAs::Variable(line_as.to_string()), line),
            )
        };
        match self {
            Beside::OwnLock => starts_own(Own::Lock, CONTRACT, LINE),
            Beside::OwnLogin => starts_own(Own::Login, LOGIN_CONTRACT, LOGIN_LINE),
            Beside::Guard => starter.start_helper(Helper::Guard, line),
            Beside::LoginGuard => starter.start_helper(Helper::LoginGuard, line),
            Beside::Look => starter.start_helper(Helper::Look, line),
        }
        .map_err(|trouble| format!("{trouble:?}"))
    }

    fn says(self) -> String {
        let usual = ["0", "1", "2"];
        match self {
            Beside::Guard => format!("{GUARD} {LOCKS} 0 {LANGUAGE:?} {usual:?}"),
            Beside::LoginGuard => {
                let mut told = LANGUAGE.to_vec();
                told.insert(0, (GREETD, GREETD_LISTENS));
                format!("{GUARD} {LOGS_IN} 0 {told:?} {usual:?}")
            }
            Beside::Look => format!("{GUARD} {LOOKS} 0 {LANGUAGE:?} {usual:?}"),
            Beside::OwnLock | Beside::OwnLogin => {
                let contract = match self {
                    Beside::OwnLogin => LOGIN_CONTRACT,
                    _ => CONTRACT,
                };
                let told = [Some(contract[1]), Some("1"), None, None];
                format!("0 {told:?} {usual:?}")
            }
        }
    }
}

fn another_file_takes_its_place(file: &Path) -> std::io::Result<()> {
    fs::remove_file(file)?;
    somebody_writes_into_it(file)
}

fn somebody_writes_into_it(file: &Path) -> std::io::Result<()> {
    fs::write(file, "not the build that runs")
}

fn what_lay_beside_bach_runs(
    beside: Beside,
    folder: &Path,
    then: fn(&Path) -> std::io::Result<()>,
) -> Outcome {
    let bach = installed(folder)?;
    let file = folder.join(beside.name());
    fs::copy(std::env::current_exe().map_err(shown)?, &file).map_err(shown)?;
    let mut starter = beside.launches(&bach)?;
    runs(&mut starter)?;
    then(&file).map_err(shown)?;
    it_runs(beside, starter)
}

fn ends_with(starter: &mut Starter, program: &str, code: u8) -> Outcome {
    let asked = starter.start_bound(program, &WORDS, &[], None);
    let id = asked.map_err(|trouble| format!("{trouble:?}"))?;
    let heard = listen(starter, |heard| {
        matches!(heard, Heard::Ended { .. } | Heard::Failed { .. })
    })?;
    let how = Ending::Code(i32::from(code));
    let wanted = heard == (Heard::Ended { id, how });
    wanted
        .then_some(())
        .ok_or_else(|| format!("{program}: {heard:?} and not {how:?}"))
}

fn another_build(file: &Path) -> Outcome {
    let _ = fs::remove_file(file);
    fs::write(file, format!("#!/bin/sh\nexit {ANOTHER}\n")).map_err(shown)?;
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).map_err(shown)
}

fn kept_from_the_start(folder: &Path) -> Outcome {
    let bach = installed(folder)?;
    let own = std::env::current_exe().map_err(shown)?;
    for name in [OWN_WM, OWN_SATELLITE] {
        fs::copy(&own, folder.join(name)).map_err(shown)?;
    }
    let mut starter = Starter::launch_from(&bach)?;
    runs(&mut starter)?;
    for name in [OWN_WM, OWN_SATELLITE] {
        ends_with(&mut starter, name, LEFT_WITH)?;
        another_build(&folder.join(name))?;
        ends_with(&mut starter, name, LEFT_WITH)?;
        fs::remove_file(folder.join(name)).map_err(shown)?;
        ends_with(&mut starter, name, LEFT_WITH)?;
    }
    starter.stop().map(|_| ()).map_err(shown)
}

fn a_folder_names_the_file_that_is_there(folder: &Path) -> Outcome {
    let bach = installed(folder)?;
    let file = folder.join(OWN_WM);
    fs::copy(std::env::current_exe().map_err(shown)?, &file).map_err(shown)?;
    let mut starter = Starter::launch_from(&bach)?;
    runs(&mut starter)?;
    another_build(&file)?;
    ends_with(&mut starter, &file.to_string_lossy(), ANOTHER)?;
    ends_with(&mut starter, OWN_WM, LEFT_WITH)?;
    starter.stop().map(|_| ()).map_err(shown)
}

fn what_is_not_beside_bach_comes_from_path(folder: &Path) -> Outcome {
    let bach = installed(folder)?;
    another_build(&folder.join(OWN_SATELLITE))?;
    let ran = PathBuf::from(std::env::var_os(AGAIN).ok_or("no folder in PATH")?).join(RAN);
    let mut starter = Starter::launch_from(&bach)?;
    runs(&mut starter)?;
    for name in [OWN_WM, OWN_SATELLITE] {
        ends_with(&mut starter, name, 0)?;
        fs::remove_file(&ran).map_err(|error| format!("{name} in PATH did not run: {error}"))?;
    }
    starter.stop().map(|_| ()).map_err(shown)
}

fn it_runs(beside: Beside, mut starter: Starter) -> Outcome {
    let (ours, theirs) = line()?;
    let id = beside.starts(&mut starter, theirs.as_fd())?;
    drop(theirs);
    let heard = listen(&mut starter, |heard| {
        matches!(heard, Heard::Started { .. } | Heard::Failed { .. })
    })?;
    if !matches!(heard, Heard::Started { id: started, .. } if started == id) {
        return Err(format!("{heard:?}"));
    }
    waits(ours.as_fd())?;
    let mut space = [0; 4096];
    let (length, _) = recv(&ours, &mut space, RecvFlags::empty()).map_err(shown)?;
    let said = String::from_utf8_lossy(space.get(..length).unwrap_or_default()).into_owned();
    if said != beside.says() {
        return Err(format!("{} was told {said}", beside.name()));
    }
    drop(ours);
    let heard = listen(&mut starter, |heard| matches!(heard, Heard::Ended { .. }))?;
    let how = Ending::Code(i32::from(LEFT_WITH));
    if heard != (Heard::Ended { id, how }) {
        return Err(format!("{heard:?}"));
    }
    let stopped = starter.stop().map_err(shown)?;
    stopped.success().then_some(()).ok_or(stopped.to_string())
}

fn a_pipe_is_not_started(beside: Beside, folder: &Path) -> Outcome {
    let bach = installed(folder)?;
    let mode = Mode::RUSR | Mode::WUSR | Mode::XUSR;
    let file = folder.join(beside.name());
    mknodat(CWD, &file, FileType::Fifo, mode, 0).map_err(shown)?;
    that_nothing_runs_is_said(beside, &bach, "no ordinary file")
}

fn that_nothing_runs_is_said(beside: Beside, bach: &Path, why: &str) -> Outcome {
    let mut starter = Starter::launch_from(bach)?;
    runs(&mut starter)?;
    let (_ours, theirs) = line()?;
    let id = beside.starts(&mut starter, theirs.as_fd())?;
    let heard = listen(&mut starter, |_| true)?;
    let told = match &heard {
        Heard::Failed { id: failed, why } if *failed == id => why.as_str(),
        _ => return Err(format!("{heard:?}")),
    };
    if !told.contains(beside.name()) || !told.contains(why) {
        return Err(format!("the starter said {told:?}"));
    }
    runs(&mut starter)?;
    let stopped = starter.stop().map_err(shown)?;
    stopped.success().then_some(()).ok_or(stopped.to_string())
}

fn installed(folder: &Path) -> Result<PathBuf, String> {
    let bach = folder.join("bach");
    fs::hard_link(BACH, &bach)
        .or_else(|_| fs::copy(BACH, &bach).map(|_| ()))
        .map_err(shown)?;
    Ok(bach)
}

fn runs(starter: &mut Starter) -> Outcome {
    starter
        .start("true", &[], &[], None)
        .map_err(|trouble| format!("{trouble:?}"))?;
    listen(starter, |heard| matches!(heard, Heard::Ended { .. })).map(|_| ())
}

fn line() -> Result<(OwnedFd, OwnedFd), String> {
    socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .map_err(shown)
}

fn listen(starter: &mut Starter, wanted: impl Fn(&Heard) -> bool) -> Result<Heard, String> {
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        waits(starter.as_fd())?;
        let heard = starter
            .heard()
            .map_err(|trouble| format!("the starter: {trouble:?}"))?;
        if let Some(heard) = heard.into_iter().find(|heard| wanted(heard)) {
            return Ok(heard);
        }
    }
    Err("the starter said nothing of the kind".to_string())
}

fn waits(line: BorrowedFd<'_>) -> Outcome {
    let wait = Timespec::try_from(PATIENCE).map_err(|error| error.to_string())?;
    match poll(&mut [PollFd::new(&line, PollFlags::IN)], Some(&wait)) {
        Ok(0) => Err("nothing came for 10 seconds".to_string()),
        Ok(_) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn shown(error: impl std::fmt::Display) -> String {
    error.to_string()
}

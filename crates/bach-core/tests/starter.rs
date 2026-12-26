use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bach_core::starter::{
    CHILDREN_MOST, Ending, HandedAs, Heard, LOOSE_MOST, Starter, TERM_AFTER, Trouble,
};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::net::{AddressFamily, Shutdown, SocketFlags, SocketType, shutdown, socketpair};
use rustix::process::{Pid, Signal, WaitOptions, kill_process, test_kill_process, waitpid};
use rustix::time::Timespec;

const BACH: &str = env!("CARGO_BIN_EXE_bach");

static ALONE: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ALONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn launch() -> Result<Starter, String> {
    Starter::launch_from(Path::new(BACH))
}

fn listen(starter: &mut Starter, until: impl Fn(&[Heard]) -> bool) -> Result<Vec<Heard>, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut heard = Vec::new();
    while !until(&heard) {
        if Instant::now() > deadline {
            return Err(format!("heard only {heard:?}"));
        }
        let mut fds = [PollFd::new(starter, PollFlags::IN)];
        let wait = Timespec {
            tv_sec: 0,
            tv_nsec: 100_000_000,
        };
        poll(&mut fds, Some(&wait)).map_err(|error| error.to_string())?;
        heard.extend(starter.heard().map_err(|trouble| format!("{trouble:?}"))?);
    }
    Ok(heard)
}

fn ended(id: u64) -> impl Fn(&[Heard]) -> bool {
    move |heard| {
        heard
            .iter()
            .any(|one| matches!(one, Heard::Ended { id: ended, .. } | Heard::Failed { id: ended, .. } if *ended == id))
    }
}

#[test]
fn a_program_is_started_and_its_end_is_told() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let id = starter.start("sh", &["-c", "exit 3"], &[], None).unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert!(
        matches!(heard.first(), Some(Heard::Started { id: started, pid }) if *started == id && *pid > 0)
    );
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id,
            how: Ending::Code(3)
        })
    );
    let killed = starter
        .start("sh", &["-c", "kill -9 $$"], &[], None)
        .unwrap();
    let heard = listen(&mut starter, ended(killed)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id: killed,
            how: Ending::Signal(9)
        })
    );
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_program_is_told_that_it_runs_in_bach_s_wayland_session() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let id = starter
        .start(
            "sh",
            &[
                "-c",
                "test \"$XDG_SESSION_TYPE\" = wayland || exit 1
                test \"$XDG_CURRENT_DESKTOP\" = Bach || exit 2
                test \"$ELECTRON_OZONE_PLATFORM_HINT\" = auto || exit 3
                test -z \"${DISPLAY+set}\" || exit 4
                test \"$WAYLAND_DISPLAY\" = wayland-7 || exit 5",
            ],
            &[("WAYLAND_DISPLAY", "wayland-7")],
            None,
        )
        .unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id,
            how: Ending::Code(0)
        })
    );
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_starter_launched_apart_gives_every_program_the_folder_it_was_given() {
    let _alone = alone();
    let folder = std::env::temp_dir().join(format!("bach-apart-{}", std::process::id()));
    let mut starter = Starter::launch_apart(Path::new(BACH), &folder).unwrap();
    let told = folder.to_string_lossy();
    let looks = "test \"$XDG_RUNTIME_DIR\" = \"$1\" || exit 1
        test -z \"${WAYLAND_DISPLAY+set}\" || exit 2";
    let words = ["-c", looks, "sh", &told];
    let (line, _ours) = UnixStream::pair().unwrap();
    let ours = HandedAs::Variable("BACH_LOCK_LINE".to_string());
    let guarded = starter
        .start_without(
            "sh",
            &words,
            &[],
            &["WAYLAND_DISPLAY"],
            (ours, line.as_fd()),
        )
        .unwrap();
    let heard = listen(&mut starter, ended(guarded)).unwrap();
    let how = Ending::Code(0);
    assert_eq!(heard.last(), Some(&Heard::Ended { id: guarded, how }));
    let looks = "test \"$XDG_RUNTIME_DIR\" = \"$1\" || exit 1
        test -z \"${BACH_LOGIN_STAGE+set}\" || exit 2";
    let plain = starter.start("sh", &["-c", looks, "sh", &told], &[], None);
    let id = plain.unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert_eq!(heard.last(), Some(&Heard::Ended { id, how }));
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_starter_that_stands_still_holds_nobody_up_and_ends_its_programs_later() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let id = starter.start_bound("sleep", &["60"], &[], None).unwrap();
    let is_started = |heard: &[Heard]| heard.iter().any(|one| matches!(one, Heard::Started { .. }));
    let heard = listen(&mut starter, is_started).unwrap();
    let Some(Heard::Started { id: started, pid }) = heard.last() else {
        panic!("{heard:?}");
    };
    assert_eq!(*started, id);
    let sleeps = Pid::from_raw(pid.cast_signed()).unwrap();
    let stands_still = Pid::from_raw(starter.pid().cast_signed()).unwrap();
    kill_process(stands_still, Signal::STOP).unwrap();
    let (tells, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || tells.send(starter.stop_within(Duration::from_millis(200))));
    let stopped = told.recv_timeout(Duration::from_secs(10));
    let sleeps_on = test_kill_process(sleeps).is_ok();
    kill_process(stands_still, Signal::CONT).unwrap();
    let how = waitpid(Some(stands_still), WaitOptions::empty());
    let why = stopped
        .expect("it waits no longer than it was told")
        .unwrap_err();
    let named = format!("process {}, did not end", stands_still.as_raw_nonzero());
    assert!(why.contains(&named), "{why}");
    let (_, how) = how.unwrap().unwrap();
    assert_eq!(how.exit_status(), Some(0));
    assert!(sleeps_on && test_kill_process(sleeps).is_err());
    launch()
        .unwrap()
        .stop_within(Duration::from_secs(20))
        .unwrap();
}

#[test]
fn a_program_is_killed_by_its_number_and_a_number_that_is_over_kills_nobody() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let stays = starter.start("sleep", &["60"], &[], None).unwrap();
    let first = starter.start("sleep", &["60"], &[], None).unwrap();
    let how = Ending::Signal(9);
    for id in [first, stays] {
        starter.kill(id).unwrap();
        let heard = listen(&mut starter, ended(id)).unwrap();
        let ends = heard
            .iter()
            .filter(|one| matches!(one, Heard::Ended { .. }));
        assert_eq!(ends.collect::<Vec<_>>(), [&Heard::Ended { id, how }]);
    }
    let next = starter
        .start("sh", &["-c", "sleep 0.3; exit 4"], &[], None)
        .unwrap();
    starter.kill(first).unwrap();
    let heard = listen(&mut starter, ended(next)).unwrap();
    let how = Ending::Code(4);
    assert_eq!(heard.last(), Some(&Heard::Ended { id: next, how }));
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_program_that_cannot_start_is_told_with_the_reason() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let id = starter
        .start("/nonexistent/bach-no-such-program", &[], &[], None)
        .unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    let [Heard::Failed { id: failed, why }] = heard.as_slice() else {
        panic!("{heard:?}");
    };
    assert_eq!(*failed, id);
    let reason = "No such file or directory (os error 2)";
    let told = format!("cannot start `/nonexistent/bach-no-such-program`: {reason}");
    assert_eq!(*why, told);
    let long = "/nonexistent/a`b\n".repeat(200);
    let id = starter.start(&long, &[], &[], None).unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    let [Heard::Failed { why, .. }] = heard.as_slice() else {
        panic!("{heard:?}");
    };
    let begins = "cannot start `\"/nonexistent/a\\u{60}b\\n/nonexistent/a";
    assert!(why.starts_with(begins), "{why}");
    let quoted: Vec<&str> = why.split('`').collect();
    assert!(quoted.len() == 3 && !why.contains('\n'), "{why}");
    assert!(quoted[2].starts_with(": ") && quoted[1].len() < 300);
    assert!(matches!(
        starter.start("", &[], &[], None),
        Err(Trouble::Refused(_))
    ));
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_handle_bach_holds_without_the_mark_never_reaches_a_program() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (kept, bare) = socketpair(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::empty(),
        None,
    )
    .unwrap();
    let id = starter.start("sleep", &["5"], &[], None).unwrap();
    let heard = listen(&mut starter, |heard| !heard.is_empty()).unwrap();
    assert!(
        matches!(heard.as_slice(), [Heard::Started { id: started, .. }] if *started == id),
        "{heard:?}"
    );
    drop(bare);
    let mut fds = [PollFd::new(&kept, PollFlags::IN)];
    let wait = Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&wait)).unwrap();
    assert!(
        fds[0].revents().contains(PollFlags::HUP),
        "the other end is still open while program {id} runs"
    );
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_handed_connection_reaches_the_program_under_its_name() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    let theirs = OwnedFd::from(theirs);
    let id = starter
        .start(
            "bash",
            &["-c", "printf '%s' \"$BACH_GREETING\" >&\"$BACH_SOCKET\""],
            &[("BACH_GREETING", "hello")],
            Some((HandedAs::Variable("BACH_SOCKET".into()), theirs.as_fd())),
        )
        .unwrap();
    drop(theirs);
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id,
            how: Ending::Code(0)
        })
    );
    let mut said = String::new();
    ours.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    ours.read_to_string(&mut said).unwrap();
    assert_eq!(said, "hello");
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_name_a_program_must_not_hear_is_left_out_and_others_stay() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (_ours, theirs) = UnixStream::pair().unwrap();
    let theirs = OwnedFd::from(theirs);
    let id = starter
        .start_without(
            "sh",
            &[
                "-c",
                "test -z \"${ELECTRON_OZONE_PLATFORM_HINT+set}\" || exit 1
                test -z \"${XDG_SESSION_TYPE+set}\" || exit 2
                test \"$XDG_CURRENT_DESKTOP\" = Bach || exit 3
                test \"$BACH_LOCK_CONTRACT\" = 'guarded 1' || exit 4
                test -n \"$BACH_LOCK_LINE\" || exit 5",
            ],
            &[("BACH_LOCK_CONTRACT", "guarded 1")],
            &["ELECTRON_OZONE_PLATFORM_HINT", "XDG_SESSION_TYPE"],
            (HandedAs::Variable("BACH_LOCK_LINE".into()), theirs.as_fd()),
        )
        .unwrap();
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id,
            how: Ending::Code(0)
        })
    );
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_connection_handed_as_an_argument_comes_after_the_others() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    let theirs = OwnedFd::from(theirs);
    let id = starter
        .start(
            "bash",
            &["-c", "printf '%s' \"$0 $1\" >&\"$2\"", ":3"],
            &[],
            Some((HandedAs::Argument("-listenfd".into()), theirs.as_fd())),
        )
        .unwrap();
    drop(theirs);
    let heard = listen(&mut starter, ended(id)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id,
            how: Ending::Code(0)
        })
    );
    let mut said = String::new();
    ours.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    ours.read_to_string(&mut said).unwrap();
    assert_eq!(said, ":3 -listenfd");
    assert!(starter.stop().unwrap().success());
}

#[test]
fn the_starter_runs_a_limited_number_at_once_and_keeps_places_for_programs_bound_to_bach() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (hold, held) = UnixStream::pair().unwrap();
    let held = OwnedFd::from(held);
    let holds = ["-c", "cat <&\"$HOLD\" >/dev/null"];
    let handed = || Some((HandedAs::Variable("HOLD".into()), held.as_fd()));
    let kept = 3;
    for _ in 0..kept {
        starter.start_bound("bash", &holds, &[], handed()).unwrap();
    }
    listen(&mut starter, |heard| heard.len() == kept).unwrap();
    let mut runs = kept;
    let full = |most, what| format!("{most} {what}");
    let terminals =
        "emergency terminals are already open, and the other places are kept for the lock";
    let programs = "programs are already running from the starter";
    for (most, bound, why) in [
        (kept + LOOSE_MOST, false, full(LOOSE_MOST, terminals)),
        (CHILDREN_MOST, true, full(CHILDREN_MOST, programs)),
    ] {
        let more = most - runs;
        let mut last = 0;
        for _ in 0..=more {
            last = match bound {
                true => starter.start_bound("bash", &holds, &[], handed()),
                false => starter.start("bash", &holds, &[], handed()),
            }
            .unwrap();
        }
        let heard = listen(&mut starter, |heard| heard.len() > more).unwrap();
        let started = |one: &&Heard| matches!(one, Heard::Started { .. });
        assert_eq!(heard.iter().filter(started).count(), more, "{heard:?}");
        assert!(
            heard.contains(&Heard::Failed { id: last, why }),
            "{heard:?}"
        );
        runs = most;
    }
    drop(held);
    drop(hold);
    let all_ended = listen(&mut starter, |heard| {
        heard
            .iter()
            .filter(|one| matches!(one, Heard::Ended { .. }))
            .count()
            == CHILDREN_MOST
    })
    .unwrap();
    assert_eq!(all_ended.len(), CHILDREN_MOST);
    let again = starter.start("true", &[], &[], None).unwrap();
    let heard = listen(&mut starter, ended(again)).unwrap();
    assert_eq!(
        heard.last(),
        Some(&Heard::Ended {
            id: again,
            how: Ending::Code(0)
        })
    );
    assert!(starter.stop().unwrap().success());
}

#[test]
fn what_a_starter_said_before_it_died_is_heard_before_it_is_gone() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let id = starter.start("sleep", &["5"], &[], None).unwrap();
    let mut fds = [PollFd::new(&starter, PollFlags::IN)];
    let wait = Timespec {
        tv_sec: 10,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&wait)).unwrap();
    let pid = Pid::from_raw(i32::try_from(starter.pid()).unwrap()).unwrap();
    kill_process(pid, Signal::KILL).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut fds = [PollFd::new(&starter, PollFlags::empty())];
        poll(
            &mut fds,
            Some(&Timespec {
                tv_sec: 0,
                tv_nsec: 100_000_000,
            }),
        )
        .unwrap();
        if fds[0].revents().contains(PollFlags::HUP) {
            break;
        }
        assert!(Instant::now() < deadline, "the starter never went");
    }
    let heard = starter.heard().unwrap();
    assert!(
        matches!(heard.as_slice(), [Heard::Started { id: started, .. }] if *started == id),
        "{heard:?}"
    );
    assert_eq!(starter.heard(), Err(Trouble::Gone));
    assert_eq!(starter.start("true", &[], &[], None), Err(Trouble::Gone));
    assert!(!starter.stop().unwrap().success());
}

#[test]
fn a_starter_that_could_not_hear_its_programs_end_refuses_to_run() {
    let _alone = alone();
    let script = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("bach-starter-no-chld-{}", std::process::id()));
    let _ = std::fs::remove_file(&script);
    std::fs::write(
        &script,
        format!(
            "#!/usr/bin/env bash\ntrap '' CHLD\nexec '{}' \"$@\"\n",
            BACH.replace('\'', "'\\''")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut starter = Starter::launch_from(&script).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut fds = [PollFd::new(&starter, PollFlags::IN)];
        poll(
            &mut fds,
            Some(&Timespec {
                tv_sec: 0,
                tv_nsec: 100_000_000,
            }),
        )
        .unwrap();
        match starter.heard() {
            Err(Trouble::Gone) => break,
            Ok(heard) => assert!(heard.is_empty(), "{heard:?}"),
            Err(trouble) => panic!("{trouble:?}"),
        }
        assert!(Instant::now() < deadline, "the starter kept running");
    }
    assert!(!starter.stop().unwrap().success());
    std::fs::remove_file(&script).unwrap();
}

#[test]
fn the_starter_ends_when_bach_lets_it_go() {
    let _alone = alone();
    let starter = launch().unwrap();
    let started = Instant::now();
    assert!(starter.stop().unwrap().success());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_starter_refuses_to_run_from_a_terminal() {
    let _alone = alone();
    #[expect(
        clippy::disallowed_methods,
        reason = "the test runs the starter by hand, as a person would"
    )]
    let mut command = Command::new(BACH);
    let status = command
        .arg("--starter")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
}

#[test]
fn a_bare_handle_bach_held_at_the_launch_never_reaches_a_program() {
    let _alone = alone();
    let (kept, bare) = socketpair(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::empty(),
        None,
    )
    .unwrap();
    let mut starter = launch().unwrap();
    let id = starter.start("sleep", &["5"], &[], None).unwrap();
    let heard = listen(&mut starter, |heard| !heard.is_empty()).unwrap();
    assert!(
        matches!(heard.as_slice(), [Heard::Started { id: started, .. }] if *started == id),
        "{heard:?}"
    );
    assert!(starter.stop().unwrap().success());
    drop(bare);
    let mut fds = [PollFd::new(&kept, PollFlags::IN)];
    let wait = Timespec {
        tv_sec: 2,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&wait)).unwrap();
    assert!(
        fds[0].revents().contains(PollFlags::HUP),
        "the other end is still open while program {id} runs"
    );
}

fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
        || std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|stat| stat.split(' ').nth(2) == Some("Z"))
}

const TRAPPED: &str = "trap '' TERM; : > \"$1\"; exec sleep 30";

fn trapped(tag: &str) -> (String, std::path::PathBuf) {
    let ready = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("bach-starter-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&ready);
    (ready.to_string_lossy().into_owned(), ready)
}

fn wait_ready(ready: &Path) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready.exists() {
        assert!(Instant::now() < deadline, "{} never came", ready.display());
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_file(ready);
}

fn started_pid(heard: &[Heard], id: u64) -> Option<u32> {
    heard.iter().find_map(|one| match one {
        Heard::Started { id: started, pid } if *started == id => Some(*pid),
        _ => None,
    })
}

#[test]
fn a_program_asked_to_end_hears_term_and_one_that_ignores_it_is_killed_after_a_second() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let polite = starter.start("sleep", &["30"], &[], None).unwrap();
    let (path, ready) = trapped("trapped-0");
    let stubborn = starter
        .start("bash", &["-c", TRAPPED, "trapped", &path], &[], None)
        .unwrap();
    let heard = listen(&mut starter, |heard| {
        heard
            .iter()
            .filter(|one| matches!(one, Heard::Started { .. }))
            .count()
            == 2
    })
    .unwrap();
    wait_ready(&ready);
    let asked = Instant::now();
    starter.end(polite).unwrap();
    starter.end(stubborn).unwrap();
    starter.end(stubborn).unwrap();
    starter.end(9_999).unwrap();
    let heard = [
        heard,
        listen(&mut starter, |heard| {
            ended(polite)(heard) && ended(stubborn)(heard)
        })
        .unwrap(),
    ]
    .concat();
    assert!(heard.contains(&Heard::Ended {
        id: polite,
        how: Ending::Signal(15)
    }));
    assert!(heard.contains(&Heard::Ended {
        id: stubborn,
        how: Ending::Signal(9)
    }));
    let took = asked.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_program_with_a_connection_may_end_by_itself_before_it_hears_term() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let start = |starter: &mut Starter, script: &str| {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let theirs = OwnedFd::from(theirs);
        let handed = Some((HandedAs::Variable("BACH_SOCKET".into()), theirs.as_fd()));
        let id = starter.start("bash", &["-c", script], &[], handed);
        (ours, id.unwrap())
    };
    let tidy = "cat <&\"$BACH_SOCKET\" > /dev/null; sleep 0.1; exit 4";
    let (tidy_end, tidy) = start(&mut starter, tidy);
    let (deaf_end, deaf) = start(&mut starter, "exec sleep 30");
    let started = |id: u64| move |heard: &[Heard]| started_pid(heard, id).is_some();
    let both = |heard: &[Heard]| started(tidy)(heard) && started(deaf)(heard);
    let heard = listen(&mut starter, both).unwrap();
    drop((tidy_end, deaf_end));
    let asked = Instant::now();
    starter.end(tidy).unwrap();
    starter.end(deaf).unwrap();
    let gone = |heard: &[Heard]| ended(tidy)(heard) && ended(deaf)(heard);
    let heard = [heard, listen(&mut starter, gone).unwrap()].concat();
    assert!(heard.contains(&Heard::Ended {
        id: tidy,
        how: Ending::Code(4)
    }));
    assert!(heard.contains(&Heard::Ended {
        id: deaf,
        how: Ending::Signal(15)
    }));
    let took = asked.elapsed();
    assert!(took >= TERM_AFTER, "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(starter.stop().unwrap().success());
}

#[test]
fn a_program_being_ended_when_bach_lets_go_is_still_killed_and_others_are_left_alone() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (path, ready) = trapped("trapped-1");
    let stubborn = starter
        .start("bash", &["-c", TRAPPED, "trapped", &path], &[], None)
        .unwrap();
    let left = starter.start("sleep", &["30"], &[], None).unwrap();
    let heard = listen(&mut starter, |heard| {
        heard
            .iter()
            .filter(|one| matches!(one, Heard::Started { .. }))
            .count()
            == 2
    })
    .unwrap();
    let stubborn_pid = started_pid(&heard, stubborn).unwrap();
    let left_pid = started_pid(&heard, left).unwrap();
    wait_ready(&ready);
    starter.end(stubborn).unwrap();
    let asked = Instant::now();
    assert!(starter.stop().unwrap().success());
    let took = asked.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert!(gone(stubborn_pid));
    assert!(!gone(left_pid));
    let pid = Pid::from_raw(i32::try_from(left_pid).unwrap()).unwrap();
    kill_process(pid, Signal::KILL).unwrap();
}

#[test]
fn bach_lets_the_starter_go_even_while_another_handle_of_its_connection_is_still_open() {
    let _alone = alone();
    let starter = launch().unwrap();
    let kept = starter.as_fd().try_clone_to_owned().unwrap();
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(starter.stop().map(|status| status.success()));
    });
    let stopped = ended.recv_timeout(Duration::from_secs(5));
    drop(kept);
    assert!(matches!(stopped, Ok(Ok(true))), "{stopped:?}");
}

#[test]
fn a_program_asked_to_end_is_still_killed_when_the_starter_cannot_tell_bach_of_the_next() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (path, ready) = trapped("trapped-2");
    let stubborn = starter
        .start("bash", &["-c", TRAPPED, "trapped", &path], &[], None)
        .unwrap();
    let heard = listen(&mut starter, |heard| started_pid(heard, stubborn).is_some()).unwrap();
    let pid = started_pid(&heard, stubborn).unwrap();
    wait_ready(&ready);
    shutdown(starter.as_fd(), Shutdown::Read).unwrap();
    starter.end(stubborn).unwrap();
    starter.start("true", &[], &[], None).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let asked = Instant::now();
    assert!(starter.stop().unwrap().success());
    assert!(asked.elapsed() < Duration::from_secs(5));
    let alive = !gone(pid);
    if alive {
        let _ = kill_process(
            Pid::from_raw(i32::try_from(pid).unwrap()).unwrap(),
            Signal::KILL,
        );
    }
    assert!(!alive, "process {pid} outlived the starter");
}

#[test]
fn a_bound_program_is_ended_when_bach_lets_go_and_an_unbound_one_is_left_alone() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let (path, ready) = trapped("trapped-3");
    let bound = starter
        .start_bound("bash", &["-c", TRAPPED, "trapped", &path], &[], None)
        .unwrap();
    let left = starter.start("sleep", &["30"], &[], None).unwrap();
    let heard = listen(&mut starter, |heard| {
        started_pid(heard, bound).is_some() && started_pid(heard, left).is_some()
    })
    .unwrap();
    let bound_pid = started_pid(&heard, bound).unwrap();
    let left_pid = started_pid(&heard, left).unwrap();
    wait_ready(&ready);
    let asked = Instant::now();
    assert!(starter.stop().unwrap().success());
    let took = asked.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    let bound_gone = gone(bound_pid);
    let left_gone = gone(left_pid);
    for pid in [bound_pid, left_pid] {
        if !gone(pid) {
            let _ = kill_process(
                Pid::from_raw(i32::try_from(pid).unwrap()).unwrap(),
                Signal::KILL,
            );
        }
    }
    assert!(bound_gone);
    assert!(!left_gone);
}

#[test]
fn bach_lets_the_starter_go_while_its_replies_wait_unread_and_another_handle_is_open() {
    let _alone = alone();
    let mut starter = launch().unwrap();
    let kept = starter.as_fd().try_clone_to_owned().unwrap();
    let mut asked = 0;
    let mut busy = 0;
    for _ in 0..5_000 {
        if busy > 0 {
            break;
        }
        match starter.start("true", &[], &[], None) {
            Ok(_) => asked += 1,
            Err(Trouble::Busy) => busy += 1,
            Err(trouble) => panic!("{trouble:?}"),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(asked > 20, "{asked}");
    assert!(busy > 0, "the starter never stopped reading");
    std::thread::sleep(Duration::from_millis(300));
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(starter.stop().map(|status| status.success()));
    });
    let stopped = ended.recv_timeout(Duration::from_secs(5));
    drop(kept);
    assert!(matches!(stopped, Ok(Ok(true))), "{stopped:?}");
}

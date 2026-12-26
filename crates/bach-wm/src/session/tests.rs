use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use super::*;

const WAIT: Duration = Duration::from_secs(10);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bach-wm session {name} {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tool(dir: &Path, name: &str, script: &str) -> PathBuf {
    let path = dir.join(name);
    let text = format!("#!/bin/sh\nprintf '{name} %s\\n' \"$*\" >> \"${{0%/*}}/said\"\n{script}\n");
    let writes = "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"";
    let mut shell = Command::new("sh");
    shell.args(["-c", writes, "sh"]).arg(&path).arg(text);
    assert!(shell.status().unwrap().success());
    path
}

fn said(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("said")).unwrap_or_default();
    text.lines().map(ToString::to_string).collect()
}

fn session(dir: &Path, dbus: &str, systemd: &str) -> Session {
    let own = |name: &str| match name {
        "WAYLAND_DISPLAY" => Some("wayland-7".into()),
        "XDG_CURRENT_DESKTOP" => Some("Bach".into()),
        "XDG_RUNTIME_DIR" => Some(dir.into()),
        "BACH_SOCKET" => Some(OWN_SOCKET.into()),
        _ => None,
    };
    Session {
        dbus: tool(dir, "dbus", dbus),
        systemd: tool(dir, "systemd", systemd),
        systemd_run: tool(dir, "run", ""),
        looks_again: Duration::from_millis(20),
        ..Session::of(own, installed())
    }
}

fn installed() -> Own {
    Own {
        named: None,
        running: "/usr/bin/bach-wm".into(),
    }
}

const OWN_SOCKET: &str = "/run/user/7/bach-wayland-7.sock";
const ASKED: &str = "systemd --user show-environment";
const TOLD_DBUS: &str =
    "dbus WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE DISPLAY BACH_SOCKET";
const TOLD_SYSTEMD: &str = "systemd --user import-environment BACH_TAKES_OVER WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE DISPLAY BACH_SOCKET";
const STOPPED: &str = "systemd --user stop *xdg-desktop-portal*.service";
const RESET: &str = "systemd --user reset-failed *xdg-desktop-portal*.service";
const FINISHED: &str = "systemd --user unset-environment BACH_TAKES_OVER";
const ACTIVE: &str = "systemd --user is-active bach-session.service";
const STATE: &str = "systemd --user show --property=ActiveState --value bach-session.service";
const STANDS: &str = "run --user --quiet --collect --service-type=exec --unit=bach-session --property=BindsTo=graphical-session.target --property=Before=graphical-session.target --property=Wants=graphical-session-pre.target --property=After=graphical-session-pre.target -- /usr/bin/bach-wm --lasts-with";

fn up_to_the_session(dir: &Path) -> Vec<String> {
    let before = [ASKED, TOLD_SYSTEMD, TOLD_DBUS, STOPPED, RESET];
    let stands = format!("{STANDS} {}", dir.join("wayland-7").display());
    let before = before.map(ToString::to_string).into_iter();
    before.chain([stands]).collect()
}

fn all(dir: &Path) -> Vec<String> {
    [up_to_the_session(dir), vec![FINISHED.to_string()]].concat()
}

fn asked_and_all(dir: &Path) -> Vec<String> {
    [vec![ASKED.to_string()], all(dir)].concat()
}

fn asked_twice_and_all(dir: &Path) -> Vec<String> {
    let mut all = all(dir);
    let again = [STATE, ASKED, ASKED, STATE, ASKED];
    all.splice(1..1, again.map(ToString::to_string));
    all
}

const AFTER_THE_FIRST: &str = "[ $(grep -c ' show ' \"${0%/*}/said\") -gt 1 ]";

fn named_bach(state: &str) -> String {
    let name = "[ \"$2\" = show-environment ] && echo WAYLAND_DISPLAY=wayland-7";
    format!("{name}; [ \"$2\" = show ] || exit 0; {state}")
}

fn told(session: &Session) -> Result<(), String> {
    session.tell().map_err(|untold| untold.why)
}

fn only_import(script: &str) -> String {
    format!("[ \"$2\" = import-environment ] || exit 0; {script}")
}

fn only_ask(script: &str) -> String {
    format!("[ \"$2\" = show-environment ] || exit 0; {script}")
}

#[test]
fn dbus_and_systemd_are_told_what_is_set_and_what_is_not() {
    let dir = scratch("told");
    let values = "printf '%s %s %s %s\\n' \"$WAYLAND_DISPLAY\" \"${DISPLAY-none}\" \"${WAYLAND_SOCKET-none}\" \"${BACH_SOCKET-none}\" > \"$0.env\"";
    let systemd = "[ \"$2\" = import-environment ] && echo \"$BACH_TAKES_OVER $WAYLAND_DISPLAY ${BACH_SOCKET-none}\" > \"$0.env\"; echo LANG=C; echo WAYLAND_DISPLAY=wayland-7";
    let session = session(&dir, values, systemd);
    assert_eq!(told(&session), Ok(()));
    assert_eq!(said(&dir), all(&dir));
    let env = |tool: &str| std::fs::read_to_string(dir.join(tool)).unwrap();
    assert_eq!(env("dbus.env"), format!("wayland-7  none {OWN_SOCKET}\n"));
    assert_eq!(env("systemd.env"), format!("1 wayland-7 {OWN_SOCKET}\n"));
    let own = |name: &str| match name {
        "WAYLAND_DISPLAY" => Some("wayland-7".into()),
        "XDG_RUNTIME_DIR" => Some(dir.clone().into()),
        _ => None,
    };
    let without = Session {
        dbus: session.dbus.clone(),
        systemd: session.systemd.clone(),
        systemd_run: session.systemd_run.clone(),
        ..Session::of(own, installed())
    };
    assert_eq!(told(&without), Ok(()));
    assert_eq!(env("dbus.env"), "wayland-7  none \n", "told as empty");
    assert_eq!(env("systemd.env"), "1 wayland-7 \n", "told as empty");
}

#[test]
fn each_of_the_two_is_told_whatever_the_other_does_and_a_failure_is_said() {
    let dir = scratch("each");
    let (fails, works) = (only_import("exit 3"), "exit 0");
    let why = told(&session(&dir, "exit 1", works)).unwrap_err();
    assert!(
        why.contains("D-Bus starts") && !why.contains("systemd starts"),
        "{why}"
    );
    let why = told(&session(&dir, works, &fails)).unwrap_err();
    assert!(
        why.contains("systemd starts") && !why.contains("D-Bus starts"),
        "{why}"
    );
    let why = told(&session(&dir, "exit 1", &fails)).unwrap_err();
    assert!(
        why.contains("/dbus failed") && why.contains("/systemd failed"),
        "{why}"
    );
    let mut unfinished = up_to_the_session(&dir);
    assert!(unfinished.pop().unwrap().starts_with(STANDS));
    let tried_twice = [unfinished.clone(), unfinished].concat();
    assert_eq!(said(&dir), [all(&dir), tried_twice.clone()].concat());
    assert_eq!(told(&session(&dir, works, works)), Ok(()));
    let ended_well = [all(&dir), tried_twice, all(&dir)].concat();
    assert_eq!(said(&dir), ended_well);
    let mut without = session(&dir, works, works);
    without.systemd = dir.join("nothing");
    assert_eq!(told(&without), Ok(()));
    without.dbus = dir.join("nothing");
    let why = told(&without).unwrap_err();
    assert!(why.contains("cannot start"), "{why}");
}

#[test]
fn another_session_that_runs_keeps_what_it_told_and_one_that_ended_does_not() {
    let dir = scratch("other");
    let session = session(&dir, "", "echo WAYLAND_DISPLAY=wayland-3");
    let other = UnixListener::bind(dir.join("wayland-3")).unwrap();
    let why = told(&session).unwrap_err();
    assert!(why.contains("running on wayland-3"), "{why}");
    assert_eq!(said(&dir), [ASKED]);
    ends(other, &dir.join("wayland-3"));
    assert_eq!(told(&session), Ok(()));
    assert_eq!(said(&dir), asked_and_all(&dir));
}

#[test]
fn another_session_is_found_by_a_name_in_quotes_and_when_it_takes_nobody() {
    let dir = scratch("quotes");
    let asked = |line: &str| session(&dir, "", &format!("cat <<'END'\n{line}\nEND"));
    let _other = UnixListener::bind(dir.join("wayland work")).unwrap();
    let why = told(&asked("WAYLAND_DISPLAY=$'wayland work'")).unwrap_err();
    assert!(why.contains("running on wayland work"), "{why}");
    let full = socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let address = SocketAddrUnix::new(dir.join("wayland-3")).unwrap();
    rustix::net::bind(&full, &address).unwrap();
    rustix::net::listen(&full, 0).unwrap();
    let _waits = std::os::unix::net::UnixStream::connect(dir.join("wayland-3")).unwrap();
    let why = told(&asked("WAYLAND_DISPLAY=wayland-3")).unwrap_err();
    assert!(why.contains("running on wayland-3"), "{why}");
    assert_eq!(said(&dir), [ASKED, ASKED]);
}

#[test]
fn nobody_is_told_while_it_is_not_clear_whether_another_session_runs() {
    let dir = scratch("unclear");
    for unclear in [
        "exit 1",
        "printf 'WAYLAND_DISPLAY=\\377\\n'",
        "head -c 2000000 /dev/zero",
        "cat <<'END'\nWAYLAND_DISPLAY=$'way\\tland'\nEND",
    ] {
        let why = told(&session(&dir, "", &only_ask(unclear))).unwrap_err();
        assert!(why.starts_with("it is not clear"), "{unclear}: {why}");
    }
    assert_eq!(said(&dir), [ASKED; 4]);
}

#[test]
fn portals_that_do_not_end_are_said() {
    let dir = scratch("portals");
    for verb in ["stop", "reset-failed"] {
        let fails = format!("[ \"$2\" = {verb} ] && exit 1; exit 0");
        let why = told(&session(&dir, "", &fails)).unwrap_err();
        assert!(why.starts_with("the portals of an earlier"), "{why}");
        assert!(why.contains(&format!("{verb} *xdg-")), "{why}");
        assert_eq!(said(&dir), up_to_the_session(&dir));
        std::fs::remove_file(dir.join("said")).unwrap();
    }
}

#[test]
fn a_session_that_does_not_start_is_said_unless_it_stands() {
    let dir = scratch("stands");
    let mut session = session(&dir, "", "[ \"$2\" = is-active ] && exit 3; exit 0");
    let begun = [up_to_the_session(&dir), vec![ACTIVE.to_string()]].concat();
    session.systemd_run = tool(&dir, "run", "exit 1");
    let why = told(&session).unwrap_err();
    assert!(why.starts_with("systemd does not know"), "{why}");
    assert_eq!(said(&dir), begun);
    session.systemd_run = dir.join("nothing");
    let why = told(&session).unwrap_err();
    assert!(why.contains("cannot start"), "{why}");
    std::fs::remove_file(dir.join("said")).unwrap();
    session.systemd_run = tool(&dir, "run", "exit 1");
    session.systemd = tool(&dir, "systemd", "");
    assert_eq!(told(&session), Ok(()));
    assert_eq!(said(&dir), [begun, vec![FINISHED.to_string()]].concat());
}

#[test]
fn only_the_server_that_was_looked_at_is_held_on_to() {
    let dir = scratch("same");
    let path = dir.join("wayland-7");
    let bach = UnixListener::bind(&path).unwrap();
    let seen = std::fs::metadata(&path).unwrap();
    assert!(holds(&path, &seen).is_ok());
    let aside = dir.join("aside");
    std::fs::rename(&path, &aside).unwrap();
    let _another = UnixListener::bind(&path).unwrap();
    let why = holds(&path, &seen).unwrap_err().to_string();
    assert_eq!(why, "another server took its place");
    assert!(holds(&aside, &seen).is_ok());
    ends(bach, &aside);
    assert!(holds(&aside, &seen).is_err());
}

#[test]
fn without_systemd_only_dbus_is_told() {
    let dir = scratch("alone");
    let mut session = session(&dir, "", "");
    session.systemd = dir.join("nothing");
    assert_eq!(told(&session), Ok(()));
    assert_eq!(said(&dir), [TOLD_DBUS]);
}

fn waits_for<W>(dir: &Path, wanted: &[W])
where
    String: PartialEq<W>,
{
    let until = Instant::now() + WAIT;
    while said(dir) != wanted {
        assert!(Instant::now() < until, "{:?}", said(dir));
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ends(server: UnixListener, path: &Path) {
    drop(server);
    let until = Instant::now() + WAIT;
    while !matches!(reaches(path), Ok(Reached::Nobody)) {
        assert!(Instant::now() < until, "{} is still held", path.display());
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn held_by_somebody(other: &UnixListener) -> UnixStream {
    let until = Instant::now() + WAIT;
    loop {
        match other.accept() {
            Ok((line, _)) => return line,
            Err(error) => assert_eq!(error.kind(), ErrorKind::WouldBlock),
        }
        assert!(Instant::now() < until, "nobody holds a connection");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn said_by_two(dir: &Path) -> Vec<String> {
    let until = Instant::now() + WAIT;
    while said(dir).len() < 2 {
        assert!(Instant::now() < until, "{:?}", said(dir));
        std::thread::sleep(Duration::from_millis(5));
    }
    said(dir)
}

fn nothing_more_is_said(dir: &Path) {
    let before = said(dir);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(said(dir), before);
}

fn begins(session: &Session, login: bool, programs: Vec<Vec<String>>) {
    let begins = Begin { login, programs };
    begin(begins, Some(session.clone()), Starter::new().unwrap()).unwrap();
}

#[test]
fn bach_takes_over_when_the_other_session_has_ended_and_not_while_it_only_lets_go() {
    for login in [true, false] {
        let dir = scratch(if login { "over" } else { "over again" });
        let session = session(&dir, "", "echo WAYLAND_DISPLAY=wayland-3");
        let other = UnixListener::bind(dir.join("wayland-3")).unwrap();
        other.set_nonblocking(true).unwrap();
        let program = tool(&dir, "program", "").display().to_string();
        begins(&session, login, vec![vec![program, "starts".to_string()]]);
        let line = held_by_somebody(&other);
        let mut both = said_by_two(&dir);
        both.sort();
        assert_eq!(both, ["program starts", ASKED]);
        std::fs::remove_file(dir.join("said")).unwrap();
        nothing_more_is_said(&dir);
        drop(line);
        let line = held_by_somebody(&other);
        waits_for(&dir, &[ASKED]);
        nothing_more_is_said(&dir);
        ends(other, &dir.join("wayland-3"));
        drop(line);
        waits_for(&dir, &asked_and_all(&dir));
        nothing_more_is_said(&dir);
    }
}

#[test]
fn a_bach_wm_that_starts_again_leaves_a_session_that_is_bach_s_alone() {
    for state in ["echo active", "echo activating", "exit 1"] {
        let dir = scratch("again");
        let own = session(&dir, "", &named_bach(state));
        begins(&own, false, Vec::new());
        waits_for(&dir, &[ASKED, STATE]);
        nothing_more_is_said(&dir);
        let mut without = own.clone();
        without.systemd = dir.join("nothing");
        begins(&without, false, Vec::new());
        nothing_more_is_said(&dir);
    }
}

#[test]
fn a_bach_wm_that_starts_again_takes_over_when_the_session_has_ended() {
    for state in ["inactive", "failed"] {
        let dir = scratch("ended");
        let own = session(&dir, "", &named_bach(&format!("echo {state}")));
        begins(&own, false, Vec::new());
        waits_for(&dir, &asked_twice_and_all(&dir));
        nothing_more_is_said(&dir);
    }
}

#[test]
fn a_session_that_is_back_at_the_second_look_is_left_alone() {
    for second in ["echo active", "exit 1"] {
        let dir = scratch("back");
        let state = format!("if {AFTER_THE_FIRST}; then {second}; else echo inactive; fi");
        begins(&session(&dir, "", &named_bach(&state)), false, Vec::new());
        waits_for(&dir, &[ASKED, STATE, ASKED, ASKED, STATE]);
        nothing_more_is_said(&dir);
    }
}

#[test]
fn a_session_that_begins_while_systemd_is_asked_for_the_state_keeps_what_it_told() {
    let looks = [ASKED, STATE, ASKED, ASKED, STATE, ASKED];
    let dir = scratch("meanwhile");
    let changes = |named: &str| {
        let later = format!("[ \"$2\" = show-environment ] && {AFTER_THE_FIRST}");
        let bach = named_bach("echo inactive");
        session(
            &dir,
            "",
            &format!("{later} && {{ {named}; exit; }}; {bach}"),
        )
    };
    begins(&changes("exit 1"), false, Vec::new());
    waits_for(&dir, &looks);
    nothing_more_is_said(&dir);
    std::fs::remove_file(dir.join("said")).unwrap();
    let other = UnixListener::bind(dir.join("wayland-3")).unwrap();
    other.set_nonblocking(true).unwrap();
    let session = changes("echo WAYLAND_DISPLAY=wayland-3");
    begins(&session, false, Vec::new());
    let line = held_by_somebody(&other);
    waits_for(&dir, &looks);
    nothing_more_is_said(&dir);
    ends(other, &dir.join("wayland-3"));
    drop(line);
    let looks = looks.map(ToString::to_string).to_vec();
    waits_for(&dir, &[looks, all(&dir)].concat());
}

#[test]
fn a_service_that_is_stopping_is_waited_for_before_the_portals_are_touched() {
    let dir = scratch("stopping");
    let stopping = "[ $(grep -c ' show ' \"${0%/*}/said\") -lt 4 ]";
    let state = format!("{stopping} && echo deactivating || echo inactive");
    let mut own = session(&dir, "", &named_bach(&state));
    own.systemd_run = tool(&dir, "run", &format!("{stopping} && exit 1; exit 0"));
    begins(&own, false, Vec::new());
    let looks = [ASKED, STATE].repeat(3);
    let mut wanted: Vec<String> = looks.iter().map(ToString::to_string).collect();
    wanted.extend([ASKED, STATE].map(ToString::to_string));
    wanted.extend(all(&dir));
    waits_for(&dir, &wanted);
    nothing_more_is_said(&dir);
}

#[test]
fn a_service_that_never_stops_is_not_waited_for_without_end() {
    let dir = scratch("never stops");
    let looks = usize::try_from(STOPS_WITHIN).unwrap() + 1;
    let waited = format!("[ $(grep -c ' show ' \"${{0%/*}}/said\") -gt {looks} ]");
    let state = format!("{waited} && echo inactive || echo deactivating");
    begins(&session(&dir, "", &named_bach(&state)), false, Vec::new());
    waits_for(&dir, &[ASKED, STATE].repeat(looks));
    nothing_more_is_said(&dir);
}

#[test]
fn a_login_that_systemd_did_not_hear_of_is_made_up_for_by_the_next_start() {
    let dir = scratch("same name");
    let state = "[ -e \"${0%/*}/stands\" ] && echo active || echo inactive";
    let hears = "[ \"$2\" != import-environment ] || [ ! -e \"${0%/*}/ill\" ] || exit 1";
    let systemd = format!("{hears}; {}", named_bach(state));
    let mut own = session(&dir, "", &systemd);
    own.systemd_run = tool(&dir, "run", "touch \"${0%/*}/stands\"");
    std::fs::write(dir.join("ill"), "").unwrap();
    begins(&own, true, Vec::new());
    waits_for(&dir, &[ASKED, TOLD_SYSTEMD, TOLD_DBUS, STOPPED, RESET]);
    nothing_more_is_said(&dir);
    std::fs::remove_file(dir.join("ill")).unwrap();
    std::fs::remove_file(dir.join("said")).unwrap();
    begins(&own, false, Vec::new());
    waits_for(&dir, &asked_twice_and_all(&dir));
    std::fs::remove_file(dir.join("said")).unwrap();
    begins(&own, false, Vec::new());
    waits_for(&dir, &[ASKED, STATE]);
    nothing_more_is_said(&dir);
}

#[test]
fn a_bach_wm_that_starts_again_takes_over_from_a_session_that_ended_meanwhile() {
    for (name, named) in [("gone", "echo WAYLAND_DISPLAY=wayland-3"), ("unset", "")] {
        let dir = scratch(name);
        begins(&session(&dir, "", named), false, Vec::new());
        waits_for(&dir, &asked_and_all(&dir));
        nothing_more_is_said(&dir);
    }
}

#[test]
fn a_bach_wm_that_starts_again_finishes_what_the_one_before_began() {
    let dir = scratch("began");
    let begun = "echo WAYLAND_DISPLAY=wayland-7; echo BACH_TAKES_OVER=1";
    begins(&session(&dir, "", begun), false, Vec::new());
    waits_for(&dir, &asked_and_all(&dir));
    nothing_more_is_said(&dir);
}

#[test]
fn a_value_is_read_as_systemd_writes_it() {
    assert_eq!(plain("wayland-1"), Some("wayland-1"));
    assert_eq!(plain("$'two words'"), Some("two words"));
    assert_eq!(plain(""), Some(""));
    for unclear in ["$'a\\'b'", "$'a", "\"a\"", "$'a\\n'"] {
        assert_eq!(plain(unclear), None, "{unclear}");
    }
}

#[test]
fn without_a_display_nobody_is_told() {
    let dir = scratch("none");
    let mut session = session(&dir, "", "");
    session.variables = Session::of(|_| None, installed()).variables;
    let why = told(&session).unwrap_err();
    assert!(why.starts_with("WAYLAND_DISPLAY is not set"), "{why}");
    assert_eq!(said(&dir), [""; 0]);
    begins(&session, false, Vec::new());
    waits_for(&dir, &[ASKED, ASKED]);
    nothing_more_is_said(&dir);
}

#[test]
fn a_tool_that_hangs_is_ended_and_one_that_leaves_a_child_behind_is_not_waited_for() {
    let shell = |script: &str| {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    };
    let began = Instant::now();
    let short = Duration::from_millis(300);
    for why in [
        finishes(shell("exec sleep 60"), short).unwrap_err().why,
        says(shell("exec sleep 60"), short).unwrap_err().why,
        says(shell("sleep 3 & echo hi"), short).unwrap_err().why,
    ] {
        assert!(why.contains("was not done"), "{why}");
    }
    assert_eq!(finishes(shell("sleep 3 & echo hi"), short), Ok(()));
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(says(shell("echo hi"), WAIT), Ok("hi\n".to_string()));
}

#[test]
fn the_session_is_told_before_its_programs_start_and_only_at_a_login() {
    let dir = scratch("order");
    let session = session(&dir, "sleep 0.2; echo told >> \"$0.order\"", "");
    let order = dir.join("dbus.order");
    let program = |name: &str| {
        let script = format!("echo {name} >> \"$1\"");
        ["sh", "-c", &script, "sh", &order.display().to_string()].map(ToString::to_string)
    };
    let ends_with = |wanted: &str| {
        let until = Instant::now() + WAIT;
        loop {
            let text = std::fs::read_to_string(&order).unwrap_or_default();
            if text.ends_with(wanted) {
                return text;
            }
            assert!(Instant::now() < until, "{text}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let starter = Starter::new().unwrap();
    let begins = |login: bool, name: &str| {
        let begins = Begin {
            login,
            programs: vec![program(name).to_vec()],
        };
        begin(begins, Some(session.clone()), starter.clone()).unwrap();
    };
    begins(true, "first");
    assert_eq!(ends_with("first\n"), "told\nfirst\n");
    begins(false, "again");
    assert_eq!(ends_with("again\n"), "told\nfirst\nagain\n");
}

#[test]
fn a_program_that_was_replaced_is_named_by_the_process_that_runs_it() {
    let own = Own::program();
    assert_eq!(own.lasting(), std::env::current_exe().unwrap());
    let running = own.running.clone();
    for named in ["/usr/bin/env", "/usr/bin/bach-wm (deleted)"] {
        let named = Some(PathBuf::from(named));
        let own = Own {
            named,
            running: running.clone(),
        };
        assert_eq!(own.lasting(), running);
    }
}

#[test]
fn an_update_while_another_session_runs_does_not_change_what_systemd_is_given() {
    let dir = scratch("updated");
    let (named, running) = (dir.join("bach-wm"), dir.join("running"));
    std::fs::write(&named, "old").unwrap();
    std::fs::hard_link(&named, &running).unwrap();
    let mut session = session(&dir, "", "echo WAYLAND_DISPLAY=wayland-3");
    session.own = Own {
        named: Some(named.clone()),
        running: running.clone(),
    };
    let other = UnixListener::bind(dir.join("wayland-3")).unwrap();
    other.set_nonblocking(true).unwrap();
    begins(&session, true, Vec::new());
    let line = held_by_somebody(&other);
    std::fs::write(dir.join("new"), "new").unwrap();
    std::fs::rename(dir.join("new"), &named).unwrap();
    ends(other, &dir.join("wayland-3"));
    drop(line);
    let old = |line: String| line.replace("/usr/bin/bach-wm", &running.display().to_string());
    let wanted: Vec<String> = asked_and_all(&dir).into_iter().map(old).collect();
    waits_for(&dir, &wanted);
}

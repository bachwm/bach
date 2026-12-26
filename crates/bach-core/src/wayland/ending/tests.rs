#![expect(
    clippy::disallowed_methods,
    reason = "only a real process shows what the kernel does with the signals"
)]

use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use rustix::io::IoSliceMut;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use rustix::process::{Signal, WaitOptions, kill_process, waitpid};

use super::*;
use crate::wayland::Role;
use crate::wayland::lifecycle::server;
use crate::wayland::lock_screen::until;
use crate::wayland::managers::{WINDOW, Wm};
use crate::wayland::toplevels::{App, Win, lit};
use crate::wayland::wire::{Wire, desk_over, globals, word, words};

const KILL: u32 = 26;
const CONNECTS: &str = "
import signal, socket, sys, time
if sys.argv[3] == 'deaf':
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
app = socket.socket(socket.AF_UNIX)
app.connect(sys.argv[1])
line = socket.socket(socket.AF_UNIX)
line.connect(sys.argv[2])
socket.send_fds(line, [b'.'], [app.fileno()])
time.sleep(60)
";

struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Program {
    fn ended_by(&mut self) -> Option<i32> {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(5) {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.signal();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    fn runs(&mut self) -> bool {
        std::thread::sleep(Duration::from_millis(100));
        self.0.try_wait().unwrap().is_none()
    }
}

fn program(server: &mut Server, how: &str) -> (Program, Wire) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let place = |what: &str| {
        let own = std::process::id();
        std::env::temp_dir().join(format!("bach-ending-{own}-{number}-{what}"))
    };
    let (door, side) = (place("door"), place("side"));
    let door_heard = UnixListener::bind(&door).unwrap();
    let side_heard = UnixListener::bind(&side).unwrap();
    let program = Command::new("python3")
        .args(["-I", "-c", CONNECTS])
        .args([&door, &side])
        .arg(how)
        .spawn()
        .unwrap();
    let program = Program(program);
    let ours = door_heard.accept().unwrap().0;
    let line = side_heard.accept().unwrap().0;
    std::fs::remove_file(&door).unwrap();
    std::fs::remove_file(&side).unwrap();
    server.welcome(ours).unwrap();
    (program, Wire::over(UnixStream::from(handed_over(&line))))
}

fn handed_over(line: &UnixStream) -> OwnedFd {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut files = RecvAncillaryBuffer::new(&mut space);
    let mut byte = [0];
    recvmsg(
        line.as_fd(),
        &mut [IoSliceMut::new(&mut byte)],
        &mut files,
        RecvFlags::CMSG_CLOEXEC,
    )
    .unwrap();
    let mut found = files.drain().filter_map(|message| match message {
        RecvAncillaryMessage::ScmRights(files) => Some(files),
        _ => None,
    });
    found.next().unwrap().next().unwrap()
}

fn window(server: &mut Server, wire: Wire) -> (App, Win, WindowId) {
    let desk = desk_over(server, wire);
    let mut app = App::on(desk, "ending");
    let win = app.shows(server, 300, 200);
    let id = server.shell.tops.last().unwrap().id;
    (app, win, id)
}

fn has(server: &Server, id: WindowId) -> bool {
    server.surface_of(id).is_some()
}

fn turn(server: &mut Server, clock: u64) {
    server.wm.clock = clock;
    server.dispatch().unwrap();
    server.flush().unwrap();
}

#[test]
fn an_app_is_told_to_end_and_the_others_stay() {
    let mut server = server();
    let (mut other, others_wire) = program(&mut server, "hears");
    let (_stays, _, stays) = window(&mut server, others_wire);
    let (mut program, wire) = program(&mut server, "hears");
    let (app, _, id) = window(&mut server, wire);
    server.asks_to_end(id);
    turn(&mut server, 10);
    assert_eq!(program.ended_by(), Some(Signal::TERM.as_raw()));
    drop(app);
    until("Bach sees that the app is gone", || {
        turn(&mut server, 20);
        (!has(&server, id)).then_some(())
    });
    turn(&mut server, 30);
    assert!(server.endings.running.is_empty());
    assert!(other.runs());
    assert!(has(&server, stays));
}

#[test]
fn an_app_that_does_not_listen_is_killed_after_three_seconds_and_cut_off_after_four() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "deaf");
    let (_app, _, id) = window(&mut server, wire);
    server.asks_to_end(id);
    turn(&mut server, 0);
    turn(&mut server, TO_END_MS - 1);
    assert!(program.runs());
    turn(&mut server, TO_END_MS);
    assert_eq!(program.ended_by(), Some(Signal::KILL.as_raw()));
    turn(&mut server, TO_END_MS + TO_GO_MS - 1);
    assert!(has(&server, id));
    turn(&mut server, TO_END_MS + TO_GO_MS);
    assert!(!has(&server, id));
    assert!(server.endings.running.is_empty());
}

#[test]
fn an_app_that_stands_still_is_killed_at_the_second_ask() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "hears");
    let (_app, _, id) = window(&mut server, wire);
    let process = Pid::from_child(&program.0);
    kill_process(process, Signal::STOP).unwrap();
    let stopped = waitpid(Some(process), WaitOptions::UNTRACED);
    assert!(stopped.unwrap().unwrap().1.stopped());
    server.asks_to_end(id);
    turn(&mut server, 0);
    assert!(program.runs());
    server.asks_to_end(id);
    turn(&mut server, 1);
    assert_eq!(program.ended_by(), Some(Signal::KILL.as_raw()));
}

#[test]
fn an_app_that_closes_the_window_in_time_is_not_killed() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "deaf");
    let (mut app, win, id) = window(&mut server, wire);
    server.asks_to_end(id);
    turn(&mut server, 0);
    app.easel.desk.wire.send(win.top, 0, &[]);
    turn(&mut server, 100);
    assert!(!has(&server, id));
    turn(&mut server, TO_END_MS + TO_GO_MS);
    turn(&mut server, 2 * (TO_END_MS + TO_GO_MS));
    assert!(program.runs());
}

#[test]
fn a_window_closed_just_before_the_time_is_up_is_seen_before_the_app_is_killed() {
    let mut server = server();
    for ticks_first in [false, true] {
        let (mut program, wire) = program(&mut server, "deaf");
        let (mut app, win, id) = window(&mut server, wire);
        server.wm.clock = 0;
        server.asks_to_end(id);
        turn(&mut server, 0);
        app.easel.desk.wire.send(win.top, 0, &[]);
        server.wm.clock = TO_END_MS;
        if ticks_first {
            server.tick_beside_screens(Instant::now());
        }
        turn(&mut server, TO_END_MS);
        assert!(!has(&server, id));
        assert!(server.endings.running.is_empty());
        assert!(program.runs());
    }
}

#[test]
fn an_app_that_says_nothing_is_killed_though_nobody_speaks_to_bach() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "deaf");
    let (_app, _, id) = window(&mut server, wire);
    server.asks_to_end(id);
    turn(&mut server, 0);
    server.wm.clock = TO_END_MS;
    server.tick_beside_screens(Instant::now());
    assert_eq!(program.ended_by(), Some(Signal::KILL.as_raw()));
}

#[test]
fn an_app_that_takes_its_picture_away_in_time_is_not_killed() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "deaf");
    let (mut app, win, id) = window(&mut server, wire);
    server.asks_to_end(id);
    turn(&mut server, 0);
    app.easel.desk.wire.send(win.surface, 1, &words(&[0, 0, 0]));
    app.easel.desk.wire.send(win.surface, 6, &[]);
    turn(&mut server, 100);
    turn(&mut server, 101);
    assert!(has(&server, id));
    assert!(server.endings.running.is_empty());
    turn(&mut server, 2 * (TO_END_MS + TO_GO_MS));
    assert!(program.runs());
}

#[test]
fn an_app_that_hides_its_window_as_it_is_asked_to_end_is_not_told() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "hears");
    let (mut app, win, id) = window(&mut server, wire);
    turn(&mut server, 0);
    server.asks_to_end(id);
    app.easel.desk.wire.send(win.surface, 1, &words(&[0, 0, 0]));
    app.easel.desk.wire.send(win.surface, 6, &[]);
    turn(&mut server, 0);
    turn(&mut server, TO_END_MS + TO_GO_MS);
    assert!(has(&server, id));
    assert!(server.endings.running.is_empty());
    assert!(program.runs());
}

#[test]
fn a_look_that_failed_does_not_say_that_nothing_waits() {
    assert!(nothing_waits(Ok(0)));
    assert!(!nothing_waits(Ok(1)));
    assert!(!nothing_waits(Err(rustix::io::Errno::INTR)));
    assert!(!nothing_waits(Err(rustix::io::Errno::NOMEM)));
}

#[test]
fn an_app_whose_process_is_gone_or_is_bach_itself_only_loses_its_connection() {
    let mut server = server();
    let (mut program, wire) = program(&mut server, "hears");
    let (_app, _, gone) = window(&mut server, wire);
    program.0.kill().unwrap();
    program.0.wait().unwrap();
    let wire = Wire::new(&mut server);
    let (_ours, _, ours) = window(&mut server, wire);
    for id in [gone, ours] {
        server.asks_to_end(id);
        turn(&mut server, 0);
        assert!(!has(&server, id));
    }
}

#[test]
fn a_number_that_went_to_another_process_is_left_alone() {
    let mut child = Program(Command::new("sleep").arg("60").spawn().unwrap());
    let process = Pid::from_child(&child.0);
    let opener = Opener::of(process).unwrap();
    assert!(opener.runs().is_some());
    let born = opener.born - 1;
    assert!(Opener { process, born }.runs().is_none());
    assert!(child.runs());
}

#[test]
fn a_process_with_a_strange_name_still_tells_when_it_was_born() {
    let stat = b"7 (a) b (\xff) S 1 7 7 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 1 0 4242 99 1";
    assert_eq!(born_in(stat), Some(4242));
    assert_eq!(born_in(b"7 (a"), None);
    assert_eq!(born_in(b"7 (a) S 1"), None);
}

#[test]
fn the_window_manager_ends_the_app_of_a_window() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let (mut program, wire) = program(&mut server, "hears");
    let (_app, _, _) = window(&mut server, wire);
    let (mut wm, heard) = Wm::binds(&mut server);
    let told = wm.made(&heard, WINDOW)[0];
    wm.wire.send(told, KILL, &[]);
    wm.heard(&mut server);
    turn(&mut server, 0);
    assert_eq!(program.ended_by(), Some(Signal::TERM.as_raw()));
}

#[test]
fn two_asks_that_arrive_together_kill_the_app_without_a_wait() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let (mut program, wire) = program(&mut server, "deaf");
    let (_app, _, _) = window(&mut server, wire);
    let (mut wm, heard) = Wm::binds(&mut server);
    let told = wm.made(&heard, WINDOW)[0];
    wm.wire.send(told, KILL, &[]);
    wm.wire.send(told, KILL, &[]);
    wm.heard(&mut server);
    turn(&mut server, 0);
    assert_eq!(program.ended_by(), Some(Signal::KILL.as_raw()));
}

#[test]
fn two_asks_together_have_the_helper_force_an_x11_app_at_once() {
    let mut server = server();
    let wire = x11(&mut server);
    let (mut app, win, id) = window(&mut server, wire);
    let helper = app.easel.desk.door(&mut server, "bach_x11_v1", 1);
    app.easel.desk.wire.read(&mut server);
    server.asks_to_end(id);
    server.asks_to_end(id);
    turn(&mut server, 0);
    assert_eq!(
        ends_heard(&mut app, &mut server, helper),
        [(win.surface, 0), (win.surface, 1)]
    );
}

fn x11(server: &mut Server) -> Wire {
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.take(ours, false, Role::X11).unwrap();
    Wire::over(theirs)
}

fn ends_heard(app: &mut App, server: &mut Server, helper: u32) -> Vec<(u32, u32)> {
    let bytes = app.easel.desk.wire.read(server);
    let heard = crate::wayland::toplevels::events(&bytes);
    let to_end = heard.iter().filter(|(from, _, _)| *from == helper);
    to_end
        .map(|(_, _, body)| (word(body, 0), word(body, 4)))
        .collect()
}

#[test]
fn only_the_helper_for_x11_apps_is_asked_to_end_one_and_it_stays_connected() {
    let mut server = server();
    let mut plain = Wire::new(&mut server);
    let registry = plain.id();
    plain.send(1, 1, &words(&[registry]));
    let told = globals(&plain.read(&mut server), registry);
    assert!(told.iter().all(|(_, name)| name != "bach_x11_v1"));

    let wire = x11(&mut server);
    let (mut app, win, id) = window(&mut server, wire);
    let other = app.shows(&mut server, 300, 200);
    let helper = app.easel.desk.door(&mut server, "bach_x11_v1", 1);
    app.easel.desk.wire.read(&mut server);
    server.asks_to_end(id);
    turn(&mut server, 0);
    assert_eq!(
        ends_heard(&mut app, &mut server, helper),
        [(win.surface, 0)]
    );
    server.wm.clock = TO_END_MS - 1;
    assert_eq!(ends_heard(&mut app, &mut server, helper), []);
    server.wm.clock = TO_END_MS;
    assert_eq!(
        ends_heard(&mut app, &mut server, helper),
        [(win.surface, 1)]
    );
    server.wm.clock = 2 * (TO_END_MS + TO_GO_MS);
    assert_eq!(ends_heard(&mut app, &mut server, helper), []);
    assert!(has(&server, id));
    assert!(server.endings.running.is_empty());
    assert_ne!(other.surface, win.surface);
}

#[test]
fn a_helper_that_cannot_end_one_app_is_asked_to_close_the_window() {
    let mut server = server();
    let wire = x11(&mut server);
    let (mut app, win, id) = window(&mut server, wire);
    app.easel.desk.wire.read(&mut server);
    server.said();
    server.asks_to_end(id);
    let bytes = app.easel.desk.wire.read(&mut server);
    let heard = crate::wayland::toplevels::events(&bytes);
    assert!(
        heard
            .iter()
            .any(|(from, code, _)| (*from, *code) == (win.top, 1))
    );
    assert!(has(&server, id));
    assert!(
        server
            .said()
            .iter()
            .any(|line| line.contains("cannot end a single one"))
    );
}

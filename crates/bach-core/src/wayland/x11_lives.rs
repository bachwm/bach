use std::io::{ErrorKind, Read};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

use bach_config::X11Apps;
use bach_model::SHORT_MS;
use rustix::net::{SocketFlags, accept_with};

use super::lifecycle::{Looped, server};
use super::lives::{Bench, Fake, line};
use super::managers::{Heard, MANAGE_FINISH, MANAGE_START, RENDER_FINISH, WINDOW, Wm, of};
use super::toplevels::{App, lit, name};
use super::wire::{Wire, desk_over, word};
use super::x11::Offer;
use super::x11::tests::Tmp;
use super::{ACCEPTS, Life, Server, attach, attach_x11};
use crate::control::X11State;
use crate::starter::{Ending as Exit, HandedAs, Heard as Told};

const DESTROY: u32 = 1;
const X11: u32 = 15;
const PROCESS: u32 = 16;

fn bench(tmp: &Tmp) -> Bench {
    Bench::offering(None, None, Some(Ok(tmp.offer())))
}

fn state(bench: &Bench) -> X11State {
    bench.life.x11_status(bench.at).unwrap().state
}

fn dies(bench: &mut Bench, ms: u64) {
    let id = bench.started() as u64;
    let told = Told::Ended {
        id,
        how: Exit::Code(1),
    };
    assert!(bench.told(told, bench.later(ms)));
}

fn refused(app: &mut UnixStream) -> bool {
    app.set_nonblocking(true).unwrap();
    match app.read(&mut [0]) {
        Ok(0) => true,
        Err(error) if error.kind() == ErrorKind::ConnectionReset => true,
        Err(error) if error.kind() == ErrorKind::WouldBlock => false,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_first_x11_app_starts_the_program_with_the_socket_it_knocks_on() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    assert!(bench.says("X11 apps can open on :0"));
    assert_eq!(bench.started(), 0);
    assert!(bench.life.x11_waits().is_some());
    let _app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    bench.life.x11_asked(bench.at);
    assert_eq!(bench.started(), 1);
    assert!(bench.life.x11_waits().is_none());
    {
        let seen = bench.fake.0.borrow();
        let started = &seen.started[0];
        assert_eq!(started.program, "bach-xwayland-satellite");
        assert_eq!(started.args, [":0"]);
        assert!(started.bound);
        let gate = "bach-x11-wayland-9".to_string();
        let sharp = ("XWLS_ONE_SIZE".to_string(), "0".to_string());
        assert_eq!(started.env, [("WAYLAND_DISPLAY".to_string(), gate), sharp]);
        let (handed_as, socket) = started.handed.as_ref().unwrap();
        assert_eq!(*handed_as, HandedAs::Argument("-listenfd".to_string()));
        assert!(accept_with(socket, SocketFlags::CLOEXEC).is_ok());
    }
    assert_eq!(state(&bench), X11State::Running { process: None });
    bench.told(Told::Started { id: 1, pid: 77 }, bench.at);
    assert_eq!(state(&bench), X11State::Running { process: Some(77) });
}

#[test]
fn x11_apps_change_their_look_with_the_next_start_of_the_program() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let one_size = |bench: &Bench, start: usize| {
        let seen = bench.fake.0.borrow();
        let env = &seen.started[start].env;
        let told = env.iter().find(|(name, _)| name == "XWLS_ONE_SIZE");
        told.map(|(_, value)| value.clone())
    };
    bench.life.shows_x11_apps(Some(X11Apps::RightSize));
    assert!(bench.life.said().is_empty());
    let _first = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    assert_eq!(one_size(&bench, 0).as_deref(), Some("1"));
    bench.life.said();
    bench.life.shows_x11_apps(Some(X11Apps::RightSize));
    assert!(bench.life.said().is_empty());
    bench.life.shows_x11_apps(None);
    assert_eq!(
        bench.life.said(),
        ["X11 apps change their look when `bach-xwayland-satellite` starts again"]
    );
    bench.life.shows_x11_apps(Some(X11Apps::Sharp));
    assert!(bench.life.said().is_empty());
    bench.life.shows_x11_apps(Some(X11Apps::RightSize));
    assert_eq!(bench.life.said(), ["X11 apps keep the look they have"]);
    bench.life.shows_x11_apps(None);
    assert_eq!(bench.life.said().len(), 1);
    bench.told(Told::Started { id: 1, pid: 77 }, bench.at);
    dies(&mut bench, SHORT_MS);
    let _second = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.later(SHORT_MS));
    assert_eq!(one_size(&bench, 1).as_deref(), Some("0"));
}

#[test]
fn a_look_that_the_installed_program_does_not_know_is_said_and_not_promised() {
    const UNKNOWN: &str = "the setting `x11-apps` does nothing with `xwayland-satellite`: only Bach's own build, `bach-xwayland-satellite`, knows it";
    let tmp = Tmp::new();
    let offer = Offer {
        program: "xwayland-satellite",
        ..tmp.offer()
    };
    let mut bench = Bench::offering(None, None, Some(Ok(offer)));
    let _app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    bench.life.said();
    for look in [X11Apps::RightSize, X11Apps::Sharp] {
        bench.life.shows_x11_apps(Some(look));
        assert_eq!(bench.life.said(), [UNKNOWN]);
    }
    bench.life.shows_x11_apps(None);
    assert!(bench.life.said().is_empty());

    let tmp = Tmp::new();
    let programs = Some(Fake::default());
    let mut life = Life::new(
        programs,
        None,
        None,
        "wayland-9".to_string(),
        Instant::now(),
    );
    life.shows_x11_apps(Some(X11Apps::RightSize));
    life.said();
    life.offers_x11(Ok("xwayland-satellite"), |_| {
        Ok(Offer {
            program: "xwayland-satellite",
            ..tmp.offer()
        })
    });
    assert_eq!(life.said().last().map(String::as_str), Some(UNKNOWN));
}

#[test]
fn programs_are_told_of_the_x11_address_only_when_there_is_one() {
    let tmp = Tmp::new();
    let told = |offered| {
        let mut bench = Bench::offering(line("bach-wm"), line("foot"), Some(offered));
        bench.keys(&[29, 56, 42, 28]);
        bench.life.follow(&mut bench.server, bench.at);
        let seen = bench.fake.0.borrow();
        assert_eq!(seen.started.len(), 2);
        let display = |env: &Vec<(String, String)>| {
            let found = env.iter().find(|(name, _)| name == "DISPLAY");
            found.map(|(_, value)| value.clone())
        };
        let told: Vec<_> = seen.started.iter().map(|one| display(&one.env)).collect();
        let by_hand: Vec<_> = bench
            .life
            .told_by_hand()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect();
        assert_eq!(display(&by_hand), told[0]);
        for word in ["WAYLAND_DISPLAY", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP"] {
            assert!(by_hand.iter().any(|(name, _)| name == word), "{by_hand:?}");
        }
        (told, bench.life.x11_status(bench.at).is_some())
    };
    let some = Some(":0".to_string());
    assert_eq!(told(Ok(tmp.offer())), (vec![some.clone(), some], true));
    let missing = Err("`xwayland-satellite` is not installed".to_string());
    assert_eq!(told(missing), (vec![None, None], false));
}

#[test]
fn when_it_ends_after_a_while_the_apps_that_wait_start_it_again() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let _first = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    let mut waiting = tmp.app(0).unwrap();
    bench.told(Told::Started { id: 1, pid: 77 }, bench.at);
    dies(&mut bench, SHORT_MS);
    assert!(bench.says("it exited with code 1; it starts again with the next X11 app"));
    assert!(!refused(&mut waiting));
    assert!(bench.life.x11_waits().is_some());
    bench.life.x11_asked(bench.later(SHORT_MS));
    assert_eq!(bench.started(), 2);
}

#[test]
fn the_time_the_starter_takes_is_not_time_the_program_ran() {
    let tmp = Tmp::new();
    for started in [false, true] {
        let mut bench = bench(&tmp);
        let mut app = tmp.app(0).unwrap();
        bench.life.x11_asked(bench.at);
        let late = bench.later(SHORT_MS + 10);
        if started {
            bench.told(Told::Started { id: 1, pid: 77 }, late);
            dies(&mut bench, SHORT_MS + 20);
        } else {
            let why = "no such file".to_string();
            bench.told(Told::Failed { id: 1, why }, late);
        }
        assert!(refused(&mut app), "{started}");
        assert_eq!(bench.life.x11_status(late).unwrap().failures, 1);
    }
}

#[test]
fn x11_is_given_up_when_the_apps_that_wait_cannot_be_refused() {
    let tmp = Tmp::new();
    let mut bench = Bench::offering(None, None, Some(Ok(tmp.deaf())));
    bench.life.x11_asked(bench.at);
    dies(&mut bench, 10);
    assert!(bench.says("no more X11 apps can open: cannot refuse the X11 apps that wait"));
    assert!(bench.life.x11_status(bench.at).is_none());
}

#[test]
fn when_it_cannot_run_the_apps_that_wait_are_refused_and_it_rests_before_the_next_start() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let mut apps = [tmp.app(0).unwrap(), tmp.app(0).unwrap()];
    bench.life.x11_asked(bench.at);
    dies(&mut bench, 10);
    assert!(apps.iter_mut().all(refused));
    assert!(bench.life.x11_waits().is_some());
    let mut app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.later(20));
    let failed = Told::Failed {
        id: 2,
        why: "gone".to_string(),
    };
    bench.told(failed, bench.later(30));
    assert!(refused(&mut app));
    assert!(bench.life.x11_waits().is_none());
    assert_eq!(bench.life.due(), Some(bench.later(1_030)));
    let mut app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.later(1_000));
    assert_eq!(bench.started(), 2);
    assert!(!refused(&mut app));
    bench.tick(bench.later(1_030));
    assert!(bench.life.x11_waits().is_some());
    assert_eq!(bench.life.due(), None);
}

#[test]
fn a_start_the_starter_refuses_refuses_the_app_too() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let mut app = tmp.app(0).unwrap();
    bench.fake.0.borrow_mut().refuse = true;
    bench.life.x11_asked(bench.at);
    assert!(refused(&mut app));
    assert!(bench.life.x11_waits().is_some());
    assert_eq!(bench.life.x11_status(bench.at).unwrap().failures, 1);
}

#[test]
fn bach_ends_the_program_and_gives_the_address_back_when_it_stops() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let _app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    assert_eq!(tmp.left(), [".X0-lock", "X0", "bach-x11-wayland-9"]);
    bench.life.stop(&mut bench.server);
    assert_eq!(bench.ended(), [1]);
    assert_eq!(tmp.left(), Vec::<String>::new());
}

#[test]
fn an_address_that_is_given_up_refuses_who_waits_and_is_told_to_no_program() {
    let tmp = Tmp::new();
    let fake = Fake::default();
    let mut server = server();
    let at = Instant::now();
    let programs = Some(fake.clone());
    let mut life = Life::new(programs, line("bach-wm"), None, "wayland-9".to_string(), at);
    life.offers_x11(Ok("xwayland-satellite"), |_| Ok(tmp.offer()));
    let mut app = tmp.app(0).unwrap();
    life.said();
    life.gives_x11_up("no room");
    assert_eq!(life.said(), ["no more X11 apps can open: no room"]);
    assert!(refused(&mut app));
    assert!(life.x11_waits().is_none());
    assert!(life.x11_status(at).is_none());
    life.tick(&mut server, at);
    let env = fake.0.borrow().started[0].env.clone();
    assert!(!env.iter().any(|(name, _)| name == "DISPLAY"), "{env:?}");
    assert_eq!(tmp.offer().address.name(), ":1");
    life.stop(&mut server);
    assert_eq!(tmp.offer().address.name(), ":0");
}

#[test]
fn without_a_starter_there_is_no_x11_address() {
    let tmp = Tmp::new();
    let mut life = Life::<Fake>::new(None, None, None, "wayland-9".to_string(), Instant::now());
    let mut opened = false;
    life.offers_x11(Ok("xwayland-satellite"), |_| {
        opened = true;
        Ok(tmp.offer())
    });
    assert!(!opened);
    assert_eq!(
        life.said(),
        ["X11 apps cannot open: the starter is not running"]
    );
    assert!(life.x11_waits().is_none());
}

#[test]
fn an_x11_app_that_waits_when_the_starter_goes_is_refused() {
    let tmp = Tmp::new();
    let mut bench = bench(&tmp);
    let mut app = tmp.app(0).unwrap();
    bench.fake.0.borrow_mut().gone = true;
    assert!(!bench.life.heard(&mut bench.server, bench.at));
    assert!(refused(&mut app));
    assert!(bench.life.x11_waits().is_none());
    assert!(bench.life.x11_status(bench.at).is_none());
    let late = tmp.app(0).unwrap_err();
    assert_eq!(late.kind(), ErrorKind::ConnectionRefused);
}

#[test]
fn a_program_that_runs_when_the_starter_goes_goes_on_with_its_socket() {
    let tmp = Tmp::new();
    let (offer, gate) = tmp.offer_with_gate();
    let mut bench = Bench::offering(None, None, Some(Ok(offer)));
    let _app = tmp.app(0).unwrap();
    bench.life.x11_asked(bench.at);
    let (_, socket) = bench.fake.0.borrow_mut().started[0].handed.take().unwrap();
    bench.fake.0.borrow_mut().gone = true;
    assert!(!bench.life.heard(&mut bench.server, bench.at));
    bench.tick(bench.at + Duration::from_secs(1));
    let _next = tmp.app(0).unwrap();
    for _ in 0..2 {
        assert!(accept_with(&socket, SocketFlags::CLOEXEC).is_ok());
    }
    let _slow_to_start = tmp.through_the_gate().unwrap();
    assert!(gate.accept().is_ok());
    bench.life.stop(&mut bench.server);
    assert_eq!(tmp.left(), Vec::<String>::new());
}

fn said_x11(wm: &Wm, heard: &Heard) -> Vec<usize> {
    let windows = wm.made(heard, WINDOW);
    let times = windows.iter().map(|window| of(heard, *window, X11).len());
    times.collect()
}

fn said_processes(wm: &Wm, heard: &Heard) -> Vec<Vec<u32>> {
    let windows = wm.made(heard, WINDOW);
    let told = windows.iter().map(|window| {
        let told = of(heard, *window, PROCESS);
        told.iter().map(|body| word(body, 0)).collect()
    });
    told.collect()
}

#[test]
fn the_window_manager_is_told_which_windows_x11_apps_opened() {
    let tmp = Tmp::new();
    let (_offer, gate) = tmp.offer_with_gate();
    let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
    attach_x11(&event_loop.handle(), gate).unwrap();
    let mut looped = Looped::new(event_loop.handle(), server());
    let through_the_gate = tmp.through_the_gate().unwrap();
    event_loop
        .dispatch(Some(Duration::from_secs(5)), &mut looped)
        .unwrap();
    let mut server = looped.server.take().unwrap();
    assert_eq!(server.clients(), 1);
    server.screens(&lit(200, 100));
    let finishes = |wm: &mut Wm, server: &mut Server| {
        for _ in 0..8 {
            wm.finish(server, MANAGE_FINISH);
            let heard = wm.finish(server, RENDER_FINISH);
            if wm.says(&heard, MANAGE_START) == 0 {
                return;
            }
        }
        panic!("the rounds never end");
    };
    let mut native = App::new(&mut server, &name("no-x11-app"));
    native.shows(&mut server, 40, 20);
    let (mut wm, heard) = Wm::binds(&mut server);
    assert_eq!(said_x11(&wm, &heard), [0]);
    assert_eq!(said_processes(&wm, &heard), [[std::process::id()]]);
    finishes(&mut wm, &mut server);
    let desk = desk_over(&mut server, Wire::over(through_the_gate));
    let mut old = App::on(desk, &name("x11-app"));
    old.shows(&mut server, 30, 20);
    let heard = wm.heard(&mut server);
    assert_eq!(said_x11(&wm, &heard), [1]);
    assert_eq!(said_processes(&wm, &heard), [[0u32; 0]]);
    finishes(&mut wm, &mut server);
    native.shows(&mut server, 20, 20);
    let heard = wm.heard(&mut server);
    assert_eq!(said_x11(&wm, &heard), [0]);
    finishes(&mut wm, &mut server);
    wm.wire.send(wm.manager, DESTROY, &[]);
    wm.heard(&mut server);
    let (next, heard) = Wm::binds(&mut server);
    assert_eq!(said_x11(&next, &heard), [0, 1, 0]);
}

#[test]
fn one_turn_takes_a_bounded_number_of_clients_from_each_of_the_two_sockets() {
    let tmp = Tmp::new();
    let (_offer, gate) = tmp.offer_with_gate();
    let path = tmp.folder().join("ordinary");
    let ordinary = UnixListener::bind(&path).unwrap();
    ordinary.set_nonblocking(true).unwrap();
    let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
    let mut server = server();
    attach(&event_loop.handle(), &mut server, ordinary).unwrap();
    attach_x11(&event_loop.handle(), gate).unwrap();
    let mut looped = Looped::new(event_loop.handle(), server);
    let waiting: Vec<_> = (0..=ACCEPTS)
        .map(|_| UnixStream::connect(&path).unwrap())
        .collect();
    let _more: Vec<_> = waiting
        .iter()
        .map(|_| tmp.through_the_gate().unwrap())
        .collect();
    let mut turn = || {
        event_loop
            .dispatch(Some(Duration::from_secs(5)), &mut looped)
            .unwrap();
        looped.server.as_ref().unwrap().clients()
    };
    assert_eq!(turn(), 2 * ACCEPTS);
    assert_eq!(turn(), 2 * waiting.len());
}

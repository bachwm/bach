use std::cell::RefCell;
use std::collections::VecDeque;
use std::os::fd::BorrowedFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_config::login::OWN_LOGIN;
use bach_config::{Command, OWN_LOCK};
use bach_model::{Keeping, Run, TAKE_CONTROL_MS, Time};
use rustix::net::{SendFlags, send};

use super::life::{Life, Programs};
use super::lifecycle::server;
use super::managers::{MANAGE_DIRTY, MANAGE_FINISH, RENDER_FINISH, Wm, ended_after};
use super::wire::{Wire, bind, error, globals, hears_all, words};
use super::x11::Offer;
use super::*;
use crate::listener;
use crate::starter::{Ending as Exit, GUARD, HandedAs, Heard as Told, Helper, Own, Trouble};

const CTRL: u32 = 29;
const ALT: u32 = 56;
const SHIFT: u32 = 42;
const ENTER: u32 = 28;
const R: u32 = 19;
const STOP: u32 = 0;
const DESTROY: u32 = 1;
const FINISHED: u32 = 1;
const FIRST_LOOK: u64 = 1_000_000;

pub(super) struct Started {
    pub(super) program: String,
    pub(super) args: Vec<String>,
    pub(super) env: Vec<(String, String)>,
    pub(super) without: Vec<String>,
    pub(super) handed: Option<(HandedAs, UnixStream)>,
    ended_before: usize,
    pub(super) bound: bool,
    pub(super) own: Option<Own>,
}

#[derive(Default)]
pub(super) struct Seen {
    pub(super) started: Vec<Started>,
    pub(super) ended: Vec<u64>,
    pub(super) killed: Vec<u64>,
    told: VecDeque<Told>,
    pub(super) refuse: bool,
    pub(super) gone: bool,
    pub(super) looks: VecDeque<(u64, UnixStream)>,
    pub(super) looks_wait: bool,
    pub(super) look_says: Option<String>,
    looked: u64,
    pub(super) busy_ends: usize,
    pub(super) busy_starts: usize,
}

impl Seen {
    fn refuses(&mut self) -> Option<Trouble> {
        if self.gone {
            return Some(Trouble::Gone);
        }
        if self.refuse {
            return Some(Trouble::Refused("not now".to_string()));
        }
        if self.busy_starts > 0 {
            self.busy_starts -= 1;
            return Some(Trouble::Busy);
        }
        None
    }

    fn is_asked_to_look(&mut self, line: BorrowedFd<'_>) -> Result<u64, Trouble> {
        if let Some(trouble) = self.refuses() {
            return Err(trouble);
        }
        let id = FIRST_LOOK + self.looked;
        self.looked += 1;
        let line = UnixStream::from(line.try_clone_to_owned().unwrap());
        self.looks.push_back((id, line));
        Ok(id)
    }
}

#[derive(Clone, Default)]
pub(super) struct Fake(pub(super) Rc<RefCell<Seen>>);

impl Fake {
    pub(super) fn a_look_is_answered(&self) -> bool {
        let mut seen = self.0.borrow_mut();
        let look = Some(()).filter(|()| !seen.looks_wait);
        let Some((id, line)) = look.and_then(|()| seen.looks.pop_front()) else {
            return false;
        };
        let says = seen.look_says.clone();
        let says = says.unwrap_or_else(|| "password\nready".to_string());
        for word in says.split('\n') {
            send(&line, word.as_bytes(), SendFlags::NOSIGNAL).unwrap();
        }
        let how = Exit::Code(0);
        seen.told.push_back(Told::Started { id, pid: 5 });
        seen.told.push_back(Told::Ended { id, how });
        true
    }

    pub(super) fn handed(&self, index: usize) -> UnixStream {
        let seen = self.0.borrow();
        let (name, stream) = seen.started[index].handed.as_ref().unwrap();
        assert_eq!(*name, HandedAs::Variable("WAYLAND_SOCKET".to_string()));
        stream.try_clone().unwrap()
    }

    pub(super) fn forgets(&self) {
        let mut seen = self.0.borrow_mut();
        seen.started.clear();
        seen.ended.clear();
    }

    pub(super) fn tells(&self, told: Told) {
        self.0.borrow_mut().told.push_back(told);
    }
}

impl Programs for Fake {
    fn start(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        handed: Option<(HandedAs, BorrowedFd<'_>)>,
        bound: bool,
    ) -> Result<u64, Trouble> {
        let mut seen = self.0.borrow_mut();
        if let Some(trouble) = seen.refuses() {
            return Err(trouble);
        }
        let ended_before = seen.ended.len();
        seen.started.push(Started {
            program: program.to_string(),
            args: args.iter().map(ToString::to_string).collect(),
            env: env
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            without: Vec::new(),
            handed: handed.map(|(handed_as, file)| {
                (
                    handed_as,
                    UnixStream::from(file.try_clone_to_owned().unwrap()),
                )
            }),
            ended_before,
            bound,
            own: None,
        });
        Ok(seen.started.len() as u64)
    }

    fn start_without(
        &mut self,
        program: &str,
        args: &[&str],
        env: &[(&str, &str)],
        without: &[&str],
        handed: (HandedAs, BorrowedFd<'_>),
    ) -> Result<u64, Trouble> {
        let id = self.start(program, args, env, Some(handed), true)?;
        if let Some(started) = self.0.borrow_mut().started.last_mut() {
            started.without = without.iter().map(ToString::to_string).collect();
        }
        Ok(id)
    }

    fn start_own(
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
        let id = self.start_without(name, &[], env, without, handed)?;
        if let Some(started) = self.0.borrow_mut().started.last_mut() {
            started.own = Some(own);
        }
        Ok(id)
    }

    fn start_helper(&mut self, helper: Helper, line: BorrowedFd<'_>) -> Result<u64, Trouble> {
        let (program, flag) = match helper {
            Helper::Guard => (GUARD, "--lock"),
            Helper::LoginGuard => (GUARD, "--login"),
            Helper::Look => return self.0.borrow_mut().is_asked_to_look(line),
            Helper::Listener => ("bach", listener::FLAG),
        };
        let handed = (HandedAs::Argument(flag.to_string()), line);
        self.start(program, &[], &[], Some(handed), true)
    }

    fn end(&mut self, id: u64) -> Result<(), Trouble> {
        let mut seen = self.0.borrow_mut();
        if seen.busy_ends > 0 {
            seen.busy_ends -= 1;
            return Err(Trouble::Busy);
        }
        if id < FIRST_LOOK {
            seen.ended.push(id);
        }
        Ok(())
    }

    fn kill(&mut self, id: u64) -> Result<(), Trouble> {
        self.0.borrow_mut().killed.push(id);
        Ok(())
    }

    fn heard(&mut self) -> Result<Vec<Told>, Trouble> {
        let mut seen = self.0.borrow_mut();
        if seen.gone {
            return Err(Trouble::Gone);
        }
        Ok(seen.told.drain(..).collect())
    }
}

pub(super) fn line(program: &str) -> Option<Command> {
    Some(Command {
        program: program.to_string(),
        args: vec!["--quick".to_string()],
    })
}

pub(super) struct Bench {
    pub(super) server: Server,
    pub(super) life: Life<Fake>,
    pub(super) fake: Fake,
    pub(super) at: Instant,
    said: Vec<String>,
    noted: Vec<String>,
}

impl Bench {
    fn new(command: Option<Command>, terminal: Option<Command>) -> Bench {
        Bench::offering(command, terminal, None)
    }

    pub(super) fn offering(
        command: Option<Command>,
        terminal: Option<Command>,
        x11: Option<Result<Offer, String>>,
    ) -> Bench {
        let mut server = server();
        server.keyboard(None);
        let fake = Fake::default();
        let at = Instant::now();
        let mut life = Life::new(
            Some(fake.clone()),
            command,
            terminal,
            "wayland-9".to_string(),
            at,
        );
        if let Some(offered) = x11 {
            match offered {
                Ok(offer) => life.offers_x11(Ok(offer.program), |_| Ok(offer)),
                Err(why) => life.offers_x11(Err(why), |_| unreachable!()),
            }
        }
        life.tick(&mut server, at);
        let said = life.said();
        let noted = life.noted();
        Bench {
            server,
            life,
            fake,
            at,
            said,
            noted,
        }
    }

    pub(super) fn later(&self, ms: u64) -> Instant {
        self.at + Duration::from_millis(ms)
    }

    pub(super) fn started(&self) -> usize {
        self.fake.0.borrow().started.len()
    }

    pub(super) fn ended(&self) -> Vec<u64> {
        self.fake.0.borrow().ended.clone()
    }

    fn handed(&self, index: usize) -> UnixStream {
        self.fake.handed(index)
    }

    fn connects(&mut self, index: usize) -> Wm {
        let stream = self.handed(index);
        let (mut wm, heard) = Wm::binds_on(&mut self.server, stream);
        assert_eq!(wm.says(&heard, super::managers::MANAGE_START), 1);
        wm.finish(&mut self.server, MANAGE_FINISH);
        wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&wm.wire.take()).is_none());
        wm
    }

    fn follow(&mut self, now: Instant) {
        hears_all(&mut self.server);
        self.life.follow(&mut self.server, now);
        self.said.extend(self.life.said());
        self.noted.extend(self.life.noted());
    }

    pub(super) fn tick(&mut self, now: Instant) {
        self.life.tick(&mut self.server, now);
        self.said.extend(self.life.said());
        self.noted.extend(self.life.noted());
    }

    pub(super) fn told(&mut self, told: Told, now: Instant) -> bool {
        self.fake.tells(told);
        let listening = self.life.heard(&mut self.server, now);
        self.said.extend(self.life.said());
        self.noted.extend(self.life.noted());
        listening
    }

    pub(super) fn keys(&mut self, codes: &[u32]) {
        for code in codes {
            self.server.key(*code, true);
        }
        for code in codes.iter().rev() {
            self.server.key(*code, false);
        }
    }

    pub(super) fn says(&self, part: &str) -> bool {
        self.said.iter().any(|line| line.contains(part))
    }
}

fn in_control(bench: &mut Bench) -> Wm {
    let wm = bench.connects(0);
    bench.follow(bench.at);
    assert!(matches!(bench.life.keeping(), Keeping::InControl { .. }));
    assert!(bench.life.expects_a_manager());
    wm
}

fn let_go(server: &mut Server, stream: UnixStream) -> bool {
    let mut wire = Wire {
        socket: stream,
        next: 2,
    };
    wire.socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    ended_after(&mut wire, server).1
}

#[test]
fn every_program_is_told_bach_s_control_socket_while_there_is_one() {
    let path = "/run/user/1000/bach-wayland-9.sock".to_string();
    let bench = Bench::new(line("bach-wm"), None);
    let mut life = bench.life;
    let named = |life: &Life<_>| {
        let told = life.told_by_hand();
        let found = told.into_iter().find(|(name, _)| *name == "BACH_SOCKET");
        found.map(|(_, value)| value)
    };
    assert_eq!(named(&life), None);
    life.tells_control(Some(path.clone()));
    assert_eq!(named(&life), Some(path));
    life.tells_control(None);
    assert_eq!(named(&life), None);
}

#[test]
fn the_window_manager_of_the_settings_is_started_with_its_own_connection_and_takes_control() {
    let mut bench = Bench::new(line("bach-wm"), None);
    assert_eq!(bench.started(), 1);
    {
        let seen = bench.fake.0.borrow();
        let started = &seen.started[0];
        assert_eq!(started.program, "bach-wm");
        assert_eq!(started.args, ["--quick"]);
        assert!(started.bound);
        assert_eq!(
            started.env,
            [("WAYLAND_DISPLAY".to_string(), "wayland-9".to_string())]
        );
    }
    assert!(matches!(
        bench.life.keeping(),
        Keeping::Starting {
            run: Run(1),
            since: Time(0)
        }
    ));
    let _wm = in_control(&mut bench);
    assert!(bench.says("took control"), "{:?}", bench.said);
    assert!(bench.ended().is_empty());
}

#[test]
fn no_window_manager_starts_without_a_line_and_one_starts_when_a_line_is_added() {
    let mut bench = Bench::new(None, None);
    assert_eq!(bench.started(), 0);
    assert_eq!(bench.life.due(), None);
    let now = bench.later(5);
    bench
        .life
        .configure(line("bach-wm"), None, &mut bench.server, now);
    assert_eq!(bench.started(), 1);
    let _wm = in_control(&mut bench);
    let now = bench.later(10);
    bench.life.configure(None, None, &mut bench.server, now);
    assert!(bench.ended().is_empty());
    assert!(matches!(bench.life.keeping(), Keeping::InControl { .. }));
    let now = bench.later(20);
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(1),
        },
        now,
    );
    assert_eq!(bench.started(), 1);
    assert_eq!(bench.life.keeping(), Keeping::Unconfigured);
}

#[test]
fn a_window_manager_that_takes_no_control_in_ten_seconds_is_let_go_and_started_again() {
    let mut bench = Bench::new(line("slow-wm"), None);
    let first = bench.handed(0);
    assert_eq!(bench.life.due(), Some(bench.later(TAKE_CONTROL_MS)));
    bench.tick(bench.later(TAKE_CONTROL_MS - 1));
    assert_eq!(bench.started(), 1);
    assert!(!bench.says("took no control"), "{:?}", bench.said);
    bench.tick(bench.later(TAKE_CONTROL_MS));
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.started(), 2);
    let ended_at = bench
        .noted
        .iter()
        .position(|line| line == "the window manager took no control within 10 s and is ended");
    let started_at = bench
        .noted
        .iter()
        .rposition(|line| line == "starting the window manager");
    assert!(ended_at < started_at, "{:?}", bench.noted);
    assert!(ended_at.is_some(), "{:?}", bench.noted);
    assert!(let_go(&mut bench.server, first));
    let _wm = bench.connects(1);
}

#[test]
fn a_window_manager_that_crashes_is_started_again_at_once_then_after_a_second() {
    let mut bench = Bench::new(line("crashing-wm"), None);
    let _wm = in_control(&mut bench);
    let now = bench.later(100);
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Signal(11),
        },
        now,
    );
    assert!(
        bench.says("ended: it was ended by signal 11"),
        "{:?}",
        bench.said
    );
    assert_eq!(bench.started(), 2);
    let now = bench.later(200);
    bench.told(
        Told::Ended {
            id: 2,
            how: Exit::Code(1),
        },
        now,
    );
    assert_eq!(bench.started(), 2);
    assert!(bench.says("started again in 1 s"), "{:?}", bench.said);
    assert_eq!(bench.life.due(), Some(bench.later(1_200)));
    bench.tick(bench.later(1_199));
    assert_eq!(bench.started(), 2);
    bench.tick(bench.later(1_200));
    assert_eq!(bench.started(), 3);
}

#[test]
fn a_window_manager_that_breaks_a_rule_is_ended_and_started_again() {
    let mut bench = Bench::new(line("rude-wm"), None);
    let mut wm = in_control(&mut bench);
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    bench.follow(bench.later(50));
    assert!(error(&wm.wire.take()).is_some());
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.started(), 2);
    let broke = bench
        .noted
        .iter()
        .position(|line| line.contains("broke a rule of the protocol"));
    let last = bench
        .noted
        .iter()
        .position(|line| line == "the window manager's last rounds: manage 1 0 ms, render 2 0 ms");
    let counted = bench.noted.iter().position(|line| {
        line == "window manager rounds: 1 manage, 1 render, the longest manage 1 at 0 ms"
    });
    assert!(counted.is_some() && counted < last, "{:?}", bench.noted);
    assert!(last < broke, "{:?}", bench.noted);
    assert!(!bench.says("rounds"), "{:?}", bench.said);
    let started = bench
        .noted
        .iter()
        .rposition(|line| line == "starting the window manager");
    assert!(broke.is_some() && broke < started, "{:?}", bench.noted);
}

#[test]
fn a_window_manager_that_lets_go_of_the_protocol_is_ended_and_started_again() {
    let mut bench = Bench::new(line("leaving-wm"), None);
    let mut wm = in_control(&mut bench);
    wm.wire.send(wm.manager, DESTROY, &[]);
    bench.follow(bench.later(50));
    assert!(!bench.says("broke a rule"), "{:?}", bench.said);
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.started(), 2);
    assert_ne!(bench.life.keeping(), Keeping::Stopped);
}

#[test]
fn a_window_manager_that_stops_and_exits_is_not_started_again_even_when_its_end_is_heard_first() {
    let mut bench = Bench::new(line("polite-wm"), None);
    let mut wm = in_control(&mut bench);
    wm.wire.send(wm.manager, STOP, &[]);
    let now = bench.later(50);
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(0),
        },
        now,
    );
    assert_eq!(bench.life.keeping(), Keeping::Stopped);
    assert!(!bench.life.expects_a_manager());
    assert_eq!(bench.started(), 1);
    assert!(bench.says("stopped"), "{:?}", bench.said);
    assert_eq!(bench.life.due(), None);
}

#[test]
fn the_emergency_key_ends_the_window_manager_and_opens_the_terminal_of_the_settings() {
    let terminal = Command {
        program: "my-terminal".to_string(),
        args: vec!["-e".to_string(), "htop".to_string()],
    };
    let mut bench = Bench::new(line("bach-wm"), Some(terminal));
    let _wm = in_control(&mut bench);
    let first = bench.handed(0);
    bench.keys(&[CTRL, ALT, SHIFT, ENTER]);
    bench.follow(bench.later(10));
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.life.keeping(), Keeping::Dropped);
    assert_eq!(bench.started(), 2);
    {
        let seen = bench.fake.0.borrow();
        let opened = &seen.started[1];
        assert_eq!(opened.program, "my-terminal");
        assert_eq!(opened.args, ["-e", "htop"]);
        assert!(!opened.bound);
        assert_eq!(
            opened.env,
            [("WAYLAND_DISPLAY".to_string(), "wayland-9".to_string())]
        );
        assert!(opened.handed.is_none());
    }
    assert!(let_go(&mut bench.server, first));
    bench.tick(bench.later(60_000));
    assert_eq!(bench.started(), 2);
    bench.keys(&[CTRL, ALT, SHIFT, R]);
    bench.follow(bench.later(60_001));
    assert_eq!(bench.started(), 3);
    assert_eq!(bench.fake.0.borrow().started[2].program, "bach-wm");
}

#[test]
fn without_a_terminal_line_the_emergency_key_tries_each_known_terminal_in_turn() {
    let mut bench = Bench::new(None, None);
    bench.keys(&[CTRL, ALT, SHIFT, ENTER]);
    bench.follow(bench.later(10));
    for (at, name) in ["foot", "kitty", "alacritty", "xterm"].iter().enumerate() {
        assert_eq!(bench.started(), at + 1);
        {
            let seen = bench.fake.0.borrow();
            let opened = &seen.started[at];
            assert_eq!(opened.program, *name);
            assert!(opened.args.is_empty());
            assert!(opened.handed.is_none());
        }
        bench.told(
            Told::Failed {
                id: at as u64 + 1,
                why: "Permission denied".to_string(),
            },
            bench.later(20),
        );
    }
    assert_eq!(bench.started(), 4);
    assert!(
        bench.says("no emergency terminal: foot, kitty, alacritty and xterm could not start (the last: Permission denied)"),
        "{:?}",
        bench.said
    );
    assert!(
        bench
            .noted
            .iter()
            .any(|line| line == "no emergency terminal: none of the known terminals could start"),
        "{:?}",
        bench.noted
    );
    for line in &bench.noted {
        for name in ["foot", "kitty", "alacritty", "xterm", "Permission"] {
            assert!(!line.contains(name), "{line}");
        }
    }

    let mut found = Bench::new(None, None);
    found.keys(&[CTRL, ALT, SHIFT, ENTER]);
    found.follow(found.later(10));
    found.told(
        Told::Failed {
            id: 1,
            why: "No such file".to_string(),
        },
        found.later(20),
    );
    found.told(Told::Started { id: 2, pid: 77 }, found.later(30));
    found.told(
        Told::Ended {
            id: 2,
            how: Exit::Code(0),
        },
        found.later(40),
    );
    assert_eq!(found.started(), 2);
    assert!(!found.says("no emergency terminal"), "{:?}", found.said);
}

#[test]
fn the_power_button_opens_the_menu_and_bach_says_when_it_cannot() {
    let mut bench = Bench::new(None, None);
    bench.life.opens_the_menu();
    {
        let seen = bench.fake.0.borrow();
        let menu = &seen.started[0];
        assert_eq!((menu.program.as_str(), menu.args.len()), ("bach-logout", 0));
        assert!(!menu.bound && menu.handed.is_none());
    }
    let why = "No such file".to_string();
    bench.told(Told::Failed { id: 1, why }, bench.later(10));
    let cannot = "the menu of the power button cannot open";
    assert_eq!(bench.said, [format!("{cannot}: No such file")]);
    assert_eq!(bench.noted, [cannot]);
    bench.fake.0.borrow_mut().refuse = true;
    bench.life.opens_the_menu();
    bench.follow(bench.later(20));
    assert!(
        bench.says(&format!("{cannot}: the starter refused it (not now)")),
        "{:?}",
        bench.said
    );
}

#[test]
fn an_end_the_busy_starter_refuses_is_asked_again_before_anything_new_starts() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    bench.fake.0.borrow_mut().busy_ends = 1;
    bench.keys(&[CTRL, ALT, SHIFT, ENTER]);
    bench.follow(bench.later(10));
    assert!(bench.ended().is_empty());
    assert!(bench.says("the starter is busy"), "{:?}", bench.said);
    assert_eq!(bench.life.due(), Some(bench.later(110)));
    bench.tick(bench.later(110));
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.life.due(), None);

    let mut rude = Bench::new(line("rude-wm"), None);
    let mut wm = in_control(&mut rude);
    rude.fake.0.borrow_mut().busy_ends = 1;
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    rude.follow(rude.later(50));
    assert_eq!(rude.ended(), [1]);
    assert_eq!(rude.started(), 2);
    assert_eq!(rude.fake.0.borrow().started[1].ended_before, 1);

    let mut stuck = Bench::new(line("rude-wm"), None);
    let mut wm = in_control(&mut stuck);
    stuck.fake.0.borrow_mut().busy_ends = 2;
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    stuck.follow(stuck.later(50));
    assert_eq!(stuck.started(), 1);
    assert!(stuck.says("still busy ending"), "{:?}", stuck.said);
    while stuck.started() == 1 {
        let due = stuck.life.due().unwrap();
        stuck.tick(due);
    }
    assert_eq!(stuck.ended(), [1]);
    assert_eq!(stuck.fake.0.borrow().started[1].ended_before, 1);
}

#[test]
fn a_stop_behind_more_than_one_read_is_still_heard_when_the_end_comes_first() {
    let mut bench = Bench::new(line("chatty-wm"), None);
    let mut wm = in_control(&mut bench);
    let mut bytes = Vec::new();
    for opcode in std::iter::repeat_n(MANAGE_DIRTY, 900).chain([STOP]) {
        bytes.extend(wm.manager.to_ne_bytes());
        bytes.extend((8 << 16 | opcode).to_ne_bytes());
    }
    std::io::Write::write_all(&mut wm.wire.socket, &bytes).unwrap();
    wm.wire.socket.shutdown(std::net::Shutdown::Write).unwrap();
    let now = bench.later(50);
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(0),
        },
        now,
    );
    assert_eq!(bench.life.keeping(), Keeping::Stopped);
    assert_eq!(bench.started(), 1);
}

#[test]
fn the_restart_key_ends_the_window_manager_and_starts_it_anew_with_a_fresh_count() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let now = bench.later(10);
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(1),
        },
        now,
    );
    assert_eq!(bench.started(), 2);
    bench.keys(&[CTRL, ALT, SHIFT, R]);
    bench.follow(bench.later(20));
    assert_eq!(bench.ended(), [1, 2]);
    assert_eq!(bench.started(), 3);
    let now = bench.later(30);
    bench.told(
        Told::Ended {
            id: 3,
            how: Exit::Code(1),
        },
        now,
    );
    assert_eq!(bench.started(), 4);
}

#[test]
fn a_window_manager_the_starter_cannot_start_counts_as_a_failure() {
    let mut bench = Bench::new(line("missing-wm"), None);
    let now = bench.later(5);
    bench.told(
        Told::Failed {
            id: 1,
            why: "No such file".to_string(),
        },
        now,
    );
    assert!(
        bench.says("could not start: No such file"),
        "{:?}",
        bench.said
    );
    assert_eq!(bench.started(), 2);

    let mut refused = Bench::new(None, None);
    refused.fake.0.borrow_mut().refuse = true;
    let now = refused.later(1);
    refused
        .life
        .configure(line("bach-wm"), None, &mut refused.server, now);
    hears_all(&mut refused.server);
    assert_eq!(refused.server.clients(), 0);
    assert!(matches!(
        refused.life.keeping(),
        Keeping::Waiting { at: Time(1_001) }
    ));
}

#[test]
fn a_starter_that_is_gone_is_no_longer_heard_and_its_window_manager_counts_as_ended() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let first = bench.handed(0);
    bench.fake.0.borrow_mut().gone = true;
    let now = bench.later(10);
    assert!(!bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(0)
        },
        now
    ));
    assert!(bench.says("the starter is gone"), "{:?}", bench.said);
    assert!(
        bench.life.keeping()
            != Keeping::InControl {
                run: Run(1),
                since: Time(0)
            }
    );
    assert!(!bench.life.heard(&mut bench.server, now));
    assert!(let_go(&mut bench.server, first));
}

#[test]
fn stopping_ends_the_window_manager_and_hands_back_the_starter() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let first = bench.handed(0);
    assert!(bench.life.stop(&mut bench.server).is_some());
    assert_eq!(bench.ended(), [1]);
    assert!(
        bench.life.noted().contains(
            &"the window manager's last rounds: manage 1 0 ms, render 2 0 ms".to_string()
        )
    );
    assert!(let_go(&mut bench.server, first));
}

#[test]
fn the_status_tells_the_state_the_program_its_process_and_the_failures() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let status = bench.life.status(bench.later(5));
    assert_eq!(status.state, crate::control::WmState::Starting);
    assert_eq!(status.program.as_deref(), Some("bach-wm --quick"));
    assert_eq!(status.process, None);
    assert!(status.starter);
    let _wm = in_control(&mut bench);
    bench.told(Told::Started { id: 1, pid: 4242 }, bench.later(6));
    let status = bench.life.status(bench.later(3_000));
    assert_eq!(
        status.state,
        crate::control::WmState::InControl { for_ms: 3_000 }
    );
    assert_eq!(status.process, Some(4242));
    bench.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(1),
        },
        bench.later(3_100),
    );
    bench.told(
        Told::Ended {
            id: 2,
            how: Exit::Code(1),
        },
        bench.later(3_200),
    );
    let status = bench.life.status(bench.later(3_700));
    assert_eq!(
        status.state,
        crate::control::WmState::Waiting { in_ms: 500 }
    );
    assert_eq!(status.failures, 2);
    assert_eq!(status.process, None);
}

#[test]
fn a_first_round_at_the_deadline_is_recorded_only_as_the_timeout() {
    let mut bench = Bench::new(line("slow-wm"), None);
    let _wm = bench.connects(0);
    bench.follow(bench.later(TAKE_CONTROL_MS));
    bench.tick(bench.later(TAKE_CONTROL_MS));
    assert!(!bench.says("took control"), "{:?}", bench.said);
    assert!(
        bench.says("took no control within 10 s"),
        "{:?}",
        bench.said
    );
    assert_eq!(bench.ended(), [1]);
}

#[test]
fn the_time_in_control_counts_from_the_first_finished_round_not_from_the_start() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = bench.connects(0);
    bench.follow(bench.later(8_000));
    assert!(matches!(
        bench.life.keeping(),
        Keeping::InControl { since: Time(0), .. }
    ));
    let status = bench.life.status(bench.later(10_000));
    assert_eq!(
        status.state,
        crate::control::WmState::InControl { for_ms: 2_000 }
    );
}

#[test]
fn the_status_shows_the_running_command_and_a_changed_line_as_the_next_start() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let changed = Command {
        program: "other wm".to_string(),
        args: vec!["--name=a\nb".to_string(), String::new(), "-q".to_string()],
    };
    let now = bench.later(10);
    bench
        .life
        .configure(Some(changed), None, &mut bench.server, now);
    assert_eq!(bench.started(), 1);
    let status = bench.life.status(bench.later(20));
    assert_eq!(status.program.as_deref(), Some("bach-wm --quick"));
    assert_eq!(
        status.next.as_deref(),
        Some("\"other wm\" \"--name=a\\nb\" \"\" -q")
    );
    let shown = status.shown();
    assert!(shown.contains("next start: \"other wm\""), "{shown}");

    let long = Command {
        program: "wm".to_string(),
        args: vec!["é".repeat(3_000)],
    };
    let big = Bench::new(Some(long), None);
    let status = big.life.status(big.later(5));
    let program = status.program.unwrap();
    assert!(
        program.len() <= bach_config::SHOWN_MOST + " …".len(),
        "{}",
        program.len()
    );
    assert!(program.ends_with(" …"), "{program}");
    assert_eq!(status.next, None);
}

#[test]
fn bachctl_wm_restart_starts_the_window_manager_anew_and_says_so() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let now = bench.later(10);
    let answer = bench.life.restart_asked(&mut bench.server, now);
    assert_eq!(
        answer,
        "the running window manager is ended and a new one is started\nend of answer\n"
    );
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.started(), 2);
    let noted = bench.life.noted();
    let last = noted
        .iter()
        .position(|line| line == "the window manager's last rounds: manage 1 0 ms, render 2 0 ms");
    let started = noted
        .iter()
        .rposition(|line| line == "starting the window manager");
    assert!(last.is_some() && last < started, "{noted:?}");

    bench.fake.0.borrow_mut().refuse = true;
    let now = bench.later(20);
    let answer = bench.life.restart_asked(&mut bench.server, now);
    assert!(
        answer.starts_with(
            "refused: the running window manager is ended, but a new one could not be started:"
        ),
        "{answer}"
    );
    assert!(answer.contains("not now"), "{answer}");
    assert_eq!(bench.ended(), [1, 2]);

    let mut gone = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut gone);
    gone.fake.0.borrow_mut().gone = true;
    let now = gone.later(10);
    gone.told(
        Told::Ended {
            id: 1,
            how: Exit::Code(0),
        },
        now,
    );
    let now = gone.later(20);
    let answer = gone.life.restart_asked(&mut gone.server, now);
    assert_eq!(
        answer,
        "refused: the window manager could not be started: the starter is not running\nend of answer\n"
    );

    let mut none = Bench::new(None, None);
    let now = none.later(10);
    let answer = none.life.restart_asked(&mut none.server, now);
    assert!(answer.contains("nothing to start"), "{answer}");
    assert_eq!(none.started(), 0);
}

#[test]
fn what_goes_to_the_black_box_never_names_the_programs() {
    let terminal = Command {
        program: "/home/someone/bin/secret-term".to_string(),
        args: vec!["--token=abc".to_string()],
    };
    let mut bench = Bench::new(
        Some(Command {
            program: "/home/someone/bin/secret-wm".to_string(),
            args: vec!["--token=abc".to_string()],
        }),
        Some(terminal),
    );
    let _wm = in_control(&mut bench);
    bench.keys(&[CTRL, ALT, SHIFT, ENTER]);
    bench.follow(bench.later(10));
    bench.told(
        Told::Failed {
            id: 2,
            why: "/home/someone/bin/secret-term: No such file".to_string(),
        },
        bench.later(20),
    );
    assert!(bench.says("secret-wm"), "{:?}", bench.said);
    assert!(bench.says("secret-term"), "{:?}", bench.said);
    assert!(
        bench
            .noted
            .iter()
            .any(|line| line.contains("starting the window manager"))
    );
    assert!(
        bench
            .noted
            .iter()
            .any(|line| line.contains("emergency terminal could not start"))
    );
    for line in &bench.noted {
        assert!(!line.contains("secret"), "{line}");
        assert!(!line.contains("someone"), "{line}");
        assert!(!line.contains("token"), "{line}");
    }
}

impl Bench {
    fn take(&mut self, now: Instant) -> UnixStream {
        let handed = self.life.take_asked(&mut self.server, now).unwrap();
        self.said.extend(self.life.said());
        self.noted.extend(self.life.noted());
        UnixStream::from(handed)
    }

    fn takes_control(&mut self, stream: UnixStream, now: Instant) -> Wm {
        let (mut wm, heard) = Wm::binds_on(&mut self.server, stream);
        assert_eq!(wm.says(&heard, super::managers::MANAGE_START), 1);
        wm.finish(&mut self.server, MANAGE_FINISH);
        wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&wm.wire.take()).is_none());
        self.follow(now);
        wm
    }
}

#[test]
fn a_window_manager_taken_by_hand_replaces_the_running_one_and_the_configured_one_returns_when_it_ends()
 {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let stream = bench.take(bench.later(10));
    assert_eq!(bench.ended(), [1]);
    assert_eq!(bench.life.keeping(), Keeping::Taken);
    assert!(!bench.server.wm.in_control());
    let wm = bench.takes_control(stream, bench.later(20));
    assert!(bench.server.wm.in_control());
    assert!(bench.says("taken by hand took control"), "{:?}", bench.said);
    assert_eq!(bench.started(), 1);
    drop(wm);
    bench.follow(bench.later(30));
    assert_eq!(bench.started(), 2);
    assert!(matches!(bench.life.keeping(), Keeping::Starting { .. }));
    let _again = bench.connects(1);
    bench.follow(bench.later(40));
    assert!(matches!(bench.life.keeping(), Keeping::InControl { .. }));
}

#[test]
fn a_window_manager_taken_by_hand_that_stops_hands_back_to_the_configured_one() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let stream = bench.take(bench.later(10));
    assert_eq!(bench.ended(), [1]);
    let mut wm = bench.takes_control(stream, bench.later(20));
    let registry = wm.wire.id();
    wm.wire.send(1, 1, &words(&[registry]));
    let found = globals(&wm.wire.read(&mut bench.server), registry);
    let (name, _) = found
        .into_iter()
        .find(|(_, interface)| interface == "bach_wm_v1")
        .unwrap();
    wm.wire.send(wm.manager, STOP, &[]);
    let heard = wm.heard(&mut bench.server);
    assert_eq!(wm.says(&heard, FINISHED), 1);
    bench.follow(bench.later(30));
    assert_eq!(bench.started(), 2);
    let again = wm.wire.id();
    wm.wire
        .send(registry, 0, &bind(name, "bach_wm_v1", 1, again));
    hears_all(&mut bench.server);
    let _configured = bench.connects(1);
    bench.follow(bench.later(40));
    assert!(matches!(bench.life.keeping(), Keeping::InControl { .. }));
}

#[test]
fn a_window_manager_taken_by_hand_that_stops_and_binds_at_once_cannot_keep_control() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let stream = bench.take(bench.later(10));
    let mut wm = bench.takes_control(stream, bench.later(20));
    let registry = wm.wire.id();
    wm.wire.send(1, 1, &words(&[registry]));
    let found = globals(&wm.wire.read(&mut bench.server), registry);
    let (name, _) = found
        .into_iter()
        .find(|(_, interface)| interface == "bach_wm_v1")
        .unwrap();
    wm.wire.send(wm.manager, STOP, &[]);
    let again = wm.wire.id();
    wm.wire
        .send(registry, 0, &bind(name, "bach_wm_v1", 1, again));
    hears_all(&mut bench.server);
    bench.follow(bench.later(30));
    assert!(!bench.server.wm.in_control());
    assert_eq!(bench.started(), 2);
    let _configured = bench.connects(1);
    bench.follow(bench.later(40));
    assert!(matches!(bench.life.keeping(), Keeping::InControl { .. }));
}

#[test]
fn a_refused_take_leaves_the_running_window_manager_and_its_deadline_alone() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let due = bench.life.due();
    let mut kept = Vec::new();
    while bench.server.clients() < CLIENTS {
        let (ours, theirs) = UnixStream::pair().unwrap();
        bench.server.welcome(ours).unwrap();
        kept.push(theirs);
    }
    let now = bench.later(10);
    assert!(bench.life.take_asked(&mut bench.server, now).is_err());
    bench.said.extend(bench.life.said());
    assert!(
        bench.says("`bachctl wm take` is refused"),
        "{:?}",
        bench.said
    );
    assert!(bench.ended().is_empty());
    assert_eq!(bench.started(), 1);
    assert!(matches!(bench.life.keeping(), Keeping::Starting { .. }));
    assert_eq!(bench.life.due(), due);
    assert_eq!(
        bench.life.status(now).state,
        crate::control::WmState::Starting
    );
}

#[test]
fn a_restart_with_no_window_manager_configured_says_the_one_taken_by_hand_ended() {
    let mut bench = Bench::new(None, None);
    let stream = bench.take(bench.later(10));
    let wm = bench.takes_control(stream, bench.later(20));
    let now = bench.later(30);
    let answer = bench.life.restart_asked(&mut bench.server, now);
    assert!(answer.contains("the window manager is ended"), "{answer}");
    assert!(let_go(
        &mut bench.server,
        wm.wire.socket.try_clone().unwrap()
    ));
}

#[test]
fn a_window_manager_taken_by_hand_that_breaks_a_rule_leaves_safe_mode_in_control_until_a_restart() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let stream = bench.take(bench.later(10));
    let mut wm = bench.takes_control(stream, bench.later(20));
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    bench.follow(bench.later(30));
    assert!(error(&wm.wire.take()).is_some());
    assert!(bench.says("taken by hand broke a rule"), "{:?}", bench.said);
    assert_eq!(bench.life.keeping(), Keeping::Dropped);
    assert_eq!(
        bench.life.status(bench.later(30)).state,
        crate::control::WmState::TakenFailed
    );
    assert_eq!(bench.started(), 1);
    drop(wm);
    bench.follow(bench.later(40));
    bench.tick(bench.later(60_000));
    assert_eq!(bench.started(), 1);
    assert_eq!(bench.life.due(), None);
    bench.keys(&[CTRL, ALT, SHIFT, R]);
    bench.follow(bench.later(60_010));
    assert_eq!(bench.started(), 2);
}

#[test]
fn a_program_taken_by_hand_that_never_takes_control_leaves_safe_mode_in_control() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let _wm = in_control(&mut bench);
    let stream = bench.take(bench.later(10));
    drop(stream);
    bench.follow(bench.later(20));
    assert_eq!(bench.life.keeping(), Keeping::Dropped);
    assert!(bench.says("taken by hand ended"), "{:?}", bench.said);
    bench.tick(bench.later(60_000));
    assert_eq!(bench.started(), 1);
}

#[test]
fn a_restart_or_a_second_take_lets_go_of_the_window_manager_taken_by_hand() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let stream = bench.take(bench.later(10));
    let mut first = bench.takes_control(stream, bench.later(20));
    let stream = bench.take(bench.later(30));
    assert!(let_go(
        &mut bench.server,
        first.wire.socket.try_clone().unwrap()
    ));
    let let_go_lines = |lines: &[String]| {
        lines
            .iter()
            .filter(|line| line.contains("taken by hand is let go"))
            .count()
    };
    assert_eq!(let_go_lines(&bench.said), 1, "{:?}", bench.said);
    assert_eq!(let_go_lines(&bench.noted), 1, "{:?}", bench.noted);
    assert_eq!(bench.life.keeping(), Keeping::Taken);
    let second = bench.takes_control(stream, bench.later(40));
    assert!(bench.server.wm.in_control());
    assert_eq!(bench.started(), 1);
    let now = bench.later(50);
    let answer = bench.life.restart_asked(&mut bench.server, now);
    bench.follow(bench.later(50));
    assert!(answer.contains("started"), "{answer}");
    assert!(let_go(
        &mut bench.server,
        second.wire.socket.try_clone().unwrap()
    ));
    assert!(bench.says("taken by hand is let go"), "{:?}", bench.said);
    assert_eq!(bench.started(), 2);
    let _ = first.wire.take();
}

#[test]
fn the_emergency_key_lets_go_of_the_window_manager_taken_by_hand() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let stream = bench.take(bench.later(10));
    let wm = bench.takes_control(stream, bench.later(20));
    bench.keys(&[CTRL, ALT, SHIFT, ENTER]);
    bench.follow(bench.later(30));
    assert!(let_go(
        &mut bench.server,
        wm.wire.socket.try_clone().unwrap()
    ));
    assert_eq!(bench.life.keeping(), Keeping::Dropped);
    assert_eq!(
        bench.life.status(bench.later(30)).state,
        crate::control::WmState::Dropped
    );
    assert_eq!(bench.started(), 2);
    assert_eq!(bench.fake.0.borrow().started[1].program, "foot");
    bench.follow(bench.later(40));
    assert_eq!(bench.started(), 2);
}

#[test]
fn a_window_manager_taken_by_hand_is_told_in_the_status_and_never_named_in_the_black_box() {
    let mut bench = Bench::new(line("bach-wm"), None);
    let stream = bench.take(bench.later(10));
    let _wm = bench.takes_control(stream, bench.later(20));
    let status = bench.life.status(bench.later(30)).shown();
    assert!(status.contains("taken over by hand"), "{status}");
    assert!(
        bench
            .noted
            .iter()
            .any(|line| line.contains("hands the window manager's connection"))
    );
}

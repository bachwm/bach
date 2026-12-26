use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use bach_logout::act::Act;
use bach_logout::{Session, World};

use super::hands::{Hand, LEFT, MOUSE};
use super::lifecycle::server;
use super::lock_screen::{Runs, until};
use super::locking::lit;
use super::paneled::placed;
use super::screenshots::captures;
use super::toplevels::Win;
use super::wire::hears_all;
use super::*;
use crate::control::leaving::{answered, asked};

const ESCAPE: u32 = 1;
const TAB: u32 = 15;
const KEY_R: u32 = 19;
const ENTER: u32 = 28;
const KEY_K: u32 = 37;
const KEY_L: u32 = 38;
const RIGHT: u32 = 106;
const CLOSE: u32 = 1;
const MENU: i32 = 1000;
const CARD: i32 = 660;

struct Stage {
    server: Server,
    app: Option<(Hand, Win)>,
    bach: UnixListener,
    line: Option<BufReader<UnixStream>>,
    ran: Receiver<Act>,
    runs: Option<Runs>,
    ended: bool,
    socket: PathBuf,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

impl Stage {
    fn new(others: &[&str]) -> Self {
        let others: Vec<String> = others.iter().map(|name| (*name).to_owned()).collect();
        Self::with(move || others.clone())
    }

    fn with(others: impl Fn() -> Vec<String> + Send + Sync + 'static) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-logouts-{}-{number}", std::process::id());
        let socket = std::env::temp_dir().join(name);
        let bach = UnixListener::bind(&socket).unwrap();
        bach.set_nonblocking(true).unwrap();
        let mut server = server();
        server.offers_capture();
        server.keyboard(None);
        server.screens_and_outputs(Some(&[lit().spot()]), Some(&[lit()]));
        let mut app = Hand::new(&mut server, "logouts-app");
        let win = app.shows(&mut server, 400, 300);
        let (ours, theirs) = UnixStream::pair().unwrap();
        server.welcome(ours).unwrap();
        let (tells, ran) = channel();
        let path = socket.clone();
        let runs = thread::spawn(move || {
            let world = World {
                session: Box::new(move || Session::reached(&path)),
                others: Arc::new(others),
                runs: Box::new(move |act| tells.send(act).map_err(|error| error.to_string())),
            };
            bach_logout::serves(theirs, &|_| None, &world)
        });
        let mut stage = Self {
            server,
            app: Some((app, win)),
            bach,
            line: None,
            ran,
            runs: Some(runs),
            ended: false,
            socket,
        };
        stage.until("the menu is there", |stage| stage.shows(MENU));
        stage
    }

    fn goes_on(&mut self) {
        hears_all(&mut self.server);
        captures(&mut self.server, &lit());
        self.server.tick();
        self.server.flush().unwrap();
        if let Ok((line, _)) = self.bach.accept() {
            line.set_read_timeout(Some(Duration::from_millis(1)))
                .unwrap();
            self.line = Some(BufReader::new(line));
        }
        let mut said = String::new();
        let Some(line) = &mut self.line else { return };
        if line.read_line(&mut said).unwrap_or(0) == 0 {
            return;
        }
        let answer = match asked(said.trim_end().as_bytes()) {
            None => "{\"bach-control\":1,\"speaks\":[1]}\n".to_owned(),
            Some(asked) => {
                let there = self.server.told_to_leave(asked);
                let (answer, ends) = answered(asked, &there);
                self.ended |= ends;
                answer
            }
        };
        line.get_mut().write_all(answer.as_bytes()).unwrap();
    }

    fn until(&mut self, what: &str, mut holds: impl FnMut(&mut Self) -> bool) {
        until(what, || {
            self.goes_on();
            holds(self).then_some(())
        });
    }

    fn shows(&self, width: i32) -> bool {
        let there = placed(&self.server, lit().spot());
        there
            .iter()
            .any(|(_, _, (wide, _))| wide.round() as i32 == width)
    }

    fn presses(&mut self, key: u32) {
        self.server.key(key, true);
        self.server.key(key, false);
    }

    fn clicks(&mut self, (x, y): (f64, f64)) {
        self.server.pointer_to(x, y);
        self.goes_on();
        self.server.button(MOUSE, LEFT, true);
        self.server.button(MOUSE, LEFT, false);
    }

    fn finishes(mut self) -> (Vec<Act>, bool) {
        let runs = self.runs.take().unwrap();
        self.until("it is over", |_| runs.is_finished());
        assert_eq!(runs.join().unwrap(), Ok(()));
        self.goes_on();
        assert!(!self.shows(MENU) && !self.shows(CARD));
        (self.ran.try_iter().collect(), self.ended)
    }
}

#[test]
fn logging_out_waits_for_the_last_window_and_says_so() {
    let mut stage = Stage::new(&[]);
    stage.presses(KEY_L);
    stage.until("the window is named", |stage| stage.shows(CARD));
    assert!(!stage.shows(MENU));
    let (mut app, win) = stage.app.take().unwrap();
    let heard = app.heard(&mut stage.server);
    let closes = heard
        .iter()
        .filter(|(from, opcode, _)| *from == win.top && *opcode == CLOSE);
    assert_eq!(closes.count(), 1);
    assert!(!stage.ended);
    drop(app);
    assert_eq!(stage.finishes(), (vec![], true));
}

#[test]
fn the_waiting_card_calls_the_logout_off_with_a_click() {
    let mut stage = Stage::new(&[]);
    stage.presses(KEY_L);
    stage.until("the window is named", |stage| stage.shows(CARD));
    let screen = lit();
    let middle = f64::from(screen.size.width) / 2.0;
    let bottom = f64::from(screen.size.height);
    let stay = (
        middle + 580.0 / 2.0 - 26.0 - 20.0,
        bottom - 40.0 - 26.0 - 23.0,
    );
    stage.clicks(stay);
    assert_eq!(stage.finishes(), (vec![], false));
}

#[test]
fn a_restart_warns_of_somebody_else_and_closes_the_apps_first() {
    let mut stage = Stage::new(&["kid"]);
    let middle = lit().size;
    let middle = (middle.width / 2, middle.height / 2);
    stage.server.pointer_to(middle.0.into(), middle.1.into());
    stage.presses(KEY_R);
    stage.until("the warning is there", |stage| stage.shows(CARD));
    stage.presses(ENTER);
    stage.until("the menu is back", |stage| stage.shows(MENU));
    stage.presses(ENTER);
    stage.until("the warning is there again", |stage| stage.shows(CARD));
    stage.presses(TAB);
    stage.presses(ENTER);
    stage.until("the warning is gone", |stage| !stage.shows(CARD));
    assert!(stage.ran.try_recv().is_err());
    stage.app = None;
    assert_eq!(stage.finishes(), (vec![Act::Restart], false));
}

#[test]
fn lock_and_sleep_leave_the_apps_alone_and_escape_does_nothing() {
    for (keys, ran) in [
        (&[KEY_K][..], vec![Act::Lock]),
        (&[RIGHT, RIGHT, ENTER], vec![Act::Sleep]),
        (&[ESCAPE], vec![]),
    ] {
        let mut stage = Stage::new(&["kid"]);
        for key in keys {
            stage.presses(*key);
        }
        assert_eq!(stage.finishes(), (ran, false));
    }
}

#[test]
fn a_click_between_the_buttons_closes_the_menu() {
    let mut stage = Stage::new(&[]);
    let size = lit().size;
    let left = (f64::from(size.width) - f64::from(MENU)) / 2.0;
    let gap = left + 40.0 + 168.0 + 10.0;
    stage.clicks((gap, f64::from(size.height) / 2.0));
    assert_eq!(stage.finishes(), (vec![], false));
}

#[test]
fn another_choice_counts_while_nobody_knows_yet_who_else_is_logged_in() {
    for (key, ran) in [(ESCAPE, vec![]), (KEY_K, vec![Act::Lock])] {
        let (looks, looked) = channel();
        let mut stage = Stage::with(move || {
            looks.send(()).unwrap();
            thread::sleep(Duration::from_secs(60));
            Vec::new()
        });
        assert!(looked.try_recv().is_err());
        stage.presses(KEY_R);
        stage.until("it looks who is there", |_| looked.try_recv().is_ok());
        let began = Instant::now();
        stage.presses(key);
        assert_eq!(stage.finishes(), (ran, false));
        assert!(began.elapsed() < Duration::from_millis(1500));
    }
}

#[test]
fn the_menu_ends_when_the_monitor_of_its_warning_goes() {
    let mut stage = Stage::new(&["kid"]);
    stage.presses(KEY_R);
    stage.until("the warning is there", |stage| stage.shows(CARD));
    let other = Lit {
        place: 2,
        port: String::from("DP-2"),
        called: String::from("DEL-P2414H-2"),
        ..lit()
    };
    let server = &mut stage.server;
    server.screens_and_outputs(Some(&[other.spot()]), Some(&[other]));
    assert_eq!(stage.finishes(), (vec![], false));
}

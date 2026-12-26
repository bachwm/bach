use std::ffi::OsString;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bach_lock::look::{
    Backdrop, Faces, Field, Ink, List, Login, Painter, Picture, SHARED_BYTES, Scene, Spot, Texts,
    Tones, Typed,
};
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use rustix::io::{ioctl_fionread, write};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use smithay::backend::input::{Axis, InputTime};
use smithay::input::pointer::AxisFrame;

use super::Server;
use super::guards::End;
use super::hands::{LEFT, MOUSE};
use super::lock_screen::{Runs, Wanted, code, field, seen, until};
use super::locking::{lit, locking};
use super::wire::hears_all;

const ENTER: u32 = 28;
const SHIFT: u32 = 42;
const SESSIONS: [&str; 2] = ["Bach", "Plasma (Wayland)"];
const ANOTHER: (&str, Ink) = ("Press Esc to log in with another name", Ink::Quiet);
const EMPTY: &[(&str, Ink)] = &[("Type your password", Ink::Plain), ANOTHER];
const TYPED: &[(&str, Ink)] = &[("Press Enter", Ink::Plain)];

struct Stage {
    server: Server,
    bach: End,
    guard: End,
    runs: Runs,
    said: Vec<String>,
    wire: Option<UnixStream>,
}

fn pair() -> (End, End) {
    let (flags, kind) = (SocketFlags::CLOEXEC, SocketType::SEQPACKET);
    let (ours, theirs) = socketpair(AddressFamily::UNIX, kind, flags, None).unwrap();
    (End(ours), End(theirs))
}

fn login(name: &str, chosen: usize) -> Login {
    Login {
        name: name.to_string(),
        session: format!("Session: {}", SESSIONS[chosen]),
        list: None,
        powers: ["Sleep", "Restart", "Shut down"].map(String::from),
        lit: None,
        focus: None,
    }
}

fn painter(backdrop: Backdrop) -> Painter {
    Painter::new(
        Rc::new(Faces::built_in().unwrap()),
        Rc::new(Texts::of_the_login(|_| None)),
        Rc::new(backdrop),
        (1280, 720),
        1.0,
    )
}

fn scene(login: Option<&Login>) -> Scene {
    Scene {
        clock: String::new(),
        beside: String::new(),
        date: String::new(),
        field: None,
        login: login.cloned(),
    }
}

fn lies(picture: &Picture, spot: Spot) -> (f64, f64) {
    let places = (0..720_u16).step_by(8);
    let mut places = places.flat_map(|y| (0..1280_u16).step_by(8).map(move |x| (x, y)));
    let is_there = |&(x, y): &(u16, u16)| picture.spot(x.into(), y.into()) == Some(spot);
    let (x, y) = places.find(is_there).unwrap();
    (x.into(), y.into())
}

impl Stage {
    fn before_the_start() -> Self {
        let mut server = locking();
        server.keyboard(None);
        let ((bach, its), (guard, _)) = (pair(), pair());
        let runs = thread::spawn(move || {
            bach_lock::serves_a_login(its.0, |name| {
                (name == "LANG").then(|| OsString::from("C.UTF-8"))
            })
        });
        let (said, _) = until("the program says what it speaks", || bach.hears());
        assert_eq!(said, "login 1");
        Self {
            server,
            bach,
            guard,
            runs,
            said: Vec::new(),
            wire: None,
        }
    }

    fn starts(&mut self, words: &[&str]) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.wire = Some(ours.try_clone().unwrap());
        self.server.welcome(ours).unwrap();
        let (guard, its) = pair();
        self.guard = guard;
        for word in words {
            self.guard.says(word);
        }
        self.bach.hands("start", &[&theirs, &its.0]);
    }

    fn new() -> Self {
        let mut stage = Self::before_the_start();
        stage.starts(&[
            "session 1 Bach",
            "session 2 Plasma (Wayland)",
            "last kim",
            "last-session 1",
            "ask 1 name",
        ]);
        stage.reads(&field(0, EMPTY), &login("kim", 0));
        stage
    }

    fn goes_on(&mut self) {
        hears_all(&mut self.server);
        self.server.lock_shown();
        self.server.flush().unwrap();
        self.said.extend(self.bach.told());
    }

    fn until(&mut self, what: &str, mut holds: impl FnMut(&mut Self) -> bool) {
        until(what, || {
            self.goes_on();
            holds(self).then_some(())
        });
    }

    fn reads(&mut self, field: &Field, login: &Login) {
        self.sees(Some(field), login);
    }

    fn sees(&mut self, field: Option<&Field>, login: &Login) {
        let wanted = Wanted::with(&lit(), field, Some(login));
        self.until(&format!("{field:?} and {login:?}"), |stage| {
            seen(&stage.server, &lit()).is_some_and(|seen| wanted.is_on(&seen))
        });
    }

    fn presses(&mut self, key: u32) {
        self.server.key(key, true);
        self.server.key(key, false);
    }

    fn points(&mut self, login: &Login, spot: Spot) {
        let (x, y) = lies(
            &painter(Backdrop::plain(Tones::BUILT_IN)).picture(&scene(Some(login))),
            spot,
        );
        self.server.pointer_to(x, y);
    }

    fn waits_unheard(&mut self, does: impl FnOnce(&mut Self)) {
        let wire = self.wire.take().unwrap();
        let unread = || ioctl_fionread(&wire).unwrap();
        let before = unread();
        does(self);
        self.server.flush().unwrap();
        until("the program speaks to Bach", || {
            (unread() > before).then_some(())
        });
        self.wire = Some(wire);
    }

    fn turns(&mut self, rows: f64) {
        let turned = AxisFrame::new(InputTime::now()).value(Axis::Vertical, 15.0 * rows);
        self.server.scroll(turned);
    }

    fn clicks(&mut self) {
        self.server.button(MOUSE, LEFT, true);
        self.server.button(MOUSE, LEFT, false);
    }

    fn hears(&mut self, word: &str) {
        self.until(word, |stage| stage.guard.told() == [word]);
    }

    fn ends(mut self) {
        self.until("the program ends", |stage| stage.runs.is_finished());
        assert_eq!(self.runs.join().unwrap(), Ok(()));
    }
}

#[test]
fn a_person_logs_in_with_keys_and_the_mouse() {
    let mut stage = Stage::new();
    let mut shown = login("kim", 0);
    stage.points(&shown, Spot::Session);
    shown.lit = Some(Spot::Session);
    stage.reads(&field(0, EMPTY), &shown);
    stage.clicks();
    shown.list = Some(List {
        titles: SESSIONS.map(String::from).to_vec(),
        chosen: 0,
        at: 0,
    });
    stage.reads(&field(0, EMPTY), &shown);
    stage.presses(SHIFT);
    shown.lit = None;
    stage.reads(&field(0, EMPTY), &shown);
    stage.clicks();
    shown.lit = Some(Spot::Session);
    stage.reads(&field(0, EMPTY), &shown);
    stage.turns(1.0);
    shown.list.as_mut().unwrap().at = 1;
    stage.reads(&field(0, EMPTY), &shown);
    stage.points(&shown, Spot::Choice(1));
    stage.clicks();
    let plasma = login("kim", 1);
    stage.server.pointer_to(5.0, 5.0);
    stage.reads(&field(0, EMPTY), &plasma);
    for letter in "hunter2".chars() {
        stage.presses(code(letter));
    }
    stage.reads(&field(7, TYPED), &plasma);
    stage.hears("name 1 kim");
    stage.guard.says("checking");
    stage.guard.says("ask 2 secret Password:");
    stage.presses(ENTER);
    stage.hears("answer 2 hunter2");
    stage.reads(&field(0, &[("Checking", Ink::Plain)]), &plasma);
    stage.guard.says("checking");
    stage.guard.says("ask 3 session");
    stage.hears("choose 3 2");
    stage.guard.says("starting");
    let starting = [("Starting Plasma (Wayland)", Ink::Plain)];
    stage.reads(&field(0, &starting), &plasma);
    assert!(stage.server.locked());
    stage.bach = pair().0;
    stage.ends();
}

#[test]
fn a_name_is_typed_in_sight_and_bach_is_asked_to_switch_the_computer_off() {
    let mut stage = Stage::before_the_start();
    stage.starts(&["session 1 Bach"]);
    let nobody = login("", 0);
    let not_yet = Login {
        session: String::new(),
        ..nobody.clone()
    };
    stage.sees(None, &not_yet);
    stage.guard.says("ask 1 name");
    let named = |typed: &str, notes| Field {
        prompt: "Name".to_string(),
        typed: Typed::Letters(typed.to_string()),
        ..field(0, notes)
    };
    stage.reads(&named("", &[("Type your name", Ink::Plain)]), &nobody);
    for letter in "kim".chars() {
        stage.presses(code(letter));
    }
    stage.reads(&named("kim", TYPED), &nobody);
    stage.points(&nobody, Spot::PowerOff);
    stage.presses(SHIFT);
    stage.clicks();
    stage.clicks();
    stage.presses(ENTER);
    stage.hears("name 1 kim");
    stage.until("the word to Bach", |stage| {
        stage.said.iter().any(|said| said.starts_with("power"))
    });
    stage.said.retain(|said| said != "well");
    assert_eq!(stage.said, ["power off"]);
    stage.guard = pair().0;
    stage.ends();
}

fn this_minute() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs() / 60
}

#[test]
fn a_click_is_for_the_list_that_is_seen_and_not_for_one_that_still_waits() {
    let titles: Vec<_> = (0..64).map(|number| format!("Desktop {number}")).collect();
    let numbered = titles.iter().zip(1..);
    let sessions: Vec<_> = numbered
        .map(|(title, number)| format!("session {number} {title}"))
        .collect();
    let mut words: Vec<_> = sessions.iter().map(String::as_str).collect();
    words.extend(["last kim", "ask 1 name"]);
    let with = |chosen: usize, at: Option<usize>| Login {
        session: format!("Session: Desktop {chosen}"),
        list: at.map(|at| List {
            titles: titles.clone(),
            chosen,
            at,
        }),
        ..login("kim", 0)
    };
    let mut painter = painter(Backdrop::plain(Tones::BUILT_IN));
    let mut listed = |before: Option<&Picture>, at| {
        painter.picture_after(before, &scene(Some(&with(0, Some(at)))))
    };
    let opened = listed(None, 0);
    let (x, y) = lies(&opened, Spot::Choice(5));
    let on = |picture: &Picture| picture.spot(x as f32, y as f32);
    let seen = listed(Some(&opened), 25);
    let waits = listed(Some(&seen), 30);
    let Some(Spot::Choice(wanted)) = on(&seen) else {
        panic!("no session there");
    };
    assert_ne!(on(&waits), on(&seen));

    let clicked_within_a_minute = || {
        let mut stage = Stage::before_the_start();
        stage.starts(&words);
        stage.reads(&field(0, EMPTY), &with(0, None));
        stage.points(&with(0, None), Spot::Session);
        stage.clicks();
        let opened = Login {
            lit: Some(Spot::Session),
            ..with(0, Some(0))
        };
        stage.reads(&field(0, EMPTY), &opened);
        let minute = this_minute();
        stage.server.pointer_to(x, y);
        stage.reads(&field(0, EMPTY), &with(0, Some(5)));
        stage.waits_unheard(|stage| stage.presses(SHIFT));
        stage.waits_unheard(|stage| stage.turns(20.0));
        stage.waits_unheard(|stage| {
            stage.turns(5.0);
            stage.clicks();
        });
        stage.clicks();
        (this_minute() == minute).then_some(stage)
    };
    let mut stage = (0..5)
        .find_map(|_| clicked_within_a_minute())
        .expect("each of five tries crossed the end of a minute");
    stage.reads(&field(0, EMPTY), &with(wanted, None));
}

fn picture(sealed: bool) -> rustix::fd::OwnedFd {
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let file = memfd_create("picture", flags).unwrap();
    let bytes = [0x40, 0x90, 0xe0].repeat(SHARED_BYTES / 3);
    assert_eq!(write(&file, &bytes), Ok(SHARED_BYTES));
    if sealed {
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::WRITE).unwrap();
    }
    file
}

#[test]
fn the_wallpaper_that_bach_hands_over_lies_behind_the_login_when_nobody_can_change_it() {
    let bytes = [0x40, 0x90, 0xe0].repeat(SHARED_BYTES / 3);
    let middle = |backdrop: Backdrop| {
        let picture = painter(backdrop).picture(&scene(None));
        let at = (360 * 1280 + 20) * 4;
        let dots = picture.dots(picture.whole());
        let [blue, green, red] = dots[at..at + 3] else {
            panic!("no dot there");
        };
        u32::from_be_bytes([0xff, red, green, blue])
    };
    let blue = middle(Backdrop::from_shared(&bytes).unwrap());
    let plain = middle(Backdrop::plain(Tones::BUILT_IN));
    assert_ne!(blue, plain);
    for (sealed, wanted) in [(true, blue), (false, plain)] {
        for before in [true, false] {
            let mut stage = Stage::before_the_start();
            let file = picture(sealed);
            if before {
                stage.bach.hands("picture", &[&file.as_fd()]);
            }
            stage.starts(&["session 1 Bach", "last kim", "ask 1 name"]);
            if !before {
                stage.reads(&field(0, EMPTY), &login("kim", 0));
                stage.bach.hands("picture", &[&file.as_fd()]);
            }
            let is_there = |stage: &Stage| {
                let seen = seen(&stage.server, &lit());
                seen.is_some_and(|seen| seen.at((20, 360, 1, 1)) == wanted)
            };
            stage.until("the background", |stage| is_there(stage));
            let begun = Instant::now();
            stage.until("a moment", |_| begun.elapsed() > Duration::from_millis(50));
            assert!(is_there(&stage), "{sealed} {before}");
            if sealed {
                let (field, login) = (field(0, EMPTY), login("kim", 0));
                let backdrop = Backdrop::from_shared(&bytes).unwrap();
                let wanted = Wanted::over(&lit(), Some(&field), Some(&login), backdrop);
                stage.until("the field in the colours that came along", |stage| {
                    seen(&stage.server, &lit()).is_some_and(|seen| wanted.is_on(&seen))
                });
            }
        }
    }
}

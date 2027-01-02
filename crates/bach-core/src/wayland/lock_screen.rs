use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bach_config::{Keyboard, Lock};
use bach_lock::look::{
    Backdrop, Dots, Faces, Field, Ink, Login, Note, Painter, Scene, Texts, Tones, Typed,
};
use bach_model::{Point, Size, Spot};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::input::pointer::CursorIcon;
use smithay::reexports::pixman::Image;

use super::Server;
use super::drawing::{Onscreen, pictures_onto};
use super::drawn::{Onto, Textures};
use super::guards::{End, guard, guarded, line, own};
use super::lockers::{Bench, ENTER};
use super::locking::{Locker, lit, locking};
use super::outputs::Lit;
use super::wire::hears_all;
use crate::control::{LockChecked, OnLogin, Prepared};

const LONGEST: Duration = Duration::from_secs(30);
const ESCAPE: u32 = 1;
const BACKSPACE: u32 = 14;
const SHIFT: u32 = 42;
const ROWS: [(u32, &str); 4] = [
    (2, "1234567890"),
    (16, "qwertyuiop"),
    (30, "asdfghjkl"),
    (44, "zxcvbnm"),
];
const TYPE_IT: (&str, Ink) = ("Type your password", Ink::Plain);
const PRESS_ENTER: (&str, Ink) = ("Press Enter", Ink::Plain);
const ASKED: (&str, Ink) = ("Go on", Ink::Plain);
const TOO_LONG: (&str, Ink) = (
    "That is longer than a password can be. Press Enter, then type it anew.",
    Ink::Troubled,
);

pub(super) type Runs = JoinHandle<Result<(), String>>;

pub(super) fn until<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(begun.elapsed() < LONGEST, "{what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn turns(bench: &mut Bench, ms: u64) {
    bench.follow(ms);
    bench.server.lock_shown();
    bench.server.flush().unwrap();
}

fn begins(line: OwnedFd, home: Option<&Path>) -> Runs {
    let home = home.map(|home| home.as_os_str().to_owned());
    thread::spawn(move || {
        bach_lock::serves(line, |name| match name {
            "HOME" => home.clone(),
            "LANG" => Some(OsString::from("C.UTF-8")),
            _ => None,
        })
    })
}

pub(super) fn code(letter: char) -> u32 {
    let mut found = ROWS
        .iter()
        .filter_map(|(first, row)| Some(first + u32::try_from(row.find(letter)?).unwrap()));
    found.next().unwrap()
}

pub(super) fn field(dots: usize, notes: &[(&str, Ink)]) -> Field {
    let refused = notes.iter().any(|(_, ink)| *ink == Ink::Troubled);
    let mut notes = notes.iter().map(|(text, ink)| Note {
        text: (*text).to_string(),
        ink: *ink,
    });
    Field {
        prompt: String::from("Password"),
        typed: Typed::Dots(dots),
        layout: String::from("en"),
        refused,
        notes: notes.by_ref().take(1).collect(),
        more: notes.collect(),
        turn: 0,
        everywhere: false,
    }
}

pub(super) struct Wanted(Vec<(Dots, Vec<u8>)>);

impl Wanted {
    fn on(lit: &Lit, field: Option<&Field>) -> Self {
        Self::with(lit, field, None)
    }

    pub(super) fn with(lit: &Lit, field: Option<&Field>, login: Option<&Login>) -> Self {
        Self::over(lit, field, login, Backdrop::plain(Tones::BUILT_IN))
    }

    pub(super) fn over(
        lit: &Lit,
        field: Option<&Field>,
        login: Option<&Login>,
        backdrop: Backdrop,
    ) -> Self {
        let faces = Rc::new(Faces::built_in().unwrap());
        let size = (lit.width.cast_unsigned(), lit.height.cast_unsigned());
        let scale = lit.scale as f32 / 120.0;
        let mut painter = Painter::new(
            faces,
            Rc::new(Texts::of_the_lock(|_| None)),
            Rc::new(backdrop),
            size,
            scale,
        );
        let mut painted = |field: Option<&Field>, login: Option<&Login>| {
            painter.picture(&Scene {
                clock: String::new(),
                beside: String::new(),
                date: String::new(),
                field: field.cloned(),
                login: login.cloned(),
            })
        };
        let any = self::field(3, &[PRESS_ENTER, ASKED]);
        let empty = painted(None, None);
        let areas = painted(Some(field.unwrap_or(&any)), login).changed_since(Some(&empty));
        let wanted = painted(field, login);
        assert!(!areas.is_empty());
        Self(
            areas
                .into_iter()
                .map(|area| (area, wanted.dots(area)))
                .collect(),
        )
    }

    pub(super) fn is_on(&self, seen: &Onscreen) -> bool {
        self.0.iter().all(|(area, dots)| {
            let rows = area.y..area.y + area.height;
            let places = rows.flat_map(|y| (area.x..area.x + area.width).map(move |x| (x, y)));
            places.zip(dots.chunks_exact(4)).all(|((x, y), dot)| {
                let [blue, green, red, _] = dot.try_into().unwrap();
                let (x, y) = (x.try_into().unwrap(), y.try_into().unwrap());
                seen.at((x, y, 1, 1)) == u32::from_be_bytes([0xff, red, green, blue])
            })
        })
    }
}

pub(super) fn seen(server: &Server, lit: &Lit) -> Option<Onscreen> {
    let shown = server.shown_beside(lit.spot());
    let onto = Onto {
        scale: f64::from(lit.scale) / 120.0,
        ..Onto::upright(lit.width, lit.height)
    };
    let mut renderer = PixmanRenderer::new().unwrap();
    let (seen, drawn) = pictures_onto::<_, Image<'static, 'static>>(
        &mut renderer,
        &shown,
        onto,
        &mut Textures::default(),
    );
    (drawn.pictures == 1).then_some(seen)
}

struct Stage {
    bench: Bench,
    guard: End,
    program: End,
    runs: Runs,
    lit: Vec<Lit>,
    said: Vec<String>,
    ms: u64,
}

impl Stage {
    fn over(mut bench: Bench, home: Option<&Path>) -> Self {
        bench.asks(0).unwrap();
        let guard = guard(&mut bench, 0, 10);
        assert_eq!(guard.told(), ["lock 1 0"]);
        let runs = begins(line(&bench, 1).0, home);
        let program = joined(&mut bench, &guard, 1);
        Self {
            bench,
            guard,
            program,
            runs,
            lit: vec![lit()],
            said: Vec::new(),
            ms: 20,
        }
    }

    fn new() -> Self {
        let mut stage = Self::over(Bench::new(Some(guarded(None))), None);
        stage.reads(&field(0, &[TYPE_IT]));
        assert_eq!(stage.says(), ["empty 0"]);
        stage
    }

    fn goes_on(&mut self) {
        turns(&mut self.bench, self.ms);
        self.said.extend(self.program.told());
    }

    fn until(&mut self, what: &str, mut holds: impl FnMut(&mut Self) -> bool) {
        until(what, || {
            self.goes_on();
            holds(self).then_some(())
        });
    }

    fn says(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn pauses(&mut self, millis: u64) {
        let begun = Instant::now();
        self.until("a pause", |_| {
            begun.elapsed() >= Duration::from_millis(millis)
        });
    }

    fn sees(&self, lit: &Lit) -> Option<Onscreen> {
        seen(&self.bench.server, lit)
    }

    fn reads_on(&mut self, lit: &Lit, field: Option<&Field>) {
        let wanted = Wanted::on(lit, field);
        self.until(&format!("{field:?} on {lit:?}"), |stage| {
            stage.sees(lit).is_some_and(|seen| wanted.is_on(&seen))
        });
    }

    fn reads(&mut self, field: &Field) {
        let first = self.lit[0].clone();
        self.reads_on(&first, Some(field));
    }

    fn lights(&mut self, lit: &[Lit]) {
        self.lit = lit.to_vec();
        let spots: Vec<Spot> = lit.iter().map(Lit::spot).collect();
        self.bench
            .server
            .screens_and_outputs(Some(&spots), Some(lit));
    }

    fn presses(&mut self, key: u32) {
        self.bench.presses(&[key]);
    }

    fn types(&mut self, letters: &str) {
        for (number, letter) in letters.chars().enumerate() {
            if letter.is_uppercase() {
                self.bench
                    .presses(&[SHIFT, code(letter.to_ascii_lowercase())]);
            } else {
                self.presses(code(letter));
            }
            if number % 500 == 0 {
                self.goes_on();
            }
        }
    }

    fn asks(&mut self) {
        self.program.says("ask");
        self.program.says("says Go on");
    }

    fn sends(&mut self) -> String {
        self.until("a password", |stage| {
            let mut said = stage.said.iter();
            said.any(|said| said.starts_with("password "))
        });
        let said = self.says();
        let mut sent = said
            .iter()
            .filter_map(|said| said.strip_prefix("password "));
        let password = sent.next().unwrap().to_string();
        assert_eq!(sent.next(), None);
        password
    }

    fn ends(mut self) -> Bench {
        until("the program ends", || {
            self.goes_on();
            self.runs.is_finished().then_some(())
        });
        assert_eq!(self.runs.join().unwrap(), Ok(()));
        turns(&mut self.bench, self.ms);
        let mut gone = self.bench.server.farewells().into_iter();
        assert_eq!(gone.next().map(|gone| gone.shown), None);
        self.bench
    }
}

fn joined(bench: &mut Bench, guard: &End, number: u32) -> End {
    let (said, handles) = until("the program says what it speaks", || {
        turns(bench, 10);
        guard.hears()
    });
    assert_eq!(said, format!("program {number}"));
    let [program]: [OwnedFd; 1] = handles.try_into().unwrap();
    End(program)
}

fn words(said: &[String]) -> Vec<&str> {
    said.iter()
        .map(|said| said.split_once(' ').map_or(said.as_str(), |(word, _)| word))
        .collect()
}

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let name = format!("bach-lock-screen-{name}-{}", std::process::id());
        let home = std::env::temp_dir().join(name);
        fs::create_dir_all(home.join(".config/bach")).unwrap();
        Self(home)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_lock_screen_sends_what_was_typed_and_ends_when_the_guard_opens() {
    let mut stage = Stage::new();
    stage.types("Hunter2");
    stage.reads(&field(7, &[PRESS_ENTER]));
    assert_eq!(stage.says(), ["typing"]);
    stage.presses(ENTER);
    stage.types("x");
    stage.reads(&field(8, &[PRESS_ENTER]));
    assert!(stage.says().is_empty());
    stage.presses(BACKSPACE);
    stage.asks();
    stage.reads(&field(7, &[PRESS_ENTER, ASKED]));
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "Hunter2");
    stage.reads(&field(0, &[("Checking", Ink::Plain)]));
    stage.program.says("checking");
    stage.program.says("wrong 1");
    stage.reads(&field(0, &[("Wrong password. Try again.", Ink::Troubled)]));
    stage.types("hunter2");
    stage.presses(ENTER);
    let wrong = ("1 wrong password since the lock", Ink::Quiet);
    stage.reads(&field(7, &[PRESS_ENTER, wrong]));
    stage.asks();
    stage.reads(&field(7, &[PRESS_ENTER, ASKED, wrong]));
    assert!(!stage.says().iter().any(|said| said.starts_with("password")));
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "hunter2");
    assert!(stage.bench.server.locked());
    stage.guard.says("yes password 1 0");
    let mut bench = stage.ends();
    assert!(!bench.server.locked());
    assert!(bench.app_hears_keys());
    assert_eq!(bench.says("the guard opened the session"), 1);
}

#[test]
fn all_that_is_said_about_a_password_at_once_is_shown() {
    let mut stage = Stage::new();
    stage.asks();
    stage.types("hunter3");
    stage.reads(&field(7, &[PRESS_ENTER, ASKED]));
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "hunter3");
    let texts: Vec<_> = (1..=8).map(|number| format!("Notice {number}")).collect();
    for text in &texts {
        stage.program.says(format!("says {text}"));
    }
    stage.program.says("wrong 1");
    let texts = texts.iter().map(|text| (text.as_str(), Ink::Plain));
    let refused = ("Wrong password. Try again.", Ink::Troubled);
    let notes: Vec<_> = [refused].into_iter().chain(texts).collect();
    stage.reads(&field(0, &notes));
}

#[test]
fn enter_in_an_empty_field_starts_nothing_however_often_and_long() {
    let mut stage = Stage::new();
    stage.asks();
    stage.reads(&field(0, &[TYPE_IT, ASKED]));
    let begun = Instant::now();
    for _ in 0..1_000 {
        stage.presses(ENTER);
    }
    stage.bench.server.key(ENTER, true);
    stage.pauses(1_500);
    stage.bench.server.key(ENTER, false);
    stage.types("a");
    stage.reads(&field(1, &[PRESS_ENTER, ASKED]));
    let mut said = stage.says();
    assert_eq!(said.pop().unwrap(), "typing");
    let numbers: Vec<u32> = said
        .iter()
        .map(|said| said.strip_prefix("empty ").unwrap().parse().unwrap())
        .collect();
    assert!(numbers.is_sorted_by(|one, next| one < next), "{numbers:?}");
    let most = begun.elapsed().as_millis() / 25 + 2;
    assert!((1..=most).contains(&(numbers.len() as u128)), "{numbers:?}");
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "a");
}

#[test]
fn the_guard_is_told_whenever_something_stands_in_the_field_and_when_nothing_does() {
    let mut stage = Stage::new();
    let mut told = vec![String::from("empty 0")];
    for round in 0..24 {
        for key in [SHIFT, code('a'), ESCAPE, SHIFT, code('b'), code('c')] {
            stage.presses(key);
            stage.pauses(round % 8 * 5);
        }
        stage.reads(&field(2, &[PRESS_ENTER]));
        told.extend(stage.says());
        assert_eq!(told.last().unwrap(), "typing", "round {round}");
        stage.presses(BACKSPACE);
        stage.presses(BACKSPACE);
        stage.until("the field is empty", |stage| {
            stage
                .said
                .last()
                .is_some_and(|said| said.starts_with("empty "))
        });
        stage.reads(&field(0, &[TYPE_IT]));
        told.extend(stage.says());
    }
    let told = words(&told);
    assert!(
        told.windows(2).all(|pair| pair != ["typing", "typing"]),
        "{told:?}"
    );
    assert!(told.iter().all(|word| ["typing", "empty"].contains(word)));
}

#[test]
fn a_password_that_is_too_long_is_refused_whole_and_the_longest_is_sent() {
    let mut stage = Stage::new();
    stage.asks();
    for letters in [512, 513, 10_000] {
        stage.types(&"a".repeat(letters));
        stage.reads(&field(0, &[TOO_LONG, ASKED]));
        stage.presses(ENTER);
        stage.reads(&field(0, &[TYPE_IT, ASKED]));
        assert!(!words(&stage.says()).contains(&"password"), "{letters}");
    }
    let longest = "b".repeat(511);
    stage.types(&longest);
    stage.reads(&field(511, &[PRESS_ENTER, ASKED]));
    stage.presses(ENTER);
    assert_eq!(stage.sends(), longest);
}

#[test]
fn only_a_held_backspace_repeats_and_at_the_pace_of_the_settings() {
    let mut stage = Stage::new();
    let paced = |rate| Keyboard {
        repeat_delay_ms: Some(100),
        repeat_rate: Some(rate),
        ..Keyboard::default()
    };
    for (rate, held) in [(50, 1), (0, 0)] {
        stage.bench.server.keyboard(Some(&paced(rate)));
        stage.bench.server.key(code('a'), true);
        stage.pauses(400);
        stage.reads(&field(1, &[PRESS_ENTER]));
        stage.bench.server.key(code('a'), false);
        stage.types("aaaaaaaaaaa");
        stage.bench.server.key(BACKSPACE, true);
        stage.pauses(400);
        if held == 1 {
            stage.reads(&field(0, &[TYPE_IT]));
        } else {
            stage.reads(&field(11, &[PRESS_ENTER]));
        }
        stage.bench.server.key(BACKSPACE, false);
    }
}

fn second() -> Lit {
    Lit {
        place: 2,
        port: String::from("DP-2"),
        at: Point { x: 1280, y: 0 },
        width: 1920,
        height: 1080,
        scale: 180,
        ..lit()
    }
}

#[test]
fn every_screen_is_covered_dot_for_dot_while_screens_come_go_and_change() {
    let mut stage = Stage::new();
    let (first, second) = (lit(), second());
    let empty = field(0, &[TYPE_IT]);
    stage.lights(&[first.clone(), second.clone()]);
    stage.reads_on(&second, None);
    stage.reads_on(&first, Some(&empty));
    stage.bench.server.pointer_to(1_400.0, 100.0);
    stage.reads_on(&second, Some(&empty));
    stage.reads_on(&first, None);
    stage.types("ab");
    let typed = field(2, &[PRESS_ENTER]);
    let alone = Lit {
        at: Point { x: 0, y: 0 },
        ..second
    };
    let sharper = Lit {
        width: 1600,
        height: 900,
        scale: 150,
        ..first.clone()
    };
    let smaller = Lit {
        width: 1000,
        height: 750,
        size: Size {
            width: 800,
            height: 600,
        },
        ..sharper.clone()
    };
    for now in [alone, first.clone(), sharper, smaller] {
        stage.lights(std::slice::from_ref(&now));
        stage.reads_on(&now, Some(&typed));
    }
    stage.lights(&[]);
    stage.pauses(100);
    stage.lights(std::slice::from_ref(&first));
    stage.reads(&typed);
    stage.guard.says("yes password 1 0");
    stage.ends();
}

#[test]
fn the_field_follows_to_the_screen_that_is_left_while_a_password_is_checked() {
    let mut stage = Stage::new();
    let (first, second) = (lit(), second());
    let alone = Lit {
        at: Point { x: 0, y: 0 },
        ..second.clone()
    };
    stage.asks();
    stage.types("hunter3");
    stage.reads(&field(7, &[PRESS_ENTER, ASKED]));
    stage.presses(ENTER);
    let checking = field(0, &[("Checking", Ink::Plain)]);
    stage.reads(&checking);
    stage.lights(&[first.clone(), second.clone()]);
    stage.reads_on(&second, None);
    stage.lights(std::slice::from_ref(&alone));
    stage.reads(&checking);
    stage.types("hunter2");
    stage.program.says("wrong 1");
    stage.program.says("ask");
    let again = ("Wrong password. Try again.", Ink::Troubled);
    stage.reads(&field(7, &[again]));
    stage.lights(&[first.clone(), second]);
    stage.reads_on(&first, None);
    stage.lights(&[]);
    stage.presses(BACKSPACE);
    stage.pauses(100);
    stage.lights(std::slice::from_ref(&first));
    stage.reads(&field(7, &[again]));
    assert_eq!(stage.sends(), "hunter3");
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "hunter2");
}

const ORANGE: &str = "version 1\nmode light\naccent \"#ff8800\"\n";

fn orange() -> Tones {
    Tones {
        edge: [[0xff, 0x88, 0]; 2],
        glow: [0xff, 0x88, 0],
    }
}

const PICTURE: &[u8] = include_bytes!("../../../bach-lock/tests/two-colours.jpg");

fn prepared(home: &Home) -> (Bench, Vec<String>) {
    let mut bench = Bench::fresh(Some(guarded(None)));
    let runs = begins(line(&bench, 0).0, Some(&home.0));
    let troubles = until("the program is ready", || {
        turns(&mut bench, 5);
        match bench.stands(5).prepared? {
            Prepared::Fits(troubles) => Some(troubles),
            Prepared::Misfits(why) => panic!("{why}"),
        }
    });
    assert_eq!(runs.join().unwrap(), Ok(()));
    bench.forgets();
    (bench, troubles)
}

#[test]
fn the_wallpaper_is_made_ready_beforehand_and_left_out_at_a_second_start() {
    let home = Home::new("wallpaper");
    let settings = home.0.join(".config/bach/lock.kdl");
    fs::write(&settings, "version 1\nbackground \"~/none.jpg\"\n").unwrap();
    let (bench, troubles) = prepared(&home);
    assert!(
        troubles.len() == 1 && troubles[0].contains("none.jpg"),
        "{troubles:?}"
    );
    drop(bench);
    fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
    fs::write(&settings, "version 1\nbackground \"~/two.jpg\"\n").unwrap();
    let (bench, troubles) = prepared(&home);
    assert_eq!(troubles, [""; 0]);
    fs::remove_file(home.0.join("two.jpg")).unwrap();
    let painted = |backdrop: Backdrop| {
        let faces = Rc::new(Faces::built_in().unwrap());
        let mut painter = Painter::new(
            faces,
            Rc::new(Texts::of_the_lock(|_| None)),
            Rc::new(backdrop),
            (1280, 720),
            1.0,
        );
        let none = Scene {
            clock: String::new(),
            beside: String::new(),
            date: String::new(),
            field: None,
            login: None,
        };
        let corner = Dots {
            x: 0,
            y: 620,
            width: 200,
            height: 100,
        };
        Wanted(vec![(corner, painter.picture(&none).dots(corner))])
    };
    let mut stage = Stage::over(bench, Some(&home.0));
    let wallpaper = painted(Backdrop::from_file(PICTURE).unwrap());
    stage.until("the wallpaper", |stage| {
        stage
            .sees(&lit())
            .is_some_and(|seen| wallpaper.is_on(&seen))
    });
    let plain = painted(Backdrop::plain(Tones::BUILT_IN));
    assert!(!plain.is_on(&stage.sees(&lit()).unwrap()));
    let Stage {
        mut bench,
        guard,
        program,
        runs,
        ..
    } = stage;
    drop(program);
    assert_eq!(
        until("the program ends", || runs.is_finished().then_some(())),
        ()
    );
    assert_eq!(runs.join().unwrap(), Ok(()));
    until("the program is started again", || {
        turns(&mut bench, 30);
        (bench.started() == 3).then_some(())
    });
    let runs = begins(line(&bench, 2).0, Some(&home.0));
    let program = joined(&mut bench, &guard, 2);
    let mut stage = Stage {
        bench,
        guard,
        program,
        runs,
        lit: vec![lit()],
        said: Vec::new(),
        ms: 40,
    };
    stage.reads(&field(0, &[TYPE_IT]));
    assert!(plain.is_on(&stage.sees(&lit()).unwrap()));
}

#[test]
fn the_lock_is_dark_in_the_colours_of_the_theme_also_when_the_mode_is_light() {
    let home = Home::new("theme");
    let theme = home.0.join(".config/bach/theme.kdl");
    for (written, tones) in [
        (ORANGE, orange()),
        ("version 1\nmode light\n", Tones::BUILT_IN),
    ] {
        fs::write(&theme, written).unwrap();
        let (bench, troubles) = prepared(&home);
        assert_eq!(troubles, [""; 0]);
        fs::remove_file(&theme).unwrap();
        let mut stage = Stage::over(bench, Some(&home.0));
        let field = field(0, &[TYPE_IT]);
        let wanted = Wanted::over(&lit(), Some(&field), None, Backdrop::plain(tones));
        stage.until("the field in these colours", |stage| {
            stage.sees(&lit()).is_some_and(|seen| wanted.is_on(&seen))
        });
    }
}

#[test]
fn a_mistake_in_the_theme_is_told_beforehand() {
    let home = Home::new("theme-mistake");
    fs::write(
        home.0.join(".config/bach/theme.kdl"),
        "version 1\nmode grey\n",
    )
    .unwrap();
    let (_, troubles) = prepared(&home);
    assert!(troubles[0].contains("theme.kdl:2"), "{troubles:?}");
}

#[test]
fn the_lock_gives_its_picture_and_its_colours_for_the_login() {
    let home = Home::new("on-login");
    let looks = home.0.join("looks");
    fs::create_dir(&looks).unwrap();
    let file = looks.join(rustix::process::geteuid().as_raw().to_string());
    let settings = home.0.join(".config/bach/lock.kdl");
    fs::write(home.0.join("two.jpg"), PICTURE).unwrap();
    fs::write(home.0.join(".config/bach/theme.kdl"), ORANGE).unwrap();
    let picture = Backdrop::from_file(PICTURE).unwrap().in_tones(orange());
    for (background, wanted) in [
        ("background \"~/two.jpg\"\n", picture),
        ("", Backdrop::plain(orange())),
    ] {
        fs::write(&settings, format!("version 1\n{background}")).unwrap();
        let mut bench = Bench::new(None);
        bench.life.shares_looks(looks.clone());
        let lock = Lock {
            show_on_login: true,
            ..own(None)
        };
        bench.settings(Some(lock), 0);
        let runs = begins(line(&bench, 0).0, Some(&home.0));
        let found = until("the picture is there", || {
            turns(&mut bench, 5);
            let is_done = bench.life.lock_checked() != LockChecked::NotYet;
            is_done.then(|| bench.life.picture_on_login()).flatten()
        });
        assert_eq!(runs.join().unwrap(), Ok(()));
        assert_eq!(found, OnLogin::Shown);
        assert_eq!(fs::read(&file).unwrap(), wanted.shared());
    }
}

#[test]
fn a_lock_that_another_program_holds_is_given_back_unused() {
    let mut server = locking();
    let mut holder = Locker::new(&mut server, "lock-screen-holder");
    server.lock_shown();
    holder.shows(&mut server);
    let pair = || {
        let (flags, kind) = (SocketFlags::CLOEXEC, SocketType::SEQPACKET);
        socketpair(AddressFamily::UNIX, kind, flags, None).unwrap()
    };
    let ((bach, line), (guard, end)) = (pair(), pair());
    let (ours, wayland) = UnixStream::pair().unwrap();
    server.welcome(ours).unwrap();
    let (bach, runs) = (End(bach), begins(line, None));
    let said = until("the program says what it speaks", || bach.hears());
    assert_eq!(said.0, "guarded 1");
    bach.hands("lock 1", &[&wayland, &end]);
    until("the program ends", || {
        hears_all(&mut server);
        server.flush().unwrap();
        runs.is_finished().then_some(())
    });
    assert_eq!(runs.join().unwrap(), Ok(()));
    hears_all(&mut server);
    assert_eq!(server.farewells().len(), 0);
    assert!(server.locked() && End(guard).told().contains(&String::from("empty 0")));
}

#[test]
fn the_program_keeps_saying_that_it_is_well_and_hides_a_pointer_that_rests() {
    let mut stage = Stage::new();
    let begun = Instant::now();
    let shape = |stage: &mut Stage| stage.bench.server.cursor.shape();
    stage.until("no arrow at first", |stage| shape(stage).is_none());
    stage.ms = 14_000;
    let moves = |stage: &mut Stage, at: f64| {
        stage.bench.server.pointer_to(at, at);
        stage.until("an arrow", |stage| {
            shape(stage) == Some(CursorIcon::Default)
        });
    };
    moves(&mut stage, 20.0);
    stage.types("a");
    stage.until("no arrow after a key", |stage| shape(stage).is_none());
    moves(&mut stage, 40.0);
    let moved = Instant::now();
    stage.until("no arrow after a while", |stage| shape(stage).is_none());
    assert!(moved.elapsed() >= Duration::from_millis(2_500));
    stage.guard.says("well");
    stage.until("the program said so again", |_| {
        begun.elapsed() >= Duration::from_secs(6)
    });
    stage.bench.tick(28_000);
    assert_eq!(stage.bench.started(), 2);
}

const ACCENT: u32 = 40;

#[test]
fn an_accent_waits_for_its_letter_while_the_field_goes_to_another_screen() {
    if std::env::var_os(ALONE).is_none() {
        let home = Home::new("accent");
        let table = home.0.join("compose");
        fs::write(&table, "<dead_acute> <e> : \"é\" eacute\n").unwrap();
        let name = "an_accent_waits_for_its_letter_while_the_field_goes_to_another_screen";
        let envs = [("XCOMPOSEFILE", table.as_path())];
        return alone(&format!("wayland::lock_screen::{name}"), &envs);
    }
    let mut stage = Stage::new();
    stage.bench.server.keyboard(Some(&Keyboard {
        layout: Some(String::from("us")),
        variant: Some(String::from("intl")),
        ..Keyboard::default()
    }));
    stage.asks();
    let (first, second) = (lit(), second());
    let both = [first.clone(), second.clone()];
    stage.lights(&both);
    let onto_the_second = |stage: &mut Stage, dots, note| {
        stage.bench.server.pointer_to(1_400.0, 100.0);
        stage.reads_on(&second, Some(&field(dots, &[note, ASKED])));
        stage.presses(ACCENT);
    };
    onto_the_second(&mut stage, 0, TYPE_IT);
    stage.bench.server.pointer_to(100.0, 100.0);
    stage.presses(code('e'));
    stage.reads_on(&first, Some(&field(1, &[PRESS_ENTER, ASKED])));
    onto_the_second(&mut stage, 1, PRESS_ENTER);
    stage.lights(&both[..1]);
    stage.presses(code('e'));
    stage.reads_on(&first, Some(&field(2, &[PRESS_ENTER, ASKED])));
    stage.presses(ENTER);
    assert_eq!(stage.sends(), "éé");
}

const ALONE: &str = "BACH_LOCK_SCREEN_TEST_ALONE";
const MASK: u8 = 0x5a;

fn alone(test: &str, envs: &[(&str, &Path)]) {
    #[allow(
        clippy::disallowed_methods,
        reason = "a test searches a process that runs nothing else"
    )]
    let ran = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(ALONE, "yes")
        .envs(envs.iter().copied())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
}

fn in_memory(disguised: &[u8]) -> usize {
    let maps = fs::read_to_string("/proc/self/maps").unwrap();
    let memory = File::open("/proc/self/mem").unwrap();
    let mut bytes = vec![0; 1 << 20];
    let first = disguised[0] ^ MASK;
    let mut found = 0;
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let (range, rights) = (parts.next().unwrap(), parts.next().unwrap());
        if !rights.starts_with("rw") {
            continue;
        }
        let (from, to) = range.split_once('-').unwrap();
        let [mut from, to] = [from, to].map(|at| u64::from_str_radix(at, 16).unwrap());
        while from + (disguised.len() as u64) <= to {
            let most = usize::try_from(to - from).unwrap().min(bytes.len());
            let Ok(got) = memory.read_at(&mut bytes[..most], from) else {
                break;
            };
            let mut left = &bytes[..got];
            while let Some(at) = left.iter().position(|byte| *byte == first) {
                left = &left[at..];
                let seen = left.iter().zip(disguised);
                found += usize::from(
                    left.len() >= disguised.len()
                        && seen
                            .into_iter()
                            .all(|(seen, wanted)| seen ^ MASK == *wanted),
                );
                left = &left[1..];
            }
            bytes.fill(0);
            if got < disguised.len() {
                break;
            }
            from += (got - disguised.len() + 1) as u64;
        }
    }
    found
}

#[test]
fn a_password_that_was_sent_or_taken_back_is_nowhere_in_memory() {
    if std::env::var_os(ALONE).is_none() {
        let name = "a_password_that_was_sent_or_taken_back_is_nowhere_in_memory";
        return alone(&format!("wayland::lock_screen::{name}"), &[]);
    }
    let mut chosen = [0; 20];
    let mut chance = File::open("/dev/urandom").unwrap();
    chance.read_exact(&mut chosen).unwrap();
    let (codes, disguised): (Vec<u32>, Vec<u8>) = chosen
        .iter()
        .map(|number| char::from(b'a' + number % 26))
        .map(|letter| (code(letter), letter as u8 ^ MASK))
        .unzip();
    let mut stage = Stage::new();
    let types = |stage: &mut Stage| {
        for code in &codes {
            stage.presses(*code);
        }
        stage.reads(&field(codes.len(), &[PRESS_ENTER, ASKED]));
        assert!(in_memory(&disguised) > 0);
    };
    stage.asks();
    types(&mut stage);
    stage.presses(ESCAPE);
    stage.reads(&field(0, &[TYPE_IT, ASKED]));
    assert_eq!(in_memory(&disguised), 0);
    types(&mut stage);
    stage.presses(ENTER);
    let checking = Wanted::on(&lit(), Some(&field(0, &[("Checking", Ink::Plain)])));
    until("the password is sent", || {
        turns(&mut stage.bench, stage.ms);
        let seen = stage.sees(&lit())?;
        checking.is_on(&seen).then_some(())
    });
    assert_eq!(in_memory(&disguised), 0);
    let sent = stage.sends();
    assert!(sent.bytes().map(|letter| letter ^ MASK).eq(disguised));
    let resident = || {
        let status = fs::read_to_string("/proc/self/statm").unwrap();
        status.split(' ').nth(1).unwrap().parse::<u64>().unwrap() * 4
    };
    let before = resident();
    for _ in 0..20 {
        for _ in 0..1_000 {
            stage.presses(ENTER);
        }
        stage.pauses(50);
    }
    stage.types("a");
    stage.reads(&field(1, &[("Checking", Ink::Plain)]));
    let grown = resident().saturating_sub(before);
    assert!(grown < 2_048, "{before} kB, {grown} kB more");
}

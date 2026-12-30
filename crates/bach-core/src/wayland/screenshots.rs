use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use bach_model::{Point, Size, Turn};
use bach_screenshot::Faces;
use bach_screenshot::bar::{Bar, Press};
use bach_screenshot::card::{Card, Does, FULL_WIDTH, Title};
use bach_screenshot::pick::{Area, Window};
use bach_screenshot::picture::Picture as Taken;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{FlockOperation, flock};
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::reexports::pixman::Image;
use smithay::utils::{Physical, Size as Size2};

use super::clipboard::{HELPER, clip_on, copies, selected};
use super::drawing::{Onscreen, Studio, pictures_onto};
use super::drawn::{Onto, Textures};
use super::hands::{Hand, LEFT, MOUSE, RIGHT};
use super::lifecycle::server;
use super::lock_screen::{Runs, until};
use super::locking::{Locker, keys_heard};
use super::outputs::Lit;
use super::paneled::placed;
use super::wire::{hears_all, text};
use super::*;
use crate::backend::capture::by_the_cpu;

pub(super) const ENTER: u32 = 28;
pub(super) const ESCAPE: u32 = 1;
pub(super) const KEY_M: u32 = 50;
const KEY_B: u32 = 48;
const KEY_T: u32 = 20;
const KEY_X: u32 = 45;
const KEY_Z: u32 = 44;
const KEY_3: u32 = 4;
const KEY_F: u32 = 33;
const KEY_L: u32 = 38;
const KEY_P: u32 = 25;
const KEY_DELETE: u32 = 111;
const KEY_SHIFT: u32 = 42;
const KEY_CTRL: u32 = 29;
const GREEN: [u8; 3] = [0xb8, 0xe0, 0x1c];
const RED: [u8; 3] = [0x5e, 0x4d, 0xff];
const TO_THE_NEXT_SCREEN: [u32; 3] = [125, 42, 106];
const SELECTION: u32 = 1;
const PIPE: usize = 4096;
const WINDOW: (u32, u32) = (300, 200);

fn left() -> Lit {
    super::locking::lit()
}

fn right() -> Lit {
    Lit {
        place: 2,
        port: String::from("DP-2"),
        called: String::from("DEL-P2414H-2"),
        width: 1200,
        height: 900,
        at: Point { x: 1280, y: 0 },
        size: Size {
            width: 600,
            height: 800,
        },
        scale: 180,
        turn: Turn::Right,
        ..left()
    }
}

fn upright(lit: &Lit) -> Lit {
    let (width, height) = match lit.turn {
        Turn::Right | Turn::Left => (lit.height, lit.width),
        Turn::Upright | Turn::UpsideDown => (lit.width, lit.height),
    };
    Lit {
        width,
        height,
        ..lit.clone()
    }
}

pub(super) struct Stage {
    pub(super) server: Server,
    _app: Studio,
    pub(super) lit: [Lit; 2],
    unseen: Option<usize>,
    home: PathBuf,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

pub(super) fn captures(server: &mut Server, lit: &Lit) {
    let size = Size2::<i32, Physical>::from((lit.width, lit.height));
    let onto = Onto {
        scale: f64::from(lit.scale) / 120.0,
        turn: lit.turn,
        flipped: lit.flipped,
        ..Onto::upright(lit.width, lit.height)
    };
    let wanted = server.captures_on(lit.spot().place, (lit.width, lit.height));
    for one in wanted {
        let mut cpu = PixmanRenderer::new().unwrap();
        let (id, pointer) = (one.id, one.pointer);
        let pictures = server.pictures(lit.at);
        let (ready, failed) = imported(&mut cpu, &pictures, &mut Textures::default(), &onto);
        assert_eq!((failed, pointer), (None, false));
        server.capture_begun(id);
        by_the_cpu(&mut cpu, &mut None, one, size, |frame| {
            captured::<PixmanRenderer>(frame, &ready, onto, pointer).map(drop)
        })
        .unwrap();
        server.captured(id, Duration::from_secs(1));
    }
}

fn same(taken: &Taken, seen: &Onscreen, (left, top): (u32, u32)) -> bool {
    let (width, height) = taken.size();
    (0..height).all(|y| {
        let row = taken.row(y).chunks_exact(4);
        (0..width).zip(row).all(|(x, dot)| {
            let at = ((left + x).cast_signed(), (top + y).cast_signed(), 1, 1);
            seen.at(at).to_le_bytes()[..3] == dot[..3]
        })
    })
}

fn dot(taken: &Taken, (x, y): (u32, u32)) -> [u8; 3] {
    let row = taken.row(y).as_chunks::<4>().0;
    let [blue, green, red, _] = row[x as usize];
    [blue, green, red]
}

fn read(path: &Path) -> Taken {
    read_if_whole(path).unwrap()
}

fn read_if_whole(path: &Path) -> Option<Taken> {
    let file = BufReader::new(File::open(path).unwrap());
    let mut file = png::Decoder::new(file).read_info().ok()?;
    let mut dots = vec![0; file.output_buffer_size()?];
    let told = file.next_frame(&mut dots).ok()?;
    let dots = dots
        .chunks_exact(3)
        .flat_map(|dot| [dot[2], dot[1], dot[0], 0]);
    Taken::new(told.width, told.height, dots.collect())
}

impl Stage {
    pub(super) fn new() -> Self {
        Self::with(right())
    }

    fn with(right: Lit) -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-shots-{}-{number}", std::process::id());
        let home = std::env::temp_dir().join(name);
        fs::create_dir_all(home.join("run")).unwrap();
        let mut server = server();
        server.offers_capture();
        server.keyboard(None);
        let lit = [left(), right];
        let spots = [lit[0].spot(), lit[1].spot()];
        server.screens_and_outputs(Some(&spots), Some(&lit));
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        let picture = studio.quartered(WINDOW.0, WINDOW.1);
        studio.gives(win.surface, picture);
        studio.settles(&mut server);
        Self {
            server,
            _app: studio,
            lit,
            unseen: None,
            home,
        }
    }

    fn begins(&mut self) -> Runs {
        let told = self.server.windows_told().into_iter();
        let windows = told.filter_map(|window| {
            let seen = window.seen?;
            let area = Area {
                x: seen.at.x.into(),
                y: seen.at.y.into(),
                width: seen.size.width.into(),
                height: seen.size.height.into(),
            };
            Some(Window {
                area,
                active: window.active,
            })
        });
        let windows = windows.collect();
        let (line, named) = self.welcomes();
        thread::spawn(move || bach_screenshot::serves(line, named, || Some(windows)))
    }

    pub(super) fn welcomes(
        &mut self,
    ) -> (UnixStream, impl Fn(&str) -> Option<OsString> + Send + use<>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        self.server.welcome(ours).unwrap();
        let home = self.home.clone();
        let named = move |name: &str| match name {
            "HOME" => Some(home.clone().into()),
            "XDG_RUNTIME_DIR" => Some(home.join("run").into()),
            "LANG" => Some(OsString::from("C")),
            _ => None,
        };
        (theirs, named)
    }

    pub(super) fn goes_on(&mut self) {
        hears_all(&mut self.server);
        for (screen, lit) in self.lit.clone().iter().enumerate() {
            if self.unseen != Some(screen) {
                captures(&mut self.server, lit);
            }
        }
        self.server.tick();
        self.server.flush().unwrap();
    }

    pub(super) fn sees(&self, screen: usize) -> Onscreen {
        let lit = upright(&self.lit[screen]);
        let shown = self.server.shown_beside(self.lit[screen].spot());
        let onto = Onto {
            scale: f64::from(lit.scale) / 120.0,
            ..Onto::upright(lit.width, lit.height)
        };
        let mut cpu = PixmanRenderer::new().unwrap();
        let kept = &mut Textures::default();
        pictures_onto::<_, Image<'static, 'static>>(&mut cpu, &shown, onto, kept).0
    }

    fn widths(&self, screen: usize) -> Vec<i32> {
        let there = placed(&self.server, self.lit[screen].spot());
        there
            .iter()
            .map(|(_, _, (width, _))| width.round() as i32)
            .collect()
    }

    pub(super) fn until(
        &mut self,
        what: &str,
        runs: &Runs,
        mut holds: impl FnMut(&mut Self) -> bool,
    ) {
        until(what, || {
            self.goes_on();
            if holds(self) {
                return Some(());
            }
            assert!(!runs.is_finished(), "it ended before {what}");
            None
        });
    }

    fn picks(&mut self) -> Runs {
        let runs = self.begins();
        self.until("the screens are frozen", &runs, Self::is_covered);
        runs
    }

    pub(super) fn covered(&self) -> [bool; 2] {
        [0, 1].map(|screen| {
            let wide = self.lit[screen].size.width.cast_signed();
            self.widths(screen).contains(&wide)
        })
    }

    pub(super) fn is_covered(&mut self) -> bool {
        self.covered() == [true; 2]
    }

    pub(super) fn makes_the_second_monitor_smaller(&mut self) {
        self.lit[1].scale = 240;
        self.lit[1].size = Size {
            width: 450,
            height: 600,
        };
        let spots = [self.lit[0].spot(), self.lit[1].spot()];
        let lit = self.lit.clone();
        self.server.screens_and_outputs(Some(&spots), Some(&lit));
    }

    pub(super) fn presses(&mut self, key: u32) {
        self.server.key(key, true);
        self.server.key(key, false);
    }

    fn moves_the_window_on(&mut self) {
        for down in [true, false] {
            for key in TO_THE_NEXT_SCREEN {
                self.server.key(key, down);
            }
        }
        self.goes_on();
    }

    pub(super) fn clicks(&mut self, button: u32) {
        self.server.button(MOUSE, button, true);
        self.server.button(MOUSE, button, false);
    }

    fn folder(&self) -> PathBuf {
        self.home.join("Pictures/Screenshots")
    }

    fn files(&self) -> Vec<PathBuf> {
        let there = fs::read_dir(self.folder()).into_iter().flatten();
        let mut files: Vec<_> = there.map(|file| file.unwrap().path()).collect();
        files.sort();
        files
    }

    fn has_a_card(&self, screen: usize) -> bool {
        self.widths(screen).contains(&(FULL_WIDTH as i32))
    }

    fn takes(&mut self, runs: &Runs, screen: usize) -> (PathBuf, Taken) {
        let before = self.files().len();
        self.until("the card is shown", runs, |stage| stage.has_a_card(screen));
        let files = self.files();
        assert_eq!(files.len(), before + 1);
        let file = files.last().unwrap().clone();
        let taken = read(&file);
        (file, taken)
    }

    fn clicks_the_card(&mut self, taken: &Taken, screen: usize, does: Does) {
        let lit = &self.lit[screen];
        let can = vec![Does::Picture, Does::Link, Does::Edit];
        let unit = lit.scale as f32 / 120.0;
        let title = Title::SavedAndCopied;
        let room = (lit.size.width as f32, lit.size.height as f32);
        let lines = Default::default();
        let card = Card::new(title, taken, lines, can, (unit, false), room);
        let (width, height) = card.size();
        let left = f64::from(lit.at.x) + f64::from(lit.size.width) - f64::from(width.ceil());
        let places = (0..height as i32).flat_map(|y| (0..width as i32).map(move |x| (x, y)));
        let mut places = places.map(|(x, y)| (f64::from(x) + 5.0, f64::from(y) + 5.0));
        let (x, y) = places.find(|at| card.at(*at) == Some(does)).unwrap();
        self.server.pointer_to(left + x, y);
        self.goes_on();
        self.clicks(LEFT);
    }

    fn draws(&mut self, runs: &Runs, taken: &Taken, screen: usize) {
        self.clicks_the_card(taken, screen, Does::Edit);
        let wide = self.lit[screen].size.width.cast_signed();
        self.until("the picture can be drawn on", runs, |stage| {
            stage.widths(screen).contains(&wide) && !stage.has_a_card(screen)
        });
    }

    pub(super) fn drags(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.server.pointer_to(from.0, from.1);
        self.server.button(MOUSE, LEFT, true);
        self.server
            .pointer_to((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        self.server.pointer_to(to.0, to.1);
        self.server.button(MOUSE, LEFT, false);
    }

    fn undoes(&mut self) {
        self.server.key(KEY_CTRL, true);
        self.presses(KEY_Z);
        self.server.key(KEY_CTRL, false);
    }

    fn asks(&mut self, reader: &mut Hand, kind: &str) -> File {
        let (clip, heard) = clip_on(reader, &mut self.server, &HELPER);
        assert!(selected(&heard, &clip).unwrap().contains(&kind.to_string()));
        let mut chosen = heard.iter().filter(|(_, opcode, _)| *opcode == SELECTION);
        let last = chosen.rfind(|(from, _, _)| *from == clip.device);
        let offer = super::wire::word(&last.unwrap().2, 0);
        let (reads, writes) = rustix::pipe::pipe().unwrap();
        rustix::pipe::fcntl_setpipe_size(&writes, PIPE).unwrap();
        let wire = &mut reader.app.easel.desk.wire;
        wire.send_file(offer, 0, &text(kind), writes.as_fd());
        drop(writes);
        File::from(reads)
    }

    fn pastes(&mut self, reader: &mut Hand, kind: &str, runs: &Runs) -> Vec<u8> {
        let mut reads = self.asks(reader, kind);
        let read = thread::spawn(move || {
            let mut bytes = Vec::new();
            reads.read_to_end(&mut bytes).unwrap();
            bytes
        });
        self.until("the paste", runs, |_| read.is_finished());
        read.join().unwrap()
    }
}

#[test]
fn the_mark_is_drawn_in_the_colours_of_the_theme() {
    for (mode, accent) in [("dark", [0xa8, 0xf0, 0x2f]), ("light", [0x9a, 0xd3, 0x1f])] {
        let mut stage = Stage::new();
        let own = stage.home.join(".config/bach");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("theme.kdl"), format!("version 1\nmode {mode}\n")).unwrap();
        let runs = stage.picks();
        let edge = (640 - WINDOW.0 / 2, 360);
        let edge = (edge.0.cast_signed(), edge.1, 1, 1);
        let [blue, green, red, _] = stage.sees(0).at(edge).to_le_bytes();
        let near = |(one, other): (u8, u8)| one.abs_diff(other) <= 10;
        assert!(
            [blue, green, red].into_iter().zip(accent).all(near),
            "{mode}"
        );
        stage.presses(ESCAPE);
        until("it gives up", || {
            stage.goes_on();
            runs.is_finished().then_some(())
        });
        assert_eq!(runs.join().unwrap(), Ok(()));
    }
}

#[test]
fn the_active_window_is_taken_with_enter_and_the_card_copies_it_or_its_path() {
    let mut stage = Stage::new();
    let before = stage.sees(0);
    let runs = stage.picks();
    let dimmed = stage.sees(0);
    let bright = |seen: &Onscreen| seen.at((640, 360, 1, 1));
    assert_eq!(bright(&dimmed), bright(&before));
    stage.presses(ENTER);
    let (file, taken) = stage.takes(&runs, 0);
    assert_eq!(taken.size(), WINDOW);
    let corner = (640 - WINDOW.0 / 2, 360 - WINDOW.1 / 2);
    assert!(same(&taken, &before, corner));
    let mut reader = Hand::new(&mut stage.server, "shot-reader");
    let png = stage.pastes(&mut reader, "image/png", &runs);
    assert!(png == fs::read(&file).unwrap());
    stage.clicks_the_card(&taken, 0, Does::Link);
    stage.goes_on();
    until("the link is copied", || {
        stage.goes_on();
        let mut reader = Hand::new(&mut stage.server, "shot-looker");
        let (clip, heard) = clip_on(&mut reader, &mut stage.server, &HELPER);
        let kinds = selected(&heard, &clip)?;
        kinds.contains(&"text/plain".to_string()).then_some(())
    });
    let path = stage.pastes(&mut reader, "text/plain", &runs);
    assert_eq!(path, file.as_os_str().as_encoded_bytes());
    assert!(stage.has_a_card(0));
    stage.clicks_the_card(&taken, 0, Does::Close);
    stage.until("the card is gone", &runs, |stage| !stage.has_a_card(0));
    assert!(!runs.is_finished());
    let (clip, _) = clip_on(&mut reader, &mut stage.server, &HELPER);
    copies(&mut reader, &clip, &["text/plain"]);
    until("it ends when another copies", || {
        stage.goes_on();
        runs.is_finished().then_some(())
    });
    assert_eq!(runs.join().unwrap(), Ok(()));
}

#[test]
fn a_monitor_is_taken_upright_however_it_is_turned_and_flipped() {
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let (width, height) = match turn {
                Turn::Right | Turn::Left => (900, 600),
                Turn::Upright | Turn::UpsideDown => (600, 900),
            };
            let mut stage = Stage::with(Lit {
                width,
                height,
                size: Size {
                    width: 600,
                    height: 900,
                },
                scale: 120,
                turn,
                flipped,
                ..right()
            });
            stage.moves_the_window_on();
            let before = stage.sees(1);
            stage.server.pointer_to(1290.0, 10.0);
            let runs = stage.picks();
            stage.presses(KEY_M);
            let (_, taken) = stage.takes(&runs, 1);
            assert_eq!(taken.size(), (600, 900));
            assert!(same(&taken, &before, (0, 0)), "{turn:?} {flipped}");
        }
    }
}

#[test]
fn a_drag_takes_a_region_of_a_scaled_screen_and_the_next_start_closes_the_card() {
    let mut stage = Stage::new();
    stage.moves_the_window_on();
    let before = stage.sees(1);
    let first = stage.picks();
    let (x, y) = (f64::from(stage.lit[1].at.x), 0.0);
    stage.server.pointer_to(x + 500.0, y + 500.0);
    stage.server.button(MOUSE, LEFT, true);
    stage.server.pointer_to(x + 100.0, y + 300.0);
    stage.goes_on();
    stage.server.button(MOUSE, LEFT, false);
    let (_, taken) = stage.takes(&first, 1);
    assert_eq!(taken.size(), (600, 300));
    assert!(same(&taken, &before, (150, 450)));
    stage.server.pointer_to(x + 10.0, y + 790.0);
    let second = stage.picks();
    assert!(!stage.has_a_card(1));
    until("the first gives the clipboard away", || {
        stage.goes_on();
        (!stage.has_a_card(1)).then_some(())
    });
    let third = stage.begins();
    until("a third start ends by itself", || {
        stage.goes_on();
        third.is_finished().then_some(())
    });
    assert_eq!(third.join().unwrap(), Ok(()));
    stage.server.pointer_to(x + 12.0, y + 780.0);
    stage.goes_on();
    stage.presses(KEY_M);
    let (_, taken) = stage.takes(&second, 1);
    assert_eq!(taken.size(), (900, 1200));
    assert!(same(&taken, &before, (0, 0)));
    until("the first ends once the second copied", || {
        stage.goes_on();
        first.is_finished().then_some(())
    });
    assert_eq!(first.join().unwrap(), Ok(()));
    assert_eq!(stage.files().len(), 2);
}

#[test]
fn escape_and_the_right_button_take_nothing_and_a_click_takes_the_window_under_it() {
    let mut stage = Stage::new();
    for ends in [0, 1] {
        let runs = stage.picks();
        if ends == 0 {
            stage.presses(ESCAPE);
        } else {
            stage.server.pointer_to(20.0, 20.0);
            stage.clicks(RIGHT);
        }
        until("it gives up", || {
            stage.goes_on();
            runs.is_finished().then_some(())
        });
        assert_eq!(runs.join().unwrap(), Ok(()));
        until("the screens are free", || {
            stage.goes_on();
            (stage.widths(0) == [WINDOW.0.cast_signed()]).then_some(())
        });
    }
    assert!(stage.files().is_empty());
    let runs = stage.picks();
    stage.server.pointer_to(20.0, 20.0);
    stage.server.pointer_to(640.0, 360.0);
    stage.goes_on();
    stage.clicks(LEFT);
    let (_, taken) = stage.takes(&runs, 0);
    assert_eq!(taken.size(), WINDOW);
    stage.clicks_the_card(&taken, 0, Does::Close);
    stage.until("the card is gone", &runs, |stage| !stage.has_a_card(0));
}

#[test]
fn nothing_is_taken_while_the_session_is_locked() {
    let mut stage = Stage::new();
    stage.server.offers_lock();
    let whole = stage.lit[0].size.width.cast_signed();
    for begins_locked in [false, true] {
        let before = (!begins_locked).then(|| stage.picks());
        let mut locker = Locker::new(&mut stage.server, "shots-locker");
        let (face, _) = locker.shows(&mut stage.server);
        stage.server.lock_shown();
        let runs = before.unwrap_or_else(|| stage.begins());
        stage.until("both screens are covered", &runs, |stage| {
            let panels = stage.server.shell.windows.panels();
            panels.iter().filter(|panel| panel.size.is_some()).count() == 2
        });
        let seen = placed(&stage.server, stage.lit[0].spot());
        assert_eq!(seen.iter().map(|one| one.0).collect::<Vec<_>>(), [face]);
        assert!(placed(&stage.server, stage.lit[1].spot()).is_empty());
        for key in [ENTER, KEY_M, ESCAPE] {
            stage.presses(key);
        }
        stage.server.pointer_to(640.0, 360.0);
        stage.clicks(LEFT);
        stage.clicks(RIGHT);
        for _ in 0..20 {
            stage.goes_on();
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!runs.is_finished());
        assert!(stage.files().is_empty());
        locker.hand.heard(&mut stage.server);
        assert_eq!(keys_heard(&mut locker.hand, &mut stage.server), 2);
        locker.unlocks(&mut stage.server);
        assert!(!stage.server.locked());
        stage.until("it is seen again", &runs, |stage| {
            stage.widths(0).contains(&whole)
        });
        stage.presses(ESCAPE);
        until("it gives up", || {
            stage.goes_on();
            runs.is_finished().then_some(())
        });
        assert_eq!(runs.join().unwrap(), Ok(()));
    }
    assert!(stage.files().is_empty());
}

#[test]
fn a_paste_that_began_is_finished_after_another_app_copied() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(KEY_M);
    let (file, _) = stage.takes(&runs, 0);
    let whole = fs::read(&file).unwrap();
    assert!(whole.len() > PIPE, "{}", whole.len());
    let mut reader = Hand::new(&mut stage.server, "slow-reader");
    let mut reads = stage.asks(&mut reader, "image/png");
    let mut first = [0; 1];
    stage.until("the paste begins", &runs, |_| {
        let mut line = [PollFd::new(&reads, PollFlags::IN)];
        poll(&mut line, Some(&Timespec::default())).unwrap() > 0
    });
    reads.read_exact(&mut first).unwrap();
    let (clip, _) = clip_on(&mut reader, &mut stage.server, &HELPER);
    copies(&mut reader, &clip, &["text/plain"]);
    stage.server.pointer_to(20.0, 700.0);
    stage.until("the card goes by itself", &runs, |stage| {
        !stage.has_a_card(0)
    });
    for _ in 0..20 {
        stage.goes_on();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!runs.is_finished());
    let mut rest = Vec::new();
    reads.read_to_end(&mut rest).unwrap();
    assert!([&first[..], &rest].concat() == whole);
    until("it ends after the paste", || {
        stage.goes_on();
        runs.is_finished().then_some(())
    });
    assert_eq!(runs.join().unwrap(), Ok(()));
}

#[test]
fn nothing_is_picked_when_one_monitor_gives_no_picture() {
    let mut stage = Stage::new();
    stage.unseen = Some(0);
    let runs = stage.begins();
    until("it ends", || {
        stage.goes_on();
        assert!(!stage.widths(1).contains(&600));
        runs.is_finished().then_some(())
    });
    assert!(runs.join().unwrap().is_err());
    assert!(stage.files().is_empty());
}

#[test]
fn a_monitor_that_gets_another_size_while_one_picks_ends_the_picking() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.makes_the_second_monitor_smaller();
    until("it gives up", || {
        stage.goes_on();
        runs.is_finished().then_some(())
    });
    assert_eq!(runs.join().unwrap(), Ok(()));
    assert!(stage.files().is_empty());
}

#[test]
fn a_picture_is_drawn_on_where_it_stands_and_becomes_a_second_file_and_the_copied_one() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(ENTER);
    let (first, taken) = stage.takes(&runs, 0);
    stage.draws(&runs, &taken, 0);
    let (left, top) = (640.0 - 150.0, 360.0 - 100.0);
    let at = |x: f64, y: f64| (left + x, top + y);
    stage.presses(KEY_B);
    stage.presses(KEY_3);
    stage.drags(at(20.0, 20.0), at(120.0, 80.0));
    let seen = |stage: &Stage, x: f64, y: f64| {
        let (x, y) = at(x, y);
        let dot = stage.sees(0).at((x as i32, y as i32, 1, 1));
        let [blue, green, red, _] = dot.to_le_bytes();
        [blue, green, red]
    };
    stage.until("the box is seen", &runs, |stage| {
        seen(stage, 20.0, 50.0) == GREEN
    });
    stage.presses(KEY_X);
    stage.drags(at(200.0, 60.0), at(290.0, 160.0));
    stage.undoes();
    let second = stage.begins();
    until("a start while one draws ends by itself", || {
        stage.goes_on();
        second.is_finished().then_some(())
    });
    assert_eq!(second.join().unwrap(), Ok(()));
    stage.presses(ENTER);
    stage.undoes();
    let (drawn, picture) = stage.takes(&runs, 0);
    let name = |path: &Path| path.file_stem().unwrap().to_str().unwrap().to_owned();
    assert_eq!(name(&drawn), format!("{}_drawn", name(&first)));
    assert_eq!(picture.size(), WINDOW);
    assert_eq!(dot(&picture, (20, 50)), GREEN);
    assert_eq!(dot(&picture, (70, 50)), dot(&taken, (70, 50)));
    assert_eq!(dot(&picture, (250, 110)), dot(&taken, (250, 110)));
    assert_eq!(dot(&read(&first), (20, 50)), dot(&taken, (20, 50)));
    let mut reader = Hand::new(&mut stage.server, "drawn-reader");
    let png = stage.pastes(&mut reader, "image/png", &runs);
    assert!(png == fs::read(&drawn).unwrap());
    stage.draws(&runs, &taken, 0);
    stage.until("the box is still there", &runs, |stage| {
        seen(stage, 20.0, 50.0) == GREEN
    });
    stage.presses(KEY_T);
    stage.presses(ESCAPE);
    stage.until("the card is back", &runs, |stage| stage.has_a_card(0));
    assert_eq!(stage.files().len(), 2);
    let lock = File::open(stage.home.join("run/bach-screenshot-wayland-0.lock")).unwrap();
    flock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    stage.clicks_the_card(&taken, 0, Does::Edit);
    for _ in 0..20 {
        stage.goes_on();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(stage.has_a_card(0) && !stage.widths(0).contains(&1280));
    assert!(!runs.is_finished());
}

#[test]
fn a_low_strip_can_be_drawn_on_and_with_all_undone_the_first_file_counts_again() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.drags((540.0, 670.0), (740.0, 700.0));
    let (first, taken) = stage.takes(&runs, 0);
    assert_eq!(taken.size(), (200, 30));
    stage.draws(&runs, &taken, 0);
    stage.presses(KEY_B);
    stage.drags((560.0, 675.0), (640.0, 695.0));
    stage.presses(ENTER);
    let (drawn, picture) = stage.takes(&runs, 0);
    assert_eq!(dot(&picture, (20, 15)), RED);
    let mut reader = Hand::new(&mut stage.server, "strip-reader");
    let png = stage.pastes(&mut reader, "image/png", &runs);
    assert!(png == fs::read(&drawn).unwrap());
    stage.draws(&runs, &picture, 0);
    stage.undoes();
    stage.presses(ENTER);
    stage.until("the card is back", &runs, |stage| stage.has_a_card(0));
    assert_eq!(stage.files().len(), 2);
    let png = stage.pastes(&mut reader, "image/png", &runs);
    assert!(png == fs::read(&first).unwrap());
}

#[test]
fn text_is_typed_on_a_picture_of_a_scaled_screen_and_escape_ends_only_the_text() {
    let mut stage = Stage::new();
    stage.moves_the_window_on();
    let runs = stage.picks();
    let x = f64::from(stage.lit[1].at.x);
    stage.server.pointer_to(x + 10.0, 10.0);
    stage.goes_on();
    stage.presses(KEY_M);
    let (_, taken) = stage.takes(&runs, 1);
    stage.draws(&runs, &taken, 1);
    stage.presses(KEY_T);
    for (y, ends) in [(200.0, ESCAPE), (400.0, ENTER)] {
        stage.server.pointer_to(x + 100.0, y);
        stage.clicks(LEFT);
        for key in [KEY_B, KEY_3, KEY_X] {
            stage.presses(key);
        }
        stage.presses(ends);
    }
    stage.presses(ENTER);
    let (_, picture) = stage.takes(&runs, 1);
    assert_eq!(picture.size(), (900, 1200));
    assert_eq!(dot(&picture, (156, 600)), RED);
    assert_eq!(dot(&picture, (156, 300)), dot(&taken, (156, 300)));
}

#[test]
fn a_drawing_is_kept_when_its_monitor_gets_another_size() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(ENTER);
    let (_, taken) = stage.takes(&runs, 0);
    stage.draws(&runs, &taken, 0);
    stage.presses(KEY_B);
    stage.drags((500.0, 300.0), (600.0, 400.0));
    stage.goes_on();
    stage.lit[0].scale = 240;
    stage.lit[0].size = Size {
        width: 640,
        height: 360,
    };
    let spots = [stage.lit[0].spot(), stage.lit[1].spot()];
    let lit = stage.lit.clone();
    stage.server.screens_and_outputs(Some(&spots), Some(&lit));
    let mut drawn = None;
    stage.until("the drawing is saved", &runs, |stage| {
        let files = stage.files();
        drawn = files.get(1).and_then(|file| read_if_whole(file));
        drawn.is_some()
    });
    assert_eq!(dot(&drawn.unwrap(), (10, 90)), RED);
}

fn bar((x, y): (f64, f64), (width, height): (f64, f64)) -> Bar {
    let faces = Faces::built_in().unwrap();
    let picture = Area {
        x,
        y,
        width,
        height,
    };
    Bar::new(&faces, "Done".into(), false, picture, (1280.0, 720.0))
}

fn on(bar: &Bar, press: Press) -> (f64, f64) {
    let mut places = (0..72).flat_map(|y| (0..128).map(move |x| (x * 10, y * 10)));
    let there = places.find(|(x, y)| bar.at((f64::from(*x), f64::from(*y))) == Some(press));
    let (x, y) = there.unwrap();
    (f64::from(x), f64::from(y))
}

#[test]
fn a_figure_is_pulled_moved_and_deleted_and_the_bar_is_dragged_out_of_the_way() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(ENTER);
    let (_, taken) = stage.takes(&runs, 0);
    stage.draws(&runs, &taken, 0);
    let at = |x: f64, y: f64| (490.0 + x, 260.0 + y);
    stage.presses(KEY_B);
    stage.presses(KEY_3);
    stage.drags(at(20.0, 20.0), at(120.0, 80.0));
    stage.server.key(KEY_SHIFT, true);
    stage.drags(at(120.0, 80.0), at(160.0, 180.0));
    stage.server.key(KEY_SHIFT, false);
    stage.drags(at(20.0, 50.0), at(50.0, 60.0));
    stage.presses(KEY_L);
    stage.drags(at(220.0, 50.0), at(280.0, 50.0));
    stage.presses(KEY_DELETE);
    let mut bar = bar((490.0, 260.0), (300.0, 200.0));
    let from = on(&bar, Press::Grip);
    let to = (from.0 + 40.0, from.1 - 440.0);
    let grip = bar.grip(from);
    stage.drags(from, to);
    bar.goes(to, grip);
    let undo = on(&bar, Press::Undo);
    stage.server.pointer_to(undo.0, undo.1);
    stage.clicks(LEFT);
    let grip = on(&bar, Press::Grip);
    stage.server.pointer_to(grip.0, grip.1);
    stage.clicks(LEFT);
    stage.clicks(LEFT);
    bar.goes_home();
    let done = on(&bar, Press::Done);
    stage.server.pointer_to(done.0, done.1);
    stage.clicks(LEFT);
    let (_, picture) = stage.takes(&runs, 0);
    for there in [(50, 100), (190, 100), (120, 30), (120, 170), (250, 50)] {
        assert_eq!(dot(&picture, there), GREEN, "{there:?}");
    }
    for there in [(20, 50), (120, 60), (120, 100), (160, 100), (210, 50)] {
        assert_eq!(dot(&picture, there), dot(&taken, there), "{there:?}");
    }
}

#[test]
fn a_text_loses_its_background_and_is_written_on_after_a_double_click() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(ENTER);
    let (_, taken) = stage.takes(&runs, 0);
    stage.draws(&runs, &taken, 0);
    let texts = [false, true].map(|plain| {
        stage.presses(KEY_T);
        let down = if plain {
            stage.presses(KEY_F);
            150
        } else {
            50
        };
        stage.server.pointer_to(520.0, 260.0 + f64::from(down));
        stage.clicks(LEFT);
        stage.presses(KEY_M);
        stage.presses(ENTER);
        stage.clicks(LEFT);
        stage.clicks(LEFT);
        for _ in 0..4 {
            stage.presses(KEY_M);
        }
        stage.presses(ENTER);
        down
    });
    stage.presses(ENTER);
    let (_, picture) = stage.takes(&runs, 0);
    let share = |down: u32, columns: std::ops::Range<u32>| {
        let dots = columns.flat_map(|x| (down - 15..down + 15).map(move |y| (x, y)));
        let changed = dots.filter(|at| dot(&picture, *at) != dot(&taken, *at));
        changed.count()
    };
    let [plate, plain] = texts.map(|down| share(down, 60..100));
    assert!(
        plate > 1100 && (200..900).contains(&plain),
        "{plate} {plain}"
    );
}

#[test]
fn a_bar_that_goes_home_from_the_middle_of_a_picture_draws_nothing_there() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.server.pointer_to(10.0, 10.0);
    stage.goes_on();
    stage.presses(KEY_M);
    let (_, taken) = stage.takes(&runs, 0);
    stage.draws(&runs, &taken, 0);
    stage.presses(KEY_P);
    let bar = bar((0.0, 0.0), (1280.0, 720.0));
    let from = on(&bar, Press::Grip);
    stage.drags(from, (from.0, from.1 - 300.0));
    stage.clicks(LEFT);
    stage.clicks(LEFT);
    let done = on(&bar, Press::Done);
    stage.server.pointer_to(done.0, done.1);
    stage.clicks(LEFT);
    stage.until("the card is back", &runs, |stage| stage.has_a_card(0));
    assert_eq!(stage.files().len(), 1);
}

#[test]
fn a_drawing_keeps_its_history_also_when_nothing_is_left_of_it() {
    let mut stage = Stage::new();
    let runs = stage.picks();
    stage.presses(ENTER);
    let (_, taken) = stage.takes(&runs, 0);
    let again = |stage: &mut Stage, does: &dyn Fn(&mut Stage), files: usize| {
        stage.draws(&runs, &taken, 0);
        does(stage);
        stage.presses(ENTER);
        stage.until("the card is back", &runs, |stage| stage.has_a_card(0));
        assert_eq!(stage.files().len(), files);
    };
    let draws = |stage: &mut Stage| {
        stage.presses(KEY_B);
        stage.drags((510.0, 280.0), (610.0, 340.0));
        stage.presses(KEY_DELETE);
    };
    again(&mut stage, &draws, 1);
    again(&mut stage, &Stage::undoes, 2);
    again(&mut stage, &Stage::undoes, 2);
    again(&mut stage, &Stage::undoes, 2);
}

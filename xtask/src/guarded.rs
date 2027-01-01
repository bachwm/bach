use std::collections::BTreeMap;
use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendFlags, recvmsg,
    sendmsg,
};
use rustix::process::{
    DumpableBehavior, PidfdFlags, PidfdGetfdFlags, getpid, pidfd_getfd, pidfd_open,
    set_dumpable_behavior,
};
use wayland_client::backend::{ReadEventsGuard, WaylandError};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::WlOutput,
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};

use crate::client::picture;
use crate::locker;
use field::{Field, Key, Then};

pub use field::keys_of;

mod field;
pub mod login;

pub const COMMAND: &str = "guarded-lock";
pub const SENT: &str = "guarded-lock: sent a password";
pub const LOCKED: &str = "guarded-lock: locked";
pub const OPEN: &str = "guarded-lock: the session is open";
pub const NUMBER: &str = "guarded-lock: lock ";
pub const GUARD: &str = "guarded-lock: the guard says ";
pub const UNLOCKS: &str = "guarded-lock: unlocks without being told";
pub const PICTURES: usize = 1;
pub const OTHER: &str = "guarded-lock: a key that types nothing";
pub const CONTRACT: &str = "guarded 1";
pub const SPEAKS: &str = "--speaks";
pub const TROUBLED: &str = "--trouble";
pub const PREPARED: &str = "guarded-lock: prepared";
pub const LINE_VARIABLE: &str = "BACH_LOCK_LINE";
const MESSAGE_MOST: usize = 1024;
const HANDLES_MOST: usize = 2;
pub const WELL_EVERY: Duration = Duration::from_secs(4);
const WIPED_AFTER: Duration = Duration::from_secs(30);
const LOOKS_EVERY: Duration = Duration::from_millis(50);
const BYTES: usize = 4;
const SQUARE: usize = 12;
const SQUARES_MOST: usize = 32;
const QUIET: [u8; BYTES] = [48, 32, 16, 0];
const CHECKING: [u8; BYTES] = [96, 64, 32, 0];
const WRONG: [u8; BYTES] = [32, 24, 96, 0];
const LETTER: [u8; BYTES] = [230, 230, 230, 0];

pub struct Line(OwnedFd);

pub enum Heard {
    Nothing,
    Said(String, Vec<OwnedFd>),
    Closed,
}

impl Line {
    pub fn handed(variable: &str) -> Result<Line, String> {
        let number: RawFd = std::env::var(variable)
            .ok()
            .and_then(|number| number.parse().ok())
            .ok_or_else(|| format!("{variable} names no handle; Bach starts this program"))?;
        pidfd_open(getpid(), PidfdFlags::empty())
            .and_then(|own| pidfd_getfd(own, number, PidfdGetfdFlags::empty()))
            .map(Line)
            .map_err(|e| format!("cannot take the line to Bach: {e}"))
    }

    pub fn says(&self, parts: &[&[u8]]) -> Result<(), String> {
        let parts: Vec<IoSlice<'_>> = parts.iter().map(|part| IoSlice::new(part)).collect();
        let mut nothing = SendAncillaryBuffer::default();
        sendmsg(&self.0, &parts, &mut nothing, SendFlags::NOSIGNAL)
            .map(drop)
            .map_err(|e| format!("cannot say anything on a line: {e}"))
    }

    pub fn hears(&self) -> Result<Heard, String> {
        let mut bytes = [0; MESSAGE_MOST];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(HANDLES_MOST))];
        let mut handed = RecvAncillaryBuffer::new(&mut space);
        let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
        let into = &mut [IoSliceMut::new(&mut bytes)];
        let length = match recvmsg(&self.0, into, &mut handed, flags) {
            Ok(came) => came.bytes,
            Err(Errno::AGAIN | Errno::INTR) => return Ok(Heard::Nothing),
            Err(Errno::CONNRESET) => return Ok(Heard::Closed),
            Err(e) => return Err(format!("cannot hear a line: {e}")),
        };
        let mut handles = Vec::new();
        for message in handed.drain() {
            if let RecvAncillaryMessage::ScmRights(came) = message {
                handles.extend(came);
            }
        }
        if length == 0 {
            return Ok(Heard::Closed);
        }
        let text = String::from_utf8_lossy(bytes.get(..length).unwrap_or_default()).into_owned();
        Ok(Heard::Said(text, handles))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Look {
    letters: usize,
    back: [u8; BYTES],
}

struct Screen {
    output: WlOutput,
    surface: WlSurface,
    lock_surface: ExtSessionLockSurfaceV1,
    size: Option<(usize, usize)>,
    shown: Option<WlBuffer>,
}

struct Shows {
    compositor: WlCompositor,
    shm: WlShm,
    lock: ExtSessionLockV1,
    screens: BTreeMap<u32, Screen>,
    keyboard: Option<WlKeyboard>,
    pressed: Vec<(u32, u32)>,
    look: Look,
    locked: bool,
    finished: bool,
    failed: Option<String>,
}

impl Shows {
    fn lights(&mut self, name: u32, output: WlOutput, handle: &QueueHandle<Shows>) {
        let surface = self.compositor.create_surface(handle, ());
        let lock_surface = self.lock.get_lock_surface(&surface, &output, handle, name);
        self.screens.insert(
            name,
            Screen {
                output,
                surface,
                lock_surface,
                size: None,
                shown: None,
            },
        );
    }

    fn looks(&mut self, look: Look, handle: &QueueHandle<Shows>) -> Result<(), String> {
        if look == self.look {
            return Ok(());
        }
        self.look = look;
        let names: Vec<u32> = self.screens.keys().copied().collect();
        names
            .into_iter()
            .try_for_each(|name| self.draws(name, handle))
    }

    fn draws(&mut self, name: u32, handle: &QueueHandle<Shows>) -> Result<(), String> {
        let look = self.look;
        let Some(screen) = self.screens.get_mut(&name) else {
            return Ok(());
        };
        let Some((width, height)) = screen.size else {
            return Ok(());
        };
        let whole = |size: usize| u32::try_from(size).map_err(|e| format!("too big: {e}"));
        let size = (whole(width)?, whole(height)?);
        let format = wl_shm::Format::Xrgb8888;
        let pixels = drawn(width, height, look);
        let (buffer, _) = picture(&self.shm, size, format, &pixels, handle)?;
        screen.surface.attach(Some(&buffer), 0, 0);
        screen.surface.damage(0, 0, i32::MAX, i32::MAX);
        screen.surface.commit();
        if let Some(before) = screen.shown.replace(buffer) {
            before.destroy();
        }
        Ok(())
    }

    fn goes_dark(&mut self, name: u32) {
        let Some(screen) = self.screens.remove(&name) else {
            return;
        };
        screen.lock_surface.destroy();
        screen.surface.destroy();
        if let Some(buffer) = screen.shown {
            buffer.destroy();
        }
        if screen.output.version() >= 3 {
            screen.output.release();
        }
    }
}

fn drawn(width: usize, height: usize, look: Look) -> Vec<u8> {
    let mut picture = look.back.repeat(width * height);
    let letters = look.letters.min(SQUARES_MOST);
    let from = (width / 2).saturating_sub(letters * SQUARE);
    for row in picture
        .chunks_mut((width * BYTES).max(1))
        .skip(height / 2)
        .take(SQUARE)
    {
        for letter in 0..letters {
            let left = from + letter * 2 * SQUARE;
            for dot in row.chunks_mut(BYTES).skip(left).take(SQUARE) {
                dot.copy_from_slice(&LETTER);
            }
        }
    }
    picture
}

struct Talk {
    bach: Line,
    guard: Line,
    field: Field,
    back: [u8; BYTES],
    serial: u32,
    typed: Instant,
}

impl Talk {
    fn hears_the_guard(&mut self) -> Result<bool, String> {
        loop {
            let said = match self.guard.hears()? {
                Heard::Nothing => return Ok(true),
                Heard::Closed => return Ok(false),
                Heard::Said(said, _) => said,
            };
            locker::say(&format!("{GUARD}{said}"));
            match said.split(' ').next() {
                Some("ask") => self.field.asked(true),
                Some("checking") => {
                    self.field.asked(false);
                    self.back = CHECKING;
                }
                Some("wrong" | "unable") => self.back = WRONG,
                Some("wait") => self.field.asked(false),
                _ => {}
            }
        }
    }

    fn hears_keys(&mut self, pressed: Vec<(u32, u32)>, now: Instant) -> Result<(), String> {
        self.forgets(now)?;
        pressed
            .into_iter()
            .try_for_each(|(serial, code)| self.hears_a_key(serial, code, now))
    }

    fn hears_a_key(&mut self, serial: u32, code: u32, now: Instant) -> Result<(), String> {
        self.serial = serial;
        self.typed = now;
        let key = Key::of(code);
        if key == Key::Other {
            locker::say(OTHER);
        }
        match self.field.pressed(key) {
            Then::Nothing => Ok(()),
            Then::Typing => {
                self.back = QUIET;
                self.guard.says(&[b"typing"])
            }
            Then::Empty => self.is_empty(),
            Then::Send => {
                self.guard.says(&[b"password ", self.field.typed()])?;
                self.field.wipes();
                locker::say(SENT);
                self.is_empty()
            }
        }
    }

    fn wiped_at(&self) -> Option<Instant> {
        (!self.field.typed().is_empty()).then(|| self.typed + WIPED_AFTER)
    }

    fn forgets(&mut self, now: Instant) -> Result<(), String> {
        if self.wiped_at().is_none_or(|wiped| now < wiped) {
            return Ok(());
        }
        self.field.wipes();
        self.is_empty()
    }

    fn rests(&self, well: Instant, now: Instant) -> Duration {
        self.wiped_at()
            .map_or(well, |wiped| wiped.min(well))
            .saturating_duration_since(now)
    }

    fn is_empty(&self) -> Result<(), String> {
        self.guard
            .says(&[format!("empty {}", self.serial).as_bytes()])
    }

    fn look(&self) -> Look {
        Look {
            letters: self.field.typed().len(),
            back: if self.field.is_void() {
                WRONG
            } else {
                self.back
            },
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    folder: Option<PathBuf>,
    contract: Option<String>,
    trouble: Option<String>,
}

pub fn wanted(words: &[String]) -> Result<Wanted, String> {
    let mut wanted = Wanted::default();
    for pair in words.chunks(2) {
        match pair {
            [flag, folder] if flag == locker::IN_A_FOLDER => {
                wanted.folder = Some(PathBuf::from(folder));
            }
            [flag, contract] if flag == SPEAKS => wanted.contract = Some(contract.clone()),
            [flag, trouble] if flag == TROUBLED => wanted.trouble = Some(trouble.clone()),
            _ => {
                return Err(format!(
                    "{COMMAND} takes only {} FOLDER, {SPEAKS} CONTRACT and {TROUBLED} TEXT",
                    locker::IN_A_FOLDER
                ));
            }
        }
    }
    Ok(wanted)
}

fn prepares(line: &Line, trouble: Option<&str>) -> Result<(), String> {
    if let Some(trouble) = trouble {
        line.says(&[b"trouble ", trouble.as_bytes()])?;
    }
    locker::say(PREPARED);
    line.says(&[b"ready"])
}

pub fn run(words: &[String]) -> Result<(), String> {
    let wanted = wanted(words)?;
    let _ = set_dumpable_behavior(DumpableBehavior::NotDumpable);
    let line = Line::handed(LINE_VARIABLE)?;
    let contract = wanted.contract.as_deref().unwrap_or(CONTRACT);
    line.says(&[contract.as_bytes()])?;
    if let Some(folder) = &wanted.folder {
        locker::says_into(folder);
    }
    match called(&line, wanted.trouble.as_deref())? {
        Some((wayland, guard)) => locks(line, wayland, guard, wanted.folder.as_deref()),
        None => Ok(()),
    }
}

pub fn called(line: &Line, trouble: Option<&str>) -> Result<Option<(OwnedFd, Line)>, String> {
    loop {
        waits(&[line.0.as_fd()], None)?;
        match line.hears()? {
            Heard::Nothing => {}
            Heard::Closed => return Ok(None),
            Heard::Said(said, handles) => match said.split_once(' ') {
                None if said == "prepare" => return prepares(line, trouble).map(|()| None),
                Some(("refused", spoken)) => return Err(format!("Bach speaks only {spoken}")),
                Some(("lock", number)) => {
                    locker::say(&format!("{NUMBER}{number}"));
                    let [wayland, guard] = <[OwnedFd; 2]>::try_from(handles)
                        .map_err(|came| format!("two handles were to come, not {}", came.len()))?;
                    return Ok(Some((wayland, Line(guard))));
                }
                _ => {}
            },
        }
    }
}

fn waits(lines: &[std::os::fd::BorrowedFd<'_>], longest: Option<Duration>) -> Result<(), String> {
    let mut polled: Vec<PollFd<'_>> = lines
        .iter()
        .map(|line| PollFd::from_borrowed_fd(*line, PollFlags::IN))
        .collect();
    let longest = longest.and_then(|longest| Timespec::try_from(longest).ok());
    match poll(&mut polled, longest.as_ref()) {
        Ok(_) | Err(Errno::INTR) => Ok(()),
        Err(e) => Err(format!("cannot wait for a line: {e}")),
    }
}

fn locks(bach: Line, wayland: OwnedFd, guard: Line, folder: Option<&Path>) -> Result<(), String> {
    let connection = Connection::from_socket(UnixStream::from(wayland)).map_err(|e| lost(&e))?;
    let (mut queue, mut shows) = begins(&connection)?;
    let handle = queue.handle();
    let begun = Instant::now();
    let mut talk = Talk {
        bach,
        guard,
        field: Field::new(),
        back: QUIET,
        serial: 0,
        typed: begun,
    };
    talk.is_empty()?;
    let mut well = begun;
    loop {
        queue.dispatch_pending(&mut shows).map_err(|e| lost(&e))?;
        if let Some(why) = shows.failed.take() {
            return Err(why);
        }
        if shows.finished {
            locker::say(OPEN);
            if shows.locked {
                shows.lock.unlock_and_destroy();
            } else {
                shows.lock.destroy();
            }
            return connection.flush().map_err(|e| lost(&e));
        }
        let now = Instant::now();
        talk.hears_keys(std::mem::take(&mut shows.pressed), now)?;
        if !talk.hears_the_guard()? || matches!(talk.bach.hears()?, Heard::Closed) {
            return Ok(());
        }
        if now >= well {
            talk.bach.says(&[b"well"])?;
            well = now + WELL_EVERY;
        }
        if let Some(asked) = folder.map(|folder| folder.join(locker::ASKED))
            && locker::is_asked_to_unlock(&asked)
        {
            locker::say(UNLOCKS);
            shows.lock.unlock_and_destroy();
        }
        shows.looks(talk.look(), &handle)?;
        connection.flush().map_err(|e| lost(&e))?;
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        let rests = talk.rests(well, Instant::now());
        let longest = folder.map_or(rests, |_| rests.min(LOOKS_EVERY));
        let socket = read.connection_fd();
        let lines = [socket, talk.bach.0.as_fd(), talk.guard.0.as_fd()];
        waits(&lines, Some(longest))?;
        reads(read)?;
    }
}

fn lost(e: &dyn std::fmt::Display) -> String {
    format!("lost the compositor: {e}")
}

fn reads(read: ReadEventsGuard) -> Result<(), String> {
    match read.read() {
        Ok(_) => Ok(()),
        Err(WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        Err(e) => Err(lost(&e)),
    }
}

fn begins(connection: &Connection) -> Result<(EventQueue<Shows>, Shows), String> {
    let (globals, queue) = registry_queue_init::<Shows>(connection)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    let handle = queue.handle();
    let missing = |e: wayland_client::globals::BindError| format!("something is not offered: {e}");
    let manager: ExtSessionLockManagerV1 = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let mut shows = Shows {
        compositor: globals.bind(&handle, 1..=4, ()).map_err(missing)?,
        shm: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        lock: manager.lock(&handle, ()),
        screens: BTreeMap::new(),
        keyboard: None,
        pressed: Vec::new(),
        look: Look {
            letters: 0,
            back: QUIET,
        },
        locked: false,
        finished: false,
        failed: None,
    };
    let _: WlSeat = globals.bind(&handle, 1..=5, ()).map_err(missing)?;
    let registry = globals.registry();
    for global in globals.contents().clone_list() {
        if global.interface == WlOutput::interface().name {
            let output = registry.bind(global.name, global.version.min(4), &handle, ());
            shows.lights(global.name, output, &handle);
        }
    }
    Ok((queue, shows))
}

impl Dispatch<WlRegistry, GlobalListContents> for Shows {
    fn event(
        shows: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let output = registry.bind(name, version.min(4), handle, ());
                shows.lights(name, output, handle);
            }
            wl_registry::Event::GlobalRemove { name } => shows.goes_dark(name),
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Shows {
    fn event(
        shows: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
            && has.contains(wl_seat::Capability::Keyboard)
            && shows.keyboard.is_none()
        {
            shows.keyboard = Some(seat.get_keyboard(handle, ()));
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Shows {
    fn event(
        shows: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            serial,
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            shows.pressed.push((serial, key));
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for Shows {
    fn event(
        shows: &mut Self,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => {
                shows.locked = true;
                locker::say(LOCKED);
            }
            ext_session_lock_v1::Event::Finished => shows.finished = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, u32> for Shows {
    fn event(
        shows: &mut Self,
        lock_surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        name: &u32,
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            lock_surface.ack_configure(serial);
            if let Some(screen) = shows.screens.get_mut(name) {
                screen.size = usize::try_from(width)
                    .ok()
                    .zip(usize::try_from(height).ok());
            }
            if let Err(why) = shows.draws(*name, handle) {
                shows.failed.get_or_insert(why);
            }
        }
    }
}

macro_rules! ignore {
    ($($interface:ty),*) => {
        $(
            impl Dispatch<$interface, ()> for Shows {
                fn event(
                    _: &mut Self,
                    _: &$interface,
                    _: <$interface as Proxy>::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                }
            }
        )*
    };
}

ignore!(
    WlCompositor,
    WlShm,
    WlShmPool,
    WlBuffer,
    WlSurface,
    WlOutput,
    ExtSessionLockManagerV1
);

#[cfg(test)]
mod tests {
    use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};

    use super::*;

    const A: u32 = 30;
    const B: u32 = 48;
    const ENTER: u32 = 28;

    pub fn pair() -> (Line, Line) {
        let flags = SocketFlags::CLOEXEC;
        let (one, other) =
            socketpair(AddressFamily::UNIX, SocketType::SEQPACKET, flags, None).unwrap();
        (Line(one), Line(other))
    }

    fn asked(typed: Instant) -> (Talk, Line, Line) {
        let (bach, its_bach) = pair();
        let (guard, its_guard) = pair();
        let mut field = Field::new();
        field.asked(true);
        let talk = Talk {
            bach: its_bach,
            guard: its_guard,
            field,
            back: QUIET,
            serial: 0,
            typed,
        };
        (talk, bach, guard)
    }

    pub fn told(line: &Line) -> Vec<String> {
        std::iter::from_fn(|| match line.hears().unwrap() {
            Heard::Said(said, _) => Some(said),
            Heard::Nothing | Heard::Closed => None,
        })
        .collect()
    }

    #[test]
    fn an_enter_that_comes_after_30_seconds_sends_nothing_of_what_was_typed() {
        let begun = Instant::now();
        let (mut talk, _bach, guard) = asked(begun);
        talk.hears_keys(vec![(1, A), (2, B)], begun).unwrap();
        assert_eq!(told(&guard), ["typing"]);
        talk.hears_keys(vec![(3, ENTER)], begun + WIPED_AFTER)
            .unwrap();
        assert_eq!(told(&guard), ["empty 2", "empty 3"]);

        let again = begun + WIPED_AFTER;
        talk.hears_keys(vec![(4, A), (5, B)], again).unwrap();
        let just_before = again + WIPED_AFTER.saturating_sub(Duration::from_millis(1));
        talk.hears_keys(vec![(6, ENTER)], just_before).unwrap();
        assert_eq!(told(&guard), ["typing", "password ab", "empty 6"]);
    }

    #[test]
    fn it_wakes_for_the_next_well_and_for_the_end_of_what_is_typed() {
        let begun = Instant::now();
        let (mut talk, _bach, _guard) = asked(begun);
        let seconds = Duration::from_secs_f32;
        let well = begun + WELL_EVERY;
        assert_eq!(talk.rests(well, begun), WELL_EVERY);
        assert_eq!(talk.rests(well, begun + seconds(3.5)), seconds(0.5));
        talk.hears_keys(vec![(1, A)], begun).unwrap();
        assert_eq!(talk.rests(well, begun + seconds(3.5)), seconds(0.5));
        let near = begun + seconds(28.5);
        assert_eq!(talk.rests(near + WELL_EVERY, near), seconds(1.5));
        assert_eq!(talk.rests(well, near), Duration::ZERO);
    }

    #[test]
    fn a_picture_has_one_square_for_each_letter_and_at_most_a_row_of_them() {
        let squares = |width: usize, letters: usize| {
            let look = Look {
                letters,
                back: QUIET,
            };
            let picture = drawn(width, 40, look);
            assert_eq!(picture.len(), width * 40 * BYTES);
            let lit = picture.chunks(BYTES).filter(|dot| *dot == LETTER).count();
            assert_eq!(lit % (SQUARE * SQUARE), 0);
            lit / (SQUARE * SQUARE)
        };
        for letters in 0..=SQUARES_MOST {
            assert_eq!(squares(1024, letters), letters);
        }
        assert_eq!(squares(1024, 511), SQUARES_MOST);
        assert!(squares(120, 511) <= 10);
        assert_eq!(squares(0, 5), 0);
    }

    #[test]
    fn each_word_with_what_it_takes_and_no_other_can_be_asked_for() {
        let words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_string()).collect()
        };
        assert_eq!(wanted(&[]), Ok(Wanted::default()));
        let all = [
            "--in",
            "/run/x",
            "--trouble",
            "no font",
            "--speaks",
            "guarded 2",
        ];
        assert_eq!(
            wanted(&words(&all)),
            Ok(Wanted {
                folder: Some(PathBuf::from("/run/x")),
                contract: Some("guarded 2".to_string()),
                trouble: Some("no font".to_string()),
            })
        );
        for wrong in [&["--in"][..], &["x"], &["--in", "a", "b"], &["x", "y"]] {
            assert!(wanted(&words(wrong)).is_err());
        }
    }
}

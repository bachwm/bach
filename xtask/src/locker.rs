use std::collections::BTreeMap;
use std::fs::{self};
use std::io::{BufRead, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::WlOutput,
    wl_pointer::{self, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_subcompositor::WlSubcompositor,
    wl_subsurface::WlSubsurface,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};

use crate::client::{self, connected, picture};
use crate::guarded::{self, Heard, Line};
use crate::guest::guarded::PASSWORD;

pub const LOCKED: &str = "wayland-lock: locked";
pub const FINISHED: &str = "wayland-lock: finished";
pub const UNLOCKED: &str = "wayland-lock: unlocked";
pub const SURFACE: &str = "wayland-lock: surface ";
pub const TELLS_KEYS: &str = "--tell-keys";
pub const IN_A_FOLDER: &str = "--in";
pub const SAID: &str = "said";
pub const ASKED: &str = "asked";
pub const RUNS: &str = "wayland-lock: process ";
pub const BESIDE: &str = "wayland-lock: beside process ";
pub const KEY: &str = "wayland-lock: key ";
pub const BUTTON: &str = "wayland-lock: button ";
pub const DOWN: &str = " down";
pub const UP: &str = " up";
pub const UNLOCK: &str = "unlock";
pub const PICTURES: usize = 3;
const LOCK_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);

static SAYS_IN: OnceLock<PathBuf> = OnceLock::new();

struct Face {
    surface: WlSurface,
    lock_surface: ExtSessionLockSurfaceV1,
    parts: Vec<(WlSurface, WlSubsurface)>,
    shown: Option<WlBuffer>,
}

struct Screen {
    output: WlOutput,
    face: Option<Face>,
}

#[derive(Default)]
struct Locker {
    compositor: Option<WlCompositor>,
    subcompositor: Option<WlSubcompositor>,
    shm: Option<WlShm>,
    dot: Option<WlBuffer>,
    manager: Option<ExtSessionLockManagerV1>,
    lock: Option<ExtSessionLockV1>,
    tells_keys: bool,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    screens: BTreeMap<u32, Screen>,
    finished: bool,
    unlocked: bool,
    locked: Arc<AtomicBool>,
    serial: Arc<AtomicU32>,
}

struct Unlocking;

impl Locker {
    fn face(&mut self, name: u32, handle: &QueueHandle<Self>) {
        let (Some(compositor), Some(lock)) = (&self.compositor, &self.lock) else {
            return;
        };
        let Some(screen) = self.screens.get_mut(&name) else {
            return;
        };
        if screen.face.is_some() {
            return;
        }
        let surface = compositor.create_surface(handle, ());
        let lock_surface = lock.get_lock_surface(&surface, &screen.output, handle, name);
        let mut parts = Vec::new();
        if let Some(subcompositor) = &self.subcompositor {
            for at in 1..i32::try_from(PICTURES).unwrap_or(1) {
                let part = compositor.create_surface(handle, ());
                let sub = subcompositor.get_subsurface(&part, &surface, handle, ());
                sub.set_position(at, at);
                parts.push((part, sub));
            }
        }
        screen.face = Some(Face {
            surface,
            lock_surface,
            parts,
            shown: None,
        });
    }

    fn show(&mut self, name: u32, width: u32, height: u32, handle: &QueueHandle<Self>) {
        let Some(shm) = self.shm.clone() else {
            return;
        };
        if self.dot.is_none() {
            self.dot = dark(&shm, (1, 1), handle);
        }
        let Some(dot) = &self.dot else {
            return;
        };
        let Some(face) = self
            .screens
            .get_mut(&name)
            .and_then(|screen| screen.face.as_mut())
        else {
            return;
        };
        let Some(buffer) = dark(&shm, (width, height), handle) else {
            return;
        };
        for (part, _) in &face.parts {
            part.attach(Some(dot), 0, 0);
            part.damage(0, 0, 1, 1);
            part.commit();
        }
        face.surface.attach(Some(&buffer), 0, 0);
        face.surface.damage(0, 0, i32::MAX, i32::MAX);
        face.surface.commit();
        if let Some(before) = face.shown.replace(buffer) {
            before.destroy();
        }
        say(&format!("{SURFACE}{width}x{height}"));
    }
}

fn dark(shm: &WlShm, size: (u32, u32), handle: &QueueHandle<Locker>) -> Option<WlBuffer> {
    match picture(shm, size, wl_shm::Format::Xrgb8888, &[], handle) {
        Ok((buffer, _)) => Some(buffer),
        Err(_) => {
            say("wayland-lock: cannot make a picture");
            None
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub tells_keys: bool,
    pub folder: Option<PathBuf>,
}

pub fn wanted(words: &[String]) -> Result<Wanted, String> {
    let mut wanted = Wanted::default();
    let mut words = words.iter().map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            TELLS_KEYS if !wanted.tells_keys => wanted.tells_keys = true,
            IN_A_FOLDER if wanted.folder.is_none() => {
                let folder = words
                    .next()
                    .ok_or_else(|| format!("wayland-lock needs a folder after {IN_A_FOLDER}"))?;
                wanted.folder = Some(PathBuf::from(folder));
            }
            _ => {
                return Err(format!(
                    "wayland-lock takes only {TELLS_KEYS} and {IN_A_FOLDER} FOLDER, each once"
                ));
            }
        }
    }
    Ok(wanted)
}

pub fn run(words: &[String]) -> Result<(), String> {
    let Wanted { tells_keys, folder } = wanted(words)?;
    let guarded = std::env::var_os(guarded::LINE_VARIABLE).is_some();
    let called = if guarded { called()? } else { None };
    if guarded && called.is_none() {
        return Ok(());
    }
    if let Some(folder) = &folder {
        says_into(folder);
    }
    let (connection, lines) = match called {
        Some((bach, wayland, guard)) => {
            let connection = Connection::from_socket(UnixStream::from(wayland))
                .map_err(|e| format!("lost the compositor: {e}"))?;
            (connection, Some((bach, guard)))
        }
        None => (connected()?, None),
    };
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut locker = Locker {
        tells_keys,
        ..Locker::default()
    };
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut locker)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    let manager = locker
        .manager
        .clone()
        .ok_or("the compositor offers no ext_session_lock_manager_v1")?;
    if locker.compositor.is_none() || locker.shm.is_none() || locker.subcompositor.is_none() {
        return Err(
            "the compositor offers no wl_compositor, no wl_subcompositor or no wl_shm".to_string(),
        );
    }
    let lock = manager.lock(&handle, ());
    locker.lock = Some(lock.clone());
    let names: Vec<u32> = locker.screens.keys().copied().collect();
    for name in names {
        locker.face(name, &handle);
    }
    let asked = folder.map(|folder| folder.join(ASKED));
    match lines {
        Some((bach, guard)) => {
            let serial = Arc::clone(&locker.serial);
            std::thread::spawn(move || {
                if let Err(why) = talks(&bach, &guard, &serial, asked.as_deref()) {
                    say(&format!("wayland-lock: {why}"));
                }
            });
        }
        None => listen(
            connection.clone(),
            lock.clone(),
            Arc::clone(&locker.locked),
            handle,
            asked,
        ),
    }
    loop {
        if let Err(e) = queue.blocking_dispatch(&mut locker) {
            let lost = format!("lost the compositor: {e}");
            say(&format!("wayland-lock: {lost}"));
            return Err(lost);
        }
        if locker.unlocked {
            say(UNLOCKED);
            return Ok(());
        }
        if locker.finished && guarded {
            match locker.locked.load(Ordering::Acquire) {
                true => lock.unlock_and_destroy(),
                false => lock.destroy(),
            }
            say(UNLOCKED);
            return connection
                .flush()
                .map_err(|e| format!("lost the compositor: {e}"));
        }
        if locker.finished {
            return Err("the compositor refused the lock".to_string());
        }
    }
}

fn called() -> Result<Option<(Line, OwnedFd, Line)>, String> {
    let bach = Line::handed(guarded::LINE_VARIABLE)?;
    bach.says(&[guarded::CONTRACT.as_bytes()])?;
    let called = guarded::called(&bach, None)?;
    Ok(called.map(|(wayland, guard)| (bach, wayland, guard)))
}

fn talks(
    bach: &Line,
    guard: &Line,
    serial: &AtomicU32,
    asked: Option<&Path>,
) -> Result<(), String> {
    let is_empty = || {
        let serial = serial.load(Ordering::Acquire);
        guard.says(&[format!("empty {serial}").as_bytes()])
    };
    is_empty()?;
    let mut well = Instant::now();
    let (mut may_send, mut wants) = (false, false);
    loop {
        match guard.hears()? {
            Heard::Said(said, _) => may_send = said == "ask",
            Heard::Closed => return Ok(()),
            Heard::Nothing => {}
        }
        if Instant::now() >= well {
            bach.says(&[b"well"])?;
            well = Instant::now() + guarded::WELL_EVERY;
        }
        wants |= asked.is_some_and(is_asked_to_unlock);
        if wants && may_send {
            guard.says(&[b"password ", PASSWORD.as_bytes()])?;
            is_empty()?;
            (may_send, wants) = (false, false);
        }
        std::thread::sleep(POLL);
    }
}

pub fn says_into(folder: &Path) {
    let said = folder.join(SAID);
    let before = fs::read_to_string(&said).ok();
    let before = before.as_deref().and_then(last_process);
    let _ = SAYS_IN.set(said);
    say(&format!("{RUNS}{}", std::process::id()));
    if let Some(process) = before.filter(|process| still_runs(*process)) {
        say(&format!("{BESIDE}{process}"));
    }
}

fn last_process(said: &str) -> Option<u32> {
    let mut lines = said.lines().rev();
    lines.find_map(|line| line.strip_prefix(RUNS)?.parse().ok())
}

fn still_runs(process: u32) -> bool {
    fs::read_to_string(format!("/proc/{process}/stat")).is_ok_and(|stat| {
        stat.rsplit_once(") ")
            .is_some_and(|(_, state)| !state.starts_with(['Z', 'X']))
    })
}

fn listen(
    connection: Connection,
    lock: ExtSessionLockV1,
    locked: Arc<AtomicBool>,
    handle: QueueHandle<Locker>,
    asked: Option<PathBuf>,
) {
    std::thread::spawn(move || {
        if !asked.map_or_else(asked_by_line, |file| asked_by_file(&file)) {
            return;
        }
        if let Err(why) = unlock(&connection, &lock, &locked, &handle) {
            say(&format!("wayland-lock: cannot unlock: {why}"));
            std::process::exit(1);
        }
    });
}

fn asked_by_line() -> bool {
    std::io::stdin()
        .lock()
        .lines()
        .map_while(Result::ok)
        .any(|line| line.trim() == UNLOCK)
}

fn asked_by_file(file: &Path) -> bool {
    while !is_asked_to_unlock(file) {
        std::thread::sleep(POLL);
    }
    true
}

pub fn is_asked_to_unlock(file: &Path) -> bool {
    fs::read_to_string(file).is_ok_and(|asked| asked.trim() == UNLOCK)
        && fs::remove_file(file).is_ok()
}

fn unlock(
    connection: &Connection,
    lock: &ExtSessionLockV1,
    locked: &AtomicBool,
    handle: &QueueHandle<Locker>,
) -> Result<(), String> {
    let until = Instant::now() + LOCK_WAIT;
    while !locked.load(Ordering::Acquire) {
        if Instant::now() >= until {
            return Err(format!(
                "the compositor did not say locked within {} seconds",
                LOCK_WAIT.as_secs()
            ));
        }
        std::thread::sleep(POLL);
    }
    lock.unlock_and_destroy();
    connection.display().sync(handle, Unlocking);
    connection
        .flush()
        .map_err(|e| format!("lost the compositor: {e}"))
}

impl Dispatch<WlCallback, Unlocking> for Locker {
    fn event(
        locker: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &Unlocking,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            locker.unlocked = true;
        }
    }
}

pub fn say(line: &str) {
    client::say(line);
    if let Some(file) = SAYS_IN.get() {
        let said = fs::OpenOptions::new().create(true).append(true).open(file);
        if let Ok(mut said) = said {
            let _ = writeln!(said, "{line}");
        }
    }
}

impl Dispatch<WlRegistry, ()> for Locker {
    fn event(
        locker: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    locker.compositor = Some(registry.bind(name, version.min(4), handle, ()));
                }
                "wl_shm" => locker.shm = Some(registry.bind(name, 1, handle, ())),
                "wl_subcompositor" => {
                    locker.subcompositor = Some(registry.bind(name, 1, handle, ()));
                }
                "ext_session_lock_manager_v1" => {
                    locker.manager = Some(registry.bind(name, 1, handle, ()));
                }
                "wl_seat" if locker.tells_keys => {
                    registry.bind::<WlSeat, _, _>(name, version.min(5), handle, ());
                }
                "wl_output" => {
                    let output: WlOutput = registry.bind(name, version.min(4), handle, ());
                    locker.screens.insert(name, Screen { output, face: None });
                    locker.face(name, handle);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(screen) = locker.screens.remove(&name) {
                    if let Some(face) = screen.face {
                        for (part, sub) in face.parts {
                            sub.destroy();
                            part.destroy();
                        }
                        face.lock_surface.destroy();
                        face.surface.destroy();
                        if let Some(buffer) = face.shown {
                            buffer.destroy();
                        }
                    }
                    if screen.output.version() >= 3 {
                        screen.output.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Locker {
    fn event(
        locker: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            if has.contains(wl_seat::Capability::Keyboard) && locker.keyboard.is_none() {
                locker.keyboard = Some(seat.get_keyboard(handle, ()));
            }
            if has.contains(wl_seat::Capability::Pointer) && locker.pointer.is_none() {
                locker.pointer = Some(seat.get_pointer(handle, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Locker {
    fn event(
        _: &mut Self,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Enter { serial, .. } = event {
            pointer.set_cursor(serial, None, 0, 0);
        } else if let wl_pointer::Event::Button {
            button,
            state: WEnum::Value(state),
            ..
        } = event
        {
            let moved = match state {
                wl_pointer::ButtonState::Pressed => DOWN,
                wl_pointer::ButtonState::Released => UP,
                _ => return,
            };
            say(&format!("{BUTTON}{button}{moved}"));
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Locker {
    fn event(
        locker: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            serial,
            key,
            state: WEnum::Value(state),
            ..
        } = event
        {
            let moved = match state {
                wl_keyboard::KeyState::Pressed => DOWN,
                wl_keyboard::KeyState::Released => UP,
                _ => return,
            };
            locker.serial.store(serial, Ordering::Release);
            say(&format!("{KEY}{key}{moved}"));
        }
    }
}

impl Dispatch<ExtSessionLockV1, ()> for Locker {
    fn event(
        locker: &mut Self,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => {
                locker.locked.store(true, Ordering::Release);
                say(LOCKED);
            }
            ext_session_lock_v1::Event::Finished => {
                say(FINISHED);
                locker.finished = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, u32> for Locker {
    fn event(
        locker: &mut Self,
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
            locker.show(*name, width, height, handle);
        }
    }
}

macro_rules! ignore {
    ($($interface:ty),*) => {
        $(
            impl Dispatch<$interface, ()> for Locker {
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
    WlSubcompositor,
    WlSubsurface,
    ExtSessionLockManagerV1
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_the_lock_program_are_read_and_anything_else_is_refused() {
        let read = |text: &str| {
            let words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
            wanted(&words)
        };
        assert_eq!(read(""), Ok(Wanted::default()));
        let both = Wanted {
            tells_keys: true,
            folder: Some(PathBuf::from("/run/told")),
        };
        assert_eq!(read("--tell-keys --in /run/told"), Ok(both));
        for wrong in [
            "--in",
            "--keys",
            "--tell-keys --tell-keys",
            "--in a --in b",
            "unlock",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_lock_program_knows_the_one_before_it_and_whether_that_still_runs() {
        assert_eq!(last_process(""), None);
        assert_eq!(last_process("wayland-lock: locked\n"), None);
        let said = "wayland-lock: process 4\nwayland-lock: process 41\nwayland-lock: locked\n";
        assert_eq!(last_process(said), Some(41));
        assert!(still_runs(std::process::id()));
        assert!(!still_runs(u32::MAX));
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        let since = Instant::now();
        while still_runs(ended.id()) {
            assert!(since.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(Path::new(&format!("/proc/{}", ended.id())).exists());
        assert!(ended.wait().unwrap().success());
    }

    #[test]
    fn a_lock_program_is_asked_to_unlock_once_by_a_file_that_it_takes_away() {
        let folder = std::env::temp_dir().join(format!("xtask-locker-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join(ASKED);
        fs::write(&file, "something else").unwrap();
        let watched = file.clone();
        let (tells, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || tells.send(asked_by_file(&watched)));
        assert!(told.recv_timeout(POLL * 3).is_err());
        fs::write(&file, UNLOCK).unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(true));
        assert!(!file.exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}

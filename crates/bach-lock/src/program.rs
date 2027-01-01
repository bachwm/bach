use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use bach_kit::hands::Hands;
use bach_kit::window::{flushed, listens, lost, waits};
use bach_locale::{Dates, Texts};
use bach_secret::Secret;
use rustix::event::PollFlags;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, EventQueue, Proxy};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::ExtSessionLockV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;

use crate::clock::{Clock, Minutes};
use crate::front::Front;
use crate::lines::{Heard, Line};
use crate::look::{Backdrop, Faces, Scene};
use crate::screens::{Offers, Screens};

const WELL_EVERY: Duration = Duration::from_secs(4);
const HIDDEN_AFTER: Duration = Duration::from_secs(3);

pub type Named<'a> = &'a dyn Fn(&str) -> Option<OsString>;

pub struct Given {
    backdrop: Backdrop,
    texts: Rc<Texts>,
    clock: Clock,
}

impl Given {
    pub fn new(named: Named<'_>, texts: &Rc<Texts>, backdrop: Backdrop) -> Self {
        let zone = named("TZ");
        Self {
            backdrop,
            texts: Rc::clone(texts),
            clock: Clock::local(zone.as_deref().and_then(OsStr::to_str), Dates::named(named)),
        }
    }
}

pub fn a_secret() -> Secret {
    let (typed, stays) = Secret::new();
    if let Err(error) = stays {
        let _ = writeln!(
            io::stderr(),
            "a password may get into the swap space for a moment: {error}"
        );
    }
    typed
}

pub fn shows(
    bach: &Line,
    wayland: OwnedFd,
    front: Box<dyn Front>,
    given: Given,
) -> Result<(), String> {
    let wayland = Connection::from_socket(UnixStream::from(wayland)).map_err(lost)?;
    let (mut queue, mut program) = begins(&wayland, front, given)?;
    let handle = queue.handle();
    let minutes = Minutes::begin()?;
    let mut well = Instant::now();
    loop {
        queue.dispatch_pending(&mut program).map_err(lost)?;
        if program.finished {
            return program.ends(&wayland);
        }
        let now = Instant::now();
        if !program.front.hears_the_guard(now)? || !program.hears_bach(bach)? {
            return Ok(());
        }
        if now >= well {
            bach.says(&[b"well"])?;
            well = now + WELL_EVERY;
        }
        if let Some(asked) = program.front.asks_bach() {
            bach.says(&[asked.as_bytes()])?;
        }
        minutes.passes()?;
        program.goes_on(now)?;
        let (scene, holds_until) = program.scene(now);
        program.screens.shows(&scene, &handle)?;
        let others = [bach.as_fd(), program.front.guard(), minutes.as_fd()];
        let others = others.map(|line| (line, PollFlags::IN));
        listens(&wayland, &queue, others, Some(holds_until.min(well)))?;
    }
}

fn begins(
    wayland: &Connection,
    front: Box<dyn Front>,
    given: Given,
) -> Result<(EventQueue<Program>, Program), String> {
    let (globals, queue) =
        registry_queue_init(wayland).map_err(|error| format!("Bach did not answer: {error}"))?;
    let handle = queue.handle();
    let missing = |error| format!("Bach does not offer all that a lock needs: {error}");
    let manager: ExtSessionLockManagerV1 = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let offers = Offers {
        compositor: globals.bind(&handle, 4..=6, ()).map_err(missing)?,
        shm: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        viewporter: globals.bind(&handle, 1..=1, ()).ok(),
        fractions: globals.bind(&handle, 1..=1, ()).ok(),
    };
    let faces = Rc::new(Faces::built_in().ok_or("the built-in font cannot be read")?);
    let mut program = Program {
        lock: manager.lock(&handle, ()),
        locked: false,
        finished: false,
        screens: Screens::new(
            offers,
            Rc::clone(&faces),
            given.texts,
            Rc::new(given.backdrop),
        ),
        shapes: globals.bind(&handle, 1..=1, ()).ok(),
        hands: Hands::default(),
        moved: None,
        front,
        clock: given.clock,
        faces,
    };
    let _: WlSeat = globals.bind(&handle, 1..=9, ()).map_err(missing)?;
    let outputs = globals.contents().clone_list();
    for global in outputs
        .into_iter()
        .filter(|global| global.interface == WlOutput::interface().name)
    {
        let version = global.version.min(4);
        let output = globals.registry().bind(global.name, version, &handle, ());
        let Program { screens, lock, .. } = &mut program;
        screens.comes(global.name, output, lock, &handle);
    }
    Ok((queue, program))
}

pub struct Program {
    pub(crate) lock: ExtSessionLockV1,
    pub(crate) locked: bool,
    pub(crate) finished: bool,
    pub(crate) screens: Screens,
    pub(crate) shapes: Option<WpCursorShapeManagerV1>,
    pub(crate) hands: Hands<()>,
    pub(crate) moved: Option<Instant>,
    pub(crate) front: Box<dyn Front>,
    clock: Clock,
    faces: Rc<Faces>,
}

impl Program {
    pub(crate) fn hears_a_key(&mut self, serial: u32, code: u32, now: Instant) {
        self.front.is_pressed(serial, code, now);
        if self.moved.is_some() {
            self.hides();
        }
    }

    fn hides(&mut self) {
        self.moved = None;
        self.hands.hides();
    }

    pub(crate) fn is_on_a_screen(&mut self) {
        if self.moved.is_some() {
            self.hands.points(Shape::Default);
        } else {
            self.hands.hides();
        }
    }

    fn moves(&mut self, now: Instant) {
        self.moved = Some(now);
        self.hands.points(Shape::Default);
    }

    pub(crate) fn has_the_pointer(&mut self, now: Instant) {
        self.moves(now);
        self.front.is_pointed_at(self.screens.spot(self.hands.at));
    }

    pub(crate) fn is_clicked(&mut self, now: Instant) {
        let was_seen = self.moved.is_some();
        self.moves(now);
        if was_seen {
            let spot = self.screens.spot(self.hands.at);
            self.front.is_clicked(spot, now);
        }
    }

    fn hides_at(&self) -> Option<Instant> {
        self.moved.map(|moved| moved + HIDDEN_AFTER)
    }

    fn hears_bach(&mut self, bach: &Line) -> Result<bool, String> {
        match bach.hears()? {
            Heard::Nothing => {}
            Heard::Closed => return Ok(false),
            Heard::Said(said, handles) => {
                if let Some(backdrop) = self.front.hears_bach(&said, handles) {
                    self.screens.has_a_backdrop(backdrop);
                }
            }
        }
        Ok(true)
    }

    fn ends(mut self, wayland: &Connection) -> Result<(), String> {
        self.front.ends();
        if self.locked {
            self.lock.unlock_and_destroy();
        } else {
            self.lock.destroy();
        }
        while !flushed(wayland)? {
            waits(&[(wayland.as_fd(), PollFlags::OUT)], None)?;
        }
        Ok(())
    }

    fn goes_on(&mut self, now: Instant) -> Result<(), String> {
        if self.hides_at().is_some_and(|at| now >= at) {
            self.hides();
        }
        let spot = self.moved.and_then(|_| self.screens.spot(self.hands.at));
        self.front.is_under_the_pointer(spot);
        self.front.goes_on(now)
    }

    fn scene(&self, now: Instant) -> (Scene, Instant) {
        let reads = self.clock.reads(SystemTime::now(), &self.faces);
        let (field, login) = self.front.shows(now);
        let scene = Scene {
            clock: reads.time.digits,
            beside: reads.time.beside,
            date: reads.date,
            field,
            login,
        };
        let changes = self.front.changes_at(now);
        let hides = self.hides_at();
        (scene, hides.map_or(changes, |hides| hides.min(changes)))
    }
}

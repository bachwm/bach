use std::env;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use bach_kit::hands::Hands;
use bach_kit::keyboard::Keyboard;
use bach_kit::keys::{Goes, Moves, Pressed};
use bach_kit::look::Faces;
use bach_kit::window::{Camera, Shot, listens, lost};
use bach_locale::Texts;
use bach_theme::{Followed, Part};
use rustix::fs::{FlockOperation, flock};
use tiny_skia::{Color, Pixmap};
use wayland_client::globals::{BindError, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::{Connection, EventQueue, QueueHandle};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use crate::act::{Act, others};
use crate::pane::{Pane, Place};
use crate::panel::{Does, Look, Panel};
use crate::talk::{Open, Session};
use crate::veil::veiled;

const NAME: &str = "bach-logout";
const VEILS_WITHIN: Duration = Duration::from_millis(700);
const ANSWERS_EVERY: Duration = Duration::from_millis(20);
const LOOKS_EVERY: Duration = Duration::from_millis(200);
const NAMES_AFTER: Duration = Duration::from_millis(1500);
const OTHERS_WITHIN: Duration = Duration::from_secs(2);
const UNKNOWN_UNIT: f32 = 2.0;
const COVERS: f32 = 0.9;

type Named = dyn Fn(&str) -> Option<OsString>;

pub struct World {
    pub session: Box<dyn Fn() -> Result<Session, String>>,
    pub others: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    pub runs: Box<dyn Fn(Act) -> Result<(), String>>,
}

struct Bound {
    compositor: WlCompositor,
    shell: ZwlrLayerShellV1,
    viewporter: WpViewporter,
    shm: WlShm,
}

pub struct Program {
    bound: Bound,
    texts: Texts,
    look: Look,
    camera: Option<Camera>,
    pub(crate) shapes: Option<WpCursorShapeManagerV1>,
    pub(crate) keyboard: Keyboard,
    pub(crate) hands: Hands<Place>,
    pub(crate) shot: Option<Shot>,
    output: Option<WlOutput>,
    curtain: Option<Pane>,
    front: Option<Pane>,
    panel: Panel,
    veil: Option<Pixmap>,
    late: Instant,
    unit: f32,
    held: Option<Does>,
    has_turned: bool,
    picked: Option<Does>,
    room: (u32, u32),
    is_shown: bool,
    is_lost: bool,
}

pub fn run() -> Result<(), String> {
    let wayland = Connection::connect_to_env()
        .map_err(|error| format!("there is no session to log out of: {error}"))?;
    let world = World {
        session: Box::new(|| {
            let socket = env::var_os("BACH_SOCKET").filter(|path| !path.is_empty());
            Session::reached(socket.ok_or("this session is not one of Bach")?.as_ref())
        }),
        others: Arc::new(others),
        runs: Box::new(Act::runs),
    };
    asks(&wayland, &|name| env::var_os(name), &world)
}

pub fn serves(line: UnixStream, named: &Named, world: &World) -> Result<(), String> {
    let wayland = Connection::from_socket(line).map_err(lost)?;
    asks(&wayland, named, world)
}

fn only_one(named: &Named) -> Result<Option<Option<File>>, String> {
    let Some(folder) = named("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return Ok(Some(None));
    };
    let display = named("WAYLAND_DISPLAY").map(PathBuf::from);
    let display = display.as_ref().and_then(|display| display.file_name());
    let mut name = OsString::from(format!("{NAME}-"));
    name.push(display.unwrap_or("wayland-0".as_ref()));
    name.push(".lock");
    let path = folder.join(name);
    let own = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let ours = flock(&own, FlockOperation::NonBlockingLockExclusive).is_ok();
    Ok(ours.then_some(Some(own)))
}

fn asks(wayland: &Connection, named: &Named, world: &World) -> Result<(), String> {
    let Some(_own) = only_one(named)? else {
        return Ok(());
    };
    let (queue, program) = begins(wayland, named)?;
    let mut stage = Stage {
        wayland,
        queue,
        program,
    };
    let Some(act) = stage.picks(world)? else {
        return Ok(());
    };
    stage.clears()?;
    let done = match act {
        Act::Lock | Act::Sleep => (world.runs)(act),
        Act::LogOut | Act::Restart | Act::ShutDown => stage.leaves(act, world),
    };
    if let Err(why) = &done {
        let (texts, faces) = (&stage.program.texts, &stage.program.look.faces);
        let panel = Panel::trouble(act, why, texts, faces);
        stage.program.turns_to(panel);
        stage.waits(None)?;
    }
    done
}

fn begins(wayland: &Connection, named: &Named) -> Result<(EventQueue<Program>, Program), String> {
    let (globals, queue) = registry_queue_init(wayland).map_err(lost)?;
    let handle = queue.handle();
    let missing =
        |error: BindError| format!("the session does not offer what a menu needs: {error}");
    let _seat: WlSeat = globals.bind(&handle, 1..=9, ()).map_err(missing)?;
    for global in globals.contents().clone_list() {
        if global.interface == "wl_output" {
            let _: WlOutput = globals.registry().bind(global.name, 1, &handle, ());
        }
    }
    let mut theme = Followed::named(named);
    theme.looks(|problem| {
        let _ = writeln!(io::stderr(), "{NAME}: {problem}");
    });
    let texts = Texts::of_the_logout(named);
    let mut program = Program {
        bound: Bound {
            compositor: globals.bind(&handle, 4..=5, ()).map_err(missing)?,
            shell: globals.bind(&handle, 1..=4, ()).map_err(missing)?,
            viewporter: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
            shm: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        },
        panel: Panel::row(&texts),
        texts,
        look: Look {
            faces: Faces::built_in().ok_or("the built-in font cannot be read")?,
            colours: theme.colours_of(Part::Windows),
        },
        camera: Camera::bound(&globals, &handle).ok(),
        shapes: globals.bind(&handle, 1..=1, ()).ok(),
        keyboard: Keyboard::default(),
        hands: Hands::default(),
        shot: None,
        output: None,
        curtain: None,
        front: None,
        veil: None,
        late: Instant::now() + VEILS_WITHIN,
        unit: UNKNOWN_UNIT,
        held: None,
        has_turned: false,
        picked: None,
        room: (0, 0),
        is_shown: true,
        is_lost: false,
    };
    program.curtain = Some(program.opens(Place::Curtain, &handle));
    Ok((queue, program))
}

struct Stage<'a> {
    wayland: &'a Connection,
    queue: EventQueue<Program>,
    program: Program,
}

impl Stage<'_> {
    fn waits(&mut self, until: Option<Instant>) -> Result<Option<Does>, String> {
        let handle = self.queue.handle();
        loop {
            let program = &mut self.program;
            self.queue.dispatch_pending(program).map_err(lost)?;
            if let Some(does) = program.picked.take() {
                return Ok(Some(does));
            }
            if std::mem::take(&mut program.is_lost) {
                return Ok(None);
            }
            program.shows(&handle)?;
            let now = Instant::now();
            if until.is_some_and(|until| now >= until) {
                return Ok(None);
            }
            let veils = program.is_unveiled().then_some(program.late);
            let next = [until, veils].into_iter().flatten().min();
            listens(self.wayland, &self.queue, None, next)?;
        }
    }

    fn hears_of_others(
        &mut self,
        act: Act,
        world: &World,
    ) -> Result<Result<Vec<String>, Option<Act>>, String> {
        let (tells, told) = channel();
        let looks = Arc::clone(&world.others);
        thread::spawn(move || tells.send(looks()));
        let until = Instant::now() + OTHERS_WITHIN;
        while Instant::now() < until {
            match told.try_recv() {
                Ok(others) => return Ok(Ok(others)),
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {}
            }
            match self.waits(Some(Instant::now() + ANSWERS_EVERY))? {
                Some(Does::Act(other)) if other != act => return Ok(Err(Some(other))),
                Some(Does::Act(_)) => {}
                None if self.program.is_shown => {}
                _ => return Ok(Err(None)),
            }
        }
        Ok(Ok(Vec::new()))
    }

    fn picks(&mut self, world: &World) -> Result<Option<Act>, String> {
        let mut instead = None;
        loop {
            let picked = match instead.take() {
                Some(act) => Some(Does::Act(act)),
                None => self.waits(None)?,
            };
            let Some(Does::Act(act)) = picked else {
                return Ok(None);
            };
            if !act.ends_everybody() {
                return Ok(Some(act));
            }
            let others = match self.hears_of_others(act, world)? {
                Ok(others) => others,
                Err(None) => return Ok(None),
                Err(other) => {
                    instead = other;
                    continue;
                }
            };
            if others.is_empty() {
                return Ok(Some(act));
            }
            let program = &mut self.program;
            let faces = &program.look.faces;
            let warns = Panel::somebody_else(act, &others, &program.texts, faces);
            program.turns_to(warns);
            match self.waits(None)? {
                Some(Does::Anyway) => return Ok(Some(act)),
                Some(_) => {}
                None => return Ok(None),
            }
            let program = &mut self.program;
            let mut row = Panel::row(&program.texts);
            row.chooses(Does::Act(act));
            program.turns_to(row);
        }
    }

    fn clears(&mut self) -> Result<(), String> {
        let program = &mut self.program;
        program.curtain = None;
        program.front = None;
        program.is_shown = false;
        program.hands.lets_all_go();
        self.queue.roundtrip(program).map_err(lost)?;
        program.picked = None;
        Ok(())
    }

    fn leaves(&mut self, act: Act, world: &World) -> Result<(), String> {
        let mut session = (world.session)()?;
        session.asks_all()?;
        let names = Instant::now() + NAMES_AFTER;
        let mut named: Vec<Open> = Vec::new();
        loop {
            let open = if act == Act::LogOut {
                let Some(open) = session.ends()? else {
                    return Ok(());
                };
                open
            } else {
                let open = session.open()?;
                if open.is_empty() {
                    self.clears()?;
                    return (world.runs)(act);
                }
                open
            };
            let program = &mut self.program;
            let is_new = open != named || !program.is_shown;
            if is_new && Instant::now() >= names {
                let faces = &program.look.faces;
                let mut card = Panel::still_open(act, &open, &program.texts, faces);
                if let Some(before) = program.panel.does() {
                    card.chooses(before);
                }
                let held = program.held;
                program.turns_to(card);
                program.held = held;
                named = open;
            }
            match self.waits(Some(Instant::now() + LOOKS_EVERY))? {
                None | Some(Does::Act(_)) => {}
                Some(Does::GoTo(window)) => session.goes_to(window)?,
                Some(Does::Back) => return Ok(()),
                Some(Does::Anyway) if act == Act::LogOut => return session.ends_anyway(),
                Some(Does::Anyway) => {
                    self.clears()?;
                    return (world.runs)(act);
                }
            }
        }
    }
}

impl Program {
    fn opens(&self, place: Place, handle: &QueueHandle<Self>) -> Pane {
        let bound = &self.bound;
        let surface = bound.compositor.create_surface(handle, place);
        let output = self.output.as_ref();
        let name = NAME.to_owned();
        let shell = &bound.shell;
        let layer: ZwlrLayerSurfaceV1 =
            shell.get_layer_surface(&surface, output, Layer::Overlay, name, handle, place);
        let viewport = bound.viewporter.get_viewport(&surface, handle, ());
        match place {
            Place::Curtain => {
                layer.set_anchor(Anchor::all());
                layer.set_exclusive_zone(-1);
                layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            }
            Place::Front => {
                let (width, height) = self.panel.size();
                layer.set_size(width, height);
                if self.curtain.is_none() {
                    layer.set_anchor(Anchor::Bottom);
                }
            }
        }
        surface.commit();
        Pane::new(surface, layer, viewport)
    }

    fn turns_to(&mut self, panel: Panel) {
        self.panel = panel;
        self.is_shown = true;
        self.held = None;
        self.has_turned = true;
        self.fits();
    }

    fn fits(&mut self) {
        if self.room != (0, 0) {
            self.panel.fits(self.room);
        }
        if let Some(front) = &mut self.front {
            front.wants(self.panel.size());
        }
    }

    fn is_unveiled(&self) -> bool {
        self.curtain.is_some() && self.veil.is_none()
    }

    fn veils(&mut self) {
        let shot = self.shot.take();
        let picture = shot.and_then(Shot::picture);
        let ground = self.look.colours.background;
        let veil = picture.as_ref().and_then(|picture| {
            self.unit = picture.size().0 as f32 / self.room.0.max(1) as f32;
            veiled(picture, ground)
        });
        self.veil = veil.or_else(|| {
            let [red, green, blue] = ground.map(|part| f32::from(part) / 255.0);
            let mut plain = Pixmap::new(1, 1)?;
            plain.fill(Color::from_rgba(red, green, blue, COVERS)?);
            Some(plain)
        });
    }

    fn shows(&mut self, handle: &QueueHandle<Self>) -> Result<(), String> {
        let is_ready = self
            .curtain
            .as_ref()
            .is_some_and(|there| there.size.is_some());
        let has_ended = self.shot.as_ref().is_some_and(Shot::has_ended);
        if is_ready && self.veil.is_none() {
            let is_late = self.camera.is_none() || Instant::now() >= self.late;
            if has_ended || is_late {
                self.veils();
                self.curtain
                    .iter_mut()
                    .for_each(|curtain| curtain.is_painted = false);
            }
        }
        let shm = &self.bound.shm;
        if let Some(curtain) = self.curtain.as_mut().filter(|there| !there.is_painted) {
            match &self.veil {
                Some(veil) => curtain.shows(veil, shm, handle)?,
                None => {
                    let clear = Pixmap::new(1, 1).ok_or("no memory for a picture")?;
                    curtain.shows(&clear, shm, handle)?;
                }
            }
        }
        if !self.is_shown || self.is_unveiled() {
            return Ok(());
        }
        if self.front.is_none() {
            self.front = Some(self.opens(Place::Front, handle));
        }
        let front = self.front.as_mut();
        if let Some(front) = front.filter(|front| front.size.is_some() && !front.is_painted)
            && let Some(picture) = self.panel.paint(&self.look, self.unit)
        {
            front.shows(&picture, shm, handle)?;
        }
        Ok(())
    }

    fn pane(&mut self, place: Place) -> Option<&mut Pane> {
        match place {
            Place::Curtain => self.curtain.as_mut(),
            Place::Front => self.front.as_mut(),
        }
    }

    pub(crate) fn is_of(&mut self, place: Place, serial: u32, size: (u32, u32)) {
        if let Some(pane) = self.pane(place) {
            pane.is_of(serial, size);
        }
        if place == Place::Curtain && self.room != size {
            self.room = size;
            self.fits();
        }
    }

    pub(crate) fn is_closed(&mut self, place: Place) {
        if place == Place::Curtain {
            self.curtain = None;
        }
        self.front = None;
        self.output = None;
        self.is_shown = false;
        self.is_lost = true;
    }

    pub(crate) fn is_on(&mut self, output: WlOutput, handle: &QueueHandle<Self>) {
        if self.output.is_none() && self.veil.is_none() {
            let camera = self.camera.as_ref();
            self.shot = camera.map(|camera| camera.takes((), &output, handle));
        }
        self.output = Some(output);
    }

    pub(crate) fn hears_of_the_shot(
        &mut self,
        event: ext_image_copy_capture_session_v1::Event,
        handle: &QueueHandle<Self>,
    ) {
        if let Some(shot) = &mut self.shot {
            shot.hears(event, (), &self.bound.shm, handle);
        }
    }

    pub(crate) fn is_free_again(&mut self, buffer: &WlBuffer) {
        for pane in [&mut self.curtain, &mut self.front].into_iter().flatten() {
            pane.is_free_again(buffer);
        }
    }

    fn chooses(&mut self, does: Does) {
        let before = self.panel.chosen;
        self.panel.chooses(does);
        self.paints_again(before);
    }

    fn paints_again(&mut self, before: usize) {
        if let Some(front) = self.front.as_mut().filter(|_| self.panel.chosen != before) {
            front.is_painted = false;
        }
    }

    fn under(&self) -> Option<Does> {
        let here = self.hands.over == Some(Place::Front);
        self.panel.at(self.hands.at).filter(|_| here)
    }

    pub(crate) fn points(&mut self, moved: bool) {
        let under = self.under();
        let by_hand = moved && !std::mem::take(&mut self.has_turned);
        if let Some(does) = under.filter(|_| by_hand) {
            self.chooses(does);
        }
        self.hands.points(if under.is_some() {
            Shape::Pointer
        } else {
            Shape::Default
        });
    }

    pub(crate) fn loses_the_pointer(&mut self) {
        self.held = None;
        if self.curtain.is_none() {
            self.chooses(Does::Back);
        }
    }

    pub(crate) fn presses(&mut self) {
        self.held = self.under();
        let is_beside = match self.hands.over {
            Some(Place::Curtain) => true,
            Some(Place::Front) => self.held.is_none() && self.panel.is_a_row(),
            None => false,
        };
        if is_beside {
            self.picked = Some(Does::Back);
        }
    }

    pub(crate) fn lets_go(&mut self) {
        let held = self.held.take();
        if held.is_some() && held == self.under() {
            self.picked = held;
        }
    }

    pub(crate) fn is_hit(&mut self, code: u32) {
        let Some(keys) = &mut self.keyboard.keys else {
            return;
        };
        let forward = match (keys.goes(code), keys.moves(code)) {
            (Some(Goes::On | Goes::Down), _) => Some(true),
            (Some(Goes::Back | Goes::Up), _) => Some(false),
            (_, Some(Moves::Left)) => Some(self.panel.runs_leftwards()),
            (_, Some(Moves::Right)) => Some(!self.panel.runs_leftwards()),
            _ => None,
        };
        if let Some(forward) = forward {
            let before = self.panel.chosen;
            self.panel.steps(forward);
            self.paints_again(before);
            return;
        }
        let picked = match keys.pressed(code, |_| {}) {
            Pressed::Escape => Some(Does::Back),
            Pressed::Enter => self.panel.does(),
            _ => keys.latin(code).and_then(|key| self.panel.act_on(key)),
        };
        self.picked = picked.or(self.picked);
    }
}

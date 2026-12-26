use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bach_model::{Owner, Part, PlaceId, Turn, WindowId, Windows};
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::{Buffer, Format, Fourcc};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::ext::image_capture_source::v1::server::{
    ext_foreign_toplevel_image_capture_source_manager_v1::{
        self, ExtForeignToplevelImageCaptureSourceManagerV1,
    },
    ext_image_capture_source_v1::{self, ExtImageCaptureSourceV1},
    ext_output_image_capture_source_manager_v1::{self, ExtOutputImageCaptureSourceManagerV1},
};
use smithay::reexports::wayland_protocols::ext::image_copy_capture::v1::server::{
    ext_image_copy_capture_cursor_session_v1::{self, ExtImageCopyCaptureCursorSessionV1},
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_output;
use smithay::reexports::wayland_server::protocol::wl_shm;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::shm::with_buffer_contents;

use crate::control::{Holder, Why};

use super::Server;
use super::drawn::{Gist, Onto, Picture};
use super::held::Kind;
use super::idle::holder;
use super::listed::Mapped;
use super::outputs::{Lit, Outputs};
use super::unfinished::writable;

pub const VERSION: u32 = 1;
pub const AT_ONCE: usize = 4;
const PIXEL: i32 = 4;
const LONGEST_SIDE: f64 = 8192.0;
const LAYOUT: usize = 8;
const LAYOUTS_AT_ONCE: usize = 510;
const IN_MEMORY: [wl_shm::Format; 2] = [wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888];
const ON_THE_CARD: [Fourcc; 4] = [
    Fourcc::Xrgb8888,
    Fourcc::Argb8888,
    Fourcc::Xbgr8888,
    Fourcc::Abgr8888,
];

pub enum Room {
    Card(Dmabuf),
    Memory(WlBuffer),
}

pub struct Wanted {
    pub id: u64,
    pub room: Room,
    pub pointer: bool,
}

pub struct Shared {
    pub window: u64,
    pub wanted: Wanted,
    pub pictures: Vec<Picture>,
    pub onto: Onto,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Screen(Output),
    Window(Mapped),
}

#[derive(Debug, PartialEq)]
struct Seen {
    onto: Onto,
    pictures: Option<Gist>,
}

#[derive(Clone, Copy)]
struct Sights<'a> {
    outputs: &'a Outputs,
    windows: &'a Windows,
}

impl Sights<'_> {
    fn shape(self, what: &What) -> Option<Shape> {
        match what {
            What::Screen(output) => self.outputs.lit_of(output).map(Shape::of),
            What::Window(of) => {
                let onto = self.onto(*of)?;
                Some(Shape {
                    width: onto.width,
                    height: onto.height,
                    turn: wl_output::Transform::Normal,
                })
            }
        }
    }

    fn onto(self, of: Mapped) -> Option<Onto> {
        let window = self.windows.get(of.id)?;
        let size = window.size.filter(|_| window.mapping == of.mapping)?;
        let place = window.place.map(|(place, _)| place);
        let scale = place.and_then(|place| self.outputs.scale_of(place));
        let (wide, high) = (f64::from(size.width), f64::from(size.height));
        let scale = scale
            .unwrap_or(1.0)
            .min(LONGEST_SIDE / wide.max(high).max(1.0));
        let pixels = |units: f64| (units * scale).round().max(1.0) as i32;
        Some(Onto {
            scale,
            turn: Turn::Upright,
            ..Onto::upright(pixels(wide), pixels(high))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shape {
    width: i32,
    height: i32,
    turn: wl_output::Transform,
}

impl Shape {
    fn of(lit: &Lit) -> Shape {
        Shape {
            width: lit.width,
            height: lit.height,
            turn: lit.transform().into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByTheCard {
    pub device: u64,
    pub formats: Vec<Format>,
}

impl ByTheCard {
    pub fn both(device: u64, drawn: impl Fn(&Format) -> bool, read: &[Format]) -> ByTheCard {
        let taken = |format: &&Format| ON_THE_CARD.contains(&format.code) && drawn(format);
        ByTheCard {
            device,
            formats: read.iter().filter(taken).copied().collect(),
        }
    }
}

struct Session {
    object: ExtImageCopyCaptureSessionV1,
    of: Option<What>,
    pointer: bool,
    told: Option<(Shape, Option<ByTheCard>)>,
    last: Option<Seen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stage {
    Made,
    Waiting,
    Drawing(Shape),
    Done,
}

struct Frame {
    id: u64,
    object: ExtImageCopyCaptureFrameV1,
    session: ObjectId,
    of: Option<What>,
    pointer: bool,
    buffer: Option<Weak<WlBuffer>>,
    stage: Stage,
    seen: Option<Seen>,
}

enum Taker<'a> {
    Session(&'a ExtImageCopyCaptureSessionV1),
    Frame(&'a ExtImageCopyCaptureFrameV1),
}

impl Taker<'_> {
    fn client(&self) -> Option<Client> {
        match self {
            Taker::Session(session) => session.client(),
            Taker::Frame(frame) => frame.client(),
        }
    }
}

impl Frame {
    fn fails(&mut self, why: FailureReason) {
        self.object.failed(why);
        self.ends();
    }

    fn ends(&mut self) {
        self.stage = Stage::Done;
        self.buffer = None;
    }

    fn alive(&self) -> Option<WlBuffer> {
        self.buffer
            .as_ref()
            .and_then(|buffer| buffer.upgrade().ok())
    }

    fn is_on_its_way(&self) -> bool {
        matches!(self.stage, Stage::Waiting | Stage::Drawing(_))
    }
}

#[derive(Default)]
pub(super) struct Captures {
    offered: bool,
    card: Option<ByTheCard>,
    sessions: Vec<Session>,
    frames: Vec<Frame>,
    made: u64,
    passed: BTreeSet<u64>,
    passed_windows: BTreeSet<u64>,
}

pub struct Of(Option<What>);

#[derive(Default)]
pub struct Pointed(AtomicBool);

fn fits(buffer: &WlBuffer, shape: &Shape, card: Option<&ByTheCard>) -> Option<Room> {
    if let Ok(picture) = get_dmabuf(buffer) {
        let size = picture.size();
        let offered = card.is_some_and(|card| card.formats.contains(&picture.format()));
        let same = (size.w, size.h) == (shape.width, shape.height);
        return (offered && same).then(|| Room::Card(picture.clone()));
    }
    let same = with_buffer_contents(buffer, |_, _, data| {
        (data.width, data.height) == (shape.width, shape.height)
            && data.stride >= shape.width.saturating_mul(PIXEL)
            && IN_MEMORY.contains(&data.format)
    });
    matches!(same, Ok(true)).then(|| Room::Memory(buffer.clone()))
}

impl Session {
    fn follows(&mut self, shape: Option<Shape>, card: Option<&ByTheCard>) {
        if self.of.is_none() {
            return;
        }
        let Some(shape) = shape else {
            self.of = None;
            self.object.stopped();
            return;
        };
        let now = (shape, card.cloned());
        if self.told.as_ref() == Some(&now) {
            return;
        }
        let (shape, card) = self.told.insert(now);
        self.object
            .buffer_size(shape.width.unsigned_abs(), shape.height.unsigned_abs());
        for format in IN_MEMORY {
            self.object.shm_format(format);
        }
        if let Some(card) = card.as_ref().filter(|card| !card.formats.is_empty()) {
            self.object
                .dmabuf_device(card.device.to_ne_bytes().to_vec());
            for code in ON_THE_CARD {
                let layouts = card.formats.iter().filter(|format| format.code == code);
                let layouts: Vec<u8> = layouts
                    .flat_map(|format| u64::from(format.modifier).to_ne_bytes())
                    .collect();
                for some in layouts.chunks(LAYOUTS_AT_ONCE * LAYOUT) {
                    self.object.dmabuf_format(code as u32, some.to_vec());
                }
            }
        }
        self.object.done();
    }
}

impl Server {
    pub fn offers_capture(&mut self) {
        if !self.captures.offered {
            self.captures.offered = true;
            self.handle
                .create_global::<Server, ExtOutputImageCaptureSourceManagerV1, ()>(VERSION, ());
            self.handle
                .create_global::<Server, ExtImageCopyCaptureManagerV1, ()>(VERSION, ());
            self.handle
                .create_global::<Server, ExtForeignToplevelImageCaptureSourceManagerV1, ()>(
                    VERSION,
                    (),
                );
            self.offers_list();
        }
    }

    pub fn captures_by_the_card(&mut self, card: Option<ByTheCard>) {
        if self.captures.card != card {
            self.captures.card = card;
            self.captures_follow();
        }
    }

    pub(super) fn captures_follow(&mut self) {
        let sights = Sights {
            outputs: &self.outputs,
            windows: &self.shell.windows,
        };
        let captures = &mut self.captures;
        for session in &mut captures.sessions {
            let shape = session.of.as_ref().and_then(|of| sights.shape(of));
            session.follows(shape, captures.card.as_ref());
        }
        for frame in &mut captures.frames {
            let shape = frame.of.as_ref().and_then(|of| sights.shape(of));
            if shape.is_none() {
                frame.of = None;
                if frame.is_on_its_way() {
                    frame.fails(FailureReason::Stopped);
                }
            } else if let (Some(What::Window(_)), Stage::Drawing(drawn)) = (&frame.of, &frame.stage)
                && Some(drawn) != shape.as_ref()
            {
                frame.fails(FailureReason::BufferConstraints);
            }
        }
    }

    fn captures_now(&self) -> impl Iterator<Item = (&What, Taker<'_>)> {
        let sessions = self.captures.sessions.iter();
        let sessions = sessions.map(|one| Some((one.of.as_ref()?, Taker::Session(&one.object))));
        let frames = self.captures.frames.iter();
        let frames = frames.filter(|frame| frame.is_on_its_way());
        let frames = frames.map(|one| Some((one.of.as_ref()?, Taker::Frame(&one.object))));
        sessions.chain(frames).flatten()
    }

    fn captured_now(&self) -> impl Iterator<Item = &What> {
        self.captures_now().map(|(of, _)| of)
    }

    pub(super) fn capture_holds(&self) -> impl Iterator<Item = Holder> {
        self.captures_now().map(|(of, taker)| {
            let why = match of {
                What::Screen(_) => Why::CapturesAScreen,
                What::Window(_) => Why::CapturesAWindow,
            };
            holder(taker.client().as_ref(), None, why)
        })
    }

    pub fn captured_places(&self) -> BTreeSet<u64> {
        let screens = self.captured_now().filter_map(|of| match of {
            What::Screen(output) => self.place_of(output),
            What::Window(_) => None,
        });
        screens.map(|place| place.0).collect()
    }

    pub fn captured_windows(&self) -> BTreeSet<u64> {
        let windows = self.captured_now().filter_map(|of| match of {
            What::Screen(_) => None,
            What::Window(of) => Some(of.id.0),
        });
        windows.collect()
    }

    pub fn takes_captured_windows(&mut self) -> BTreeSet<u64> {
        let mut captured = self.captured_windows();
        captured.append(&mut self.captures.passed_windows);
        captured
    }

    pub fn takes_captured(&mut self) -> BTreeSet<u64> {
        let mut captured = self.captured_places();
        captured.append(&mut self.captures.passed);
        captured
    }

    pub fn is_captured(&self) -> bool {
        self.captured_now().next().is_some()
    }

    pub(super) fn captures_a_screen(&self) -> bool {
        self.captured_now().any(|of| matches!(of, What::Screen(_)))
    }

    pub fn captures_on(&mut self, place: PlaceId, drawn: (i32, i32)) -> Vec<Wanted> {
        let outputs = &self.outputs;
        let card = self.captures.card.as_ref();
        let mut wanted = Vec::new();
        for frame in &mut self.captures.frames {
            if wanted.len() == AT_ONCE {
                break;
            }
            if frame.stage != Stage::Waiting {
                continue;
            }
            let Some(What::Screen(output)) = &frame.of else {
                continue;
            };
            let lit = outputs.lit_of(output);
            let Some(lit) =
                lit.filter(|lit| lit.place == place.0 && (lit.width, lit.height) == drawn)
            else {
                continue;
            };
            let buffer = frame.alive();
            let room = buffer.and_then(|buffer| fits(&buffer, &Shape::of(lit), card));
            let Some(room) = room else {
                frame.fails(FailureReason::BufferConstraints);
                continue;
            };
            if let Room::Card(picture) = &room
                && !writable(picture)
            {
                continue;
            }
            wanted.push(Wanted {
                id: frame.id,
                room,
                pointer: frame.pointer,
            });
        }
        wanted
    }

    pub fn captures_of_windows(&mut self) -> Vec<Shared> {
        let mut wanted: Vec<Shared> = Vec::new();
        let waiting = self.captures.frames.iter().filter_map(|frame| {
            let waits = frame.stage == Stage::Waiting;
            match frame.of {
                Some(What::Window(of)) if waits => Some((frame.id, of, frame.pointer)),
                _ => None,
            }
        });
        for (id, of, pointer) in waiting.collect::<Vec<_>>() {
            if wanted.len() == AT_ONCE {
                break;
            }
            let sights = Sights {
                outputs: &self.outputs,
                windows: &self.shell.windows,
            };
            let Some(onto) = sights.onto(of) else {
                continue;
            };
            let black = self.locked() || self.shell.windows.unseen(of.id);
            let pictures = if black {
                Vec::new()
            } else {
                self.pictures_of(of.id, pointer, onto.scale)
            };
            let seen = Seen {
                onto,
                pictures: (!black).then(|| Gist::of(&pictures, &onto)),
            };
            let captures = &mut self.captures;
            let mut frames = captures.frames.iter_mut();
            let Some(frame) = frames.find(|frame| frame.id == id) else {
                continue;
            };
            let mut sessions = captures.sessions.iter();
            let session = sessions.find(|one| one.object.id() == frame.session);
            let shown_already = session.is_some_and(|session| session.last.as_ref() == Some(&seen));
            let shape = Shape {
                width: onto.width,
                height: onto.height,
                turn: wl_output::Transform::Normal,
            };
            let buffer = frame.alive();
            let room = buffer.and_then(|buffer| fits(&buffer, &shape, captures.card.as_ref()));
            let Some(room) = room else {
                frame.fails(FailureReason::BufferConstraints);
                continue;
            };
            if shown_already {
                continue;
            }
            if let Room::Card(picture) = &room
                && !writable(picture)
            {
                continue;
            }
            frame.seen = Some(seen);
            wanted.push(Shared {
                window: of.id.0,
                wanted: Wanted { id, room, pointer },
                pictures,
                onto,
            });
        }
        wanted
    }

    pub(super) fn pictures_of(&mut self, id: WindowId, pointer: bool, scale: f64) -> Vec<Picture> {
        let mut pictures = Vec::new();
        let beneath = self.pointer_beneath();
        let windows = &self.shell.windows;
        let popups = windows.popups().iter();
        let popups = popups.filter(|popup| popup.owner == Owner::Window(id));
        let popups = popups.map(|popup| (Part::Popup(popup.id), popup.over_its_window()));
        let window = (Part::Window(id), bach_model::Point { x: 0, y: 0 });
        for (part, at) in std::iter::once(window).chain(popups) {
            if let Some((surface, frame)) = self.root(part) {
                let at = smithay::utils::Point::from((at.x, at.y)) - frame.loc;
                self.tree(&surface, at, false, &mut pictures);
            }
        }
        if pointer
            && beneath == Some(id)
            && let Some(stands) = self.shell.windows.window_drawn(id)
        {
            pictures.extend(self.pointer_captured(stands.at, scale));
        }
        pictures
    }

    pub(super) fn captured_roots(&self) -> Vec<Part> {
        let shell = &self.shell;
        let mut lit = shell.windows.lit().iter();
        if self.locked() || lit.all(|spot| shell.dark.contains(&spot.place)) {
            return Vec::new();
        }
        let windows = self.captured_windows().into_iter();
        windows.map(|id| Part::Window(WindowId(id))).collect()
    }

    pub fn capture_begun(&mut self, id: u64) {
        let sights = Sights {
            outputs: &self.outputs,
            windows: &self.shell.windows,
        };
        let captures = &mut self.captures;
        let frame = captures.frames.iter_mut().find(|one| one.id == id);
        if let Some(frame) = frame.filter(|frame| frame.stage == Stage::Waiting)
            && let Some(of) = &frame.of
            && let Some(shape) = sights.shape(of)
        {
            frame.stage = Stage::Drawing(shape);
            match of {
                What::Screen(output) => {
                    let lit = self.outputs.lit_of(output);
                    captures.passed.extend(lit.map(|lit| lit.place));
                }
                What::Window(of) => {
                    captures.passed_windows.insert(of.id.0);
                }
            }
        }
    }

    pub fn capture_lives(&self, id: u64) -> bool {
        let mut frames = self.captures.frames.iter();
        frames.find(|one| one.id == id).is_some_and(|frame| {
            matches!(frame.stage, Stage::Drawing(_)) && frame.alive().is_some()
        })
    }

    pub fn captured(&mut self, id: u64, at: Duration) {
        let frame = self.captures.frames.iter_mut().find(|one| one.id == id);
        let Some(frame) = frame else {
            return;
        };
        let Stage::Drawing(shape) = &frame.stage else {
            return;
        };
        let seconds = at.as_secs();
        let half = |bits: u64| u32::try_from(bits & u64::from(u32::MAX)).unwrap_or(0);
        frame.object.transform(shape.turn);
        frame.object.damage(0, 0, shape.width, shape.height);
        frame
            .object
            .presentation_time(half(seconds >> 32), half(seconds), at.subsec_nanos());
        frame.object.ready();
        frame.ends();
        let seen = frame.seen.take();
        let mut sessions = self.captures.sessions.iter_mut();
        if let Some(session) = sessions.find(|one| one.object.id() == frame.session) {
            session.last = seen;
        }
    }

    pub fn capture_failed(&mut self, id: u64) {
        let frame = self.captures.frames.iter_mut().find(|one| one.id == id);
        if let Some(frame) = frame.filter(|frame| frame.is_on_its_way()) {
            frame.fails(FailureReason::Unknown);
        }
    }

    pub fn captures_drawn_only(&mut self, drawn: impl Fn(u64) -> bool) {
        for frame in &mut self.captures.frames {
            if matches!(frame.stage, Stage::Drawing(_)) && !drawn(frame.id) {
                frame.stage = Stage::Waiting;
            }
        }
    }

    fn captures(&mut self, object: ExtImageCopyCaptureSessionV1, of: Option<What>, pointer: bool) {
        let sights = Sights {
            outputs: &self.outputs,
            windows: &self.shell.windows,
        };
        let shape = of.as_ref().and_then(|of| sights.shape(of));
        if shape.is_none() {
            object.stopped();
        }
        let mut session = Session {
            object,
            of: of.filter(|_| shape.is_some()),
            pointer,
            told: None,
            last: None,
        };
        session.follows(shape, self.captures.card.as_ref());
        self.captures.sessions.push(session);
    }

    fn frames(&mut self, session: &ObjectId, object: ExtImageCopyCaptureFrameV1) {
        let captures = &mut self.captures;
        let mut known = captures.sessions.iter();
        let known = known.find(|known| known.object.id() == *session);
        captures.made = captures.made.wrapping_add(1);
        captures.frames.push(Frame {
            id: captures.made,
            object,
            session: session.clone(),
            of: known.and_then(|known| known.of.clone()),
            pointer: known.is_some_and(|known| known.pointer),
            buffer: None,
            stage: Stage::Made,
            seen: None,
        });
    }

    fn capture_asked(&mut self, object: &ExtImageCopyCaptureFrameV1) {
        let sights = Sights {
            outputs: &self.outputs,
            windows: &self.shell.windows,
        };
        let card = self.captures.card.as_ref();
        let mut frames = self.captures.frames.iter_mut();
        let Some(frame) = frames.find(|frame| frame.object == *object) else {
            return;
        };
        if frame.buffer.is_none() {
            object.post_error(
                ext_image_copy_capture_frame_v1::Error::NoBuffer,
                "a capture was asked for with no buffer attached",
            );
            return;
        }
        let shape = frame.of.as_ref().and_then(|of| sights.shape(of));
        let room = shape
            .as_ref()
            .and_then(|shape| fits(&frame.alive()?, shape, card));
        match shape {
            None => frame.fails(FailureReason::Stopped),
            Some(_) if room.is_none() => {
                frame.fails(FailureReason::BufferConstraints);
            }
            Some(_) => frame.stage = Stage::Waiting,
        }
    }
}

impl GlobalDispatch<ExtOutputImageCaptureSourceManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtOutputImageCaptureSourceManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ExtOutputImageCaptureSourceManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        _resource: &ExtOutputImageCaptureSourceManagerV1,
        request: ext_output_image_capture_source_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let ext_output_image_capture_source_manager_v1::Request::CreateSource {
            source,
            output,
        } = request
        {
            let output = state.lit_output(&output).map(|(_, output)| output);
            data_init.init(source, Of(output.map(What::Screen)));
            state.made(client, Kind::Device);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtOutputImageCaptureSourceManagerV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl GlobalDispatch<ExtForeignToplevelImageCaptureSourceManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtForeignToplevelImageCaptureSourceManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ExtForeignToplevelImageCaptureSourceManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        _resource: &ExtForeignToplevelImageCaptureSourceManagerV1,
        request: ext_foreign_toplevel_image_capture_source_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let ext_foreign_toplevel_image_capture_source_manager_v1::Request::CreateSource {
            source,
            toplevel_handle,
        } = request
        {
            let window = state.window_named_by(&toplevel_handle);
            data_init.init(source, Of(window.map(What::Window)));
            state.made(client, Kind::Device);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtForeignToplevelImageCaptureSourceManagerV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtImageCaptureSourceV1, Of> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ExtImageCaptureSourceV1,
        _request: ext_image_capture_source_v1::Request,
        _data: &Of,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtImageCaptureSourceV1,
        _data: &Of,
    ) {
        state.held.gone(&client, Kind::Device);
    }
}

impl GlobalDispatch<ExtImageCopyCaptureManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtImageCopyCaptureManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ExtImageCopyCaptureManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtImageCopyCaptureManagerV1,
        request: ext_image_copy_capture_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            ext_image_copy_capture_manager_v1::Request::CreateSession {
                session,
                source,
                options,
            } => {
                let session = data_init.init(session, ());
                state.made(client, Kind::Device);
                let WEnum::Value(options) = options else {
                    resource.post_error(
                        ext_image_copy_capture_manager_v1::Error::InvalidOption,
                        "there is no such option for a capture",
                    );
                    return;
                };
                let of = source.data::<Of>().and_then(|of| of.0.clone());
                state.captures(session, of, options.contains(Options::PaintCursors));
            }
            ext_image_copy_capture_manager_v1::Request::CreatePointerCursorSession {
                session,
                ..
            } => {
                data_init.init(session, Pointed::default());
                state.made(client, Kind::Device);
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtImageCopyCaptureManagerV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtImageCopyCaptureCursorSessionV1, Pointed> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtImageCopyCaptureCursorSessionV1,
        request: ext_image_copy_capture_cursor_session_v1::Request,
        data: &Pointed,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let ext_image_copy_capture_cursor_session_v1::Request::GetCaptureSession { session } =
            request
        {
            let session = data_init.init(session, ());
            state.made(client, Kind::Device);
            if data.0.swap(true, Ordering::Relaxed) {
                resource.post_error(
                    ext_image_copy_capture_cursor_session_v1::Error::DuplicateSession,
                    "this pointer already has its capture session",
                );
                return;
            }
            state.captures(session, None, false);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtImageCopyCaptureCursorSessionV1,
        _data: &Pointed,
    ) {
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtImageCopyCaptureSessionV1,
        request: ext_image_copy_capture_session_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let ext_image_copy_capture_session_v1::Request::CreateFrame { frame } = request {
            let object = data_init.init(frame, ());
            state.made(client, Kind::Device);
            let session = resource.id();
            let mut frames = state.captures.frames.iter();
            if frames.any(|frame| frame.session == session) {
                resource.post_error(
                    ext_image_copy_capture_session_v1::Error::DuplicateFrame,
                    "this session's earlier frame was not destroyed yet",
                );
                return;
            }
            state.frames(&session, object);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtImageCopyCaptureSessionV1,
        _data: &(),
    ) {
        let sessions = &mut state.captures.sessions;
        sessions.retain(|session| session.object != *resource);
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ExtImageCopyCaptureFrameV1,
        request: ext_image_copy_capture_frame_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if matches!(request, ext_image_copy_capture_frame_v1::Request::Destroy) {
            return;
        }
        let mut frames = state.captures.frames.iter_mut();
        let Some(frame) = frames.find(|frame| frame.object == *resource) else {
            return;
        };
        if frame.stage != Stage::Made {
            resource.post_error(
                ext_image_copy_capture_frame_v1::Error::AlreadyCaptured,
                "this frame was already asked to be captured",
            );
            return;
        }
        match request {
            ext_image_copy_capture_frame_v1::Request::AttachBuffer { buffer } => {
                frame.buffer = Some(buffer.downgrade());
            }
            ext_image_copy_capture_frame_v1::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } if x < 0 || y < 0 || width <= 0 || height <= 0 => {
                resource.post_error(
                    ext_image_copy_capture_frame_v1::Error::InvalidBufferDamage,
                    format!("{width} by {height} at {x}, {y} is no part of a buffer"),
                );
            }
            ext_image_copy_capture_frame_v1::Request::Capture => state.capture_asked(resource),
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtImageCopyCaptureFrameV1,
        _data: &(),
    ) {
        let frames = &mut state.captures.frames;
        frames.retain(|frame| frame.object != *resource);
        state.held.gone(&client, Kind::Device);
    }
}

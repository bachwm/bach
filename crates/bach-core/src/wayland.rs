mod activation;
#[cfg(test)]
mod activations;
mod asked;
#[cfg(test)]
mod asking;
#[cfg(test)]
mod asleep;
mod bare;
#[cfg(test)]
mod bared;
mod bars;
#[cfg(test)]
mod blurring;
mod blurs;
mod bound;
#[cfg(test)]
mod by_itself;
mod capture;
#[cfg(test)]
mod capturing;
#[cfg(test)]
mod cards;
mod carried;
#[cfg(test)]
mod carrying;
mod changed;
#[cfg(test)]
mod changing;
mod clip;
#[cfg(test)]
mod clipboard;
#[cfg(test)]
mod covering;
mod cursor;
#[cfg(test)]
mod cursors;
mod dma;
#[cfg(test)]
mod dmas;
#[cfg(test)]
mod documented;
#[cfg(test)]
mod drawing;
mod drawn;
mod edged;
mod ending;
mod farewell;
mod filled;
mod fitted;
mod frames;
mod gestures;
#[cfg(test)]
mod gesturing;
#[cfg(test)]
mod gliding;
#[cfg(test)]
mod greetings;
mod gripped;
#[cfg(test)]
mod guards;
#[cfg(test)]
mod halos;
mod handed;
#[cfg(test)]
mod hands;
mod heads;
#[cfg(test)]
mod hearing;
mod held;
mod helpers;
mod idle;
#[cfg(test)]
mod idling;
mod joined;
#[cfg(test)]
mod keeping;
mod kept;
#[cfg(test)]
mod keys;
mod layouts;
mod leaving;
mod life;
#[cfg(test)]
mod lifecycle;
mod listed;
#[cfg(test)]
mod lives;
mod lock;
#[cfg(test)]
mod lock_screen;
#[cfg(test)]
mod lockers;
#[cfg(test)]
mod locking;
#[cfg(test)]
mod login_screen;
#[cfg(test)]
mod logouts;
#[cfg(test)]
mod managers;
#[cfg(test)]
mod menus;
mod outputs;
#[cfg(test)]
mod pacing;
#[cfg(test)]
mod paneled;
mod panels;
#[cfg(test)]
mod penned;
mod pens;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod pointed;
mod points;
#[cfg(test)]
mod popped;
#[cfg(test)]
mod preparing;
mod presented;
#[cfg(test)]
mod presenting;
mod protocol;
mod regions;
#[cfg(test)]
mod restless;
mod rounded;
#[cfg(test)]
mod rounding;
mod sandbox;
#[cfg(test)]
mod sandboxes;
#[cfg(test)]
mod screen_tools;
#[cfg(test)]
mod screenshots;
mod seat;
#[cfg(test)]
mod seeing;
#[cfg(test)]
mod sharp;
#[cfg(test)]
mod stand_ins;
#[cfg(test)]
mod tablet_areas;
mod tablet_buttons;
#[cfg(test)]
mod veils;
#[cfg(test)]
mod wm_borders;
#[cfg(test)]
mod wm_keys;
#[cfg(test)]
mod wm_keys_locked;
#[cfg(test)]
mod wm_mouse;
#[cfg(test)]
mod wm_notes;
#[cfg(test)]
mod wm_room;
#[cfg(test)]
mod wm_screens;
#[cfg(test)]
mod wm_sharing;
#[cfg(test)]
mod wm_swipes;
#[cfg(test)]
mod wm_workspaces;
pub use gestures::{Gesture, Spread};
pub use kept::Moved;
pub use pens::{Stroke, TIP, TabletTold};
pub use presented::{Arrival, Awaited, counted_on};
pub use seat::scrolled;
#[cfg(test)]
mod parting;
#[cfg(test)]
mod sharing;
mod shell;
mod shown;
#[cfg(test)]
mod staged;
#[cfg(test)]
mod stalls;
#[cfg(test)]
mod still;
#[cfg(test)]
mod subsurfaces;
mod theme;
#[cfg(test)]
mod toplevels;
#[cfg(test)]
mod unasked;
mod unfinished;
#[cfg(test)]
mod unheard;
#[cfg(test)]
mod unseen;
#[cfg(test)]
mod untold;
mod waiting;
#[cfg(test)]
mod wire;
mod wishes;
mod wm;
pub mod x11;
#[cfg(test)]
mod x11_lives;

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::CString;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::watchdog::{Doing, Pulse};
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{Interest, LoopHandle, Mode as PollMode, PostAction, RegistrationToken};

use rustix::process::{Resource as Limited, Rlimit, getrlimit, setrlimit};

use smithay::reexports::wayland_protocols::ext::workspace::v1::server::ext_workspace_manager_v1::ExtWorkspaceManagerV1;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_popup::XdgPopup;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_positioner::{
    self, XdgPositioner,
};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_surface::{self, XdgSurface};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::{self, XdgToplevel};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_wm_base::{self, XdgWmBase};
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, ObjectId, protocol::ProtocolError,
};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_callback::WlCallback;
use smithay::reexports::wayland_server::protocol::wl_compositor::{self, WlCompositor};
use smithay::reexports::wayland_server::protocol::wl_keyboard::WlKeyboard;
use smithay::reexports::wayland_server::protocol::wl_output::Transform;
use smithay::reexports::wayland_server::protocol::wl_pointer::{self, WlPointer};
use smithay::reexports::wayland_server::protocol::wl_region::{self, WlRegion};
use smithay::reexports::wayland_server::protocol::wl_seat::{self, WlSeat};
use smithay::reexports::wayland_server::protocol::wl_shm::{self, WlShm};
use smithay::reexports::wayland_server::protocol::wl_shm_pool::{self, WlShmPool};
use smithay::reexports::wayland_server::protocol::wl_subcompositor::{self, WlSubcompositor};
use smithay::reexports::wayland_server::protocol::wl_subsurface::{self, WlSubsurface};
use smithay::reexports::wayland_server::protocol::wl_surface::{self, WlSurface};
use smithay::reexports::wayland_server::protocol::wl_touch::WlTouch;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
    Resource, Weak,
};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, Damage,
    RegionAttributes, RegionUserData, SubsurfaceUserData, SurfaceAttributes, SurfaceUserData,
    add_blocker, get_children, is_sync_subsurface, with_states,
};
use smithay::wayland::dmabuf::get_dmabuf;
use smithay::wayland::seat::{KeyboardUserData, PointerUserData, SeatUserData, TouchUserData};
use smithay::wayland::shell::xdg::{
    XdgPositionerUserData, XdgShellSurfaceUserData, XdgSurfaceUserData, XdgWmBaseUserData,
};
use smithay::wayland::shm::{
    ShmBufferUserData, ShmHandler, ShmPoolUserData, ShmState, with_buffer_contents,
};
use smithay::reexports::wayland_protocols::wp::cursor_shape::v1::server::wp_cursor_shape_device_v1::{
    self, WpCursorShapeDeviceV1,
};
use smithay::reexports::wayland_protocols::wp::cursor_shape::v1::server::wp_cursor_shape_manager_v1::{
    self, WpCursorShapeManagerV1,
};
use smithay::wayland::cursor_shape::{CursorShapeDeviceUserData, CursorShapeManagerState};
use smithay::reexports::wayland_protocols::wp::pointer_constraints::zv1::server::zwp_pointer_constraints_v1::ZwpPointerConstraintsV1;
use smithay::reexports::wayland_protocols::wp::relative_pointer::zv1::server::{
    zwp_relative_pointer_manager_v1::{self, ZwpRelativePointerManagerV1},
    zwp_relative_pointer_v1::ZwpRelativePointerV1,
};
use smithay::reexports::wayland_protocols::wp::pointer_gestures::zv1::server::{
    zwp_pointer_gesture_hold_v1::ZwpPointerGestureHoldV1,
    zwp_pointer_gesture_pinch_v1::ZwpPointerGesturePinchV1,
    zwp_pointer_gesture_swipe_v1::ZwpPointerGestureSwipeV1,
    zwp_pointer_gestures_v1::{self, ZwpPointerGesturesV1},
};
use smithay::wayland::pointer_gestures::{PointerGestureUserData, PointerGesturesState};
use smithay::reexports::wayland_protocols::wp::tablet::zv2::server::{
    zwp_tablet_manager_v2::{self, ZwpTabletManagerV2},
    zwp_tablet_seat_v2::ZwpTabletSeatV2,
    zwp_tablet_tool_v2::ZwpTabletToolV2,
    zwp_tablet_v2::ZwpTabletV2,
};
use smithay::wayland::tablet_manager::{
    TabletManagerState, TabletSeatUserData, TabletToolUserData, TabletUserData,
};
use smithay::wayland::relative_pointer::{RelativePointerManagerState, RelativePointerUserData};
use smithay::reexports::wayland_protocols::wp::idle_inhibit::zv1::server::zwp_idle_inhibit_manager_v1::{
    self, ZwpIdleInhibitManagerV1,
};
use smithay::reexports::wayland_protocols::wp::idle_inhibit::zv1::server::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use smithay::wayland::idle_inhibit::inhibitor::IdleInhibitorState;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::WpPresentationFeedback;
use smithay::reexports::wayland_protocols::wp::fractional_scale::v1::server::wp_fractional_scale_manager_v1::{
    self, WpFractionalScaleManagerV1,
};
use smithay::reexports::wayland_protocols::wp::fractional_scale::v1::server::wp_fractional_scale_v1::WpFractionalScaleV1;
use smithay::reexports::wayland_protocols::wp::viewporter::server::wp_viewport::WpViewport;
use smithay::reexports::wayland_protocols::wp::viewporter::server::wp_viewporter::{
    self, WpViewporter,
};
use smithay::wayland::fractional_scale::{FractionalScaleData, FractionalScaleManagerState};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::OrgKdeKwinServerDecoration;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::{
    self, OrgKdeKwinServerDecorationManager,
};
use smithay::wayland::shell::kde::decoration::{
    KdeDecorationManagerGlobalData, KwinServerDecorationData,
};
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use smithay::wayland::shell::wlr_layer::WlrLayerShellGlobalData;
use smithay::wayland::shell::xdg::ToplevelSurface;
use smithay::wayland::shell::xdg::decoration::XdgDecorationManagerGlobalData;
use smithay::wayland::viewporter::{ViewportCachedState, ViewportState, ViewporterState};
use smithay::backend::renderer::buffer_dimensions;
use smithay::reexports::wayland_protocols::xdg::activation::v1::server::xdg_activation_token_v1::XdgActivationTokenV1;
use smithay::reexports::wayland_protocols::xdg::activation::v1::server::xdg_activation_v1::{
    self, XdgActivationV1,
};
use smithay::wayland::xdg_activation::{ActivationTokenData, XdgActivationState};
use smithay::reexports::wayland_protocols::wp::security_context::v1::server::wp_security_context_manager_v1::WpSecurityContextManagerV1;
use smithay::wayland::{Dispatch2, GlobalData, GlobalDispatch2};

pub use capture::{ByTheCard, Room, Shared, Wanted};
use changed::{Area, Changed, Changes, Form};
pub use dma::Offer;
pub use drawn::{
    Canvas, Drawn, Elsewhere, Gist, Imported, Onto, Picture, Readied, Textures, before_the_pointer,
    captured, imported, imported_beside, shows, standing,
};
pub use edged::Edges;
use ending::{Endings, Opener};
pub use farewell::Farewell;
pub(crate) use farewell::program;
use farewell::{Farewells, LET_GO, Leaves, Who};
pub use filled::filled;
use frames::Owed;
pub use heads::{Head, HeadMode, HeadShown, settings_wished};
use held::{Held, Kind, Limits, Over};
use joined::Update;
#[cfg(test)]
pub use layouts::LayoutTold;
pub use layouts::LayoutsTold;
pub use leaving::OpenTold;
pub use life::elsewhere::Ask as AskOthers;
#[cfg(test)]
pub use life::runner::Runner;
pub use life::{Given, Greeting, LOOKS, Life, Power, Process, Programs, Undone};
pub use listed::WindowTold;
pub use lock::{LockNow, LockedBy};
pub use outputs::Lit;
use outputs::Outputs;
pub use points::{GONE, Timelines};
use points::{Pair, Point, Points, Release};
pub use rounded::{Rounds, ready as rounds_corners};
use seat::Hands;
use shell::Shell;
use shown::Shown;
use unfinished::{Asked, Unfinished};
use waiting::{Count, Queue, Sent, Waits};
use wishes::Said;
pub use wm::Monitor;

pub const CLIENTS: usize = 256;
pub const WAITING: usize = 1024;
pub const UNCOMMITTED: usize = 64;
pub const UNREAD: usize = 1024 * 1024;
const SAID: usize = 16;

type Waiting = Update<WlBuffer, WlCallback, Look>;
type Queued = Queue<ObjectId, WlBuffer, WlCallback, Look>;
pub const NO_MEMORY: u32 = 2;
pub const ACCEPTS: usize = 8;
pub const INTAKE_PAUSE: Duration = Duration::from_secs(1);

pub trait Intake {
    fn accept(&self) -> io::Result<Option<UnixStream>>;
}

impl Intake for ListeningSocket {
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        ListeningSocket::accept(self)
    }
}

pub fn stamp(elapsed: Duration) -> u32 {
    u32::try_from(elapsed.as_millis() % (u128::from(u32::MAX) + 1)).unwrap_or(0)
}

static NO_CLIENT: LazyLock<CompositorClientState> = LazyLock::new(CompositorClientState::default);

struct Guest {
    compositor: CompositorClientState,
    waits: Count,
    left: Arc<Mutex<Option<ClientId>>>,
    leaves: Leaves,
    sandboxed: bool,
    manager: AtomicBool,
    by_hand: bool,
    x11: bool,
    locks: bool,
    opener: Option<Opener>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    App,
    X11,
    Manager,
    ManagerByHand,
    LockProgram,
    LoginProgram,
}

fn trusted(client: &Client) -> bool {
    client
        .get_data::<Guest>()
        .is_some_and(|guest| !guest.sandboxed)
}

fn may_lock(client: &Client) -> bool {
    let data = client.get_data::<Guest>();
    data.is_some_and(|guest| guest.locks || !guest.sandboxed)
}

fn from_x11(client: &Client) -> bool {
    client.get_data::<Guest>().is_some_and(|guest| guest.x11)
}

impl ClientData for Guest {
    fn initialized(&self, _client: ClientId) {}

    fn disconnected(&self, client: ClientId, reason: DisconnectReason) {
        *self.left.lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
        if let DisconnectReason::ProtocolError(error) = reason {
            self.leaves.with(error);
        }
    }
}

#[derive(Clone)]
struct Look {
    scale: i32,
    turn: Transform,
    opaque: Option<RegionAttributes>,
    input: Option<RegionAttributes>,
    view: ViewportCachedState,
    said: Said,
}

impl Look {
    fn of(surface: &SurfaceAttributes, view: ViewportCachedState, said: Said) -> Look {
        Look {
            scale: surface.buffer_scale,
            turn: surface.buffer_transform,
            opaque: surface.opaque_region.clone(),
            input: surface.input_region.clone(),
            view,
            said,
        }
    }

    fn onto(
        self,
        surface: &mut SurfaceAttributes,
        view: &mut ViewportCachedState,
        said: &mut Said,
    ) {
        surface.buffer_scale = self.scale;
        surface.buffer_transform = self.turn;
        surface.opaque_region = self.opaque;
        surface.input_region = self.input;
        *view = self.view;
        *said = self.said;
    }
}

fn lift(surface: &WlSurface) -> Waiting {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let pending = cached.pending();
        let view = *states.cached_state.get::<ViewportCachedState>().pending();
        let said = states.cached_state.get::<Said>().pending().clone();
        Update {
            picture: pending.buffer.take().map(|given| match given {
                BufferAssignment::NewBuffer(buffer) => Some(buffer),
                BufferAssignment::Removed => None,
            }),
            points: points::lifted(states),
            moved: pending.buffer_delta.take().map(|by| (by.x, by.y)),
            changed: std::mem::take(states.cached_state.get::<Changed>().pending()),
            frames: std::mem::take(&mut pending.frame_callbacks),
            look: Look::of(pending, view, said),
        }
    })
}

fn alive(mut update: Waiting) -> Waiting {
    update.picture = update
        .picture
        .map(|picture| picture.filter(WlBuffer::is_alive));
    update
}

fn lay(surface: &WlSurface, update: Waiting) {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let pending = cached.pending();
        pending.buffer = update.picture.map(|picture| match picture {
            Some(buffer) => BufferAssignment::NewBuffer(buffer),
            None => BufferAssignment::Removed,
        });
        points::laid(states, update.points);
        pending.buffer_delta = update.moved.map(Into::into);
        pending.frame_callbacks = update.frames;
        *states.cached_state.get::<Changed>().pending() = update.changed;
        let mut view = states.cached_state.get::<ViewportCachedState>();
        let mut said = states.cached_state.get::<Said>();
        update.look.onto(pending, view.pending(), said.pending());
    });
}

fn looks_as_committed(surface: &WlSurface, queued: &Queued) {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let mut view = states.cached_state.get::<ViewportCachedState>();
        let mut said = states.cached_state.get::<Said>();
        let look = match queued.newest(&surface.id()) {
            Some(look) => look.clone(),
            None => Look::of(cached.current(), *view.current(), said.current().clone()),
        };
        look.onto(cached.pending(), view.pending(), said.pending());
    });
}

fn numbered(
    surface: &WlSurface,
    (ticket, closes): (u64, bool),
    waited: bool,
) -> (Sent<WlBuffer, WlCallback, Look>, Option<Point>) {
    with_states(surface, |states| {
        let mut waits = states.cached_state.get::<Waits>();
        let waits = waits.pending();
        waits.ticket = ticket;
        waits.closes = closes;
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let pending = cached.pending();
        let view = *states.cached_state.get::<ViewportCachedState>().pending();
        let said = states.cached_state.get::<Said>().pending().clone();
        let Pair { acquire, release } = points::lifted(states);
        let commit = Sent {
            ticket,
            picture: match &pending.buffer {
                Some(BufferAssignment::NewBuffer(buffer)) if waited || buffer.is_alive() => {
                    Some(buffer.clone())
                }
                _ => None,
            },
            release,
            frames: pending.frame_callbacks.clone(),
            look: Look::of(pending, view, said),
        };
        (commit, acquire)
    })
}

fn waiting_commits(client: &Client) -> usize {
    client
        .get_data::<Guest>()
        .map_or(0, |guest| guest.waits.now())
}

fn room_for_files() -> u64 {
    let limit = getrlimit(Limited::Nofile);
    if limit.current != limit.maximum {
        let all = Rlimit {
            current: limit.maximum,
            maximum: limit.maximum,
        };
        let _ = setrlimit(Limited::Nofile, all);
    }
    getrlimit(Limited::Nofile).current.unwrap_or(u64::MAX)
}

#[derive(Debug)]
struct Gifts {
    first: u64,
    last: u64,
    changes: Arc<Changes>,
    release: Option<Release>,
}

pub struct Server {
    display: Option<Display<Server>>,
    handle: DisplayHandle,
    compositor: CompositorState,
    shm: ShmState,
    started: Instant,
    waiting: Vec<Owed>,
    surfaces: Vec<Weak<WlSurface>>,
    feedbacks: presented::Feedbacks<ObjectId, WpPresentationFeedback>,
    held: Held<ClientId>,
    shown: Shown<ObjectId, WlBuffer>,
    given: HashMap<ObjectId, Gifts>,
    gifts: u64,
    joined: HashMap<ObjectId, (WlSurface, Waiting)>,
    queued: Queued,
    tickets: u64,
    unfinished: Unfinished<Client, ObjectId>,
    lost: bool,
    dma: dma::Dma,
    points: Points,
    leaving: Vec<WlBuffer>,
    parting: Vec<WlBuffer>,
    parted: HashMap<ObjectId, Gifts>,
    waits: Count,
    shell: Shell,
    hands: Hands,
    outputs: Outputs,
    cursor: cursor::Cursor,
    idle: idle::Idle,
    lock: lock::Lock,
    panels: panels::Panels,
    heads: heads::Heads,
    captures: capture::Captures,
    listed: listed::Listed,
    bare: bare::Bare,
    asked: asked::Asked,
    bars: bars::Bars,
    clip: clip::Clip,
    load: carried::Load,
    dropped: HashMap<ObjectId, handed::Dropped>,
    sandboxes: sandbox::Sandboxes,
    endings: Endings,
    wm: wm::Wm,
    pulse: Option<Pulse>,
    effects: bool,
    motions: bach_model::Motions,
    glides: bool,
    activation: XdgActivationState,
    #[cfg(test)]
    apart: bool,
    left: Arc<Mutex<Option<ClientId>>>,
    farewells: Farewells,
    said: Vec<String>,
}

impl Server {
    pub fn draws_effects(&mut self, effects: bool) {
        self.effects = effects;
    }

    pub fn moves(&mut self, glides: bool) {
        self.glides = glides;
        self.glide(false);
    }

    pub fn arrive(&mut self) {
        self.motions.arrive();
    }

    pub fn moving(&self) -> bool {
        self.motions.moving()
    }

    fn glide(&mut self, jumps: bool) {
        if !self.glides && !self.shell.windows.has_an_overview() {
            self.motions.stop();
            return;
        }
        let jumps = jumps || !self.glides || self.locked() || self.wm.dragging();
        let now = self.moment();
        let wm = &self.wm;
        let waits = |id| wm.waits_to_show(id);
        let windows = &self.shell.windows;
        self.motions
            .follow(windows, &wm.workspaces, waits, jumps, now);
    }

    #[cfg(not(test))]
    fn moment(&self) -> bach_model::Moment {
        bach_model::Moment(u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX))
    }

    #[cfg(test)]
    fn moment(&self) -> bach_model::Moment {
        bach_model::Moment(self.wm.clock.saturating_mul(1000))
    }

    pub(crate) fn for_real_screens() -> Result<Server, String> {
        let mut server = Server::new()?;
        server.offers_idle();
        server.offers_lock();
        server.offers_heads();
        server.offers_capture();
        server.offers_presentation();
        Ok(server)
    }

    pub(crate) fn for_a_login() -> Result<Server, String> {
        let mut server = Server::new()?;
        server.serves_a_login();
        server.offers_idle();
        server.offers_lock();
        server.offers_presentation();
        Ok(server)
    }

    pub fn new() -> Result<Server, String> {
        let mut display =
            Display::<Server>::new().map_err(|e| format!("cannot start a Wayland server: {e}"))?;
        let unfinished = Unfinished::beside(display.backend().poll_fd())?;
        let handle = display.handle();
        handle.set_default_max_buffer_size(UNREAD);
        let compositor = CompositorState::new::<Server>(&handle);
        CursorShapeManagerState::new::<Server>(&handle);
        handle.create_global::<Server, ZwpPointerConstraintsV1, ()>(1, ());
        RelativePointerManagerState::new::<Server>(&handle);
        PointerGesturesState::new::<Server>(&handle);
        TabletManagerState::new::<Server>(&handle);
        let clip = clip::Clip::new(&handle);
        handle
            .create_global::<Server, WpSecurityContextManagerV1, ()>(sandbox::MANAGER_VERSION, ());
        handle.create_global::<Server, protocol::server::bach_wm_v1::BachWmV1, ()>(wm::VERSION, ());
        handle.create_global::<Server, ExtWorkspaceManagerV1, ()>(bars::MANAGER_VERSION, ());
        ViewporterState::new::<Server>(&handle);
        FractionalScaleManagerState::new::<Server>(&handle);
        let bare = bare::Bare::new(&handle);
        let asked = asked::Asked::new(&handle);
        let panels = panels::Panels::new(&handle);
        let shm = ShmState::new::<Server>(&handle, Vec::new());
        let activation = XdgActivationState::new::<Server>(&handle);
        let shell = Shell::new(&handle);
        let (hands, unkeyed) = Hands::new(&handle);
        let outputs = Outputs::new(&handle);
        let endings = Endings::new(&handle);
        let files = room_for_files();
        let limits = Limits::with_room_for(files);
        let said = limits
            .short_of_files(files)
            .into_iter()
            .chain(unkeyed)
            .collect();
        Ok(Server {
            display: Some(display),
            handle,
            compositor,
            shm,
            started: Instant::now(),
            waiting: Vec::new(),
            surfaces: Vec::new(),
            feedbacks: presented::Feedbacks::new(),
            held: Held::new(limits),
            shown: Shown::new(),
            given: HashMap::new(),
            gifts: 0,
            joined: HashMap::new(),
            queued: Queue::new(),
            tickets: 0,
            unfinished,
            lost: false,
            dma: dma::Dma::default(),
            points: Points::default(),
            leaving: Vec::new(),
            parting: Vec::new(),
            parted: HashMap::new(),
            waits: Count::default(),
            shell,
            hands,
            outputs,
            cursor: cursor::Cursor::from_settings(),
            idle: idle::Idle::new(Instant::now()),
            lock: lock::Lock::default(),
            panels,
            heads: heads::Heads::default(),
            captures: capture::Captures::default(),
            listed: listed::Listed::default(),
            bare,
            asked,
            bars: bars::Bars::default(),
            clip,
            load: carried::Load::default(),
            dropped: HashMap::new(),
            sandboxes: sandbox::Sandboxes::new(),
            endings,
            wm: wm::Wm::default(),
            pulse: None,
            effects: true,
            motions: bach_model::Motions::default(),
            glides: false,
            activation,
            #[cfg(test)]
            apart: false,
            left: Arc::default(),
            farewells: Farewells::default(),
            said,
        })
    }

    pub fn poll_fd(&mut self) -> Result<std::os::fd::OwnedFd, String> {
        self.unfinished
            .watched()
            .try_clone_to_owned()
            .map_err(|e| format!("cannot watch the Wayland server: {e}"))
    }

    pub fn welcome(&mut self, stream: UnixStream) -> Result<(), String> {
        self.take(stream, false, Role::App).map(drop)
    }

    #[cfg(test)]
    fn welcome_sandboxed(&mut self, stream: UnixStream) -> Result<(), String> {
        self.take(stream, true, Role::App).map(drop)
    }

    pub fn welcome_window_manager(&mut self, stream: UnixStream) -> Result<(), String> {
        self.welcome_manager(stream).map(drop)
    }

    pub(crate) fn welcome_manager(&mut self, stream: UnixStream) -> Result<ClientId, String> {
        self.take(stream, false, Role::Manager)
    }

    pub(crate) fn welcome_manager_by_hand(
        &mut self,
        stream: UnixStream,
    ) -> Result<ClientId, String> {
        self.take(stream, false, Role::ManagerByHand)
    }

    pub(crate) fn welcome_lock_program(&mut self, stream: UnixStream) -> Result<ClientId, String> {
        self.take(stream, false, Role::LockProgram)
    }

    pub(crate) fn welcome_login_program(&mut self, stream: UnixStream) -> Result<ClientId, String> {
        self.take(stream, true, Role::LoginProgram)
    }

    pub(crate) fn connected(&self, client: &ClientId) -> bool {
        self.handle
            .backend_handle()
            .get_client_data(client.clone())
            .is_ok()
    }

    fn by_hand_unmanaged(&self, client: &ClientId) {
        if let Ok(data) = self.handle.backend_handle().get_client_data(client.clone())
            && let Some(guest) = data.downcast_ref::<Guest>()
            && guest.by_hand
        {
            guest.manager.store(false, Ordering::Relaxed);
        }
    }

    pub(crate) fn let_go(&mut self, client: &ClientId) {
        self.handle
            .backend_handle()
            .kill_client(client.clone(), DisconnectReason::ConnectionClosed);
        self.clears_away(client.clone());
    }

    fn take(
        &mut self,
        stream: UnixStream,
        sandboxed: bool,
        role: Role,
    ) -> Result<ClientId, String> {
        let locks = matches!(role, Role::LockProgram | Role::LoginProgram);
        if !locks && self.counted_clients() >= CLIENTS {
            return Err(format!(
                "a Wayland client was turned away: {CLIENTS} are already connected"
            ));
        }
        let display = self
            .display
            .as_mut()
            .ok_or("the Wayland server is busy dispatching")?;
        let opener = Opener::behind(stream.as_fd());
        display
            .handle()
            .insert_client(
                stream,
                Arc::new(Guest {
                    compositor: CompositorClientState::default(),
                    waits: Count::default(),
                    left: Arc::clone(&self.left),
                    leaves: self.farewells.of_one(),
                    sandboxed,
                    manager: AtomicBool::new(matches!(role, Role::Manager | Role::ManagerByHand)),
                    by_hand: role == Role::ManagerByHand,
                    x11: role == Role::X11,
                    locks,
                    opener,
                }),
            )
            .map(|client| {
                let who = match role {
                    Role::Manager | Role::ManagerByHand => Some(Who::WindowManager),
                    Role::LockProgram => Some(Who::LockProgram),
                    Role::LoginProgram => Some(Who::LoginProgram),
                    Role::App | Role::X11 => client
                        .get_credentials(&display.handle())
                        .ok()
                        .map(|who| Who::app(who.pid)),
                };
                if let (Some(who), Some(guest)) = (who, client.get_data::<Guest>()) {
                    guest.leaves.is(who);
                }
                client.id()
            })
            .map_err(|e| format!("cannot take a Wayland client: {e}"))
    }

    pub fn accept(&mut self, intake: &impl Intake) -> Result<Vec<String>, String> {
        self.accept_as(intake, false, Role::App)
    }

    fn accept_sandboxed(&mut self, intake: &impl Intake) -> Result<Vec<String>, String> {
        self.accept_as(intake, true, Role::App)
    }

    fn accept_as(
        &mut self,
        intake: &impl Intake,
        sandboxed: bool,
        role: Role,
    ) -> Result<Vec<String>, String> {
        let mut refused = Vec::new();
        for _ in 0..ACCEPTS {
            match intake.accept() {
                Ok(Some(stream)) => {
                    if let Err(error) = self.take(stream, sandboxed, role) {
                        refused.push(error);
                    }
                }
                Ok(None) => break,
                Err(error) => return Err(format!("cannot take a Wayland client: {error}")),
            }
        }
        Ok(refused)
    }

    pub fn dispatch(&mut self) -> Result<(), String> {
        self.wm_tick();
        let Some(mut display) = self.display.take() else {
            return Ok(());
        };
        let dispatched = display.dispatch_clients(self);
        self.display = Some(display);
        self.finishes();
        self.ends_apps();
        self.reap();
        self.aim();
        self.tell_where();
        self.outputs.tidy(&self.handle, Instant::now());
        self.dma.tidy(&self.handle, Instant::now());
        dispatched
            .map(drop)
            .map_err(|e| format!("cannot read from Wayland clients: {e}"))
    }

    fn finishes(&mut self) -> bool {
        let mut looked = false;
        if !self.unfinished.is_empty() {
            let finished = self.unfinished.finished();
            let apps = if std::mem::take(&mut self.lost) {
                self.unfinished.apps()
            } else {
                finished
            };
            looked = !apps.is_empty();
            let handle = self.handle.clone();
            for app in apps {
                self.client_compositor_state(&app)
                    .blocker_cleared(self, &handle);
            }
            self.unfinished.tidy();
            self.settles();
        }
        self.cards_go();
        looked
    }

    fn reap(&mut self) -> bool {
        let left = self
            .left
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(client) = left else {
            return false;
        };
        self.clears_away(client);
        let mut here = Vec::new();
        self.handle
            .backend_handle()
            .with_all_clients(|client| here.push(client));
        self.held.keep(|app| here.contains(app));
        true
    }

    fn clears_away(&mut self, client: ClientId) {
        let Some(mut display) = self.display.take() else {
            return;
        };
        let _ = display.backend().dispatch_single_client(self, client);
        self.display = Some(display);
    }

    pub fn farewells(&mut self) -> Vec<Farewell> {
        self.farewells.take()
    }

    pub fn said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    fn say(&mut self, text: String) {
        if self.said.len() < SAID {
            self.said.push(text);
        }
    }

    fn sandboxes(&mut self) -> Vec<sandbox::Opened> {
        self.sandboxes.take()
    }

    fn made(&mut self, client: &Client, kind: Kind) {
        let _ = self.held.queued(self.waits.now());
        if kind.files() > 0 {
            self.cards_go();
        }
        if let Err(over) = self.held.made(&client.id(), kind) {
            self.refuse(client, over);
        }
    }

    fn refuse(&mut self, client: &Client, over: Over) {
        self.throws_out(&client.id(), &over);
    }

    fn throws_out(&mut self, client: &ClientId, over: &Over) {
        let backend = self.handle.backend_handle();
        let mut display = None;
        let _ = backend.with_all_objects_for(client.clone(), |object| {
            if object.protocol_id() == 1 {
                display = Some(object);
            }
        });
        let message = format!("{LET_GO}{over}");
        match (display, CString::new(message.clone())) {
            (Some(display), Ok(text)) => backend.post_error(display, NO_MEMORY, text),
            _ => backend.kill_client(
                client.clone(),
                DisconnectReason::ProtocolError(ProtocolError {
                    code: NO_MEMORY,
                    object_id: 1,
                    object_interface: "wl_display".to_string(),
                    message,
                }),
            ),
        }
    }

    fn show(
        &mut self,
        surface: &WlSurface,
        picture: Option<(WlBuffer, Option<Release>)>,
        changed: Changed,
    ) {
        if let Some((buffer, release)) = picture {
            self.gifts = self.gifts.wrapping_add(1);
            let last = self.gifts;
            let gifts = self.given.entry(surface.id()).or_insert_with(|| Gifts {
                first: last,
                last,
                changes: Arc::default(),
                release: None,
            });
            gifts.last = last;
            gifts.release = release;
            Arc::make_mut(&mut gifts.changes).gives(last, changed);
            let free = self.shown.show(surface.id(), Some(buffer));
            self.free(free);
            return;
        }
        let given = self.given.remove(&surface.id());
        let last = self.shown.on(&surface.id()).cloned();
        let free = self.shown.show(surface.id(), None);
        if !self.closes_slowly() {
            self.free(free);
            return;
        }
        self.parted.extend(given.map(|given| (surface.id(), given)));
        let last = last.filter(|buffer| get_dmabuf(buffer).is_ok());
        self.free(free);
        if let Some(last) = last.filter(|buffer| !self.parting.contains(buffer)) {
            self.parting.push(last);
        }
    }

    fn closes_slowly(&self) -> bool {
        let laid = self.shell.windows.laid();
        self.glides
            && laid.is_some_and(|laid| laid.paces.contains_key(&bach_model::Animation::Close))
    }

    fn glides_slowly(&self) -> bool {
        let laid = self.shell.windows.laid();
        self.glides
            && laid.is_some_and(|laid| laid.paces.contains_key(&bach_model::Animation::Move))
    }

    fn still_holds(&self, surface: &ObjectId, given: u64, by_the_card: bool) -> bool {
        match self.parted.get(surface) {
            Some(gifts) => given >= gifts.first && (!by_the_card || given == gifts.last),
            None => {
                let gifts = self.given.get(surface);
                !by_the_card || gifts.is_some_and(|gifts| given == gifts.last)
            }
        }
    }

    fn parts(&mut self) {
        self.parted.clear();
        self.leaving.append(&mut self.parting);
        self.settles();
    }

    fn loses_its_role(&mut self, surface: &WlSurface) {
        self.show(surface, None, Changed::default());
        self.queued.outdates(&surface.id());
        self.feedbacks_outdated(surface);
        self.settles();
    }

    fn waits(&self, buffer: &WlBuffer) -> bool {
        self.queued.holds(buffer)
            || self.joined.values().any(|(_, waiting)| {
                waiting.picture.as_ref().and_then(Option::as_ref) == Some(buffer)
            })
    }

    fn free(&mut self, buffer: Option<WlBuffer>) {
        self.leaving.extend(buffer);
    }

    fn settles(&mut self) {
        let mut leaving = std::mem::take(&mut self.leaving);
        while let Some(buffer) = leaving.pop() {
            leaving.retain(|other| *other != buffer);
            let held = self.shown.shows(&buffer) || self.parting.contains(&buffer);
            if !held && !self.waits(&buffer) {
                buffer.release();
            }
        }
    }

    fn joins(&mut self, client: &Client, surface: &WlSurface) {
        let update = alive(lift(surface));
        let (free, frames) = match self.joined.get_mut(&surface.id()) {
            Some((_, waiting)) => (waiting.then(update), waiting.frames.len()),
            None => {
                let frames = update.frames.len();
                self.joined.insert(surface.id(), (surface.clone(), update));
                (None, frames)
            }
        };
        self.free(free);
        if frames + self.queued.frames(&surface.id()) > UNCOMMITTED {
            self.refuse(client, Over::Frames(UNCOMMITTED));
        }
    }

    fn gathers(&mut self, top: &WlSurface) -> Vec<(WlSurface, Waiting)> {
        let mut below: Vec<WlSurface> = get_children(top)
            .into_iter()
            .filter(is_sync_subsurface)
            .collect();
        let mut at = 0;
        while let Some(parent) = below.get(at).cloned() {
            below.extend(get_children(&parent));
            at += 1;
        }
        let mut aside = Vec::new();
        for surface in below {
            let uncommitted = lift(&surface);
            match self.joined.remove(&surface.id()) {
                Some((_, waiting)) => lay(&surface, waiting),
                None => looks_as_committed(&surface, &self.queued),
            }
            aside.push((surface, uncommitted));
        }
        if let Some((_, mut waiting)) = self.joined.remove(&top.id()) {
            let free = waiting.then(alive(lift(top)));
            self.free(free);
            lay(top, waiting);
        }
        aside
    }

    fn commits(
        &mut self,
        client: &Client,
        (surface, waited): (&WlSurface, bool),
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let Some(data) = surface.data::<SurfaceUserData>() else {
            return;
        };
        let aside = self.gathers(surface);
        if !self.numbers(client, (surface, waited), &aside) {
            return;
        }
        let commit = wl_surface::Request::Commit;
        let lent = self.is_a_face(surface) && with_states(surface, fitted::names_its_size);
        Dispatch2::<WlSurface, Server>::request(
            data, self, client, surface, commit, dhandle, data_init,
        );
        if lent {
            with_states(surface, fitted::forgets_its_size);
        }
        let mut crowded = self.queued.frames(&surface.id()) > UNCOMMITTED;
        for (below, uncommitted) in aside {
            lay(&below, uncommitted);
            crowded |= self.queued.frames(&below.id()) > UNCOMMITTED;
        }
        if crowded {
            self.refuse(client, Over::Frames(UNCOMMITTED));
        }
    }

    fn numbers(
        &mut self,
        client: &Client,
        (top, waited): (&WlSurface, bool),
        aside: &[(WlSurface, Waiting)],
    ) -> bool {
        let mut waits_for: Vec<Asked<ObjectId>> = Vec::new();
        let below = aside.iter().map(|(below, _)| (below, true));
        for (surface, waited) in std::iter::once((top, waited)).chain(below) {
            self.tickets += 1;
            let (commit, acquire) = numbered(surface, (self.tickets, surface == top), waited);
            self.feedbacks_sent(surface, self.tickets);
            if let Some(picture) = commit.picture.as_ref().and_then(|b| get_dmabuf(b).ok()) {
                let signs = match acquire {
                    Some(point) => match self.points.awaits(point) {
                        Ok(sign) => sign.into_iter().collect(),
                        Err(_) => {
                            self.refuse(client, Over::Untold);
                            return false;
                        }
                    },
                    None => unfinished::unfinished(picture),
                };
                if !signs.is_empty() {
                    let surface = surface.id();
                    waits_for.push(Asked { surface, signs });
                }
            }
            self.queued.sent(surface.id(), commit);
        }
        if !waits_for.is_empty() {
            add_blocker(top, self.unfinished.awaits(client.clone(), waits_for));
        }
        true
    }

    fn catches_up(
        &mut self,
        client: &Client,
        alone: &WlSurface,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let mut ready = vec![alone.clone()];
        let mut at = 0;
        while let Some(parent) = ready.get(at).cloned() {
            ready.extend(get_children(&parent));
            at += 1;
        }
        ready.retain(|surface| {
            self.joined.contains_key(&surface.id()) && !is_sync_subsurface(surface)
        });
        for surface in ready {
            let Some((_, waiting)) = self.joined.remove(&surface.id()) else {
                continue;
            };
            let uncommitted = lift(&surface);
            lay(&surface, waiting);
            self.commits(client, (&surface, true), dhandle, data_init);
            lay(&surface, uncommitted);
        }
    }

    fn files_fit(&mut self) -> Result<(), Over> {
        let waiting = self.waits.now();
        self.held.queued(waiting).or_else(|_| {
            self.cards_go();
            self.held.queued(waiting)
        })
    }

    fn guard_commits(&mut self, client: &Client) {
        let waiting = waiting_commits(client);
        let most = self.held.limits().commits;
        if waiting > most {
            let over = if self.unfinished.has(client) {
                Over::Unfinished(most)
            } else {
                Over::Commits(most)
            };
            self.refuse(client, over);
        } else if waiting > 0
            && let Err(over) = self.files_fit()
        {
            self.refuse(client, over);
        }
    }

    fn guard_frames(&mut self, surface: &WlSurface) {
        let waiting = with_states(surface, |states| {
            states
                .cached_state
                .get::<SurfaceAttributes>()
                .pending()
                .frame_callbacks
                .len()
        });
        if waiting > UNCOMMITTED
            && let Some(client) = surface.client()
        {
            self.refuse(&client, Over::Frames(UNCOMMITTED));
        }
    }

    pub fn flush(&mut self) -> Result<(), String> {
        if self.reap() {
            self.aim();
            self.tell_where();
        }
        match self.display.as_mut() {
            Some(display) => display
                .flush_clients()
                .map_err(|e| format!("cannot write to Wayland clients: {e}")),
            None => Ok(()),
        }
    }

    fn turns(&mut self) {
        let applied = self.finishes();
        self.ends_apps_once_all_is_read();
        let left = self.reap();
        self.feedbacks_of_lost_frames();
        if applied || left {
            self.aim();
            self.tell_where();
        }
        self.wm_tick();
    }

    fn time(&self) -> u32 {
        stamp(self.started.elapsed())
    }

    pub fn clients(&self) -> usize {
        self.connected_clients().len()
    }

    fn counted_clients(&self) -> usize {
        let backend = self.handle.backend_handle();
        let counts = |client: &ClientId| {
            backend.get_client_data(client.clone()).is_ok_and(|data| {
                data.downcast_ref::<Guest>()
                    .is_none_or(|guest| !guest.locks)
            })
        };
        self.connected_clients()
            .iter()
            .filter(|client| counts(client))
            .count()
    }

    fn connected_clients(&self) -> Vec<ClientId> {
        let mut clients = Vec::new();
        self.handle
            .backend_handle()
            .with_all_clients(|client| clients.push(client));
        clients
    }
}

impl CompositorHandler for Server {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        client
            .get_data::<Guest>()
            .map_or(&NO_CLIENT, |guest| &guest.compositor)
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        self.surfaces.push(surface.downgrade());
        let Some(client) = surface.client() else {
            return;
        };
        if let Some(guest) = client.get_data::<Guest>() {
            let counted = Waits::counted_by(guest.waits.clone(), self.waits.clone());
            with_states(surface, |states| {
                *states.cached_state.get::<Waits>().pending() = counted;
            });
        }
    }

    fn commit(&mut self, surface: &WlSurface) {
        let (frames, given, changed, ticket, closes) = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            let current = cached.current();
            current.damage.clear();
            let mut waits = states.cached_state.get::<Waits>();
            let waits = waits.current();
            (
                std::mem::take(&mut current.frame_callbacks),
                current.buffer.take(),
                std::mem::take(states.cached_state.get::<Changed>().current()),
                waits.ticket,
                waits.closes,
            )
        });
        let outdated = self.queued.outdated(&surface.id(), ticket);
        let whole = self.queued.applied(&surface.id(), ticket);
        self.feedbacks_applied(surface, ticket);
        self.answers_later(surface, frames);
        if outdated {
            if let Some(BufferAssignment::NewBuffer(buffer)) = given {
                self.free(Some(buffer));
            }
            return;
        }
        if smithay::wayland::compositor::get_role(surface)
            == Some(smithay::wayland::seat::CURSOR_IMAGE_ROLE)
        {
            cursor::offset(surface);
        }
        if smithay::wayland::compositor::get_role(surface)
            == Some(smithay::wayland::selection::data_device::DND_ICON_ROLE)
        {
            self.icon_moves(surface);
        }
        let painted = matches!(given, Some(BufferAssignment::NewBuffer(_)));
        match given {
            Some(BufferAssignment::NewBuffer(buffer)) => {
                let (known, release) = whole.unzip();
                let usable = buffer.is_alive() || known.as_ref() == Some(&buffer);
                let picture = usable.then_some((buffer, release.flatten()));
                self.show(surface, picture, changed);
            }
            Some(BufferAssignment::Removed) => self.show(surface, None, changed),
            None => {
                if !changed.is_empty()
                    && let Some(gifts) = self.given.get_mut(&surface.id())
                {
                    Arc::make_mut(&mut gifts.changes).without_a_picture(changed);
                }
            }
        }
        if let Some(size) = self.shown.on(&surface.id()).and_then(buffer_dimensions) {
            with_states(surface, |states| fitted::checks(states, size));
            self.lock_fits(surface, size);
        }
        self.window_committed(surface, painted);
        self.panel_committed(surface);
        self.panels.may_listen_elsewhere();
        if closes {
            self.keeping_committed();
        }
    }
}

impl BufferHandler for Server {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl ShmHandler for Server {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

fn takes_changes(surface: &WlSurface) {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let mut changed = states.cached_state.get::<Changed>();
        for damage in cached.pending().damage.drain(..) {
            match damage {
                Damage::Buffer(area) => changed.pending().in_the_picture(Area::new(
                    (area.loc.x, area.loc.y),
                    (area.size.w, area.size.h),
                )),
                Damage::Surface(area) => changed.pending().on_the_surface(Area::new(
                    (area.loc.x, area.loc.y),
                    (area.size.w, area.size.h),
                )),
            }
        }
    });
}

fn commits_changes(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let pending = cached.pending();
        let view = *states.cached_state.get::<ViewportCachedState>().pending();
        let given = pending.buffer.as_ref().map(|given| match given {
            BufferAssignment::NewBuffer(buffer) => form_of(buffer),
            BufferAssignment::Removed => None,
        });
        states.cached_state.get::<Changed>().pending().is_committed(
            pending.buffer_scale,
            pending.buffer_transform,
            &view,
            given,
        );
        given.is_some()
    })
}

fn form_of(buffer: &WlBuffer) -> Option<Form> {
    let size = buffer_dimensions(buffer).filter(|_| buffer.is_alive())?;
    Some(Form {
        size: (size.w, size.h),
        format: with_buffer_contents(buffer, |_, _, data| data.format).ok(),
    })
}

pub trait Host: Sized + 'static {
    fn handle(&self) -> &LoopHandle<'static, Self>;
    fn pulse(&self) -> Pulse;
    fn server(&mut self) -> Option<&mut Server>;
    fn remark(&mut self, text: &str);
    fn note(&mut self, text: &str);
}

pub fn watch<S: Host>(
    handle: &LoopHandle<'static, S>,
    server: &mut Server,
) -> Result<RegistrationToken, String> {
    let fd = server.poll_fd()?;
    handle
        .insert_source(
            Generic::new(fd, Interest::READ, PollMode::Level),
            |_, _, state: &mut S| {
                let pulse = state.pulse();
                let _busy = pulse.busy(Doing::Clients);
                let Some(server) = state.server() else {
                    return Ok(PostAction::Continue);
                };
                let failed = server.dispatch().err();
                let said = server.said();
                let opened = server.sandboxes();
                if let Some(error) = failed {
                    state.note(&error);
                }
                for text in said {
                    state.remark(&text);
                }
                let handle = state.handle().clone();
                for sandbox in opened {
                    if let Err(error) = sandbox::listen(&handle, sandbox) {
                        state.remark(&error);
                    }
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| format!("cannot watch the Wayland clients: {e}"))
}

pub fn attach<S: Host, L: Intake + AsFd + 'static>(
    handle: &LoopHandle<'static, S>,
    server: &mut Server,
    listener: L,
) -> Result<(), String> {
    let watcher = watch(handle, server)?;
    takes_in(handle, listener, Role::App).inspect_err(|_| handle.remove(watcher))
}

pub(crate) fn attach_x11<S: Host>(
    handle: &LoopHandle<'static, S>,
    listener: UnixListener,
) -> Result<(), String> {
    takes_in(handle, listener, Role::X11)
}

fn takes_in<S: Host, L: Intake + AsFd + 'static>(
    handle: &LoopHandle<'static, S>,
    listener: L,
    role: Role,
) -> Result<(), String> {
    let own: Rc<Cell<Option<RegistrationToken>>> = Rc::default();
    let token = Rc::clone(&own);
    let intake = handle
        .insert_source(
            Generic::new(listener, Interest::READ, PollMode::Level),
            move |_, listener, state: &mut S| {
                let pulse = state.pulse();
                let _busy = pulse.busy(Doing::Clients);
                let Some(server) = state.server() else {
                    return Ok(PostAction::Continue);
                };
                match server.accept_as(&**listener, false, role) {
                    Ok(refused) => {
                        for error in refused {
                            state.remark(&error);
                        }
                        Ok(PostAction::Continue)
                    }
                    Err(error) => {
                        state.remark(&format!(
                            "{error}; no new clients for {} ms",
                            INTAKE_PAUSE.as_millis()
                        ));
                        if let Some(intake) = token.get() {
                            resume_later(state, intake);
                        }
                        Ok(PostAction::Disable)
                    }
                }
            },
        )
        .map_err(|e| format!("cannot take Wayland clients: {e}"))?;
    own.set(Some(intake));
    Ok(())
}

fn resume_later<S: Host>(state: &mut S, intake: RegistrationToken) {
    let timer = state.handle().insert_source(
        Timer::from_duration(INTAKE_PAUSE),
        move |_, (), state: &mut S| {
            if let Err(error) = state.handle().enable(&intake) {
                state.remark(&format!("cannot take Wayland clients again: {error}"));
            }
            TimeoutAction::Drop
        },
    );
    if let Err(error) = timer {
        state.remark(&format!(
            "cannot plan to take Wayland clients again: {error}"
        ));
    }
}

macro_rules! forward {
    ($($interface:ty, $data:ty, $makes:expr, $was:expr;)*) => {
        $(
            impl Dispatch<$interface, $data> for Server {
                fn request(
                    state: &mut Server,
                    client: &Client,
                    resource: &$interface,
                    request: <$interface as Resource>::Request,
                    data: &$data,
                    dhandle: &DisplayHandle,
                    data_init: &mut DataInit<'_, Server>,
                ) {
                    let makes: fn(&<$interface as Resource>::Request) -> Option<Kind> = $makes;
                    let made = makes(&request);
                    Dispatch2::<$interface, Server>::request(
                        data, state, client, resource, request, dhandle, data_init,
                    );
                    if let Some(kind) = made {
                        state.made(client, kind);
                    }
                }

                fn destroyed(state: &mut Server, client: ClientId, resource: &$interface, data: &$data) {
                    Dispatch2::<$interface, Server>::destroyed(data, state, client.clone(), resource);
                    let was: Option<Kind> = $was;
                    if let Some(kind) = was {
                        state.held.gone(&client, kind);
                    }
                }
            }
        )*
    };
}

macro_rules! forward_global {
    ($($interface:ty, $data:ty;)*) => {
        $(
            impl GlobalDispatch<$interface, $data> for Server {
                fn bind(
                    state: &mut Server,
                    dhandle: &DisplayHandle,
                    client: &Client,
                    resource: New<$interface>,
                    data: &$data,
                    data_init: &mut DataInit<'_, Server>,
                ) {
                    GlobalDispatch2::<$interface, Server>::bind(
                        data, state, dhandle, client, resource, data_init,
                    );
                    state.made(client, Kind::Door);
                }

                fn can_view(client: Client, data: &$data) -> bool {
                    GlobalDispatch2::<$interface, Server>::can_view(data, &client)
                }
            }
        )*
    };
}

forward_global! {
    ZwpRelativePointerManagerV1, GlobalData;
    ZwpPointerGesturesV1, GlobalData;
    ZwpTabletManagerV2, GlobalData;
    WpCursorShapeManagerV1, GlobalData;
    ZwpIdleInhibitManagerV1, GlobalData;
    WlCompositor, GlobalData;
    WlSubcompositor, GlobalData;
    WlShm, GlobalData;
    XdgWmBase, GlobalData;
    XdgActivationV1, GlobalData;
    WpViewporter, GlobalData;
    WpFractionalScaleManagerV1, GlobalData;
    ZxdgDecorationManagerV1, XdgDecorationManagerGlobalData;
    ZwlrLayerShellV1, WlrLayerShellGlobalData;
    OrgKdeKwinServerDecorationManager, KdeDecorationManagerGlobalData;
}

forward! {
    WlCompositor, GlobalData, |request| match request {
        wl_compositor::Request::CreateSurface { .. } => Some(Kind::Surface),
        wl_compositor::Request::CreateRegion { .. } => Some(Kind::Region),
        _ => None,
    }, Some(Kind::Door);
    WlSubcompositor, GlobalData, |request| match request {
        wl_subcompositor::Request::GetSubsurface { .. } => Some(Kind::Subsurface),
        _ => None,
    }, Some(Kind::Door);
    WlCallback, GlobalData, |_| None, None;
    WlShm, GlobalData, |request| match request {
        wl_shm::Request::CreatePool { .. } => Some(Kind::Pool),
        _ => None,
    }, Some(Kind::Door);
    WlShmPool, ShmPoolUserData, |request| match request {
        wl_shm_pool::Request::CreateBuffer { .. } => Some(Kind::Buffer),
        _ => None,
    }, Some(Kind::Pool);
    WlBuffer, ShmBufferUserData, |_| None, Some(Kind::Buffer);
    XdgWmBase, XdgWmBaseUserData, |request| match request {
        xdg_wm_base::Request::CreatePositioner { .. }
        | xdg_wm_base::Request::GetXdgSurface { .. } => Some(Kind::Shell),
        _ => None,
    }, Some(Kind::Door);
    XdgPopup, XdgShellSurfaceUserData, |_| None, Some(Kind::Shell);
    WlSeat, SeatUserData<Server>, |request| match request {
        wl_seat::Request::GetPointer { .. }
        | wl_seat::Request::GetKeyboard { .. }
        | wl_seat::Request::GetTouch { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    WlKeyboard, KeyboardUserData<Server>, |_| None, Some(Kind::Device);
    WlTouch, TouchUserData<Server>, |_| None, Some(Kind::Device);
    WpCursorShapeManagerV1, GlobalData, |request| match request {
        wp_cursor_shape_manager_v1::Request::GetPointer { .. }
        | wp_cursor_shape_manager_v1::Request::GetTabletToolV2 { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    ZwpRelativePointerManagerV1, GlobalData, |request| match request {
        zwp_relative_pointer_manager_v1::Request::GetRelativePointer { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    ZwpRelativePointerV1, RelativePointerUserData<Server>, |_| None, Some(Kind::Device);
    ZwpPointerGesturesV1, GlobalData, |request| match request {
        zwp_pointer_gestures_v1::Request::GetSwipeGesture { .. }
        | zwp_pointer_gestures_v1::Request::GetPinchGesture { .. }
        | zwp_pointer_gestures_v1::Request::GetHoldGesture { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    ZwpPointerGestureSwipeV1, PointerGestureUserData<Server>, |_| None, Some(Kind::Device);
    ZwpPointerGesturePinchV1, PointerGestureUserData<Server>, |_| None, Some(Kind::Device);
    ZwpPointerGestureHoldV1, PointerGestureUserData<Server>, |_| None, Some(Kind::Device);
    ZwpTabletManagerV2, GlobalData, |request| match request {
        zwp_tablet_manager_v2::Request::GetTabletSeat { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    ZwpTabletSeatV2, TabletSeatUserData<Server>, |_| None, None;
    ZwpTabletV2, TabletUserData, |_| None, None;
    ZwpTabletToolV2, TabletToolUserData<Server>, |_| None, None;
    ZwpIdleInhibitManagerV1, GlobalData, |request| match request {
        zwp_idle_inhibit_manager_v1::Request::CreateInhibitor { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    ZwpIdleInhibitorV1, IdleInhibitorState, |_| None, Some(Kind::Device);
    XdgActivationV1, GlobalData, |request| match request {
        xdg_activation_v1::Request::GetActivationToken { .. } => Some(Kind::Device),
        _ => None,
    }, Some(Kind::Door);
    XdgActivationTokenV1, ActivationTokenData, |_| None, Some(Kind::Device);
    WpViewporter, GlobalData, |request| match request {
        wp_viewporter::Request::GetViewport { .. } => Some(Kind::View),
        _ => None,
    }, Some(Kind::Door);
    WpViewport, ViewportState, |_| None, Some(Kind::View);
    WpFractionalScaleManagerV1, GlobalData, |request| match request {
        wp_fractional_scale_manager_v1::Request::GetFractionalScale { .. } => Some(Kind::View),
        _ => None,
    }, Some(Kind::Door);
    WpFractionalScaleV1, FractionalScaleData, |_| None, Some(Kind::View);
    ZxdgToplevelDecorationV1, ToplevelSurface, |_| None, Some(Kind::View);
    OrgKdeKwinServerDecorationManager, GlobalData, |request| match request {
        org_kde_kwin_server_decoration_manager::Request::Create { .. } => Some(Kind::View),
        _ => None,
    }, Some(Kind::Door);
    OrgKdeKwinServerDecoration, KwinServerDecorationData, |_| None, Some(Kind::View);
}

impl Dispatch<WlPointer, PointerUserData<Server>> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlPointer,
        request: wl_pointer::Request,
        data: &PointerUserData<Server>,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let wl_pointer::Request::SetCursor { serial, .. } = request
            && !state.may_set_cursor(client, serial)
        {
            return;
        }
        Dispatch2::<WlPointer, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WlPointer,
        data: &PointerUserData<Server>,
    ) {
        Dispatch2::<WlPointer, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<WpCursorShapeDeviceV1, CursorShapeDeviceUserData<Server>> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WpCursorShapeDeviceV1,
        request: wp_cursor_shape_device_v1::Request,
        data: &CursorShapeDeviceUserData<Server>,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let wp_cursor_shape_device_v1::Request::SetShape { serial, .. } = request
            && !state.may_set_cursor(client, serial)
        {
            return;
        }
        Dispatch2::<WpCursorShapeDeviceV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WpCursorShapeDeviceV1,
        data: &CursorShapeDeviceUserData<Server>,
    ) {
        Dispatch2::<WpCursorShapeDeviceV1, Server>::destroyed(
            data,
            state,
            client.clone(),
            resource,
        );
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<WlSubsurface, SubsurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlSubsurface,
        request: wl_subsurface::Request,
        data: &SubsurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let alone = matches!(request, wl_subsurface::Request::SetDesync);
        Dispatch2::<WlSubsurface, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if alone {
            state.catches_up(client, data.surface(), dhandle, data_init);
            state.guard_commits(client);
            state.settles();
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WlSubsurface,
        data: &SubsurfaceUserData,
    ) {
        Dispatch2::<WlSubsurface, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Subsurface);
        state.panels.may_listen_elsewhere();
    }
}

impl Dispatch<XdgPositioner, XdgPositionerUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &XdgPositioner,
        request: xdg_positioner::Request,
        data: &XdgPositionerUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if !shell::within_reach(&request) {
            resource.post_error(
                xdg_positioner::Error::InvalidInput,
                format!(
                    "Bach takes positions and sizes of popups up to {} only",
                    shell::REACH
                ),
            );
            return;
        }
        Dispatch2::<XdgPositioner, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &XdgPositioner,
        data: &XdgPositionerUserData,
    ) {
        Dispatch2::<XdgPositioner, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Shell);
    }
}

impl Dispatch<XdgSurface, XdgSurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &XdgSurface,
        request: xdg_surface::Request,
        data: &XdgSurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = matches!(
            request,
            xdg_surface::Request::GetToplevel { .. } | xdg_surface::Request::GetPopup { .. }
        );
        let frames = matches!(request, xdg_surface::Request::SetWindowGeometry { .. });
        Dispatch2::<XdgSurface, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if makes {
            state.made(client, Kind::Shell);
        }
        if frames {
            state.framed(resource);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &XdgSurface,
        data: &XdgSurfaceUserData,
    ) {
        Dispatch2::<XdgSurface, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Shell);
    }
}

impl Dispatch<XdgToplevel, XdgShellSurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &XdgToplevel,
        request: xdg_toplevel::Request,
        data: &XdgShellSurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let reparents = matches!(request, xdg_toplevel::Request::SetParent { .. });
        let renames = matches!(
            request,
            xdg_toplevel::Request::SetTitle { .. } | xdg_toplevel::Request::SetAppId { .. }
        );
        Dispatch2::<XdgToplevel, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if reparents {
            state.reparented(resource);
        }
        if renames {
            state.renamed(resource);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &XdgToplevel,
        data: &XdgShellSurfaceUserData,
    ) {
        Dispatch2::<XdgToplevel, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Shell);
    }
}

impl Dispatch<WlRegion, RegionUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlRegion,
        request: wl_region::Request,
        data: &RegionUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if regions::taken(resource, &request) {
            Dispatch2::<WlRegion, Server>::request(
                data, state, client, resource, request, dhandle, data_init,
            );
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, resource: &WlRegion, data: &RegionUserData) {
        Dispatch2::<WlRegion, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Region);
    }
}

impl Dispatch<WlSurface, SurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlSurface,
        request: wl_surface::Request,
        data: &SurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let frame = matches!(request, wl_surface::Request::Frame { .. });
        let damage = matches!(
            request,
            wl_surface::Request::Damage { .. } | wl_surface::Request::DamageBuffer { .. }
        );
        if matches!(request, wl_surface::Request::Commit) {
            if !state.commits_points(resource) {
                return;
            }
            let anew = commits_changes(resource);
            state.feedbacks_commit(resource, anew);
            #[cfg(test)]
            let joins = !state.apart;
            #[cfg(not(test))]
            let joins = true;
            if !joins {
                Dispatch2::<WlSurface, Server>::request(
                    data, state, client, resource, request, dhandle, data_init,
                );
            } else if is_sync_subsurface(resource) {
                state.joins(client, resource);
            } else {
                let waited = state.joined.contains_key(&resource.id());
                state.commits(client, (resource, waited), dhandle, data_init);
            }
            state.guard_commits(client);
            state.settles();
            return;
        }
        Dispatch2::<WlSurface, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if frame {
            state.guard_frames(resource);
        }
        if damage {
            takes_changes(resource);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WlSurface,
        data: &SurfaceUserData,
    ) {
        let unasked = with_states(resource, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            let pending = cached.pending();
            pending.buffer = None;
            std::mem::take(&mut pending.frame_callbacks)
        });
        Dispatch2::<WlSurface, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Surface);
        state.show(resource, None, Changed::default());
        state.unfinished.surface_gone(&resource.id());
        let queued: Vec<_> = state.queued.dropped(&resource.id()).collect();
        for commit in queued {
            state.free(commit.picture);
            state.answers_later(resource, commit.frames);
            state.lost = true;
        }
        if let Some((_, waiting)) = state.joined.remove(&resource.id()) {
            state.free(waiting.picture.flatten());
            state.answers_later(resource, waiting.frames);
        }
        state.answers_later(resource, unasked);
        state.settles();
        let gone = resource.id();
        state.surfaces.retain(|surface| surface.id() != gone);
        state.feedbacks_gone(resource);
        state.window_gone(resource);
        state.popup_gone(resource);
        state.panel_gone(resource);
        state.origin_gone(resource);
        state.panels.may_listen_elsewhere();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::wire::{Wire, answers, compositor, globals, surface, word, words};
    use super::*;

    #[test]
    fn a_client_is_answered_with_no_screen_at_all() {
        let mut server = Server::new().unwrap();
        let mut wire = Wire::new(&mut server);
        let callback = wire.id();
        wire.send(1, 0, &words(&[callback]));
        let reply = wire.read(&mut server);
        assert_eq!(word(&reply, 0), callback);
        assert_eq!(server.clients(), 1);
    }

    #[test]
    fn the_registry_offers_a_compositor_subsurfaces_shared_memory_windows_a_seat_cursor_shapes_output_sizes_the_clipboard_sandboxes_activation_workspaces_panels_kept_pointers_and_idle_only_when_asked()
     {
        let offered = |idle: bool| -> Vec<String> {
            let mut server = Server::new().unwrap();
            if idle {
                server.offers_idle();
            }
            let mut wire = Wire::new(&mut server);
            let registry = wire.id();
            wire.send(1, 1, &words(&[registry]));
            let events = wire.read(&mut server);
            let mut names: Vec<String> = globals(&events, registry)
                .into_iter()
                .map(|(_, interface)| interface)
                .collect();
            names.sort();
            names
        };
        assert_eq!(
            offered(false),
            vec![
                "ext_background_effect_manager_v1",
                "ext_data_control_manager_v1",
                "ext_workspace_manager_v1",
                "org_kde_kwin_server_decoration_manager",
                "wl_compositor",
                "wl_data_device_manager",
                "wl_seat",
                "wl_shm",
                "wl_subcompositor",
                "wp_cursor_shape_manager_v1",
                "wp_fractional_scale_manager_v1",
                "wp_security_context_manager_v1",
                "wp_viewporter",
                "xdg_activation_v1",
                "xdg_wm_base",
                "zwlr_data_control_manager_v1",
                "zwlr_layer_shell_v1",
                "zwp_pointer_constraints_v1",
                "zwp_pointer_gestures_v1",
                "zwp_primary_selection_device_manager_v1",
                "zwp_relative_pointer_manager_v1",
                "zwp_tablet_manager_v2",
                "zxdg_decoration_manager_v1",
                "zxdg_output_manager_v1"
            ]
        );
        assert_eq!(
            offered(true),
            vec![
                "ext_background_effect_manager_v1",
                "ext_data_control_manager_v1",
                "ext_idle_notifier_v1",
                "ext_workspace_manager_v1",
                "org_kde_kwin_server_decoration_manager",
                "wl_compositor",
                "wl_data_device_manager",
                "wl_seat",
                "wl_shm",
                "wl_subcompositor",
                "wp_cursor_shape_manager_v1",
                "wp_fractional_scale_manager_v1",
                "wp_security_context_manager_v1",
                "wp_viewporter",
                "xdg_activation_v1",
                "xdg_wm_base",
                "zwlr_data_control_manager_v1",
                "zwlr_layer_shell_v1",
                "zwp_idle_inhibit_manager_v1",
                "zwp_pointer_constraints_v1",
                "zwp_pointer_gestures_v1",
                "zwp_primary_selection_device_manager_v1",
                "zwp_relative_pointer_manager_v1",
                "zwp_tablet_manager_v2",
                "zxdg_decoration_manager_v1",
                "zxdg_output_manager_v1"
            ]
        );
    }

    #[test]
    fn frame_callbacks_are_answered_at_the_next_tick() {
        let mut server = Server::new().unwrap();
        let (mut wire, surface) = surface(&mut server);
        let callback = wire.id();
        wire.send(surface, 3, &words(&[callback]));
        wire.send(surface, 6, &[]);
        let before = wire.read(&mut server);
        assert!(before.is_empty() || word(&before, 0) != callback);
        server.tick();
        let after = wire.read(&mut server);
        assert_eq!(word(&after, 0), callback);
    }

    #[test]
    fn a_client_that_asks_for_frames_without_committing_is_let_go() {
        let mut server = Server::new().unwrap();
        let (mut other, _) = surface(&mut server);
        let (mut wire, surface) = surface(&mut server);
        for _ in 0..=UNCOMMITTED {
            let callback = wire.id();
            wire.send(surface, 3, &words(&[callback]));
        }
        wire.read(&mut server);
        assert_eq!(server.clients(), 1);
        let callback = other.id();
        other.send(1, 0, &words(&[callback]));
        let reply = other.read(&mut server);
        assert_eq!(word(&reply, 0), callback);
    }

    #[test]
    fn a_client_that_asks_too_many_frames_before_one_commit_is_let_go() {
        let mut server = Server::new().unwrap();
        let (mut other, kept) = surface(&mut server);
        let (mut wire, surface) = surface(&mut server);
        for _ in 0..=UNCOMMITTED {
            let callback = wire.id();
            wire.send(surface, 3, &words(&[callback]));
        }
        wire.send(surface, 6, &[]);
        wire.read(&mut server);
        assert_eq!(server.clients(), 1);
        assert!(server.waiting.is_empty());
        let callback = other.id();
        other.send(kept, 3, &words(&[callback]));
        other.send(kept, 6, &[]);
        other.read(&mut server);
        server.tick();
        let reply = other.read(&mut server);
        assert_eq!(word(&reply, 0), callback);
    }

    #[test]
    fn committed_damage_does_not_pile_up() {
        let mut server = Server::new().unwrap();
        let (mut wire, surface) = surface(&mut server);
        for _ in 0..100 {
            wire.send(surface, 9, &words(&[0, 0, 10, 10]));
            wire.send(surface, 6, &[]);
        }
        wire.read(&mut server);
        let kept = server.surfaces[0].upgrade().unwrap();
        let damage = with_states(&kept, |states| {
            states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .damage
                .len()
        });
        assert_eq!(damage, 0);
    }

    #[test]
    fn clients_past_the_limit_are_turned_away() {
        let mut server = Server::new().unwrap();
        let mut kept = Vec::new();
        for _ in 0..CLIENTS {
            let (ours, theirs) = UnixStream::pair().unwrap();
            server.welcome(ours).unwrap();
            kept.push(theirs);
        }
        let (ours, _theirs) = UnixStream::pair().unwrap();
        assert!(server.welcome(ours).is_err());
        assert_eq!(server.clients(), CLIENTS);
    }

    struct Queue {
        waiting: Cell<usize>,
        fails: bool,
    }

    impl Intake for Queue {
        fn accept(&self) -> io::Result<Option<UnixStream>> {
            if self.fails {
                return Err(io::Error::from_raw_os_error(24));
            }
            match self.waiting.get() {
                0 => Ok(None),
                left => {
                    self.waiting.set(left - 1);
                    UnixStream::pair().map(|(ours, _)| Some(ours))
                }
            }
        }
    }

    #[test]
    fn a_failed_accept_is_reported_and_not_fatal() {
        let mut server = Server::new().unwrap();
        let queue = Queue {
            waiting: Cell::new(0),
            fails: true,
        };
        assert!(server.accept(&queue).is_err());
        let mut wire = Wire::new(&mut server);
        let callback = wire.id();
        wire.send(1, 0, &words(&[callback]));
        assert_eq!(word(&wire.read(&mut server), 0), callback);
    }

    #[test]
    fn one_turn_takes_a_bounded_number_of_clients() {
        let mut server = Server::new().unwrap();
        let queue = Queue {
            waiting: Cell::new(ACCEPTS + 3),
            fails: false,
        };
        assert!(server.accept(&queue).unwrap().is_empty());
        assert_eq!(queue.waiting.get(), 3);
    }

    #[test]
    fn uncommitted_damage_does_not_pile_up() {
        let mut server = Server::new().unwrap();
        let (mut wire, surface) = surface(&mut server);
        for _ in 0..5 {
            for _ in 0..40 {
                wire.send(surface, 2, &words(&[0, 0, 10, 10]));
                wire.send(surface, 9, &words(&[0, 0, 10, 10]));
            }
            wire.read(&mut server);
        }
        let kept = server.surfaces[0].upgrade().unwrap();
        let damage = with_states(&kept, |states| {
            states
                .cached_state
                .get::<SurfaceAttributes>()
                .pending()
                .damage
                .len()
        });
        assert_eq!(damage, 0);
        assert_eq!(server.clients(), 1);
    }

    struct Flaky {
        listener: std::os::unix::net::UnixListener,
        fails: Cell<bool>,
    }

    impl AsFd for Flaky {
        fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
            self.listener.as_fd()
        }
    }

    impl Intake for Flaky {
        fn accept(&self) -> io::Result<Option<UnixStream>> {
            if self.fails.replace(false) {
                return Err(io::Error::other("the socket refused"));
            }
            match self.listener.accept() {
                Ok((stream, _)) => Ok(Some(stream)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
                Err(error) => Err(error),
            }
        }
    }

    struct Looped {
        handle: LoopHandle<'static, Looped>,
        server: Option<Server>,
        remarks: Vec<String>,
        pulse: Pulse,
        asked_while: Vec<Doing>,
    }

    impl Host for Looped {
        fn handle(&self) -> &LoopHandle<'static, Looped> {
            &self.handle
        }

        fn pulse(&self) -> Pulse {
            self.pulse.clone()
        }

        fn server(&mut self) -> Option<&mut Server> {
            self.asked_while.push(self.pulse.doing());
            self.server.as_mut()
        }

        fn remark(&mut self, text: &str) {
            self.remarks.push(text.to_owned());
        }

        fn note(&mut self, text: &str) {
            self.remarks.push(text.to_owned());
        }
    }

    #[test]
    fn a_failed_accept_pauses_intake_and_then_takes_clients_again() {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener};

        let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
        let mut server = Server::new().unwrap();
        let mut early = Wire::new(&mut server);
        let address =
            SocketAddr::from_abstract_name(format!("bach-wayland-intake-{}", std::process::id()))
                .unwrap();
        let listener = UnixListener::bind_addr(&address).unwrap();
        listener.set_nonblocking(true).unwrap();
        let flaky = Flaky {
            listener,
            fails: Cell::new(true),
        };
        attach(&event_loop.handle(), &mut server, flaky).unwrap();
        let mut looped = Looped {
            handle: event_loop.handle(),
            server: Some(server),
            remarks: Vec::new(),
            pulse: Pulse::default(),
            asked_while: Vec::new(),
        };
        let _late = UnixStream::connect_addr(&address).unwrap();
        event_loop
            .dispatch(Some(Duration::ZERO), &mut looped)
            .unwrap();
        assert!(looped.remarks.iter().any(|r| r.contains("no new clients")));
        let callback = early.id();
        early.send(1, 0, &words(&[callback]));
        event_loop
            .dispatch(Some(Duration::from_millis(200)), &mut looped)
            .unwrap();
        let server = looped.server.as_mut().unwrap();
        server.flush().unwrap();
        assert_eq!(word(&early.take(), 0), callback);
        assert_eq!(server.clients(), 1);
        let until = Instant::now() + INTAKE_PAUSE * 3;
        while looped.server.as_ref().unwrap().clients() < 2 && Instant::now() < until {
            event_loop
                .dispatch(Some(Duration::from_millis(50)), &mut looped)
                .unwrap();
        }
        assert_eq!(looped.server.as_ref().unwrap().clients(), 2);
    }

    #[test]
    fn the_loop_names_its_work_while_it_hears_clients_and_while_it_takes_new_ones() {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener};

        let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
        let mut server = Server::new().unwrap();
        let mut early = Wire::new(&mut server);
        let address =
            SocketAddr::from_abstract_name(format!("bach-wayland-named-{}", std::process::id()))
                .unwrap();
        let listener = UnixListener::bind_addr(&address).unwrap();
        listener.set_nonblocking(true).unwrap();
        let flaky = Flaky {
            listener,
            fails: Cell::new(false),
        };
        attach(&event_loop.handle(), &mut server, flaky).unwrap();
        let mut looped = Looped {
            handle: event_loop.handle(),
            server: Some(server),
            remarks: Vec::new(),
            pulse: Pulse::default(),
            asked_while: Vec::new(),
        };

        let callback = early.id();
        early.send(1, 0, &words(&[callback]));
        event_loop
            .dispatch(Some(Duration::from_millis(200)), &mut looped)
            .unwrap();
        assert!(!looped.asked_while.is_empty());
        assert!(
            looped
                .asked_while
                .iter()
                .all(|doing| *doing == Doing::Clients),
            "{:?}",
            looped.asked_while
        );
        assert_eq!(looped.pulse.doing(), Doing::Waiting);
        assert_eq!(looped.server.as_ref().unwrap().clients(), 1);

        looped.asked_while.clear();
        let _late = UnixStream::connect_addr(&address).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while looped.server.as_ref().unwrap().clients() < 2 && Instant::now() < until {
            event_loop
                .dispatch(Some(Duration::from_millis(50)), &mut looped)
                .unwrap();
        }
        assert_eq!(looped.server.as_ref().unwrap().clients(), 2);
        assert!(!looped.asked_while.is_empty());
        assert!(
            looped
                .asked_while
                .iter()
                .all(|doing| *doing == Doing::Clients),
            "{:?}",
            looped.asked_while
        );
        assert_eq!(looped.pulse.doing(), Doing::Waiting);
    }

    #[test]
    fn no_more_than_so_many_region_edits_are_kept() {
        let mut server = Server::new().unwrap();
        let (mut wire, compositor) = compositor(&mut server);
        let surface = wire.id();
        wire.send(compositor, 0, &words(&[surface]));
        let region = wire.id();
        wire.send(compositor, 1, &words(&[region]));
        for _ in 0..5 {
            for step in 0..40 {
                wire.send(region, 2, &words(&[0, 0, step, step]));
                wire.send(region, 1, &words(&[0, 0, step + 1, step + 1]));
                wire.send(surface, 4, &words(&[region]));
                wire.send(surface, 5, &words(&[region]));
            }
            wire.read(&mut server);
        }
        let kept = server.surfaces[0].upgrade().unwrap();
        let (opaque, input) = with_states(&kept, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            let pending = cached.pending();
            (
                pending.opaque_region.as_ref().map(|r| r.rects.len()),
                pending.input_region.as_ref().map(|r| r.rects.len()),
            )
        });
        assert_eq!(opaque, Some(regions::PARTS + 1));
        assert_eq!(input, Some(regions::PARTS + 1));
        wire.send(region, 0, &[]);
        let deleted = wire.read(&mut server);
        assert_eq!((word(&deleted, 0), word(&deleted, 8)), (1, region));
        assert!(answers(&mut wire, &mut server));
    }

    struct Unwatchable(std::fs::File);

    impl AsFd for Unwatchable {
        fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
            self.0.as_fd()
        }
    }

    impl Intake for Unwatchable {
        fn accept(&self) -> io::Result<Option<UnixStream>> {
            Ok(None)
        }
    }

    #[test]
    fn a_listener_that_cannot_be_watched_leaves_nothing_watched() {
        let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
        let mut server = Server::new().unwrap();
        let mut wire = Wire::new(&mut server);
        let file = std::fs::File::open("/dev/null").unwrap();
        assert!(attach(&event_loop.handle(), &mut server, Unwatchable(file)).is_err());
        let mut looped = Looped {
            handle: event_loop.handle(),
            server: Some(server),
            remarks: Vec::new(),
            pulse: Pulse::default(),
            asked_while: Vec::new(),
        };
        let callback = wire.id();
        wire.send(1, 0, &words(&[callback]));
        event_loop
            .dispatch(Some(Duration::from_millis(100)), &mut looped)
            .unwrap();
        looped.server.as_mut().unwrap().flush().unwrap();
        wire.socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        assert!(wire.take().is_empty());
    }

    #[test]
    fn timestamps_wrap_instead_of_stopping() {
        let wrap = Duration::from_millis(u64::from(u32::MAX) + 1);
        assert_eq!(stamp(Duration::from_millis(5)), 5);
        assert_eq!(stamp(wrap - Duration::from_millis(1)), u32::MAX);
        assert_eq!(stamp(wrap + Duration::from_millis(7)), 7);
    }
}

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::num::NonZeroU32;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::FileExt;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use bach_config::login::Login;
use bach_config::{DrawingCard, Settings};
use bach_model::{
    Arrangement, Candidate, Config, ConnectorId, CrtcId, DeviceId, Hangs, LoginEnd, Mode, PlaceId,
    Spot, Turn, who_draws,
};
use calloop::channel::Event as Told;
use calloop::generic::{Generic, NoIoDrop};
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{
    EventLoop, Interest, LoopHandle, LoopSignal, Mode as PollMode, PostAction, Readiness,
    RegistrationToken,
};
use smithay::backend::allocator::dmabuf::{AsDmabuf, Dmabuf};
use smithay::backend::allocator::dumb::DumbAllocator;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::{Allocator, Buffer, Format, Fourcc, Modifier};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmError, DrmEvent, DrmEventTime};
use smithay::backend::input::{
    AbsolutePositionEvent, ButtonState, Device, Event as _, GestureBeginEvent, GestureEndEvent,
    GesturePinchUpdateEvent, GestureSwipeUpdateEvent, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerButtonEvent, PointerMotionEvent, ProximityState, SwitchState,
    SwitchToggleEvent, TabletPadButtonEvent, TabletToolButtonEvent, TabletToolEvent,
    TabletToolProximityEvent, TabletToolTipEvent, TabletToolTipState,
};
use smithay::backend::libinput::LibinputInputBackend;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::pixman::{PixmanRenderer, PixmanTexture};
use smithay::backend::renderer::sync::SyncPoint;
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Frame, Renderer};
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{self, UdevBackend, UdevEvent};
use smithay::input::tablet::TabletDescriptor;
use smithay::reexports::drm::control::atomic::AtomicModeReq;
use smithay::reexports::drm::control::{
    AtomicCommitFlags, Device as ControlDevice, Event as DrmControlEvent, Mode as DrmMode,
    RawResourceHandle, connector, crtc, property,
};
use smithay::reexports::input::event::switch::Switch;
use smithay::reexports::input::{Device as Used, DeviceCapability};
use smithay::reexports::rustix::fs::{Dev, MemfdFlags, OFlags, memfd_create};
use smithay::reexports::rustix::time::{ClockId, clock_gettime};
use smithay::utils::{DeviceFd, Physical, Rectangle, Size, Transform};

use crate::adapter::driver::{Display, Driver, LIT, UNSURE, Until};
use crate::adapter::{
    self, Answer, CardId, Clocks, Copied, Look, Order, Picture, Request, Socket, Unlit,
};
use crate::backend::alarms::{Alarm, Alarms};
use crate::backend::beneath::Beneath;
use crate::backend::beside::{self, Beside, News};
use crate::backend::button::{Button, Deed, Press};
use crate::backend::capture;
use crate::backend::carried::Carried;
use crate::backend::dumb::{self, DumbSurface, GbmSurface, Kms, Label, Memory, Offer, Unshown};
use crate::backend::falling::{Falling, GivenAway, Step, hears_a_notice};
use crate::backend::fetched::Fetched;
use crate::backend::gpu;
use crate::backend::idle::{self, InUse, Waits};
use crate::backend::inputs::Inputs;
use crate::backend::kms;
use crate::backend::lid::{self, Lid, Wishes};
use crate::backend::logind::{self, Notice};
use crate::backend::logins::{self, Logins};
use crate::backend::power::{self, Supply};
use crate::backend::remode::{self, Lit, Outcome};
use crate::backend::rights::{self, MemoryFiles};
use crate::backend::scan;
use crate::backend::showing::{self, Facts, Load, Said};
use crate::backend::stages::Stages;
use crate::backend::switching::{Back, Switching};
use crate::backend::timelines::Timelines;
use crate::backend::trial;
use crate::backend::{Ground, Placed, Shown, composed, paint};
use crate::blackbox::{self, Journal};
use crate::control::leaving::Leaving;
use crate::control::{self, Control, OtherCard, ScreenStatus};
use crate::control::{Awake, LastUse, Touch, What};
use crate::escape::Action;
use crate::flip::{self, Completion, Cover, Frames, Pacer, Tick};
use crate::padlock::{self, Mark};
use crate::remembered::{KEPT_WITHIN, Keeper, NOT_KEPT_IN_TIME};
use crate::resting::{self, Resting, Sign};
use crate::settings::watch::{Asking, Taken};
use crate::settings::{self, Source};
use crate::smooth::{self, Loaded, Smoothness};
use crate::starter::Starter;
use crate::strain::{self, Strain};
use crate::watchdog::{self, Doing, Named, Pace, Pulse, Watchdog};
use crate::wayland::{self, Server, x11};
use crate::wayland::{
    AskOthers, Gesture, Given, Greeting, LOOKS, Life, Power, Spread, Stroke, Undone,
};
use smithay::reexports::wayland_server::ListeningSocket;
use smithay::reexports::wayland_server::backend::ObjectId;

const LOGIN_STATE: &str = "/var/lib/bach-login";
const RETRY_INTERVAL: Duration = Duration::from_millis(16);
const GPU_DRAWING_GONE: &str = "its GPU drawing is gone";
const CARD_PICTURES: &str = "apps can hand over pictures that the graphics card drew";
const POINTS: &str = "and say when each is finished";
const NO_POINTS: &str = "but cannot say when each is finished";
const NO_CARD_PICTURES: &str = "apps that start now hand over their pictures in shared memory";
const DARK_AFTER_CHANGE: &str = "switched off for its new mode and not set up again";
const NOT_IN_PLACE: &str = "a screen the GPU draws does not change its mode in place";
const HANDOVER_TICK: Duration = Duration::from_millis(1);
const FRAME_ON_ITS_WAY: &str = "a frame is still on its way to it, so its mode is not changed now";
const CLOCK_READINGS: usize = 3;
const DRAIN_READS: usize = 32;
const ERRORS_PRINTED: u64 = 20;
const LOOKS_TOLD: u64 = 64;
const UNSCALED: u32 = 120;
const SCAN_TIMEOUT: u64 = 30_000;
const NOTICES_QUEUED: usize = 4;
const NEWS_QUEUED: usize = 256;
const CARDS_BESIDE: u32 = 3;
const CARD_TIMEOUT: u64 = 5_000;
const OTHER_CARD_TIMEOUT: u64 = 12_000;
const FIRMWARE_PICTURE: [&str; 2] = ["simple-framebuffer", "simpledrm"];
const DRM_CLASS: &str = "/sys/class/drm";
const CARDS_KNOWN: usize = 16;
const PANELS: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];
const NO_CARD: &str = "there is no graphics card to drive";
const ASKED_BY_BACHCTL: &str = "asked by bachctl";
const IDLE: &str = "nobody used a key, a button or the pointer for the idle time";
const NO_SUPPLY: &str =
    "Bach cannot tell whether the charger is in, so the screens go dark as with the charger";
const STIRRED: &str = "a key, a button or the pointer was used";
const PRESSED: &str = "the power button was pressed";
const ONLY_CARD: CardId = CardId(1);
const CARRIED: &str = "another card shows this screen";
pub(super) const SHEET: Fourcc = Fourcc::Xrgb8888;
const NOT_DONE: &str = "what the lid or the power button asked for did not happen";
const NOT_QUIET: &str = "Bach cannot keep the text console beneath it from taking keys; where the system allows the SysRq keys, what is typed at the lock could stand there";
const OWN_VT: &str = "XDG_VTNR";
const HIDDEN_WITHIN: Duration = Duration::from_millis(200);
const IDLE_TICK: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Keys,
    Logout,
    Signal,
    TimeLimit,
    Fault,
    Login(LoginEnd),
}

pub struct Report {
    pub reason: Reason,
    pub frames: Vec<u64>,
    pub lit: u64,
    pub stalled: usize,
    pub errors: u64,
    pub places: Vec<u64>,
    pub more_places: u64,
    pub desktop: Vec<Spot>,
    pub looks: Vec<(PlaceId, Look)>,
    pub fault: Option<String>,
}

enum Buffers {
    Rows(DumbSurface),
    Gbm(GbmSurface),
    CarriedFromTheCard(Carried<GlesRenderer>),
    CarriedFromTheCpu(Carried<PixmanRenderer>),
    Fetched(Fetched),
}

impl Buffers {
    fn surface(&self) -> Result<&Kms, &'static str> {
        match self {
            Buffers::Rows(surface) => Ok(surface.surface()),
            Buffers::Gbm(surface) => Ok(surface.surface()),
            Buffers::CarriedFromTheCard(_)
            | Buffers::CarriedFromTheCpu(_)
            | Buffers::Fetched(_) => Err(CARRIED),
        }
    }

    fn surface_mut(&mut self) -> Result<&mut Kms, &'static str> {
        match self {
            Buffers::Rows(surface) => Ok(surface.surface_mut()),
            Buffers::Gbm(surface) => Ok(surface.surface_mut()),
            Buffers::CarriedFromTheCard(_)
            | Buffers::CarriedFromTheCpu(_)
            | Buffers::Fetched(_) => Err(CARRIED),
        }
    }

    fn by_the_card(&self) -> bool {
        matches!(
            self,
            Buffers::Gbm(_) | Buffers::CarriedFromTheCard(_) | Buffers::Fetched(_)
        )
    }

    fn flips(&self) -> bool {
        self.surface().map_or(true, Kms::flips)
    }

    fn format(&self) -> Fourcc {
        match self {
            Buffers::Rows(surface) => surface.format(),
            Buffers::Gbm(surface) => surface.format(),
            Buffers::CarriedFromTheCard(_)
            | Buffers::CarriedFromTheCpu(_)
            | Buffers::Fetched(_) => SHEET,
        }
    }

    fn frame_submitted(&mut self) {
        match self {
            Buffers::Rows(surface) => surface.frame_submitted(),
            Buffers::Gbm(surface) => surface.frame_submitted(),
            Buffers::CarriedFromTheCard(_)
            | Buffers::CarriedFromTheCpu(_)
            | Buffers::Fetched(_) => {}
        }
    }

    fn holds(&mut self, unseen: bool) {
        match self {
            Buffers::Rows(surface) => surface.holds(unseen),
            Buffers::Gbm(surface) => surface.holds(unseen),
            Buffers::CarriedFromTheCard(carried) => carried.holds(unseen),
            Buffers::CarriedFromTheCpu(carried) => carried.holds(unseen),
            Buffers::Fetched(fetched) => fetched.holds(unseen),
        }
    }

    fn forgets(&mut self) {
        match self {
            Buffers::Rows(surface) => surface.forgets(),
            Buffers::Gbm(surface) => surface.forgets(),
            Buffers::CarriedFromTheCard(carried) => carried.forgets(),
            Buffers::CarriedFromTheCpu(carried) => carried.forgets(),
            Buffers::Fetched(fetched) => fetched.forgets(),
        }
    }

    fn sends(&mut self) -> Option<(Load, showing::Part)> {
        let carried = match self {
            Buffers::Rows(_) | Buffers::Gbm(_) => None,
            Buffers::CarriedFromTheCard(carried) => carried.sends(),
            Buffers::CarriedFromTheCpu(carried) => carried.sends(),
            Buffers::Fetched(fetched) => {
                let (sheet, changed) = fetched.sends()?;
                return Some((Load::Sheet(sheet), changed));
            }
        };
        carried.map(|(rows, changed)| (Load::Rows(rows), changed))
    }

    fn back(&mut self, load: Load, fetched: bool) {
        match (self, load) {
            (Buffers::CarriedFromTheCard(carried), Load::Rows(rows)) => carried.back(rows),
            (Buffers::CarriedFromTheCpu(carried), Load::Rows(rows)) => carried.back(rows),
            (Buffers::Fetched(buffers), Load::Sheet(sheet)) => buffers.back(&sheet, fetched),
            _ => {}
        }
    }

    fn last_drawn(&self) -> Option<(Dmabuf, bool)> {
        match self {
            Buffers::Rows(surface) => surface.last_drawn(),
            Buffers::Gbm(surface) => surface.last_drawn(),
            Buffers::CarriedFromTheCard(carried) => carried.last_drawn(),
            Buffers::CarriedFromTheCpu(carried) => carried.last_drawn(),
            Buffers::Fetched(fetched) => fetched.last_drawn(),
        }
    }
}

enum Undrawn {
    Failed(String),
    Busy,
    NoGpu(&'static str),
}

fn not_shown(why: Unshown) -> Undrawn {
    match why {
        Unshown::Busy => Undrawn::Busy,
        Unshown::Failed(why) => Undrawn::Failed(format!("cannot show a frame: {why}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Handed {
    Over,
    Later,
}

struct Gl {
    textures: wayland::Textures<GlesTexture>,
    drawing: gpu::Drawing,
    gbm: GbmDevice<DrmDeviceFd>,
    copies: Option<gpu::Copies>,
    offered: gpu::Offered,
    lent: Option<gpu::Lent>,
    canvas: Option<GlesTexture>,
    captures: Vec<capture::Drawing>,
    shared: BTreeMap<u64, capture::SharedByCard>,
}

struct Brush<'a, R: Draws> {
    renderer: &'a mut R,
    textures: &'a mut wayland::Textures<R::TextureId>,
    canvas: &'a mut R::Canvas,
    lent: Option<&'a mut Option<gpu::Lent>>,
}

trait Draws: wayland::Edges {
    type Canvas;

    fn paints(
        &mut self,
        buffer: &mut Dmabuf,
        scene: &Scene<'_, Self::TextureId>,
    ) -> Result<(SyncPoint, (wayland::Drawn, Mark)), Undrawn>;

    fn captures(
        &mut self,
        canvas: &mut Self::Canvas,
        wanted: wayland::Wanted,
        at: Duration,
        scene: &Scene<'_, Self::TextureId>,
    ) -> Result<(Option<capture::Drawing>, bool), String>;
}

impl Draws for PixmanRenderer {
    type Canvas = capture::CpuCanvas;

    fn paints(
        &mut self,
        buffer: &mut Dmabuf,
        scene: &Scene<'_, PixmanTexture>,
    ) -> Result<(SyncPoint, (wayland::Drawn, Mark)), Undrawn> {
        painted(self, buffer, scene).map_err(Undrawn::Failed)
    }

    fn captures(
        &mut self,
        canvas: &mut Self::Canvas,
        wanted: wayland::Wanted,
        _at: Duration,
        scene: &Scene<'_, PixmanTexture>,
    ) -> Result<(Option<capture::Drawing>, bool), String> {
        let pointer = wanted.pointer;
        capture::by_the_cpu(self, canvas, wanted, scene.size, |frame| {
            scene.captured::<PixmanRenderer>(frame, pointer).map(drop)
        })
        .map(|()| (None, false))
    }
}

impl Draws for GlesRenderer {
    type Canvas = Option<GlesTexture>;

    fn paints(
        &mut self,
        buffer: &mut Dmabuf,
        scene: &Scene<'_, GlesTexture>,
    ) -> Result<(SyncPoint, (wayland::Drawn, Mark)), Undrawn> {
        let mut made = (wayland::Drawn::default(), Mark::None);
        gpu::painted(
            self,
            buffer,
            scene.size,
            |frame| {
                made = scene.composed::<GlesRenderer>(frame)?;
                Ok(())
            },
            gpu::fence,
        )
        .map(|done| (done, made))
        .map_err(|unpainted| match unpainted {
            gpu::Unpainted::Failed(why) => Undrawn::Failed(why),
            gpu::Unpainted::NoFence => Undrawn::NoGpu(gpu::NO_SYNC),
        })
    }

    fn captures(
        &mut self,
        canvas: &mut Self::Canvas,
        wanted: wayland::Wanted,
        at: Duration,
        scene: &Scene<'_, GlesTexture>,
    ) -> Result<(Option<capture::Drawing>, bool), String> {
        let (pointer, mut read) = (wanted.pointer, false);
        capture::by_the_card(self, canvas, wanted, (scene.size, at), |frame| {
            read = scene.captured::<GlesRenderer>(frame, pointer)?;
            Ok(())
        })
        .map(|drawing| (Some(drawing), read))
    }
}

impl Gl {
    fn draws(&mut self) -> Brush<'_, GlesRenderer> {
        Brush {
            renderer: self.drawing.renderer(),
            textures: &mut self.textures,
            canvas: &mut self.canvas,
            lent: Some(&mut self.lent),
        }
    }
}

struct Shooting {
    file: std::fs::File,
    shots: Vec<control::Shot>,
}

fn gl_on(fd: &DrmDeviceFd) -> Result<Gl, String> {
    let gbm = GbmDevice::new(fd.clone())
        .map_err(|e| format!("cannot reach the buffers of the graphics card: {e}"))?;
    let drawing = gpu::Drawing::on(gbm.clone())?;
    Ok(Gl {
        textures: wayland::Textures::default(),
        drawing,
        gbm,
        copies: None,
        offered: gpu::Offered::default(),
        lent: None,
        canvas: None,
        captures: Vec::new(),
        shared: BTreeMap::new(),
    })
}

struct Screen {
    card: CardId,
    connector: connector::Handle,
    crtc: crtc::Handle,
    surface: Buffers,
    drawn: Option<Unfinished>,
    begun: Option<strain::Begun>,
    lent: Option<gpu::Lent>,
    fresh: bool,
    link_owed: bool,
    width: i32,
    height: i32,
    refresh: i32,
    frames: u64,
    pictures: usize,
    locked_frames: u64,
    shows_locked: bool,
    bared_frames: u64,
    pacer: Pacer,
    sight: flip::Sight,
    shown: smooth::Shown,
    presented: Option<Duration>,
    refreshed: u64,
    awaited: Option<wayland::Awaited>,
    rest: Resting<Rc<Scenery>>,
    sent: Option<u64>,
    next_due: bool,
    stages: Stages,
}

#[derive(Debug, PartialEq)]
struct Scenery {
    shown: Shown,
    lock: Option<u64>,
    withheld: bool,
    bared: bool,
    windows: Option<(wayland::Gist, wayland::Onto)>,
}

impl Scenery {
    fn bare(shown: Shown) -> Scenery {
        Scenery {
            shown,
            lock: None,
            withheld: false,
            bared: false,
            windows: None,
        }
    }

    fn part_over(
        &self,
        memory: &mut Memory,
        label: &Label,
        next: resting::Next,
    ) -> Option<Rectangle<i32, Physical>> {
        if self.lock.is_some() {
            memory.forgets();
        }
        let earlier = memory.takes::<Scenery>(label);
        let earlier = earlier.filter(|_| next == resting::Next::Draw)?;
        self.changed_since(&earlier)
    }

    fn changed_since(&self, earlier: &Scenery) -> Option<Rectangle<i32, Physical>> {
        let Shown {
            ground,
            padlock,
            dim,
            ..
        } = self.shown;
        let plain = ground == Ground::Black && padlock == 0 && dim == 0;
        let around = |scenery: &Scenery| {
            let Scenery {
                shown,
                lock,
                withheld,
                bared,
                windows: _,
            } = *scenery;
            (shown, lock, withheld, bared)
        };
        if !plain || self.lock.is_some() || around(self) != around(earlier) {
            return None;
        }
        let ((new, onto), (old, before)) = self.windows.as_ref().zip(earlier.windows.as_ref())?;
        let same = onto == before;
        same.then(|| new.changed_since(old, onto)).flatten()
    }

    fn keeps_changing(&self) -> bool {
        let fades = self.windows.as_ref();
        self.shown.ground == Ground::Numbered
            || fades.is_some_and(|(gist, _)| gist.holds_an_old_look())
    }
}

struct Unfinished {
    done: SyncPoint,
    since: Instant,
    awaited: Option<wayland::Awaited>,
    taken: bool,
}

type Captured = (u64, Result<Option<capture::Drawing>, String>);

#[derive(Default)]
struct Captures {
    wanted: Vec<wayland::Wanted>,
    locked: bool,
    at: Duration,
    taken: Vec<Captured>,
}

struct Windows {
    pictures: Vec<wayland::Picture>,
    elsewhere: wayland::Elsewhere,
    onto: wayland::Onto,
    own: Option<Spot>,
    pointer_turns: Option<Instant>,
}

impl Screen {
    fn new(
        card: CardId,
        (connector, crtc): (connector::Handle, crtc::Handle),
        surface: Buffers,
        mode: &DrmMode,
    ) -> Self {
        let (width, height) = mode.size();
        Self {
            card,
            connector,
            crtc,
            surface,
            drawn: None,
            begun: None,
            lent: None,
            fresh: card == ONLY_CARD,
            link_owed: false,
            width: i32::from(width),
            height: i32::from(height),
            refresh: refresh(mode),
            frames: 0,
            pictures: 0,
            locked_frames: 0,
            shows_locked: false,
            bared_frames: 0,
            pacer: Pacer::default(),
            shown: smooth::Shown::default(),
            presented: None,
            refreshed: 0,
            awaited: None,
            sight: flip::Sight::default(),
            rest: Resting::default(),
            sent: None,
            next_due: false,
            stages: Stages::default(),
        }
    }

    fn socket(&self) -> Socket {
        Socket {
            card: self.card,
            connector: ConnectorId(u32::from(self.connector)),
        }
    }

    fn is_on(&self, card: CardId, crtc: crtc::Handle) -> bool {
        self.card == card && self.crtc == crtc
    }

    fn goes_ahead(&self, now: Instant) -> bool {
        self.sent.is_some()
            && self.pacer.waits_for_a_frame()
            && !self.pacer.lost()
            && !self.pacer.overdue(now)
            && !self.pacer.was_refused()
            && self.stages.goes_ahead(resting::one_refresh(self.refresh))
    }

    fn drew(&mut self, cover: Cover, bared: bool) {
        self.shows_locked = cover.lock.is_some();
        self.locked_frames = self
            .locked_frames
            .wrapping_add(u64::from(self.shows_locked));
        self.bared_frames = self.bared_frames.wrapping_add(u64::from(bared));
        self.sight.drawn(cover);
    }

    fn waits_for_apps(&mut self, now: Instant) {
        if self.lent.as_ref().is_some_and(|lent| lent.holds(now)) {
            if self.sent.is_none() {
                self.pacer.put_off(now);
            }
        } else {
            self.lent = None;
        }
    }

    fn switch_ends(&self, now: Instant) -> Option<Instant> {
        self.pacer.switch_ends(now).or_else(|| {
            let ends = self.drawn.as_ref()?.since + gpu::PATIENCE;
            (!self.surface.flips() && now <= ends).then_some(ends)
        })
    }
}

struct Gpu {
    path: PathBuf,
    device_id: Dev,
    scans: SyncSender<Request>,
    retired: Arc<AtomicBool>,
    events: RegistrationToken,
    drm: DrmDevice,
    fd: DrmDeviceFd,
    opened: OwnedFd,
    left_by_a_test: trial::Left,
    unfreed: kms::Unfreed,
    gl: Option<Gl>,
    chosen: gpu::Chosen,
    recovery: gpu::Recovery,
}

struct Card {
    gpu: Option<Gpu>,
    tell: calloop::channel::SyncSender<Answer<DrmMode>>,
    quiet: calloop::channel::SyncSender<Answer<DrmMode>>,
    screens: Vec<Screen>,
    dark_after_change: BTreeSet<u32>,
    holding: flip::Holding,
    leaving: flip::Leaving,
    resetting: flip::Resetting,
    frames: Frames,
    besides: Vec<Beside>,
    answers: Vec<(CardId, Result<(), Unlit>)>,
    sent: u64,
    lock: wayland::LockNow,
    lit: u64,
    renderer: PixmanRenderer,
    textures: wayland::Textures<PixmanTexture>,
    canvas: capture::CpuCanvas,
    shared: BTreeMap<u64, capture::SharedByCpu>,
    captured: capture::Told,
    captured_windows: capture::Told,
    uncaptured: bool,
    unshown: bool,
    strain: Strain,
    loaded: Loaded,
    lately: smooth::Lately,
    arrived: Vec<(wayland::Awaited, wayland::Arrival)>,
    wish: gpu::Wish,
    gpu_given_up: Option<String>,
    seat_active: bool,
    sleep_lock: Option<OwnedFd>,
    errors: u64,
    remarks: u64,
    shares: u64,
    told: u64,
    places: BTreeMap<Socket, u64>,
    turns: BTreeMap<Socket, Turn>,
    flips: BTreeSet<Socket>,
    copies: BTreeMap<Socket, Copied>,
    plain: bool,
    arranged: Option<Vec<Spot>>,
    desk: Vec<Spot>,
    outputs: Vec<wayland::Lit>,
    monitors: (Vec<wayland::Monitor>, Vec<u64>),
    main_wanted: Vec<PlaceId>,
    journal: Option<Journal>,
    keeper: Option<Keeper>,
    for_the_login: Option<String>,
    kept: Option<Keeper>,
    pulse: Pulse,
}

struct State {
    driver: Driver<Card>,
    card: Card,
    handle: LoopHandle<'static, State>,
    alarms: Alarms<State>,
    switching: Switching,
    leaving: Option<(i32, Instant)>,
    inputs: Inputs,
    session: LibSeatSession,
    signal: LoopSignal,
    in_use: InUse<Used>,
    logins: Logins,
    told_locked: Option<bool>,
    lid: Lid,
    button: Button,
    reason: Option<Reason>,
    server: Option<Server>,
    wayland_name: String,
    black_box: Option<String>,
    standing: control::Standing,
    copies: Option<settings::Copies>,
    reread: Option<Result<Asking, String>>,
    inventory: Inventory,
    cards: beside::Tell,
    unusable: BTreeSet<Dev>,
    looks: beside::Looks,
    lock_told: Option<u64>,
    bare: beside::Bare,
    control: Option<Control>,
    control_watch: Option<RegistrationToken>,
    asking: usize,
    questions: bool,
    card_pictures: bool,
    handing_over: bool,
    heard: bool,
    shooting: Option<Shooting>,
    capturing: bool,
    told_captured: bool,
    watchdog: Option<Watchdog>,
    life: Option<Life<Starter>>,
    greeting: Option<Greeting<Starter>>,
    powers: calloop::channel::SyncSender<PowerAnswer>,
    supplies: calloop::channel::SyncSender<Result<Supply, String>>,
    supply_unknown: bool,
    power_trouble: Option<String>,
    sleeping: bool,
    falls: Option<Falling>,
    given_away: GivenAway,
    x11_door: Option<RegistrationToken>,
    memory_files: MemoryFiles,
    beneath: Option<Beneath>,
}

pub struct Reload {
    pub news: calloop::channel::Channel<Taken>,
    pub copies: Option<settings::Copies>,
    pub asking: Result<Asking, String>,
}

#[derive(Default)]
pub struct Disk {
    pub layouts: Option<Keeper>,
    pub kept: Option<Keeper>,
    pub changes: crate::kept::Kept,
    pub reload: Option<Reload>,
}

fn ends_bach(signal: Signal, locked: bool) -> bool {
    match signal {
        Signal::SIGTERM | Signal::SIGHUP => true,
        Signal::SIGINT | Signal::SIGQUIT => !locked,
        _ => false,
    }
}

pub fn stop_signals() -> Result<Signals, String> {
    Signals::new(&[
        Signal::SIGTERM,
        Signal::SIGHUP,
        Signal::SIGINT,
        Signal::SIGQUIT,
        Signal::SIGTSTP,
        Signal::SIGTTIN,
        Signal::SIGTTOU,
    ])
    .map_err(|e| format!("cannot watch for stop signals: {e}"))
}

pub struct Asked {
    pub limit: Option<Duration>,
    pub draw: gpu::Wish,
    pub starter: Option<Starter>,
    pub pulse: Pulse,
    pub serves: Serves,
}

type PowerAnswer = Result<(), Undone>;

pub enum Serves {
    Session {
        x11: Result<&'static str, String>,
        login: SinceTheLogin,
    },
    Login {
        login: Box<Login>,
        guard: PathBuf,
    },
}

const NOBODY_KNOWS: &str = "the computer slept after the password was given, and without the settings nobody knows whether the session has to be locked now; so it ends, and the login comes again";

pub struct SinceTheLogin {
    pub slept: Option<Duration>,
    pub knows_whether_to_lock: bool,
}

impl SinceTheLogin {
    fn locks(&self, clocks: Clocks) -> Result<bool, String> {
        let slept = self.slept.is_some() && clocks != Clocks::Steady;
        if slept && !self.knows_whether_to_lock {
            return Err(NOBODY_KNOWS.to_string());
        }
        Ok(slept)
    }
}

pub fn run(
    asked: Asked,
    settings: &Settings,
    layouts: Vec<Arrangement>,
    disk: Disk,
    stop: Signals,
    told: &[(&'static str, String)],
    standing: control::Standing,
) -> Result<Report, String> {
    let Asked {
        limit,
        draw: wish,
        starter,
        pulse,
        serves,
    } = asked;
    let safe_mode = standing.safe_mode;
    let mut event_loop: EventLoop<'static, State> =
        EventLoop::try_new().map_err(|e| format!("cannot create the event loop: {e}"))?;
    let handle = event_loop.handle();
    handle
        .insert_source(stop, |event, _, state| {
            if ends_bach(event.signal(), state.locked()) {
                state.finish(Reason::Signal);
            }
        })
        .map_err(|e| format!("cannot watch for stop signals: {e}"))?;

    let (tell, notices) = calloop::channel::sync_channel::<Notice>(NOTICES_QUEUED);
    logind::start(None, move |notice| tell.send(notice).is_ok())?;
    handle
        .insert_source(notices, |told, (), state| match told {
            Told::Msg(notice) => state.heard(notice),
            Told::Closed => {
                state.logind_is_lost("the thread that listens to logind stopped");
            }
        })
        .map_err(|e| format!("cannot hear what logind announces: {e}"))?;
    let (powers, answers) = calloop::channel::sync_channel::<PowerAnswer>(1);
    handle
        .insert_source(answers, |told, (), state| {
            if let Told::Msg(answer) = told {
                state.power_answered(answer);
            }
        })
        .map_err(|e| format!("cannot hear what logind answers: {e}"))?;
    let (supplies, answers) = calloop::channel::sync_channel(1);
    handle
        .insert_source(answers, |told, (), state| {
            if let Told::Msg(answer) = told {
                state.hears_the_supply(answer);
            }
        })
        .map_err(|e| format!("cannot hear what logind answers: {e}"))?;
    let logins = Logins::default();
    if matches!(serves, Serves::Session { .. }) {
        hears_about_logins(&handle, &logins)?;
    }
    let Disk {
        layouts: keeper,
        kept,
        changes,
        reload,
    } = disk;
    let (news, copies, reread) = match reload {
        Some(reload) => (Some(reload.news), reload.copies, Some(reload.asking)),
        None => (None, None, None),
    };
    if let Some(news) = news {
        handle
            .insert_source(news, |told, (), state| {
                if let Told::Msg(news) = told {
                    state.settings_read_again(news);
                }
            })
            .map_err(|e| format!("cannot hear that the settings file changed: {e}"))?;
    }

    let (session, session_events) = LibSeatSession::new()
        .map_err(|e| format!("cannot take over the seat, run it from a text console: {e}"))?;
    rights::leave_the_display_to_the_seat()?;
    let renderer =
        PixmanRenderer::new().map_err(|e| format!("cannot start the CPU renderer: {e}"))?;
    let (tell, answers) = scan::answers();
    let (quiet, unspoken) = scan::answers();
    let hotplugs = UdevBackend::new(session.seat())
        .map_err(|e| format!("cannot watch for monitors coming and going: {e}"))?;

    let inputs = Inputs::on(&session, settings)?;

    handle
        .insert_source(
            Named::new(
                LibinputInputBackend::new(inputs.libinput()),
                &pulse,
                Doing::Keyboards,
            ),
            |event, _, state| state.input(event),
        )
        .map_err(|e| format!("cannot watch the keyboards: {e}"))?;
    handle
        .insert_source(
            Named::new(session_events, &pulse, Doing::Seat),
            |event, _, state| match event {
                SessionEvent::PauseSession => state.pause(),
                SessionEvent::ActivateSession => state.resume(),
            },
        )
        .map_err(|e| format!("cannot watch the seat: {e}"))?;
    let inventory = Inventory::new(
        hotplugs
            .device_list()
            .map(|(device, path)| (device, path.to_path_buf())),
        settings.drawing_card.as_ref(),
    );
    handle
        .insert_source(
            Named::new(hotplugs, &pulse, Doing::Plugs),
            |event, _, state| match event {
                UdevEvent::Changed { device_id } => {
                    if state.card.drives(device_id) {
                        state.card.heard_a_change();
                        state.hears_of_a_plug();
                    } else {
                        state.hears_of_a_plug_beside(device_id);
                    }
                }
                UdevEvent::Added { device_id, path } => state.device_added(device_id, &path),
                UdevEvent::Removed { device_id } => state.device_removed(device_id),
            },
        )
        .map_err(|e| format!("cannot watch for monitors coming and going: {e}"))?;
    handle
        .insert_source(answers, |told, (), state| match told {
            Told::Msg(answer) => state.scanned(answer),
            Told::Closed => state
                .card
                .note("the thread that looks for monitors stopped"),
        })
        .map_err(|e| format!("cannot hear what the scans find: {e}"))?;
    let (cards, heard) = calloop::channel::sync_channel(NEWS_QUEUED);
    handle
        .insert_source(heard, |told, (), state| {
            if let Told::Msg((id, news)) = told {
                state.hears_a_card(id, news);
            }
        })
        .map_err(|e| format!("cannot hear the other graphics cards: {e}"))?;
    handle
        .insert_source(unspoken, |told, (), state| {
            if let Told::Msg(answer) = told {
                state.scanned(answer);
            }
        })
        .map_err(|e| format!("cannot hear what the scans find: {e}"))?;
    handle
        .insert_source(Timer::from_duration(RETRY_INTERVAL), |_, (), state| {
            state.render_idle();
            if state.asking > 0 {
                state.questions = true;
            }
            TimeoutAction::ToDuration(RETRY_INTERVAL)
        })
        .map_err(|e| format!("cannot schedule frames: {e}"))?;
    handle
        .insert_source(Timer::from_duration(IDLE_TICK), |_, (), state| {
            state.idle_check(Instant::now());
            if !state.card.besides.is_empty() || state.looks.waits() {
                state.cards_follow();
            }
            TimeoutAction::ToDuration(IDLE_TICK)
        })
        .map_err(|e| format!("cannot set the idle clock: {e}"))?;
    if let Some(limit) = limit {
        handle
            .insert_source(Timer::from_duration(limit), |_, (), state| {
                state.finish(Reason::TimeLimit);
                TimeoutAction::Drop
            })
            .map_err(|e| format!("cannot set the time limit: {e}"))?;
    }

    let config = Config {
        command_timeout: CARD_TIMEOUT,
        scan_timeout: SCAN_TIMEOUT,
        ..Config::default()
    };
    let mut state = State {
        driver: Driver::new(
            config,
            &[ONLY_CARD],
            settings::grace(settings),
            layouts,
            Instant::now(),
        ),
        card: Card {
            gpu: None,
            tell,
            quiet,
            screens: Vec::new(),
            dark_after_change: BTreeSet::new(),
            holding: flip::Holding::Not,
            leaving: flip::Leaving::default(),
            resetting: flip::Resetting::default(),
            frames: Frames::default(),
            besides: Vec::new(),
            answers: Vec::new(),
            sent: 0,
            lock: wayland::LockNow::default(),
            lit: 0,
            renderer,
            textures: wayland::Textures::default(),
            canvas: None,
            shared: BTreeMap::new(),
            captured: capture::Told::default(),
            captured_windows: capture::Told::default(),
            uncaptured: false,
            unshown: false,
            strain: Strain::new(settings.under_load.unwrap_or_default()),
            loaded: Loaded::default(),
            lately: smooth::Lately::since(Instant::now()),
            arrived: Vec::new(),
            wish,
            gpu_given_up: None,
            seat_active: true,
            sleep_lock: None,
            errors: 0,
            remarks: 0,
            shares: 0,
            told: 0,
            places: BTreeMap::new(),
            turns: BTreeMap::new(),
            flips: BTreeSet::new(),
            copies: BTreeMap::new(),
            plain: settings.window_manager.command().is_some(),
            arranged: None,
            desk: Vec::new(),
            outputs: Vec::new(),
            monitors: (Vec::new(), Vec::new()),
            main_wanted: Vec::new(),
            journal: None,
            keeper,
            for_the_login: None,
            kept,
            pulse,
        },
        alarms: Alarms::new(handle.clone(), |state| &mut state.alarms),
        handle,
        switching: Switching::from(own_vt()),
        leaving: None,
        inputs,
        session,
        signal: event_loop.get_signal(),
        in_use: InUse::new(
            match safe_mode {
                true => Waits::default(),
                false => Waits::of(settings),
            },
            moment(Instant::now()),
        ),
        logins,
        told_locked: None,
        lid: Lid::default(),
        button: Button::new(!safe_mode && matches!(serves, Serves::Session { .. })),
        reason: None,
        server: None,
        wayland_name: String::new(),
        black_box: None,
        standing,
        copies,
        reread,
        inventory,
        cards,
        unusable: BTreeSet::new(),
        looks: beside::Looks::default(),
        lock_told: None,
        bare: beside::Bare::default(),
        control: None,
        control_watch: None,
        asking: 0,
        questions: false,
        card_pictures: false,
        handing_over: false,
        heard: false,
        shooting: None,
        capturing: false,
        told_captured: false,
        watchdog: None,
        life: None,
        greeting: None,
        powers,
        supplies,
        supply_unknown: false,
        power_trouble: None,
        sleeping: false,
        falls: None,
        given_away: GivenAway::default(),
        x11_door: None,
        memory_files: MemoryFiles::as_they_are(),
        beneath: None,
    };
    state.keep_a_journal(&serves, told);
    state.quiets_the_console_beneath();
    state.watch_the_loop();
    state.driver.give_names(settings.names.clone());
    state.driver.give_profiles(settings::profiles(settings));
    state.driver.names_main(settings.main_screen.clone());
    state.driver.wish(settings::wishes(settings));
    state
        .driver
        .keeps_the_panel_lit_when_alone(safe_mode || lit_when_alone(settings));
    state.driver.restore(&mut state.card, changes);
    state.takes_the_lid_and_the_button(settings);
    state.lid_and_button_rest();
    state.card.pulse.beat();
    if !state.take_a_card() {
        state
            .card
            .remark("there is no graphics card yet; waiting for one");
    }
    state.card.pulse.beat();
    match serves {
        Serves::Session { x11, login } => {
            if let Some((server, name)) = serve(&state.handle, &mut state.card) {
                state.serves_with(server, settings);
                state.wayland_name = name;
                state.take_questions();
            }
            if let Err(error) = state.begin_life(starter, x11, &login, settings) {
                state.end_life();
                state.card.dark_at_the_end();
                return Err(error);
            }
        }
        Serves::Login { login, guard } => {
            let begun = login_server(&state.handle)
                .and_then(|server| state.begin_login(server, starter, &login, &guard));
            if let Err(error) = begun {
                state.end_login();
                state.card.dark_at_the_end();
                return Err(error);
            }
        }
    }
    state.cards_follow();
    state.turn();
    state.card.pulse.beat();
    let run = event_loop.run(None, &mut state, State::after_dispatch);
    state.driver.stop();
    state.card.records_smoothness(Instant::now());
    if let Err(error) = run {
        state.end_life();
        state.end_login();
        state.card.dark_at_the_end();
        return Err(format!("the event loop failed: {error}"));
    }
    if let Some(watchdog) = state.watchdog.as_mut() {
        watchdog.stop();
    }
    state.end_life();
    state.end_login();
    state.driver.finish(&mut state.card);
    if let Some(dropped) = state
        .card
        .journal
        .as_ref()
        .map(Journal::dropped)
        .filter(|dropped| *dropped > 0)
    {
        state.card.remark(&format!(
            "the black box could not keep up and dropped {dropped} entries"
        ));
    }
    if let Some(keeper) = state.card.keeper.take()
        && !keeper.finish(KEPT_WITHIN)
    {
        crate::says::line(NOT_KEPT_IN_TIME);
    }
    if let Some(kept) = state.card.kept.take()
        && !kept.finish(KEPT_WITHIN)
    {
        crate::says::line(crate::kept::NOT_KEPT_IN_TIME);
    }
    if let Some(copies) = state.copies.take() {
        copies.finish(KEPT_WITHIN);
    }

    let card = &state.card;
    let (places, more_places) = state.driver.given();
    let mut report = Report {
        reason: state.reason.unwrap_or(Reason::Signal),
        frames: card.screens.iter().map(|screen| screen.frames).collect(),
        lit: card.lit,
        stalled: card
            .screens
            .iter()
            .filter(|screen| screen.pacer.stalled())
            .count(),
        errors: card.errors,
        places: places.iter().map(|place| place.0).collect(),
        more_places,
        desktop: state.driver.desktop().to_vec(),
        looks: state.driver.looks(),
        fault: state.driver.fault().map(str::to_string),
    };
    state.card.dark_at_the_end();
    report.errors = state.card.errors;
    Ok(report)
}

impl Display for Card {
    type Mode = DrmMode;

    fn describe(mode: &DrmMode) -> Mode {
        scan::describe(mode)
    }

    fn look(&mut self, request: Request) -> bool {
        let scans = match request.card {
            ONLY_CARD => self.gpu.as_ref().map(|gpu| &gpu.scans),
            id => self.beside(id).and_then(Beside::scans),
        };
        match scans {
            Some(scans) => scans.try_send(request).is_ok(),
            None => self
                .quiet
                .try_send(Answer {
                    card: request.card,
                    scan: request.scan,
                    asked: request.asked,
                    probed_all: false,
                    picture: Ok(Picture {
                        card: String::new(),
                        crtcs: Vec::new(),
                        ports: Vec::new(),
                    }),
                })
                .is_ok(),
        }
    }

    fn answers_later(&self, card: CardId) -> bool {
        card != ONLY_CARD
    }

    fn can_darken(&self, card: CardId) -> bool {
        self.beside(card).is_none_or(Beside::can_darken)
    }

    fn order(&mut self, id: CardId, order: Order<DrmMode>) {
        match &order {
            Order::Reset => self.goes_dark(id),
            Order::Light { crtc, .. } | Order::Off { crtc } => self
                .screens
                .retain(|screen| screen.card != id || u32::from(screen.crtc) != crtc.0),
            Order::Test { .. } => {}
        }
        let lights = matches!(order, Order::Light { .. } | Order::Test { .. });
        let taken = self
            .besides
            .iter_mut()
            .find(|beside| beside.id == id)
            .is_some_and(|beside| beside.orders(order));
        if !taken {
            let done = if lights { Err(NO_CARD.into()) } else { Ok(()) };
            self.answers.push((id, done));
        }
    }

    fn owned(&mut self, _: CardId) -> bool {
        let Some(gpu) = &self.gpu else {
            return true;
        };
        let asked = gpu
            .fd
            .atomic_commit(AtomicCommitFlags::TEST_ONLY, AtomicModeReq::new());
        !matches!(asked, Err(refused) if refused.kind() == ErrorKind::PermissionDenied)
    }

    fn reset(&mut self, _: CardId, until: Until) -> Result<flip::Dark, String> {
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::Resetting);
        if !self.seat_active {
            return Err("cannot reset the display while another program owns it".to_string());
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.drm
                .activate(false)
                .map_err(|e| format!("cannot take the display back: {e}"))?;
        }
        self.dark_after_change.clear();
        self.goes_dark(ONLY_CARD);
        self.leaving.clear();
        self.resetting.clear();
        self.frames.all_switched_off();
        let later = until == Until::Asked && self.frames.blocked().is_empty();
        if let Some(gpu) = self.gpu.as_ref().filter(|gpu| later && gpu.drm.is_atomic()) {
            match kms::all_dark_later(&gpu.fd) {
                Ok(lit) => {
                    let lit = lit.into_iter().map(u32::from).collect();
                    return self.resetting.begins(&mut self.frames, lit);
                }
                Err(why) => self.remark(&format!("Bach waits for it: {why}")),
            }
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.drm
                .reset_state()
                .map_err(|e| format!("cannot switch every screen off: {e}"))?;
        }
        Ok(flip::Dark::Now)
    }

    fn light(
        &mut self,
        _: CardId,
        connector: ConnectorId,
        crtc: CrtcId,
        mode: &DrmMode,
    ) -> Result<(), Unlit> {
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::Lighting);
        if self.gpu.is_none() {
            return Err(NO_CARD.into());
        }
        let connector: connector::Handle =
            handle(connector.0).ok_or("a connector without a number")?;
        let crtc: crtc::Handle = handle(crtc.0).ok_or("a CRTC without a number")?;
        let trusted = self.screens.iter().position(|screen| {
            screen.card == ONLY_CARD
                && screen.crtc == crtc
                && screen.connector == connector
                && !screen.pacer.given_up()
                && !screen.pacer.lost()
        });
        if let Some((index, screen)) =
            trusted.and_then(|index| Some((index, self.screens.get(index)?)))
        {
            if screen.surface.surface()?.pending_mode() == *mode {
                return Ok(self.retrain(connector)?);
            }
            if !screen.pacer.overdue(Instant::now()) {
                if matches!(screen.surface, Buffers::Gbm(_)) {
                    return self.anew_in_another_mode(index, mode);
                }
                return self.another_mode(index, mode);
            }
        }
        if self
            .screens
            .iter()
            .filter(|screen| screen.card == ONLY_CARD)
            .any(|screen| screen.crtc == crtc || screen.connector == connector)
        {
            return Err(format!("{connector:?} or {crtc:?} is still in use").into());
        }
        self.frames.light(u32::from(crtc))?;
        let lit = self.new_screen(connector, crtc, mode);
        if lit.is_err() {
            self.frames.switched_off(u32::from(crtc));
        }
        lit
    }

    fn fits_beside(
        &mut self,
        _: CardId,
        (connector, crtc, mode): (ConnectorId, CrtcId, &DrmMode),
        (lit, held, lower): (ConnectorId, CrtcId, &DrmMode),
    ) -> Result<(), Unlit> {
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::Lighting);
        let connector: connector::Handle =
            handle(connector.0).ok_or("a connector without a number")?;
        let crtc: crtc::Handle = handle(crtc.0).ok_or("a CRTC without a number")?;
        let lit: connector::Handle = handle(lit.0).ok_or("a connector without a number")?;
        let held: crtc::Handle = handle(held.0).ok_or("a CRTC without a number")?;
        let gpu = self.gpu.as_mut().ok_or(NO_CARD)?;
        let now = Instant::now();
        let screen = self
            .screens
            .iter()
            .find(|screen| {
                screen.card == ONLY_CARD
                    && screen.crtc == held
                    && screen.connector == lit
                    && !screen.pacer.given_up()
                    && !screen.pacer.lost()
                    && !screen.pacer.overdue(now)
            })
            .ok_or("the screen that would step down is not lit as it was")?;
        let surface = &screen.surface;
        trial::beside_a_lower_screen(
            &gpu.drm,
            &gpu.fd,
            &mut gpu.left_by_a_test,
            (connector, crtc, mode),
            (lit, held, surface.surface()?.plane()),
            surface.format(),
            lower,
        )
    }

    fn switch_off(&mut self, _: CardId, crtc: CrtcId) -> Result<(), String> {
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::SwitchingOff);
        let crtc: crtc::Handle = handle(crtc.0).ok_or("a CRTC without a number")?;
        let Some(index) = self
            .screens
            .iter()
            .position(|screen| screen.is_on(ONLY_CARD, crtc))
        else {
            let Some(gpu) = &self.gpu else {
                return Ok(());
            };
            let info = gpu
                .fd
                .get_crtc(crtc)
                .map_err(|e| format!("cannot tell whether {crtc:?} is off: {e}"))?;
            return match info.mode() {
                None => Ok(()),
                Some(_) => Err(format!("{crtc:?} is lit, but not by a screen Bach holds")),
            };
        };
        let mut dark = flip::Dark::Now;
        if let Some(screen) = self.screens.get_mut(index) {
            let now = screen.pacer.waits_for_a_frame();
            dark = screen
                .surface
                .surface_mut()?
                .switch_off(now)
                .map_err(|e| format!("cannot switch {crtc:?} off: {e}"))?;
        }
        self.screens.swap_remove(index);
        self.leaving
            .switched_off(&mut self.frames, u32::from(crtc), dark, Instant::now());
        Ok(())
    }

    fn drain(&mut self, card: CardId) -> bool {
        if card != ONLY_CARD {
            return true;
        }
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::Looking);
        for _ in 0..DRAIN_READS {
            let Some(gpu) = &self.gpu else {
                return true;
            };
            let events = match gpu.drm.receive_events() {
                Ok(events) => events,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return true,
                Err(error) => {
                    self.note(&format!("cannot read old frame completions: {error}"));
                    return false;
                }
            };
            let mut any = false;
            for event in events {
                if let DrmControlEvent::PageFlip(flip) = event {
                    any = true;
                    self.complete(flip.crtc, Some(flip.frame), Some(flip.duration));
                }
            }
            if !any {
                return true;
            }
        }
        self.note("too many old frame completions to read");
        false
    }

    fn blocked(&self, card: CardId) -> Vec<u32> {
        if card != ONLY_CARD {
            return Vec::new();
        }
        let mut blocked = self.frames.blocked();
        blocked.retain(|crtc| !self.resetting.waits_for(*crtc));
        blocked
    }

    fn let_sleep(&mut self) {
        self.sleep_lock = None;
    }

    fn asleep_total(&mut self) -> Option<Duration> {
        asleep_total(since_boot)
    }

    fn placed(&mut self, places: &[(Socket, PlaceId)]) {
        self.places = places
            .iter()
            .map(|(socket, place)| (*socket, place.0))
            .collect();
    }

    fn turned(&mut self, turns: &[(Socket, Turn)]) {
        self.turns = turns.iter().copied().collect();
    }

    fn flipped(&mut self, flips: &[Socket]) {
        self.flips = flips.iter().copied().collect();
    }

    fn mirrored(&mut self, copies: &[(Socket, Copied)]) {
        self.copies = copies.iter().copied().collect();
    }

    fn arranged(&mut self, spots: &[Spot]) {
        self.desk = spots.to_vec();
        self.arranged = Some(spots.to_vec());
    }

    fn remember(&mut self, known: &[Arrangement]) {
        if let Some(keeper) = &self.keeper {
            keeper.keep(known);
        }
    }

    fn for_the_login(&mut self, monitors: &str) {
        self.for_the_login = Some(monitors.to_string());
    }

    fn changes_kept(&mut self, kept: &crate::kept::Kept) {
        if let Some(keeper) = &self.kept {
            keeper.put(crate::kept::encode(kept));
        }
    }

    fn remark(&mut self, message: &str) {
        self.remark_shown_as(message, message);
    }

    fn tell(&mut self, message: &str) {
        self.told = self.told.saturating_add(1);
        if self.told <= LOOKS_TOLD {
            crate::says::line(message);
        }
    }

    fn note(&mut self, message: &str) {
        if let Some(journal) = &self.journal {
            journal.record("error", message);
        }
        self.errors = self.errors.saturating_add(1);
        if self.errors <= ERRORS_PRINTED {
            crate::says::line(message);
        }
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

impl Card {
    fn beside(&self, id: CardId) -> Option<&Beside> {
        self.besides.iter().find(|beside| beside.id == id)
    }

    fn name_beside(&self, id: CardId) -> Option<String> {
        let path = &self.beside(id)?.path;
        Some(address(Path::new(DRM_CLASS), path).unwrap_or_else(|| path.display().to_string()))
    }

    fn goes_dark(&mut self, id: CardId) {
        self.screens.retain(|screen| screen.card != id);
    }

    fn lends(&self) -> bool {
        let gl = self.gpu.as_ref().and_then(|gpu| gpu.gl.as_ref());
        gl.is_some_and(|gl| {
            gl.drawing.formats().contains(&Format {
                code: SHEET,
                modifier: Modifier::Linear,
            })
        })
    }

    fn buffers_to_fetch(&mut self, mode: &DrmMode) -> Result<Buffers, String> {
        let sheet = self.sheet(mode)?;
        let gpu = self.gpu.as_ref().ok_or(NO_CARD)?;
        let gbm = gpu.gl.as_ref().ok_or(GPU_DRAWING_GONE)?.gbm.clone();
        let size = sheet.size();
        let makes = move || {
            sheet_of(
                GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING),
                (size.w.unsigned_abs(), size.h.unsigned_abs()),
                &[Modifier::Linear],
            )
        };
        Fetched::from(sheet, Box::new(makes)).map(Buffers::Fetched)
    }

    fn buffers_to_carry(&mut self, mode: &DrmMode) -> Result<Buffers, String> {
        let sheet = self.sheet(mode)?;
        let by_the_card = self.gpu.as_ref().is_some_and(|gpu| gpu.gl.is_some());
        Ok(if by_the_card {
            Buffers::CarriedFromTheCard(Carried::onto(sheet))
        } else {
            Buffers::CarriedFromTheCpu(Carried::onto(sheet))
        })
    }

    fn sheet(&mut self, mode: &DrmMode) -> Result<Dmabuf, String> {
        let gpu = self.gpu.as_mut().ok_or(NO_CARD)?;
        let (width, height) = mode.size();
        let size = (u32::from(width), u32::from(height));
        let Some(gl) = &gpu.gl else {
            return sheet_of(
                DumbAllocator::new(gpu.fd.clone()),
                size,
                &[Modifier::Linear],
            );
        };
        let mut modifiers: Vec<Modifier> = gl
            .drawing
            .formats()
            .iter()
            .filter(|format| format.code == SHEET)
            .map(|format| format.modifier)
            .collect();
        if modifiers.is_empty() {
            modifiers.push(Modifier::Invalid);
        }
        let allocator = GbmAllocator::new(gl.gbm.clone(), GbmBufferFlags::RENDERING);
        sheet_of(allocator, size, &modifiers)
    }

    fn lights_beside(
        &mut self,
        id: CardId,
        (connector, crtc, mode): (ConnectorId, CrtcId, DrmMode),
    ) -> Result<(), Unlit> {
        let connector = handle(connector.0).ok_or("a connector without a number")?;
        let crtc = handle(crtc.0).ok_or("a CRTC without a number")?;
        let fetches = self
            .besides
            .iter()
            .any(|beside| beside.id == id && beside.fetches());
        let sheet = if fetches {
            self.remark("a graphics card that only shows fetches its pictures itself");
            self.buffers_to_fetch(&mode)?
        } else {
            self.buffers_to_carry(&mode)?
        };
        self.screens
            .push(Screen::new(id, (connector, crtc), sheet, &mode));
        self.lit = self.lit.saturating_add(1);
        Ok(())
    }

    fn takes(&mut self, index: usize) -> Result<(), Unshown> {
        let Some(screen) = self.screens.get_mut(index) else {
            return Ok(());
        };
        let since = Instant::now();
        screen.stages.is_drawn(since);
        let taken = match &mut screen.surface {
            Buffers::CarriedFromTheCard(carried) => {
                let gl = self.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
                carried.takes(
                    gl.ok_or_else(|| GPU_DRAWING_GONE.to_string())?
                        .drawing
                        .renderer(),
                )
            }
            Buffers::CarriedFromTheCpu(carried) => carried.takes(&mut self.renderer),
            Buffers::Fetched(_) => Ok(()),
            Buffers::Rows(_) | Buffers::Gbm(_) => return Ok(()),
        };
        taken?;
        screen.stages.is_read(since, Instant::now());
        Ok(())
    }

    fn sends(&mut self, index: usize, lock: Option<u64>) -> Result<(), Unshown> {
        let Some(screen) = self.screens.get_mut(index) else {
            return Ok(());
        };
        let sends = screen.surface.sends();
        let (load, changed) = sends.ok_or_else(|| "no picture was taken in".to_string())?;
        screen.stages.is_sent(Instant::now());
        let mut besides = self.besides.iter();
        let beside = besides
            .find(|beside| beside.id == screen.card)
            .ok_or_else(|| NO_CARD.to_string())?;
        self.sent = self.sent.wrapping_add(1);
        let frame = showing::Frame {
            crtc: CrtcId(u32::from(screen.crtc)),
            number: self.sent,
            turn: beside.turn(),
            lock,
            load,
            changed,
        };
        beside.shows(frame)?;
        screen.sent = Some(self.sent);
        Ok(())
    }

    fn remark_a_share(&mut self, message: &str) {
        if let Some(journal) = &self.journal {
            journal.record("remark", message);
        }
        self.shares = self.shares.saturating_add(1);
        if self.shares <= LOOKS_TOLD {
            crate::says::line(message);
        }
    }

    fn not_captured(&mut self, why: &str) {
        if !self.uncaptured {
            self.uncaptured = true;
            self.remark(&format!("a capture of a screen or window failed: {why}"));
        }
    }

    fn remark_shown_as(&mut self, recorded: &str, shown: &str) {
        if let Some(journal) = &self.journal {
            journal.record("remark", recorded);
        }
        self.remarks = self.remarks.saturating_add(1);
        if self.remarks <= ERRORS_PRINTED {
            crate::says::line(shown);
        }
    }

    fn without_gpu_drawing(&mut self, why: &str) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.gl = None;
            gpu.chosen = gpu::Chosen::CpuInstead(why.to_string());
        }
        self.strain.starts_over();
        self.note(&format!("drawing with the CPU from now on: {why}"));
    }

    fn choose_drawing(&mut self) {
        let wish = self.wish;
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let pulse = self.pulse.clone();
        let built = match wish {
            gpu::Wish::Cpu => Err(String::new()),
            gpu::Wish::Auto | gpu::Wish::Gpu => {
                let _busy = pulse.busy(Doing::StartingGpu);
                gl_on(&gpu.fd)
            }
        };
        let found = match &built {
            Ok(gl) => Ok((gl.drawing.name(), gl.drawing.software())),
            Err(why) => Err(why.as_str()),
        };
        let chosen = gpu::choice(wish, found);
        gpu.gl = match chosen {
            gpu::Chosen::Gpu(_) => built.ok(),
            gpu::Chosen::Cpu(_) | gpu::Chosen::CpuInstead(_) => None,
        };
        let said = chosen.said();
        gpu.chosen = chosen;
        let lends = self.lends();
        for beside in &self.besides {
            beside.lends(lends);
        }
        self.strain.starts_over();
        self.remark(&format!("drawing with {said}"));
        self.says_windows_are_plain();
    }

    fn says_windows_are_plain(&mut self) {
        let gl = self.gpu.as_ref().and_then(|gpu| gpu.gl.as_ref());
        let why = gl.and_then(|gl| gl.drawing.plain()).map(str::to_string);
        if let Some(why) = why {
            self.remark(&why);
        }
    }

    fn heard_a_change(&self) {
        if let Some(journal) = &self.journal {
            journal.record("udev", "the card being driven says its monitors changed");
        }
    }

    fn drives(&self, device_id: Dev) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|gpu| gpu.device_id == device_id)
    }

    fn active(&self) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.drm.is_active())
    }

    fn gpu(&self) -> Result<&Gpu, String> {
        self.gpu.as_ref().ok_or_else(|| NO_CARD.to_string())
    }

    fn link_status(
        &self,
        connector: connector::Handle,
    ) -> Result<Option<(property::Handle, u64)>, String> {
        let fd = &self.gpu()?.fd;
        let set = fd
            .get_properties(connector)
            .map_err(|e| format!("cannot read what {connector:?} says: {e}"))?;
        for (property, value) in set.iter() {
            let info = fd
                .get_property(*property)
                .map_err(|e| format!("cannot read a property of {connector:?}: {e}"))?;
            if info.name().to_bytes() == adapter::LINK_STATUS.as_bytes() {
                return Ok(Some((*property, *value)));
            }
        }
        Ok(None)
    }

    fn new_screen(
        &mut self,
        connector: connector::Handle,
        crtc: crtc::Handle,
        mode: &DrmMode,
    ) -> Result<(), Unlit> {
        let renderer = &mut self.renderer;
        let pulse = self.pulse.clone();
        let gpu = self.gpu.as_mut().ok_or(NO_CARD)?;
        let testing = pulse.busy(Doing::Testing);
        trial::new_screen(
            &gpu.drm,
            &gpu.fd,
            &mut gpu.left_by_a_test,
            connector,
            crtc,
            mode,
        )
        .map_err(|unlit| match unlit {
            Unlit::Refused(why) => Unlit::Refused(format!("{connector:?}: {why}")),
            Unlit::Failed(why) => Unlit::Failed(format!("{connector:?}: {why}")),
        })?;
        drop(testing);
        let making = pulse.busy(Doing::Buffers);
        let on = (connector, crtc, mode);
        let by_the_gpu = gpu.gl.as_mut().map(|gl| {
            let drawn = gl.drawing.formats();
            let gbm = gl.gbm.clone();
            let gles = gl.drawing.renderer();
            lit_by::<dumb::Gbm>(
                &mut gpu.drm,
                (&gpu.fd, &gpu.unfreed),
                on,
                |plane| dumb::shared(plane, &drawn),
                move || {
                    GbmAllocator::new(
                        gbm.clone(),
                        GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
                    )
                },
                |buffer| {
                    gles.bind(buffer)
                        .map(drop)
                        .map_err(|e| format!("GPU drawing cannot write its buffers: {e}"))
                },
            )
        });
        let (surface, instead) = match by_the_gpu {
            Some(Ok(surface)) => (Buffers::Gbm(surface), None),
            other => {
                let fd = gpu.fd.clone();
                let surface = lit_by::<dumb::Rows>(
                    &mut gpu.drm,
                    (&gpu.fd, &gpu.unfreed),
                    on,
                    dumb::offered,
                    move || DumbAllocator::new(fd.clone()),
                    |buffer| {
                        renderer
                            .bind(buffer)
                            .map(drop)
                            .map_err(|e| format!("CPU drawing cannot write its buffers: {e}"))
                    },
                )
                .map_err(|e| format!("{connector:?}: {e}"))?;
                (Buffers::Rows(surface), other.and_then(Result::err))
            }
        };
        drop(making);
        let mut screen = Screen::new(ONLY_CARD, (connector, crtc), surface, mode);
        let lock = self.lock.number();
        let shown = shown_on(
            &self.places,
            &self.turns,
            &self.flips,
            &self.copies,
            ground(lock, self.plain),
            screen.socket(),
        );
        let gl = self
            .gpu
            .as_mut()
            .and_then(|gpu| gpu.gl.as_mut())
            .map(Gl::draws);
        let cpu = Brush {
            renderer: &mut self.renderer,
            textures: &mut self.textures,
            canvas: &mut self.canvas,
            lent: None,
        };
        let none = &mut Captures::default();
        let first = (&Rc::new(Scenery::bare(shown)), resting::Next::Again);
        let made = match draw(&mut screen, cpu, gl, first, None, none, &pulse) {
            Ok(made) => made,
            Err(Undrawn::Failed(why)) => return Err(format!("{connector:?}: {why}").into()),
            Err(Undrawn::Busy) => {
                return Err(format!("{connector:?}: cannot show a frame: {}", dumb::BUSY).into());
            }
            Err(Undrawn::NoGpu(why)) => {
                drop(screen);
                self.without_gpu_drawing(why);
                self.gpu_given_up = Some(why.to_string());
                return Err(format!("{connector:?}: {why}").into());
            }
        };
        if let Some(why) = instead {
            self.remark(&format!(
                "{connector:?} is drawn by the CPU, not by the GPU: {why}"
            ));
        }
        screen.drew(Cover::of(lock, 0, made.mark), false);
        self.screens.push(screen);
        self.lit = self.lit.saturating_add(1);
        if made.handed == Handed::Over {
            self.frame_submitted(self.screens.len().saturating_sub(1));
        }
        Ok(())
    }

    fn frame_submitted(&mut self, index: usize) {
        let Some(screen) = self.screens.get_mut(index) else {
            return;
        };
        self.frames.submitted(u32::from(screen.crtc));
        screen.sight.submitted();
        if !std::mem::take(&mut screen.fresh) {
            return;
        }
        screen.link_owed = self.gpu.as_ref().is_some_and(|gpu| gpu.drm.is_atomic());
    }

    fn anew_in_another_mode(&mut self, index: usize, mode: &DrmMode) -> Result<(), Unlit> {
        let gpu = self.gpu.as_mut().ok_or(NO_CARD)?;
        let screen = self
            .screens
            .get_mut(index)
            .ok_or("the screen to change is not there")?;
        let (connector, crtc) = (screen.connector, screen.crtc);
        let on = (connector, crtc, screen.surface.surface()?.plane());
        let format = screen.surface.format();
        let pulse = self.pulse.clone();
        let testing = pulse.busy(Doing::Testing);
        trial::lit_screen(&gpu.drm, &gpu.fd, &mut gpu.left_by_a_test, on, format, mode).map_err(
            |unlit| match unlit {
                Unlit::Refused(why) => Unlit::Refused(format!("{connector:?}: {why}")),
                Unlit::Failed(why) => Unlit::Failed(format!("{connector:?}: {why}")),
            },
        )?;
        drop(testing);
        let switching_off = pulse.busy(Doing::SwitchingOff);
        screen
            .surface
            .surface_mut()?
            .switch_off(true)
            .map_err(|e| format!("{connector:?}: cannot switch it off for its new mode: {e}"))?;
        drop(switching_off);
        self.screens.swap_remove(index);
        self.dark_after_change.insert(u32::from(crtc));
        self.frames.switched_off(u32::from(crtc));
        self.drain(ONLY_CARD);
        let before = self.lit;
        let lit = match self.frames.light(u32::from(crtc)) {
            Ok(()) => {
                let lit = self.new_screen(connector, crtc, mode);
                if lit.is_err() {
                    self.frames.switched_off(u32::from(crtc));
                }
                lit
            }
            Err(why) => Err(Unlit::Failed(why)),
        };
        match lit {
            Ok(()) => {
                self.lit = before;
                self.dark_after_change.remove(&u32::from(crtc));
                Ok(())
            }
            Err(Unlit::Refused(why) | Unlit::Failed(why)) => Err(Unlit::Failed(format!(
                "{connector:?}: {DARK_AFTER_CHANGE}: {why}"
            ))),
        }
    }

    fn dark_at_the_end(&mut self) {
        if !self.seat_active {
            return;
        }
        let pulse = self.pulse.clone();
        let _busy = pulse.busy(Doing::SwitchingOff);
        self.screens.clear();
        self.leaving.clear();
        self.resetting.clear();
        self.frames.all_switched_off();
        self.besides.iter_mut().for_each(Beside::ends);
        if let Some(Err(error)) = self.gpu.as_mut().map(|gpu| gpu.drm.reset_state()) {
            self.note(&format!(
                "cannot switch every screen off at the end: {error}"
            ));
        }
        let until = Instant::now() + KEPT_WITHIN;
        while !self.besides.iter().all(Beside::has_ended) {
            if Instant::now() >= until {
                self.note("another graphics card does not answer; its screens may stay lit");
                return;
            }
            std::thread::sleep(HANDOVER_TICK);
        }
    }

    fn another_mode(&mut self, index: usize, mode: &DrmMode) -> Result<(), Unlit> {
        self.no_frame_on_its_way(index)?;
        let lock = self.lock.number();
        let mut lit = self.remode(index, lock)?;
        let old = lit.screen.surface.surface()?.pending_mode();
        let outcome = remode::change(&mut lit, old, *mode);
        self.changed(index, mode, lock, outcome)
    }

    fn no_frame_on_its_way(&self, index: usize) -> Result<(), Unlit> {
        let screen = self
            .screens
            .get(index)
            .ok_or("the screen to change is not there")?;
        if screen.pacer.waits_for_a_frame() {
            return Err(Unlit::Failed(format!(
                "{:?}: {FRAME_ON_ITS_WAY}",
                screen.connector
            )));
        }
        Ok(())
    }

    fn switch_ends(&self, now: Instant) -> Option<Instant> {
        self.screens
            .iter()
            .filter_map(|screen| screen.switch_ends(now))
            .chain(self.going_dark(now))
            .max()
    }

    fn switching_beside(&self, index: usize, now: Instant) -> bool {
        self.going_dark(now).next().is_some()
            || self.screens.iter().enumerate().any(|(other, screen)| {
                other != index && screen.card == ONLY_CARD && screen.switch_ends(now).is_some()
            })
    }

    fn going_dark(&self, now: Instant) -> impl Iterator<Item = Instant> + '_ {
        self.leaving.ends(now)
    }

    fn frames_on_their_way(&self, now: Instant) -> bool {
        self.screens
            .iter()
            .filter(|screen| screen.card == ONLY_CARD)
            .any(|screen| screen.pacer.waits_for_a_frame() && !screen.pacer.overdue(now))
    }

    fn remode(&mut self, index: usize, lock: Option<u64>) -> Result<Remode<'_>, Unlit> {
        let pulse = self.pulse.clone();
        let ground = ground(lock, self.plain);
        let gpu = self.gpu.as_mut().ok_or(NO_CARD)?;
        let screen = self
            .screens
            .get_mut(index)
            .ok_or("the screen to change is not there")?;
        let shown = shown_on(
            &self.places,
            &self.turns,
            &self.flips,
            &self.copies,
            ground,
            screen.socket(),
        );
        Ok(Remode {
            drm: &gpu.drm,
            fd: &gpu.fd,
            left: &mut gpu.left_by_a_test,
            screen,
            renderer: &mut self.renderer,
            shown,
            pulse,
        })
    }

    fn changed(
        &mut self,
        index: usize,
        mode: &DrmMode,
        lock: Option<u64>,
        outcome: Outcome,
    ) -> Result<(), Unlit> {
        let atomic = self.gpu.as_ref().is_some_and(|gpu| gpu.drm.is_atomic());
        let screen = self
            .screens
            .get_mut(index)
            .ok_or("the screen to change is not there")?;
        let connector = screen.connector;
        match outcome {
            Outcome::Changed => {
                let (width, height) = mode.size();
                screen.width = i32::from(width);
                screen.height = i32::from(height);
                screen.refresh = refresh(mode);
                screen.frames = screen.frames.wrapping_add(1);
                screen.pictures = 0;
                screen.pacer.switched(Instant::now());
                screen.awaited = None;
                screen.link_owed = atomic;
                screen.drew(Cover::of(lock, 0, Mark::None), false);
                screen.sight.submitted();
                screen.rest.forget();
                self.frames.submitted(u32::from(screen.crtc));
                Ok(())
            }
            Outcome::AsItWas(Unlit::Refused(why)) => {
                Err(Unlit::Refused(format!("{connector:?}: {why}")))
            }
            Outcome::AsItWas(Unlit::Failed(why)) => {
                Err(Unlit::Failed(format!("{connector:?}: {why}")))
            }
            Outcome::Lost(why) => {
                screen.pacer.lose(Instant::now());
                screen.rest.forget();
                Err(Unlit::Failed(format!("{connector:?}: {why}")))
            }
        }
    }

    fn retrain(&mut self, connector: connector::Handle) -> Result<(), String> {
        let Some((property, value)) = self.link_status(connector)? else {
            return Ok(());
        };
        if value == adapter::LINK_GOOD {
            return Ok(());
        }
        let pulse = self.pulse.clone();
        let gpu = self.gpu()?;
        if !gpu.drm.is_atomic() {
            return Err(format!(
                "{connector:?} lost its link, and this card cannot set it up again in place"
            ));
        }
        let mut request = AtomicModeReq::new();
        request.add_property(
            connector,
            property,
            property::Value::UnsignedRange(adapter::LINK_GOOD),
        );
        let _busy = pulse.busy(Doing::Retraining);
        gpu.fd
            .atomic_commit(AtomicCommitFlags::ALLOW_MODESET, request)
            .map_err(|e| format!("cannot set up the link of {connector:?} again: {e}"))
    }

    fn place(&self, screen: &Screen) -> Option<u64> {
        self.places.get(&screen.socket()).copied()
    }

    fn counts_loaded(&mut self) {
        let mut loaded = self.textures.takes_loaded();
        if let Some(gl) = self.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) {
            loaded.add(gl.textures.takes_loaded());
        }
        self.loaded.add(loaded);
        self.lately.loaded(loaded);
    }

    fn smoothness(&self) -> Smoothness {
        let shown = self.screens.iter().map(|screen| {
            let place = self.place(screen);
            ((place, screen.shown.ever), (place, screen.shown.frames))
        });
        let (screens, frames) = shown.unzip();
        Smoothness {
            screens,
            frames,
            slow: self.pulse.slow(),
            loaded: self.loaded,
        }
    }

    fn records_smoothness(&mut self, now: Instant) {
        let told = self.lately.told(now, self.pulse.takes_slow_lately());
        if let (Some(line), Some(journal)) = (told, &self.journal) {
            journal.record("smooth", &line);
        }
    }

    fn weighs(&mut self, index: usize, now: Instant) {
        let Some(screen) = self.screens.get_mut(index) else {
            return;
        };
        let Some(begun) = screen.begun.take() else {
            return;
        };
        let changed = self.strain.completed(begun, screen.refresh, now);
        self.records_strain(changed);
    }

    fn records_strain(&self, changed: Option<bool>) {
        if let (Some(_), Some(journal)) = (changed, &self.journal) {
            journal.record("remark", &strain::said(self.strain.left_out()));
        }
    }

    fn complete(
        &mut self,
        crtc: crtc::Handle,
        sequence: Option<u32>,
        at: Option<Duration>,
    ) -> Option<usize> {
        if self.leaving.completed(&mut self.frames, u32::from(crtc)) != Completion::Frame {
            if self.resetting.ends_with(u32::from(crtc)) {
                self.answers.push((ONLY_CARD, Ok(())));
            }
            return None;
        }
        let index = self
            .screens
            .iter()
            .position(|screen| screen.is_on(ONLY_CARD, crtc))?;
        self.seen(index, sequence, at)?;
        let screen = self.screens.get_mut(index)?;
        let connector = screen.connector;
        if screen.link_owed && !self.switching_beside(index, Instant::now()) {
            if let Some(screen) = self.screens.get_mut(index) {
                screen.link_owed = false;
            }
            if let Err(error) = self.retrain(connector) {
                self.remark(&error);
            }
        }
        Some(index)
    }

    fn seen(&mut self, index: usize, sequence: Option<u32>, at: Option<Duration>) -> Option<()> {
        let screen = self.screens.get_mut(index)?;
        let now = Instant::now();
        let clock = (at.unwrap_or_else(monotonic), screen.refresh);
        let more = screen.shown.completed(&mut screen.pacer, sequence, clock)?;
        let sequence = sequence.map(|sequence| {
            screen.refreshed = wayland::counted_on(screen.refreshed, sequence);
            screen.refreshed
        });
        if let Some(awaited) = screen.awaited.take() {
            let arrival = wayland::Arrival {
                at,
                sequence,
                refresh_mhz: screen.refresh,
            };
            self.arrived.push((awaited, arrival));
        }
        let place = self.places.get(&screen.socket()).copied();
        self.lately.refreshed(place, more);
        screen.surface.frame_submitted();
        screen.sight.completed(now);
        screen.presented = at;
        self.weighs(index, now);
        Some(())
    }
}

struct LifeTold {
    said: Vec<String>,
    noted: Vec<String>,
    lock_noted: Vec<String>,
}

impl LifeTold {
    fn by(life: &mut Life<Starter>) -> LifeTold {
        LifeTold {
            said: life.said(),
            noted: life.noted(),
            lock_noted: life.lock_noted(),
        }
    }
}

fn lit_when_alone(settings: &bach_config::Settings) -> bool {
    settings.lid_closed_panel == Some(bach_config::LidClosedPanel::LitWhenAlone)
}

fn touches(event: &impl TabletToolTipEvent<LibinputInputBackend>) -> bool {
    event.tip_state() == TabletToolTipState::Down
}

fn presses(event: &impl TabletToolButtonEvent<LibinputInputBackend>) -> bool {
    event.button_state() == ButtonState::Pressed
}

fn tablet_button(event: &impl TabletPadButtonEvent<LibinputInputBackend>) -> (u32, bool) {
    let down = event.button_state() == ButtonState::Pressed;
    (event.button(), down)
}

fn stirs(event: &InputEvent<LibinputInputBackend>) -> Option<(Touch, Used)> {
    let (touch, device) = match event {
        InputEvent::Keyboard { event } => {
            let pressed = event.state() == KeyState::Pressed;
            (pressed.then_some(Touch::Key), event.device())
        }
        InputEvent::PointerButton { event } => {
            let pressed = event.state() == ButtonState::Pressed;
            (pressed.then_some(Touch::Button), event.device())
        }
        InputEvent::SwitchToggle { event } => {
            let lid = event.switch() == Some(Switch::Lid);
            let opened = lid && event.state() == SwitchState::Off;
            (opened.then_some(Touch::Lid), event.device())
        }
        InputEvent::PointerMotion { event } => (Some(Touch::Motion), event.device()),
        InputEvent::PointerMotionAbsolute { event } => (Some(Touch::Motion), event.device()),
        InputEvent::PointerAxis { event } => (Some(Touch::Scroll), event.device()),
        InputEvent::GestureSwipeBegin { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GestureSwipeUpdate { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GestureSwipeEnd { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GesturePinchBegin { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GesturePinchUpdate { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GesturePinchEnd { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GestureHoldBegin { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::GestureHoldEnd { event } => (Some(Touch::Gesture), event.device()),
        InputEvent::TabletToolProximity { event } => {
            let near = event.state() == ProximityState::In;
            (near.then_some(Touch::Motion), event.device())
        }
        InputEvent::TabletToolAxis { event } => {
            let draws = event.pressure() > 0.0;
            (draws.then_some(Touch::Motion), event.device())
        }
        InputEvent::TabletToolTip { event } => {
            let down = touches(event);
            (down.then_some(Touch::Button), event.device())
        }
        InputEvent::TabletToolButton { event } => {
            let pressed = presses(event);
            (pressed.then_some(Touch::Button), event.device())
        }
        InputEvent::TabletPadButton { event } => {
            let (_, down) = tablet_button(event);
            (down.then_some(Touch::Key), event.device())
        }
        _ => return None,
    };
    Some((touch?, device))
}

impl State {
    fn begin_life(
        &mut self,
        starter: Option<Starter>,
        x11: Result<&'static str, String>,
        login: &SinceTheLogin,
        settings: &Settings,
    ) -> Result<(), String> {
        if self.server.is_none() {
            self.card.plain = false;
            if let Some(starter) = starter {
                let _ = starter.stop();
            }
            return Ok(());
        }
        let starter = match self.listens_to(starter.as_ref()) {
            Ok(()) => starter,
            Err(error) => {
                self.card.remark(&format!(
                    "cannot hear the starter ({error}); no window manager or emergency terminal can be started"
                ));
                if let Some(starter) = starter {
                    let _ = starter.stop();
                }
                None
            }
        };
        self.life = Some(Life::new(
            starter,
            settings.window_manager.command(),
            settings.emergency_terminal.clone(),
            self.wayland_name.clone(),
            Instant::now(),
        ));
        self.life_tells_control();
        self.listens_to_the_helpers();
        let away = !self.card.seat_active;
        let handle = self.handle.clone();
        let wayland = self.wayland_name.clone();
        let opens = move |program| {
            let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
            let (offer, listener) = x11::opened(program, runtime.as_deref(), &wayland)?;
            wayland::attach_x11(&handle, listener)?;
            Ok(offer)
        };
        self.life_with(|life, _, _| {
            life.shows_x11_apps(settings.x11_apps);
            life.offers_x11(x11, opens);
            life.display_away(away);
            life.shares_looks(PathBuf::from(LOOKS));
        });
        let now = Instant::now();
        let clocks = self.driver.looks_since(login.slept, &mut self.card, now);
        let locked = login.locks(clocks)?;
        self.life_with(|life, server, now| {
            life.begins_with(&settings.lock, locked, server, now);
            life.hears_askers(now);
            life.tick(server, now);
        });
        Ok(())
    }

    fn listens_to(&self, starter: Option<&Starter>) -> Result<(), String> {
        let Some(starter) = starter else {
            return Ok(());
        };
        let said = starter.as_fd().try_clone_to_owned();
        let said = said.map_err(|error| error.to_string())?;
        let hears = |_: Readiness, _: &mut NoIoDrop<OwnedFd>, state: &mut State| {
            state.sleep_follows();
            let mut listening = true;
            state.life_with(|life, server, now| listening = life.heard(server, now));
            state.greeting_with(|greeting, server, now| listening = greeting.heard(server, now));
            Ok(if listening {
                PostAction::Continue
            } else {
                PostAction::Remove
            })
        };
        let source = Generic::new(said, Interest::READ, PollMode::Level);
        let listened = self.handle.insert_source(source, hears);
        listened.map(drop).map_err(|error| error.to_string())
    }

    fn wakes_for(&self, lines: Option<BorrowedFd<'_>>) -> Result<(), String> {
        let lines = lines.ok_or("it has no lines")?.try_clone_to_owned();
        let lines = lines.map_err(|error| error.to_string())?;
        let source = Generic::new(lines, Interest::READ, PollMode::Level);
        let woken = self
            .handle
            .insert_source(source, |_, _, _| Ok(PostAction::Continue));
        woken.map(drop).map_err(|error| error.to_string())
    }

    fn serves_with(&mut self, mut server: Server, settings: &Settings) {
        server.keyboard(settings.keyboard.as_ref());
        server.tablet(settings.tablet.as_ref());
        server.has_the_pulse(self.card.pulse.clone());
        self.card.lock = server.lock_followed();
        self.server = Some(server);
    }

    fn begin_login(
        &mut self,
        server: Server,
        starter: Option<Starter>,
        login: &Login,
        guard: &Path,
    ) -> Result<(), String> {
        self.card.plain = true;
        self.serves_with(server, &login.settings);
        self.listens_to(starter.as_ref())
            .map_err(|error| format!("cannot hear the starter: {error}"))?;
        let Some(server) = self.server.as_mut() else {
            return Err("there is no Wayland server".to_string());
        };
        let greeting = Greeting::new(starter, login, guard, server, Instant::now());
        let greeting = self.greeting.insert(greeting);
        greeting.finds_looks(PathBuf::from(LOOKS));
        let lines = greeting.lines().map(|lines| lines.try_clone_to_owned());
        let lines = lines.transpose().map_err(|error| error.to_string())?;
        self.wakes_for(lines.as_ref().map(AsFd::as_fd))
            .map_err(|error| format!("cannot listen to the login and its guard: {error}"))?;
        self.greeting_with(Greeting::tick);
        Ok(())
    }

    fn greeting_with(&mut self, act: impl FnOnce(&mut Greeting<Starter>, &mut Server, Instant)) {
        let (Some(greeting), Some(server)) = (self.greeting.as_mut(), self.server.as_mut()) else {
            return;
        };
        act(greeting, server, Instant::now());
        let due = greeting.due();
        let end = greeting.has_ended();
        let power = greeting.power_asked();
        let monitors = greeting.monitors_found();
        self.greeting_told();
        self.life_wakes_at(due);
        if let Some(monitors) = monitors {
            self.arranges_as(&monitors);
        }
        if let Some(end) = end {
            self.finish(Reason::Login(end));
        } else if let Some(power) = power {
            self.passes_on(power, Supply::Any, || true);
        }
    }

    fn tells_the_login(&mut self) {
        if let Some(life) = &mut self.life
            && let Some(monitors) = self.card.for_the_login.take()
        {
            life.monitors_stand(monitors);
        }
    }

    fn arranges_as(&mut self, monitors: &Settings) {
        self.driver.names_main(monitors.main_screen.clone());
        self.driver.settings_changed(
            &mut self.card,
            settings::wishes(monitors),
            settings::grace(monitors),
            Instant::now(),
        );
    }

    fn passes_on(&mut self, power: Power, on: Supply, still: impl Fn() -> bool + Send + 'static) {
        let tell = self.powers.clone();
        let asked = power::asks(None, power, on, still, move |answer| {
            let _ = tell.send(answer);
        });
        if let Err(why) = asked {
            self.power_answered(Err(Undone::Refused(why)));
        }
    }

    fn power_answered(&mut self, answer: PowerAnswer) {
        if self.greeting.is_some() {
            self.greeting_with(|greeting, _, _| greeting.power_answered(answer));
            return;
        }
        let trouble = match answer {
            Ok(()) => None,
            Err(Undone::Refused(why) | Undone::Unsure(why)) => Some(why),
        };
        if let Some(why) = trouble.as_ref().filter(|_| trouble != self.power_trouble) {
            let shown = format!("{NOT_DONE}: {why}");
            self.card.remark_shown_as(NOT_DONE, &shown);
        }
        self.power_trouble = trouble;
    }

    fn asks_for_the_supply(&mut self) {
        let tell = self.supplies.clone();
        let asked = power::asks_for_the_supply(None, move |answer| {
            let _ = tell.send(answer);
        });
        if let Err(why) = asked {
            self.hears_the_supply(Err(why));
        }
    }

    fn hears_the_supply(&mut self, answer: Result<Supply, String>) {
        self.in_use
            .is_on_battery(answer.as_ref().is_ok_and(|on| *on == Supply::Battery));
        let known = !std::mem::replace(&mut self.supply_unknown, answer.is_err());
        if let Some(why) = answer.err().filter(|_| known) {
            let shown = format!("{NO_SUPPLY}: {why}");
            self.card.remark_shown_as(NO_SUPPLY, &shown);
        }
    }

    fn greeting_told(&mut self) {
        let Some(greeting) = self.greeting.as_mut() else {
            return;
        };
        let (said, noted) = (greeting.said(), greeting.noted());
        for line in said {
            crate::says::line(&line);
        }
        if let Some(journal) = &self.card.journal {
            for line in noted {
                journal.record("login", &line);
            }
        }
    }

    fn end_login(&mut self) {
        let (Some(greeting), Some(server)) = (self.greeting.as_mut(), self.server.as_mut()) else {
            return;
        };
        let starter = greeting.stop(server);
        let _ = server.flush();
        self.greeting_told();
        self.greeting = None;
        self.stops(starter);
    }

    fn stops(&mut self, starter: Option<Starter>) {
        if let Some(starter) = starter
            && let Err(error) = starter.stop()
        {
            self.card
                .remark(&format!("the starter did not end cleanly: {error}"));
        }
    }

    fn listens_to_the_helpers(&mut self) {
        let lines = self.life.as_ref().and_then(Life::lines);
        if let Err(error) = self.wakes_for(lines) {
            self.card.remark(&format!(
                "cannot listen to the guard of the lock ({error}): a lock program that speaks `guarded 1` answers late, and apps that ask over D-Bus to keep the screens on are heard late"
            ));
        }
    }

    fn x11_followed(&mut self) {
        let waits = self.life.as_ref().and_then(Life::x11_waits);
        let Some(address) = waits else {
            if let Some(token) = self.x11_door.take() {
                self.handle.remove(token);
            }
            return;
        };
        if self.x11_door.is_some() {
            return;
        }
        let listened = address
            .try_clone_to_owned()
            .map_err(|error| error.to_string())
            .and_then(|address| {
                self.handle
                    .insert_source(
                        Generic::new(address, Interest::READ, PollMode::Level),
                        |_, _, state| {
                            state.x11_door = None;
                            state.life_with(|life, _, now| life.x11_asked(now));
                            Ok(PostAction::Remove)
                        },
                    )
                    .map_err(|error| error.to_string())
            });
        match listened {
            Ok(token) => self.x11_door = Some(token),
            Err(error) => {
                if let Some(life) = self.life.as_mut() {
                    life.gives_x11_up(&error);
                }
            }
        }
    }

    fn life_with(&mut self, act: impl FnOnce(&mut Life<Starter>, &mut Server, Instant)) {
        let (Some(life), Some(server)) = (self.life.as_mut(), self.server.as_mut()) else {
            return;
        };
        act(life, server, Instant::now());
        self.life_followed();
    }

    fn life_ticks(&mut self) {
        let (Some(life), Some(server)) = (self.life.as_mut(), self.server.as_mut()) else {
            return;
        };
        life.tick(server, Instant::now());
        self.life_followed();
    }

    fn life_followed(&mut self) {
        self.x11_followed();
        let Some(life) = self.life.as_mut() else {
            return;
        };
        while let Some(ask) = life.asks_elsewhere(Instant::now()) {
            match ask {
                AskOthers::Lock(round) => self.logins.lock_the_others(round),
                AskOthers::Look(round) => self.logins.look(round),
                AskOthers::Again => self.logins.tries_again(),
            }
        }
        let checks = self.control.as_ref().and_then(Control::checks_until);
        let due = [life.due(), life.asks_elsewhere_at(), checks]
            .into_iter()
            .flatten()
            .min();
        self.card.plain = life.expects_a_manager();
        if let Some(server) = self.server.as_mut() {
            server.awaits_a_manager(self.card.plain);
        }
        let told = LifeTold::by(life);
        self.life_told(told);
        self.life_wakes_at(due);
    }

    fn life_wakes_at(&mut self, due: Option<Instant>) {
        let set = self.alarms.rings(Alarm::Programs, due, |state| {
            state.sleep_follows();
            state.life_ticks();
            state.greeting_with(Greeting::tick);
        });
        if let Err(error) = set {
            self.card.remark(&format!(
                "cannot set the clock of the programs Bach starts: {error}"
            ));
        }
    }

    fn life_told(&mut self, told: LifeTold) {
        for line in told.said {
            crate::says::line(&line);
        }
        if let Some(journal) = &self.card.journal {
            for (kind, lines) in [("wm", told.noted), ("lock", told.lock_noted)] {
                for line in lines {
                    journal.record(kind, &line);
                }
            }
        }
    }

    fn end_life(&mut self) {
        let (Some(mut life), Some(server)) = (self.life.take(), self.server.as_mut()) else {
            return;
        };
        let starter = life.stop(server);
        let _ = server.flush();
        self.life_told(LifeTold::by(&mut life));
        self.stops(starter);
    }

    fn finish(&mut self, reason: Reason) {
        self.reason.get_or_insert(reason);
        self.driver.stop();
        self.signal.stop();
    }

    fn input(&mut self, event: InputEvent<LibinputInputBackend>) {
        if !self.card.seat_active {
            return;
        }
        self.sleep_follows();
        let now = Instant::now();
        self.looks_at_the_clocks(now);
        let lit = self.driver.power() == control::Power::On;
        if let Some(by) = stirs(&event) {
            self.stirred(by, now);
        }
        match event {
            InputEvent::Keyboard { event } => {
                let code = event.key_code().raw().saturating_sub(8);
                let pressed = event.state() == KeyState::Pressed;
                let device = event.device().id();
                if !self.power_button(code, pressed, lit, now)
                    && !self.escape(device.clone(), code, pressed)
                {
                    self.hands(&device, event.time(), |server, id| {
                        server.key_from(id, code, pressed)
                    });
                }
            }
            InputEvent::PointerMotion { event } => {
                let moved = wayland::Moved {
                    by: event.delta().into(),
                    raw: event.delta_unaccel().into(),
                    at: event.time(),
                };
                self.hands(&event.device().id(), event.time(), |server, _| {
                    server.pointer_by(moved)
                });
            }
            InputEvent::PointerMotionAbsolute { event } => {
                self.hands(&event.device().id(), event.time(), |server, device| {
                    if let Some((left, top, width, height)) = server.desktop() {
                        let at = event.position_transformed(Size::from((width, height)));
                        let to = (left + at.x, top + at.y);
                        server.pointer_to_from(device, to, event.time());
                    }
                });
            }
            InputEvent::PointerButton { event } => {
                let down = event.state() == ButtonState::Pressed;
                let button = event.button_code();
                self.hands(&event.device().id(), event.time(), |server, id| {
                    server.button(id, button, down);
                });
            }
            InputEvent::PointerAxis { event } => {
                self.hands(&event.device().id(), event.time(), |server, _| {
                    server.scroll(wayland::scrolled(&event));
                });
            }
            InputEvent::GestureSwipeBegin { event } => {
                let (fingers, now) = (event.fingers(), event.time().micros() / 1000);
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.swipe_began(device, fingers, now);
                });
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let by = (event.delta_x(), event.delta_y());
                let now = event.time().micros() / 1000;
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.swipe_moved(device, by, now);
                });
            }
            InputEvent::GestureSwipeEnd { event } => {
                let (cancelled, now) = (event.cancelled(), event.time().micros() / 1000);
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.swipe_ended(device, cancelled, now);
                });
            }
            InputEvent::GesturePinchBegin { event } => {
                let fingers = event.fingers();
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.gesture_began(device, Gesture::Pinch, fingers);
                });
            }
            InputEvent::GesturePinchUpdate { event } => {
                let spread = Spread {
                    by: (event.delta_x(), event.delta_y()),
                    scale: event.scale(),
                    turn: event.rotation(),
                };
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.gesture_moved(device, Gesture::Pinch, spread);
                });
            }
            InputEvent::GesturePinchEnd { event } => {
                let cancelled = event.cancelled();
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.gesture_ended(device, Gesture::Pinch, cancelled);
                });
            }
            InputEvent::GestureHoldBegin { event } => {
                let fingers = event.fingers();
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.gesture_began(device, Gesture::Hold, fingers);
                });
            }
            InputEvent::GestureHoldEnd { event } => {
                let cancelled = event.cancelled();
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.gesture_ended(device, Gesture::Hold, cancelled);
                });
            }
            InputEvent::TabletToolProximity { event } => match event.state() {
                ProximityState::In => self.pen(&event, None),
                ProximityState::Out => {
                    self.hands(&event.device().id(), event.time(), |server, device| {
                        server.pen_left(device);
                    });
                }
            },
            InputEvent::TabletToolAxis { event } => self.pen(&event, None),
            InputEvent::TabletToolTip { event } => {
                self.pen(&event, Some((wayland::TIP, touches(&event))));
            }
            InputEvent::TabletToolButton { event } => {
                self.pen(&event, Some((event.button(), presses(&event))));
            }
            InputEvent::TabletPadButton { event } => {
                let (index, down) = tablet_button(&event);
                self.hands(&event.device().id(), event.time(), |server, device| {
                    server.tablet_button(device, index, down);
                });
            }
            InputEvent::SwitchToggle { event } if event.switch() == Some(Switch::Lid) => {
                self.lid.is(event.state() == SwitchState::On);
            }
            InputEvent::DeviceAdded { device } => {
                if device.switch_has_switch(Switch::Lid) == Ok(true) {
                    self.lid.is_there();
                }
                if device.has_capability(DeviceCapability::TabletTool) {
                    let (about, sides) = (TabletDescriptor::from(&device), device.size());
                    self.hands(&device.id(), InputTime::now(), |server, device| {
                        server.tablet_added(device, &about, sides);
                    });
                }
                self.inputs.added(device);
            }
            InputEvent::DeviceRemoved { device } => {
                if let (Some(id), Some(server)) =
                    (self.inputs.removed(&device), self.server.as_mut())
                {
                    server.device_gone(id);
                }
            }
            _ => {}
        }
    }

    fn pen(
        &mut self,
        event: &impl TabletToolEvent<LibinputInputBackend>,
        pressed: Option<(u32, bool)>,
    ) {
        let Some(stroke) = Stroke::of(event) else {
            return;
        };
        self.hands(
            &event.device().id(),
            event.time(),
            |server, device| match pressed {
                Some((button, down)) => server.pen_pressed(device, stroke, button, down),
                None => server.pen_moved(device, stroke),
            },
        );
    }

    fn hands(&mut self, device: &str, at: InputTime, then: impl FnOnce(&mut Server, DeviceId)) {
        self.heard = true;
        if let (Some(id), Some(server)) = (self.inputs.id(device), self.server.as_mut()) {
            server.felt_at(at, |server| then(server, id));
        }
    }

    fn stirred(&mut self, by: (Touch, Used), now: Instant) {
        self.in_use.touched(by, moment(now));
        if let Some(server) = self.server.as_mut() {
            server.stirred(now);
        }
        self.driver.rouse(&mut self.card, now, STIRRED);
    }

    fn locks_after(&self) -> Option<Duration> {
        self.life.as_ref().and_then(Life::locks_after)
    }

    fn apps_hold_the_lock_off(&self) -> bool {
        self.life.as_ref().is_none_or(Life::apps_hold_the_lock_off)
    }

    fn lock_that_apps_hold_off(&self) -> Option<Duration> {
        self.locks_after().filter(|_| self.apps_hold_the_lock_off())
    }

    fn goes_by_time(&self) -> Option<What> {
        match self.lock_that_apps_hold_off() {
            Some(_) => Some(What::Lock),
            None => self.in_use.screens_go_off_after().map(|_| What::Screens),
        }
    }

    fn says_what_was_held_off(&mut self, now: Instant) {
        let by = self.server.as_ref().and_then(Server::held_since_used_by);
        let Some(by) = by else {
            return;
        };
        let lock = self.lock_that_apps_hold_off();
        let lit = self.card.seat_active && self.driver.power() == control::Power::On;
        if let Some(overdue) = self.in_use.was_due(lock, lit, by, moment(now)) {
            let (recorded, shown) = (overdue.recorded(), overdue.shown());
            self.card.remark_shown_as(&recorded, &shown);
        }
    }

    fn awake(&self, now: Instant) -> Awake {
        if self.locked() {
            return Awake::default();
        }
        let server = self.server.as_ref().filter(|_| self.card.seat_active);
        let held = server.zip(self.goes_by_time());
        let at = moment(now);
        let (ago, by) = self.in_use.last_touch(at);
        Awake {
            unheard: self.life.as_ref().and_then(Life::unheard).cloned(),
            held: held.map(|(server, what)| (what, server.holding(&self.shown_spots()))),
            overdue: self.in_use.overdue(at),
            last_use: Some(LastUse {
                ago,
                by: by.map(|(touch, device)| (*touch, device.name().into_owned())),
            }),
        }
    }

    fn looks_at_the_clocks(&mut self, now: Instant) {
        self.locks_when_unused(now);
        self.says_what_was_held_off(now);
    }

    fn locks_when_unused(&mut self, now: Instant) {
        let at = moment(now);
        let unused = self.in_use.unused(self.apps_hold_the_lock_off(), at);
        let slept = self.in_use.slept(at);
        if let Some(server) = self.server.as_mut().filter(|_| slept) {
            server.screens_out_of_sight();
        }
        let after = self.locks_after();
        if after.is_none_or(|after| unused < after) || self.locked() {
            return;
        }
        let shown = (self.card.seat_active && !slept).then(|| self.shown_spots());
        let mut held = false;
        self.life_with(|life, server, now| {
            held = life.is_unused(unused, shown.as_deref(), server, now);
        });
        if held {
            self.in_use.held_on(moment(now));
        }
    }

    fn dimness(&self, now: Instant) -> u8 {
        let lock = self.locks_after().filter(|_| !self.locked());
        let apps_hold = self.apps_hold_the_lock_off();
        self.in_use.dimness(lock, apps_hold, moment(now))
    }

    fn goes_dark(&mut self, now: Instant, why: &str) -> bool {
        self.life_with(Life::goes_dark);
        self.driver.standby(&mut self.card, now, why)
    }

    fn quiets_the_console_beneath(&mut self) {
        let named = std::env::var_os(OWN_VT);
        match Beneath::found(named.as_deref()) {
            Ok(beneath) => self.beneath = Some(beneath),
            Err(error) => self.card.remark(&format!("{NOT_QUIET} ({error})")),
        }
    }

    fn console_beneath_forgets(&mut self) {
        let forgot = self.beneath.as_mut().map(Beneath::forgets);
        if let Some(Err(error)) = forgot {
            self.beneath = None;
            self.card.remark(&format!("{NOT_QUIET} ({error})"));
        }
    }

    fn idle_check(&mut self, now: Instant) {
        self.looks_at_the_clocks(now);
        let by_bach = self.life.as_ref().is_some_and(Life::holds_the_lock);
        self.in_use.locked(by_bach, self.locked(), moment(now));
        let here = self.card.seat_active;
        let shown = if here { self.shown_spots() } else { Vec::new() };
        let server = self.server.as_mut();
        let held = server.is_some_and(|server| server.idle_check(now, &shown));
        if !here {
            return;
        }
        if held {
            self.in_use.held_on(moment(now));
        }
        let lit = self.driver.power() == control::Power::On;
        if lit && self.in_use.asks_for_the_supply(now) {
            self.asks_for_the_supply();
        }
        if self.in_use.screens_are_due(now) {
            self.goes_dark(now, IDLE);
        }
    }

    fn tells_the_cards_of_the_lock(&mut self) {
        let lock = self.card.lock.number();
        if std::mem::replace(&mut self.lock_told, lock) != lock {
            for beside in &self.card.besides {
                beside.looks();
            }
        }
    }

    fn warns_of_a_bare_monitor(&mut self, now: Instant) {
        let card = &self.card;
        let lock = card.lock.number();
        if lock.is_some() && !card.seat_active {
            return;
        }
        let bare = lock.and_then(|lock| card.besides.iter().find(|beside| !beside.covers(lock)));
        let path = bare.map(|beside| beside.path.display().to_string());
        let Some(warns) = self.bare.is(path.is_some(), now) else {
            return;
        };
        if let Some(path) = path {
            self.card.note(&format!(
                "a monitor on the graphics card at {path} may still show the session at the lock"
            ));
        }
        self.life_with(|life, _, _| life.a_monitor_is_uncovered(warns));
    }

    fn lock_follows(&mut self) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let Some(lock) = server.lock_now().filter(|_| server.lock_waits()) else {
            return;
        };
        let card = &self.card;
        let sure = card.active() && (self.driver.certain() || self.driver.dark_while_asleep());
        let screens = card
            .screens
            .iter()
            .filter(|screen| screen.card == ONLY_CARD)
            .map(|screen| screen.sight);
        if flip::lock_seen(lock, card.gpu.is_some(), sure, &card.leaving, screens)
            && card.besides.iter().all(|beside| beside.covers(lock))
        {
            server.lock_shown();
        }
    }

    fn shown_spots(&self) -> Vec<Spot> {
        if self.driver.power() != control::Power::On {
            return Vec::new();
        }
        let card = &self.card;
        let places: BTreeSet<u64> = card
            .screens
            .iter()
            .filter_map(|screen| {
                let socket = screen.socket();
                match card.copies.get(&socket) {
                    Some(copied) => Some(copied.place.0),
                    None => card.places.get(&socket).copied(),
                }
            })
            .collect();
        card.desk
            .iter()
            .filter(|spot| places.contains(&spot.place.0))
            .copied()
            .collect()
    }

    fn escape(&mut self, device: String, code: u32, pressed: bool) -> bool {
        let Some(action) = self.inputs.escape(device, code, pressed) else {
            return false;
        };
        if !action.works(self.locked(), self.leaves_the_console_keys()) {
            return false;
        }
        match action {
            Action::Quit => self.finish(Reason::Keys),
            Action::SwitchVt(vt) => self.switching.asked(vt),
        }
        true
    }

    fn power_button(&mut self, code: u32, pressed: bool, lit: bool, now: Instant) -> bool {
        let lit = lit && !self.sleeping;
        let press = self.button.key(code, pressed, lit, self.locked(), now);
        let Press::Does(deed) = press else {
            return press == Press::Swallowed;
        };
        self.card.remark(PRESSED);
        match deed {
            Deed::Menu => self.life_with(|life, _, _| life.opens_the_menu()),
            Deed::Power(power) => self.passes_on(power, Supply::Any, || true),
            Deed::Dark => {
                self.goes_dark(now, PRESSED);
            }
        }
        true
    }

    fn leaves_the_console_keys(&self) -> bool {
        let life = self.life.as_ref();
        life.is_none_or(Life::leaves_the_console_keys)
    }

    fn locked(&self) -> bool {
        self.server.as_ref().is_some_and(Server::locked)
    }

    fn settings_read_again(&mut self, taken: Taken) {
        match taken {
            Taken::Accepted { settings, bytes } => {
                if let Some(journal) = &self.card.journal {
                    journal.record("settings", &settings::read_again_told(&settings));
                }
                self.standing.source = Source::File;
                self.standing.trouble = None;
                self.take_settings(&settings, Instant::now());
                if let Some(copies) = &self.copies {
                    copies.accepted(bytes);
                }
            }
            Taken::LockLooks => {
                self.life_with(|life, server, now| life.lock_looks_changed(server, now));
            }
            Taken::Kept { trouble } => {
                if let Some(journal) = &self.card.journal {
                    journal.record("settings", &settings::not_taken_told(trouble));
                }
                self.standing = control::Standing {
                    source: settings::running_after(self.standing.source),
                    trouble: Some(trouble),
                    ..self.standing
                };
            }
        }
    }

    fn take_settings(&mut self, settings: &bach_config::Settings, now: Instant) {
        let (command, terminal) = (
            settings.window_manager.command(),
            settings.emergency_terminal.clone(),
        );
        if let Some(server) = self.server.as_mut() {
            server.keyboard(settings.keyboard.as_ref());
            server.tablet(settings.tablet.as_ref());
        }
        self.life_with(|life, server, now| {
            life.shows_x11_apps(settings.x11_apps);
            life.locks_with(&settings.lock, server, now);
            life.configure(command, terminal, server, now);
        });
        self.driver.give_names(settings.names.clone());
        self.driver.give_profiles(settings::profiles(settings));
        self.driver.names_main(settings.main_screen.clone());
        self.inputs.settings(settings);
        self.card
            .strain
            .keeps(settings.under_load.unwrap_or_default());
        self.in_use.screens_wait(Waits::of(settings), now);
        self.driver
            .keeps_the_panel_lit_when_alone(lit_when_alone(settings));
        self.takes_the_lid_and_the_button(settings);
        self.driver.settings_changed(
            &mut self.card,
            settings::wishes(settings),
            settings::grace(settings),
            now,
        );
    }

    fn read_again_asked(&mut self) -> String {
        if self.standing.safe_mode {
            return control::unclear(control::SAFE_MODE_IGNORES);
        }
        control::reload_answer(self.reread.as_ref().map(|reread| {
            reread
                .as_ref()
                .map(|asking| asking.ask())
                .map_err(String::as_str)
        }))
    }

    fn offer_card_pictures(&mut self) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let by_the_cpu = self
            .card
            .screens
            .iter()
            .any(|screen| !screen.surface.by_the_card());
        let gpu = self.card.gpu.as_mut().filter(|_| !by_the_cpu);
        let mut drawing = gpu.and_then(|gpu| Some((gpu.device_id, &gpu.fd, gpu.gl.as_mut()?)));
        let shaping = drawing.as_mut().map(|(_, _, gl)| gl.drawing.renderer());
        server.can_blur(shaping.is_some_and(|renderer| wayland::Rounds::smears(renderer)));
        let Some((card, fd, gl)) = drawing else {
            server.captures_by_the_card(None);
            if std::mem::take(&mut self.card_pictures) {
                server.no_new_card_pictures();
                self.card.remark(NO_CARD_PICTURES);
            }
            return;
        };
        let now = Instant::now();
        if (gl.offered.is_made() && self.card_pictures) || !gl.offered.due(now) {
            return;
        }
        let formats = gl.drawing.readable();
        let count = formats.len();
        let device = gl.drawing.device().unwrap_or(card);
        let drawable = gl.drawing.formats();
        let captures = wayland::ByTheCard::both(device, |one| drawable.contains(one), &formats);
        match server.takes_card_pictures(wayland::Offer { device, formats }) {
            Ok(()) => {
                server.captures_by_the_card(Some(captures));
                let points = Timelines::of(fd)
                    .filter(|_| gpu::tells_when_read(gl.drawing.renderer()))
                    .map(|card| Box::new(card) as Box<dyn wayland::Timelines>);
                let told = if points.is_some() { POINTS } else { NO_POINTS };
                server.takes_points(points);
                gl.offered.made();
                self.card_pictures = true;
                self.card.remark(&format!(
                    "{CARD_PICTURES} ({count} formats and layouts), {told}"
                ));
            }
            Err(why) => {
                self.card_pictures = false;
                server.captures_by_the_card(None);
                server.no_new_card_pictures();
                if gl.offered.failed(now) {
                    self.card.remark(&format!("{NO_CARD_PICTURES}: {why}"));
                }
            }
        }
    }

    fn answer_card_pictures(&mut self) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let mut gl = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
        server.tries_card_pictures(
            gl.as_mut()
                .map(|gl| (gl.drawing.renderer(), &mut gl.textures)),
        );
        if !server.owes_points() {
            return;
        }
        match gl.map_or(gpu::Drawn::Done, |gl| gpu::read(gl.drawing.renderer())) {
            gpu::Drawn::Done => server.reaches_points(None),
            gpu::Drawn::Fenced(read) => server.reaches_points(Some(read.as_fd())),
            gpu::Drawn::Later => server.misses_points(),
        }
    }

    fn after_dispatch(&mut self) {
        self.tells_the_cards_of_the_lock();
        self.sleep_follows();
        self.ends_a_turn();
        self.console_beneath_forgets();
        self.falls_further();
        self.tells_whether_it_is_locked();
        if let Some(server) = self.server.as_mut() {
            for app in server.farewells() {
                self.card.remark_shown_as(&app.recorded, &app.shown);
            }
        }
    }

    fn takes_the_lid_and_the_button(&mut self, settings: &Settings) {
        self.lid.takes(settings);
        self.button.takes(settings.power_button);
    }

    fn lid_and_button_rest(&mut self) {
        let now = Instant::now();
        self.lid.rests(now);
        self.button.rests(now);
    }

    fn lid_follows(&mut self) {
        let now = Instant::now();
        if let Some(closed) = self.lid.said(now) {
            self.driver.lid(&mut self.card, closed, now);
        }
        let docked = self.driver.docked();
        let asks = [self.lid.asks_logind(docked), self.button.asks_logind()];
        for wishes in asks.into_iter().flatten() {
            if let Err(error) = self.asks_logind(wishes) {
                self.card.remark(&error);
            }
        }
        if self.lid.goes_dark(self.driver.dark_under_the_lid()) {
            self.life_with(Life::goes_dark);
        }
        let here = self.card.seat_active && !self.sleeping;
        let closed = self.driver.lid_is_closed() && here;
        if let Some(on) = self.lid.wants_sleep(closed, docked, now) {
            self.passes_on(Power::Sleep, on, self.lid.still_wants_it());
        }
    }

    fn asks_logind(&self, wishes: Wishes) -> Result<(), String> {
        let (tell, words) = calloop::channel::sync_channel::<lid::Notice>(NOTICES_QUEUED);
        self.handle
            .insert_source(words, |told, (), state| {
                if let Told::Msg(word) = told {
                    state.card.remark_shown_as(&word.recorded(), &word.shown());
                }
            })
            .map_err(|e| {
                format!("cannot hear what logind says about the lid or the power button: {e}")
            })?;
        lid::start(None, wishes, move |notice| tell.send(notice).is_ok())
    }

    fn ends_a_turn(&mut self) {
        self.card.pulse.beat();
        self.lid_follows();
        self.life_with(|life, server, now| life.follow(server, now));
        self.greeting_with(Greeting::follow);
        if let Some(vt) = self.switching.due(self.card.seat_active) {
            self.hides_the_rest(vt);
        }
        self.leaves_when_hidden();
        self.let_go_later();
        self.draws_the_next();
        let pulse = self.card.pulse.clone();
        let flushing = pulse.busy(Doing::Clients);
        self.offer_card_pictures();
        self.answer_card_pictures();
        self.flushes();
        drop(flushing);
        if std::mem::take(&mut self.questions) {
            self.answer_questions();
        }
        self.answer_who_takes_the_lock();
        self.answer_who_locks();
        self.answer_who_checks_the_lock();
        self.look_at_kept_frames();
        self.look_at_captures();
        let now = Instant::now();
        self.screen_tools_ask(now);
        if self.driver.fault().is_some() {
            self.card.holding = flip::Holding::Not;
            self.finish(Reason::Fault);
            return;
        }
        let (holding, next) = flip::before_a_turn(
            self.card.switch_ends(now),
            self.driver.due(now),
            self.card.frames_on_their_way(now),
            self.card.holding,
            now,
        );
        self.card.holding = holding;
        match next {
            flip::Next::Turn => self.turn(),
            flip::Next::WakeAt(until) => self.wake_at(Some(until)),
            flip::Next::Free { released } => {
                if released || self.alarms.at(Alarm::Wake).is_none() {
                    let next = self.driver.wake();
                    self.wake_at(next);
                }
            }
        }
        self.desk_follows();
        if std::mem::take(&mut self.heard) && self.looks_at_the_resting() {
            self.look_at_kept_frames();
            self.look_at_captures();
            self.flushes();
        }
    }

    fn flushes(&mut self) {
        if let Some(server) = self.server.as_mut()
            && let Err(error) = server.flush()
        {
            self.card.note(&error);
        }
    }

    fn draws_the_next(&mut self) {
        for index in 0..self.card.screens.len() {
            let screen = self.card.screens.get_mut(index);
            if screen.is_some_and(|screen| std::mem::take(&mut screen.next_due)) {
                self.render(index);
            }
        }
    }

    fn looks_at_the_resting(&mut self) -> bool {
        let mut looked = false;
        for index in 0..self.card.screens.len() {
            let screen = self.card.screens.get(index);
            if screen.is_some_and(|screen| screen.rest.rests()) {
                self.render(index);
                looked = true;
            }
        }
        looked
    }

    fn looks_again_at(&mut self, at: Instant) {
        if self.alarms.at(Alarm::Look).is_some_and(|soon| soon <= at) {
            return;
        }
        let set = self.alarms.rings(Alarm::Look, Some(at), |state| {
            state.looks_at_the_resting();
        });
        if let Err(error) = set {
            self.card.note(&format!(
                "cannot set the next look at a screen that rests: {error}"
            ));
        }
    }

    fn desk_follows(&mut self) {
        self.server_follows_the_desk();
        if let Some(server) = &self.server {
            self.driver.main_is(server.main_screen());
        }
    }

    fn server_follows_the_desk(&mut self) {
        let numbers = self.driver.numbers();
        if numbers != *self.card.captured.numbers() {
            self.hear_captures(Instant::now());
            self.card.captured.numbered(numbers);
        }
        let lit = self.lit_outputs();
        let heads = self.heads_now(&lit);
        let monitors = self.monitors_now(&lit);
        let changed = (lit != self.card.outputs).then_some(lit);
        let wanted = self.driver.main_wanted();
        let (turned, draws_on) = (self.driver.tablet_turned(), self.driver.draws_on());
        let Some(server) = self.server.as_mut() else {
            return;
        };
        server.draws_on(draws_on);
        server.tablet_turned(turned);
        let mut named = monitors != self.card.monitors;
        if named {
            server.monitors(&monitors.0, &monitors.1);
            self.card.monitors = monitors;
        }
        if wanted != self.card.main_wanted {
            server.wants_main(&wanted);
            self.card.main_wanted = wanted;
            named = true;
        }
        let told = server.heads(heads);
        let spots = self.card.arranged.take();
        if spots.is_none() && changed.is_none() {
            if named {
                server.screens_settled();
            }
            if (told || named)
                && let Err(error) = server.flush()
            {
                self.card.note(&error);
            }
            return;
        }
        server.screens_and_outputs(spots.as_deref(), changed.as_deref());
        if named {
            server.screens_settled();
        }
        if let Err(error) = server.flush() {
            self.card.note(&error);
        }
        if let Some(lit) = changed {
            self.card.outputs = lit;
        }
    }

    fn screen_tools_ask(&mut self, now: Instant) {
        if !self.server.as_ref().is_some_and(Server::screens_waiting) {
            return;
        }
        let heads = self.heads_now(&self.lit_outputs());
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let Some(asked) = server.screens_asked(heads.clone()) else {
            if let Err(error) = server.flush() {
                self.card.note(&error);
            }
            return;
        };
        let mut changes = Vec::new();
        let mut refused = None;
        for ask in &asked.heads {
            let socket = self
                .driver
                .called()
                .iter()
                .find(|(_, called)| called.port == ask.port)
                .map(|(socket, _)| *socket);
            let shown = heads
                .iter()
                .find(|head| head.port == ask.port)
                .and_then(|head| head.shown);
            match (socket, wayland::settings_wished(shown, ask.wish)) {
                (Some(socket), Ok(settings)) => changes.push((socket, settings)),
                (None, _) => refused = Some(format!("{} is not plugged in", ask.port)),
                (_, Err(why)) => refused = Some(why),
            }
        }
        let answer = match refused {
            Some(why) => Err(why),
            None => self
                .driver
                .screen_tool_asks(&mut self.card, now, changes, asked.test),
        };
        if let Err(why) = &answer {
            self.card
                .remark(&format!("a screen tool's change is refused: {why}"));
        }
        asked.answer(answer.is_ok());
        if let Some(server) = self.server.as_mut()
            && let Err(error) = server.flush()
        {
            self.card.note(&error);
        }
    }

    fn heads_now(&self, lit: &[wayland::Lit]) -> Vec<wayland::Head> {
        let card = &self.card;
        self.driver
            .called()
            .iter()
            .map(|(socket, called)| {
                let shown = lit
                    .iter()
                    .find(|lit| lit.port == called.port)
                    .map(|lit| wayland::HeadShown {
                        mode: wayland::HeadMode {
                            width: lit.width,
                            height: lit.height,
                            refresh: lit.refresh,
                        },
                        at: lit.at,
                        scale: lit.scale,
                        turn: lit.turn,
                        flipped: lit.flipped,
                    })
                    .or_else(|| self.mirror_shown(*socket));
                wayland::Head {
                    port: called.port.clone(),
                    called: called.name.clone(),
                    millimetres: called
                        .millimetres
                        .map_or((0, 0), |size| (size.width, size.height)),
                    modes: self
                        .driver
                        .modes_of(*socket)
                        .iter()
                        .map(|mode| wayland::HeadMode {
                            width: i32::try_from(mode.width).unwrap_or(0),
                            height: i32::try_from(mode.height).unwrap_or(0),
                            refresh: i32::try_from(mode.refresh_mhz).unwrap_or(0),
                        })
                        .collect(),
                    shown,
                }
            })
            .filter(|_| card.gpu.is_some())
            .collect()
    }

    fn mirror_shown(&self, socket: Socket) -> Option<wayland::HeadShown> {
        let card = &self.card;
        let copied = card.copies.get(&socket)?;
        let screen = card
            .screens
            .iter()
            .find(|screen| screen.socket() == socket)?;
        let spot = card.desk.iter().find(|spot| spot.place == copied.place)?;
        Some(wayland::HeadShown {
            mode: wayland::HeadMode {
                width: screen.width,
                height: screen.height,
                refresh: screen.refresh,
            },
            at: spot.at,
            scale: UNSCALED,
            turn: card.turns.get(&socket).copied().unwrap_or_default(),
            flipped: card.flips.contains(&socket),
        })
    }

    fn monitors_now(&self, lit: &[wayland::Lit]) -> (Vec<wayland::Monitor>, Vec<u64>) {
        let monitors = self
            .driver
            .named_places()
            .into_iter()
            .map(|(place, own, given)| wayland::Monitor {
                place: place.0,
                own,
                given,
            })
            .collect();
        let lit: Vec<u64> = lit.iter().map(|lit| lit.place).collect();
        (monitors, unlit(&self.card.desk, &lit, &self.driver.held()))
    }

    fn lit_outputs(&self) -> Vec<wayland::Lit> {
        let card = &self.card;
        let called = self.driver.called();
        let looks = self.driver.looks();
        card.desk
            .iter()
            .filter_map(|spot| {
                let socket = card
                    .places
                    .iter()
                    .find(|(socket, place)| {
                        **place == spot.place.0 && !card.copies.contains_key(socket)
                    })
                    .map(|(socket, _)| *socket)?;
                let screen = card
                    .screens
                    .iter()
                    .find(|screen| screen.socket() == socket)?;
                let (_, named) = called.iter().find(|(called, _)| *called == socket)?;
                let scale = looks
                    .iter()
                    .find(|(place, _)| *place == spot.place)
                    .map_or(UNSCALED, |(_, look)| look.scale.in_120ths());
                Some(wayland::Lit {
                    place: spot.place.0,
                    port: named.port.clone(),
                    called: named.name.clone(),
                    millimetres: named
                        .millimetres
                        .map_or((0, 0), |size| (size.width, size.height)),
                    width: screen.width,
                    height: screen.height,
                    refresh: screen.refresh,
                    at: spot.at,
                    size: spot.size,
                    scale,
                    turn: card.turns.get(&socket).copied().unwrap_or_default(),
                    flipped: card.flips.contains(&socket),
                })
            })
            .collect()
    }

    fn turn(&mut self) {
        let pulse = self.card.pulse.clone();
        let _busy = pulse.busy(Doing::Turning);
        let mut next = self.driver.turn(&mut self.card);
        self.tells_the_login();
        if let Some(why) = self.card.gpu_given_up.take() {
            let now = Instant::now();
            self.cpu_screens_instead(now, &why);
            next = Some(now);
        }
        self.wake_at(next);
        if let Some(until) = self.card.switch_ends(Instant::now()) {
            self.card.holding = flip::Holding::ForASwitch(until);
        }
        self.look_at_kept_frames();
        if self.driver.fault().is_some() {
            self.finish(Reason::Fault);
        }
    }

    fn wake_at(&mut self, at: Option<Instant>) {
        if let Err(error) = self.alarms.rings(Alarm::Wake, at, |_| ()) {
            self.card
                .note(&format!("cannot set the next wake-up: {error}"));
        }
    }

    fn hides_the_rest(&mut self, vt: i32) {
        if self.leaving.is_some() {
            return;
        }
        if self.card.lock.number().is_none() {
            for beside in &mut self.card.besides {
                beside.hides(true);
            }
        }
        self.leaving = Some((vt, Instant::now() + HIDDEN_WITHIN));
    }

    fn leaves_when_hidden(&mut self) {
        let Some((vt, until)) = self.leaving else {
            return;
        };
        let cover = self.card.lock.number().unwrap_or(showing::AWAY);
        let mut besides = self.card.besides.iter();
        let waits = Instant::now() < until && !besides.all(|beside| beside.covers(cover));
        if waits && self.give_back_at(until) {
            return;
        }
        self.leaving = None;
        self.switch_to(vt);
    }

    fn shows_the_rest(&mut self) {
        for beside in &mut self.card.besides {
            beside.hides(false);
            let on = |screen: &&mut Screen| screen.card == beside.id;
            for screen in self.card.screens.iter_mut().filter(on) {
                screen.drawn = None;
                screen.rest.forget();
                screen.surface.forgets();
            }
        }
    }

    fn switch_to(&mut self, vt: i32) {
        self.hands_go();
        let pulse = self.card.pulse.clone();
        let to_the_seat = pulse.busy(Doing::Seat);
        let asked = self.session.change_vt(vt);
        drop(to_the_seat);
        match asked {
            Ok(()) => {
                let until = self.switching.sent(vt, Instant::now());
                if !self.give_back_at(until) {
                    self.switching.paused();
                    self.keyboards_back("");
                }
            }
            Err(error) => {
                self.card
                    .note(&format!("cannot switch to VT {vt}: {error}"));
                self.keyboards_back("");
            }
        }
    }

    fn give_back_at(&mut self, at: Instant) -> bool {
        let set = self
            .alarms
            .rings(Alarm::GiveBack, Some(at), State::give_back_due);
        if let Err(error) = &set {
            self.card
                .note(&format!("cannot wait for the console switch: {error}"));
        }
        set.is_ok()
    }

    fn give_back_due(&mut self) {
        if !self.card.seat_active {
            return;
        }
        if let Some(vt) = self.switching.overdue(Instant::now()) {
            self.keyboards_back(&format!("the seat did not switch to VT {vt}; "));
        } else if self.switching.owes_back() {
            self.keyboards_back("");
        }
    }

    fn keyboards_back(&mut self, why: &str) {
        self.shows_the_rest();
        if self.hands_back() {
            if self.switching.owes_back() || !why.is_empty() {
                self.card.note(&format!("{why}the keyboards are back"));
            }
            self.switching.back_given();
            return;
        }
        let gave_up = match self.switching.back_failed(Instant::now()) {
            Back::Again(at) => !self.give_back_at(at),
            Back::GiveUp => true,
        };
        if gave_up {
            self.switching.back_given();
            self.card.note(
                "cannot take the keyboards back; they wait until the seat gives the display again",
            );
        }
    }

    fn hands_go(&mut self) {
        if let Some(server) = self.server.as_mut() {
            server.hands_away();
        }
        let pulse = self.card.pulse.clone();
        let suspending = pulse.busy(Doing::Keyboards);
        self.inputs.go();
        drop(suspending);
        self.let_go_held();
    }

    fn let_go_later(&mut self) {
        if self.alarms.at(Alarm::LettingGo).is_some() {
            return;
        }
        let Some(at) = self.inputs.held_until() else {
            return;
        };
        let set = self.alarms.rings(Alarm::LettingGo, Some(at), |state| {
            if state.inputs.held_long_enough(Instant::now()) {
                state.let_go_held();
            } else {
                state.let_go_later();
            }
        });
        if let Err(error) = set {
            self.card
                .note(&format!("cannot wait to let go of the keyboards: {error}"));
            self.let_go_held();
        }
    }

    fn let_go_held(&mut self) {
        self.alarms.silences(Alarm::LettingGo);
        let pulse = self.card.pulse.clone();
        let _releasing = pulse.busy(Doing::Keyboards);
        self.inputs.let_go(&mut self.session);
    }

    fn hands_back(&mut self) -> bool {
        let pulse = self.card.pulse.clone();
        let resuming = pulse.busy(Doing::Keyboards);
        let resumed = self.inputs.come_back();
        drop(resuming);
        if !resumed {
            self.card.note("cannot resume the keyboards");
        }
        resumed
    }

    fn pause(&mut self) {
        self.sleep_follows();
        let dark = self.driver.sleeps_dark();
        let waits = self.waits_for_the_lock();
        if self
            .falls
            .as_ref()
            .is_some_and(|falls| falls.overtaken(dark, waits))
        {
            self.life_with(|life, _, now| life.sleep_bared(now));
        }
        self.given_away
            .happens(self.shows_the_session(), Instant::now());
        self.card.seat_active = false;
        for beside in &self.card.besides {
            beside.holds(false);
        }
        self.life_with(|life, _, _| life.display_away(true));
        if let Some(server) = self.server.as_mut() {
            server.screens_out_of_sight();
        }
        self.leaving = None;
        self.switching.paused();
        self.alarms.silences(Alarm::GiveBack);
        self.hands_go();
        let pulse = self.card.pulse.clone();
        if let Some(gpu) = &mut self.card.gpu {
            let _busy = pulse.busy(Doing::LettingGo);
            gpu.drm.pause();
        }
        self.card.screens.clear();
        self.card.leaving.clear();
        self.card.resetting.clear();
        self.card.dark_after_change.clear();
        self.card.frames.all_switched_off();
        self.driver.paused(&mut self.card, Instant::now());
    }

    fn resume(&mut self) {
        if self.driver.resumed(&mut self.card, Instant::now()) {
            self.regain();
        }
    }

    fn regain(&mut self) {
        self.sleep_follows();
        let now = Instant::now();
        self.looks_at_the_clocks(now);
        self.in_use.screens_begin_anew(now);
        if let Some(server) = self.server.as_mut() {
            server.stirred(now);
        }
        self.lid_and_button_rest();
        let _ = self.hands_back();
        self.card.seat_active = true;
        for device in std::mem::take(&mut self.unusable) {
            self.looks.word(device, now);
        }
        for beside in &self.card.besides {
            beside.holds(true);
        }
        self.life_with(Life::display_back);
        if self.card.gpu.is_none() {
            self.take_a_card();
        }
        self.cards_follow();
    }

    fn take_a_card(&mut self) -> bool {
        let seat = self.session.seat();
        let primary = udev::primary_gpu(&seat).ok().flatten();
        let eligible = udev::all_gpus(&seat).unwrap_or_default();
        let candidates =
            self.inventory
                .candidates(Path::new(DRM_CLASS), primary.as_deref(), &eligible);
        let mut shown = false;
        let taken = first_opened(&candidates, |path| {
            let beside = self
                .card
                .besides
                .iter_mut()
                .find(|beside| beside.path == path);
            if let Some(beside) = beside {
                if !shown && !beside.is_silent() {
                    beside.ends();
                    shown = true;
                }
                return false;
            }
            !shown && self.card_added(path)
        });
        taken || shown
    }

    fn device_added(&mut self, device: Dev, path: &Path) {
        if !udev::all_gpus(self.session.seat()).is_ok_and(|gpus| gpus.iter().any(|gpu| gpu == path))
        {
            return;
        }
        self.inventory.added(device, path);
        if self.card.gpu.is_none() {
            self.take_a_card();
        }
        self.hears_of_a_plug_beside(device);
    }

    fn device_removed(&mut self, device: Dev) {
        self.inventory.removed(device);
        if self.card.drives(device) {
            self.card_removed();
        }
        self.card_beside_removed(device);
        if self.card.gpu.is_none() {
            self.take_a_card();
        }
    }

    fn card_added(&mut self, path: &Path) -> bool {
        let opened = open_gpu(
            &self.handle,
            &mut self.session,
            path,
            self.card.tell.clone(),
            &self.card.pulse,
        );
        match opened {
            Ok(gpu) => {
                self.card
                    .remark(&format!("driving the graphics card at {}", path.display()));
                if let Some(server) = self.server.as_mut() {
                    let card = Timelines::of(&gpu.fd);
                    server
                        .meets_card(card.map(|card| Box::new(card) as Box<dyn wayland::Timelines>));
                }
                self.card.gpu = Some(gpu);
                self.card.choose_drawing();
                self.card_replaced();
                true
            }
            Err(error) => {
                self.card.remark(&format!(
                    "{error}; going on without it until another card appears or the seat comes back"
                ));
                false
            }
        }
    }

    fn card_removed(&mut self) {
        let Some(gpu) = self.card.gpu.take() else {
            return;
        };
        gpu.retired.store(true, Ordering::Release);
        self.handle.remove(gpu.events);
        let path = gpu.path;
        drop(gpu.scans);
        drop(gpu.drm);
        drop(gpu.fd);
        self.card.screens.clear();
        self.card.leaving.clear();
        self.card.resetting.clear();
        self.card.dark_after_change.clear();
        drop(gpu.gl);
        let pulse = self.card.pulse.clone();
        let _busy = pulse.busy(Doing::Seat);
        if let Err(error) = self.session.close(gpu.opened) {
            self.card.remark(&format!(
                "the seat would not take back {}: {error}",
                path.display()
            ));
        }
        self.card.remark(&format!(
            "the graphics card at {} is gone; going on without screens",
            path.display()
        ));
        self.card_replaced();
    }

    fn card_replaced(&mut self) {
        self.card.strain.starts_over();
        self.card.screens.clear();
        self.card.leaving.clear();
        self.card.resetting.clear();
        self.card.dark_after_change.clear();
        self.card.frames = Frames::default();
        let now = Instant::now();
        self.driver.card_replaced(&mut self.card, ONLY_CARD, now);
        self.hears_of_a_plug();
        let besides: Vec<CardId> = self.card.besides.iter().map(|beside| beside.id).collect();
        for id in besides {
            self.taken_anew(id);
        }
    }

    fn taken_anew(&mut self, id: CardId) {
        self.card.goes_dark(id);
        let now = Instant::now();
        self.driver.card_replaced(&mut self.card, id, now);
        self.driver.hotplug(id, now);
    }

    fn hears_of_a_plug_beside(&mut self, device: Dev) {
        self.unusable.remove(&device);
        let now = Instant::now();
        let mut besides = self.card.besides.iter();
        match besides.find(|beside| beside.device == device && !beside.is_ending()) {
            Some(beside) => {
                self.driver.hotplug(beside.id, now);
                self.lid.waits_for_a_monitor(now);
            }
            None => self.looks.word(device, now),
        }
        self.cards_follow();
    }

    fn scanned(&mut self, answer: Answer<DrmMode>) {
        if answer.probed_all && answer.picture.is_ok() {
            let mut besides = self.card.besides.iter_mut();
            if let Some(beside) = besides.find(|beside| beside.id == answer.card) {
                beside.looked = true;
            }
        }
        self.driver.scanned(&mut self.card, answer, Instant::now());
    }

    fn looks_at_every_card(&mut self) {
        let now = Instant::now();
        for device in self.inventory.known.keys() {
            self.looks.word(*device, now);
        }
        self.cards_follow();
    }

    fn cards_follow(&mut self) {
        let Some(driven) = self.card.gpu.as_ref().map(|gpu| gpu.path.clone()) else {
            return;
        };
        if self.standing.safe_mode || self.server.is_none() || !self.card.seat_active {
            return;
        }
        let class = Path::new(DRM_CLASS);
        let now = Instant::now();
        let card = &mut self.card;
        for beside in &mut card.besides {
            if !beside.looked || beside.is_ending() {
                continue;
            }
            let lit = card.screens.iter().any(|screen| screen.card == beside.id);
            let monitor = lit || hangs_on(class, &beside.path).monitor;
            self.looks.finds(beside.device, monitor, now);
            if !monitor {
                beside.ends();
            }
        }
        let Ok(eligible) = udev::all_gpus(self.session.seat()) else {
            return;
        };
        let others = self.inventory.beside(class, &eligible);
        self.looks.keeps(&others);
        for (device, path) in others {
            if path == driven || self.unusable.contains(&device) {
                self.looks.opens(device);
                continue;
            }
            let monitor = hangs_on(class, &path).monitor;
            if has_unknown_sockets(class, &path) {
                self.looks.unknown(device, now);
            }
            let mut besides = self.card.besides.iter();
            let used = besides.any(|beside| beside.device == device || beside.path == path);
            if !used && (monitor || self.looks.is_due(device, now)) {
                self.looks.opens(device);
                self.card_beside(device, path);
            }
        }
    }

    fn card_beside(&mut self, device: Dev, path: PathBuf) {
        let free = (2..2 + CARDS_BESIDE)
            .map(CardId)
            .find(|id| self.card.beside(*id).is_none());
        let Some(id) = free else {
            self.unusable.insert(device);
            self.card.remark(&format!(
                "{} is left alone: Bach drives at most {} graphics cards",
                path.display(),
                CARDS_BESIDE + 1
            ));
            return;
        };
        let facts = Arc::new(Facts::beside(self.card.lock.clone()));
        let node = beside::render_node(Path::new(DRM_CLASS), &path);
        match beside::start(id, node, Arc::clone(&facts), self.cards.clone()) {
            Ok(words) => self
                .card
                .besides
                .push(Beside::new(id, (device, path), words, facts)),
            Err(error) => {
                self.unusable.insert(device);
                self.card.remark(&error);
            }
        }
    }

    fn card_beside_opened(&mut self, id: CardId) -> Result<(), String> {
        let card = &mut self.card;
        let lends = card.lends();
        let Some(beside) = card.besides.iter_mut().find(|beside| beside.id == id) else {
            return Ok(());
        };
        if beside.is_ending() {
            return Ok(());
        }
        let asking = card.pulse.busy(Doing::Seat);
        let seat = self
            .session
            .open(
                &beside.path,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
            )
            .map_err(|e| format!("cannot open it: {e}"))?;
        drop(asking);
        let retired = Arc::new(AtomicBool::new(false));
        let begun = beside::of_the_seat(&seat).and_then(|fd| {
            let name = bus(Path::new(DRM_CLASS), &beside.path);
            let scans = scan::start(fd.clone(), name, card.tell.clone(), Arc::clone(&retired))?;
            Ok((fd, scans))
        });
        let (fd, scans) = match begun {
            Ok(begun) => begun,
            Err(why) => {
                let _ = self.session.close(seat);
                return Err(why);
            }
        };
        beside.lends(lends);
        beside.begins(
            beside::Opened {
                seat,
                scans,
                retired,
            },
            fd,
        )?;
        let path = beside.path.display().to_string();
        card.remark(&format!("showing on the graphics card at {path} as well"));
        self.driver.opens(
            id,
            Config {
                command_timeout: OTHER_CARD_TIMEOUT,
                scan_timeout: SCAN_TIMEOUT,
                ..Config::default()
            },
            Instant::now(),
        );
        self.taken_anew(id);
        Ok(())
    }

    fn card_beside_removed(&mut self, device: Dev) {
        self.unusable.remove(&device);
        self.looks.forgets(device);
        let gone = self
            .card
            .besides
            .iter_mut()
            .find(|beside| beside.device == device);
        if let Some(beside) = gone {
            beside.is_gone();
            let id = beside.id;
            self.taken_anew(id);
            self.lock_follows();
        }
    }

    fn card_beside_given_up(&mut self, id: CardId, why: &str) {
        let mut besides = self.card.besides.iter_mut();
        let Some(beside) = besides.find(|beside| beside.id == id) else {
            return;
        };
        self.unusable.insert(beside.device);
        beside.ends();
        let path = beside.path.display().to_string();
        self.card
            .note(&format!("the graphics card at {path} is not used: {why}"));
    }

    fn card_beside_ended(&mut self, id: CardId, why: Option<String>) {
        if let Some(why) = why {
            self.card_beside_given_up(id, &why);
        }
        let Some(index) = self.card.besides.iter().position(|beside| beside.id == id) else {
            return;
        };
        let beside = self.card.besides.swap_remove(index);
        let path = beside.path.display();
        self.card
            .remark(&format!("nothing is shown on the graphics card at {path}"));
        if let Some(opened) = beside.opened {
            opened.retired.store(true, Ordering::Release);
            drop(opened.scans);
            let pulse = self.card.pulse.clone();
            let _busy = pulse.busy(Doing::Seat);
            if let Err(error) = self.session.close(opened.seat) {
                self.card
                    .remark(&format!("the seat would not take back {path}: {error}"));
            }
        }
        self.taken_anew(id);
        if self.card.gpu.is_none() {
            self.take_a_card();
        }
        self.cards_follow();
        self.lock_follows();
    }

    fn hears_a_card(&mut self, id: CardId, news: News) {
        self.sleep_follows();
        match news {
            News::Awake => {
                if let Err(why) = self.card_beside_opened(id) {
                    self.card_beside_given_up(id, &why);
                }
            }
            News::Ended(why) => self.card_beside_ended(id, why),
            News::Said(said) => self.card_said(id, said),
        }
    }

    fn card_said(&mut self, id: CardId, said: Said) {
        let now = Instant::now();
        let on = |crtc: CrtcId| {
            move |screen: &Screen| screen.card == id && u32::from(screen.crtc) == crtc.0
        };
        match said {
            Said::Answered(done) => self.card_answered(id, done),
            Said::Shown {
                crtc, frame: None, ..
            } => {
                if let Some(screen) = self.card.screens.iter_mut().find(|screen| on(crtc)(screen)) {
                    screen.rest.forget();
                }
            }
            Said::Shown {
                crtc,
                frame,
                at,
                sequence,
            } => {
                let shown = |screen: &Screen| on(crtc)(screen) && screen.sent == frame;
                if let Some(index) = self.card.screens.iter().position(shown) {
                    if let Some(screen) = self.card.screens.get_mut(index) {
                        screen.sent = None;
                        if let Some(at) = at {
                            screen.stages.is_heard(at, monotonic());
                        }
                    }
                    self.card.seen(index, sequence, at);
                    self.tells_presented();
                    self.lock_follows();
                    self.hand_over_drawn(Instant::now());
                    if let Some(screen) = self.card.screens.get_mut(index) {
                        screen.next_due = true;
                    }
                }
            }
            Said::Unshown { crtc, frame, why } => {
                let unshown = |screen: &Screen| on(crtc)(screen) && screen.sent == Some(frame);
                if let Some(index) = self.card.screens.iter().position(unshown) {
                    let fetched = self
                        .card
                        .screens
                        .get(index)
                        .is_some_and(|screen| matches!(screen.surface, Buffers::Fetched(_)));
                    if let Some(screen) = self.card.screens.get_mut(index) {
                        screen.sent = None;
                        screen.awaited = None;
                        screen.drawn = None;
                        screen.pacer.not_taken();
                        screen.surface.forgets();
                    }
                    match why {
                        Some(why) if fetched => self.carries_instead(id, &why),
                        Some(why) => {
                            self.frame_failed(index, format!("cannot show a frame: {why}"));
                        }
                        None => self.frame_busy(index),
                    }
                }
            }
            Said::Back { crtc, load, handed } => {
                if let Some(screen) = self.card.screens.iter_mut().find(|screen| on(crtc)(screen)) {
                    let fetched = handed.is_some();
                    if let Some(handed) = handed {
                        let refresh = resting::one_refresh(screen.refresh);
                        screen.stages.is_carried(handed, refresh);
                    }
                    screen.surface.back(load, fetched);
                }
            }
            Said::Covered(lock) => {
                if let Some(beside) = self.card.besides.iter_mut().find(|beside| beside.id == id) {
                    beside.covered = Some(lock);
                }
                self.lock_follows();
            }
            Said::Lost { crtc, why } => {
                self.card.screens.retain(|screen| !on(crtc)(screen));
                self.card.note(&format!(
                    "a screen of another graphics card is set up again: {why}"
                ));
                self.driver.lost(id, crtc, now);
            }
            Said::Bare { crtc: _, why } => self.card.note(&format!(
                "a monitor may still show the session at the lock: {why}"
            )),
        }
    }

    fn carries_instead(&mut self, id: CardId, why: &str) {
        let mut besides = self.card.besides.iter();
        if let Some(beside) = besides.find(|beside| beside.id == id) {
            beside.lends(false);
            let path = beside.path.display().to_string();
            self.card.note(&format!(
                "the processor carries the pictures for the graphics card at {path} from now on: {why}"
            ));
        }
        self.taken_anew(id);
    }

    fn card_answered(&mut self, id: CardId, done: Result<(), Unlit>) {
        let Some(beside) = self.card.besides.iter_mut().find(|beside| beside.id == id) else {
            return;
        };
        match beside.answered() {
            beside::Heard::Nothing => {}
            beside::Heard::Anew => {
                let path = beside.path.display().to_string();
                self.card
                    .remark(&format!("the graphics card at {path} answers again"));
                self.taken_anew(id);
                if self.card.gpu.is_none() {
                    self.take_a_card();
                }
            }
            beside::Heard::Done(lights) => {
                let fetches = beside.fetches();
                let Some(lights) = lights.filter(|_| done.is_ok()) else {
                    self.driver.answered(&mut self.card, id, done);
                    return;
                };
                let done = self.card.lights_beside(id, lights);
                let why = match &done {
                    Err(Unlit::Refused(why) | Unlit::Failed(why)) if fetches => Some(why.clone()),
                    _ => None,
                };
                self.driver.answered(&mut self.card, id, done);
                if let Some(why) = why {
                    self.carries_instead(id, &why);
                }
            }
        }
    }

    fn hears_the_answers(&mut self) {
        for (id, done) in std::mem::take(&mut self.card.answers) {
            self.driver.answered(&mut self.card, id, done);
        }
    }

    fn looks_after_the_cards(&mut self, now: Instant) {
        self.hears_the_answers();
        let silent: Vec<(CardId, String)> = self
            .card
            .besides
            .iter_mut()
            .filter_map(|beside| {
                beside
                    .falls_silent(now)
                    .then(|| (beside.id, beside.path.display().to_string()))
            })
            .collect();
        let any_silent = !silent.is_empty();
        for (id, path) in silent {
            self.card.note(&format!(
                "the graphics card at {path} does not answer for {} seconds; its monitors count as gone",
                beside::PATIENCE.as_secs()
            ));
            self.taken_anew(id);
        }
        if any_silent && self.card.gpu.is_none() {
            self.take_a_card();
        }
    }

    fn hears_of_a_plug(&mut self) {
        let now = Instant::now();
        self.driver.hotplug(ONLY_CARD, now);
        self.lid.waits_for_a_monitor(now);
    }

    fn heard(&mut self, notice: Notice) {
        self.sleep_follows();
        let now = Instant::now();
        match notice {
            Notice::Listening => {
                self.card
                    .remark("listening to logind for sleep and wake-up");
            }
            Notice::Protected => self.life_with(|life, _, _| life.sleeps_wait(true)),
            Notice::Sleeping(lock) => self.goes_to_sleep(lock, now),
            Notice::Woke => {
                self.hears_of_a_wake_up(Driver::woke, now);
                if self.sleeping {
                    let _ = self.driver.found_a_sleep();
                    self.wakes(Life::woke);
                }
                self.sleep_follows();
            }
            Notice::Unprotected(why) => {
                self.life_with(|life, _, _| life.sleeps_wait(false));
                self.card.remark(&format!(
                    "{why}; the screens may still be lit when the machine goes to sleep"
                ));
            }
            Notice::Deaf(why) => self.logind_is_lost(&format!(
                "cannot hear logind, so a sleep goes unnoticed: {why}"
            )),
        }
    }

    fn logind_is_lost(&mut self, why: &str) {
        self.life_with(|life, _, _| life.sleeps_wait(false));
        self.card.remark(why);
        self.hears_of_a_wake_up(Driver::deaf, Instant::now());
        if self.sleeping {
            self.wakes(Life::woke);
        }
    }

    fn login_said(&mut self, word: logins::Notice) {
        self.sleep_follows();
        match word {
            logins::Notice::Lock => self.life_with(Life::logind_locks),
            logins::Notice::Unlock => self.life_with(Life::logind_unlocks),
            logins::Notice::Open { round, open } => {
                self.life_with(|life, _, _| life.open_elsewhere(round, open));
            }
            logins::Notice::Failed(why) => {
                self.life_with(|life, _, now| life.failed_elsewhere(now));
                if let Some(why) = why {
                    self.card.remark(&format!("{why}; Bach asks again"));
                }
            }
            logins::Notice::Mute(why) => self.card.remark(&format!(
                "cannot tell logind whether the session is locked, nor hear its word to lock: {why}"
            )),
        }
    }

    fn tells_whether_it_is_locked(&mut self) {
        let locked = self.locked();
        if self.told_locked.replace(locked) != Some(locked) {
            self.logins.locked(locked);
            if let Err(error) = self.memory_files.none_while(locked) {
                self.card.remark(&error);
            }
        }
        if locked {
            self.in_use.forgets_what_was_due();
        }
    }

    fn goes_to_sleep(&mut self, lock: Option<OwnedFd>, now: Instant) {
        hears_a_notice(&mut self.falls, &mut self.card.sleep_lock, lock, now);
        self.sleeping = true;
        self.life_with(Life::goes_to_sleep);
        self.greeting_with(Greeting::sleeps);
        self.heard = true;
    }

    fn sleep_follows(&mut self) {
        let dark = self.driver.sleeps_dark();
        let now = Instant::now();
        let clocks = self.driver.watch(&mut self.card, now);
        let found = self.driver.found_a_sleep();
        let given_away = self.given_away.was_for_a_sleep(found, clocks, now);
        let bared = given_away || (found && self.shows_the_session());
        let overtaken = self.sleep_overtakes(dark);
        if self.sleeping {
            if found || (self.falls.is_none() && !self.driver.is_asleep()) {
                self.wakes(Life::woke);
            }
        } else if found {
            self.wakes(Life::slept);
        }
        if bared || overtaken {
            self.life_with(|life, _, now| life.sleep_bared(now));
        }
    }

    fn hears_of_a_wake_up(
        &mut self,
        hears: fn(&mut Driver<Card>, &mut Card, Instant),
        now: Instant,
    ) {
        let dark = self.driver.sleeps_dark();
        hears(&mut self.driver, &mut self.card, now);
        if self.sleep_overtakes(dark) {
            self.life_with(|life, _, now| life.sleep_bared(now));
        }
    }

    fn sleep_overtakes(&mut self, dark: bool) -> bool {
        let slept = self.driver.has_slept();
        let waits = self.waits_for_the_lock();
        let Some(falls) = self.falls.as_ref().filter(|_| slept) else {
            return false;
        };
        let overtaken = falls.overtaken(dark, waits);
        self.fell();
        overtaken
    }

    fn shows_the_session(&self) -> bool {
        let covered = self
            .server
            .as_ref()
            .is_some_and(|server| server.lock_shown_since().is_some());
        !covered && self.card.active() && !self.card.screens.is_empty()
    }

    fn waits_for_the_lock(&self) -> bool {
        let unshown = match (self.life.as_ref(), self.server.as_ref()) {
            (Some(life), Some(server)) => life.waits_for_its_lock(server),
            _ => false,
        };
        unshown && self.card.active()
    }

    fn wakes(&mut self, hears: fn(&mut Life<Starter>, &mut Server, Instant)) {
        if std::mem::take(&mut self.sleeping) {
            self.fell();
        }
        self.lid_and_button_rest();
        self.life_with(hears);
        self.greeting_with(Greeting::woke);
        self.looks_at_every_card();
        self.heard = true;
    }

    fn fell(&mut self) {
        self.falls = None;
        self.alarms.silences(Alarm::Falls);
        self.card.let_sleep();
    }

    fn falls_further(&mut self) {
        self.lock_follows();
        loop {
            let waits = self.waits_for_the_lock();
            let Some(falls) = self.falls.as_mut() else {
                return;
            };
            match falls.next(self.driver.sleeps_dark(), waits, Instant::now()) {
                Step::WaitUntil(at) => return self.falls_on_at(at),
                Step::SwitchOff => {
                    self.driver.sleeping(&mut self.card, Instant::now());
                    self.fell();
                }
                Step::SwitchOffAndStay => {
                    self.driver.falls_asleep(&mut self.card, Instant::now());
                }
                Step::TryAgain => self.driver.darkens_again(&mut self.card),
                Step::LetGo { bared } => {
                    if bared {
                        self.life_with(|life, _, now| life.sleep_bared(now));
                    }
                    self.fell();
                }
            }
        }
    }

    fn falls_on_at(&mut self, at: Instant) {
        if let Err(error) = self.alarms.rings(Alarm::Falls, Some(at), |_| ()) {
            self.card
                .note(&format!("cannot wait before the sleep: {error}"));
            self.driver.sleeping(&mut self.card, Instant::now());
            if self.waits_for_the_lock() && !self.driver.sleeps_dark() {
                self.life_with(|life, _, now| life.sleep_bared(now));
            }
            self.fell();
        }
    }

    fn vblank(&mut self, crtc: crtc::Handle, sequence: Option<u32>, at: Option<Duration>) {
        self.sleep_follows();
        let left_out = self.card.strain.left_out();
        if let Some(index) = self.card.complete(crtc, sequence, at) {
            self.heard |= left_out != self.card.strain.left_out();
            self.tells_presented();
            self.lock_follows();
            self.render(index);
        } else {
            self.hears_the_answers();
        }
    }

    fn tells_presented(&mut self) {
        let arrived = std::mem::take(&mut self.card.arrived);
        if let Some(server) = self.server.as_mut() {
            for (awaited, arrival) in arrived {
                server.presented(awaited, arrival);
            }
        }
    }

    fn render_idle(&mut self) {
        let now = Instant::now();
        if self.card.lately.due(now) {
            self.card.records_smoothness(now);
        }
        let strain = self.card.strain.passes(now);
        self.card.records_strain(strain);
        self.heard |= strain.is_some();
        let pulse = self.card.pulse.clone();
        let serving = pulse.busy(Doing::Clients);
        if let Some(server) = self.server.as_mut() {
            server.tick_beside_screens(now);
        }
        drop(serving);
        self.lock_follows();
        let now = Instant::now();
        self.warns_of_a_bare_monitor(now);
        if self.driver.confirmed(&mut self.card, now) {
            self.regain();
        }
        self.driver.tick(&mut self.card, now);
        self.looks_after_the_cards(now);
        self.tells_the_login();
        self.tells_presented();
        if !self.driver.draws(ONLY_CARD) {
            return;
        }
        for crtc in std::mem::take(&mut self.card.dark_after_change) {
            if self.driver.lost(ONLY_CARD, CrtcId(crtc), now) {
                self.card.note(&format!(
                    "the screen on CRTC {crtc} is dark since its new mode failed; it is set up again"
                ));
            }
        }
        self.watch_the_gpu(now);
        let ours = self.card.active();
        for index in 0..self.card.screens.len() {
            let tick = self.card.screens.get_mut(index).map(|screen| {
                screen.waits_for_apps(now);
                (
                    screen.pacer.tick(ours, now),
                    screen.frames,
                    (screen.card, screen.crtc),
                )
            });
            match tick {
                Some((Tick::Draw, _, _)) => self.render(index),
                Some((Tick::Stall, frames, (card, crtc))) => {
                    let drained = self.card.drain(card);
                    let now = Instant::now();
                    if self
                        .card
                        .screens
                        .get(index)
                        .is_some_and(|screen| !screen.pacer.stalled())
                    {
                        continue;
                    }
                    if !drained {
                        if let Some(screen) = self.card.screens.get_mut(index) {
                            screen.pacer.wait_again(now);
                        }
                        continue;
                    }
                    self.motion_ends();
                    if let Some(screen) = self.card.screens.get_mut(index) {
                        if screen.card != ONLY_CARD {
                            screen.drawn = None;
                        }
                        screen.rest.forget();
                        screen.surface.forgets();
                    }
                    let lost = self
                        .card
                        .screens
                        .get(index)
                        .is_some_and(|screen| screen.pacer.lost());
                    let switching = self
                        .card
                        .screens
                        .get(index)
                        .is_some_and(|screen| screen.pacer.switching());
                    let crtc = CrtcId(u32::from(crtc));
                    let taken = if lost {
                        self.driver.lost(card, crtc, now)
                    } else {
                        self.driver.stalled(card, crtc, now)
                    };
                    let next = if taken {
                        "it is switched off and set up again"
                    } else {
                        "Bach waits for it another second"
                    };
                    self.card
                        .note(&stall_line(index + 1, frames, lost, switching, next));
                    if let Some(screen) = self.card.screens.get_mut(index) {
                        if taken {
                            screen.pacer.give_up();
                        } else {
                            screen.pacer.wait_again(now);
                        }
                    }
                }
                Some((Tick::Wait, _, _)) | None => {}
            }
        }
        self.captures_windows();
    }

    fn render(&mut self, index: usize) {
        self.sleep_follows();
        let now = Instant::now();
        let ready = self.card.screens.get(index);
        let waits = match ready.map(|screen| screen.card) {
            Some(ONLY_CARD) => {
                self.card.holding.holds_frames(self.driver.due(now))
                    || self.card.switching_beside(index, now)
            }
            Some(id) => !self.driver.draws(id),
            None => true,
        };
        if waits || !self.driver.draws(ONLY_CARD) || !self.card.active() {
            return;
        }
        let ahead = ready.is_some_and(|screen| screen.goes_ahead(now));
        let free = |screen: &Screen| screen.pacer.can_draw() || ahead;
        if !ready.is_some_and(|screen| free(screen) && screen.drawn.is_none()) {
            return;
        }
        let pulse = self.card.pulse.clone();
        let _busy = pulse.busy(Doing::Drawing);
        let windows = self.windows_on(index);
        let locked = self.server.as_ref().and_then(Server::lock_now);
        let withheld = locked.is_some() || self.server.as_ref().is_some_and(Server::shows_unseen);
        let bared = locked.is_some()
            && self.server.as_ref().is_some_and(|server| {
                windows
                    .as_ref()
                    .is_some_and(|windows| server.shows_more_than_the_lock(&windows.pictures))
            });
        let asks = self.control.is_some();
        let help = self
            .life
            .as_ref()
            .zip(self.server.as_ref())
            .and_then(|(life, server)| life.lock_help(server, asks));
        let moving = self.server.as_ref().is_some_and(Server::moving);
        let dim = self.dimness(now);
        let card = &mut self.card;
        let Some(screen) = card.screens.get_mut(index) else {
            return;
        };
        if !ahead {
            screen.awaited = None;
        }
        let own = windows.as_ref().and_then(|windows| windows.own);
        let wanted = self
            .server
            .as_mut()
            .zip(own)
            .map(|(server, own)| server.captures_on(own.place, (screen.width, screen.height)));
        let mut captures = Captures {
            wanted: wanted.unwrap_or_default(),
            locked: locked.is_some(),
            at: capture::next_refresh(screen.presented, screen.refresh, monotonic()),
            taken: Vec::new(),
        };
        let bare = locked.and_then(|lock| screen.sight.bare_for(lock, now));
        let shown = Shown {
            padlock: padlock::strength(bare),
            help,
            dim,
            ..shown_on(
                &card.places,
                &card.turns,
                &card.flips,
                &card.copies,
                ground(locked, card.plain),
                screen.socket(),
            )
        };
        let scenery = Rc::new(Scenery {
            shown,
            lock: locked,
            withheld,
            bared,
            windows: windows.as_ref().map(|windows| {
                let Windows { pictures, onto, .. } = windows;
                (wayland::Gist::of(pictures, onto), *onto)
            }),
        });
        let asking = windows.as_ref().filter(|_| own.is_some());
        let waiting = asking
            .zip(self.server.as_mut())
            .and_then(|(windows, server)| {
                server.latest_to_present(&windows.pictures, &windows.onto)
            });
        let restless = moving || scenery.keeps_changing() || !captures.wanted.is_empty();
        let rested = screen.rest.rests();
        let next = if restless {
            resting::Next::Again
        } else {
            screen.rest.next(&scenery, now)
        };
        let next = match next {
            resting::Next::Rest if !screen.rest.has_tried(waiting) => resting::Next::Again,
            next => next,
        };
        if next == resting::Next::Rest {
            let mut due = None;
            if let Some((server, own)) = self.server.as_mut().zip(own) {
                match screen.rest.sign(screen.refresh, now) {
                    Sign::Now => server.drew(own),
                    Sign::At(at) => due = server.owes_a_sign_on(own).then_some(at),
                }
            }
            let turns = windows.and_then(|windows| windows.pointer_turns);
            for at in [due, turns].into_iter().flatten() {
                self.looks_again_at(at);
            }
            return;
        }
        if rested && !ahead {
            screen.shown.wakes(monotonic());
        }
        screen.rest.forget();
        let gl = card
            .gpu
            .as_mut()
            .and_then(|gpu| gpu.gl.as_mut())
            .map(Gl::draws);
        let cpu = Brush {
            renderer: &mut card.renderer,
            textures: &mut card.textures,
            canvas: &mut card.canvas,
            lent: None,
        };
        let timed = matches!(screen.surface, Buffers::Gbm(_)) && screen.surface.flips();
        screen.begun = timed.then_some(strain::Begun::at(now));
        screen.stages.begins(now, ahead);
        let mut drawn = draw(
            screen,
            cpu,
            gl,
            (&scenery, next),
            windows.as_ref(),
            &mut captures,
            &pulse,
        );
        screen.stages.is_given(Instant::now());
        card.counts_loaded();
        self.took_captures(captures);
        let card = &mut self.card;
        let Some(screen) = card.screens.get_mut(index) else {
            return;
        };
        if let Ok(made) = &mut drawn {
            screen.drew(Cover::of(locked, screen.pictures, made.mark), bared);
            made.went.rests(&mut screen.rest, scenery, now, waiting);
            if let Some(own) = windows.as_ref().and_then(|windows| windows.own)
                && let Some(server) = self.server.as_mut()
            {
                server.drew(own);
                let awaited = server.awaits(own.place, std::mem::take(&mut made.surfaces));
                match &mut screen.drawn {
                    Some(drawn) => drawn.awaited = awaited,
                    None => screen.awaited = awaited,
                }
            }
        }
        if let Ok(Made {
            unshown: Some(unshown),
            ..
        }) = &drawn
            && !card.unshown
        {
            card.unshown = true;
            card.remark(&format!("{unshown}; such pictures are left out"));
        }
        let error = match drawn {
            Ok(made) => {
                if made.handed == Handed::Over {
                    card.frame_submitted(index);
                }
                return;
            }
            Err(Undrawn::Failed(error)) => error,
            Err(Undrawn::Busy) => {
                self.frame_busy(index);
                return;
            }
            Err(Undrawn::NoGpu(why)) => {
                self.cpu_from_now(Instant::now(), why);
                return;
            }
        };
        let screen = card.screens.get(index);
        match screen.filter(|screen| matches!(screen.surface, Buffers::Fetched(_))) {
            Some(screen) => {
                let id = screen.card;
                self.carries_instead(id, &error);
            }
            None => self.frame_failed(index, error),
        }
    }

    fn took_captures(&mut self, captures: Captures) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let card = &mut self.card;
        for (id, taken) in captures.taken {
            server.capture_begun(id);
            match taken {
                Ok(None) => server.captured(id, captures.at),
                Ok(Some(drawing)) => {
                    if let Some(gl) = card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) {
                        gl.captures.push(drawing);
                    }
                }
                Err(why) => {
                    server.capture_failed(id);
                    card.not_captured(&why);
                }
            }
        }
    }

    fn hear_captures(&mut self, now: Instant) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let captured = server.takes_captured();
        let told = self.card.captured.hears(captured, now);
        let screens = told.map(control::capture_remark);
        let windows = server.takes_captured_windows();
        let told = self.card.captured_windows.hears(windows, now);
        let windows = told.map(|windows| control::window_capture_remark(windows.len()));
        for said in screens.into_iter().chain(windows) {
            self.card.remark_a_share(&said);
        }
    }

    fn captures_windows(&mut self) {
        if !self.card.active() || self.card.screens.is_empty() {
            return;
        }
        let Some(server) = self.server.as_mut() else {
            return;
        };
        let wanted = server.captures_of_windows();
        if wanted.is_empty() {
            return;
        }
        let pulse = self.card.pulse.clone();
        let _busy = pulse.busy(Doing::Drawing);
        let card = &mut self.card;
        let mut captures = Captures {
            at: monotonic(),
            ..Captures::default()
        };
        let gl = card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
        let mut gl = gl.filter(|_| self.card_pictures);
        for shared in wanted {
            let id = shared.wanted.id;
            let taken = match &mut gl {
                Some(gl) => {
                    let Gl {
                        drawing,
                        lent,
                        shared: kept,
                        ..
                    } = &mut **gl;
                    let kept = kept.entry(shared.window).or_default();
                    capture::window_by_the_card(drawing.renderer(), kept, shared, captures.at).map(
                        |(drawing, read)| {
                            if read {
                                gpu::Lent::follow(lent, read, drawing.done(), Instant::now());
                            }
                            Some(drawing)
                        },
                    )
                }
                None => {
                    let kept = card.shared.entry(shared.window).or_default();
                    capture::window_by_the_cpu(&mut card.renderer, kept, shared).map(|()| None)
                }
            };
            captures.taken.push((id, taken));
        }
        self.took_captures(captures);
    }

    fn look_at_captures(&mut self) {
        let now = Instant::now();
        self.hear_captures(now);
        let Some(server) = self.server.as_mut() else {
            return;
        };
        if !self.told_captured
            && let Some(ends) = [&self.card.captured, &self.card.captured_windows]
                .into_iter()
                .filter_map(|told| told.ends_at(now))
                .min()
        {
            let timer = Timer::from_deadline(ends);
            let armed = self.handle.insert_source(timer, |_, (), state| {
                state.told_captured = false;
                TimeoutAction::Drop
            });
            self.told_captured = armed.is_ok();
        }
        let gl = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
        let under = gl.as_ref().map(|gl| gl.captures.as_slice());
        let under = under.unwrap_or_default();
        server.captures_drawn_only(|id| under.iter().any(|drawing| drawing.id == id));
        let waits = !under.is_empty();
        let windows = server.captured_windows();
        self.card
            .shared
            .retain(|window, _| windows.contains(window));
        let screens = !server.captured_places().is_empty();
        if !screens {
            self.card.canvas = None;
        }
        if let Some(gl) = gl {
            gl.shared.retain(|window, _| windows.contains(window));
            if !screens {
                gl.canvas = None;
            }
        }
        if self.capturing || !waits {
            return;
        }
        let timer = Timer::from_duration(HANDOVER_TICK);
        let armed = self.handle.insert_source(timer, |_, (), state| {
            if state.captures_end(Instant::now()) {
                TimeoutAction::ToDuration(HANDOVER_TICK)
            } else {
                state.capturing = false;
                TimeoutAction::Drop
            }
        });
        match armed {
            Ok(_) => self.capturing = true,
            Err(error) => {
                if let Some(gl) = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) {
                    gl.captures.clear();
                }
                self.card
                    .note(&format!("cannot wait for captured pictures: {error}"));
            }
        }
    }

    fn captures_end(&mut self, now: Instant) -> bool {
        let pulse = self.card.pulse.clone();
        let Some(gl) = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) else {
            return false;
        };
        let mut failed = Vec::new();
        for drawing in std::mem::take(&mut gl.captures) {
            let (id, at) = (drawing.id, drawing.at);
            if !self
                .server
                .as_ref()
                .is_some_and(|server| server.capture_lives(id))
            {
                if let Some(server) = self.server.as_mut() {
                    server.capture_failed(id);
                }
                continue;
            }
            let ended = match drawing.waited(now) {
                gpu::Waited::Still => {
                    gl.captures.push(drawing);
                    continue;
                }
                gpu::Waited::TooLong => Err(gpu::UNFINISHED.to_string()),
                gpu::Waited::Done => {
                    let _busy = pulse.busy(Doing::Drawing);
                    drawing.ends(gl.drawing.renderer())
                }
            };
            let Some(server) = self.server.as_mut() else {
                continue;
            };
            match ended {
                Ok(()) => server.captured(id, at),
                Err(why) => {
                    server.capture_failed(id);
                    failed.push(why);
                }
            }
        }
        let waits = !gl.captures.is_empty();
        for why in failed {
            self.card.not_captured(&why);
        }
        waits
    }

    fn windows_on(&mut self, index: usize) -> Option<Windows> {
        let server = self.server.as_mut()?;
        let screen = self.card.screens.get(index)?;
        let shown = shown_on(
            &self.card.places,
            &self.card.turns,
            &self.card.flips,
            &self.card.copies,
            Ground::default(),
            screen.socket(),
        );
        let (place, turn, flipped) = (shown.place?, shown.turn, shown.flipped);
        let spot = self.card.desk.iter().find(|spot| spot.place.0 == place)?;
        let onto = match shown.copied {
            Some(picture) => wayland::Onto::copying(
                screen.width,
                screen.height,
                turn,
                flipped,
                picture,
                spot.size,
            )?,
            None => server.onto(*spot, (screen.width, screen.height), turn, flipped)?,
        };
        let strain = &self.card.strain;
        server.draws_effects(strain.looks());
        let by_the_card = self
            .card
            .screens
            .iter()
            .all(|screen| screen.surface.by_the_card());
        server.moves(strain.animations() && by_the_card);
        if let Some(gl) = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) {
            server.keeps_the_closed(gl.drawing.renderer(), &mut gl.textures);
            server.keeps_the_resized(gl.drawing.renderer(), &mut gl.textures);
        }
        let (mut pictures, elsewhere) = server.shown_beside(*spot);
        pictures.extend(server.pointer(spot.at, onto.scale));
        Some(Windows {
            pictures,
            elsewhere,
            onto,
            own: shown.answers_for(*spot),
            pointer_turns: server.pointer_turns_on(&onto),
        })
    }

    fn motion_ends(&mut self) {
        if let Some(server) = &mut self.server {
            server.arrive();
        }
    }

    fn frame_busy(&mut self, index: usize) {
        let Some(screen) = self.card.screens.get_mut(index) else {
            return;
        };
        let connector = u32::from(screen.connector);
        screen.rest.forget();
        match screen.pacer.busy(Instant::now(), screen.fresh) {
            flip::Busy::Goes => {}
            flip::Busy::Began => {
                if let Some(journal) = &self.card.journal {
                    journal.record(
                        "remark",
                        &format!(
                            "screen {} (connector {connector}): {}; its frame is tried again",
                            index + 1,
                            dumb::BUSY
                        ),
                    );
                }
            }
            flip::Busy::TooLong => {
                self.frame_failed(index, format!("cannot show a frame: {}", dumb::BUSY));
            }
        }
    }

    fn frame_failed(&mut self, index: usize, error: String) {
        self.motion_ends();
        let Some(id) = self.card.screens.get(index).map(|screen| screen.card) else {
            return;
        };
        let owned = self.card.owned(id);
        let card = &mut self.card;
        let Some(screen) = card.screens.get_mut(index) else {
            return;
        };
        let now = Instant::now();
        screen.rest.forget();
        let crtc = CrtcId(u32::from(screen.crtc));
        let counted = if owned {
            screen.pacer.refused(now)
        } else {
            screen.pacer.refused_by_the_seat(now);
            false
        };
        if counted && self.driver.failing(id, crtc, now, &error) {
            screen.pacer.give_up();
            let connector = u32::from(screen.connector);
            card.note(&flip::kept_failing(index + 1, connector, &error));
        }
        self.driver.doubt_as(card, id, now, error, owned);
    }

    fn look_at_kept_frames(&mut self) {
        let kept = self
            .card
            .screens
            .iter()
            .any(|screen| screen.drawn.is_some());
        if self.handing_over || !kept {
            return;
        }
        let timer = Timer::from_duration(HANDOVER_TICK);
        let armed = self.handle.insert_source(timer, |_, (), state| {
            if state.hand_over_drawn(Instant::now()) {
                TimeoutAction::ToDuration(HANDOVER_TICK)
            } else {
                state.handing_over = false;
                TimeoutAction::Drop
            }
        });
        match armed {
            Ok(_) => self.handing_over = true,
            Err(error) => {
                self.card.note(&format!(
                    "cannot schedule the frames the GPU still draws: {error}"
                ));
                self.cpu_from_now(Instant::now(), gpu::UNFINISHED);
            }
        }
    }

    fn hand_over_drawn(&mut self, now: Instant) -> bool {
        let ours = self.driver.draws(ONLY_CARD) && self.card.active();
        let due = self.driver.due(now);
        let lock = self.card.lock.number();
        let mut too_long = false;
        for index in 0..self.card.screens.len() {
            let card = &mut self.card;
            let flips = card
                .screens
                .get(index)
                .is_some_and(|screen| screen.surface.flips());
            let own = card
                .screens
                .get(index)
                .is_some_and(|screen| screen.card == ONLY_CARD);
            let waits = own
                && (card.holding.holds_frames(due && flips) || card.switching_beside(index, now));
            let Some(screen) = card.screens.get_mut(index) else {
                continue;
            };
            let Some(drawn) = &mut screen.drawn else {
                continue;
            };
            if !ours || screen.sight.drawn_before(lock) {
                screen.drawn = None;
                screen.rest.forget();
                if !own {
                    screen.surface.forgets();
                }
                continue;
            }
            if waits {
                continue;
            }
            let patience = if screen.lent.is_some() {
                gpu::PATIENCE_WITH_APPS
            } else {
                gpu::PATIENCE
            };
            match gpu::waited(&drawn.done, drawn.since, now, patience) {
                gpu::Waited::Still => {}
                gpu::Waited::TooLong => too_long = true,
                gpu::Waited::Done => {
                    if !own && !drawn.taken {
                        drawn.taken = true;
                        let pulse = card.pulse.clone();
                        let _busy = pulse.busy(Doing::Drawing);
                        if let Err(why) = card.takes(index) {
                            if let Some(screen) = card.screens.get_mut(index) {
                                screen.drawn = None;
                                screen.surface.forgets();
                            }
                            self.frame_failed(index, format!("cannot show a frame: {why}"));
                            continue;
                        }
                    }
                    let Some(screen) = card.screens.get_mut(index) else {
                        continue;
                    };
                    if !own && screen.pacer.waits_for_a_frame() {
                        continue;
                    }
                    let Some(drawn) = &mut screen.drawn else {
                        continue;
                    };
                    let awaited = drawn.awaited.take();
                    screen.drawn = None;
                    let pulse = card.pulse.clone();
                    let switching = !flips;
                    let _busy = pulse.busy(if switching {
                        Doing::Switching
                    } else {
                        Doing::Drawing
                    });
                    let handed = match &mut screen.surface {
                        Buffers::Gbm(surface) => surface.queue_buffer(None),
                        _ => card.sends(index, lock),
                    };
                    let Some(screen) = card.screens.get_mut(index) else {
                        continue;
                    };
                    match handed {
                        Ok(()) => {
                            screen.awaited = awaited;
                            if !own {
                                screen.pacer.sent(Instant::now());
                                screen.next_due = true;
                            } else if switching {
                                screen.pacer.switched(now);
                            } else {
                                screen.pacer.submitted(now);
                            }
                            if own {
                                card.frame_submitted(index);
                            } else {
                                screen.sight.submitted();
                            }
                        }
                        Err(Unshown::Busy) => {
                            if !own {
                                screen.surface.forgets();
                            }
                            self.frame_busy(index);
                        }
                        Err(Unshown::Failed(why)) => {
                            if !own {
                                screen.surface.forgets();
                            }
                            self.frame_failed(index, format!("cannot show a frame: {why}"));
                        }
                    }
                }
            }
        }
        if too_long {
            self.cpu_from_now(now, gpu::UNFINISHED);
        }
        self.card
            .screens
            .iter()
            .any(|screen| screen.drawn.is_some())
    }

    fn watch_the_gpu(&mut self, now: Instant) {
        let Some(gl) = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) else {
            return;
        };
        let cause = match gl.drawing.reset() {
            Ok(gpu::Reset::None) => return,
            Ok(gpu::Reset::CausedHere) => "Bach's own drawing caused it".to_string(),
            Ok(gpu::Reset::CausedElsewhere) => "another program caused it".to_string(),
            Ok(gpu::Reset::CauseUnknown) => "the driver does not say who caused it".to_string(),
            Err(error) => error,
        };
        let Some(gpu) = self.card.gpu.as_mut() else {
            return;
        };
        gpu.gl = None;
        let pulse = self.card.pulse.clone();
        let anew = match gpu.recovery.lost(now) {
            gpu::Next::Anew => {
                let _busy = pulse.busy(Doing::StartingGpu);
                gl_on(&gpu.fd)
            }
            gpu::Next::Cpu => Err(format!(
                "it was restarted twice within {} seconds",
                gpu::CALM.as_secs()
            )),
        };
        match anew {
            Ok(gl) => {
                gpu.gl = Some(gl);
                for screen in &mut self.card.screens {
                    screen.drawn = None;
                    screen.rest.forget();
                    screen.surface.forgets();
                }
                self.card.note(&format!(
                    "the graphics driver was restarted ({cause}); Bach's GPU drawing is built anew"
                ));
                self.card.says_windows_are_plain();
            }
            Err(why) => self.cpu_from_now(
                now,
                &format!("the graphics driver was restarted ({cause}), and {why}"),
            ),
        }
    }

    fn cpu_from_now(&mut self, now: Instant, why: &str) {
        self.card.without_gpu_drawing(why);
        self.cpu_screens_instead(now, why);
    }

    fn cpu_screens_instead(&mut self, now: Instant, why: &str) {
        let carried: BTreeSet<CardId> = self
            .card
            .screens
            .iter()
            .filter(|screen| screen.card != ONLY_CARD && screen.surface.by_the_card())
            .map(|screen| screen.card)
            .collect();
        for beside in &self.card.besides {
            beside.lends(false);
        }
        for id in carried {
            self.taken_anew(id);
        }
        for screen in &mut self.card.screens {
            screen.drawn = None;
            screen.rest.forget();
            if matches!(screen.surface, Buffers::Gbm(_))
                && self
                    .driver
                    .failing(ONLY_CARD, CrtcId(u32::from(screen.crtc)), now, why)
            {
                screen.pacer.give_up();
            }
        }
    }
}

impl wayland::Host for State {
    fn handle(&self) -> &LoopHandle<'static, State> {
        &self.handle
    }

    fn pulse(&self) -> Pulse {
        self.card.pulse.clone()
    }

    fn server(&mut self) -> Option<&mut Server> {
        self.heard = true;
        self.server.as_mut()
    }

    fn remark(&mut self, text: &str) {
        self.card.remark(text);
    }

    fn note(&mut self, text: &str) {
        self.card.note(text);
    }
}

impl State {
    fn watch_the_loop(&mut self) {
        let watched = watchdog::start(
            self.card.pulse.clone(),
            Pace::default(),
            self.card.journal.clone(),
            crate::says::line,
        );
        match watched {
            Ok(watchdog) => self.watchdog = Some(watchdog),
            Err(error) => self
                .card
                .remark(&format!("{error}; {}", watchdog::UNWATCHED)),
        }
    }

    fn keep_a_journal(&mut self, serves: &Serves, told: &[(&'static str, String)]) {
        self.card
            .remark(&format!("version {}", bach_version::line()));
        let (state, called) = match serves {
            Serves::Session { .. } => (
                std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
                "bach --tty",
            ),
            Serves::Login { .. } => (Some(PathBuf::from(LOGIN_STATE)), "bach --login"),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let Some(folder) = blackbox::folder(state, home) else {
            self.card.remark(
                "there is no state folder (XDG_STATE_HOME or HOME); going on without a black box",
            );
            return;
        };
        let opened = blackbox::Files::open(&folder)
            .map_err(|e| format!("cannot open the black box in {}: {e}", folder.display()))
            .and_then(|files| blackbox::start(files, blackbox::FILE_CAP, Instant::now()));
        match opened {
            Ok(journal) => {
                self.black_box = Some(folder.display().to_string());
                journal.record("start", &format!("{called} {}", bach_version::line()));
                for (kind, text) in told {
                    journal.record(kind, text);
                }
                self.driver.keep(journal.clone());
                self.card.journal = Some(journal);
                self.card
                    .remark(&format!("the black box is kept in {}", folder.display()));
            }
            Err(error) => self
                .card
                .remark(&format!("{error}; going on without a black box")),
        }
    }
}

fn with_the_runtime(mut told: Vec<(&'static str, String)>) -> Vec<(&'static str, String)> {
    let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") else {
        return Vec::new();
    };
    told.push(("XDG_RUNTIME_DIR", runtime));
    told
}

impl State {
    fn take_questions(&mut self) {
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
            return;
        };
        let control = match Control::bind(control::socket_path(&runtime, &self.wayland_name)) {
            Ok(control) => control,
            Err(error) => {
                self.card
                    .remark(&format!("{error}; bachctl cannot ask for the status"));
                return;
            }
        };
        let path = control.path().display().to_string();
        let watched = control
            .listening()
            .map_err(|e| e.to_string())
            .and_then(|listening| {
                self.handle
                    .insert_source(
                        Generic::new(listening, Interest::READ, PollMode::Level),
                        |_, _, state: &mut State| {
                            state.questions = true;
                            Ok(PostAction::Continue)
                        },
                    )
                    .map_err(|e| e.to_string())
            });
        match watched {
            Ok(watch) => {
                self.control = Some(control);
                self.control_watch = Some(watch);
                self.card
                    .remark(&format!("bachctl can ask for the status at {path}"));
            }
            Err(error) => self.card.remark(&format!(
                "cannot watch {path}: {error}; bachctl cannot ask for the status"
            )),
        }
    }

    fn screenshot(&mut self) -> control::Said {
        let refused = |why: &str| control::Said::from(control::not_shot(why));
        if let Some(why) = self.no_shot_now() {
            return refused(why);
        }
        if self.shooting.is_some() {
            return refused(control::SHOT_BUSY);
        }
        let pulse = self.card.pulse.clone();
        let _busy = pulse.busy(Doing::Drawing);
        let card = &mut self.card;
        let latest: Vec<(Option<u64>, control::Latest)> = card
            .screens
            .iter()
            .map(|screen| {
                let place = card.places.get(&screen.socket()).copied();
                let latest = match screen.surface.last_drawn() {
                    None => control::Latest::Nothing,
                    Some((_, true)) => control::Latest::Withheld,
                    Some((buffer, false)) => control::Latest::Picture {
                        width: buffer.size().w,
                        height: buffer.size().h,
                    },
                };
                (place, latest)
            })
            .collect();
        let shots = match control::shots_of(&latest) {
            Ok(shots) => shots,
            Err(why) => return refused(&why),
        };
        let file = match memfd_create("bach-screenshot", MemfdFlags::CLOEXEC) {
            Ok(file) => std::fs::File::from(file),
            Err(error) => return refused(&format!("no room for the pictures: {error}")),
        };
        let mut gl = card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
        let mut asked = Vec::new();
        for (shot, screen) in shots.iter().zip(&card.screens) {
            let Some((mut buffer, _)) = screen.surface.last_drawn() else {
                return refused(&format!("screen {} lost its last picture", shot.screen));
            };
            let size = buffer.size();
            let copied = match (screen.surface.by_the_card(), gl.as_mut()) {
                (false, _) => copied(&mut card.renderer, &mut buffer, &file, shot.at),
                (true, Some(gl)) => {
                    gpu::copy_asked(gl.drawing.renderer(), &mut buffer, size, Fourcc::Abgr8888)
                        .map(|picture| asked.push((shot.at, picture)))
                }
                (true, None) => Err(GPU_DRAWING_GONE.to_string()),
            };
            if let Err(why) = copied {
                return refused(&format!("screen {}: {why}", shot.screen));
            }
        }
        let shooting = Shooting { file, shots };
        if asked.is_empty() {
            return self.shot_answer(shooting).into();
        }
        let Some(gl) = gl else {
            return refused(GPU_DRAWING_GONE);
        };
        match gpu::asked_until(gl.drawing.renderer(), gpu::fence) {
            Ok(done) => gl.copies = Some(gpu::Copies::new(asked, done, Instant::now())),
            Err(gpu::Unpainted::Failed(why)) => return refused(&why),
            Err(gpu::Unpainted::NoFence) => return refused(gpu::NO_SYNC),
        }
        let timer = Timer::from_duration(HANDOVER_TICK);
        let armed = self.handle.insert_source(timer, |_, (), state| {
            if state.shot_on(Instant::now()) {
                TimeoutAction::ToDuration(HANDOVER_TICK)
            } else {
                TimeoutAction::Drop
            }
        });
        match armed {
            Ok(_) => {
                self.shooting = Some(shooting);
                control::Said::Later
            }
            Err(error) => {
                self.drop_copies();
                refused(&format!("cannot wait for the GPU's copies: {error}"))
            }
        }
    }

    fn drop_copies(&mut self) {
        if let Some(gl) = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut()) {
            gl.copies = None;
        }
    }

    fn no_shot_now(&self) -> Option<&'static str> {
        let Some(server) = self.server.as_ref() else {
            return Some(control::NO_SERVER);
        };
        if server.lock_now().is_some() {
            return Some(control::SHOT_LOCKED);
        }
        server.shows_unseen().then_some(control::SHOT_UNSEEN)
    }

    fn shot_answer(&mut self, shooting: Shooting) -> control::Answer {
        if let Some(why) = self.no_shot_now() {
            return control::not_shot(why).into();
        }
        self.card
            .remark(&control::shot_remark(shooting.shots.len()));
        control::Answer {
            text: control::shot(&shooting.shots),
            handed: Some(shooting.file.into()),
        }
    }

    fn shot_on(&mut self, now: Instant) -> bool {
        let Some(shooting) = self.shooting.take() else {
            self.drop_copies();
            return false;
        };
        let waited = self
            .card
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.gl.as_ref())
            .and_then(|gl| gl.copies.as_ref())
            .map(|copies| copies.waited(now));
        if waited == Some(gpu::Waited::Still) {
            self.shooting = Some(shooting);
            return true;
        }
        if let Some(mut control) = self.control.take() {
            control.answer_kept(|| self.shot_copied(shooting, waited), Instant::now);
            self.control = Some(control);
        }
        self.drop_copies();
        false
    }

    fn shot_copied(&mut self, shooting: Shooting, waited: Option<gpu::Waited>) -> control::Answer {
        let pulse = self.card.pulse.clone();
        let gl = self.card.gpu.as_mut().and_then(|gpu| gpu.gl.as_mut());
        let written = match (waited, gl) {
            (Some(gpu::Waited::Done), Some(gl)) => {
                let _busy = pulse.busy(Doing::Drawing);
                match gl.copies.take() {
                    Some(copies) => copies.written(gl.drawing.renderer(), &shooting.file),
                    None => Err(GPU_DRAWING_GONE.to_string()),
                }
            }
            (Some(gpu::Waited::TooLong), _) => Err(control::SHOT_SLOW.to_string()),
            _ => Err(GPU_DRAWING_GONE.to_string()),
        };
        match written {
            Ok(()) => self.shot_answer(shooting),
            Err(why) => control::not_shot(&why).into(),
        }
    }

    fn answer_questions(&mut self) {
        let Some(mut control) = self.control.take() else {
            return;
        };
        let now = Instant::now();
        let served = control.serve(now, |request| {
            let text = match request {
                control::Request::WmTake => {
                    let mut answer = control::Answer::from(control::unclear(control::NO_WM));
                    self.life_with(|life, server, now| {
                        answer = match life.take_asked(server, now) {
                            Ok(handed) => control::Answer {
                                text: control::wm_taken(&with_the_runtime(life.told_by_hand())),
                                handed: Some(handed),
                            },
                            Err(why) => control::wm_not_taken(&why).into(),
                        };
                    });
                    return answer.into();
                }
                control::Request::Screenshot => return self.screenshot(),
                control::Request::Lock => return self.lock_asked(),
                control::Request::LockCheck => return self.lock_check_asked(),
                control::Request::LockTake => {
                    let mut answer = control::unclear(control::NOTHING_TO_LOCK);
                    self.life_with(|life, server, now| answer = life.lock_take_asked(server, now));
                    answer
                }
                control::Request::LockTakeByHand => return self.lock_take_by_hand_asked(),
                control::Request::Try(tried) => {
                    return control::Said::Tried(self.driver.tried(&mut self.card, now, tried));
                }
                control::Request::State => return control::Said::Told(self.state_told(now).line()),
                control::Request::Windows => {
                    let windows = self.server.as_ref().map(wayland::Server::windows_told);
                    let windows = windows.unwrap_or_default();
                    return control::Said::Told(control::windows::line(&windows));
                }
                control::Request::Logout(asked) => {
                    return control::Said::Told(self.logout(asked));
                }
                control::Request::Status => self.status().told(),
                control::Request::OutputRetry => {
                    self.looks_at_every_card();
                    control::retried(self.driver.retry(now))
                }
                control::Request::ScreensOff => {
                    control::switched(true, self.goes_dark(now, ASKED_BY_BACHCTL))
                }
                control::Request::ScreensOn => {
                    self.says_what_was_held_off(now);
                    self.in_use.screens_begin_anew(now);
                    control::switched(
                        false,
                        self.driver.rouse(&mut self.card, now, ASKED_BY_BACHCTL),
                    )
                }
                control::Request::Output(who, setting) => {
                    self.driver.command(&mut self.card, now, &who, setting)
                }
                control::Request::Keep => self.driver.keep_trial(&mut self.card, now),
                control::Request::Profiles => self.driver.profiles_listed(),
                control::Request::Profile(asked) => {
                    self.driver.profile_command(&mut self.card, now, asked)
                }
                control::Request::Revert => self.driver.revert_trial(&mut self.card, now),
                control::Request::ConfigReload => self.read_again_asked(),
                control::Request::ConfigShow => control::settings_shown(
                    self.standing,
                    self.driver.grace(),
                    &self.driver.settings_shown(),
                ),
                control::Request::Wm => match &self.life {
                    Some(life) => control::answered(&life.status(now).shown()),
                    None => control::unclear(control::NO_WM),
                },
                control::Request::WmRestart => {
                    let mut answer = control::unclear(control::NO_WM);
                    self.life_with(|life, server, now| answer = life.restart_asked(server, now));
                    answer
                }
                control::Request::Unclear(why) => control::unclear(why),
            };
            text.into()
        });
        self.asking = served.waiting;
        if served.refused > 0 {
            self.card.remark(&format!(
                "turned away {} status questions from another user",
                served.refused
            ));
        }
        match served.failed {
            None => self.control = Some(control),
            Some(error) => {
                self.asking = 0;
                if let Some(watch) = self.control_watch.take() {
                    self.handle.remove(watch);
                }
                self.card.remark(&format!(
                    "cannot take status questions: {error}; bachctl status is off"
                ));
                self.life_tells_control();
            }
        }
    }

    fn logout(&mut self, asked: Leaving) -> String {
        if self.locked() {
            return control::leaving::locked();
        }
        let server = self.server.as_mut();
        let open = server.map(|server| server.told_to_leave(asked));
        let open = open.unwrap_or_default();
        let (answer, ends) = control::leaving::answered(asked, &open);
        if ends {
            self.finish(Reason::Logout);
        }
        answer
    }

    fn lock_asked(&mut self) -> control::Said {
        let mut asked = Err(control::NOTHING_TO_LOCK.to_string());
        self.life_with(|life, server, now| asked = life.lock_asked(server, now));
        match asked {
            Ok(()) => control::Said::Locking,
            Err(why) => control::unclear(&why).into(),
        }
    }

    fn lock_check_asked(&mut self) -> control::Said {
        let mut asked = Err(control::NOTHING_TO_LOCK.to_string());
        self.life_with(|life, server, now| asked = life.lock_check_asked(server, now));
        match asked {
            Ok(()) => control::Said::Checking,
            Err(why) => control::unclear(&why).into(),
        }
    }

    fn lock_take_by_hand_asked(&mut self) -> control::Said {
        let mut asked = Err(control::NOTHING_TO_LOCK);
        self.life_with(|life, server, now| asked = life.lock_take_by_hand_asked(server, now));
        match asked {
            Ok(()) => control::Said::Taking,
            Err(why) => control::unclear(why).into(),
        }
    }

    fn answer_who_takes_the_lock(&mut self) {
        let Some(life) = self.life.as_mut() else {
            return;
        };
        let given = life.lock_given();
        let Some(control) = self.control.as_mut() else {
            return;
        };
        match given {
            Given::NotYet => {}
            Given::Over(theirs) => {
                let process = control.lock_handed(|| control::Answer {
                    text: control::lock_taken(&with_the_runtime(life.told_the_lock())),
                    handed: Some(theirs),
                });
                if let Some(process) = process {
                    life.lock_went_to(Box::new(process));
                }
            }
            Given::Failed(why) => {
                control.lock_not_handed(&format!("{}: {why}", control::LOCK_NOT_MADE));
            }
            Given::Nothing => control.lock_not_handed(control::LOCK_NOT_HANDED),
        }
    }

    fn answer_who_locks(&mut self) {
        let (Some(control), Some(server)) = (self.control.as_mut(), self.server.as_ref()) else {
            return;
        };
        let seen = match (server.locked(), server.lock_shown_since()) {
            (false, _) => control::LockSeen::Open,
            (true, Some(since)) => control::LockSeen::Shown { since },
            (true, None) => control::LockSeen::NotYet,
        };
        control.lock_seen(seen, Instant::now());
    }

    fn answer_who_checks_the_lock(&mut self) {
        let Some(mut control) = self.control.take() else {
            return;
        };
        if let Some(life) = &self.life {
            let status = || self.status().told();
            control.lock_checked(|| life.lock_checked(), status, Instant::now());
        }
        let waits = control.checks_until().is_some();
        self.control = Some(control);
        if waits {
            self.life_followed();
        }
    }

    fn life_tells_control(&mut self) {
        let socket = self
            .control
            .as_ref()
            .and_then(|control| control.path().to_str())
            .map(str::to_string);
        if let Some(life) = self.life.as_mut() {
            life.tells_control(socket);
        }
    }

    fn state_told(&mut self, now: Instant) -> control::state::State {
        let keyboard = self.server.as_mut().and_then(wayland::Server::layouts_told);
        let tablets = self.server.as_ref().map(wayland::Server::tablets_told);
        let (area, kept) = self.driver.area_told();
        let card = &self.card;
        let heads = self.heads_now(&self.lit_outputs());
        let mut monitors = self.driver.monitors_told();
        for monitor in &mut monitors {
            let copied = self
                .driver
                .called()
                .iter()
                .find(|(_, called)| Some(&called.port) == monitor.port.as_ref())
                .and_then(|(socket, _)| card.copies.get(socket))
                .and_then(|copied| self.driver.number_of(copied.place.0));
            monitor.shows = heads
                .iter()
                .find(|head| Some(&head.port) == monitor.port.as_ref())
                .and_then(|head| head.shown)
                .map(|shown| shown_told(shown, copied));
            if card.gpu.is_none() && monitor.standing == LIT {
                monitor.standing = UNSURE;
            }
        }
        let captured = monitors
            .iter()
            .filter_map(|monitor| monitor.id)
            .filter(|id| card.captured.says_of(*id))
            .collect();
        let main = self
            .driver
            .main()
            .and_then(|place| self.driver.number_of(place.0))
            .map(|id| control::state::Main {
                id,
                chosen: self.driver.main_chosen(),
            });
        control::state::State {
            monitors,
            main,
            trial: self.driver.trial(now),
            switches: self.driver.switches().map(|from| from.map(str::to_string)),
            profiles: self.driver.profiles_told(),
            screens: self.driver.power(),
            settings: self.standing,
            locked: self.server.as_ref().is_some_and(Server::locked),
            keyboard,
            tablets: control::tablets::Tablets {
                all: tablets.unwrap_or_default(),
                turned: self.driver.tablet_turned(),
                area,
                kept,
            },
            captured,
            captured_windows: card.captured_windows.count(),
            commit: bach_version::COMMIT,
            window_manager: self.life.as_ref().map(|life| life.status(now).state),
        }
    }

    fn status(&self) -> control::Status {
        control::Status {
            version: bach_version::line(),
            card: self.card.gpu.as_ref().map(|gpu| {
                match address(Path::new(DRM_CLASS), &gpu.path) {
                    Some(address) => format!("{} ({address})", gpu.path.display()),
                    None => gpu.path.display().to_string(),
                }
            }),
            card_passed_over: self.inventory.passed_over(
                Path::new(DRM_CLASS),
                self.card.gpu.as_ref().map(|gpu| gpu.path.as_path()),
            ),
            other_cards: self.inventory.others(
                Path::new(DRM_CLASS),
                self.card.gpu.as_ref().map(|gpu| gpu.path.as_path()),
                |path| {
                    let mut besides = self.card.besides.iter();
                    besides.any(|beside| beside.path == path && beside.is_in_use())
                },
            ),
            drawing: self.card.gpu.as_ref().map(|gpu| {
                let by_the_cpu = self
                    .card
                    .screens
                    .iter()
                    .filter(|screen| !screen.surface.by_the_card())
                    .count();
                control::Drawing {
                    chosen: gpu.chosen.clone(),
                    by_the_cpu,
                }
            }),
            left_out: self.card.strain.left_out(),
            session: self.driver.session().to_string(),
            power: self.driver.power(),
            lid: self.driver.lid_told(),
            settings: self.standing,
            monitors: self.driver.monitors(|card| self.card.name_beside(card)),
            screens: self
                .card
                .screens
                .iter()
                .map(|screen| ScreenStatus {
                    connector: u32::from(screen.connector),
                    other_card: self.card.name_beside(screen.card),
                    crtc: u32::from(screen.crtc),
                    width: screen.width,
                    height: screen.height,
                    frames: screen.frames,
                    place: self.card.place(screen),
                    pictures: screen.pictures,
                    locked_frames: screen.locked_frames,
                    shows_locked: screen.shows_locked,
                    bared_frames: screen.bared_frames,
                    mark: screen.sight.mark(),
                    stages: screen.stages.told(),
                    captured: self
                        .card
                        .place(screen)
                        .is_some_and(|place| self.card.captured.says(place)),
                })
                .collect(),
            captured_windows: self.card.captured_windows.count(),
            wayland: self
                .server
                .as_ref()
                .map(|server| (self.wayland_name.clone(), server.clients())),
            black_box: self.black_box.clone().map(|folder| {
                let dropped = self.card.journal.as_ref().map_or(0, Journal::dropped);
                (folder, dropped)
            }),
            display_errors: self.card.errors,
            main_loop: self.watchdog.as_ref().map(|_| self.card.pulse.stalls()),
            smoothness: self.card.smoothness(),
            started_over: self
                .driver
                .mended()
                .map(|(times, last)| (times, last.to_string())),
            main: self.driver.main().map(|place| place.0),
            commanded: self.driver.commanded(Instant::now()),
            lock_line: self.life.as_ref().map(Life::lock_line),
            does_not_lock: self.life.as_ref().and_then(Life::does_not_lock),
            lock: self.server.as_ref().and_then(Server::locked_by),
            locker: self
                .life
                .as_ref()
                .and_then(|life| life.lock_status(Instant::now())),
            on_login: self.life.as_ref().and_then(Life::picture_on_login),
            monitors_on_login: self.life.as_ref().and_then(Life::monitors_on_login),
            awake: self.awake(Instant::now()),
            wm: self.life.as_ref().map(|life| life.status(Instant::now())),
            x11: self
                .life
                .as_ref()
                .and_then(|life| life.x11_status(Instant::now())),
        }
    }
}

fn shown_told(shown: wayland::HeadShown, mirrors: Option<u64>) -> control::state::Shown {
    let whole = |number: i32| u32::try_from(number).unwrap_or(0);
    control::state::Shown {
        mode: control::ModeSeen {
            width: whole(shown.mode.width),
            height: whole(shown.mode.height),
            refresh_mhz: whole(shown.mode.refresh),
        },
        scale_percent: shown.scale.saturating_mul(100) / UNSCALED,
        turn: shown.turn,
        flipped: shown.flipped,
        x: shown.at.x,
        y: shown.at.y,
        mirrors,
    }
}

fn unlit(desk: &[Spot], lit: &[u64], held: &[PlaceId]) -> Vec<u64> {
    let dark = desk
        .iter()
        .map(|spot| spot.place)
        .filter(|place| !lit.contains(&place.0));
    let mut unlit: Vec<u64> = held
        .iter()
        .copied()
        .chain(dark)
        .map(|place| place.0)
        .collect();
    unlit.sort_unstable();
    unlit.dedup();
    unlit
}

fn refresh(mode: &DrmMode) -> i32 {
    i32::try_from(scan::describe(mode).refresh_mhz).unwrap_or(0)
}

fn hears_about_logins(handle: &LoopHandle<'static, State>, logins: &Logins) -> Result<(), String> {
    let (tell, words) = calloop::channel::sync_channel::<logins::Notice>(NOTICES_QUEUED);
    logins::start(None, logins.clone(), move |notice| {
        tell.send(notice).is_ok()
    })?;
    handle
        .insert_source(words, |told, (), state| match told {
            Told::Msg(word) => state.login_said(word),
            Told::Closed => state
                .card
                .remark("the thread that talks to logind about logins stopped"),
        })
        .map(drop)
        .map_err(|e| format!("cannot hear what logind says about logins: {e}"))
}

fn login_server(handle: &LoopHandle<'static, State>) -> Result<Server, String> {
    let mut server = Server::for_a_login()?;
    wayland::watch(handle, &mut server)?;
    Ok(server)
}

fn serve(handle: &LoopHandle<'static, State>, card: &mut Card) -> Option<(Server, String)> {
    let started = (|| {
        let mut server = Server::for_real_screens()?;
        let listener = ListeningSocket::bind_auto("wayland", 1..33)
            .map_err(|e| format!("cannot open a Wayland socket: {e}"))?;
        let name = listener
            .socket_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        wayland::attach(handle, &mut server, listener)?;
        Ok::<_, String>((server, name))
    })();
    match started {
        Ok((server, name)) => {
            card.remark(&format!("Wayland clients can connect to {name}"));
            Some((server, name))
        }
        Err(error) => {
            card.remark(&format!("{error}; going on without Wayland clients"));
            None
        }
    }
}

pub(super) fn handle<H: From<RawResourceHandle>>(number: u32) -> Option<H> {
    NonZeroU32::new(number).map(H::from)
}

fn shown_on(
    places: &BTreeMap<Socket, u64>,
    turns: &BTreeMap<Socket, Turn>,
    flips: &BTreeSet<Socket>,
    copies: &BTreeMap<Socket, Copied>,
    ground: Ground,
    socket: Socket,
) -> Shown {
    let copied = copies.get(&socket);
    Shown {
        place: match copied {
            Some(copied) => Some(copied.place.0),
            None => places.get(&socket).copied(),
        },
        turn: turns.get(&socket).copied().unwrap_or_default(),
        flipped: flips.contains(&socket),
        copied: copied.map(|copied| copied.picture),
        ground,
        padlock: 0,
        help: None,
        dim: 0,
    }
}

fn ground(lock: Option<u64>, plain: bool) -> Ground {
    if lock.is_some() || plain {
        Ground::Black
    } else {
        Ground::Numbered
    }
}

impl Shown {
    fn answers_for(&self, spot: Spot) -> Option<Spot> {
        self.copied.is_none().then_some(spot)
    }
}

struct Remode<'a> {
    drm: &'a DrmDevice,
    fd: &'a DrmDeviceFd,
    left: &'a mut trial::Left,
    screen: &'a mut Screen,
    renderer: &'a mut PixmanRenderer,
    shown: Shown,
    pulse: Pulse,
}

impl Lit for Remode<'_> {
    type Mode = DrmMode;

    fn fits(&mut self, mode: DrmMode) -> Result<(), Unlit> {
        let _busy = self.pulse.busy(Doing::Testing);
        let surface = &self.screen.surface;
        let on = (
            self.screen.connector,
            self.screen.crtc,
            surface.surface()?.plane(),
        );
        trial::lit_screen(self.drm, self.fd, self.left, on, surface.format(), &mode)
    }

    fn ask(&mut self, mode: DrmMode) -> Result<(), String> {
        self.screen.surface.surface_mut()?.use_mode(mode)
    }

    fn show(&mut self) -> Result<(), String> {
        let (width, height) = self.screen.surface.surface()?.pending_mode().size();
        let size = Size::from((i32::from(width), i32::from(height)));
        let (frames, shown) = (self.screen.frames, self.shown);
        let _busy = self.pulse.busy(Doing::Switching);
        let showed = match &mut self.screen.surface {
            Buffers::Rows(surface) => {
                let cpu = &mut *self.renderer;
                surface.show_the_pending_mode(false, |buffer| {
                    let scene = Scene {
                        frames,
                        shown,
                        size,
                        locked: false,
                        windows: None,
                    };
                    painted(cpu, buffer, &scene).map(drop)
                })
            }
            _ => Err(NOT_IN_PLACE.to_string()),
        };
        showed.map_err(|e| format!("cannot show a frame in the new mode: {e}"))
    }
}

fn sheet_of<A: Allocator>(
    mut allocator: A,
    (width, height): (u32, u32),
    modifiers: &[Modifier],
) -> Result<Dmabuf, String>
where
    A::Buffer: AsDmabuf,
    A::Error: std::fmt::Display,
    <A::Buffer as AsDmabuf>::Error: std::fmt::Display,
{
    allocator
        .create_buffer(width, height, SHEET, modifiers)
        .map_err(|e| format!("cannot make a picture for another card: {e}"))?
        .export()
        .map_err(|e| format!("cannot share a picture with another card: {e}"))
}

fn own_vt() -> Option<i32> {
    std::env::var(OWN_VT).ok()?.parse().ok()
}

fn stall_line(screen: usize, frames: u64, lost: bool, switching: bool, next: &str) -> String {
    if switching && !lost {
        return format!(
            "screen {screen} got no completion for frame {frames} within {} seconds of switching its monitor to its mode; {next}",
            flip::SWITCHING.as_secs()
        );
    }
    if lost {
        format!(
            "screen {screen} has neither the mode it was to get nor a sure hold of the one it had; {next}"
        )
    } else {
        format!("screen {screen} got no completion for frame {frames} within a second; {next}")
    }
}

fn draw(
    screen: &mut Screen,
    cpu: Brush<'_, PixmanRenderer>,
    gl: Option<Brush<'_, GlesRenderer>>,
    (scenery, next): (&Rc<Scenery>, resting::Next),
    windows: Option<&Windows>,
    captures: &mut Captures,
    pulse: &Pulse,
) -> Result<Made, Undrawn> {
    let size = Size::from((screen.width, screen.height));
    screen.surface.holds(scenery.withheld);
    let frame = ToDraw {
        frames: screen.frames,
        size,
        scenery,
        next,
        windows,
        pulse,
    };
    let kept = Kept {
        pictures: &mut screen.pictures,
        lent: &mut screen.lent,
        begun: &mut screen.begun,
        drawn: &mut screen.drawn,
    };
    let switching = !screen.surface.flips();
    let made = match &mut screen.surface {
        Buffers::Rows(surface) => frame.drawn(surface, cpu, kept, captures),
        Buffers::CarriedFromTheCpu(carried) => frame.drawn(carried, cpu, kept, captures),
        Buffers::Gbm(surface) => {
            let gl = gl.ok_or_else(|| Undrawn::Failed(GPU_DRAWING_GONE.to_string()))?;
            frame.drawn(surface, gl, kept, captures)
        }
        Buffers::Fetched(fetched) => {
            let gl = gl.ok_or_else(|| Undrawn::Failed(GPU_DRAWING_GONE.to_string()))?;
            frame.drawn(fetched, gl, kept, captures)
        }
        Buffers::CarriedFromTheCard(carried) => {
            let gl = gl.ok_or_else(|| Undrawn::Failed(GPU_DRAWING_GONE.to_string()))?;
            frame.drawn(carried, gl, kept, captures)
        }
    }?;
    if made.handed == Handed::Over {
        if switching {
            screen.pacer.switched(Instant::now());
        } else {
            screen.pacer.submitted(Instant::now());
        }
    }
    screen.frames = screen.frames.wrapping_add(1);
    screen.shown.frames.drew(pixels(made.size), pixels(size));
    Ok(made)
}

type Only = Option<Rectangle<i32, Physical>>;

trait Target<R> {
    fn takes(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> Only,
    ) -> Result<(Dmabuf, Only), String>;
    fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label));
    fn hands_over(
        &mut self,
        renderer: &mut R,
        done: SyncPoint,
        only: Option<Rectangle<i32, Physical>>,
        pulse: &Pulse,
    ) -> Result<Option<SyncPoint>, Undrawn>;
}

impl<K: dumb::Kind, R> Target<R> for dumb::Surface<K>
where
    <K::Allocator as Allocator>::Error: std::fmt::Display,
    <K::Buffer as AsDmabuf>::Error: std::fmt::Display,
{
    fn takes(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> Only,
    ) -> Result<(Dmabuf, Only), String> {
        self.next_buffer_with(reads)
    }

    fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        self.remembers(says);
    }

    fn hands_over(
        &mut self,
        _: &mut R,
        done: SyncPoint,
        _: Option<Rectangle<i32, Physical>>,
        pulse: &Pulse,
    ) -> Result<Option<SyncPoint>, Undrawn> {
        let switching = !self.flips();
        let handover = if switching {
            gpu::Handover::Modeset
        } else {
            gpu::Handover::Flip {
                takes_fences: self.takes_fences(),
            }
        };
        let fence = match gpu::drawn(&done, handover) {
            gpu::Drawn::Done => None,
            gpu::Drawn::Fenced(fence) => Some(fence),
            gpu::Drawn::Later => return Ok(Some(done)),
        };
        let _busy = switching.then(|| pulse.busy(Doing::Switching));
        self.queue_buffer(fence).map_err(not_shown)?;
        Ok(None)
    }
}

impl Target<GlesRenderer> for Carried<GlesRenderer> {
    fn takes(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> Only,
    ) -> Result<(Dmabuf, Only), String> {
        Ok(self.next_buffer_with(reads))
    }

    fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        self.remembers(says);
    }

    fn hands_over(
        &mut self,
        renderer: &mut GlesRenderer,
        _: SyncPoint,
        only: Option<Rectangle<i32, Physical>>,
        _: &Pulse,
    ) -> Result<Option<SyncPoint>, Undrawn> {
        self.asks(renderer, only)
            .map_err(Undrawn::Failed)
            .and_then(|()| asked(renderer))
            .inspect_err(|_| self.forgets())
    }
}

impl Target<GlesRenderer> for Fetched {
    fn takes(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> Only,
    ) -> Result<(Dmabuf, Only), String> {
        Ok(self.next_buffer_with(reads))
    }

    fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        self.remembers(says);
    }

    fn hands_over(
        &mut self,
        renderer: &mut GlesRenderer,
        _: SyncPoint,
        only: Only,
        _: &Pulse,
    ) -> Result<Option<SyncPoint>, Undrawn> {
        self.copies(renderer, only)
            .map_err(Undrawn::Failed)
            .and_then(|()| asked(renderer))
            .inspect_err(|_| self.forgets())
    }
}

fn asked(renderer: &mut GlesRenderer) -> Result<Option<SyncPoint>, Undrawn> {
    gpu::asked_until(renderer, gpu::fence)
        .map(Some)
        .map_err(|unpainted| match unpainted {
            gpu::Unpainted::Failed(why) => Undrawn::Failed(why),
            gpu::Unpainted::NoFence => Undrawn::NoGpu(gpu::NO_SYNC),
        })
}

impl Target<PixmanRenderer> for Carried<PixmanRenderer> {
    fn takes(
        &mut self,
        reads: impl FnOnce(&mut Memory, &Label) -> Only,
    ) -> Result<(Dmabuf, Only), String> {
        Ok(self.next_buffer_with(reads))
    }

    fn remembers(&mut self, says: impl FnOnce(&mut Memory, &Label)) {
        self.remembers(says);
    }

    fn hands_over(
        &mut self,
        renderer: &mut PixmanRenderer,
        done: SyncPoint,
        only: Option<Rectangle<i32, Physical>>,
        _: &Pulse,
    ) -> Result<Option<SyncPoint>, Undrawn> {
        self.asks(renderer, only)
            .map(|()| Some(done))
            .map_err(Undrawn::Failed)
            .inspect_err(|_| self.forgets())
    }
}

struct ToDraw<'a> {
    frames: u64,
    size: Size<i32, Physical>,
    scenery: &'a Rc<Scenery>,
    next: resting::Next,
    windows: Option<&'a Windows>,
    pulse: &'a Pulse,
}

struct Kept<'a> {
    pictures: &'a mut usize,
    lent: &'a mut Option<gpu::Lent>,
    begun: &'a mut Option<strain::Begun>,
    drawn: &'a mut Option<Unfinished>,
}

impl ToDraw<'_> {
    fn drawn<R: Draws>(
        &self,
        surface: &mut impl Target<R>,
        brush: Brush<'_, R>,
        kept: Kept<'_>,
        captures: &mut Captures,
    ) -> Result<Made, Undrawn>
    where
        R::Error: std::fmt::Display,
        R::TextureId: Clone,
    {
        let ToDraw {
            frames,
            size,
            scenery,
            next,
            windows,
            pulse,
        } = *self;
        let Brush {
            renderer,
            textures,
            canvas,
            mut lent,
        } = brush;
        let on = |windows: &Windows, only| wayland::Onto {
            only,
            ..windows.onto
        };
        let (mut buffer, only) = surface
            .takes(|memory, label| scenery.part_over(memory, label, next))
            .map_err(|e| Undrawn::Failed(format!("cannot get a buffer: {e}")))?;
        let readied = match windows {
            Some(windows) => wayland::imported_beside(
                renderer,
                &windows.pictures,
                &windows.elsewhere,
                textures,
                &on(windows, only),
            ),
            None => wayland::Readied::nothing(),
        };
        pulse.spent(Doing::Loading, textures.takes_loading());
        let onto = windows.map(|windows| on(windows, readied.only));
        let scene = Scene {
            frames,
            shown: scenery.shown,
            size,
            locked: captures.locked,
            windows: onto.map(|onto| (readied.ready.as_slice(), onto)),
        };
        let (done, (drawn, mark)) = renderer.paints(&mut buffer, &scene)?;
        let read_an_app = textures.read_an_app() || drawn.read_an_app;
        *kept.pictures = drawn.pictures;
        if let Some(begun) = kept.begun {
            begun.looks = drawn.blurs || drawn.halos;
            begun.animations = drawn.motion;
        }
        *kept.lent = lent
            .as_mut()
            .and_then(|latest| gpu::Lent::follow(latest, read_an_app, &done, Instant::now()));
        let unshown = readied.left_out.or(drawn.refused);
        let went = Went::of(readied.complete && unshown.is_none(), readied.only);
        surface.remembers(|memory, label| went.leaves(scenery, memory, label));
        let handed = match surface.hands_over(renderer, done, readied.only, pulse)? {
            None => Handed::Over,
            Some(done) => {
                *kept.drawn = Some(Unfinished {
                    done,
                    since: Instant::now(),
                    awaited: None,
                    taken: false,
                });
                Handed::Later
            }
        };
        for wanted in std::mem::take(&mut captures.wanted) {
            let id = wanted.id;
            let taken = renderer.captures(canvas, wanted, captures.at, &scene);
            if let (Ok((Some(drawing), true)), Some(latest)) = (&taken, &mut lent) {
                gpu::Lent::follow(latest, true, drawing.done(), Instant::now());
            }
            captures.taken.push((id, taken.map(|(drawing, _)| drawing)));
        }
        Ok(Made {
            handed,
            size: readied.only.map_or(size, |only| only.size),
            unshown,
            went,
            mark,
            surfaces: drawn.shown,
        })
    }
}

fn pixels(size: Size<i32, Physical>) -> u64 {
    let side = |length: i32| u64::from(length.max(0).unsigned_abs());
    side(size.w).saturating_mul(side(size.h))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Went {
    Well,
    Lacking,
    Mixed,
}

impl Went {
    fn of(complete: bool, only: Option<Rectangle<i32, Physical>>) -> Went {
        match only {
            _ if complete => Went::Well,
            Some(_) => Went::Mixed,
            None => Went::Lacking,
        }
    }

    fn leaves(self, scenery: &Rc<Scenery>, memory: &mut Memory, label: &Label) {
        match self {
            Went::Well => memory.says(label, Rc::clone(scenery)),
            Went::Lacking => {}
            Went::Mixed => memory.forgets(),
        }
    }

    fn rests(
        self,
        rest: &mut Resting<Rc<Scenery>>,
        scenery: Rc<Scenery>,
        now: Instant,
        waiting: Option<u64>,
    ) {
        match self {
            Went::Well | Went::Lacking => rest.drew(scenery, now, waiting),
            Went::Mixed => rest.forget(),
        }
    }
}

struct Made {
    handed: Handed,
    size: Size<i32, Physical>,
    unshown: Option<String>,
    went: Went,
    mark: Mark,
    surfaces: Vec<ObjectId>,
}

struct Scene<'a, T> {
    frames: u64,
    shown: Shown,
    size: Size<i32, Physical>,
    locked: bool,
    windows: Placed<'a, T>,
}

impl<T: Clone> Scene<'_, T> {
    fn composed<R>(&self, frame: &mut R::Frame<'_, '_>) -> Result<(wayland::Drawn, Mark), String>
    where
        R: wayland::Rounds<TextureId = T>,
        R::Error: std::fmt::Display,
    {
        composed::<R>(frame, (self.frames, self.shown, self.size), self.windows)
    }

    fn captured<R>(&self, frame: &mut R::Frame<'_, '_>, pointer: bool) -> Result<bool, String>
    where
        R: wayland::Rounds<TextureId = T>,
        R::Error: std::fmt::Display,
    {
        if self.locked {
            return frame
                .clear(Color32F::BLACK, &[Rectangle::from_size(self.size)])
                .map(|()| false)
                .map_err(|e| format!("cannot clear a captured picture: {e}"));
        }
        paint(frame, self.frames, self.shown, self.size)?;
        match self.windows {
            Some((ready, onto)) => wayland::captured::<R>(frame, ready, onto, pointer),
            None => Ok(false),
        }
    }
}

fn monotonic() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);
    Duration::new(
        u64::try_from(now.tv_sec).unwrap_or(0),
        u32::try_from(now.tv_nsec).unwrap_or(0),
    )
}

fn copied<R>(
    renderer: &mut R,
    buffer: &mut Dmabuf,
    file: &std::fs::File,
    at: u64,
) -> Result<(), String>
where
    R: Renderer + Bind<Dmabuf> + ExportMem,
    R::Error: std::fmt::Display,
{
    let size = buffer.size();
    let target = renderer
        .bind(buffer)
        .map_err(|e| format!("cannot read its last picture: {e}"))?;
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(size), Fourcc::Abgr8888)
        .map_err(|e| format!("cannot copy its last picture: {e}"))?;
    drop(target);
    let pixels = renderer
        .map_texture(&mapping)
        .map_err(|e| format!("cannot read the copy of its last picture: {e}"))?;
    file.write_all_at(pixels, at)
        .map_err(|e| format!("no room for its picture: {e}"))
}

fn painted(
    renderer: &mut PixmanRenderer,
    buffer: &mut Dmabuf,
    scene: &Scene<'_, PixmanTexture>,
) -> Result<(SyncPoint, (wayland::Drawn, Mark)), String> {
    let mut target = renderer
        .bind(buffer)
        .map_err(|e| format!("cannot bind a buffer: {e}"))?;
    let mut frame = renderer
        .render(&mut target, scene.size, Transform::Normal)
        .map_err(|e| format!("cannot start a frame: {e}"))?;
    let drawn = scene.composed::<PixmanRenderer>(&mut frame)?;
    let done = frame
        .finish()
        .map_err(|e| format!("cannot finish a frame: {e}"))?;
    Ok((done, drawn))
}

pub(super) fn lit_by<K: dumb::Kind>(
    drm: &mut DrmDevice,
    (fd, unfreed): (&DrmDeviceFd, &kms::Unfreed),
    (connector, crtc, mode): (connector::Handle, crtc::Handle, &DrmMode),
    offers: impl FnOnce(&FormatSet) -> Result<Vec<Offer>, String>,
    allocator: impl Fn() -> K::Allocator + 'static,
    drawable: impl FnMut(&mut Dmabuf) -> Result<(), String>,
) -> Result<dumb::Surface<K>, String>
where
    <K::Allocator as Allocator>::Error: std::fmt::Display,
    <K::Buffer as AsDmabuf>::Error: std::fmt::Display,
{
    let surface = if drm.is_atomic() {
        Kms::Own(kms::on_card(drm, fd, connector, crtc, *mode, unfreed)?)
    } else {
        Kms::Smithay(
            drm.create_surface(crtc, *mode, &[connector])
                .map_err(|e| e.to_string())?,
        )
    };
    let offered = offers(surface.formats())?;
    dumb::Surface::new(surface, fd.clone(), &offered, allocator, drawable)
}

fn asleep_total(mut read: impl FnMut(ClockId) -> Option<Duration>) -> Option<Duration> {
    (0..CLOCK_READINGS).find_map(|_| {
        let awake_before = read(ClockId::Monotonic)?;
        let with_sleep = read(ClockId::Boottime)?;
        let awake_after = read(ClockId::Monotonic)?;
        adapter::asleep_total(awake_before, with_sleep, awake_after)
    })
}

fn moment(now: Instant) -> idle::Moment {
    (now, since_boot(ClockId::Boottime))
}

fn since_boot(clock: ClockId) -> Option<Duration> {
    let time = clock_gettime(clock);
    let seconds = u64::try_from(time.tv_sec).ok()?;
    let nanos = u32::try_from(time.tv_nsec).ok()?;
    Some(Duration::new(seconds, nanos))
}

pub fn error_kind(error: &DrmError) -> Option<std::io::ErrorKind> {
    match error {
        DrmError::Access(access) => Some(access.source.kind()),
        _ => None,
    }
}

pub fn already_drained(kind: Option<std::io::ErrorKind>) -> bool {
    kind == Some(std::io::ErrorKind::WouldBlock)
}

fn bus(class: &Path, node: &Path) -> String {
    node.file_name()
        .and_then(|name| std::fs::canonicalize(class.join(name).join("device")).ok())
        .unwrap_or_else(|| node.to_path_buf())
        .display()
        .to_string()
}

fn address(class: &Path, node: &Path) -> Option<String> {
    let device = std::fs::canonicalize(class.join(node.file_name()?).join("device")).ok()?;
    Some(device.file_name()?.to_str()?.to_string())
}

fn sockets(class: &Path, node: &Path) -> Vec<(String, String)> {
    let Some(card) = node.file_name().and_then(|name| name.to_str()) else {
        return Vec::new();
    };
    let listed = std::fs::read_dir(class.join(card)).into_iter().flatten();
    listed
        .flatten()
        .filter_map(|socket| {
            let name = socket.file_name();
            let kind = name.to_str()?.strip_prefix(card)?.strip_prefix('-')?;
            let status = std::fs::read_to_string(socket.path().join("status")).ok()?;
            Some((kind.to_string(), status.trim().to_string()))
        })
        .collect()
}

fn hangs_on(class: &Path, node: &Path) -> Hangs {
    let sockets = sockets(class, node);
    let mut used = sockets.iter().filter(|(_, status)| status == "connected");
    Hangs {
        monitor: used.clone().next().is_some(),
        panel: used.any(|(kind, _)| PANELS.iter().any(|panel| kind.starts_with(panel))),
    }
}

fn has_unknown_sockets(class: &Path, node: &Path) -> bool {
    sockets(class, node)
        .iter()
        .any(|(_, status)| status == "unknown")
}

fn left_by_the_firmware(class: &Path, node: &Path) -> bool {
    node.file_name()
        .and_then(|name| std::fs::read_link(class.join(name).join("device/driver")).ok())
        .and_then(|driver| driver.file_name().map(std::ffi::OsStr::to_os_string))
        .is_some_and(|driver| FIRMWARE_PICTURE.iter().any(|name| driver == *name))
}

struct Inventory {
    known: BTreeMap<Dev, PathBuf>,
    named: Option<String>,
}

impl Inventory {
    fn new(
        devices: impl Iterator<Item = (Dev, PathBuf)>,
        named: Option<&DrawingCard>,
    ) -> Inventory {
        Inventory {
            named: named.and_then(|named| match named {
                DrawingCard::Auto => None,
                DrawingCard::At(address) => Some(address.clone()),
            }),
            known: devices.take(CARDS_KNOWN).collect(),
        }
    }

    fn added(&mut self, device: Dev, path: &Path) {
        if self.known.len() < CARDS_KNOWN || self.known.contains_key(&device) {
            self.known.insert(device, path.to_path_buf());
        }
    }

    fn removed(&mut self, device: Dev) {
        self.known.remove(&device);
    }

    fn candidates(
        &self,
        class: &Path,
        primary: Option<&Path>,
        eligible: &[PathBuf],
    ) -> Vec<PathBuf> {
        let found = self.known.values().filter(|path| eligible.contains(path));
        who_draws(
            found
                .map(|path| Candidate {
                    hangs: hangs_on(class, path),
                    named: self.named.is_some() && self.named == address(class, path),
                    started_with: Some(path.as_path()) == primary,
                    card: path.clone(),
                })
                .collect(),
        )
    }

    fn beside(&self, class: &Path, eligible: &[PathBuf]) -> Vec<(Dev, PathBuf)> {
        self.known
            .iter()
            .filter(|(_, path)| eligible.contains(path) && !left_by_the_firmware(class, path))
            .map(|(device, path)| (*device, path.clone()))
            .collect()
    }

    fn passed_over(&self, class: &Path, driven: Option<&Path>) -> Option<String> {
        let driven = address(class, driven?);
        self.named
            .clone()
            .filter(|named| driven.as_ref() != Some(named))
    }

    fn others(
        &self,
        class: &Path,
        driven: Option<&Path>,
        shows: impl Fn(&Path) -> bool,
    ) -> Vec<(String, OtherCard)> {
        self.known
            .values()
            .filter(|path| Some(path.as_path()) != driven)
            .map(|path| {
                let named = address(class, path).unwrap_or_else(|| path.display().to_string());
                let other = if shows(path) {
                    OtherCard::Shows
                } else if hangs_on(class, path).monitor {
                    OtherCard::StaysDark
                } else {
                    OtherCard::Empty
                };
                (named, other)
            })
            .collect()
    }
}

fn first_opened(candidates: &[PathBuf], mut open: impl FnMut(&Path) -> bool) -> bool {
    candidates.iter().any(|path| open(path))
}

fn open_gpu(
    handle: &LoopHandle<'static, State>,
    session: &mut LibSeatSession,
    path: &Path,
    tell: calloop::channel::SyncSender<Answer<DrmMode>>,
    pulse: &Pulse,
) -> Result<Gpu, String> {
    let asking = pulse.busy(Doing::Seat);
    let opened = session.open(
        path,
        OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
    );
    drop(asking);
    let opened = opened.map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let starting = pulse.busy(Doing::Card);
    let driven = (|| {
        let copy = opened
            .try_clone()
            .map_err(|e| format!("cannot hold {}: {e}", path.display()))?;
        let fd = DrmDeviceFd::new(DeviceFd::from(copy));
        let (drm, drm_events) = DrmDevice::new(fd.clone(), false)
            .map_err(|e| format!("cannot drive {}: {e}", path.display()))?;
        let device_id = drm.device_id();
        let events = handle
            .insert_source(drm_events, |event, seen, state| match event {
                DrmEvent::VBlank(crtc) => {
                    let at = seen.as_ref().and_then(|seen| match seen.time {
                        DrmEventTime::Monotonic(at) => Some(at),
                        DrmEventTime::Realtime(_) => None,
                    });
                    state.vblank(crtc, seen.as_ref().map(|seen| seen.sequence), at);
                }
                DrmEvent::Error(error) => {
                    if !already_drained(error_kind(&error)) {
                        state.card.note(&format!("display error: {error}"));
                    }
                }
            })
            .map_err(|e| format!("cannot watch {}: {e}", path.display()))?;
        let retired = Arc::new(AtomicBool::new(false));
        match scan::start(
            fd.clone(),
            bus(Path::new(DRM_CLASS), path),
            tell,
            Arc::clone(&retired),
        ) {
            Ok(scans) => Ok((drm, fd, device_id, events, scans, retired)),
            Err(error) => {
                handle.remove(events);
                Err(error)
            }
        }
    })();
    drop(starting);
    match driven {
        Ok((drm, fd, device_id, events, scans, retired)) => Ok(Gpu {
            path: path.to_path_buf(),
            device_id,
            scans,
            retired,
            events,
            drm,
            fd,
            opened,
            left_by_a_test: Vec::new(),
            unfreed: kms::Unfreed::default(),
            gl: None,
            chosen: gpu::Chosen::Cpu(gpu::AS_ASKED.to_string()),
            recovery: gpu::Recovery::default(),
        }),
        Err(error) => {
            let _busy = pulse.busy(Doing::Seat);
            if let Err(closing) = session.close(opened) {
                return Err(format!(
                    "{error}; and the seat would not take it back: {closing}"
                ));
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_login_and_a_sleep_bach_starts_locked_or_not_at_all() {
        let locks = |slept: Option<u64>, knows_whether_to_lock, clocks| {
            let slept = slept.map(Duration::from_secs);
            let login = SinceTheLogin {
                slept,
                knows_whether_to_lock,
            };
            login.locks(clocks).ok()
        };
        for clocks in [Clocks::Jumped, Clocks::Unread] {
            assert_eq!(locks(Some(0), true, clocks), Some(true));
            assert_eq!(locks(Some(0), false, clocks), None);
            assert_eq!(locks(None, false, clocks), Some(false));
        }
        for knows in [true, false] {
            assert_eq!(locks(Some(0), knows, Clocks::Steady), Some(false));
        }
    }

    #[test]
    fn the_template_of_the_settings_file_says_what_a_closed_lid_does() {
        let shown = crate::settings::template();
        assert!(shown.lid_closed_panel.is_some());
        assert_eq!(
            lit_when_alone(&shown),
            lit_when_alone(&bach_config::Settings::default())
        );
    }

    #[test]
    fn the_template_of_the_settings_file_says_what_stays_under_load() {
        let shown = crate::settings::template();
        assert_eq!(shown.under_load, Some(bach_config::UnderLoad::default()));
    }

    #[test]
    fn at_the_lock_only_a_signal_that_no_key_sends_ends_bach_and_none_ever_stops_it() {
        for locked in [false, true] {
            for signal in [Signal::SIGTERM, Signal::SIGHUP] {
                assert!(ends_bach(signal, locked), "{signal:?} {locked}");
            }
            for signal in [Signal::SIGINT, Signal::SIGQUIT] {
                assert_eq!(ends_bach(signal, locked), !locked, "{signal:?}");
            }
            for signal in [Signal::SIGTSTP, Signal::SIGTTIN, Signal::SIGTTOU] {
                assert!(!ends_bach(signal, locked), "{signal:?} {locked}");
            }
        }
    }

    #[test]
    fn a_screen_is_drawn_in_part_only_when_nothing_but_its_windows_differs() {
        let onto = wayland::Onto::upright(200, 100);
        let scenery = || Scenery {
            windows: Some((wayland::Gist::of(&[], &onto), onto)),
            ..Scenery::bare(Shown {
                ground: Ground::Black,
                ..Shown::default()
            })
        };
        let nothing = Some(Rectangle::default());
        assert_eq!(scenery().changed_since(&scenery()), nothing);
        let changes: [fn(&mut Scenery); 10] = [
            |scene| scene.shown.ground = Ground::Numbered,
            |scene| scene.shown.padlock = 1,
            |scene| scene.shown.dim = 1,
            |scene| scene.shown.turn = Turn::Right,
            |scene| scene.shown.place = Some(2),
            |scene| scene.lock = Some(1),
            |scene| scene.withheld = true,
            |scene| scene.bared = true,
            |scene| scene.windows = None,
            |scene| {
                if let Some((_, onto)) = &mut scene.windows {
                    onto.scale = 2.0;
                }
            },
        ];
        for (at, change) in changes.into_iter().enumerate() {
            let mut other = scenery();
            change(&mut other);
            assert_eq!(other.changed_since(&scenery()), None, "change {at}");
            assert_eq!(scenery().changed_since(&other), None, "change {at}");
        }
        for always in [0, 1, 2, 5] {
            let (mut one, mut other) = (scenery(), scenery());
            changes[always](&mut one);
            changes[always](&mut other);
            assert_eq!(one.changed_since(&other), None, "change {always}");
        }
    }

    #[test]
    fn a_part_in_which_a_picture_is_refused_is_followed_by_a_whole_frame_at_once() {
        let onto = wayland::Onto::upright(200, 100);
        let scenery = Rc::new(Scenery {
            windows: Some((wayland::Gist::of(&[], &onto), onto)),
            ..Scenery::bare(Shown {
                ground: Ground::Black,
                ..Shown::default()
            })
        });
        let now = Instant::now();
        let mut rest = Resting::default();
        let (mut memory, buffers) = (Memory::default(), [Label::default(), Label::default()]);
        let mut draws = |anew: bool, buffer: usize, lost: bool| {
            if anew {
                rest.forget();
            }
            let next = rest.next(&scenery, now);
            if next == resting::Next::Rest {
                return (next, None);
            }
            let label = &buffers[buffer];
            let only = scenery.part_over(&mut memory, label, next);
            let went = Went::of(!lost, only);
            went.leaves(&scenery, &mut memory, label);
            went.rests(&mut rest, Rc::clone(&scenery), now, None);
            (next, only)
        };
        let (draw, rests) = (resting::Next::Draw, resting::Next::Rest);
        let nothing = Some(Rectangle::default());
        assert_eq!(draws(true, 0, false), (draw, None));
        assert_eq!(draws(true, 1, false), (draw, None));
        assert_eq!(draws(true, 0, true), (draw, nothing));
        assert_eq!(draws(false, 1, false), (draw, None));
        assert_eq!(draws(false, 0, false), (rests, None));
        assert_eq!(draws(true, 0, true), (draw, None));
        assert_eq!(draws(false, 1, false), (rests, None));
        assert_eq!(draws(true, 0, false), (draw, None));
        assert_eq!(draws(true, 1, false), (draw, nothing));
    }

    #[test]
    fn a_buffer_from_before_a_lock_is_drawn_whole_after_it() {
        let onto = wayland::Onto::upright(200, 100);
        let scenery = |lock| {
            Rc::new(Scenery {
                lock,
                windows: Some((wayland::Gist::of(&[], &onto), onto)),
                ..Scenery::bare(Shown {
                    ground: Ground::Black,
                    ..Shown::default()
                })
            })
        };
        let (mut memory, buffers) = (Memory::default(), [Label::default(), Label::default()]);
        let mut draws = |lock, buffer: usize, next| {
            let (scenery, label) = (scenery(lock), &buffers[buffer]);
            let part = scenery.part_over(&mut memory, label, next);
            memory.says(label, scenery);
            part.is_some()
        };
        let (draw, again) = (resting::Next::Draw, resting::Next::Again);
        assert_eq!([0, 1].map(|at| draws(None, at, draw)), [false, false]);
        assert_eq!([0, 1].map(|at| draws(None, at, draw)), [true, true]);
        assert!(!draws(None, 0, again) && draws(None, 0, draw));
        assert!(!draws(Some(1), 1, draw));
        assert_eq!([0, 1].map(|at| draws(None, at, draw)), [false, false]);
        assert_eq!([0, 1].map(|at| draws(None, at, draw)), [true, true]);
    }

    #[test]
    fn a_spot_whose_screen_is_not_lit_counts_as_held_for_the_window_manager() {
        let spot = |place: u64| Spot {
            place: PlaceId(place),
            at: bach_model::Point { x: 0, y: 0 },
            size: bach_model::Size {
                width: 10,
                height: 10,
            },
        };
        let desk = [spot(1), spot(2), spot(3)];
        assert_eq!(unlit(&desk, &[1, 2, 3], &[]), Vec::<u64>::new());
        assert_eq!(unlit(&desk, &[1, 3], &[]), [2]);
        assert_eq!(unlit(&desk, &[1, 3], &[PlaceId(2), PlaceId(4)]), [2, 4]);
        assert_eq!(unlit(&desk, &[1, 2, 3], &[PlaceId(4)]), [4]);
    }

    #[test]
    fn a_screen_that_mirrors_shows_the_place_and_the_size_of_what_it_copies_with_its_own_turn_and_flip()
     {
        let on = |card, connector| Socket {
            card: CardId(card),
            connector: ConnectorId(connector),
        };
        let (seven, eight) = (on(1, 7), on(1, 8));
        let places = BTreeMap::from([(seven, 1), (eight, 2), (on(2, 7), 3)]);
        let turns = BTreeMap::from([(eight, Turn::Right)]);
        let flips = BTreeSet::from([eight]);
        let picture = bach_model::Size {
            width: 1920,
            height: 1080,
        };
        let copied = Copied {
            place: PlaceId(1),
            picture,
        };
        let copies = BTreeMap::from([(eight, copied)]);
        assert_eq!(
            shown_on(&places, &turns, &flips, &copies, Ground::Numbered, seven),
            Shown {
                place: Some(1),
                turn: Turn::Upright,
                flipped: false,
                copied: None,
                ground: Ground::Numbered,
                padlock: 0,
                help: None,
                dim: 0,
            }
        );
        assert_eq!(
            shown_on(&places, &turns, &flips, &copies, Ground::Numbered, eight),
            Shown {
                place: Some(1),
                turn: Turn::Right,
                flipped: true,
                copied: Some(picture),
                ground: Ground::Numbered,
                padlock: 0,
                help: None,
                dim: 0,
            }
        );
        assert_eq!(
            shown_on(
                &places,
                &turns,
                &flips,
                &BTreeMap::new(),
                Ground::Numbered,
                eight
            ),
            Shown {
                place: Some(2),
                turn: Turn::Right,
                flipped: true,
                copied: None,
                ground: Ground::Numbered,
                padlock: 0,
                help: None,
                dim: 0,
            }
        );
        assert_eq!(
            shown_on(&places, &turns, &flips, &copies, Ground::Numbered, on(1, 9)),
            Shown::default()
        );
        assert_eq!(
            shown_on(&places, &turns, &flips, &copies, Ground::Black, on(1, 9)),
            Shown {
                ground: Ground::Black,
                ..Shown::default()
            }
        );
        let spot = Spot {
            place: PlaceId(1),
            at: bach_model::Point::default(),
            size: picture,
        };
        let answers = |copies: &BTreeMap<Socket, Copied>, socket| {
            shown_on(&places, &turns, &flips, copies, Ground::Numbered, socket).answers_for(spot)
        };
        assert_eq!(answers(&copies, seven), Some(spot));
        assert_eq!(answers(&copies, eight), None);
        assert_eq!(answers(&BTreeMap::new(), eight), Some(spot));
        assert_eq!(
            shown_on(&places, &turns, &flips, &copies, Ground::Numbered, on(2, 7)).place,
            Some(3)
        );
    }

    #[test]
    fn a_locked_screen_never_shows_bach_s_own_numbers() {
        for plain in [false, true] {
            assert_eq!(ground(Some(1), plain), Ground::Black);
        }
        assert_eq!(ground(None, true), Ground::Black);
        assert_eq!(ground(None, false), Ground::Numbered);
    }

    #[test]
    fn only_a_card_the_watcher_knows_and_the_seat_still_has_is_a_candidate_primary_first() {
        let path = |n: u64| PathBuf::from(format!("/dev/dri/card{n}"));
        let mut inventory =
            Inventory::new([(1, path(1)), (0, path(0)), (2, path(2))].into_iter(), None);
        let nothing = Path::new("/nothing");
        let seat = [path(0), path(1), path(2), path(5)];
        assert_eq!(
            inventory.candidates(nothing, None, &seat),
            vec![path(0), path(1), path(2)]
        );
        assert_eq!(
            inventory.candidates(nothing, Some(&path(2)), &seat),
            vec![path(2), path(0), path(1)]
        );
        assert_eq!(
            inventory.candidates(nothing, Some(&path(1)), &[path(1), path(2)]),
            vec![path(1), path(2)]
        );
        assert_eq!(
            inventory.candidates(nothing, None, &[path(5)]),
            Vec::<PathBuf>::new()
        );
        inventory.removed(0);
        inventory.removed(1);
        assert_eq!(
            inventory.candidates(nothing, Some(&path(1)), &seat),
            vec![path(2)]
        );
        inventory.added(3, &path(3));
        assert_eq!(
            inventory.candidates(nothing, None, &[path(2), path(3)]),
            vec![path(2), path(3)]
        );
    }

    #[test]
    fn what_hangs_on_a_card_and_its_address_decide_which_one_is_tried_first() {
        let base = std::env::temp_dir().join(format!("bach-cards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let class = base.join("class");
        let has = |card: &str, address: &str, sockets: &[(&str, &str)]| {
            let device = base.join("devices").join(address);
            std::fs::create_dir_all(&device).unwrap();
            std::fs::create_dir_all(class.join(card)).unwrap();
            std::os::unix::fs::symlink(&device, class.join(card).join("device")).unwrap();
            for (socket, status) in sockets {
                let socket = class.join(card).join(format!("{card}-{socket}"));
                std::fs::create_dir_all(&socket).unwrap();
                std::fs::write(socket.join("status"), format!("{status}\n")).unwrap();
            }
        };
        let empty = ("eDP-2", "disconnected");
        has("card0", "0000:01:00.0", &[("DP-6", "connected"), empty]);
        has("card1", "0000:00:02.0", &[("eDP-1", "connected")]);
        has("card2", "0000:0f:00.0", &[("DP-1", "unknown")]);

        let path = |n: u64| PathBuf::from(format!("/dev/dri/card{n}"));
        let all = [path(0), path(1), path(2)];
        let tried = |named: Option<DrawingCard>| {
            let known = (0..3).map(|n| (n, path(n)));
            Inventory::new(known, named.as_ref()).candidates(&class, Some(&path(2)), &all)
        };
        let at = |address: &str| Some(DrawingCard::At(address.to_string()));
        assert_eq!(tried(None), [path(1), path(0), path(2)]);
        assert_eq!(tried(Some(DrawingCard::Auto)), tried(None));
        assert_eq!(tried(at("0000:02:00.0")), tried(None));
        assert_eq!(tried(at("0000:01:00.0")), [path(0), path(1), path(2)]);
        let passed_over = |named: Option<DrawingCard>| {
            Inventory::new(std::iter::empty(), named.as_ref()).passed_over(&class, Some(&path(1)))
        };
        assert_eq!(passed_over(None), None);
        assert_eq!(passed_over(at("0000:00:02.0")), None);
        assert_eq!(
            passed_over(at("0000:01:00.0")),
            Some("0000:01:00.0".to_string())
        );
        assert_eq!(
            Inventory::new((0..3).map(|n| (n, path(n))), None).others(
                &class,
                Some(&path(1)),
                |_| false
            ),
            [
                ("0000:01:00.0".to_string(), OtherCard::StaysDark),
                ("0000:0f:00.0".to_string(), OtherCard::Empty)
            ]
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_card_that_cannot_be_opened_gives_way_to_the_next_one() {
        let path = |n: u64| PathBuf::from(format!("/dev/dri/card{n}"));
        let mut tried = Vec::new();
        let opened = first_opened(&[path(0), path(1), path(2)], |candidate| {
            tried.push(candidate.to_path_buf());
            candidate == path(1)
        });
        assert!(opened);
        assert_eq!(tried, vec![path(0), path(1)]);
        assert!(!first_opened(&[path(0)], |_| false));
        assert!(!first_opened(&[], |_| true));
    }

    #[test]
    fn the_inventory_keeps_a_bounded_number_of_cards() {
        let mut inventory = Inventory::new(std::iter::empty(), None);
        for n in 0..100 {
            inventory.added(n, Path::new("/dev/dri/card"));
        }
        assert_eq!(inventory.known.len(), CARDS_KNOWN);
    }

    #[test]
    fn a_screen_that_is_lost_is_not_said_to_wait_for_a_frame() {
        assert_eq!(
            stall_line(2, 77, false, false, "Bach waits for it another second"),
            "screen 2 got no completion for frame 77 within a second; Bach waits for it another second"
        );
        assert_eq!(
            stall_line(2, 77, true, false, "it is switched off and set up again"),
            "screen 2 has neither the mode it was to get nor a sure hold of the one it had; it is switched off and set up again"
        );
    }

    #[test]
    fn a_screen_whose_monitor_never_finished_switching_says_how_long_it_was_given() {
        assert_eq!(
            stall_line(1, 0, false, true, "it is switched off and set up again"),
            "screen 1 got no completion for frame 0 within 5 seconds of switching its monitor to its mode; it is switched off and set up again"
        );
    }

    #[test]
    fn reading_an_already_drained_device_is_not_a_display_error() {
        assert!(already_drained(Some(std::io::ErrorKind::WouldBlock)));
        assert!(!already_drained(Some(std::io::ErrorKind::PermissionDenied)));
        assert!(!already_drained(None));
    }

    #[test]
    fn the_kernels_clocks_tell_how_long_the_machine_has_slept() {
        let readings: Vec<Duration> = (0..100).filter_map(|_| asleep_total(since_boot)).collect();
        let first = readings.first().copied().unwrap();
        let last = readings.last().copied().unwrap();
        assert!(last.abs_diff(first) < Duration::from_millis(50));
    }

    #[test]
    fn the_clock_that_counts_sleep_is_read_between_two_readings_of_the_one_that_stops() {
        let ms = Duration::from_millis;
        let mut asked = Vec::new();
        let mut answers = vec![ms(5_000), ms(65_000), ms(5_000)].into_iter();
        let total = asleep_total(|clock| {
            asked.push(clock);
            answers.next()
        });
        assert_eq!(total, Some(ms(60_000)));
        assert_eq!(
            asked,
            vec![ClockId::Monotonic, ClockId::Boottime, ClockId::Monotonic]
        );

        let mut answers = vec![ms(5_000), ms(65_000)].into_iter();
        assert_eq!(asleep_total(|_| answers.next()), None);
    }

    #[test]
    fn a_reading_broken_by_a_pause_is_taken_again_at_most_twice() {
        let ms = Duration::from_millis;
        let paused = [ms(5_000), ms(65_000), ms(5_060)];
        let whole = [ms(5_060), ms(65_060), ms(5_060)];
        let mut answers = paused.into_iter().chain(paused).chain(whole);
        assert_eq!(asleep_total(|_| answers.next()), Some(ms(60_000)));

        let mut asked = 0;
        let mut answers = paused.into_iter().cycle();
        let total = asleep_total(|_| {
            asked += 1;
            answers.next()
        });
        assert_eq!(total, None);
        assert_eq!(asked, 9);
    }

    #[test]
    fn a_number_from_the_model_becomes_a_hardware_handle_again() {
        let crtc: Option<crtc::Handle> = handle(41);
        assert_eq!(crtc.map(u32::from), Some(41));
        let none: Option<connector::Handle> = handle(0);
        assert!(none.is_none());
    }

    #[test]
    fn a_card_is_named_by_where_it_sits_on_the_bus() {
        let root = std::env::temp_dir().join(format!("bach-bus-{}", std::process::id()));
        let device = root.join("devices/pci0000:00/0000:00:02.0");
        let class = root.join("class/drm");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::create_dir_all(class.join("card1")).unwrap();
        std::os::unix::fs::symlink(&device, class.join("card1/device")).unwrap();
        let expected = device.canonicalize().unwrap().display().to_string();
        let named = bus(&class, Path::new("/dev/dri/card1"));
        let unknown = bus(&class, Path::new("/dev/dri/card9"));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(named, expected);
        assert_eq!(unknown, "/dev/dri/card9");
    }
}

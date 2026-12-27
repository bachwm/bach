pub mod carrying;
mod dragging;
pub mod dwindle;
pub mod finding;
pub mod geometry;
mod gripping;
mod homes;
pub mod keys;
mod leading;
pub mod master;
pub mod names;
mod note;
mod overview;
mod pads;
mod places;
pub mod rules;
pub mod state;
pub mod strip;
mod swallow;
mod swiping;
mod switch;
pub mod tags;

pub use bach_config::wm::{Layout, Motion, PassStyle, Showing, ToastPlace};
pub use carrying::Mark;
pub use homes::HOMES_MOST;
pub use note::{NOTE_MOST, NOTE_PART};
pub use overview::{Backdrop, Card, CardsRun, Stage, Zoom};

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use carrying::IN_HAND;
use dragging::Dragging;
use dwindle::Dwindle;
use finding::UNLIT;
use geometry::{
    Dir, EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, Rect, beyond, in_the_way, near_edge,
    opposite, past,
};
use homes::Homes;
use keys::{Act, Action, BindingId, Bindings, DEFAULT_MODE, Drag, FLOAT_STEP, RESIZE_STEP, SHIFT};
use leading::Leads;
use pads::{Call, FIRST_SPOT, Summoned};
use places::{Places, Whose};
use rules::{Looks, Place, Rule, Seen, Spot, Wanted};
use tags::CardLook;

pub use homes::joined as homes_joined;
pub use places::joined as places_joined;
pub use swiping::{Row, View};

pub const MAX_WORKSPACE: u32 = 256;
pub const SMALLEST_FLOAT: i32 = 50;
pub const KEPT_IN_VIEW: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutputId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub modifier: u32,
    pub gaps_inner: i32,
    pub gaps_outer: i32,
    pub look: Look,
    pub looks: Looks,
    pub usual_glow: Halo,
    pub stage: Stage,
    pub motion: Motion,
    pub animations: Animations,
    pub focus_follows_mouse: bool,
    pub mouse_follows_focus: bool,
    pub layout: Layout,
    pub layouts: BTreeMap<u32, Layout>,
    pub ties: BTreeMap<u32, String>,
    pub back_and_forth: bool,
    pub workspace_swipe: Option<u32>,
    pub overview_swipe: Option<u32>,
    pub overview_layouts: Option<Showing>,
    pub toast: Option<Toast>,
    pub rules: Vec<Rule>,
    pub autostart: Vec<Vec<String>>,
    pub autostart_always: Vec<Vec<String>>,
    pub scratchpads: BTreeMap<String, Vec<String>>,
    pub bindings: Bindings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toast {
    pub show: Showing,
    pub all: bool,
    pub at: ToastPlace,
    pub ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct News {
    pub toast: Toast,
    pub layout: Layout,
    pub on: OutputId,
}

impl Toast {
    pub const USUAL: Toast = Toast {
        show: Showing::Both,
        all: false,
        at: ToastPlace::BottomLeft,
        ms: 1200,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shade {
    pub from: u32,
    pub to: u32,
}

impl Shade {
    pub const fn plain(color: u32) -> Shade {
        Shade {
            from: color,
            to: color,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dress {
    pub focused: Shade,
    pub other: Shade,
    pub glow: u32,
    pub stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Border {
    pub width: u32,
    pub focused: Shade,
    pub other: Shade,
    pub angle: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Halo {
    pub size: u32,
    pub color: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opacity {
    pub focused: u32,
    pub other: u32,
}

impl Opacity {
    pub const OWN: Opacity = Opacity {
        focused: 100,
        other: 100,
    };
}

impl Default for Opacity {
    fn default() -> Opacity {
        Opacity::OWN
    }
}

impl Halo {
    pub const NONE: Halo = Halo {
        size: 0,
        color: 0,
        x: 0,
        y: 0,
    };
    pub const SHADOW: Halo = Halo {
        size: 20,
        color: 0x6600_0000,
        x: 0,
        y: 4,
    };
    pub const GLOW: Halo = Halo {
        size: 12,
        color: 0x994c_7899,
        x: 0,
        y: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Spring { ms: u32, bounce: u32 },
    Curve { ms: u32, ease: [i32; 4] },
}

impl Pace {
    pub const EASE: [i32; 4] = [50, 900, 100, 1050];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Fade,
    Pop { share: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animations {
    pub moves: Option<Pace>,
    pub open: Option<Pace>,
    pub opens: Style,
    pub close: Option<Pace>,
    pub closes: Style,
    pub fade: Option<Pace>,
    pub border_color: Option<Pace>,
    pub workspace: Option<Pace>,
    pub passes: PassStyle,
}

impl Animations {
    pub const POPS: u32 = 80;
    pub const NONE: Animations = Animations {
        moves: None,
        open: None,
        opens: Style::Fade,
        close: None,
        closes: Style::Fade,
        fade: None,
        border_color: None,
        workspace: None,
        passes: PassStyle::Slide,
    };
    pub const USUAL: Animations = Animations {
        moves: Some(Pace::Spring {
            ms: 300,
            bounce: 10,
        }),
        open: Some(Pace::Spring {
            ms: 300,
            bounce: 10,
        }),
        opens: Style::Pop {
            share: Animations::POPS,
        },
        close: Some(Pace::Spring { ms: 300, bounce: 0 }),
        closes: Style::Pop {
            share: Animations::POPS,
        },
        fade: Some(Pace::Spring { ms: 300, bounce: 0 }),
        border_color: Some(Pace::Spring { ms: 500, bounce: 0 }),
        workspace: None,
        passes: PassStyle::Slide,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub border: Border,
    pub corners: u32,
    pub shadow: Halo,
    pub glow: Halo,
    pub opacity: Opacity,
    pub dimming: u32,
    pub blur: u32,
    pub real_blur: bool,
}

impl Look {
    pub const I3: Look = Look {
        border: Border::I3,
        corners: CORNERS,
        shadow: Halo::NONE,
        glow: Halo::NONE,
        opacity: Opacity::OWN,
        dimming: 0,
        blur: BLUR,
        real_blur: false,
    };

    fn bare(self) -> Look {
        Look {
            border: self.border.of_width(0),
            corners: 0,
            shadow: Halo::NONE,
            glow: Halo::NONE,
            opacity: Opacity::OWN,
            dimming: 0,
            blur: 0,
            real_blur: false,
        }
    }

    fn in_hand(self) -> Look {
        let of_all = |share: u32| share.min(100) * IN_HAND / 100;
        Look {
            border: Border {
                other: self.border.focused,
                ..self.border
            },
            opacity: Opacity {
                focused: of_all(self.opacity.focused),
                other: of_all(self.opacity.focused),
            },
            ..self
        }
    }

    fn fitting(self, tile: Rect) -> Look {
        Look {
            border: self.border.of_width(self.border.fitting(tile)),
            ..self
        }
    }
}

pub const BORDER_MOST: u32 = 32;
pub const CORNERS: u32 = 8;
pub const BLUR: u32 = 8;

impl Border {
    pub const I3: Border = Border {
        width: 2,
        focused: Shade::plain(0xff4c_7899),
        other: Shade::plain(0xff33_3333),
        angle: 45,
    };

    fn of_width(self, width: u32) -> Border {
        Border { width, ..self }
    }

    fn around(self) -> i32 {
        i32::try_from(self.width.min(BORDER_MOST)).unwrap_or(0)
    }

    fn fitting(self, tile: Rect) -> u32 {
        let room = tile.width.min(tile.height).saturating_sub(1) / 2;
        let room = u32::try_from(room.max(0)).unwrap_or(0);
        self.width.min(BORDER_MOST).min(room)
    }
}

impl Settings {
    pub fn i3(terminal: Vec<String>) -> Settings {
        Settings {
            modifier: keys::LOGO,
            gaps_inner: 5,
            gaps_outer: 10,
            look: Look::I3,
            looks: Looks::default(),
            usual_glow: Halo::GLOW,
            stage: Stage::DARK,
            motion: Motion::Full,
            animations: Animations::USUAL,
            focus_follows_mouse: true,
            mouse_follows_focus: true,
            layout: Layout::Dwindle,
            layouts: BTreeMap::new(),
            ties: BTreeMap::new(),
            back_and_forth: false,
            workspace_swipe: Some(3),
            overview_swipe: Some(4),
            overview_layouts: Some(Showing::Both),
            toast: Some(Toast::USUAL),
            rules: Vec::new(),
            autostart: Vec::new(),
            autostart_always: Vec::new(),
            scratchpads: BTreeMap::new(),
            bindings: Bindings::i3(keys::LOGO, terminal),
        }
    }

    pub fn wears(&mut self, dress: Dress) {
        self.usual_glow = Halo {
            color: dress.glow,
            ..Halo::GLOW
        };
        let usual = Look {
            border: Border {
                focused: dress.focused,
                other: dress.other,
                ..Look::I3.border
            },
            ..Look::I3
        };
        self.look = rules::over(&self.looks, usual, self.usual_glow);
        self.stage = dress.stage;
    }

    fn moving(&self) -> Animations {
        match self.motion {
            Motion::Full => self.animations,
            Motion::Reduced => Animations {
                moves: None,
                opens: Style::Fade,
                closes: Style::Fade,
                passes: PassStyle::Fade,
                ..self.animations
            },
            Motion::Off => Animations::NONE,
        }
    }

    pub fn look(&self) -> Look {
        Look {
            real_blur: self.look.real_blur && self.look.blur > 0,
            ..self.look
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Spawn(Vec<String>),
    SpawnWhileLocked(Vec<String>),
    SpawnForPad(String, Vec<String>),
    Close(WindowId),
    Kill(WindowId),
    Mode(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manage {
    pub sizes: Vec<(WindowId, i32, i32)>,
    pub fullscreen: Vec<(WindowId, bool)>,
    pub maximized: Vec<(WindowId, bool)>,
    pub tiled: Vec<(WindowId, u32)>,
    pub focus: Option<Option<WindowId>>,
    pub keys: Vec<(BindingId, bool)>,
    pub buttons: Vec<(usize, bool)>,
    pub drag: Vec<bool>,
    pub default_output: Option<OutputId>,
    pub watch: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerTo {
    Window(WindowId),
    Output(OutputId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceView {
    pub number: u32,
    pub name: String,
    pub output: Option<OutputId>,
    pub active: bool,
    pub urgent: bool,
    pub spare: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Render {
    pub positions: Vec<(WindowId, i32, i32)>,
    pub shown: Vec<(WindowId, bool)>,
    pub stack: Option<Vec<WindowId>>,
    pub workspaces: Vec<WorkspaceView>,
    pub window_workspaces: Vec<(WindowId, Option<u32>)>,
    pub borders: Vec<(WindowId, Border)>,
    pub corners: Vec<(WindowId, u32)>,
    pub shadows: Vec<(WindowId, Halo)>,
    pub glows: Vec<(WindowId, Halo)>,
    pub opacities: Vec<(WindowId, Opacity)>,
    pub dimmings: Vec<(WindowId, u32)>,
    pub blurs: Vec<(WindowId, u32)>,
    pub apps_blur: Option<u32>,
    pub real_blurs: Vec<(WindowId, bool)>,
    pub kept: Vec<(WindowId, Option<OutputId>)>,
    pub apps_real_blur: Option<bool>,
    pub animations: Option<Animations>,
    pub views: Vec<(OutputId, View)>,
    pub rows: Vec<(OutputId, Row)>,
    pub zooms: Vec<(OutputId, Zoom)>,
    pub cards: Vec<(u32, Card)>,
    pub card_looks: Vec<(u32, CardLook)>,
    pub marks: Vec<(WindowId, Option<Mark>)>,
    pub lights: Vec<(WindowId, usize, Option<Mark>)>,
    pub cards_run: Vec<(OutputId, CardsRun)>,
    pub backdrop: Option<Backdrop>,
    pub again: bool,
    pub pointer: Option<PointerTo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Sent {
    size: Option<(i32, i32)>,
    fullscreen: bool,
    maximized: bool,
    edges: u32,
    shown: Option<bool>,
    position: Option<(i32, i32)>,
    workspace: Option<u32>,
    border: Option<Border>,
    corners: Option<u32>,
    shadow: Halo,
    glow: Halo,
    opacity: Opacity,
    dimming: u32,
    blur: u32,
    real_blur: bool,
    kept: Option<OutputId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Window {
    app_id: Option<String>,
    title: Option<String>,
    parent: Option<WindowId>,
    min: (i32, i32),
    max: (i32, i32),
    size: (i32, i32),
    placed: bool,
    stowed: bool,
    crossed: Option<Crossed>,
    pad: Option<String>,
    x11: bool,
    process: Option<u32>,
    started_by: Vec<u32>,
    behind: Option<WindowId>,
    swallows: bool,
    at_startup: bool,
    look: Option<Look>,
    floating: bool,
    float_at: Option<Rect>,
    share: Option<i32>,
    spot: Option<Spot>,
    unsure: bool,
    remembered: Option<Whose>,
    fullscreen: bool,
    maximized: bool,
    fake_fullscreen: bool,
    pinned: bool,
    pin_waits: bool,
    pinned_home: Option<String>,
    workspace: u32,
    urgent: bool,
    asked: u64,
    chosen: bool,
    activate: bool,
    asked_fullscreen: Option<bool>,
    asked_maximized: Option<bool>,
    number: Option<u64>,
    sent: Sent,
    sent_before: Option<Sent>,
    late: Option<(i32, i32)>,
}

impl Window {
    fn seen(&self) -> Seen<'_> {
        Seen {
            app_id: self.app_id.as_deref().unwrap_or_default(),
            title: self.title.as_deref().unwrap_or_default(),
            dialog: self.parent.is_some(),
            x11: self.x11,
            at_startup: self.at_startup,
        }
    }

    fn waits_for_a_place(&self) -> bool {
        self.placed && self.floating && (self.float_at.is_none() || self.unsure)
    }

    fn own_size(&self) -> Option<(i32, i32)> {
        Some(self.size).filter(|size| size.0 > 0 && size.1 > 0)
    }

    fn stands_by_itself(&self) -> bool {
        self.placed && self.floating && !self.chosen
    }

    fn sent_again(&mut self, id: WindowId, before: &Sent, plan: &mut Manage) {
        if let Some((width, height)) = before.size
            && self.sent.size != before.size
        {
            self.sent.size = before.size;
            plan.sizes.push((id, width, height));
        }
        if self.sent.fullscreen != before.fullscreen {
            self.sent.fullscreen = before.fullscreen;
            plan.fullscreen.push((id, before.fullscreen));
        }
        if self.sent.maximized != before.maximized {
            self.sent.maximized = before.maximized;
            plan.maximized.push((id, before.maximized));
        }
        if self.sent.edges != before.edges {
            self.sent.edges = before.edges;
            plan.tiled.push((id, before.edges));
        }
    }

    fn stands_by_hand(&mut self, rect: Option<Rect>) {
        self.float_at = rect;
        self.spot = None;
        self.unsure = false;
        self.chosen = true;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Output {
    rect: Rect,
    free: Option<Rect>,
    shown: Option<u32>,
    before: Option<u32>,
    identity: Option<String>,
    given: Option<String>,
    held: bool,
}

impl Output {
    fn shows(&self) -> bool {
        self.shown.is_some()
    }

    fn goes_by(&self, name: &str) -> bool {
        self.given.as_deref() == Some(name) || self.identity.as_deref() == Some(name)
    }

    fn room(&self) -> Rect {
        self.free
            .map(|free| free.moved(self.rect.x, self.rect.y).within(self.rect))
            .filter(|room| !room.is_empty())
            .unwrap_or(self.rect)
    }
}

type Asked = Vec<(WindowId, Option<bool>, Option<bool>)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Workspace {
    output: Option<OutputId>,
    home: Option<String>,
    by_hand: bool,
    by_hand_named: Option<String>,
    front: bool,
    tree: Dwindle,
    floats: Vec<WindowId>,
    history: Vec<WindowId>,
    layout: Option<Layout>,
    share: Option<i32>,
    eye: strip::Eye,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement {
    rect: Option<Rect>,
    home: Option<Rect>,
    edges: u32,
    look: Look,
    output: OutputId,
    kept: bool,
}

impl Placement {
    fn tile(&self) -> Option<Rect> {
        let border = self.look.border.around();
        Some(self.rect?.inset(border.saturating_neg()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Crossed {
    home: OutputId,
    back: Dir,
    workspace: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wm {
    settings: Settings,
    new_layout: Option<Layout>,
    windows: BTreeMap<WindowId, Window>,
    outputs: BTreeMap<OutputId, Output>,
    main: Option<OutputId>,
    workspaces: BTreeMap<u32, Workspace>,
    focused_output: Option<OutputId>,
    mode: String,
    pointer_over: Option<WindowId>,
    drag: Option<Dragging>,
    grip: Option<gripping::Grip>,
    drag_sent: bool,
    focus_sent: Option<Option<WindowId>>,
    default_sent: Option<OutputId>,
    keys_enabled: BTreeSet<BindingId>,
    buttons_enabled: BTreeSet<usize>,
    stack_sent: Vec<WindowId>,
    apps_blur_sent: u32,
    apps_real_blur_sent: bool,
    animations_sent: Animations,
    placements: BTreeMap<WindowId, Placement>,
    asks: u64,
    left_in: Option<u32>,
    adrift: BTreeSet<u32>,
    here: Option<u32>,
    previous: Option<u32>,
    known: Homes,
    recalled: BTreeMap<u32, String>,
    restoring: Option<note::Snapshot>,
    starting_up: bool,
    places: Places,
    shelf: Vec<WindowId>,
    now: Duration,
    calls: BTreeMap<String, Call>,
    summoned: Vec<Summoned>,
    releasing: bool,
    recent: Vec<WindowId>,
    passed: Option<switch::Passed>,
    switch: Option<switch::Switch>,
    pressed_with: u32,
    watch_sent: u32,
    names: BTreeMap<u32, String>,
    swipe: Option<swiping::Swipe>,
    view_sent: Option<(OutputId, View)>,
    thrown: Option<(OutputId, i32)>,
    row_thrown: Option<(OutputId, i32)>,
    overview: overview::Overview,
    press: Option<carrying::Press>,
    mark_sent: Option<(WindowId, Mark)>,
    lights_sent: [Option<(WindowId, Mark)>; 2],
    leads: Leads,
}

impl Wm {
    pub fn new(settings: Settings) -> Wm {
        Wm {
            new_layout: None,
            settings,
            windows: BTreeMap::new(),
            outputs: BTreeMap::new(),
            main: None,
            workspaces: BTreeMap::new(),
            focused_output: None,
            mode: DEFAULT_MODE.to_string(),
            pointer_over: None,
            drag: None,
            grip: None,
            drag_sent: false,
            focus_sent: None,
            default_sent: None,
            keys_enabled: BTreeSet::new(),
            buttons_enabled: BTreeSet::new(),
            stack_sent: Vec::new(),
            apps_blur_sent: 0,
            apps_real_blur_sent: false,
            animations_sent: Animations::NONE,
            placements: BTreeMap::new(),
            asks: 0,
            left_in: None,
            adrift: BTreeSet::new(),
            here: None,
            previous: None,
            known: Homes::default(),
            recalled: BTreeMap::new(),
            restoring: None,
            starting_up: false,
            places: Places::default(),
            shelf: Vec::new(),
            now: Duration::ZERO,
            calls: BTreeMap::new(),
            summoned: Vec::new(),
            releasing: false,
            recent: Vec::new(),
            passed: None,
            switch: None,
            pressed_with: 0,
            watch_sent: 0,
            names: BTreeMap::new(),
            swipe: None,
            view_sent: None,
            thrown: None,
            row_thrown: None,
            overview: overview::Overview::default(),
            press: None,
            mark_sent: None,
            lights_sent: [None; 2],
            leads: Leads::default(),
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn settings_changed(&mut self, settings: Settings) -> Vec<Order> {
        self.switch_ends();
        self.swipe_ends();
        if settings.bindings != self.settings.bindings {
            self.keys_enabled.clear();
            self.buttons_enabled.clear();
        }
        self.calls.retain(|pad, _| {
            let ruled = |rule: &Rule| matches!(&rule.wanted.place, Some(Place::Scratchpad(name)) if name == pad);
            settings.scratchpads.get(pad) == self.settings.scratchpads.get(pad)
                && settings.rules.iter().any(ruled)
        });
        self.settings = settings;
        self.looks_anew();
        if self.settings.bindings.has_mode(&self.mode) {
            return Vec::new();
        }
        self.mode = DEFAULT_MODE.to_string();
        vec![Order::Mode(DEFAULT_MODE.to_string())]
    }

    pub fn wears(&mut self, dress: Dress) {
        self.settings.wears(dress);
        self.looks_anew();
    }

    fn looks_anew(&mut self) {
        for window in self.windows.values_mut() {
            window.look = None;
        }
    }

    pub fn mode(&self) -> &str {
        &self.mode
    }

    pub fn window_opened(&mut self, id: WindowId) {
        self.switch_ends();
        self.windows.entry(id).or_default();
    }

    pub fn window_identified(&mut self, id: WindowId, number: u64) {
        if let Some(window) = self.windows.get_mut(&id) {
            window.number = Some(number);
        }
    }

    pub fn homes_read(&mut self, text: &str) -> bool {
        let read = Homes::read(text);
        let usable = read.is_some();
        self.known = read.unwrap_or_default();
        self.recalled.clone_from(self.known.kept());
        usable
    }

    pub fn homes_changed(&self) -> String {
        self.known.changed()
    }

    pub fn places_read(&mut self, text: &str) -> bool {
        let read = Places::read(text);
        let usable = read.is_some();
        self.places = read.unwrap_or_default();
        usable
    }

    pub fn places_changed(&self) -> String {
        self.places.changed()
    }

    fn remember_place(&mut self, id: WindowId) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let whole = window.fullscreen || window.maximized || !window.floating;
        let whose = window.remembered.as_ref().filter(|_| !whole);
        let rect = self.float_rect(id);
        let screen = self
            .screen_of(id)
            .filter(|screen| !screen.rect.is_empty())
            .map(|screen| (screen.rect, screen.room()));
        let (Some(whose), Some(rect), Some((screen, room))) = (whose, rect, screen) else {
            return;
        };
        let inside = room.inset(self.look_of(id).border.around());
        let (x, y) = (
            screen.x.saturating_sub(inside.x),
            screen.y.saturating_sub(inside.y),
        );
        self.places.leave(whose.clone(), rect.moved(x, y));
    }

    pub fn note_read(&mut self, text: &str) {
        self.restoring = note::Snapshot::read(text);
    }

    pub fn note_to_keep(&self, kept: &str) -> Option<String> {
        let whole = Some(self.note()).filter(|note| note.len() <= NOTE_MOST);
        let bare = || kept.is_empty().then(|| note::Snapshot::default().write());
        whole.or_else(bare).filter(|note| note != kept)
    }

    pub fn note(&self) -> String {
        let number = |id: WindowId| {
            self.windows
                .get(&id)
                .filter(|window| window.has_a_spot())
                .and_then(|window| window.number)
        };
        let screen = |output: Option<OutputId>| {
            output
                .and_then(|output| self.outputs.get(&output))
                .map(|output| note::Screen {
                    x: output.rect.x,
                    y: output.rect.y,
                    identity: output.identity.clone(),
                })
        };
        let mut snapshot = note::Snapshot {
            focus: screen(self.focused_output),
            left_in: self.left_in,
            adrift: self.adrift.iter().copied().collect(),
            previous: self.previous,
            passing: self.passed.is_some(),
            used: self.recent.iter().filter_map(|id| number(*id)).collect(),
            ..note::Snapshot::default()
        };
        for (id, output) in &self.outputs {
            if let (Some(shown), Some(seen)) = (output.shown, screen(Some(*id))) {
                snapshot.shown.push((shown, seen));
            }
            if let (Some(before), Some(seen)) = (output.before, screen(Some(*id))) {
                snapshot.before.push((before, seen));
            }
        }
        for (number_of, workspace) in &self.workspaces {
            snapshot.workspaces.push(note::Kept {
                number: *number_of,
                screen: screen(workspace.output),
                home: workspace.home.clone(),
                name: workspace.by_hand_named.clone(),
                by_hand: workspace.by_hand,
                front: workspace.front,
                layout: workspace.layout,
                share: workspace.share,
                eye: (workspace.eye.at, workspace.eye.glanced.and_then(number)),
                middle: workspace.eye.middle.and_then(number),
                tree: workspace.tree.written(&number),
                floats: workspace
                    .floats
                    .iter()
                    .filter_map(|id| {
                        let waits = self.windows.get(id)?.waits_for_a_place();
                        Some((number(*id)?, self.float_rect(*id).filter(|_| !waits)))
                    })
                    .collect(),
                history: workspace
                    .history
                    .iter()
                    .filter_map(|id| number(*id))
                    .collect(),
            });
        }
        for (id, window) in &self.windows {
            let flags = note::Flags {
                maximized: window.maximized,
                fake_fullscreen: window.fake_fullscreen,
                fullscreen: window.fullscreen,
                pinned: window.pinned,
                pin_waits: window.pin_waits,
                chosen: window.chosen,
                at_startup: window.at_startup,
                swallows: window.swallows,
            };
            if let Some(number) = number(*id)
                && flags != note::Flags::default()
            {
                snapshot.flags.push((number, flags));
            }
            if let (Some(number), Some(home)) = (number(*id), &window.pinned_home) {
                snapshot.pins.push((number, home.clone()));
            }
            if let (Some(number), Some(spot)) = (number(*id), window.spot) {
                snapshot.spots.push((number, spot));
            }
            if let (Some(number), Some(whose)) = (number(*id), &window.remembered) {
                snapshot.remembered.push((number, whose.clone()));
            }
            if let (Some(number), Some(share)) = (number(*id), window.share) {
                snapshot.shares.push((number, share));
            }
            if let (Some(number), Some(pad)) = (number(*id), &window.pad) {
                snapshot.pads.push((number, pad.clone()));
            }
            if let (Some(own), Some(front)) = (number(*id), window.behind.and_then(number)) {
                snapshot.behind.push((own, front));
            }
        }
        snapshot.stowed = self
            .shelf
            .iter()
            .filter_map(|id| Some((number(*id)?, self.windows.get(id)?.float_at)))
            .collect();
        snapshot.write()
    }

    fn restore(&mut self, snapshot: note::Snapshot) -> Asked {
        if self.windows.values().any(Window::has_a_spot) {
            return Asked::new();
        }
        let mut snapshot = snapshot;
        let open: BTreeSet<u64> = self.windows.values().filter_map(|one| one.number).collect();
        snapshot.fronts_give_back(&open);
        self.previous = snapshot.previous;
        let mut waiting: BTreeMap<u64, WindowId> = self
            .windows
            .iter()
            .filter(|(_, window)| !window.placed)
            .filter_map(|(id, window)| Some((window.number?, *id)))
            .collect();
        let flags: BTreeMap<u64, note::Flags> = snapshot.flags.iter().copied().collect();
        let pins: BTreeMap<u64, &String> = snapshot
            .pins
            .iter()
            .map(|(number, home)| (*number, home))
            .collect();
        let spots: BTreeMap<u64, Spot> = snapshot.spots.iter().copied().collect();
        let remembered: BTreeMap<u64, &Whose> = snapshot
            .remembered
            .iter()
            .map(|(number, whose)| (*number, whose))
            .collect();
        let pads: BTreeMap<u64, &String> = snapshot
            .pads
            .iter()
            .map(|(number, pad)| (*number, pad))
            .collect();
        for (number, share) in &snapshot.shares {
            let mut windows = self.windows.values_mut();
            if let Some(window) = windows.find(|window| window.number == Some(*number)) {
                window.share = Some(*share);
            }
        }
        let mut asked = Asked::new();
        for kept in &snapshot.workspaces {
            let words: Vec<&str> = kept.tree.iter().map(String::as_str).collect();
            let mut tiled: Vec<(u64, WindowId)> = Vec::new();
            let read = dwindle::Dwindle::read(&words, &mut |number| {
                let id = *waiting.get(&number)?;
                if tiled.iter().any(|(_, other)| *other == id) {
                    return None;
                }
                tiled.push((number, id));
                Some(id)
            });
            let tree = match read {
                Some(tree) => {
                    for (number, _) in &tiled {
                        waiting.remove(number);
                    }
                    tree
                }
                None => {
                    tiled.clear();
                    dwindle::Dwindle::default()
                }
            };
            let tiled: Vec<WindowId> = tiled.into_iter().map(|(_, id)| id).collect();
            let mut floats = Vec::new();
            for (number, rect) in &kept.floats {
                if let Some(id) = waiting.remove(number) {
                    floats.push((id, *rect));
                }
            }
            let output = kept
                .screen
                .as_ref()
                .and_then(|screen| self.output_of(screen));
            let mut members: Vec<WindowId> = tiled.clone();
            members.extend(floats.iter().map(|(id, _)| *id));
            let numbers: BTreeMap<WindowId, u64> = self
                .windows
                .iter()
                .filter_map(|(id, window)| Some((*id, window.number?)))
                .collect();
            let mut history: Vec<WindowId> = kept
                .history
                .iter()
                .filter_map(|number| {
                    members
                        .iter()
                        .find(|id| numbers.get(*id) == Some(number))
                        .copied()
                })
                .collect();
            for id in &members {
                if !history.contains(id) {
                    history.insert(0, *id);
                }
            }
            let mut maximized = false;
            let mut fullscreen = false;
            for id in &members {
                let floating = floats.iter().any(|(other, _)| other == id);
                let float_at = floats
                    .iter()
                    .find(|(other, _)| other == id)
                    .and_then(|(_, rect)| *rect);
                let wanted = numbers
                    .get(id)
                    .and_then(|number| flags.get(number))
                    .copied()
                    .unwrap_or_default();
                let Some(window) = self.windows.get_mut(id) else {
                    continue;
                };
                window.placed = true;
                window.workspace = kept.number;
                window.floating = floating;
                window.float_at = float_at;
                window.spot = numbers
                    .get(id)
                    .and_then(|number| spots.get(number))
                    .filter(|_| floating)
                    .copied();
                window.pad = numbers
                    .get(id)
                    .and_then(|number| pads.get(number))
                    .filter(|_| floating)
                    .map(|pad| (*pad).clone());
                window.chosen = wanted.chosen;
                window.at_startup = wanted.at_startup;
                window.swallows = wanted.swallows;
                window.remembered = numbers
                    .get(id)
                    .and_then(|number| remembered.get(number))
                    .map(|whose| (*whose).clone());
                window.look = None;
                window.pinned = floating && wanted.pinned;
                window.pin_waits = floating && wanted.pin_waits && !wanted.pinned;
                window.pinned_home = numbers
                    .get(id)
                    .and_then(|number| pins.get(number))
                    .filter(|_| window.pinned)
                    .map(|home| (*home).clone());
                let asked_fullscreen = window.asked_fullscreen.take();
                let asked_maximized = window.asked_maximized.take();
                window.fake_fullscreen = wanted.fake_fullscreen && asked_fullscreen != Some(false);
                window.fullscreen = !window.fake_fullscreen
                    && wanted.fullscreen
                    && asked_fullscreen != Some(false)
                    && !fullscreen;
                fullscreen |= window.fullscreen;
                window.maximized = wanted.maximized && asked_maximized != Some(false) && !maximized;
                maximized |= window.maximized;
                asked.push((*id, asked_fullscreen, asked_maximized));
            }
            let workspace = self.workspaces.entry(kept.number).or_default();
            workspace.output = output.or(workspace.output);
            workspace.home.clone_from(&kept.home);
            workspace.by_hand_named.clone_from(&kept.name);
            workspace.by_hand = kept.by_hand;
            workspace.front = kept.front;
            workspace.layout = kept.layout;
            workspace.share = kept.share;
            let (at, glanced) = kept.eye;
            let known = |number: u64| {
                let mut known = numbers.iter();
                known.find(|(_, one)| **one == number).map(|(id, _)| *id)
            };
            workspace.eye = strip::Eye {
                at,
                on: None,
                glanced: glanced.and_then(known),
                middle: kept.middle.and_then(known),
            };
            workspace.tree = tree;
            workspace.floats = floats.iter().map(|(id, _)| *id).collect();
            workspace.history = history;
        }
        for (number, float_at) in &snapshot.stowed {
            let Some(id) = waiting.remove(number) else {
                continue;
            };
            let Some(window) = self.windows.get_mut(&id) else {
                continue;
            };
            let wanted = flags.get(number).copied().unwrap_or_default();
            window.stowed = true;
            window.pad = Some(pads.get(number).map_or(String::new(), |pad| (*pad).clone()));
            window.floating = true;
            window.float_at = *float_at;
            window.spot = float_at
                .is_none()
                .then(|| spots.get(number).copied().unwrap_or(FIRST_SPOT));
            window.chosen = wanted.chosen;
            window.at_startup = wanted.at_startup;
            window.swallows = wanted.swallows;
            window.remembered = remembered.get(number).map(|whose| (*whose).clone());
            window.look = None;
            window.fake_fullscreen =
                wanted.fake_fullscreen && window.asked_fullscreen != Some(false);
            window.fullscreen = false;
            window.maximized = false;
            window.asked_fullscreen = None;
            window.asked_maximized = None;
            self.shelf.push(id);
        }
        for (number, front) in &snapshot.behind {
            let front = self
                .windows
                .iter()
                .find(|(_, window)| {
                    window.number == Some(*front) && (window.placed || window.stowed)
                })
                .map(|(id, _)| *id)
                .filter(|front| self.behind(*front).is_none());
            let (Some(front), Some(id)) = (front, waiting.get(number).copied()) else {
                continue;
            };
            let Some(window) = self.windows.get_mut(&id) else {
                continue;
            };
            waiting.remove(number);
            let wanted = flags.get(number).copied().unwrap_or_default();
            window.behind = Some(front);
            window.chosen = wanted.chosen;
            window.at_startup = wanted.at_startup;
            window.swallows = wanted.swallows;
            window.remembered = remembered.get(number).map(|whose| (*whose).clone());
            window.look = None;
            let stays = window.asked_fullscreen.take() != Some(false);
            window.fake_fullscreen = wanted.fake_fullscreen && stays;
            window.fullscreen = wanted.fullscreen && stays;
            window.maximized = wanted.maximized && window.asked_maximized.take() != Some(false);
            self.asks_with_front(id);
        }
        self.left_in = snapshot.left_in;
        self.adrift = snapshot.adrift.into_iter().collect();
        for (number, screen) in &snapshot.shown {
            let found = self.output_of(screen);
            if found.is_none() {
                self.adrift.insert(*number);
                if snapshot.focus.as_ref() == Some(screen) {
                    self.left_in = Some(*number);
                }
                for (other, workspace) in &mut self.workspaces {
                    if workspace.home.is_some() && workspace.home == screen.identity {
                        workspace.front = other == number;
                    }
                }
            }
            let fits = found.is_some_and(|output| {
                self.workspaces
                    .get(number)
                    .is_some_and(|workspace| workspace.output == Some(output))
            });
            if let (Some(output), true) = (found, fits)
                && let Some(out) = self.outputs.get_mut(&output)
            {
                out.shown = Some(*number);
            }
        }
        for (number, screen) in &snapshot.before {
            if let Some(output) = self.output_of(screen)
                && let Some(out) = self.outputs.get_mut(&output)
            {
                out.before = Some(*number);
            }
        }
        self.focused_output = snapshot
            .focus
            .as_ref()
            .and_then(|screen| self.output_of(screen));
        if self.focused_output.is_some() {
            self.left_in = None;
        }
        self.recent = snapshot
            .used
            .iter()
            .filter_map(|number| {
                self.windows
                    .iter()
                    .find(|(_, window)| window.number == Some(*number))
                    .map(|(id, _)| *id)
            })
            .collect();
        self.here = self.in_view();
        self.reconcile_pads();
        self.passed = snapshot.passing.then(|| self.passes());
        asked
    }

    fn ask_again(&mut self, asked: Asked) {
        for (id, fullscreen, maximized) in asked {
            if fullscreen == Some(true) {
                self.fullscreen_requested(id, true);
            }
            if maximized == Some(true) {
                self.maximize_requested(id, true);
            }
        }
        let activated: Vec<WindowId> = self
            .windows
            .iter_mut()
            .filter(|(_, window)| window.has_a_spot() && window.activate)
            .map(|(id, window)| {
                window.activate = false;
                *id
            })
            .collect();
        for id in activated {
            self.activation_requested(id, true);
        }
    }

    fn output_of(&self, screen: &note::Screen) -> Option<OutputId> {
        let exact = self.outputs.iter().find(|(_, output)| {
            output.identity == screen.identity
                && (output.rect.x, output.rect.y) == (screen.x, screen.y)
        });
        let named: Vec<OutputId> = self
            .outputs
            .iter()
            .filter(|(_, output)| screen.identity.is_some() && output.identity == screen.identity)
            .map(|(id, _)| *id)
            .collect();
        let named_once = match named.as_slice() {
            [only] => Some(*only),
            _ => None,
        };
        let placed = self.outputs.iter().find(|(_, output)| {
            output.identity.is_none() && (output.rect.x, output.rect.y) == (screen.x, screen.y)
        });
        exact
            .map(|(id, _)| *id)
            .or(named_once)
            .or(placed.map(|(id, _)| *id))
    }

    pub fn window_x11(&mut self, id: WindowId) {
        if let Some(window) = self.windows.get_mut(&id) {
            window.x11 = true;
            window.look = None;
        }
    }

    pub fn window_app_id(&mut self, id: WindowId, app_id: Option<String>) {
        self.stays_with_the_hits(|wm| {
            if let Some(window) = wm.windows.get_mut(&id)
                && window.app_id != app_id
            {
                window.app_id = app_id;
                window.look = None;
            }
        });
    }

    pub fn window_title(&mut self, id: WindowId, title: Option<String>) {
        self.stays_with_the_hits(|wm| {
            if let Some(window) = wm.windows.get_mut(&id)
                && window.title != title
            {
                window.title = title;
                window.look = None;
            }
        });
    }

    pub fn window_parent(&mut self, id: WindowId, parent: Option<WindowId>) {
        let parent = parent.filter(|parent| *parent != id);
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        if window.parent == parent {
            return;
        }
        window.parent = parent;
        window.look = None;
        self.switch_ends();
        self.float_if_wanted(id);
        self.leave_pad_for_parent(id);
        self.join_parent(id);
    }

    fn join_parent(&mut self, id: WindowId) {
        if !self.windows.get(&id).is_some_and(Window::stands_by_itself) {
            return;
        }
        if let Some(number) = self.parent_workspace(id) {
            self.send_to_workspace(id, number);
        }
        if let Some(window) = self.windows.get_mut(&id) {
            window.float_at = None;
        }
    }

    pub fn window_hint(&mut self, id: WindowId, min: (i32, i32), max: (i32, i32)) {
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        if (window.min, window.max) == (min, max) {
            return;
        }
        window.min = min;
        window.max = max;
        self.switch_ends();
        self.float_if_wanted(id);
    }

    pub fn window_dimensions(&mut self, id: WindowId, width: i32, height: i32) {
        if let Some(window) = self.windows.get_mut(&id) {
            if window.late == Some((width, height)) {
                return;
            }
            window.late = None;
            window.size = (width, height);
        }
        if let Some(switch) = &mut self.switch {
            switch.size_taken(id, (width, height));
        }
    }

    pub fn window_closed(&mut self, id: WindowId) {
        self.stays_with_the_hits(|wm| wm.window_goes(id));
    }

    fn window_goes(&mut self, id: WindowId) {
        self.switch_ends();
        let passes = self.passed == Some(self.passes());
        self.give_back(id);
        let Some(window) = self.windows.remove(&id) else {
            return;
        };
        if let Some(workspace) = self.workspaces.get_mut(&window.workspace) {
            workspace.tree.remove(id);
            workspace.floats.retain(|other| *other != id);
            workspace.history.retain(|other| *other != id);
        }
        self.end_maximize_under_focus(window.workspace);
        for other in self.windows.values_mut() {
            if other.parent == Some(id) {
                other.parent = None;
                other.look = None;
            }
        }
        if self.pointer_over == Some(id) {
            self.pointer_over = None;
        }
        if self.drag.is_some_and(|drag| drag.window == id) {
            self.drag = None;
        }
        self.placements.remove(&id);
        self.stack_sent.retain(|other| *other != id);
        self.shelf.retain(|other| *other != id);
        if passes {
            self.passed = Some(self.passes());
        }
    }

    pub fn fullscreen_requested(&mut self, id: WindowId, on: bool) {
        self.switch_ends();
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        if window.fake_fullscreen {
            if !on {
                window.fake_fullscreen = false;
            }
            return;
        }
        if window.placed {
            self.set_fullscreen(id, on);
        } else if window.behind.is_some() {
            window.fullscreen &= on;
        } else if !window.has_a_spot() {
            window.fullscreen = on;
            window.asked_fullscreen = Some(on);
        }
    }

    pub fn maximize_requested(&mut self, id: WindowId, on: bool) {
        self.switch_ends();
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        if window.placed {
            self.set_maximized(id, on);
        } else if window.behind.is_some() {
            window.maximized &= on;
        } else if !window.has_a_spot() {
            window.maximized = on;
            window.asked_maximized = Some(on);
        }
    }

    pub fn time_is(&mut self, now: Duration) {
        self.now = now;
    }

    pub fn starting_up(&mut self, on: bool) {
        self.starting_up = on;
    }

    pub fn activation_requested(&mut self, id: WindowId, trusted: bool) {
        let asks = id;
        let id = self.in_front_of(id);
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        if trusted && window.stowed {
            self.switch_ends();
            self.remember_focus();
            self.bring_back(id);
            return;
        }
        if trusted && !window.placed {
            window.activate = true;
            self.forget_earlier_wishes(Some(id));
            self.summon(Summoned::New(id));
            return;
        }
        if !trusted {
            let focused = self.focused_window() == Some(id);
            let switching = self.asks_while_switching(id);
            if !switching && focused {
                return;
            }
            self.asks = self.asks.saturating_add(1);
            for id in BTreeSet::from([id, asks]) {
                self.asks_while_switching(id);
                if let Some(window) = self.windows.get_mut(&id) {
                    window.urgent |= !focused;
                    window.asked = self.asks;
                }
            }
            return;
        }
        self.switch_ends();
        self.remember_focus();
        self.passed = None;
        self.come_up(id);
    }

    fn come_up(&mut self, id: WindowId) {
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        self.show_workspace(number);
        if let Some(cover) = self.fullscreen_on(number).filter(|cover| *cover != id) {
            self.set_fullscreen(cover, false);
        }
        self.focus(id, true);
        self.wish_for(Some(id));
    }

    pub fn output_added(&mut self, id: OutputId) {
        self.switch_ends();
        self.outputs.entry(id).or_default();
    }

    pub fn output_position(&mut self, id: OutputId, x: i32, y: i32) {
        self.switch_ends();
        if let Some(output) = self.outputs.get_mut(&id) {
            output.rect.x = x;
            output.rect.y = y;
        }
    }

    pub fn output_dimensions(&mut self, id: OutputId, width: i32, height: i32) {
        self.switch_ends();
        if let Some(output) = self.outputs.get_mut(&id) {
            output.rect.width = width;
            output.rect.height = height;
        }
    }

    pub fn output_free(&mut self, id: OutputId, free: Rect) {
        self.switch_ends();
        if let Some(output) = self.outputs.get_mut(&id) {
            output.free = Some(free);
        }
    }

    pub fn output_identity(&mut self, id: OutputId, identity: String) {
        self.switch_ends();
        let Some(output) = self.outputs.get_mut(&id) else {
            return;
        };
        let before = output.identity.replace(identity.clone());
        if before.as_ref() == Some(&identity) {
            return;
        }
        for workspace in self.workspaces.values_mut() {
            if before.is_some() && workspace.output == Some(id) && workspace.home == before {
                workspace.home = Some(identity.clone());
            }
        }
        for window in self.windows.values_mut() {
            if before.is_some() && window.pinned_home == before {
                window.pinned_home = Some(identity.clone());
            }
        }
    }

    pub fn output_given_name(&mut self, id: OutputId, name: String) {
        self.switch_ends();
        if let Some(output) = self.outputs.get_mut(&id) {
            output.given = Some(name).filter(|name| !name.is_empty());
        }
    }

    pub fn output_held(&mut self, id: OutputId, held: bool) {
        self.switch_ends();
        if let Some(output) = self.outputs.get_mut(&id) {
            output.held = held;
        }
    }

    pub fn main_output(&mut self, id: Option<OutputId>) {
        self.main = id;
    }

    pub fn output_removed(&mut self, id: OutputId) {
        self.switch_ends();
        let Some(gone) = self.outputs.remove(&id) else {
            return;
        };
        for (number, workspace) in &mut self.workspaces {
            if workspace.output == Some(id) {
                workspace.output = None;
            }
            if workspace.home.is_some() && workspace.home == gone.identity {
                workspace.front = gone.shown == Some(*number);
            }
        }
        self.adrift.extend(gone.shown);
        if self.focused_output == Some(id) {
            self.focused_output = None;
            self.left_in = gone.shown;
        }
    }

    fn main_lit(&self) -> Option<OutputId> {
        let mut lit = self.outputs.iter().filter(|(_, output)| !output.held);
        self.main
            .filter(|id| self.outputs.get(id).is_some_and(|output| !output.held))
            .or_else(|| lit.next().map(|(id, _)| *id))
    }

    fn lit(&self) -> Option<OutputId> {
        self.focused_output
            .filter(|id| self.outputs.get(id).is_some_and(|output| !output.held))
            .or_else(|| self.main_lit())
    }

    fn spread_workspaces(&mut self) {
        self.hand_over();
        self.ties_give_homes();
        let came = self.workspaces_go_home();
        self.give_outputs_workspaces();
        self.leave_an_empty_screen();
        self.pinned_follow();
        self.pinned_go_home(&came);
    }

    fn freed_workspaces_are_given(&mut self) {
        self.prune_workspaces();
        if self
            .outputs
            .values()
            .any(|output| !output.held && !output.shows())
        {
            self.give_outputs_workspaces();
            self.pinned_go_home(&BTreeSet::new());
        }
    }

    fn hand_over(&mut self) {
        let Some(heir) = self.main_lit() else {
            return;
        };
        for workspace in self.workspaces.values_mut() {
            if workspace.output.is_none() {
                workspace.output = Some(heir);
            }
        }
        let left_in = self.left_in.take();
        if self.focused_output.is_none() {
            let left = left_in.and_then(|number| {
                let on = self.workspaces.get(&number)?.output?;
                let lit = self.outputs.get(&on).is_some_and(|output| !output.held);
                Some((number, if lit { on } else { heir }))
            });
            self.look_at(left.map_or(heir, |(_, on)| on));
            if let Some((number, on)) = left {
                self.show_on(on, number);
            }
        }
    }

    fn look_at(&mut self, output: OutputId) {
        self.focused_output = Some(output);
        self.left_in = None;
    }

    fn in_view(&self) -> Option<u32> {
        self.focused_output
            .and_then(|output| self.outputs.get(&output))
            .and_then(|output| output.shown)
            .or(self.left_in)
    }

    fn pinned_follow(&mut self) {
        let adrift: Vec<(u32, u32)> = self
            .adrift
            .iter()
            .filter_map(|number| {
                let output = self.workspaces.get(number)?.output?;
                Some((*number, self.outputs.get(&output)?.shown?))
            })
            .collect();
        for (number, shown) in adrift {
            self.adrift.remove(&number);
            if number != shown {
                let pinned = self.pinned_on(number, |_| true);
                self.carry(&pinned, shown);
            }
        }
        let workspaces = &self.workspaces;
        self.adrift.retain(|number| workspaces.contains_key(number));
    }

    pub fn pointer_entered(&mut self, id: Option<WindowId>) {
        self.pointer_over = id;
    }

    pub fn pointer_moved(&mut self) {
        let Some(id) = self.pointer_over else {
            return;
        };
        if self.is_switching() {
            return;
        }
        if !self.settings.focus_follows_mouse || self.drag.is_some() || !self.visible(id) {
            return;
        }
        if self.fullscreen_holds_focus(id) {
            return;
        }
        self.remember_focus();
        self.leads = Leads::default();
        self.passed = None;
        let number = self.window_workspace(id);
        let last = |wm: &Wm| wm.last_tiled(number?, None);
        let glanced = |wm: &Wm| wm.workspaces.get(&number?)?.eye.glanced;
        let (before, seen) = (last(self), glanced(self));
        self.focus(id, false);
        let now = last(self);
        if let Some(workspace) = number.and_then(|number| self.workspaces.get_mut(&number)) {
            workspace.eye.glanced = if now == before { seen } else { now };
        }
    }

    pub fn pointer_arrived(&mut self, id: OutputId) {
        if !self.settings.focus_follows_mouse || self.drag.is_some() || self.is_switching() {
            return;
        }
        if self.outputs.get(&id).is_none_or(|output| output.held) {
            return;
        }
        self.remember_focus();
        self.spread_workspaces();
        if !self.outputs.get(&id).is_some_and(Output::shows) {
            self.freed_workspaces_are_given();
        }
        let shows = self.outputs.get(&id).is_some_and(Output::shows);
        if !shows || self.focused_output == Some(id) {
            return;
        }
        self.leads = Leads::default();
        self.look_at(id);
        self.passed = Some(self.passes());
    }

    pub fn default_waits(&self) -> bool {
        self.default_sent != self.focused_output
    }

    pub fn clicked(&mut self, id: WindowId) {
        self.switch_ends();
        self.remember_focus();
        if self.visible(id) && !self.fullscreen_holds_focus(id) {
            self.leads = Leads::default();
            self.passed = None;
            self.wish_for(Some(id));
            self.focus(id, true);
        }
    }

    pub fn key_pressed(&mut self, id: BindingId) -> Vec<Order> {
        let Some((mode, key)) = self.settings.bindings.key(id) else {
            return Vec::new();
        };
        let ours = match self.settings.bindings.is_of_overview(id) {
            true => self.is_open(),
            false => mode == self.mode,
        };
        if !ours {
            return Vec::new();
        }
        let action = key.action.clone();
        self.pressed_with = key.modifiers;
        let orders = self.act(action);
        self.pressed_with = 0;
        orders
    }

    pub fn key_repeated(&mut self, id: BindingId) -> Vec<Order> {
        let repeats = self.settings.bindings.key(id).is_some_and(|(_, key)| {
            let of_a_switch = matches!(key.action, Act::Named(Action::SwitchWindow(_)));
            let held = key.modifiers & !SHIFT != 0;
            key.repeat && (!of_a_switch || !held || self.switches_with(key.modifiers))
        });
        if repeats {
            self.key_pressed(id)
        } else {
            Vec::new()
        }
    }

    pub fn button_pressed(&mut self, index: usize) {
        if let Some(button) = self.settings.bindings.buttons().get(index) {
            self.drag_wanted(button.drag);
        }
    }

    pub fn manage(&mut self) -> Manage {
        if self.restoring.is_some() || !self.windows.values().all(Window::has_a_spot) {
            self.switch_ends();
        }
        self.remember_focus();
        let asked = self
            .restoring
            .take()
            .map(|snapshot| {
                self.recalled.clear();
                self.restore(snapshot)
            })
            .unwrap_or_default();
        self.spread_workspaces();
        self.ask_again(asked);
        let mut nowhere = self.finds_nothing();
        for _ in 0..2 {
            for _ in 0..3 {
                if !self.place_new_windows() {
                    break;
                }
            }
            let Some(id) = self.last_summoned() else {
                break;
            };
            self.summoned.clear();
            self.releasing = false;
            self.activation_requested(id, true);
            nowhere = false;
        }
        self.summoned.clear();
        self.releasing = false;
        if nowhere {
            self.led(false, |wm| wm.wished(Wm::comes_to_a_hit));
        }
        self.waiting_pins_begin();
        self.freed_workspaces_are_given();
        self.settle();
        self.follow_the_person();
        self.end_maximize_under_each_focus();
        self.dress();
        self.swipe_goes_on();
        self.stand_new_floats(false);
        self.grip_ends_by_a_change();
        self.eyes_follow();
        self.placements = self.place();
        let beside = self.placed_beside();
        self.lead_the_pointer();
        let mut plan = Manage::default();
        let placements = &self.placements;
        for (id, window) in &mut self.windows {
            let placement = placements.get(id).or_else(|| beside.get(id));
            let before = window.sent_before.take();
            if placement.is_none() && !window.stowed {
                if let Some(before) = before {
                    window.sent_again(*id, &before, &mut plan);
                    if let Some(switch) = &mut self.switch {
                        switch.size_back(*id);
                    }
                }
                continue;
            }
            if let Some(rect) = placement.and_then(|placement| placement.rect) {
                let wanted = (rect.width.max(1), rect.height.max(1));
                window.late = window.late.filter(|late| *late != wanted);
                if window.sent.size != Some(wanted) {
                    window.sent.size = Some(wanted);
                    plan.sizes.push((*id, wanted.0, wanted.1));
                    if let Some(switch) = &mut self.switch {
                        switch.size_sent(*id, wanted);
                    }
                }
            }
            let fullscreen = window.fullscreen || window.fake_fullscreen;
            if window.sent.fullscreen != fullscreen {
                window.sent.fullscreen = fullscreen;
                plan.fullscreen.push((*id, fullscreen));
            }
            let maximized = window.maximized && !window.fullscreen;
            if window.sent.maximized != maximized {
                window.sent.maximized = maximized;
                plan.maximized.push((*id, maximized));
            }
            let edges = placement.map_or(0, |placement| placement.edges);
            if window.sent.edges != edges {
                window.sent.edges = edges;
                plan.tiled.push((*id, edges));
            }
        }
        self.remember_focus();
        plan.watch = self.watch_wanted();
        let nowhere = self.finds_nothing();
        let focus = self.focused_window().filter(|_| !nowhere);
        if self.focus_sent != Some(focus) {
            self.focus_sent = Some(focus);
            plan.focus = Some(focus);
        }
        if self.default_sent != self.focused_output {
            self.default_sent = self.focused_output;
            plan.default_output = self.focused_output;
        }
        let behind = focus.and_then(|id| self.behind(id));
        for id in focus.into_iter().chain(behind) {
            if let Some(window) = self.windows.get_mut(&id) {
                window.urgent = false;
            }
        }
        let bindings = &self.settings.bindings;
        let wanted: BTreeSet<BindingId> = match self.is_open() {
            true => bindings.while_open(&self.mode, self.is_typing()).collect(),
            false => bindings.of_mode(&self.mode).collect(),
        };
        for id in self.keys_enabled.difference(&wanted) {
            plan.keys.push((*id, false));
        }
        for id in wanted.difference(&self.keys_enabled) {
            plan.keys.push((*id, true));
        }
        plan.keys.sort();
        self.keys_enabled = wanted;
        let buttons = self.settings.bindings.buttons().iter().enumerate();
        let wanted: BTreeSet<usize> = buttons
            .filter(|(_, button)| button.drag != Drag::Pick || self.is_open())
            .map(|(at, _)| at)
            .collect();
        for at in self.buttons_enabled.symmetric_difference(&wanted) {
            plan.buttons.push((*at, wanted.contains(at)));
        }
        self.buttons_enabled = wanted;
        let starts = self.drag.as_mut().is_some_and(Dragging::is_new) || self.press_starts();
        let drags = self.drag.is_some() || self.is_pressed();
        if self.drag_sent && (starts || !drags) {
            plan.drag.push(false);
        }
        if starts {
            plan.drag.push(true);
        }
        self.drag_sent = drags;
        plan
    }

    fn screens_open(&mut self) {
        if self.drag.is_none() {
            return;
        }
        self.spread_workspaces();
        let new = |output: &Output| !output.held && !output.shows();
        if self.outputs.values().any(new) {
            self.freed_workspaces_are_given();
        }
    }

    pub fn render(&mut self) -> Render {
        self.dress();
        self.swipe_goes_on();
        self.stand_new_floats(true);
        self.eyes_follow();
        self.placements = self.place();
        let beside = self.placed_beside();
        let still = self.stands_still();
        let (views, again) = self.views();
        let (rows, more) = self.rows();
        let zooming = self.zooming();
        let lit = self.lit_windows();
        let aim = self.aim();
        let mut plan = Render {
            views,
            rows,
            zooms: zooming.zooms,
            cards: zooming.cards,
            card_looks: zooming.looks,
            cards_run: zooming.runs,
            backdrop: zooming.backdrop,
            again: again || more || zooming.again,
            ..Render::default()
        };
        for (id, window) in &mut self.windows {
            if !window.has_a_spot() {
                continue;
            }
            let hand = aim.filter(|aim| aim.window == *id);
            let shown = self.placements.contains_key(id) || hand.is_some();
            let placement = self.placements.get(id).or_else(|| beside.get(id));
            if window.sent.shown != Some(shown) {
                window.sent.shown = Some(shown);
                plan.shown.push((*id, shown));
            }
            if let Some(rect) = placement.and_then(|placement| placement.rect) {
                let wanted = hand.map_or((rect.x, rect.y), |hand| hand.at);
                if window.sent.position != Some(wanted) {
                    window.sent.position = Some(wanted);
                    plan.positions.push((*id, wanted.0, wanted.1));
                }
            }
            let stands = window.placed && !still.contains(id);
            let workspace = hand.map_or(window.workspace, |hand| hand.number);
            let workspace = stands.then_some(workspace);
            if window.sent.workspace != workspace {
                window.sent.workspace = workspace;
                plan.window_workspaces.push((*id, workspace));
            }
            if let Some(placement) = placement {
                let kept = placement.kept.then_some(placement.output);
                let kept = hand.map_or(kept, |hand| Some(hand.output));
                if window.sent.kept != kept {
                    window.sent.kept = kept;
                    plan.kept.push((*id, kept));
                }
            }
            let look = placement.map(|placement| match hand {
                Some(_) => placement.look.in_hand(),
                None => placement.look,
            });
            if let Some(look) = look {
                if window.sent.border != Some(look.border) {
                    window.sent.border = Some(look.border);
                    plan.borders.push((*id, look.border));
                }
                if window.sent.corners != Some(look.corners) {
                    window.sent.corners = Some(look.corners);
                    plan.corners.push((*id, look.corners));
                }
                if window.sent.shadow != look.shadow {
                    window.sent.shadow = look.shadow;
                    plan.shadows.push((*id, look.shadow));
                }
                if window.sent.glow != look.glow {
                    window.sent.glow = look.glow;
                    plan.glows.push((*id, look.glow));
                }
                if window.sent.opacity != look.opacity {
                    window.sent.opacity = look.opacity;
                    plan.opacities.push((*id, look.opacity));
                }
                let unlit = lit.as_ref().is_some_and(|lit| !lit.contains(id));
                let dimming = look.dimming.max(if unlit { UNLIT } else { 0 });
                if window.sent.dimming != dimming {
                    window.sent.dimming = dimming;
                    plan.dimmings.push((*id, dimming));
                }
                if window.sent.blur != look.blur {
                    window.sent.blur = look.blur;
                    plan.blurs.push((*id, look.blur));
                }
                if window.sent.real_blur != look.real_blur {
                    window.sent.real_blur = look.real_blur;
                    plan.real_blurs.push((*id, look.real_blur));
                }
            }
        }
        let mark = aim.and_then(|aim| {
            let color = self.settings.stage.mark;
            Some((
                aim.window,
                Mark {
                    rect: aim.mark?,
                    color,
                },
            ))
        });
        plan.marks = self.changed(self.mark_sent, mark);
        self.mark_sent = mark;
        let lights = self.lights();
        for (line, (sent, light)) in self.lights_sent.into_iter().zip(lights).enumerate() {
            let changed = self.changed(sent, light).into_iter();
            plan.lights
                .extend(changed.map(|(id, light)| (id, line, light)));
        }
        self.lights_sent = lights;
        let mut stack = self.stack();
        if let Some(aim) = aim {
            stack.retain(|id| *id != aim.window);
            stack.push(aim.window);
        }
        if self.apps_blur_sent != self.settings.look.blur {
            self.apps_blur_sent = self.settings.look.blur;
            plan.apps_blur = Some(self.settings.look.blur);
        }
        let real = self.settings.look.real_blur && self.settings.look.blur > 0;
        if self.apps_real_blur_sent != real {
            self.apps_real_blur_sent = real;
            plan.apps_real_blur = Some(real);
        }
        let animations = self.settings.moving();
        if self.animations_sent != animations {
            self.animations_sent = animations;
            plan.animations = Some(animations);
        }
        plan.pointer = self.pointer_led();
        if stack != self.stack_sent {
            self.stack_sent.clone_from(&stack);
            plan.stack = Some(stack);
        }
        plan.workspaces =
            self.workspaces
                .iter()
                .map(|(number, workspace)| WorkspaceView {
                    number: *number,
                    name: self
                        .name_of(*number)
                        .map_or_else(|| number.to_string(), str::to_string),
                    output: workspace.output,
                    active: workspace
                        .output
                        .and_then(|output| self.outputs.get(&output))
                        .is_some_and(|output| output.shown == Some(*number)),
                    urgent: self.windows.values().any(|window| {
                        window.placed && window.workspace == *number && window.urgent
                    }),
                    spare: false,
                })
                .collect();
        let spares = self.spares().into_iter();
        plan.workspaces
            .extend(spares.map(|(output, number)| WorkspaceView {
                number,
                name: number.to_string(),
                output: Some(output),
                active: false,
                urgent: false,
                spare: true,
            }));
        plan
    }

    pub fn focused_window(&self) -> Option<WindowId> {
        let output = self.outputs.get(&self.focused_output?)?;
        let workspace = self.workspaces.get(&output.shown?)?;
        workspace.history.last().copied()
    }

    pub fn window_workspace(&self, id: WindowId) -> Option<u32> {
        self.windows
            .get(&id)
            .filter(|window| window.placed)
            .map(|window| window.workspace)
    }

    pub fn is_floating(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| window.floating)
    }

    pub fn is_fullscreen(&self, id: WindowId) -> bool {
        self.windows
            .get(&id)
            .is_some_and(|window| window.fullscreen)
    }

    pub fn shown_workspace(&self, output: OutputId) -> Option<u32> {
        self.outputs.get(&output)?.shown
    }

    pub fn focused_output(&self) -> Option<OutputId> {
        self.focused_output
    }

    pub fn placement(&self, id: WindowId) -> Option<Rect> {
        self.placements.get(&id)?.rect
    }

    fn home(&self, id: WindowId) -> Option<Rect> {
        let placement = self.placements.get(&id)?;
        placement.home.or(placement.rect)
    }

    pub fn is_maximized(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| window.maximized)
    }

    pub fn is_fake_fullscreen(&self, id: WindowId) -> bool {
        self.windows
            .get(&id)
            .is_some_and(|window| window.fake_fullscreen)
    }

    pub fn is_pinned(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| window.pinned)
    }

    pub fn tiled_windows(&self, number: u32) -> Vec<WindowId> {
        self.workspaces
            .get(&number)
            .map(|workspace| workspace.tree.windows())
            .unwrap_or_default()
    }

    pub fn workspace_numbers(&self) -> Vec<u32> {
        self.workspaces.keys().copied().collect()
    }

    pub fn broken(&self) -> Option<String> {
        for (id, window) in &self.windows {
            if let Some(look) = window.look
                && look != rules::look(&self.settings, window.seen())
            {
                return Some(format!("{id:?} keeps a look its rules no longer give"));
            }
            if let Some(front) = window.behind {
                let stands = |front: &Window| front.placed || front.stowed;
                let fine = !stands(window)
                    && self.windows.get(&front).is_some_and(stands)
                    && self.behind(front) == Some(*id);
                if !fine {
                    return Some(format!("{id:?} is not behind the window that swallowed it"));
                }
            }
            let shelved = self.shelf.iter().filter(|other| *other == id).count();
            if shelved != usize::from(window.stowed) || (window.stowed && window.placed) {
                return Some(format!(
                    "{id:?} is not once in the scratchpad or on a workspace"
                ));
            }
            if window.pad.is_none() && window.stowed || window.pad.is_some() && !window.floating {
                return Some(format!(
                    "{id:?} is of no scratchpad or does not float in it"
                ));
            }
            let left_behind = window.stowed
                && !window.chosen
                && self
                    .stands_over(*id)
                    .and_then(|parent| self.windows.get(&parent))
                    .is_some_and(|parent| parent.placed);
            if left_behind {
                return Some(format!("{id:?} waits out of sight and its parent does not"));
            }
            if !window.placed {
                continue;
            }
            let Some(workspace) = self.workspaces.get(&window.workspace) else {
                return Some(format!(
                    "{id:?} is on workspace {} that does not exist",
                    window.workspace
                ));
            };
            let in_tree = workspace.tree.contains(*id);
            let floats = workspace
                .floats
                .iter()
                .filter(|other| **other == *id)
                .count();
            if (window.pinned || window.pin_waits || window.spot.is_some()) && !window.floating {
                return Some(format!(
                    "{id:?} is pinned or waits for a spot and is not floating"
                ));
            }
            if window.pinned && window.pin_waits {
                return Some(format!("pinned {id:?} waits to be pinned"));
            }
            if window.floating && (in_tree || floats != 1) {
                return Some(format!("floating {id:?} is not once among the floats"));
            }
            if !window.floating && (!in_tree || floats != 0) {
                return Some(format!("tiled {id:?} is not in its tree alone"));
            }
        }
        if let Some(id) = self.shelf.iter().find(|id| !self.windows.contains_key(*id)) {
            return Some(format!("the scratchpad holds {id:?}, which is gone"));
        }
        for (number, workspace) in &self.workspaces {
            if *number == 0 || *number > MAX_WORKSPACE {
                return Some(format!("workspace {number} is out of range"));
            }
            for id in workspace
                .tree
                .windows()
                .iter()
                .chain(&workspace.floats)
                .chain(&workspace.history)
            {
                let belongs = self
                    .windows
                    .get(id)
                    .is_some_and(|window| window.placed && window.workspace == *number);
                if !belongs {
                    return Some(format!("workspace {number} holds {id:?} of another"));
                }
            }
            if let Some(output) = workspace.output
                && !self.outputs.contains_key(&output)
            {
                return Some(format!("workspace {number} is on a gone output"));
            }
            let mut seen = BTreeSet::new();
            if !workspace.history.iter().all(|id| seen.insert(*id)) {
                return Some(format!("workspace {number} has a window twice in history"));
            }
            let fullscreen = self
                .windows
                .values()
                .filter(|window| window.placed && window.workspace == *number && window.fullscreen)
                .count();
            if fullscreen > 1 {
                return Some(format!(
                    "workspace {number} has {fullscreen} fullscreen windows"
                ));
            }
            let maximized = self
                .windows
                .values()
                .filter(|window| window.placed && window.workspace == *number && window.maximized)
                .count();
            if maximized > 1 {
                return Some(format!(
                    "workspace {number} has {maximized} maximized windows"
                ));
            }
        }
        let mut shown = BTreeSet::new();
        for (id, output) in &self.outputs {
            if let Some(number) = output.shown {
                if !shown.insert(number) {
                    return Some(format!("workspace {number} is shown twice"));
                }
                match self.workspaces.get(&number) {
                    Some(workspace) if workspace.output == Some(*id) => {}
                    Some(_) => return Some(format!("{id:?} shows workspace {number} of another")),
                    None => {}
                }
            }
        }
        if let Some(output) = self.focused_output
            && !self.outputs.contains_key(&output)
        {
            return Some("the focused output is gone".to_string());
        }
        if let Some(drag) = &self.drag
            && !self
                .windows
                .get(&drag.window)
                .is_some_and(|window| window.placed && !window.fullscreen)
        {
            return Some(format!("{:?} is in hand with no place", drag.window));
        }
        if self.focused_output.is_some() && self.left_in.is_some() {
            return Some("a workspace waits for the focus that a screen has".to_string());
        }
        None
    }

    pub fn workspace_requested(&mut self, number: u32) {
        self.switch_ends();
        self.remember_focus();
        self.passed = None;
        self.wished(|wm| {
            wm.follow_the_person();
            if (1..=MAX_WORKSPACE).contains(&number) {
                wm.show_workspace(number);
            }
        });
    }

    pub fn act(&mut self, act: impl Into<Act>) -> Vec<Order> {
        let act = act.into();
        let moves = matches!(act, Act::Named(Action::Move(_) | Action::SwapMaster));
        self.led(moves, |wm| wm.wished(|wm| wm.carry_out(act)))
    }

    fn wished<T>(&mut self, wish: impl FnOnce(&mut Wm) -> T) -> T {
        let earlier = std::mem::take(&mut self.summoned);
        let settling = self.settling();
        let before = self.focused_window();
        let answer = wish(self);
        let now = self.focused_window();
        let own = std::mem::replace(&mut self.summoned, earlier);
        if own.is_empty() && now != before && settling {
            self.wish_for(now);
        } else if own.is_empty() && now != before {
            self.summoned.clear();
        }
        for summoned in own {
            self.summon(summoned);
        }
        answer
    }

    fn carry_out(&mut self, act: Act) -> Vec<Order> {
        self.follow_the_person();
        if !matches!(act, Act::Named(Action::SwitchWindow(_))) {
            self.switch_ends();
        }
        self.passed = None;
        self.remember_focus();
        let focused = self.focused_window();
        let action = match act {
            Act::Named(action) => action,
            Act::OverviewStep(dir) => {
                if !self.goes_through_the_hits(dir) {
                    self.focus_towards(dir);
                }
                return Vec::new();
            }
            Act::OverviewGoes => {
                self.overview_goes();
                return Vec::new();
            }
            Act::OverviewBack => {
                self.overview_goes_back();
                return Vec::new();
            }
        };
        if let Some(id) = focused.filter(|_| takes_from_the_hand(&action)) {
            self.let_go_of(id);
        }
        let shapes = matches!(
            action,
            Action::Move(_) | Action::Resize(_) | Action::NextWidth | Action::Layout(_)
        );
        if let Some(id) = focused.filter(|_| shapes) {
            self.glance_ends(id);
        }
        match action {
            Action::Run(argv) => return vec![Order::Spawn(argv)],
            Action::RunWhileLocked(argv) => return vec![Order::SpawnWhileLocked(argv)],
            Action::Close => return focused.map(Order::Close).into_iter().collect(),
            Action::Kill => return focused.map(Order::Kill).into_iter().collect(),
            Action::Mode(name) => {
                if self.settings.bindings.has_mode(&name) && name != self.mode {
                    self.mode.clone_from(&name);
                    return vec![Order::Mode(name)];
                }
            }
            Action::Search(None) => self.search_begins(),
            Action::Search(Some(way)) => {
                self.goes_through_the_hits(match way {
                    keys::Way::Next => Dir::Right,
                    keys::Way::Previous => Dir::Left,
                });
            }
            Action::Focus(dir) => self.focus_towards(dir),
            Action::Move(dir) => {
                if let Some(id) = focused {
                    self.move_towards(id, dir);
                }
            }
            Action::Workspace(number) => {
                if (1..=MAX_WORKSPACE).contains(&number) {
                    let here = match self.is_open() {
                        true => self.in_view(),
                        false => self.here,
                    };
                    let back = self
                        .previous
                        .filter(|_| self.settings.back_and_forth && here == Some(number));
                    self.show_workspace(back.unwrap_or(number));
                }
            }
            Action::SwitchWindow(way) => self.switch_window(way),
            Action::StepWorkspace(way) => self.step_workspace(way),
            Action::PreviousWorkspace => {
                if let Some(number) = self.previous {
                    self.show_workspace(number);
                }
            }
            Action::SendToWorkspace(number) => {
                if let Some(id) = focused
                    && (1..=MAX_WORKSPACE).contains(&number)
                {
                    let before = self.window_workspace(id);
                    self.send_to_workspace(id, number);
                    let moved = self.window_workspace(id) != before;
                    if let Some(window) = self.windows.get_mut(&id) {
                        window.chosen |= moved && window.floating;
                    }
                }
            }
            Action::MoveWorkspace(dir) => self.move_workspace(dir),
            Action::SendToScratchpad(pad) => {
                if let Some(id) = focused {
                    self.send_to_pad(id, pad);
                }
            }
            Action::Scratchpad(pad) => return self.call_pad(&pad),
            Action::Fullscreen => {
                if let Some(id) = focused {
                    let on = !self.is_fullscreen(id);
                    self.set_fullscreen(id, on);
                }
            }
            Action::Maximize => {
                if let Some(id) = focused {
                    let on = !self.is_maximized(id);
                    self.set_maximized(id, on);
                }
            }
            Action::FakeFullscreen => {
                if let Some(id) = focused
                    && let Some(window) = self.windows.get_mut(&id)
                {
                    window.fake_fullscreen = !window.fake_fullscreen;
                    if window.fake_fullscreen {
                        window.fullscreen = false;
                    }
                }
            }
            Action::Pin => {
                if let Some(id) = focused {
                    if !self.is_floating(id) {
                        self.float(id);
                    }
                    if let Some(window) = self.windows.get_mut(&id).filter(|window| window.floating)
                    {
                        window.chosen = true;
                        window.pinned = !window.pinned;
                        window.pin_waits = false;
                        window.pinned_home = None;
                    }
                }
            }
            Action::Unswallow => {
                if let Some(id) = focused {
                    self.unswallow(id);
                }
            }
            Action::NameWorkspace(name) => self.name_by_hand(&name),
            Action::FocusUrgent => {
                let urgent = self
                    .windows
                    .iter()
                    .filter(|(id, window)| {
                        window.has_a_spot()
                            && window.urgent
                            && Some(self.in_front_of(**id)) != focused
                    })
                    .max_by_key(|(_, window)| window.asked)
                    .map(|(id, _)| *id);
                if let Some(id) = urgent {
                    self.activation_requested(id, true);
                }
            }
            Action::FocusWindow(number) => {
                let named = |(_, window): &(&WindowId, &Window)| window.number == Some(number);
                let id = self.windows.iter().find(named).map(|(id, _)| *id);
                if let Some(id) = id.filter(|id| self.can_come_up(*id)) {
                    self.activation_requested(id, true);
                }
            }
            Action::Float => {
                if let Some(id) = focused {
                    if let Some(window) = self.windows.get_mut(&id) {
                        window.chosen = true;
                    }
                    if self.is_floating(id) {
                        self.let_go_of(id);
                        self.tile(id);
                    } else {
                        self.float(id);
                    }
                }
            }
            Action::FocusLayer => {
                if let Some(id) = focused {
                    self.focus_other_layer(id);
                }
            }
            Action::FlipSplit => {
                if let Some(id) = focused {
                    let number = self.windows.get(&id).map(|window| window.workspace);
                    if let Some(number) = number
                        && self.layout_of(number) == Layout::Dwindle
                        && let Some(workspace) = self.workspaces.get_mut(&number)
                    {
                        workspace.tree.flip(id);
                    }
                }
            }
            Action::Layout(layout) => {
                let number = focused
                    .and_then(|id| self.window_workspace(id))
                    .or_else(|| self.in_view())
                    .unwrap_or(1);
                self.workspaces.entry(number).or_default().layout = Some(layout);
                self.new_layout = Some(layout);
            }
            Action::SwapMaster => {
                if let Some(id) = focused {
                    self.swap_master(id);
                }
            }
            Action::NextWidth => {
                if let Some(id) = focused {
                    self.next_width(id);
                }
            }
            Action::Overview => self.turn_overview(),
            Action::CenterWindow => {
                if let Some(id) = focused {
                    self.center(id);
                }
            }
            Action::Resize(dir) => {
                if let Some(id) = focused {
                    self.resize(id, dir);
                }
            }
        }
        Vec::new()
    }

    fn visible(&self, id: WindowId) -> bool {
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return false;
        };
        self.workspaces
            .get(&window.workspace)
            .and_then(|workspace| workspace.output)
            .and_then(|output| self.outputs.get(&output))
            .is_some_and(|output| output.shown == Some(window.workspace))
    }

    fn fullscreen_holds_focus(&self, id: WindowId) -> bool {
        let Some(number) = self.window_workspace(id) else {
            return false;
        };
        let Some(workspace) = self.workspaces.get(&number) else {
            return false;
        };
        workspace
            .history
            .last()
            .is_some_and(|last| *last != id && self.is_fullscreen(*last))
    }

    fn covered(&self, id: WindowId) -> bool {
        self.window_workspace(id)
            .and_then(|number| self.fullscreen_on(number))
            .is_some_and(|cover| cover != id)
    }

    fn fullscreen_on(&self, number: u32) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|(_, window)| window.placed && window.workspace == number && window.fullscreen)
            .map(|(id, _)| *id)
    }

    fn parent_workspace(&self, id: WindowId) -> Option<u32> {
        self.stands_over(id)
            .and_then(|parent| self.window_workspace(parent))
    }

    fn screen_id(&self, id: WindowId) -> Option<OutputId> {
        let window = self.windows.get(&id)?;
        self.workspaces.get(&window.workspace)?.output
    }

    fn screen_of(&self, id: WindowId) -> Option<&Output> {
        self.outputs.get(&self.screen_id(id)?)
    }

    fn origin(&self, id: WindowId) -> (i32, i32) {
        self.screen_of(id)
            .map_or((0, 0), |output| (output.rect.x, output.rect.y))
    }

    fn relative(&self, id: WindowId, rect: Rect) -> Rect {
        let (ox, oy) = self.origin(id);
        rect.moved(ox.saturating_neg(), oy.saturating_neg())
    }

    fn float_rect(&self, id: WindowId) -> Option<Rect> {
        let Some(saved) = self.windows.get(&id).and_then(|window| window.float_at) else {
            return self.placement(id).map(|rect| self.relative(id, rect));
        };
        let screen = self
            .screen_of(id)
            .map(|output| (output.rect, output.room()))
            .filter(|(rect, _)| !rect.is_empty());
        Some(screen.map_or(saved, |(screen, room)| {
            self.in_reach(id, saved.moved(screen.x, screen.y), room)
                .moved(screen.x.saturating_neg(), screen.y.saturating_neg())
        }))
    }

    fn float_if_wanted(&mut self, id: WindowId) {
        let wanted = self.windows.get(&id).is_some_and(|window| {
            window.placed && !window.floating && !window.chosen && wants_float(window)
        });
        if wanted {
            self.float(id);
            if let Some(window) = self.windows.get_mut(&id) {
                window.float_at = None;
            }
        }
    }

    fn focus(&mut self, id: WindowId, raise: bool) {
        if self.covered(id) {
            return;
        }
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return;
        };
        let number = window.workspace;
        let floating = window.floating;
        let shown = self.visible(id);
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return;
        };
        workspace.history.retain(|other| *other != id);
        workspace.history.push(id);
        workspace.eye.glanced = None;
        if raise && floating {
            workspace.floats.retain(|other| *other != id);
            workspace.floats.push(id);
        }
        if let Some(output) = workspace.output.filter(|_| shown) {
            self.look_at(output);
        }
        self.end_maximize_under_focus(number);
    }

    fn end_maximize_under_each_focus(&mut self) {
        let numbers: Vec<u32> = self.workspaces.keys().copied().collect();
        for number in numbers {
            self.end_maximize_under_focus(number);
        }
    }

    fn end_maximize_under_focus(&mut self, number: u32) {
        let Some(focus) = self
            .workspaces
            .get(&number)
            .and_then(|workspace| workspace.history.last().copied())
        else {
            return;
        };
        if self.is_floating(focus) {
            return;
        }
        for (other, window) in &mut self.windows {
            if *other != focus && window.placed && window.workspace == number {
                window.maximized = false;
            }
        }
    }

    fn set_fullscreen(&mut self, id: WindowId, on: bool) {
        if self.is_fullscreen(id) != on {
            self.let_go_of(id);
        }
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        if on {
            for (other, window) in &mut self.windows {
                if *other != id && window.placed && window.workspace == number {
                    window.fullscreen = false;
                }
            }
        }
        if let Some(window) = self.windows.get_mut(&id) {
            window.fullscreen = on;
            if on {
                window.fake_fullscreen = false;
            }
        }
        if on {
            self.focus(id, true);
        }
    }

    fn set_maximized(&mut self, id: WindowId, on: bool) {
        if self.is_maximized(id) != on {
            self.let_go_of(id);
        }
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        if on {
            for (other, window) in &mut self.windows {
                if *other != id && window.placed && window.workspace == number {
                    window.maximized = false;
                }
            }
        }
        if let Some(window) = self.windows.get_mut(&id) {
            window.maximized = on;
        }
        if on {
            self.focus(id, true);
        }
    }

    fn float(&mut self, id: WindowId) {
        let rect = self.placement(id).map(|rect| self.relative(id, rect));
        let Some(window) = self.windows.get_mut(&id).filter(|window| window.placed) else {
            return;
        };
        if window.floating {
            return;
        }
        window.floating = true;
        window.float_at = rect.or(window.float_at);
        let number = window.workspace;
        if let Some(workspace) = self.workspaces.get_mut(&number) {
            workspace.tree.remove(id);
            workspace.floats.retain(|other| *other != id);
            workspace.floats.push(id);
        }
    }

    fn tile(&mut self, id: WindowId) {
        let Some(window) = self.windows.get_mut(&id).filter(|window| window.placed) else {
            return;
        };
        if !window.floating {
            return;
        }
        window.floating = false;
        window.pad = None;
        window.pinned = false;
        window.pin_waits = false;
        window.spot = None;
        window.unsure = false;
        let number = window.workspace;
        let beside = self.beside(number, Some(id));
        if let Some(workspace) = self.workspaces.get_mut(&number) {
            workspace.floats.retain(|other| *other != id);
            workspace.tree.insert(id, beside);
        }
        self.end_maximize_under_focus(number);
    }

    pub fn toast(&mut self) -> Option<News> {
        let layout = self.new_layout.take().filter(|_| !self.zooms())?;
        Some(News {
            toast: self.settings.toast?,
            layout,
            on: self.focused_output?,
        })
    }

    fn layout_of(&self, number: u32) -> Layout {
        self.workspaces
            .get(&number)
            .and_then(|workspace| workspace.layout)
            .or_else(|| self.settings.layouts.get(&number).copied())
            .unwrap_or(self.settings.layout)
    }

    fn beside(&self, number: u32, not: Option<WindowId>) -> Option<WindowId> {
        if self.layout_of(number) == Layout::Master {
            return None;
        }
        self.last_tiled(number, not)
    }

    fn swap_master(&mut self, id: WindowId) {
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return;
        };
        if window.floating || window.fullscreen {
            return;
        }
        let number = window.workspace;
        if self.layout_of(number) != Layout::Master {
            return;
        }
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return;
        };
        let windows = workspace.tree.windows();
        let other = match windows.as_slice() {
            [first, second, ..] if *first == id => *second,
            [first, ..] => *first,
            [] => return,
        };
        if other != id {
            workspace.tree.swap(id, other);
        }
    }

    fn last_tiled(&self, number: u32, not: Option<WindowId>) -> Option<WindowId> {
        let workspace = self.workspaces.get(&number)?;
        workspace
            .history
            .iter()
            .rev()
            .copied()
            .find(|id| Some(*id) != not && workspace.tree.contains(*id))
    }

    fn focus_other_layer(&mut self, id: WindowId) {
        let floating = self.is_floating(id);
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        let other = self.workspaces.get(&number).and_then(|workspace| {
            workspace
                .history
                .iter()
                .rev()
                .copied()
                .find(|other| self.is_floating(*other) != floating)
        });
        if let Some(other) = other {
            self.focus(other, true);
        }
    }

    fn focus_towards(&mut self, dir: Dir) {
        if self.focus_on_cards(dir) {
            return;
        }
        let focused = self.focused_window();
        let from = focused
            .and_then(|id| Some(self.part_in_view(id, self.home(id)?)))
            .or_else(|| self.focused_output_rect());
        let Some(from) = from else {
            return;
        };
        if let Some(id) = focused {
            let along = match dir {
                Dir::Left => self.next_on_the_strip(id, false),
                Dir::Right => self.next_on_the_strip(id, true),
                Dir::Up | Dir::Down => None,
            };
            if let Some(next) = along.filter(|next| !self.covered(*next)) {
                self.focus(next, true);
                return;
            }
            let floating = self.is_floating(id);
            let there: Vec<(i64, WindowId)> = self
                .placements
                .iter()
                .filter(|(other, _)| **other != id && self.is_floating(**other) == floating)
                .filter(|(other, _)| !self.is_fullscreen(**other) && !self.covered(**other))
                .filter(|(other, _)| self.beside_or_lit(id, **other))
                .filter(|(other, _)| self.is_entered_at(id, **other))
                .filter_map(|(other, placement)| {
                    let rect = placement.home.or(placement.rect)?;
                    let rect = self.part_in_view(*other, rect);
                    Some((beyond(from, rect, dir)?, *other))
                })
                .collect();
            if let Some((_, nearest)) = there.iter().min() {
                let before = self
                    .screen_id(*nearest)
                    .and_then(|screen| self.screen_before(screen, from, dir));
                let best = match before {
                    Some(screen) => there
                        .iter()
                        .filter(|(_, other)| self.screen_id(*other) == Some(screen))
                        .min()
                        .map(|(_, other)| *other),
                    None => Some(*nearest),
                };
                match (best, before) {
                    (Some(other), _) => self.focus(other, true),
                    (None, Some(screen)) => self.look_at(screen),
                    (None, None) => {}
                }
                return;
            }
        }
        if let Some(output) = self.output_towards(from, dir, Output::shows) {
            self.look_at(self.screen_before(output, from, dir).unwrap_or(output));
        }
    }

    fn screen_before(&self, far: OutputId, from: Rect, dir: Dir) -> Option<OutputId> {
        let far = self.outputs.get(&far)?.rect;
        let home = self.focused_output_rect()?;
        let from = Some(from.within(home))
            .filter(|part| !part.is_empty())
            .unwrap_or(home);
        self.outputs_towards(from, dir, &Output::shows)
            .filter_map(|(apart, id)| Some((self.outputs.get(&id)?.rect, apart, id)))
            .filter(|(rect, ..)| in_the_way(from, *rect, dir) && past(*rect, far, dir))
            .min_by_key(|(rect, apart, id)| (near_edge(*rect, dir), *apart, *id))
            .map(|(.., id)| id)
    }

    fn is_entered_at(&self, from: WindowId, other: WindowId) -> bool {
        self.on_a_strip(other).is_none_or(|number| {
            self.window_workspace(from) != Some(number)
                && self.last_tiled(number, None) == Some(other)
        })
    }

    fn beside_or_lit(&self, id: WindowId, other: WindowId) -> bool {
        let number = self.window_workspace(other);
        number == self.window_workspace(id)
            || number
                .and_then(|number| self.workspaces.get(&number)?.output)
                .and_then(|output| self.outputs.get(&output))
                .is_some_and(|output| !output.held)
    }

    fn focused_output_rect(&self) -> Option<Rect> {
        Some(self.outputs.get(&self.focused_output?)?.rect)
    }

    fn output_towards(
        &self,
        from: Rect,
        dir: Dir,
        wanted: impl Fn(&Output) -> bool,
    ) -> Option<OutputId> {
        self.outputs_towards(from, dir, &wanted)
            .min()
            .map(|(_, id)| id)
    }

    fn outputs_towards<'a>(
        &'a self,
        from: Rect,
        dir: Dir,
        wanted: &'a impl Fn(&Output) -> bool,
    ) -> impl Iterator<Item = (i64, OutputId)> + 'a {
        let current = self.focused_output;
        self.outputs
            .iter()
            .filter(move |(id, output)| {
                wanted(output) && Some(**id) != current && !output.held && !output.rect.is_empty()
            })
            .filter_map(move |(id, output)| Some((beyond(from, output.rect, dir)?, *id)))
    }

    fn move_towards(&mut self, id: WindowId, dir: Dir) {
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return;
        };
        let number = window.workspace;
        if window.floating {
            let (dx, dy) = step(dir, FLOAT_STEP);
            let rect = self.float_rect(id);
            if let Some(window) = self.windows.get_mut(&id) {
                window.stands_by_hand(rect.map(|rect| rect.moved(dx, dy)));
            }
            if self.float_rect(id) != rect {
                self.remember_place(id);
            }
            return;
        }
        let Some(from) = self.placement(id) else {
            return;
        };
        let along = match dir {
            Dir::Left => self.next_on_the_strip(id, false),
            Dir::Right => self.next_on_the_strip(id, true),
            Dir::Up | Dir::Down => None,
        };
        if let Some(next) = along.filter(|_| !self.is_fullscreen(id)) {
            if let Some(workspace) = self.workspaces.get_mut(&number) {
                workspace.tree.swap(id, next);
            }
            return;
        }
        let from = self.part_in_view(id, from);
        let tiled = match self.on_a_strip(id) {
            Some(_) => Vec::new(),
            None => self.tiled_windows(number),
        };
        let slants = !self.goes_only_straight(dir);
        let best = tiled
            .iter()
            .filter(|other| **other != id)
            .filter_map(|other| {
                let there = self.placement(*other)?;
                let blocks = in_the_way(from, there, dir);
                Some((beyond(from, there, dir)?, *other, blocks))
            })
            .filter(|(.., blocks)| *blocks || slants)
            .min();
        if best.is_none_or(|(.., blocks)| !blocks) && self.move_on_cards(id, from, dir) {
            return;
        }
        let home = self.screen_id(id);
        let screen = self.screen_of(id).map(|output| output.rect);
        let next = self.screen_back_or_towards(id, from, dir, |output| {
            output.shows() && screen.is_some_and(|screen| past(screen, output.rect, dir))
        });
        if let Some((_, other, blocks)) = best
            && (blocks || next.is_none())
        {
            if let Some(workspace) = self.workspaces.get_mut(&number) {
                workspace.tree.swap(id, other);
            }
            return;
        }
        let Some(output) =
            next.or_else(|| self.screen_back_or_towards(id, from, dir, Output::shows))
        else {
            return;
        };
        let Some(target) = self.outputs.get(&output).and_then(|output| output.shown) else {
            return;
        };
        self.enters(id, target, from, dir);
        if let Some(window) = self.windows.get_mut(&id) {
            window.crossed = home.map(|home| Crossed {
                home,
                back: opposite(dir),
                workspace: target,
            });
        }
        self.focus(id, true);
    }

    fn screen_back_or_towards(
        &self,
        id: WindowId,
        from: Rect,
        dir: Dir,
        wanted: impl Fn(&Output) -> bool,
    ) -> Option<OutputId> {
        let home = self
            .windows
            .get(&id)
            .and_then(|window| Some((window.crossed?, window.workspace)))
            .filter(|(crossed, workspace)| crossed.back == dir && crossed.workspace == *workspace)
            .map(|(crossed, _)| crossed.home);
        self.outputs_towards(from, dir, &wanted)
            .find(|(_, output)| Some(*output) == home)
            .or_else(|| self.outputs_towards(from, dir, &wanted).min())
            .map(|(_, output)| output)
    }

    fn resize(&mut self, id: WindowId, dir: Dir) {
        let (dx, dy) = step(dir, RESIZE_STEP);
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return;
        };
        if window.fullscreen {
            return;
        }
        if window.floating {
            let (min, max) = (window.min, window.max);
            let from = self.float_rect(id);
            if let (Some(from), Some(window)) = (from, self.windows.get_mut(&id)) {
                let rect = resized(from, EDGE_RIGHT | EDGE_BOTTOM, dx, dy, min, max);
                window.stands_by_hand(Some(rect));
            }
            if self.float_rect(id) != from {
                self.remember_place(id);
            }
            return;
        }
        let number = window.workspace;
        let area = self
            .workspaces
            .get(&number)
            .and_then(|workspace| workspace.output)
            .and_then(|output| self.outputs.get(&output))
            .map(|output| output.room().inset(self.settings.gaps_outer));
        let layout = self.layout_of(number);
        if let (Layout::Scrolling, Some(area)) = (layout, area) {
            let gap = self.settings.gaps_inner;
            let share = strip::wider(self.share_of(id), dx, area, gap);
            if let Some(window) = self.windows.get_mut(&id).filter(|_| dx != 0) {
                window.share = Some(share);
            }
            return;
        }
        if let (Some(area), Some(workspace)) = (area, self.workspaces.get_mut(&number)) {
            match layout {
                Layout::Dwindle => {
                    workspace.tree.resize(id, area, dx, dy);
                }
                Layout::Master => {
                    let share = workspace.share.unwrap_or(master::DEFAULT_SHARE);
                    workspace.share = Some(dwindle::pushed(share, dx, area.width));
                }
                Layout::Scrolling => {}
            }
        }
    }

    fn show_workspace(&mut self, number: u32) {
        let its_own = self
            .workspaces
            .get(&number)
            .and_then(|workspace| workspace.output)
            .filter(|output| self.outputs.contains_key(output));
        let Some(output) = its_own.or_else(|| self.screen_for(number)) else {
            if self.workspaces.contains_key(&number) {
                self.focused_output = None;
                self.left_in = Some(number);
            }
            return;
        };
        self.workspaces.entry(number).or_default().output = Some(output);
        self.turn(output, number);
        self.look_at(output);
    }

    fn screen_for(&self, number: u32) -> Option<OutputId> {
        self.on_a_spare(number)
            .or_else(|| self.tied_to(number))
            .or_else(|| self.lit())
    }

    fn turn(&mut self, output: OutputId, number: u32) {
        let Some(out) = self.outputs.get(&output) else {
            return;
        };
        let identity = out.identity.clone();
        if let Some(before) = out.shown.filter(|before| *before != number) {
            let pinned = self.pinned_on(before, |_| true);
            self.carry(&pinned, number);
            if let Some(out) = self.outputs.get_mut(&output) {
                out.before = Some(before);
            }
        }
        if let Some(out) = self.outputs.get_mut(&output) {
            out.shown = Some(number);
        }
        let at_home = self
            .workspaces
            .get(&number)
            .is_some_and(|workspace| workspace.home.is_some() && workspace.home == identity);
        if at_home {
            for workspace in self.workspaces.values_mut() {
                if workspace.home == identity {
                    workspace.front = false;
                }
            }
        }
    }

    fn pinned_on(&self, number: u32, wanted: impl Fn(&Window) -> bool) -> Vec<WindowId> {
        self.workspaces
            .get(&number)
            .map(|workspace| workspace.floats.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| {
                self.windows
                    .get(id)
                    .is_some_and(|window| window.placed && window.pinned && wanted(window))
            })
            .collect()
    }

    fn carry(&mut self, windows: &[WindowId], number: u32) {
        for (at, id) in windows.iter().enumerate() {
            let Some(window) = self.windows.get_mut(id) else {
                continue;
            };
            window.fullscreen = false;
            let home = window.pinned_home.clone();
            self.send_to_workspace(*id, number);
            if let Some(window) = self.windows.get_mut(id) {
                window.pinned_home = home;
            }
            if let Some(workspace) = self.workspaces.get_mut(&number) {
                workspace.history.retain(|other| other != id);
                workspace
                    .history
                    .insert(at.min(workspace.history.len()), *id);
            }
        }
    }

    fn move_workspace(&mut self, dir: Dir) {
        let Some(from) = self.focused_output else {
            return;
        };
        let Some((rect, number)) = self
            .outputs
            .get(&from)
            .filter(|output| !output.held)
            .and_then(|output| Some((output.rect, output.shown?)))
        else {
            return;
        };
        let Some(to) = self.output_towards(rect, dir, |_| true) else {
            return;
        };
        let Some(home) = self.outputs.get(&to).map(|output| output.identity.clone()) else {
            return;
        };
        let before = self
            .outputs
            .get(&from)
            .and_then(|output| output.before)
            .filter(|before| {
                *before != number
                    && self
                        .workspaces
                        .get(before)
                        .is_some_and(|workspace| workspace.output == Some(from))
            });
        let Some(next) = before.or_else(|| self.new_on(from)) else {
            return;
        };
        self.show_on(from, next);
        let by_hand = !self.belongs_on(number, to);
        if let Some(workspace) = self.workspaces.get_mut(&number) {
            workspace.home = home;
            workspace.by_hand = by_hand;
            workspace.front = false;
        }
        self.show_on(to, number);
        self.look_at(to);
    }

    fn show_on(&mut self, output: OutputId, number: u32) {
        self.workspaces.entry(number).or_default().output = Some(output);
        self.turn(output, number);
    }

    fn next_for(&self, id: OutputId) -> Option<u32> {
        let output = self.outputs.get(&id)?;
        let shown = |number: &u32| {
            self.outputs
                .values()
                .any(|output| output.shown == Some(*number))
        };
        let own: Vec<(u32, &Workspace)> = self
            .workspaces
            .iter()
            .filter(|(number, workspace)| workspace.output == Some(id) && !shown(number))
            .map(|(number, workspace)| (*number, workspace))
            .collect();
        let front = own.iter().find(|(_, workspace)| {
            workspace.front && workspace.home.is_some() && workspace.home == output.identity
        });
        let before = own
            .iter()
            .find(|(number, _)| output.before == Some(*number));
        front
            .or(before)
            .or(own.first())
            .map(|(number, _)| *number)
            .or_else(|| self.new_on(id))
    }

    fn new_on(&self, id: OutputId) -> Option<u32> {
        if self.outputs.get(&id).is_none_or(|output| output.held) {
            return None;
        }
        self.unused(|number| {
            self.settings.ties.contains_key(&number) && self.belongs_on(number, id)
        })
        .or_else(|| self.unused(|number| self.belongs_on(number, id)))
        .or_else(|| self.unused(|number| self.tied_to(number).is_none()))
    }

    fn unused(&self, wanted: impl Fn(u32) -> bool) -> Option<u32> {
        (1..=MAX_WORKSPACE).find(|number| !self.workspaces.contains_key(number) && wanted(*number))
    }

    fn belongs_on(&self, number: u32, id: OutputId) -> bool {
        let Some(output) = self.outputs.get(&id).filter(|output| !output.held) else {
            return false;
        };
        let identity = output.identity.as_ref();
        match self.settings.ties.get(&number) {
            Some(name) => output.goes_by(name),
            None => {
                let recalled = self.recalled.get(&number);
                recalled.is_some() && recalled == identity
            }
        }
    }

    fn tied_to(&self, number: u32) -> Option<OutputId> {
        let workspace = self.workspaces.get(&number);
        let home = workspace.and_then(|workspace| workspace.home.as_ref());
        let on = workspace.and_then(|workspace| workspace.output);
        let named = || {
            self.outputs
                .iter()
                .filter(|(id, _)| self.belongs_on(number, **id))
        };
        named()
            .find(|(_, output)| home.is_some() && output.identity.as_ref() == home)
            .or_else(|| named().find(|(id, _)| Some(**id) == on))
            .or_else(|| named().next())
            .map(|(id, _)| *id)
    }

    fn ties_give_homes(&mut self) {
        let homes: Vec<(u32, String)> = self
            .workspaces
            .iter()
            .filter(|(_, workspace)| !workspace.by_hand)
            .filter(|(_, workspace)| {
                let output = workspace.output.and_then(|on| self.outputs.get(&on));
                output.is_none_or(|output| !output.held || output.identity != workspace.home)
            })
            .filter_map(|(number, _)| {
                let output = self.outputs.get(&self.tied_to(*number)?)?;
                Some((*number, output.identity.clone()?))
            })
            .collect();
        for (number, home) in homes {
            if let Some(workspace) = self.workspaces.get_mut(&number) {
                workspace.home = Some(home);
            }
        }
    }

    fn follow_the_person(&mut self) {
        if self.is_open() {
            return;
        }
        let now = self.in_view();
        if now.is_some() && now != self.here {
            self.previous = self
                .here
                .or(self.previous)
                .filter(|before| Some(*before) != now);
            self.here = now;
        }
    }

    fn homes(&self) -> Vec<(OutputId, String)> {
        self.outputs
            .iter()
            .filter(|(_, output)| !output.held)
            .filter_map(|(id, output)| Some((*id, output.identity.clone()?)))
            .collect()
    }

    fn workspaces_go_home(&mut self) -> BTreeSet<u32> {
        let mut came = BTreeSet::new();
        for (to, identity) in self.homes() {
            came.extend(self.gather(to, &identity));
        }
        came
    }

    fn pinned_go_home(&mut self, came: &BTreeSet<u32>) {
        for (to, identity) in self.homes() {
            let Some(shown) = self.outputs.get(&to).and_then(|output| output.shown) else {
                continue;
            };
            let away: Vec<u32> = self
                .workspaces
                .iter()
                .filter(|(number, workspace)| {
                    let elsewhere = workspace
                        .output
                        .and_then(|output| self.outputs.get(&output))
                        .is_none_or(|output| output.identity.as_ref() != Some(&identity));
                    **number != shown && (elsewhere || came.contains(number))
                })
                .map(|(number, _)| *number)
                .collect();
            for number in away {
                let pinned = self.pinned_on(number, |window| {
                    window.pinned_home.as_ref() == Some(&identity)
                });
                self.carry(&pinned, shown);
            }
        }
    }

    fn gather(&mut self, to: OutputId, identity: &String) -> Vec<u32> {
        let focused = self.in_view();
        let astray: Vec<(u32, Option<OutputId>)> = self
            .workspaces
            .iter()
            .filter(|(_, workspace)| {
                workspace.home.as_ref() == Some(identity)
                    && workspace
                        .output
                        .and_then(|output| self.outputs.get(&output))
                        .is_none_or(|output| output.identity.as_ref() != Some(identity))
            })
            .map(|(number, workspace)| (*number, workspace.output))
            .collect();
        let came: Vec<u32> = astray.iter().map(|(number, _)| *number).collect();
        if came.is_empty() {
            return came;
        }
        for (number, from) in &astray {
            let shown_on = from.filter(|from| {
                self.outputs
                    .get(from)
                    .is_some_and(|output| output.shown == Some(*number))
            });
            if let Some(workspace) = self.workspaces.get_mut(number) {
                workspace.output = Some(to);
            }
            let Some(from) = shown_on else {
                continue;
            };
            let strangers = self.pinned_on(*number, |window| {
                window.pinned_home.as_ref() != Some(identity)
            });
            let next = self.next_for(from);
            if let Some(next) = next {
                self.workspaces.entry(next).or_default().output = Some(from);
                self.carry(&strangers, next);
            } else {
                self.adrift.insert(*number);
            }
            if let Some(output) = self.outputs.get_mut(&from) {
                output.shown = next;
            }
        }
        let empty = self
            .outputs
            .get(&to)
            .and_then(|output| output.shown)
            .is_none_or(|shown| {
                !self
                    .windows
                    .values()
                    .any(|window| window.placed && window.workspace == shown)
            });
        if let Some(number) = focused.filter(|number| came.contains(number)) {
            self.turn(to, number);
            self.look_at(to);
        } else if empty && let Some(number) = self.next_for(to) {
            self.turn(to, number);
        }
        came
    }

    fn settle(&mut self) {
        let identities: BTreeMap<OutputId, String> = self
            .outputs
            .iter()
            .filter_map(|(id, output)| Some((*id, output.identity.clone()?)))
            .collect();
        for (number, workspace) in &mut self.workspaces {
            let recalled = self
                .recalled
                .remove(number)
                .filter(|_| !self.settings.ties.contains_key(number));
            if workspace.home.is_none() {
                workspace.home = recalled.or_else(|| {
                    workspace
                        .output
                        .and_then(|output| identities.get(&output).cloned())
                });
            }
            if let Some(home) = &workspace.home {
                self.known.moves(*number, home);
            }
        }
        for window in self.windows.values_mut() {
            if !window.pinned {
                window.pinned_home = None;
            } else if window.pinned_home.is_none() {
                window.pinned_home = self
                    .workspaces
                    .get(&window.workspace)
                    .and_then(|workspace| workspace.output)
                    .and_then(|output| identities.get(&output).cloned());
            }
        }
    }

    fn send_to_workspace(&mut self, id: WindowId, number: u32) {
        let Some(window) = self.windows.get(&id).filter(|window| window.placed) else {
            return;
        };
        let from = window.workspace;
        if from == number {
            return;
        }
        let floating = window.floating;
        let new_on = self.screen_for(number);
        if new_on.is_none() && !self.workspaces.contains_key(&number) {
            return;
        }
        if let Some(workspace) = self.workspaces.get_mut(&from) {
            workspace.tree.remove(id);
            workspace.floats.retain(|other| *other != id);
            workspace.history.retain(|other| *other != id);
        }
        self.end_maximize_under_focus(from);
        let target = self.workspaces.entry(number).or_default();
        if target.output.is_none() {
            target.output = new_on;
        }
        let beside = if floating {
            None
        } else {
            self.beside(number, None)
        };
        let fullscreen_there = self
            .windows
            .values()
            .any(|window| window.placed && window.workspace == number && window.fullscreen);
        if let Some(target) = self.workspaces.get_mut(&number) {
            if floating {
                target.floats.push(id);
            } else {
                target.tree.insert(id, beside);
            }
            if fullscreen_there {
                target.history.insert(0, id);
            } else {
                target.history.push(id);
            }
        }
        if let Some(window) = self.windows.get_mut(&id) {
            window.workspace = number;
            window.crossed = None;
            window.pinned_home = None;
            window.maximized = false;
            if fullscreen_there {
                window.fullscreen = false;
            }
        }
        self.end_maximize_under_focus(number);
    }

    fn give_outputs_workspaces(&mut self) {
        let main = self.main_lit();
        let mut ids: Vec<OutputId> = self.outputs.keys().copied().collect();
        ids.sort_by_key(|id| Some(*id) != main);
        for id in ids {
            let shown = self.outputs.get(&id).and_then(|output| output.shown);
            let fine = shown
                .and_then(|number| self.workspaces.get(&number))
                .is_some_and(|workspace| workspace.output == Some(id));
            if fine {
                continue;
            }
            if let Some(number) = self.next_for(id) {
                self.show_on(id, number);
            } else if let Some(output) = self.outputs.get_mut(&id) {
                output.shown = None;
                self.adrift.extend(shown);
            }
        }
    }

    fn leave_an_empty_screen(&mut self) {
        let here = self.focused_output.and_then(|id| self.outputs.get(&id));
        if here.is_none_or(Output::shows) {
            return;
        }
        let mut others = self.outputs.iter();
        if let Some((id, _)) = others.find(|(_, output)| !output.held && output.shows()) {
            self.look_at(*id);
        }
    }

    fn place_new_windows(&mut self) -> bool {
        let new = |id: &WindowId| {
            self.windows
                .get(id)
                .is_some_and(|window| !window.has_a_spot())
        };
        let moving: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(id, window)| {
                let joins = window.stands_by_itself()
                    && self
                        .stands_over(**id)
                        .is_some_and(|parent| window.pad.is_some() || new(&parent));
                joins || new(id)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in self.parents_first(&moving) {
            let Some(window) = self.windows.get(&id) else {
                continue;
            };
            if window.placed {
                self.leave_pad_for_parent(id);
                self.join_parent(id);
            }
            let Some(window) = self.windows.get(&id).filter(|window| !window.placed) else {
                continue;
            };
            let wanted = self.wanted_at_first(window);
            let (parent, activate) = (window.parent, window.activate);
            if let Some(window) = self.windows.get_mut(&id) {
                window.swallows = wanted.swallow == Some(true);
            }
            if self.opens_quietly(id) {
                self.summoned.retain(|other| *other != Summoned::New(id));
            }
            let stands = self.stands_over(id);
            if let Some(parent) = stands.filter(|parent| self.is_stowed(*parent)) {
                if activate && wanted.focus != Some(false) {
                    let mut later = self.summoned.clone();
                    if later.is_empty() {
                        later.push(Summoned::Window(id));
                    }
                    self.bring_back(parent);
                    self.summoned = later;
                } else {
                    self.wait_with(id, parent);
                    continue;
                }
            }
            if let (None, Some(Place::Scratchpad(pad))) = (parent, &wanted.place) {
                self.open_in_pad(id, pad.clone(), &wanted);
                continue;
            }
            if let Some(back) = self.swallower_of(id, &wanted) {
                self.swallow(back, id, &wanted);
                continue;
            }
            let quiet = wanted.focus == Some(false);
            let pinned = wanted.pin == Some(true);
            let sent = match parent {
                Some(_) => None,
                None => wanted.place.as_ref().and_then(|place| self.sent_to(place)),
            };
            let with_parent = self.parent_workspace(id);
            let mut number = with_parent.or(sent).or_else(|| self.in_view()).unwrap_or(1);
            let on = self
                .workspaces
                .get(&number)
                .and_then(|workspace| workspace.output)
                .or_else(|| self.tied_to(number))
                .or_else(|| self.lit());
            if pinned && with_parent.is_none() {
                let shown = on
                    .and_then(|on| self.outputs.get(&on))
                    .and_then(|output| output.shown);
                number = shown.or_else(|| self.in_view()).unwrap_or(number);
                if shown.is_none() {
                    self.adrift.insert(number);
                }
            }
            let workspace = self.workspaces.entry(number).or_default();
            if workspace.output.is_none() {
                workspace.output = on;
            }
            let beside = self.beside(number, None);
            let held = self.fullscreen_on(number).is_some();
            let pin_waits = pinned && with_parent.is_some() && !self.in_sight(number);
            let Some(window) = self.windows.get_mut(&id) else {
                continue;
            };
            window.floating = pinned || wanted.float.unwrap_or_else(|| wants_float(window));
            window.chosen = pinned || wanted.float == Some(false);
            window.pinned = pinned && !pin_waits;
            window.pin_waits = pin_waits;
            let ruled = Spot {
                size: wanted.size,
                position: wanted.position,
            };
            let remember = wanted.remember == Some(true);
            window.remembered = Whose::of(window.seen()).filter(|_| remember);
            let left = window.remembered.as_ref();
            let left = left.and_then(|whose| self.places.of(whose));
            window.spot = Some(left.unwrap_or(ruled))
                .filter(|spot| window.floating && *spot != Spot::default());
            window.fullscreen = wanted.fullscreen.unwrap_or(window.fullscreen);
            window.maximized = wanted.maximize.unwrap_or(window.maximized);
            window.placed = true;
            window.at_startup |= self.starting_up;
            window.look = None;
            window.asked_fullscreen = None;
            window.asked_maximized = None;
            window.workspace = number;
            let floating = window.floating;
            let maximized = window.maximized;
            window.maximized = false;
            if !floating && !held && !quiet {
                for (other, window) in &mut self.windows {
                    if *other != id && window.placed && window.workspace == number {
                        window.maximized = false;
                    }
                }
            }
            if let Some(workspace) = self.workspaces.get_mut(&number) {
                if floating {
                    let focused = workspace.history.last().filter(|_| quiet);
                    let under = focused
                        .and_then(|focused| workspace.floats.iter().position(|id| id == focused))
                        .unwrap_or(workspace.floats.len());
                    workspace.floats.insert(under, id);
                } else {
                    workspace.tree.insert(id, beside);
                }
                if held {
                    workspace.history.insert(0, id);
                } else if quiet {
                    let under = workspace.history.len().saturating_sub(1);
                    workspace.history.insert(under, id);
                } else {
                    workspace.history.push(id);
                }
            }
            if sent.is_some() && !quiet && self.in_view() != Some(number) {
                self.show_workspace(number);
            }
            let here = (self.focused_output, self.left_in);
            if self
                .windows
                .get(&id)
                .is_some_and(|window| window.fullscreen)
            {
                self.set_fullscreen(id, true);
            }
            if maximized {
                self.set_maximized(id, true);
            }
            if quiet {
                (self.focused_output, self.left_in) = here;
            }
            self.takes_activation(id, quiet);
        }
        !moving.is_empty()
    }

    pub(crate) fn takes_activation(&mut self, id: WindowId, quiet: bool) {
        let window = self.windows.get_mut(&id);
        let activate = window.is_some_and(|window| std::mem::take(&mut window.activate));
        if activate && !quiet && !self.is_summoned_last(id) {
            let later = self.summoned.clone();
            self.activation_requested(id, true);
            if !later.is_empty() {
                self.summoned = later;
            }
        }
    }

    fn wanted_at_first(&self, window: &Window) -> Wanted {
        let seen = Seen {
            at_startup: self.starting_up || window.at_startup,
            ..window.seen()
        };
        rules::wanted(&self.settings.rules, seen)
    }

    fn opens_quietly(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| {
            let wanted = self.wanted_at_first(window);
            let to_pad = matches!(wanted.place, Some(Place::Scratchpad(_)));
            wanted.focus == Some(false) && !(to_pad && window.parent.is_none())
        })
    }

    pub(crate) fn parents_first(&self, ids: &[WindowId]) -> Vec<WindowId> {
        let mut left: BTreeSet<WindowId> = ids.iter().copied().collect();
        let mut order = Vec::with_capacity(ids.len());
        for id in ids {
            let mut line = Vec::new();
            let mut next = Some(*id);
            while let Some(id) = next.filter(|id| left.remove(id)) {
                line.push(id);
                next = self.stands_over(id);
            }
            order.extend(line.into_iter().rev());
        }
        order
    }

    fn in_sight(&self, number: u32) -> bool {
        self.outputs
            .values()
            .any(|output| output.shown == Some(number))
    }

    fn dress(&mut self) {
        for window in self.windows.values_mut() {
            if window.look.is_none() {
                window.look = Some(rules::look(&self.settings, window.seen()));
            }
        }
    }

    fn look_of(&self, id: WindowId) -> Look {
        let Some(window) = self.windows.get(&id) else {
            return self.settings.look();
        };
        window
            .look
            .unwrap_or_else(|| rules::look(&self.settings, window.seen()))
    }

    fn waiting_pins_begin(&mut self) {
        let shown: BTreeSet<u32> = self
            .outputs
            .values()
            .filter_map(|output| output.shown)
            .collect();
        for window in self.windows.values_mut() {
            if window.pin_waits && window.placed && shown.contains(&window.workspace) {
                window.pin_waits = false;
                window.pinned = true;
            }
        }
    }

    fn sent_to(&self, place: &Place) -> Option<u32> {
        match place {
            Place::Workspace(number) => {
                Some(*number).filter(|number| (1..=MAX_WORKSPACE).contains(number))
            }
            Place::Monitor(name) => self
                .outputs
                .values()
                .find(|output| !output.held && output.goes_by(name))
                .and_then(|output| output.shown),
            Place::Scratchpad(_) => None,
        }
    }

    fn prune_workspaces(&mut self) {
        let shown: BTreeSet<u32> = self
            .outputs
            .values()
            .filter_map(|output| output.shown)
            .chain(self.left_in)
            .collect();
        let used: BTreeSet<u32> = self
            .windows
            .values()
            .filter(|window| window.placed)
            .map(|window| window.workspace)
            .collect();
        self.workspaces
            .retain(|number, _| shown.contains(number) || used.contains(number));
        let workspaces = &self.workspaces;
        for output in self.outputs.values_mut() {
            output.before = output
                .before
                .filter(|before| workspaces.contains_key(before));
        }
        self.adrift.retain(|number| workspaces.contains_key(number));
    }

    fn stand_new_floats(&mut self, drawn: bool) {
        let beside = self.beside_in_view();
        let waits = |window: &Window| {
            let mut beside = beside.iter();
            let mut seen = || {
                beside.any(|(_, number)| *number == window.workspace)
                    || self.in_sight(window.workspace)
            };
            window.waits_for_a_place() && seen()
        };
        if !self.windows.values().any(waits) {
            return;
        }
        let mut placements = self.place();
        placements.extend(self.placed_beside());
        let waiting: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(id, window)| window.waits_for_a_place() && placements.contains_key(id))
            .map(|(id, _)| *id)
            .collect();
        let mut unsure: BTreeSet<WindowId> = waiting.iter().copied().collect();
        let mut stood: BTreeMap<WindowId, (Rect, Rect)> = BTreeMap::new();
        for id in self.parents_first(&waiting) {
            let Some(window) = self.windows.get(&id) else {
                continue;
            };
            let Some(room) = placements
                .get(&id)
                .and_then(|placement| self.outputs.get(&placement.output))
                .map(Output::room)
            else {
                continue;
            };
            let spot = window.spot.unwrap_or_default();
            let border = self.look_of(id).border.around();
            let (narrowest, widest) = bounds(window.min.0, window.max.0);
            let (lowest, highest) = bounds(window.min.1, window.max.1);
            let size = spot
                .length(room, border, (narrowest, lowest), (widest, highest))
                .or(window.own_size().filter(|_| drawn));
            let Some((width, height)) = size else {
                continue;
            };
            let rect = match spot.stand(room, border, (width, height)) {
                Some(rect) => {
                    unsure.remove(&id);
                    rect
                }
                None => {
                    let parent = self.stands_over(id);
                    if parent.is_none_or(|parent| !unsure.contains(&parent)) {
                        unsure.remove(&id);
                    }
                    let over = parent.and_then(|parent| {
                        let placed = placements.get(&parent).and_then(|parent| parent.rect);
                        let covers = self.is_fullscreen(parent) || self.is_maximized(parent);
                        let new = stood.get(&parent).map(|(_, seen)| *seen);
                        new.filter(|_| !covers).or(placed)
                    });
                    Rect::new(0, 0, width, height).centred_in(over.unwrap_or(room))
                }
            };
            stood.insert(id, (rect, kept_in_view(rect, room)));
        }
        for (id, (rect, _)) in stood {
            let rect = self.relative(id, rect);
            if let Some(window) = self.windows.get_mut(&id) {
                window.float_at = Some(rect);
                window.unsure = unsure.contains(&id);
            }
        }
    }

    fn place(&self) -> BTreeMap<WindowId, Placement> {
        let mut placements = BTreeMap::new();
        for (id, output) in &self.outputs {
            if let Some(number) = output.shown {
                self.place_on(*id, number, &mut placements);
            }
        }
        placements
    }

    fn place_on(
        &self,
        output_id: OutputId,
        number: u32,
        placements: &mut BTreeMap<WindowId, Placement>,
    ) {
        let output = self.outputs.get(&output_id);
        let output = output.filter(|output| !output.rect.is_empty());
        let Some((output, workspace)) = output.zip(self.workspaces.get(&number)) else {
            return;
        };
        let room = output.room();
        let area = room.inset(self.settings.gaps_outer);
        let layout = self.layout_of(number);
        let tiles = match layout {
            Layout::Dwindle => workspace.tree.layout(area, self.settings.gaps_inner),
            Layout::Master => master::layout(
                &workspace.tree.windows(),
                area,
                self.settings.gaps_inner,
                workspace.share.unwrap_or(master::DEFAULT_SHARE),
            ),
            Layout::Scrolling => self
                .strip_shown(number)
                .map(|(strip, eye)| strip.tiles(eye.at))
                .unwrap_or_default(),
        };
        for tile in tiles {
            let look = self.look_of(tile.window).fitting(tile.rect);
            placements.insert(
                tile.window,
                Placement {
                    rect: Some(tile.rect.inset(look.border.around())),
                    home: None,
                    edges: tile.edges,
                    look,
                    output: output_id,
                    kept: layout == Layout::Scrolling,
                },
            );
        }
        for id in &workspace.floats {
            let rect = self
                .windows
                .get(id)
                .and_then(|window| window.float_at)
                .map(|rect| rect.moved(output.rect.x, output.rect.y))
                .map(|rect| self.in_reach(*id, rect, room));
            placements.insert(
                *id,
                Placement {
                    rect,
                    home: None,
                    edges: 0,
                    look: self
                        .look_of(*id)
                        .fitting(Rect::new(0, 0, i32::MAX, i32::MAX)),
                    output: output_id,
                    kept: false,
                },
            );
        }
        for (id, window) in &self.windows {
            if !window.placed || window.workspace != number {
                continue;
            }
            let home = placements.get(id).and_then(|placement| placement.rect);
            let kept = placements.get(id).is_some_and(|placement| placement.kept);
            if window.fullscreen {
                placements.insert(
                    *id,
                    Placement {
                        rect: Some(output.rect),
                        home,
                        edges: 0,
                        look: self.look_of(*id).bare(),
                        output: output_id,
                        kept,
                    },
                );
            } else if window.maximized {
                let look = self.look_of(*id).fitting(area);
                placements.insert(
                    *id,
                    Placement {
                        rect: Some(area.inset(look.border.around())),
                        home,
                        edges: 0,
                        look,
                        output: output_id,
                        kept,
                    },
                );
            }
        }
    }

    fn changed(
        &self,
        sent: Option<(WindowId, Mark)>,
        now: Option<(WindowId, Mark)>,
    ) -> Vec<(WindowId, Option<Mark>)> {
        if sent == now {
            return Vec::new();
        }
        let left = sent.map(|(id, _)| id);
        let left = left.filter(|id| now.is_none_or(|(now, _)| now != *id));
        let left = left.filter(|id| self.windows.contains_key(id));
        let left = left.map(|id| (id, None));
        let now = now.map(|(id, mark)| (id, Some(mark)));
        left.into_iter().chain(now).collect()
    }

    fn stack(&self) -> Vec<WindowId> {
        let mut stack = Vec::new();
        let mut above = Vec::new();
        let held = self.held_tile();
        let beside = self.beside_in_view();
        let beside = beside.into_iter().map(|(_, number)| number);
        let shown = self.outputs.values().filter_map(|output| output.shown);
        for number in beside.chain(shown) {
            let Some(workspace) = self.workspaces.get(&number) else {
                continue;
            };
            let mut tiled = workspace.tree.windows();
            tiled.sort_by_key(|id| Some(*id) == held);
            let fullscreen: Vec<WindowId> = tiled
                .iter()
                .chain(&workspace.floats)
                .copied()
                .filter(|id| self.is_fullscreen(*id))
                .collect();
            let covered = |id: &&WindowId| !fullscreen.contains(id);
            let below = |id: &&WindowId| covered(id) && !self.is_maximized(**id);
            let maximized = tiled.iter().chain(&workspace.floats).filter(covered);
            let layers: Vec<WindowId> = tiled
                .iter()
                .filter(below)
                .chain(maximized.filter(|id| self.is_maximized(**id)))
                .chain(workspace.floats.iter().filter(below))
                .copied()
                .collect();
            stack.extend(self.dialogs_over_parents(&layers));
            above.extend(fullscreen);
        }
        let (mut stack, carried): (Vec<WindowId>, Vec<WindowId>) =
            stack.into_iter().partition(|id| !self.carried(*id));
        stack.extend(self.dialogs_over_parents(&carried));
        stack.extend(above);
        stack
    }

    fn dialogs_over_parents(&self, layers: &[WindowId]) -> Vec<WindowId> {
        let mut dialogs: BTreeMap<WindowId, Vec<WindowId>> = BTreeMap::new();
        for id in layers {
            if let Some(parent) = self.stands_over(*id) {
                dialogs.entry(parent).or_default().push(*id);
            }
        }
        let mut lifted = BTreeSet::new();
        let mut open: Vec<WindowId> = layers
            .iter()
            .filter(|id| self.is_pinned(**id) && !self.is_maximized(**id))
            .copied()
            .collect();
        while let Some(id) = open.pop() {
            if lifted.insert(id) {
                open.extend(dialogs.get(&id).into_iter().flatten());
            }
        }
        let mut left: BTreeSet<WindowId> = layers.iter().copied().collect();
        let mut order = Vec::with_capacity(layers.len());
        for id in layers.iter().rev() {
            let mut open = vec![(*id, false)];
            while let Some((id, dialogs_stand)) = open.pop() {
                if dialogs_stand {
                    order.push(id);
                } else if left.remove(&id) {
                    open.push((id, true));
                    let over = dialogs.get(&id).into_iter().flatten();
                    open.extend(over.map(|dialog| (*dialog, false)));
                }
            }
        }
        let (mut stack, pinned): (Vec<WindowId>, Vec<WindowId>) =
            order.into_iter().rev().partition(|id| !lifted.contains(id));
        stack.extend(pinned);
        stack
    }
}

fn step(dir: Dir, by: i32) -> (i32, i32) {
    match dir {
        Dir::Left => (by.saturating_neg(), 0),
        Dir::Right => (by, 0),
        Dir::Up => (0, by.saturating_neg()),
        Dir::Down => (0, by),
    }
}

fn takes_from_the_hand(action: &Action) -> bool {
    matches!(
        action,
        Action::Move(_)
            | Action::Resize(_)
            | Action::SendToWorkspace(_)
            | Action::SendToScratchpad(_)
            | Action::SwapMaster
            | Action::NextWidth
            | Action::Unswallow
    )
}

fn wants_float(window: &Window) -> bool {
    window.parent.is_some() || (window.min.0 > 0 && window.min.1 > 0 && window.min == window.max)
}

fn resized(from: Rect, edges: u32, dx: i32, dy: i32, min: (i32, i32), max: (i32, i32)) -> Rect {
    let (smallest_width, largest_width) = bounds(min.0, max.0);
    let (smallest_height, largest_height) = bounds(min.1, max.1);
    let mut left = from.x;
    let mut top = from.y;
    let mut right = from.right();
    let mut bottom = from.bottom();
    if edges & EDGE_LEFT != 0 {
        left = left
            .saturating_add(dx)
            .min(right.saturating_sub(smallest_width))
            .max(right.saturating_sub(largest_width));
    } else if edges & EDGE_RIGHT != 0 {
        right = right
            .saturating_add(dx)
            .max(left.saturating_add(smallest_width))
            .min(left.saturating_add(largest_width));
    }
    if edges & EDGE_TOP != 0 {
        top = top
            .saturating_add(dy)
            .min(bottom.saturating_sub(smallest_height))
            .max(bottom.saturating_sub(largest_height));
    } else if edges & EDGE_BOTTOM != 0 {
        bottom = bottom
            .saturating_add(dy)
            .max(top.saturating_add(smallest_height))
            .min(top.saturating_add(largest_height));
    }
    Rect::new(
        left,
        top,
        right.saturating_sub(left),
        bottom.saturating_sub(top),
    )
}

fn bounds(min: i32, max: i32) -> (i32, i32) {
    if max > 0 {
        let largest = max.max(min);
        (min.max(SMALLEST_FLOAT).min(largest), largest)
    } else {
        (min.max(SMALLEST_FLOAT), i32::MAX)
    }
}

fn kept_in_view(rect: Rect, output: Rect) -> Rect {
    let lowest_x = output
        .x
        .saturating_sub(rect.width)
        .saturating_add(KEPT_IN_VIEW);
    let highest_x = output.right().saturating_sub(KEPT_IN_VIEW);
    let lowest_y = output.y;
    let highest_y = output.bottom().saturating_sub(KEPT_IN_VIEW);
    Rect {
        x: rect.x.max(lowest_x).min(highest_x.max(lowest_x)),
        y: rect.y.max(lowest_y).min(highest_y.max(lowest_y)),
        ..rect
    }
}

#[cfg(test)]
mod tests;

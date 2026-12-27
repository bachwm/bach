use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bach_model::{
    Backdrop, BindingId, Bindings, Border, Edges, Goal, Halo, LabelId, Laid, Mark, MotionStyle,
    News, Note, Opacity, Overview, Pace, Passing, PlaceId, Placed, Point, Pointing, Rect,
    RoundKind, Rounds, Row, SCREENS, STYLE_MOST, Said, Shade, Size, Spot, Swipes, Thrown, Time,
    View, Waiting, Why, WindowId, Windows, Wish, WorkspaceId, Workspaces,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use smithay::utils::Serial;

use super::activation::LASTS_MS;
use super::protocol::server::bach_wm_key_binding_v1::BachWmKeyBindingV1;
use super::protocol::server::bach_wm_node_v1::{self, BachWmNodeV1};
use super::protocol::server::bach_wm_output_v1::{self, BachWmOutputV1};
use super::protocol::server::bach_wm_pointer_binding_v1::BachWmPointerBindingV1;
use super::protocol::server::bach_wm_seat_v1::{self, BachWmSeatV1};
use super::protocol::server::bach_wm_swipe_binding_v1::BachWmSwipeBindingV1;
use super::protocol::server::bach_wm_v1::{self, BachWmV1};
use super::protocol::server::bach_wm_window_v1::{self, Activation, BachWmWindowV1};
use super::protocol::server::bach_wm_workspace_v1::BachWmWorkspaceV1;
use super::{Guest, SAID, Server};
use crate::watchdog::Pulse;

mod bindings;
mod labels;
mod pointer;
mod swipes;
mod workspaces;

use bindings::Felt;
pub(super) use bindings::{Caught, Held};

pub const VERSION: u32 = 5;
const TELLS_LABEL_ROOM: u32 = 2;
const TELLS_MAIN: u32 = 3;
const NEWS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Life {
    InControl(ClientId),
    Dropped(ClientId, Why),
    EmergencyKey,
    RestartKey,
    Counted(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Ask {
    Maximize,
    Unmaximize,
    Fullscreen,
    ExitFullscreen,
    Activate(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct About {
    pub(super) app_id: Option<String>,
    pub(super) title: Option<String>,
    pub(super) parent: Option<WindowId>,
    pub(super) least: Size,
    pub(super) most: Size,
}

impl Default for About {
    fn default() -> About {
        let none = Size {
            width: 0,
            height: 0,
        };
        About {
            app_id: None,
            title: None,
            parent: None,
            least: none,
            most: none,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Asks {
    maximize: Option<bool>,
    fullscreen: Option<bool>,
    activation: bool,
    trusted: Option<Time>,
}

impl Asks {
    fn after(self, earlier: Asks) -> Asks {
        Asks {
            maximize: self.maximize.or(earlier.maximize),
            fullscreen: self.fullscreen.or(earlier.fullscreen),
            activation: self.activation || earlier.activation,
            trusted: self.trusted.or(earlier.trusted),
        }
    }
}

struct Opening {
    app_id: Option<String>,
    title: Option<String>,
    asks: Asks,
}

pub struct Seen {
    id: WindowId,
    noded: AtomicBool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub place: u64,
    pub own: String,
    pub given: Option<String>,
}

impl Monitor {
    fn names(&self) -> (String, String) {
        (self.own.clone(), self.given.clone().unwrap_or_default())
    }
}

struct Screen {
    output: BachWmOutputV1,
    spot: Spot,
    held: bool,
    names: (String, String),
    free: Option<Rect>,
}

#[derive(Default)]
pub(super) struct Wm {
    rounds: Rounds,
    manager: Option<BachWmV1>,
    windows: BTreeMap<WindowId, BachWmWindowV1>,
    outputs: BTreeMap<PlaceId, Screen>,
    monitors: BTreeMap<PlaceId, Monitor>,
    renamed: bool,
    seat: Option<BachWmSeatV1>,
    order: Vec<WindowId>,
    told_sizes: BTreeMap<WindowId, Size>,
    asks: BTreeMap<WindowId, Asks>,
    told_apps: BTreeMap<WindowId, Placed>,
    pub(super) awaiting: BTreeMap<WindowId, Option<Serial>>,
    abouts: BTreeMap<WindowId, About>,
    openings: BTreeMap<WindowId, Opening>,
    shown: Laid,
    bindings: Bindings,
    waiting: Waiting<Felt>,
    keys: BTreeMap<BindingId, BachWmKeyBindingV1>,
    buttons: BTreeMap<BindingId, BachWmPointerBindingV1>,
    pointing: Pointing,
    pub(super) by_hand: bool,
    swipes: Swipes,
    earlier: Vec<swipes::Earlier>,
    entered: Option<WindowId>,
    swiped: BTreeMap<BindingId, BachWmSwipeBindingV1>,
    pub(super) workspaces: Workspaces,
    note: Note,
    spaces: BTreeMap<WorkspaceId, BachWmWorkspaceV1>,
    labels: BTreeMap<LabelId, labels::Labelled>,
    made: u64,
    draining: bool,
    taking: bool,
    client: Option<ClientId>,
    controlled: bool,
    screens_told: bool,
    begun: bool,
    awaited: bool,
    login: bool,
    life: Vec<Life>,
    #[cfg(test)]
    pub(super) clock: u64,
}

impl Wm {
    pub(super) fn in_control(&self) -> bool {
        self.rounds.in_control()
    }

    pub(super) fn placed(&self, id: WindowId) -> Option<Placed> {
        self.rounds.placed(id)
    }

    pub(super) fn told_app(&mut self, id: WindowId, told: Placed) {
        self.told_apps.insert(id, told);
    }

    pub(super) fn waits_to_show(&self, id: WindowId) -> bool {
        let asked = self.rounds.placed(id).and_then(|placed| placed.size);
        asked != self.shown.size.get(&id).copied()
    }

    pub(super) fn shown(&self) -> Laid {
        self.shown.clone()
    }

    pub(super) fn rounds(&self) -> &Rounds {
        &self.rounds
    }

    pub(super) fn dragging(&self) -> bool {
        self.pointing.dragging()
    }

    #[cfg(test)]
    pub(super) fn swipes(&self) -> &Swipes {
        &self.swipes
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> &Waiting<Felt> {
        &self.waiting
    }
}

fn edges_of(bits: u32) -> Option<Edges> {
    (bits <= 15).then_some(Edges {
        top: bits & 1 != 0,
        bottom: bits & 2 != 0,
        left: bits & 4 != 0,
        right: bits & 8 != 0,
    })
}

fn wire(length: u32) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}

fn why_said(why: Why) -> Option<(bach_wm_v1::Error, String)> {
    let sequence = bach_wm_v1::Error::Sequence;
    match why {
        Why::Late => Some((
            bach_wm_v1::Error::Late,
            "a round was not finished in time".into(),
        )),
        Why::OutOfRound => Some((sequence, "a wish or a finish came outside a round".into())),
        Why::WrongRound(kind) => Some((
            sequence,
            format!("a wish or a finish did not belong to the open {kind:?} round"),
        )),
        Why::NeverTold(id) => Some((
            bach_wm_v1::Error::UnknownWindow,
            format!("window {} was never told", id.0),
        )),
        Why::EmptySize(id) => Some((
            bach_wm_v1::Error::InvalidDimensions,
            format!(
                "window {} was proposed a size that is not greater than zero",
                id.0
            ),
        )),
        Why::Edges(id) => Some((
            bach_wm_v1::Error::InvalidEdges,
            format!("window {} was told an edge that does not exist", id.0),
        )),
        Why::StackTwice(_) | Why::StackTooLong => {
            Some((sequence, "the stacking order was malformed".into()))
        }
        Why::Backlog => Some((
            bach_wm_v1::Error::Late,
            "more input waited for a round than Bach keeps".into(),
        )),
        Why::Modifiers => Some((
            bach_wm_v1::Error::InvalidModifiers,
            "a binding named a modifier that does not exist".into(),
        )),
        Why::Bindings => Some((
            bach_wm_v1::Error::TooManyBindings,
            "the window manager made more bindings than Bach keeps".into(),
        )),
        Why::Workspaces => Some((
            bach_wm_v1::Error::TooManyWorkspaces,
            "the window manager made more workspaces than Bach keeps".into(),
        )),
        Why::Workspace => Some((
            bach_wm_v1::Error::InvalidWorkspace,
            "a workspace was given a name too long, a state that does not exist, an empty card or a look out of its bounds"
                .into(),
        )),
        Why::Label => Some((
            bach_wm_v1::Error::InvalidLabel,
            "a label was made of a surface with another purpose, or one more than Bach keeps"
                .into(),
        )),
        Why::Swipe => Some((
            bach_wm_v1::Error::InvalidSwipe,
            "a swipe binding was for other than 3 or 4 fingers, or a second for as many".into(),
        )),
        Why::Note => Some((
            bach_wm_v1::Error::NoteTooLong,
            "the note was longer than 64 KiB".into(),
        )),
        Why::Border(id) => Some((
            bach_wm_v1::Error::InvalidBorder,
            format!(
                "window {} was given a border wider than 32 or a gradient of 360 degrees or more",
                id.0
            ),
        )),
        Why::Halo(id) => Some((
            bach_wm_v1::Error::InvalidHalo,
            format!(
                "window {} was given a shadow or glow bigger than 100 or moved by more than 100",
                id.0
            ),
        )),
        Why::Blur(id) => Some((
            bach_wm_v1::Error::InvalidBlur,
            format!("window {} was given a blur over 64", id.0),
        )),
        Why::AppsBlur => Some((
            bach_wm_v1::Error::InvalidBlur,
            "apps were given a blur over 64".to_string(),
        )),
        Why::Backdrop => Some((
            bach_wm_v1::Error::InvalidBlur,
            "a backdrop was given a blur over 64 or a dimming over 100".to_string(),
        )),
        Why::Animation => Some((
            bach_wm_v1::Error::InvalidAnimation,
            "an animation or a style that does not exist, a pace out of its bounds, or a style with over 100 percent"
                .to_string(),
        )),
        Why::Opacity(id) => Some((
            bach_wm_v1::Error::InvalidOpacity,
            format!("window {} was given an opacity or a dimming over 100", id.0),
        )),
        Why::Corners(id) => Some((
            bach_wm_v1::Error::InvalidCorners,
            format!("window {} was given corners with a radius over 64", id.0),
        )),
        Why::Stopped | Why::Gone => None,
    }
}

impl Server {
    #[cfg(not(test))]
    fn wm_at(&self, at: Instant, _now: Instant) -> Time {
        let since = at.saturating_duration_since(self.started);
        Time(u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
    }

    #[cfg(test)]
    fn wm_at(&self, at: Instant, now: Instant) -> Time {
        let ago = now.saturating_duration_since(at).as_millis();
        let ago = u64::try_from(ago).unwrap_or(u64::MAX);
        Time(self.wm.clock.saturating_sub(ago))
    }

    pub(super) fn wm_now(&self) -> Time {
        let now = Instant::now();
        self.wm_at(now, now)
    }

    pub(crate) fn manager_life(&mut self) -> Vec<Life> {
        std::mem::take(&mut self.wm.life)
    }

    pub(crate) fn manager_counted(&mut self) -> Vec<String> {
        let mut counted = Vec::new();
        self.wm.life.retain(|news| match news {
            Life::Counted(line) => {
                counted.push(line.clone());
                false
            }
            _ => true,
        });
        counted
    }

    pub(super) fn wm_lives(&mut self, life: Life) {
        if self.wm.life.len() < NEWS {
            self.wm.life.push(life);
        }
    }

    pub(super) fn wm_window_opened(&mut self, id: WindowId, about: About) {
        if self.wm.abouts.contains_key(&id) {
            self.wm_window_about(id, about);
            return;
        }
        if self.wm.in_control() {
            let opening = Opening {
                app_id: about.app_id.clone(),
                title: about.title.clone(),
                asks: self.wm.asks.remove(&id).unwrap_or_default(),
            };
            self.wm.openings.insert(id, opening);
        }
        self.wm.abouts.insert(id, about);
        let said = self.wm.rounds.window_opened(id, self.wm_now());
        self.wm_hears(said);
    }

    pub(super) fn wm_window_closed(&mut self, id: WindowId) {
        self.wm.asks.remove(&id);
        self.wm.told_apps.remove(&id);
        self.wm.awaiting.remove(&id);
        self.wm.abouts.remove(&id);
        self.wm.openings.remove(&id);
        self.wm.pointing.closed(id);
        self.wm.workspaces.closed(id);
        let said = self.wm.rounds.window_closed(id, self.wm_now());
        self.wm_hears(said);
    }

    pub(super) fn wm_window_about(&mut self, id: WindowId, about: About) {
        let Some(known) = self.wm.abouts.get_mut(&id) else {
            return;
        };
        if *known == about {
            return;
        }
        *known = about;
        let said = self.wm.rounds.window_changed(id, self.wm_now());
        self.wm_hears(said);
    }

    pub(super) fn wm_trusts_no_earlier_ask(&mut self) {
        let opening = self.wm.openings.values_mut().map(|one| &mut one.asks);
        for asks in self.wm.asks.values_mut().chain(opening) {
            asks.trusted = None;
        }
    }

    pub(super) fn wm_window_asks(&mut self, id: WindowId, ask: Ask) {
        let now = self.wm_now();
        let asks = self.wm.asks.entry(id).or_default();
        let before = *asks;
        match ask {
            Ask::Maximize => asks.maximize = Some(true),
            Ask::Unmaximize => asks.maximize = Some(false),
            Ask::Fullscreen => asks.fullscreen = Some(true),
            Ask::ExitFullscreen => asks.fullscreen = Some(false),
            Ask::Activate(trusted) => {
                asks.activation = true;
                asks.trusted = if trusted { Some(now) } else { before.trusted };
            }
        }
        if before == *asks {
            return;
        }
        let said = self.wm.rounds.window_changed(id, now);
        self.wm_hears(said);
    }

    pub(super) fn wm_window_drew(&mut self, id: WindowId, size: Size, painted: bool) {
        let (acked, asked) = self.wm_acked(id).unzip();
        if painted || asked.flatten().is_none_or(|asked| asked == size) {
            if let Some(acked) = acked {
                let now = self.moment();
                self.motions.answered(id, Some(size), acked.into(), now);
            }
            if self.wm_answered(id) {
                self.wm.awaiting.remove(&id);
                let said = self.wm.rounds.redrawn_by(id, self.wm_now());
                self.wm_hears(said);
            }
        }
        let told = self.wm.told_sizes.get(&id).copied();
        if self.wm.windows.contains_key(&id) && Some(size) != told {
            let said = self.wm.rounds.window_changed(id, self.wm_now());
            self.wm_hears(said);
        }
    }

    fn wm_answered(&self, id: WindowId) -> bool {
        let Some(awaited) = self.wm.awaiting.get(&id) else {
            return true;
        };
        let Some(serial) = awaited else {
            return false;
        };
        self.wm_acked(id).is_some_and(|(acked, _)| acked >= *serial)
    }

    fn wm_acked(&self, id: WindowId) -> Option<(Serial, Option<Size>)> {
        let top = self.shell.tops.iter().find(|top| top.id == id)?;
        top.surface.with_cached_state(|drawn| {
            let told = drawn.last_acked.as_ref()?;
            let size = told.state.size.map(|size| Size {
                width: size.w.max(0).cast_unsigned(),
                height: size.h.max(0).cast_unsigned(),
            });
            Some((told.serial, size))
        })
    }

    pub(super) fn wm_stands_on(&mut self, lit: &[Spot]) -> bool {
        self.wm.rounds.stand_on(lit);
        self.wm_main_told()
    }

    fn wm_main_told(&mut self) -> bool {
        let main = self.wm.rounds.main_screen();
        self.shell.windows.main_is(main)
    }

    pub fn wants_main(&mut self, wanted: &[PlaceId]) {
        self.wm.rounds.wants_main(wanted);
        self.wm_main_follows();
    }

    pub fn main_screen(&self) -> Option<PlaceId> {
        self.wm.rounds.main_screen()
    }

    fn wm_main_follows(&mut self) {
        if self.wm_main_told() && self.begins_along() {
            self.aim();
        }
    }

    pub(super) fn begins_along(&mut self) -> bool {
        !self.wm.in_control() && self.begins_on_main()
    }

    fn begins_on_main(&mut self) -> bool {
        let shut = self.locked() && !self.wm.login;
        !shut && !self.wm.begun && self.hands.input.starts(&self.shell.windows)
    }

    pub(super) fn serves_a_login(&mut self) {
        self.wm.login = true;
    }

    pub fn awaits_a_manager(&mut self, awaited: bool) {
        self.wm.awaited = awaited;
    }

    pub(super) fn wm_used(&mut self) {
        self.wm.begun |= !self.wm.awaited;
    }

    pub(super) fn wm_settles(&mut self) {
        let said = self.wm.rounds.settle(self.wm_now());
        self.wm_hears(said);
    }

    pub(super) fn wm_hears_free(&mut self) -> bool {
        let free: Vec<(PlaceId, Rect)> = self
            .shell
            .windows
            .lit()
            .iter()
            .filter_map(|spot| Some((spot.place, self.shell.windows.free(spot.place)?)))
            .collect();
        self.wm.rounds.free(&free)
    }

    pub(super) fn wm_bars_follow(&mut self) {
        if self.wm_hears_free() {
            self.wm_settles();
        }
    }

    pub fn monitors(&mut self, monitors: &[Monitor], held: &[u64]) {
        let mut monitors: Vec<&Monitor> = monitors.iter().collect();
        monitors.sort_by_key(|monitor| held.contains(&monitor.place));
        let monitors: BTreeMap<PlaceId, Monitor> = monitors
            .into_iter()
            .take(SCREENS)
            .map(|monitor| (PlaceId(monitor.place), monitor.clone()))
            .collect();
        let renamed = self.wm.outputs.iter().any(|(place, screen)| {
            monitors
                .get(place)
                .is_some_and(|monitor| monitor.names() != screen.names)
        });
        self.wm.monitors = monitors;
        let held: Vec<PlaceId> = held.iter().map(|place| PlaceId(*place)).collect();
        self.wm.rounds.held(&held);
        self.wm_main_follows();
        self.keeps_dark(&held);
        self.wm.renamed |= renamed;
    }

    pub fn screens_settled(&mut self) {
        let said = if std::mem::take(&mut self.wm.renamed) {
            self.wm.rounds.dirty(self.wm_now())
        } else {
            self.wm.rounds.settle(self.wm_now())
        };
        self.wm_hears(said);
    }

    pub fn has_the_pulse(&mut self, pulse: Pulse) {
        self.pulse = Some(pulse);
    }

    pub fn gives_rounds_more_time(&mut self, more: Duration) {
        let ms = u64::try_from(more.as_millis()).unwrap_or(u64::MAX);
        self.wm.rounds.gives_more(ms);
    }

    fn wm_now_without_what_stood_still(&mut self) -> Time {
        let now = Instant::now();
        let stood = self.pulse.as_ref().map(|pulse| pulse.takes_stood(now));
        for (from, to) in stood.into_iter().flatten() {
            let (from, to) = (self.wm_at(from, now), self.wm_at(to, now));
            self.wm.rounds.stood(from, to);
        }
        self.wm_at(now, now)
    }

    pub(super) fn wm_tick(&mut self) {
        let now = self.wm_now_without_what_stood_still();
        let said = self.wm.rounds.tick(now);
        self.wm_hears(said);
        self.wm_repeats();
    }

    fn wm_drop(&mut self, why: Why) {
        let said = self.wm.rounds.drop_manager(why);
        self.wm_hears(said);
    }

    fn wm_hears(&mut self, said: Vec<Said>) {
        for line in self.wm.rounds.counted() {
            self.wm_lives(Life::Counted(line));
        }
        for one in said {
            match one {
                Said::Round {
                    number,
                    kind: RoundKind::Manage,
                    news,
                } => {
                    self.wm.waiting.began(number);
                    self.wm.screens_told |= news.screens.is_some();
                    self.wm_manage_round(news);
                }
                Said::Round {
                    kind: RoundKind::Render,
                    ..
                } => self.wm_render_round(),
                Said::Shown => {
                    let brings = self.wm_brings();
                    self.wm_workspaces_shown();
                    self.wm_lays();
                    if let Some(goal) = brings {
                        self.wm_brings_pointer(goal);
                    }
                }
                Said::Managed(number) => {
                    self.wm.begun = true;
                    if !self.wm.controlled
                        && let Some(client) = self.wm.client.clone()
                    {
                        self.wm.controlled = true;
                        self.wm_lives(Life::InControl(client));
                    }
                    self.wm.bindings.land();
                    self.wm.swipes.land();
                    self.wm_keys_follow();
                    self.wm_drags();
                    self.wm.waiting.landed(number);
                }
                Said::Resize(_) => {}
                Said::Dropped(why) => self.wm_dropped(why),
            }
        }
        self.wm_modifiers();
        self.wm_drains();
    }

    fn wm_keys_follow(&mut self) {
        let keyboard = self.wm.rounds.keyboard();
        let panels_on = self.wm.rounds.panels_on();
        self.wm.shown.keyboard = keyboard;
        self.wm.shown.panels_on = panels_on;
        self.shell.windows.lay_panels_on(panels_on);
        self.windows_follow(|windows| windows.lay_keyboard(keyboard), Vec::new());
        self.aim();
    }

    fn wm_lays(&mut self) {
        let mut laid = self.wm.rounds.laid();
        let workspaces = &self.wm.workspaces;
        laid.overviews
            .retain(|place, _| workspaces.shows_cards(*place));
        self.wm.shown.clone_from(&laid);
        self.windows_follow(|windows| windows.lay(laid), Vec::new());
        let jumps = std::mem::take(&mut self.wm.screens_told);
        self.motions.shown();
        self.glide(jumps);
        self.aim();
        self.tell_where();
    }

    fn wm_dropped(&mut self, why: Why) {
        self.wm.note.drop_draft();
        self.wm_workspaces_go();
        self.wm.bindings.reset();
        self.wm.keys.clear();
        self.wm.buttons.clear();
        self.wm.swipes.reset();
        self.wm.earlier.clear();
        self.wm.entered = None;
        self.wm.swiped.clear();
        if self.wm.pointing.reset() {
            self.pointer_away(false);
        }
        self.wm.waiting.ended();
        let tops: Vec<WindowId> = self.shell.tops.iter().map(|top| top.id).collect();
        self.wm.shown = Laid::default();
        self.wm.told_apps.clear();
        self.wm.awaiting.clear();
        for (id, opening) in std::mem::take(&mut self.wm.openings) {
            let asks = self.wm.asks.remove(&id).unwrap_or_default();
            self.wm.asks.insert(id, asks.after(opening.asks));
        }
        self.windows_follow(Windows::unlay, tops);
        self.aim();
        self.tell_where();
        let Some(manager) = self.wm.manager.take() else {
            return;
        };
        self.wm.controlled = false;
        if let Some(client) = self.wm.client.take() {
            self.by_hand_unmanaged(&client);
            self.wm_lives(Life::Dropped(client, why));
        }
        self.wm.windows.clear();
        self.wm.outputs.clear();
        self.wm.seat = None;
        self.wm.order.clear();
        self.wm.told_sizes.clear();
        match why_said(why) {
            Some((code, text)) => {
                if self.said.len() < SAID {
                    self.said
                        .push(format!("Bach let its window manager go: {text}"));
                    let client = manager.client();
                    if let Some(guest) = client.as_ref().and_then(Client::get_data::<Guest>) {
                        guest.leaves.already_said();
                    }
                }
                manager.post_error(code, text);
            }
            None if why == Why::Stopped => manager.finished(),
            None => {}
        }
    }

    fn wm_manage_round(&mut self, news: News) {
        let Some(manager) = self.wm.manager.clone() else {
            return;
        };
        for id in &news.closed {
            if let Some(window) = self.wm.windows.remove(id) {
                window.closed();
            }
            self.wm.told_sizes.remove(id);
        }
        if let Some(screens) = &news.screens {
            let held = news.held.clone().unwrap_or_default();
            self.wm_outputs(&manager, screens, &held);
        }
        if let Some(main) = news.main.filter(|_| manager.version() >= TELLS_MAIN) {
            let main = main.and_then(|place| self.wm.outputs.get(&place));
            manager.main_output(main.map(|screen| &screen.output));
        }
        for (place, free) in news.free.iter().flatten() {
            self.wm_free(*place, *free);
        }
        self.wm_names();
        self.wm_tells_drag();
        let Some(client) = manager.client() else {
            return;
        };
        for id in &news.opened {
            let seen = Seen {
                id: *id,
                noded: AtomicBool::new(false),
            };
            let Ok(window) = client.create_resource::<BachWmWindowV1, Seen, Server>(
                &self.handle,
                manager.version(),
                seen,
            ) else {
                continue;
            };
            manager.window(&window);
            window.identifier((id.0 >> 32) as u32, id.0 as u32);
            if self.opened_by_x11(*id) {
                window.x11();
            } else if let Some(process) = self.opened_by_process(*id) {
                window.process(process);
            }
            if self
                .wm
                .rounds
                .placed(*id)
                .is_some_and(|placed| placed.unseen)
            {
                window.hidden_from_capture();
            }
            self.wm.windows.insert(*id, window);
        }
        let mut said_more = Vec::new();
        for id in news.opened.iter().chain(&news.changed) {
            if self.wm_about(*id) {
                said_more.push(*id);
            }
        }
        self.wm_tells_earlier();
        self.wm_tells_pointer();
        self.wm_tells_swipes();
        self.wm_tells_bar_asks();
        manager.manage_start();
        for id in said_more {
            let said = self.wm.rounds.window_changed(id, self.wm_now());
            self.wm_hears(said);
        }
    }

    fn wm_about(&mut self, id: WindowId) -> bool {
        let now = self.wm_now();
        let opening = self.wm.openings.remove(&id);
        let Some(window) = self.wm.windows.get(&id) else {
            return false;
        };
        let about = self.wm.abouts.get(&id).cloned().unwrap_or_default();
        let mut said_more = false;
        let asks = if let Some(opening) = opening {
            said_more = opening.app_id != about.app_id
                || opening.title != about.title
                || self.wm.asks.contains_key(&id);
            window.app_id(opening.app_id);
            window.title(opening.title);
            opening.asks
        } else {
            window.app_id(about.app_id);
            window.title(about.title);
            self.wm.asks.remove(&id).unwrap_or_default()
        };
        let parent = about.parent.and_then(|parent| self.wm.windows.get(&parent));
        window.parent(parent);
        window.dimensions_hint(
            wire(about.least.width),
            wire(about.least.height),
            wire(about.most.width),
            wire(about.most.height),
        );
        match asks.maximize {
            Some(true) => window.maximize_requested(),
            Some(false) => window.unmaximize_requested(),
            None => {}
        }
        match asks.fullscreen {
            Some(true) => window.fullscreen_requested(),
            Some(false) => window.exit_fullscreen_requested(),
            None => {}
        }
        if asks.activation {
            let fresh = |at: Time| now.0.saturating_sub(at.0) <= LASTS_MS;
            window.activation_requested(if asks.trusted.is_some_and(fresh) {
                Activation::Trusted
            } else {
                Activation::Untrusted
            });
        }
        said_more
    }

    fn wm_outputs(&mut self, manager: &BachWmV1, screens: &[Spot], held: &[PlaceId]) {
        let gone: Vec<PlaceId> = self
            .wm
            .outputs
            .keys()
            .filter(|place| !screens.iter().any(|spot| spot.place == **place))
            .filter(|place| !held.contains(place))
            .copied()
            .collect();
        for place in gone {
            if let Some(screen) = self.wm.outputs.remove(&place) {
                screen.output.removed();
            }
        }
        for place in held {
            if screens.iter().any(|spot| spot.place == *place) {
                continue;
            }
            if let Some(screen) = self.wm.outputs.get_mut(place)
                && !screen.held
            {
                screen.output.held();
                screen.held = true;
            }
        }
        let Some(client) = manager.client() else {
            return;
        };
        for spot in screens {
            let (output, names) = match self.wm.outputs.get(&spot.place) {
                Some(screen) if !screen.held && screen.spot == *spot => continue,
                Some(screen) => {
                    if screen.held {
                        screen.output.lit();
                    }
                    let moved = screen.spot != *spot;
                    let output = screen.output.clone();
                    let names = screen.names.clone();
                    if !moved {
                        self.wm.outputs.insert(
                            spot.place,
                            Screen {
                                output,
                                spot: *spot,
                                held: false,
                                names,
                                free: screen.free,
                            },
                        );
                        continue;
                    }
                    (output, names)
                }
                None => {
                    let Ok(output) = client.create_resource::<BachWmOutputV1, PlaceId, Server>(
                        &self.handle,
                        manager.version(),
                        spot.place,
                    ) else {
                        continue;
                    };
                    manager.output(&output);
                    let names = match self.wm.monitors.get(&spot.place) {
                        Some(monitor) => {
                            let names = monitor.names();
                            output.identity(names.0.clone());
                            output.given_name(names.1.clone());
                            names
                        }
                        None => (String::new(), String::new()),
                    };
                    (output, names)
                }
            };
            output.position(spot.at.x, spot.at.y);
            output.dimensions(wire(spot.size.width), wire(spot.size.height));
            self.wm.outputs.insert(
                spot.place,
                Screen {
                    output,
                    spot: *spot,
                    held: false,
                    names,
                    free: None,
                },
            );
        }
    }

    fn wm_free(&mut self, place: PlaceId, free: Rect) {
        if let Some(screen) = self.wm.outputs.get_mut(&place)
            && screen.free != Some(free)
        {
            screen.output.free_area(
                free.at.x,
                free.at.y,
                wire(free.size.width),
                wire(free.size.height),
            );
            screen.free = Some(free);
        }
    }

    fn wm_names(&mut self) {
        for (place, screen) in &mut self.wm.outputs {
            let Some(monitor) = self.wm.monitors.get(place) else {
                continue;
            };
            let names = monitor.names();
            if names.0 != screen.names.0 {
                screen.output.identity(names.0.clone());
            }
            if names != screen.names {
                screen.output.given_name(names.1.clone());
                screen.names = names;
            }
        }
        self.wm.renamed = false;
    }

    fn wm_render_round(&mut self) {
        let Some(manager) = self.wm.manager.clone() else {
            return;
        };
        let pictured: Vec<(WindowId, Size)> = self
            .shell
            .tops
            .iter()
            .filter(|top| self.wm.windows.contains_key(&top.id))
            .filter_map(|top| {
                let size = self.pictured(top.surface.wl_surface(), top.frame)?;
                Some((top.id, size))
            })
            .collect();
        for (id, size) in pictured {
            if self.wm.told_sizes.get(&id) == Some(&size) {
                continue;
            }
            if let Some(window) = self.wm.windows.get(&id) {
                window.dimensions(wire(size.width), wire(size.height));
                self.wm.told_sizes.insert(id, size);
            }
        }
        self.wm.order = self.wm.rounds.stack().to_vec();
        self.wm.order.retain(|id| self.wm.windows.contains_key(id));
        manager.render_start();
    }

    fn wm_takes(&mut self, manager: BachWmV1) {
        if self.wm.manager.is_some() || self.wm.in_control() {
            manager.unavailable();
            return;
        }
        let Some(client) = manager.client() else {
            return;
        };
        let version = manager.version();
        if let Ok(seat) =
            client.create_resource::<BachWmSeatV1, (), Server>(&self.handle, version, ())
        {
            manager.seat(&seat);
            self.wm.seat = Some(seat);
        }
        self.wm.note.drop_draft();
        for part in self.wm.note.parts() {
            manager.note(part.to_vec());
        }
        manager.note_end();
        if manager.version() >= TELLS_LABEL_ROOM {
            manager.label_room(self.held.limits().labels());
        }
        self.wm.client = Some(client.id());
        self.wm.controlled = false;
        self.wm.manager = Some(manager);
        let told: Vec<(WindowId, Option<Size>)> = self
            .shell
            .tops
            .iter()
            .map(|top| {
                let asked = self
                    .shell
                    .windows
                    .get(top.id)
                    .and_then(|window| window.asked);
                (top.id, asked)
            })
            .collect();
        for (id, asked) in told {
            self.wm.told_apps.insert(
                id,
                Placed {
                    size: asked,
                    ..Placed::default()
                },
            );
        }
        if self.begins_on_main() {
            self.aim();
        }
        let standing = self.shell.windows.standing();
        let said = self.wm.rounds.take(self.wm_now(), &standing);
        self.wm.taking = true;
        self.wm_lays();
        self.wm.taking = false;
        self.wm_hears(said);
    }

    pub(super) fn wm_finishes(&mut self, kind: RoundKind) {
        let now = self.wm_now_without_what_stood_still();
        let said = self.wm.rounds.finish(kind, now);
        if kind == RoundKind::Manage && self.wm.in_control() {
            let resized: Vec<WindowId> = said
                .iter()
                .filter_map(|one| match one {
                    Said::Resize(sizes) => Some(sizes.iter().map(|(id, _)| *id)),
                    _ => None,
                })
                .flatten()
                .collect();
            let changed: Vec<(WindowId, Placed)> = self
                .shell
                .tops
                .iter()
                .filter_map(|top| {
                    let placed = self.wm.rounds.placed(top.id)?;
                    let wanted = placed.told();
                    let stale = self.wm.told_apps.get(&top.id) != Some(&wanted);
                    (stale || resized.contains(&top.id)).then_some((top.id, wanted))
                })
                .collect();
            for (id, wanted) in changed {
                let before = self.wm.told_apps.insert(id, wanted);
                if resized.contains(&id) || before.is_none_or(|told| told.size != wanted.size) {
                    let now = self.moment();
                    self.motions.asked(id, now);
                }
                self.wm.awaiting.insert(id, None);
                self.wm_tells_app(id);
            }
        }
        self.wm_hears(said);
    }

    fn wm_animates(
        &mut self,
        animation: WEnum<bach_wm_v1::Animation>,
        pace: Option<bach_model::Pace>,
    ) {
        let animation = match animation {
            WEnum::Value(bach_wm_v1::Animation::Move) => bach_model::Animation::Move,
            WEnum::Value(bach_wm_v1::Animation::Open) => bach_model::Animation::Open,
            WEnum::Value(bach_wm_v1::Animation::Close) => bach_model::Animation::Close,
            WEnum::Value(bach_wm_v1::Animation::Fade) => bach_model::Animation::Fade,
            WEnum::Value(bach_wm_v1::Animation::BorderColor) => bach_model::Animation::BorderColor,
            WEnum::Value(bach_wm_v1::Animation::Workspace) => bach_model::Animation::Workspace,
            _ => return self.wm_drop(Why::Animation),
        };
        self.wm_wishes(Wish::Animate(animation, pace));
    }

    fn wm_passes(&mut self, style: WEnum<bach_wm_v1::WorkspaceStyle>) {
        let style = match style {
            WEnum::Value(bach_wm_v1::WorkspaceStyle::Slide) => Passing::Slide,
            WEnum::Value(bach_wm_v1::WorkspaceStyle::Fade) => Passing::Fade,
            _ => return self.wm_drop(Why::Animation),
        };
        self.wm_wishes(Wish::Passes(style));
    }

    fn wm_styles(
        &mut self,
        style: WEnum<bach_wm_v1::Style>,
        share: u32,
        wish: impl FnOnce(MotionStyle) -> Wish,
    ) {
        let style = match style {
            WEnum::Value(bach_wm_v1::Style::Fade) if share <= STYLE_MOST => MotionStyle::Fade,
            WEnum::Value(bach_wm_v1::Style::Pop) => MotionStyle::Pop(share),
            _ => return self.wm_drop(Why::Animation),
        };
        self.wm_wishes(wish(style));
    }

    fn wm_wishes(&mut self, wish: Wish) {
        let said = self.wm.rounds.wish(wish);
        self.wm_hears(said);
    }

    fn wm_restacks(&mut self, id: WindowId, to: Stacked) {
        let mut order = self.wm.order.clone();
        let other = match to {
            Stacked::Above(other) | Stacked::Below(other) => Some(other),
            Stacked::Top | Stacked::Bottom => None,
        };
        let from = order.iter().position(|one| *one == id);
        if let Some(from) = from.filter(|_| other != Some(id)) {
            let moved = order.remove(from);
            let at = match to {
                Stacked::Top => Some(order.len()),
                Stacked::Bottom => Some(0),
                Stacked::Above(other) => order
                    .iter()
                    .position(|one| *one == other)
                    .map(|at| at.saturating_add(1)),
                Stacked::Below(other) => order.iter().position(|one| *one == other),
            };
            order.insert(at.unwrap_or(from).min(order.len()), moved);
        }
        let said = self.wm.rounds.restack(&order);
        if self.wm.rounds.open() == Some(RoundKind::Render) {
            self.wm.order = order;
        }
        self.wm_hears(said);
    }

    fn wm_knows(&self, resource: &BachWmWindowV1, id: WindowId) -> bool {
        self.wm.windows.get(&id) == Some(resource) && self.wm.rounds.placed(id).is_some()
    }

    fn wm_node_knows(&self, node: &BachWmNodeV1) -> Option<WindowId> {
        let window = node.data::<BachWmWindowV1>()?;
        let id = window.data::<Seen>()?.id;
        self.wm_knows(window, id).then_some(id)
    }
}

#[derive(Clone, Copy)]
enum Stacked {
    Top,
    Bottom,
    Above(WindowId),
    Below(WindowId),
}

pub(super) fn is_manager(client: &Client) -> bool {
    client
        .get_data::<super::Guest>()
        .is_some_and(|guest| guest.manager.load(Ordering::Relaxed))
}

impl GlobalDispatch<BachWmV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<BachWmV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let manager = data_init.init(resource, ());
        state.wm_takes(manager);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        is_manager(&client)
    }
}

impl Dispatch<BachWmV1, ()> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmV1,
        request: bach_wm_v1::Request,
        _data: &(),
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let ours = state.wm.manager.as_ref() == Some(resource);
        if let bach_wm_v1::Request::GetWorkspace { id } = request {
            state.wm_makes_workspace(data_init, id, ours);
            return;
        }
        if let bach_wm_v1::Request::GetLabel { id, surface } = request {
            state.wm_makes_label(data_init, id, surface, ours);
            return;
        }
        if !ours {
            return;
        }
        match request {
            bach_wm_v1::Request::Stop => state.wm_drop(Why::Stopped),
            bach_wm_v1::Request::Destroy => state.wm_drop(Why::Gone),
            bach_wm_v1::Request::ManageFinish => state.wm_finishes(RoundKind::Manage),
            bach_wm_v1::Request::RenderFinish => state.wm_finishes(RoundKind::Render),
            bach_wm_v1::Request::ManageDirty => {
                let said = state.wm.rounds.dirty(state.wm_now());
                state.wm_hears(said);
            }
            bach_wm_v1::Request::OfferNewWorkspaces { offered } => {
                state.wm_offers_making(offered);
            }
            bach_wm_v1::Request::WriteNote { part } => {
                if state.wm.note.write(&part).is_err() {
                    state.wm_drop(Why::Note);
                }
            }
            bach_wm_v1::Request::KeepNote => state.wm.note.keep(),
            bach_wm_v1::Request::SetAppsBlur { size } => state.wm_wishes(Wish::AppsBlur(size)),
            bach_wm_v1::Request::SetBackdrop { blur, dimming } => {
                let color = 0;
                state.wm_wishes(Wish::Backdrop(Backdrop {
                    blur,
                    dimming,
                    color,
                }));
            }
            bach_wm_v1::Request::SetTintedBackdrop { blur, share, color } => {
                state.wm_wishes(Wish::Backdrop(Backdrop {
                    blur,
                    dimming: share,
                    color,
                }));
            }
            bach_wm_v1::Request::SetAppsRealBlur { real } => {
                state.wm_wishes(Wish::AppsRealBlur(real != 0));
            }
            bach_wm_v1::Request::AnimateWithSpring {
                animation,
                duration,
                bounce,
            } => {
                let ms = duration;
                state.wm_animates(animation, Some(Pace::Spring { ms, bounce }));
            }
            bach_wm_v1::Request::AnimateWithCurve {
                animation,
                duration,
                x1,
                y1,
                x2,
                y2,
            } => {
                let (ms, ease) = (duration, [x1, y1, x2, y2]);
                state.wm_animates(animation, Some(Pace::Curve { ms, ease }));
            }
            bach_wm_v1::Request::SetOpenStyle { style, from } => {
                state.wm_styles(style, from, Wish::Opens);
            }
            bach_wm_v1::Request::SetCloseStyle { style, to } => {
                state.wm_styles(style, to, Wish::Closes);
            }
            bach_wm_v1::Request::SetWorkspaceStyle { style } => state.wm_passes(style),
            bach_wm_v1::Request::DoNotAnimate { animation } => {
                state.wm_animates(animation, None);
            }
            bach_wm_v1::Request::GetWorkspace { .. } | bach_wm_v1::Request::GetLabel { .. } => {}
        }
    }

    fn destroyed(state: &mut Server, _client: ClientId, resource: &BachWmV1, _data: &()) {
        if state.wm.manager.as_ref() == Some(resource) {
            state.wm_drop(Why::Gone);
        }
    }
}

impl Dispatch<BachWmWindowV1, Seen> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmWindowV1,
        request: bach_wm_window_v1::Request,
        data: &Seen,
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let id = data.id;
        if let bach_wm_window_v1::Request::GetNode { id: node } = request {
            data_init.init(node, resource.clone());
            if !state.wm_knows(resource, id) {
                return;
            }
            if data.noded.swap(true, Ordering::Relaxed) {
                resource.post_error(
                    bach_wm_window_v1::Error::NodeExists,
                    "get_node was made twice for one window",
                );
            }
            return;
        }
        if !state.wm_knows(resource, id) {
            return;
        }
        match request {
            bach_wm_window_v1::Request::Close => state.asks_to_close(id),
            bach_wm_window_v1::Request::Kill => state.asks_to_end(id),
            bach_wm_window_v1::Request::ProposeDimensions { width, height } => {
                let size = Size {
                    width: u32::try_from(width).unwrap_or(0),
                    height: u32::try_from(height).unwrap_or(0),
                };
                state.wm_wishes(Wish::Size(id, size));
            }
            bach_wm_window_v1::Request::Hide => state.wm_wishes(Wish::Hide(id, true)),
            bach_wm_window_v1::Request::Show => state.wm_wishes(Wish::Hide(id, false)),
            bach_wm_window_v1::Request::Fullscreen => {
                state.wm_wishes(Wish::Fullscreen(id, true));
            }
            bach_wm_window_v1::Request::ExitFullscreen => {
                state.wm_wishes(Wish::Fullscreen(id, false));
            }
            bach_wm_window_v1::Request::InformMaximized => {
                state.wm_wishes(Wish::Maximized(id, true));
            }
            bach_wm_window_v1::Request::InformUnmaximized => {
                state.wm_wishes(Wish::Maximized(id, false));
            }
            bach_wm_window_v1::Request::InformResizeStart => {
                state.wm_wishes(Wish::Resizing(id, true));
            }
            bach_wm_window_v1::Request::InformResizeEnd => {
                state.wm_wishes(Wish::Resizing(id, false));
            }
            bach_wm_window_v1::Request::HideFromCapture => {
                state.wm_wishes(Wish::Unseen(id, true));
            }
            bach_wm_window_v1::Request::ShowInCapture => {
                state.wm_wishes(Wish::Unseen(id, false));
            }
            bach_wm_window_v1::Request::SetShadow { size, color, x, y } => {
                state.wm_wishes(Wish::Shadow(id, Halo { size, color, x, y }));
            }
            bach_wm_window_v1::Request::SetGlow { size, color } => {
                let glow = Halo {
                    size,
                    color,
                    ..Halo::default()
                };
                state.wm_wishes(Wish::Glow(id, glow));
            }
            bach_wm_window_v1::Request::SetOpacity { focused, other } => {
                state.wm_wishes(Wish::Opacity(id, Opacity { focused, other }));
            }
            bach_wm_window_v1::Request::SetWallpaperBlur { size } => {
                state.wm_wishes(Wish::Blur(id, size));
            }
            bach_wm_window_v1::Request::SetRealBlur { real } => {
                state.wm_wishes(Wish::RealBlur(id, real != 0));
            }
            bach_wm_window_v1::Request::KeepOnOutput { output } => {
                let Some(output) = output else {
                    return state.wm_wishes(Wish::OnlyOn(id, None));
                };
                let Some(place) = output.data::<PlaceId>() else {
                    return;
                };
                let known = state.wm.outputs.get(place);
                if known.is_some_and(|screen| screen.output == output) {
                    state.wm_wishes(Wish::OnlyOn(id, Some(*place)));
                }
            }
            bach_wm_window_v1::Request::SetDimming { other } => {
                state.wm_wishes(Wish::Dimming(id, other));
            }
            bach_wm_window_v1::Request::SetCorners { radius } => {
                state.wm_wishes(Wish::Corners(id, radius));
            }
            bach_wm_window_v1::Request::SetBorder {
                width,
                focused,
                other,
            } => state.wm_wishes(Wish::Border(
                id,
                Border {
                    width,
                    focused: Shade::plain(focused),
                    other: Shade::plain(other),
                    angle: 0,
                },
            )),
            bach_wm_window_v1::Request::SetGradientBorder {
                width,
                focused,
                focused_end,
                other,
                other_end,
                angle,
            } => state.wm_wishes(Wish::Border(
                id,
                Border {
                    width,
                    focused: Shade {
                        from: focused,
                        to: focused_end,
                    },
                    other: Shade {
                        from: other,
                        to: other_end,
                    },
                    angle,
                },
            )),
            bach_wm_window_v1::Request::SetWorkspace { workspace } => {
                state.wm_puts(id, workspace);
            }
            bach_wm_window_v1::Request::SetLabel { label, x, y } => {
                state.wm_labels(id, label, (x, y));
            }
            bach_wm_window_v1::Request::SetMark {
                x,
                y,
                width,
                height,
                color,
            } => {
                let mark = Mark {
                    at: Point { x, y },
                    width,
                    height,
                    color,
                };
                state.wm_marks(id, mark);
            }
            bach_wm_window_v1::Request::SetLight {
                line,
                x,
                y,
                width,
                height,
                color,
            } => {
                let light = Mark {
                    at: Point { x, y },
                    width,
                    height,
                    color,
                };
                state.wm_lights(id, line, light);
            }
            bach_wm_window_v1::Request::SetTiled { edges } => match edges_of(edges) {
                Some(edges) => state.wm_wishes(Wish::Tiled(id, edges)),
                None => state.wm_drop(Why::Edges(id)),
            },
            _ => {}
        }
    }
}

impl Dispatch<BachWmNodeV1, BachWmWindowV1> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmNodeV1,
        request: bach_wm_node_v1::Request,
        _data: &BachWmWindowV1,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let Some(id) = state.wm_node_knows(resource) else {
            return;
        };
        let to = match request {
            bach_wm_node_v1::Request::SetPosition { x, y } => {
                state.wm_wishes(Wish::Place(id, bach_model::Point { x, y }));
                return;
            }
            bach_wm_node_v1::Request::PlaceTop => Stacked::Top,
            bach_wm_node_v1::Request::PlaceBottom => Stacked::Bottom,
            bach_wm_node_v1::Request::PlaceAbove { other } => {
                let Some(other) = state.wm_node_knows(&other) else {
                    return;
                };
                Stacked::Above(other)
            }
            bach_wm_node_v1::Request::PlaceBelow { other } => {
                let Some(other) = state.wm_node_knows(&other) else {
                    return;
                };
                Stacked::Below(other)
            }
            _ => return,
        };
        state.wm_restacks(id, to);
    }
}

impl Dispatch<BachWmOutputV1, PlaceId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmOutputV1,
        request: bach_wm_output_v1::Request,
        place: &PlaceId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let known = state.wm.outputs.get(place);
        if known.is_none_or(|screen| screen.output != *resource) {
            return;
        }
        let view = match request {
            bach_wm_output_v1::Request::SetDefault => {
                return state.wm_wishes(Wish::PanelsOn(*place));
            }
            bach_wm_output_v1::Request::HoldView { beside, by } => {
                let beside = beside.and_then(|space| space.data::<WorkspaceId>().copied());
                View::Held { beside, by }
            }
            bach_wm_output_v1::Request::LetGoOfView {
                speed,
                duration,
                bounce,
            } => {
                let ms = duration;
                let pace = Pace::Spring { ms, bounce };
                View::LetGo { speed, pace }
            }
            bach_wm_output_v1::Request::HoldRow => {
                return state.wm_wishes(Wish::Row(*place, Row::Held));
            }
            bach_wm_output_v1::Request::LetGoOfRow {
                speed,
                duration,
                bounce,
            } => {
                let ms = duration;
                let pace = Pace::Spring { ms, bounce };
                return state.wm_wishes(Wish::Row(*place, Row::LetGo { speed, pace }));
            }
            bach_wm_output_v1::Request::HoldOverview { by } => {
                return state.wm_wishes(Wish::Overview(*place, Overview::Held { by }));
            }
            bach_wm_output_v1::Request::LetGoOfOverview {
                open,
                speed,
                duration,
                bounce,
            } => {
                let runs = Overview::Runs {
                    open: open != 0,
                    speed,
                    pace: Pace::Spring {
                        ms: duration,
                        bounce,
                    },
                };
                return state.wm_wishes(Wish::Overview(*place, runs));
            }
            bach_wm_output_v1::Request::LetGoOfCards {
                speed,
                duration,
                bounce,
            } => {
                let ms = duration;
                let pace = Pace::Spring { ms, bounce };
                return state.wm_wishes(Wish::CardsRun(*place, Thrown { speed, pace }));
            }
            _ => return,
        };
        state.wm_wishes(Wish::View(*place, view));
    }
}

impl Dispatch<BachWmSeatV1, ()> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmSeatV1,
        request: bach_wm_seat_v1::Request,
        _data: &(),
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let ours = state.wm.seat.as_ref() == Some(resource);
        match request {
            bach_wm_seat_v1::Request::GetKeyBinding {
                id,
                keysym,
                modifiers,
            } => state.wm_binds(data_init, id, keysym, modifiers, ours),
            bach_wm_seat_v1::Request::GetPointerBinding {
                id,
                button,
                modifiers,
            } => state.wm_binds_button(data_init, id, button, modifiers, ours),
            bach_wm_seat_v1::Request::GetSwipeBinding { id, fingers } => {
                state.wm_binds_swipe(data_init, id, fingers, ours);
            }
            _ if !ours => {}
            bach_wm_seat_v1::Request::FocusWindow { window } => {
                let Some(seen) = window.data::<Seen>() else {
                    return;
                };
                if state.wm_knows(&window, seen.id) {
                    state.wm_wishes(Wish::Keyboard(Some(seen.id)));
                }
            }
            bach_wm_seat_v1::Request::PointerToWindow { window } => {
                let Some(seen) = window.data::<Seen>() else {
                    return;
                };
                if state.wm_knows(&window, seen.id) {
                    state.wm_wishes(Wish::Bring(Goal::Window(seen.id)));
                }
            }
            bach_wm_seat_v1::Request::PointerToOutput { output } => {
                let Some(place) = output.data::<PlaceId>() else {
                    return;
                };
                let known = state.wm.outputs.get(place);
                if known.is_some_and(|screen| screen.output == output) {
                    state.wm_wishes(Wish::Bring(Goal::Screen(*place)));
                }
            }
            bach_wm_seat_v1::Request::ClearFocus => state.wm_wishes(Wish::Keyboard(None)),
            bach_wm_seat_v1::Request::EatNextKey => state.wm_eats(true),
            bach_wm_seat_v1::Request::CancelEatNextKey => state.wm_eats(false),
            bach_wm_seat_v1::Request::OpStartPointer => state.wm_drag_wish(true),
            bach_wm_seat_v1::Request::OpEnd => state.wm_drag_wish(false),
            bach_wm_seat_v1::Request::WatchModifiers { modifiers } => state.wm_watches(modifiers),
            _ => {}
        }
    }

    fn destroyed(state: &mut Server, _client: ClientId, resource: &BachWmSeatV1, _data: &()) {
        if state.wm.seat.as_ref() == Some(resource) {
            state.wm.seat = None;
            state.wm.bindings.stop_eating();
            state.wm.bindings.stop_watching();
            state.wm_drag_ends();
        }
    }
}

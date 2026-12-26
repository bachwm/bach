use std::sync::Mutex;

use bach_model::{Point, Scale, Setting, Turn, Wanted};
use smithay::reexports::wayland_protocols_wlr::output_management::v1::server::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_output;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

use super::Server;
use super::held::Kind;
use super::outputs::told_turn;

pub const MANAGER_VERSION: u32 = 4;
const MODE_VERSION: u32 = 3;
const RELEASE_SINCE: u32 = 3;
pub const HEADS: usize = 32;
pub const MODES: usize = 64;
const SCALE_UNIT: f64 = 120.0;
const SCALE_UNIT_U32: u32 = 120;
const WIRE_UNIT: u32 = 256;
const LARGEST_SCALE: f64 = 10.0;
const TURNS: [Turn; 4] = [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadMode {
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadShown {
    pub mode: HeadMode,
    pub at: Point,
    pub scale: u32,
    pub turn: Turn,
    pub flipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub port: String,
    pub called: String,
    pub millimetres: (u32, u32),
    pub modes: Vec<HeadMode>,
    pub shown: Option<HeadShown>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeadWish {
    pub mode: Option<HeadMode>,
    pub at: Option<Point>,
    pub turn: Option<(Turn, bool)>,
    pub scale_256ths: Option<u32>,
    pub sync: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadAsk {
    pub port: String,
    pub wish: Option<HeadWish>,
}

pub struct ScreensAsked {
    configuration: ZwlrOutputConfigurationV1,
    serial: u32,
    pub test: bool,
    pub heads: Vec<HeadAsk>,
}

impl ScreensAsked {
    pub fn answer(&self, done: bool) {
        if done {
            self.configuration.succeeded();
        } else {
            self.configuration.failed();
        }
    }
}

pub fn settings_wished(
    shown: Option<HeadShown>,
    wish: Option<HeadWish>,
) -> Result<Vec<Setting>, String> {
    let Some(wish) = wish else {
        return Ok(if shown.is_some() {
            vec![Setting::Off(true)]
        } else {
            Vec::new()
        });
    };
    if wish.sync == Some(true) {
        return Err("Bach does not offer adaptive sync".to_string());
    }
    let mut settings = Vec::new();
    if shown.is_none() {
        settings.push(Setting::Off(false));
    }
    if let Some(mode) = wish.mode
        && shown.is_none_or(|shown| shown.mode != mode)
    {
        settings.push(Setting::Mode(Wanted {
            width: u32::try_from(mode.width).map_err(|_| "a mode with no width")?,
            height: u32::try_from(mode.height).map_err(|_| "a mode with no height")?,
            refresh_mhz: u32::try_from(mode.refresh)
                .ok()
                .filter(|refresh| *refresh > 0),
        }));
    }
    if let Some(at) = wish.at
        && shown.is_none_or(|shown| shown.at != at)
    {
        settings.push(Setting::Position(at));
    }
    if let Some((turn, flipped)) = wish.turn {
        if shown.is_none_or(|shown| shown.turn != turn) {
            settings.push(Setting::Turn(turn));
        }
        if shown.is_none_or(|shown| shown.flipped != flipped) {
            settings.push(Setting::Flip(flipped));
        }
    }
    if let Some(wired) = wish.scale_256ths {
        let scale = (wired * SCALE_UNIT_U32)
            .is_multiple_of(WIRE_UNIT)
            .then(|| Scale::new(wired * SCALE_UNIT_U32 / WIRE_UNIT))
            .flatten()
            .ok_or_else(|| {
                format!(
                    "Bach scales by steps of a quarter from 1 to 3, not by {}",
                    f64::from(wired) / f64::from(WIRE_UNIT)
                )
            })?;
        if shown.is_none_or(|shown| shown.scale != scale.in_120ths()) {
            settings.push(Setting::Scale(scale));
        }
    }
    Ok(settings)
}

struct Told {
    port: String,
    head: ZwlrOutputHeadV1,
    modes: Vec<(ZwlrOutputModeV1, HeadMode)>,
}

#[derive(Clone)]
struct Offered {
    head: ObjectId,
    port: String,
    modes: Vec<(ObjectId, HeadMode)>,
}

pub struct Configured {
    head: ObjectId,
    modes: Vec<(ObjectId, HeadMode)>,
    wish: Mutex<HeadWish>,
}

struct Manager {
    manager: ZwlrOutputManagerV1,
    heads: Vec<Told>,
}

#[derive(Default)]
pub(super) struct Heads {
    offered: bool,
    told: Vec<Head>,
    serial: u32,
    managers: Vec<Manager>,
    asked: Option<ScreensAsked>,
}

pub struct Configuration {
    serial: u32,
    offered: Vec<Offered>,
    asked: Mutex<Asked>,
}

#[derive(Default)]
struct Asked {
    used: bool,
    heads: Vec<ObjectId>,
    made: Vec<ZwlrOutputConfigurationHeadV1>,
}

impl Server {
    pub fn offers_heads(&mut self) {
        if !self.heads.offered {
            self.heads.offered = true;
            self.handle
                .create_global::<Server, ZwlrOutputManagerV1, ()>(MANAGER_VERSION, ());
        }
    }

    pub fn heads(&mut self, mut heads: Vec<Head>) -> bool {
        heads.truncate(HEADS);
        for head in &mut heads {
            limit_modes(head);
        }
        if heads == self.heads.told {
            return false;
        }
        let before = std::mem::replace(&mut self.heads.told, heads);
        self.heads.serial = self.heads.serial.wrapping_add(1);
        let handle = self.handle.clone();
        let told = &self.heads.told;
        let serial = self.heads.serial;
        for manager in &mut self.heads.managers {
            manager.heads.retain(|old| {
                let same = told
                    .iter()
                    .any(|head| head.port == old.port && before.contains(head));
                if !same {
                    finish(&handle, old);
                }
                same
            });
            for head in told {
                if manager.heads.iter().any(|old| old.port == head.port) {
                    continue;
                }
                if let Some(new) = tell(&handle, &manager.manager, head) {
                    manager.heads.push(new);
                }
            }
            manager.manager.done(serial);
        }
        true
    }

    pub fn screens_waiting(&self) -> bool {
        self.heads.asked.is_some()
    }

    pub fn screens_asked(&mut self, heads: Vec<Head>) -> Option<ScreensAsked> {
        self.heads(heads);
        let asked = self.heads.asked.take()?;
        if asked.serial == self.heads.serial {
            return Some(asked);
        }
        asked.configuration.cancelled();
        None
    }

    fn heads_bound(&mut self, manager: ZwlrOutputManagerV1) {
        let handle = self.handle.clone();
        let heads = self
            .heads
            .told
            .iter()
            .filter_map(|head| tell(&handle, &manager, head))
            .collect();
        manager.done(self.heads.serial);
        self.heads.managers.push(Manager { manager, heads });
    }

    fn heads_stopped(&mut self, manager: &ZwlrOutputManagerV1) {
        if let Some(at) = self
            .heads
            .managers
            .iter()
            .position(|known| known.manager == *manager)
        {
            let gone = self.heads.managers.swap_remove(at);
            let handle = self.handle.clone();
            for told in &gone.heads {
                finish(&handle, told);
            }
        }
    }

    fn heads_gone(&mut self, manager: &ZwlrOutputManagerV1) {
        self.heads
            .managers
            .retain(|known| known.manager != *manager);
    }
}

fn limit_modes(head: &mut Head) {
    if head.modes.len() <= MODES {
        return;
    }
    let active = head
        .shown
        .map(|shown| shown.mode)
        .filter(|mode| head.modes.contains(mode));
    head.modes.truncate(MODES);
    if let Some(active) = active
        && !head.modes.contains(&active)
        && let Some(last) = head.modes.last_mut()
    {
        *last = active;
    }
}

fn finish(handle: &DisplayHandle, told: &Told) {
    for (mode, _) in &told.modes {
        if mode.is_alive() {
            mode.finished();
            if mode.version() < RELEASE_SINCE {
                let _ = handle.backend_handle().destroy_object::<Server>(&mode.id());
            }
        }
    }
    if told.head.is_alive() {
        told.head.finished();
        if told.head.version() < RELEASE_SINCE {
            let _ = handle
                .backend_handle()
                .destroy_object::<Server>(&told.head.id());
        }
    }
}

fn tell(handle: &DisplayHandle, manager: &ZwlrOutputManagerV1, head: &Head) -> Option<Told> {
    let client = handle.get_client(manager.id()).ok()?;
    let version = manager.version().min(MANAGER_VERSION);
    let object = client
        .create_resource::<ZwlrOutputHeadV1, (), Server>(handle, version, ())
        .ok()?;
    manager.head(&object);
    object.name(head.port.clone());
    object.description(format!("{} ({})", head.called, head.port));
    let (wide, high) = head.millimetres;
    if wide > 0 && high > 0 {
        object.physical_size(
            i32::try_from(wide).unwrap_or(0),
            i32::try_from(high).unwrap_or(0),
        );
    }
    let mut modes = Vec::new();
    let mut current = None;
    for mode in &head.modes {
        let Ok(made) = client.create_resource::<ZwlrOutputModeV1, (), Server>(
            handle,
            version.min(MODE_VERSION),
            (),
        ) else {
            continue;
        };
        object.mode(&made);
        made.size(mode.width, mode.height);
        if mode.refresh > 0 {
            made.refresh(mode.refresh);
        }
        if head.shown.is_some_and(|shown| shown.mode == *mode) && current.is_none() {
            current = Some(made.clone());
        }
        modes.push((made, *mode));
    }
    match head.shown {
        Some(shown) => {
            object.enabled(1);
            if let Some(mode) = &current {
                object.current_mode(mode);
            }
            object.position(shown.at.x, shown.at.y);
            object.transform(told_turn(shown.turn, shown.flipped).into());
            object.scale(f64::from(shown.scale.max(1)) / SCALE_UNIT);
        }
        None => object.enabled(0),
    }
    Some(Told {
        port: head.port.clone(),
        head: object,
        modes,
    })
}

impl GlobalDispatch<ZwlrOutputManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrOutputManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let manager = data_init.init(resource, ());
        state.made(client, Kind::Door);
        state.heads_bound(manager);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwlrOutputManagerV1,
        request: zwlr_output_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                let offered = state
                    .heads
                    .managers
                    .iter()
                    .find(|known| known.manager == *resource)
                    .map(|known| known.heads.iter().map(offered).collect())
                    .unwrap_or_default();
                data_init.init(
                    id,
                    Configuration {
                        serial,
                        offered,
                        asked: Mutex::new(Asked::default()),
                    },
                );
                state.made(client, Kind::Device);
            }
            zwlr_output_manager_v1::Request::Stop => {
                state.heads_stopped(resource);
                resource.finished();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, resource: &ZwlrOutputManagerV1, _data: &()) {
        state.heads_gone(resource);
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZwlrOutputHeadV1, ()> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ZwlrOutputHeadV1,
        _request: zwlr_output_head_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }
}

impl Dispatch<ZwlrOutputModeV1, ()> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ZwlrOutputModeV1,
        _request: zwlr_output_mode_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, Configuration> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwlrOutputConfigurationV1,
        request: zwlr_output_configuration_v1::Request,
        data: &Configuration,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let Ok(mut asked) = data.asked.lock() else {
            return;
        };
        match request {
            zwlr_output_configuration_v1::Request::EnableHead { id, head } => {
                let modes = data
                    .offered
                    .iter()
                    .find(|offered| offered.head == head.id())
                    .map(|offered| offered.modes.clone())
                    .unwrap_or_default();
                let made = data_init.init(
                    id,
                    Configured {
                        head: head.id(),
                        modes,
                        wish: Mutex::new(HeadWish::default()),
                    },
                );
                state.made(client, Kind::Device);
                asked.made.push(made);
                configures(resource, data, &mut asked, &head);
            }
            zwlr_output_configuration_v1::Request::DisableHead { head } => {
                configures(resource, data, &mut asked, &head);
            }
            zwlr_output_configuration_v1::Request::Apply => {
                state.screens_wished(resource, data, &mut asked, false);
            }
            zwlr_output_configuration_v1::Request::Test => {
                state.screens_wished(resource, data, &mut asked, true);
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwlrOutputConfigurationV1,
        data: &Configuration,
    ) {
        if let Ok(asked) = data.asked.lock() {
            for made in &asked.made {
                let _ = state
                    .handle
                    .backend_handle()
                    .destroy_object::<Server>(&made.id());
            }
        }
        state.held.gone(&client, Kind::Device);
    }
}

impl Server {
    fn screens_wished(
        &mut self,
        resource: &ZwlrOutputConfigurationV1,
        data: &Configuration,
        asked: &mut Asked,
        test: bool,
    ) {
        if asked.used {
            used_again(resource);
            return;
        }
        asked.used = true;
        if data.serial != self.heads.serial {
            resource.cancelled();
            return;
        }
        if data
            .offered
            .iter()
            .any(|offered| !asked.heads.contains(&offered.head))
        {
            resource.post_error(
                zwlr_output_configuration_v1::Error::UnconfiguredHead,
                "every head must be enabled or disabled",
            );
            return;
        }
        if self.heads.asked.is_some() {
            resource.failed();
            return;
        }
        let heads = data
            .offered
            .iter()
            .map(|offered| HeadAsk {
                port: offered.port.clone(),
                wish: asked
                    .made
                    .iter()
                    .filter_map(|made| made.data::<Configured>())
                    .find(|configured| configured.head == offered.head)
                    .map(|configured| configured.wish.lock().map(|wish| *wish).unwrap_or_default()),
            })
            .collect();
        self.heads.asked = Some(ScreensAsked {
            configuration: resource.clone(),
            serial: data.serial,
            test,
            heads,
        });
    }
}

fn offered(told: &Told) -> Offered {
    Offered {
        head: told.head.id(),
        port: told.port.clone(),
        modes: told
            .modes
            .iter()
            .map(|(mode, given)| (mode.id(), *given))
            .collect(),
    }
}

fn configures(
    resource: &ZwlrOutputConfigurationV1,
    data: &Configuration,
    asked: &mut Asked,
    head: &ZwlrOutputHeadV1,
) {
    let id = head.id();
    if asked.used {
        used_again(resource);
    } else if asked.heads.contains(&id) {
        resource.post_error(
            zwlr_output_configuration_v1::Error::AlreadyConfiguredHead,
            "this head is already enabled or disabled in this configuration",
        );
    } else if data.offered.iter().any(|offered| offered.head == id) {
        asked.heads.push(id);
    }
}

fn used_again(resource: &ZwlrOutputConfigurationV1) {
    resource.post_error(
        zwlr_output_configuration_v1::Error::AlreadyUsed,
        "this configuration was already applied or tested",
    );
}

pub(super) fn turn_of(transform: wl_output::Transform) -> Option<(Turn, bool)> {
    TURNS
        .iter()
        .flat_map(|turn| [(*turn, false), (*turn, true)])
        .find(|(turn, flipped)| wl_output::Transform::from(told_turn(*turn, *flipped)) == transform)
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, Configured> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        resource: &ZwlrOutputConfigurationHeadV1,
        request: zwlr_output_configuration_head_v1::Request,
        data: &Configured,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        use zwlr_output_configuration_head_v1::{Error, Request};
        let Ok(mut wish) = data.wish.lock() else {
            return;
        };
        let refused = match request {
            Request::SetMode { mode } => match data.modes.iter().find(|(id, _)| *id == mode.id()) {
                _ if wish.mode.is_some() => Some(Error::AlreadySet),
                Some((_, given)) => {
                    wish.mode = Some(*given);
                    None
                }
                None => Some(Error::InvalidMode),
            },
            Request::SetCustomMode {
                width,
                height,
                refresh,
            } => {
                if wish.mode.is_some() {
                    Some(Error::AlreadySet)
                } else if width <= 0 || height <= 0 || refresh < 0 {
                    Some(Error::InvalidCustomMode)
                } else {
                    wish.mode = Some(HeadMode {
                        width,
                        height,
                        refresh,
                    });
                    None
                }
            }
            Request::SetPosition { x, y } => {
                if wish.at.is_some() {
                    Some(Error::AlreadySet)
                } else {
                    wish.at = Some(Point { x, y });
                    None
                }
            }
            Request::SetTransform { transform } => {
                let turned = match transform {
                    WEnum::Value(transform) => turn_of(transform),
                    WEnum::Unknown(_) => None,
                };
                match turned {
                    _ if wish.turn.is_some() => Some(Error::AlreadySet),
                    Some(turned) => {
                        wish.turn = Some(turned);
                        None
                    }
                    None => Some(Error::InvalidTransform),
                }
            }
            Request::SetScale { scale } => {
                if wish.scale_256ths.is_some() {
                    Some(Error::AlreadySet)
                } else if !(scale > 0.0 && scale <= LARGEST_SCALE) {
                    Some(Error::InvalidScale)
                } else {
                    wish.scale_256ths = Some(
                        u32::try_from((scale * f64::from(WIRE_UNIT)).round() as i64).unwrap_or(0),
                    );
                    None
                }
            }
            Request::SetAdaptiveSync { state } => match state {
                _ if wish.sync.is_some() => Some(Error::AlreadySet),
                WEnum::Value(zwlr_output_head_v1::AdaptiveSyncState::Enabled) => {
                    wish.sync = Some(true);
                    None
                }
                WEnum::Value(zwlr_output_head_v1::AdaptiveSyncState::Disabled) => {
                    wish.sync = Some(false);
                    None
                }
                _ => Some(Error::InvalidAdaptiveSyncState),
            },
            _ => None,
        };
        if let Some(error) = refused {
            resource.post_error(error, "this head's setting cannot be taken");
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwlrOutputConfigurationHeadV1,
        _data: &Configured,
    ) {
        state.held.gone(&client, Kind::Device);
    }
}

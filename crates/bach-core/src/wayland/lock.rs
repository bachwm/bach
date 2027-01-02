use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bach_model::{Glance, Point, Size, Spot};
pub use bach_status::LockedBy;
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::{
    ext_session_lock_manager_v1::{self, ExtSessionLockManagerV1},
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::Buffer;
use smithay::wayland::compositor::{get_parent, with_states};
use smithay::wayland::session_lock::{
    ExtLockSurfaceUserData, LockSurface, LockSurfaceAttributes, LockSurfaceConfigure,
    SessionLockHandler, SessionLockManagerGlobalData, SessionLockManagerState, SessionLockState,
    SessionLocker,
};
use smithay::wayland::{Dispatch2, GlobalData, GlobalDispatch2};

use super::Server;
use super::drawn::{Elsewhere, Picture};
use super::fitted::fitted;
use super::held::Kind;

pub(super) const OWED: usize = 8;

#[derive(Default)]
pub(super) struct Lock {
    manager: Option<SessionLockManagerState>,
    shut: Shut,
    shown: Option<Instant>,
    faces: Vec<Face>,
    speaks: Option<ExtSessionLockSurfaceV1>,
    times: u64,
    now: LockNow,
    may: MayLock,
    news: LockNews,
    unlocking: Option<ClientId>,
}

const OPEN: u64 = 0;

#[derive(Clone, Debug, Default)]
pub struct LockNow(Arc<AtomicU64>);

impl LockNow {
    pub fn number(&self) -> Option<u64> {
        Some(self.0.load(Ordering::Acquire)).filter(|number| *number != OPEN)
    }

    pub(crate) fn says(&self, number: Option<u64>) {
        self.0.store(number.unwrap_or(OPEN), Ordering::Release);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum MayLock {
    #[default]
    Anyone,
    WhileOpen,
    Only(Option<ClientId>),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LockNews {
    pub(crate) holder: Option<ClientId>,
    pub(crate) asks_to_open: Option<ClientId>,
    pub(crate) emergency: bool,
    pub(crate) key: bool,
    pub(crate) typed: Option<ClientId>,
    pub(crate) refused: bool,
}

#[derive(Default)]
enum Shut {
    #[default]
    Open,
    Alone,
    Asked(SessionLocker),
    Held(ExtSessionLockV1),
    Left,
}

struct Face {
    surface: LockSurface,
    output: WlOutput,
    told: Option<Size>,
    role: Option<ExtSessionLockSurfaceV1>,
}

impl Server {
    pub fn offers_lock(&mut self) {
        if self.lock.manager.is_none() {
            self.lock.manager = Some(SessionLockManagerState::new::<Server, _>(
                &self.handle,
                super::may_lock,
            ));
        }
    }

    pub fn locked(&self) -> bool {
        !matches!(self.lock.shut, Shut::Open)
    }

    pub(crate) fn may_lock(&mut self, may: MayLock) {
        self.lock.may = may;
    }

    pub(super) fn lock_key_counts(&self) -> bool {
        !matches!(self.lock.may, MayLock::Anyone)
    }

    pub(super) fn lock_is_kept(&self) -> bool {
        matches!(self.lock.may, MayLock::Only(_))
    }

    pub(super) fn lock_emergency(&mut self) {
        self.starts_in_the_first_layout();
        self.lock.news.emergency = true;
    }

    pub(super) fn lock_typed(&mut self) {
        if let Some(holder) = self.lock_holder() {
            self.lock.news.typed = Some(holder);
        }
    }

    pub(super) fn lock_key_pressed(&mut self) {
        if self.locks() {
            self.lock.news.key = true;
        } else {
            self.starts_in_the_first_layout();
        }
    }

    pub(crate) fn lock_news(&mut self) -> LockNews {
        self.lock_follows();
        LockNews {
            holder: self.lock_holder(),
            ..std::mem::take(&mut self.lock.news)
        }
    }

    pub(crate) fn lock_holder(&self) -> Option<ClientId> {
        let lock = match &self.lock.shut {
            Shut::Asked(locker) => locker.ext_session_lock(),
            Shut::Held(lock) => lock,
            Shut::Open | Shut::Alone | Shut::Left => return None,
        };
        lock.client().map(|client| client.id())
    }

    pub(crate) fn takes_the_lock_away(&mut self) {
        match std::mem::take(&mut self.lock.shut) {
            Shut::Open => return,
            Shut::Asked(locker) => drop(locker),
            Shut::Held(lock) => lock.finished(),
            Shut::Alone | Shut::Left => {}
        }
        self.lock.shut = Shut::Alone;
        self.faces_go();
        self.lock_buttons_go(None);
        self.aim();
    }

    pub fn locks(&mut self) -> bool {
        if self.locked() {
            return false;
        }
        self.shuts(Shut::Alone);
        true
    }

    fn shuts(&mut self, shut: Shut) {
        let begins = !self.locked();
        if begins {
            self.lock.times = self.lock.times.saturating_add(1);
            self.lock.shown = None;
        }
        self.carries_no_more();
        self.releases_before_the_lock();
        self.gesture_ends(true);
        self.tokens_forget_the_press();
        self.wm_trusts_no_earlier_ask();
        self.wm_buttons_go(None);
        self.hands_off_the_desktop();
        self.lock.shut = shut;
        self.lock.now.says(Some(self.lock.times));
        self.wm_keys_at_the_lock(true);
        self.wm_drag_ends();
        self.wm_swipe_ends();
        self.wm_modifiers();
        self.aim();
        if begins {
            self.layout_at_the_lock();
        }
    }

    pub(crate) fn opens(&mut self) {
        self.keys_up();
        match std::mem::take(&mut self.lock.shut) {
            Shut::Held(lock) => lock.finished(),
            Shut::Asked(locker) => drop(locker),
            Shut::Open | Shut::Alone | Shut::Left => {}
        }
        self.unlocks();
    }

    fn unlocks(&mut self) {
        self.lock_buttons_go(None);
        self.lock.shut = Shut::Open;
        self.lock.now.says(None);
        self.wm_keys_at_the_lock(false);
        self.faces_go();
        self.layout_from_before_the_lock();
        self.aim();
    }

    fn faces_go(&mut self) {
        for face in std::mem::take(&mut self.lock.faces) {
            self.feedbacks_outdated(face.surface.wl_surface());
        }
    }

    fn emptied_faces_go(&mut self) {
        let faces = std::mem::take(&mut self.lock.faces);
        let (gone, kept): (Vec<Face>, Vec<Face>) = faces.into_iter().partition(|face| {
            face.surface.alive()
                && attributes_of(&face.surface, |attributes| {
                    attributes.server_pending.is_none()
                })
                .unwrap_or(true)
        });
        self.lock.faces = kept;
        for face in &gone {
            self.loses_its_role(face.surface.wl_surface());
        }
        if !gone.is_empty() {
            self.aim();
        }
    }

    fn presses_on_no_face_end(&mut self) {
        let Some(held) = self.pressed_surface() else {
            return;
        };
        let root = root_of(&held);
        let mut faces = self.lock.faces.iter();
        if !faces.any(|face| *face.surface.wl_surface() == root) {
            self.lock_buttons_go(None);
        }
    }

    pub fn locked_by(&self) -> Option<LockedBy> {
        match self.lock.shut {
            Shut::Open => None,
            Shut::Alone => Some(LockedBy::Bach),
            Shut::Asked(_) | Shut::Held(_) => Some(LockedBy::Program),
            Shut::Left => Some(LockedBy::Left),
        }
    }

    pub fn lock_waits(&self) -> bool {
        self.locked() && (self.lock.shown.is_none() || matches!(self.lock.shut, Shut::Asked(_)))
    }

    pub fn lock_is_shown(&self) -> bool {
        self.lock_shown_since().is_some()
    }

    pub fn lock_shown_since(&self) -> Option<Instant> {
        self.lock.shown.filter(|_| self.locked())
    }

    pub fn lock_now(&self) -> Option<u64> {
        self.locked().then_some(self.lock.times)
    }

    pub fn lock_followed(&self) -> LockNow {
        self.lock.now.clone()
    }

    pub fn lock_shown(&mut self) {
        if !self.locked() {
            return;
        }
        self.lock.shown.get_or_insert_with(Instant::now);
        self.lock.shut = match std::mem::take(&mut self.lock.shut) {
            Shut::Asked(locker) => {
                let lock = locker.ext_session_lock().clone();
                if lock.is_alive() {
                    locker.lock();
                    Shut::Held(lock)
                } else {
                    Shut::Left
                }
            }
            shut => shut,
        };
    }

    #[cfg(test)]
    pub fn shown_on(&self, spot: Spot) -> Vec<Picture> {
        self.shown_beside(spot).0
    }

    pub fn shown_beside(&self, spot: Spot) -> (Vec<Picture>, Elsewhere) {
        if !self.locked() {
            return self.pictures_beside(spot.at);
        }
        let mut pictures = Vec::new();
        let mut others = Vec::new();
        let faces = &self.lock.faces;
        if let Some(face) = faces.iter().find(|face| self.face_on(face) == Some(spot)) {
            let surface = face.surface.wl_surface();
            self.tree(surface, Default::default(), true, &mut pictures);
        }
        for face in faces {
            if self.face_on(face).is_some_and(|on| on != spot) {
                let surface = face.surface.wl_surface();
                self.tree(surface, Default::default(), false, &mut others);
            }
        }
        (pictures, Elsewhere::of(&others, BTreeSet::new()))
    }

    pub(super) fn faces_shown_on(&self, spot: Spot) -> impl Iterator<Item = &WlSurface> {
        let faces = self.lock.faces.iter();
        faces
            .filter(move |face| self.face_on(face) == Some(spot))
            .map(|face| face.surface.wl_surface())
    }

    #[cfg(test)]
    pub(super) fn lock_faces(&self) -> usize {
        self.lock.faces.len()
    }

    pub(super) fn is_a_face(&self, surface: &WlSurface) -> bool {
        let mut faces = self.lock.faces.iter();
        faces.any(|face| face.surface.wl_surface() == surface)
    }

    pub(super) fn lock_fits(
        &self,
        surface: &WlSurface,
        picture: smithay::utils::Size<i32, Buffer>,
    ) {
        let mut faces = self.lock.faces.iter();
        let Some(face) = faces.find(|face| face.surface.wl_surface() == surface) else {
            return;
        };
        let size = with_states(surface, |states| fitted(states, picture).size);
        let wanted = face
            .surface
            .with_committed_state(|state| state.and_then(|state| state.size));
        let fits = wanted.is_none_or(|wanted| {
            (i64::from(wanted.w), i64::from(wanted.h)) == (i64::from(size.w), i64::from(size.h))
        });
        if let (false, Some(role)) = (fits, &face.role) {
            role.post_error(
                ext_session_lock_surface_v1::Error::DimensionsMismatch,
                "the lock surface is not the size it was last told and took",
            );
        }
    }

    pub fn shows_more_than_the_lock(&self, pictures: &[Picture]) -> bool {
        pictures
            .iter()
            .filter_map(Picture::counted_surface)
            .any(|surface| {
                let root = root_of(surface);
                !self
                    .lock
                    .faces
                    .iter()
                    .any(|face| face.surface.wl_surface() == &root)
            })
    }

    pub(super) fn lock_under(&self, at: (f64, f64)) -> Option<(WlSurface, Point)> {
        for face in &self.lock.faces {
            let surface = face.surface.wl_surface();
            if self.shown.on(&surface.id()).is_none() {
                continue;
            }
            if let Some(spot) = self.face_on(face)
                && within(&spot, at)
            {
                return Some((surface.clone(), spot.at));
            }
        }
        None
    }

    pub(super) fn lock_keyed(&self, at: (f64, f64)) -> Option<WlSurface> {
        self.lock_under(at).map(|(surface, _)| surface).or_else(|| {
            self.lock
                .faces
                .iter()
                .filter(|face| self.face_on(face).is_some())
                .map(|face| face.surface.wl_surface())
                .find(|surface| self.shown.on(&surface.id()).is_some())
                .cloned()
        })
    }

    pub(super) fn lock_follows(&mut self) {
        let left = match &self.lock.shut {
            Shut::Asked(locker) => !locker.ext_session_lock().is_alive(),
            Shut::Held(lock) => !lock.is_alive(),
            Shut::Open | Shut::Alone | Shut::Left => false,
        };
        if left && self.lock_is_kept() {
            self.lock.shut = Shut::Alone;
        } else if left {
            self.lock.shut = Shut::Left;
            self.tell(String::from(
                "the lock program went away while the session is locked: the screens stay locked until another lock program takes over",
            ));
        }
        self.lock.faces.retain(|face| face.surface.alive());
        if self.locked() {
            self.presses_on_no_face_end();
        }
        let sizes: Vec<Option<Size>> = self
            .lock
            .faces
            .iter()
            .map(|face| self.face_on(face).map(|spot| spot.size))
            .collect();
        for (face, size) in self.lock.faces.iter_mut().zip(sizes) {
            let Some(size) = size else {
                continue;
            };
            if face.told == Some(size) || owed(&face.surface) >= OWED {
                continue;
            }
            face.surface.with_pending_state(|state| {
                state.size = Some((size.width, size.height).into());
            });
            face.surface.send_configure();
            face.told = Some(size);
        }
    }

    pub(crate) fn glance(&self) -> Glance {
        let shows = |face: &Face| {
            let surface = face.surface.wl_surface();
            self.shown.on(&surface.id()).is_some() && self.face_on(face).is_some()
        };
        if !self.shows_on_a_screen() {
            Glance::AllDark
        } else if self.lock.faces.iter().any(shows) {
            Glance::Login
        } else {
            Glance::Nothing
        }
    }

    pub(super) fn faces_on(&self) -> Vec<(WlSurface, Spot)> {
        self.lock
            .faces
            .iter()
            .filter_map(|face| Some((face.surface.wl_surface().clone(), self.face_on(face)?)))
            .collect()
    }

    fn face_on(&self, face: &Face) -> Option<Spot> {
        self.spot_of(&face.output)
    }
}

pub(super) fn root_of(surface: &WlSurface) -> WlSurface {
    let mut root = surface.clone();
    while let Some(parent) = get_parent(&root) {
        root = parent;
    }
    root
}

fn attributes_of<T>(
    surface: &LockSurface,
    asks: impl FnOnce(&LockSurfaceAttributes) -> T,
) -> Option<T> {
    with_states(surface.wl_surface(), |states| {
        let attributes = states.data_map.get::<Mutex<LockSurfaceAttributes>>()?;
        Some(asks(&*attributes.lock().ok()?))
    })
}

fn owed(surface: &LockSurface) -> usize {
    attributes_of(surface, |attributes| attributes.pending_configures.len()).unwrap_or(OWED)
}

fn within(spot: &Spot, (x, y): (f64, f64)) -> bool {
    let left = f64::from(spot.at.x);
    let top = f64::from(spot.at.y);
    x >= left
        && y >= top
        && x < left + f64::from(spot.size.width)
        && y < top + f64::from(spot.size.height)
}

impl SessionLockHandler for Server {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        let handle = &self.handle;
        self.lock
            .manager
            .get_or_insert_with(|| SessionLockManagerState::new::<Server, _>(handle, |_| false))
    }

    fn lock(&mut self, confirmation: SessionLocker) {
        let asks = confirmation.ext_session_lock().client();
        let refused = match &self.lock.may {
            MayLock::Anyone => false,
            MayLock::WhileOpen => matches!(self.lock.shut, Shut::Alone),
            MayLock::Only(only) => only.is_none() || *only != asks.map(|client| client.id()),
        };
        if refused {
            self.lock.news.refused = true;
            return;
        }
        match self.lock.shut {
            Shut::Open | Shut::Alone | Shut::Left => self.shuts(Shut::Asked(confirmation)),
            Shut::Asked(_) | Shut::Held(_) => drop(confirmation),
        }
    }

    fn unlock(&mut self) {
        let asks = self.lock.unlocking.take();
        let holds = asks.is_some() && asks == self.lock_holder();
        if !self.lock_is_kept() {
            if holds {
                self.unlocks();
            }
            return;
        }
        if holds {
            self.lock.shut = Shut::Alone;
        }
        self.lock.news.asks_to_open = asks;
    }

    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let its = surface.ext_session_lock();
        let holds = match &self.lock.shut {
            Shut::Asked(locker) => locker.ext_session_lock() == its,
            Shut::Held(lock) => lock == its,
            Shut::Open | Shut::Alone | Shut::Left => false,
        };
        if !holds {
            return;
        }
        let id = surface.wl_surface().id();
        if self.shown.on(&id).is_some() || self.queued.brings(&id) {
            its.post_error(
                ext_session_lock_v1::Error::AlreadyConstructed,
                "the surface has a picture already",
            );
            return;
        }
        let mut face = Face {
            surface,
            output,
            told: None,
            role: None,
        };
        if let Some(spot) = self.face_on(&face) {
            face.surface.with_pending_state(|state| {
                state.size = Some((spot.size.width, spot.size.height).into());
            });
            face.told = Some(spot.size);
            self.tell_scale_on(spot.place, face.surface.wl_surface());
        }
        self.lock.faces.push(face);
    }

    fn ack_configure(&mut self, surface: WlSurface, _configure: LockSurfaceConfigure) {
        let mut faces = self.lock.faces.iter_mut();
        if let Some(face) = faces.find(|face| face.surface.wl_surface() == &surface) {
            face.role = self.lock.speaks.clone();
        }
        self.aim();
    }
}

impl GlobalDispatch<ExtSessionLockManagerV1, SessionLockManagerGlobalData> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtSessionLockManagerV1>,
        data: &SessionLockManagerGlobalData,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<ExtSessionLockManagerV1, Server>::bind(
            data, state, dhandle, client, resource, data_init,
        );
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, data: &SessionLockManagerGlobalData) -> bool {
        GlobalDispatch2::<ExtSessionLockManagerV1, Server>::can_view(data, &client)
    }
}

impl Dispatch<ExtSessionLockManagerV1, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtSessionLockManagerV1,
        request: ext_session_lock_manager_v1::Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = matches!(request, ext_session_lock_manager_v1::Request::Lock { .. });
        Dispatch2::<ExtSessionLockManagerV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if makes {
            state.made(client, Kind::Device);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtSessionLockManagerV1,
        _data: &GlobalData,
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtSessionLockV1, SessionLockState> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtSessionLockV1,
        request: ext_session_lock_v1::Request,
        data: &SessionLockState,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = matches!(request, ext_session_lock_v1::Request::GetLockSurface { .. });
        let unlocks = matches!(request, ext_session_lock_v1::Request::UnlockAndDestroy);
        state.lock.unlocking = unlocks.then(|| client.id());
        Dispatch2::<ExtSessionLockV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        state.lock.unlocking = None;
        if makes {
            state.made(client, Kind::Device);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtSessionLockV1,
        data: &SessionLockState,
    ) {
        Dispatch2::<ExtSessionLockV1, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, ExtLockSurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtSessionLockSurfaceV1,
        request: <ExtSessionLockSurfaceV1 as Resource>::Request,
        data: &ExtLockSurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        state.lock.speaks = Some(resource.clone());
        Dispatch2::<ExtSessionLockSurfaceV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        state.lock.speaks = None;
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtSessionLockSurfaceV1,
        data: &ExtLockSurfaceUserData,
    ) {
        for face in state.lock.faces.iter().filter(|face| face.surface.alive()) {
            face.surface.with_pending_state(|_| ());
        }
        Dispatch2::<ExtSessionLockSurfaceV1, Server>::destroyed(
            data,
            state,
            client.clone(),
            resource,
        );
        state.emptied_faces_go();
        state.held.gone(&client, Kind::Device);
    }
}

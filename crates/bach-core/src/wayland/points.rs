use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak as Loose};

use rustix::event::{EventfdFlags, eventfd};
use smithay::reexports::wayland_protocols::wp::linux_drm_syncobj::v1::server::wp_linux_drm_syncobj_manager_v1::{
    self, WpLinuxDrmSyncobjManagerV1,
};
use smithay::reexports::wayland_protocols::wp::linux_drm_syncobj::v1::server::wp_linux_drm_syncobj_surface_v1::{
    self, Error, WpLinuxDrmSyncobjSurfaceV1,
};
use smithay::reexports::wayland_protocols::wp::linux_drm_syncobj::v1::server::wp_linux_drm_syncobj_timeline_v1::{
    self, WpLinuxDrmSyncobjTimelineV1,
};
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId};
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, Weak,
};
use smithay::wayland::compositor::{
    BufferAssignment, SurfaceAttributes, SurfaceData, with_states,
};
use smithay::wayland::dmabuf::get_dmabuf;

use super::Server;
use super::held::{Kind, Over};
use super::unfinished::Sign;

pub const VERSION: u32 = 1;
pub const GONE: io::ErrorKind = io::ErrorKind::NotConnected;
pub(super) const TRIES: u8 = 16;

pub trait Timelines {
    fn knows(&self, timeline: BorrowedFd<'_>) -> bool;

    fn tells(&self, timeline: BorrowedFd<'_>, point: u64, told: BorrowedFd<'_>) -> io::Result<()>;

    fn reaches(
        &self,
        timeline: BorrowedFd<'_>,
        point: u64,
        once: Option<BorrowedFd<'_>>,
    ) -> io::Result<()>;
}

#[derive(Debug)]
struct Line {
    file: OwnedFd,
    app: ClientId,
}

pub struct Timeline(Arc<Line>);

#[derive(Clone, Debug)]
pub struct Point {
    timeline: Arc<Line>,
    at: u64,
}

impl Point {
    fn on(timeline: &WpLinuxDrmSyncobjTimelineV1, (high, low): (u32, u32)) -> Option<Point> {
        let Timeline(timeline) = timeline.data::<Timeline>()?;
        Some(Point {
            timeline: Arc::clone(timeline),
            at: (u64::from(high) << 32) | u64::from(low),
        })
    }

    fn comes_after(&self, other: &Point) -> bool {
        !Arc::ptr_eq(&self.timeline, &other.timeline) || self.at > other.at
    }
}

#[derive(Clone, Debug, Default)]
struct Free(Arc<Mutex<HashMap<RawFd, Owed>>>);

#[derive(Debug)]
struct Owed {
    point: Point,
    failed: u8,
}

impl Free {
    fn points(&self) -> MutexGuard<'_, HashMap<RawFd, Owed>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn adds(&self, point: Point) {
        let mut points = self.points();
        let latest = points
            .entry(point.timeline.file.as_raw_fd())
            .or_insert_with(|| Owed {
                point: point.clone(),
                failed: 0,
            });
        latest.point.at = latest.point.at.max(point.at);
    }
}

#[derive(Debug)]
pub(super) struct Release {
    point: Point,
    free: Option<Free>,
}

impl Drop for Release {
    fn drop(&mut self) {
        if let Some(free) = &self.free {
            free.adds(self.point.clone());
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Pair {
    pub(super) acquire: Option<Point>,
    pub(super) release: Option<Release>,
}

#[derive(Default)]
struct Synced {
    by: Option<Weak<WpLinuxDrmSyncobjSurfaceV1>>,
    pair: Pair,
}

#[derive(Default)]
struct OfSurface(Mutex<Synced>);

impl OfSurface {
    fn now(&self) -> MutexGuard<'_, Synced> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn synced<T>(states: &SurfaceData, does: impl FnOnce(&mut Synced) -> T) -> Option<T> {
    let of = states.data_map.get::<OfSurface>()?;
    Some(does(&mut of.now()))
}

pub(super) fn lifted(states: &SurfaceData) -> Pair {
    synced(states, |synced| std::mem::take(&mut synced.pair)).unwrap_or_default()
}

pub(super) fn laid(states: &SurfaceData, pair: Pair) {
    synced(states, |synced| synced.pair = pair);
}

fn wrong(picture: Option<&WlBuffer>, pair: &Pair) -> Option<(Error, &'static str)> {
    Some(match (picture, &pair.acquire, &pair.release) {
        (None, None, None) => return None,
        (None, _, _) => (Error::NoBuffer, "a point needs a new picture"),
        (Some(picture), _, _) if get_dmabuf(picture).is_err() => (
            Error::UnsupportedBuffer,
            "only pictures of the graphics card have points",
        ),
        (_, None, _) => (
            Error::NoAcquirePoint,
            "nothing tells when the picture is finished",
        ),
        (_, _, None) => (
            Error::NoReleasePoint,
            "nothing tells when Bach has read the picture",
        ),
        (_, Some(acquire), Some(release)) if !release.point.comes_after(acquire) => (
            Error::ConflictingPoints,
            "the picture would be given back before it is finished",
        ),
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct Points {
    card: Option<Box<dyn Timelines>>,
    global: Option<GlobalId>,
    leaving: Vec<(ClientId, Loose<Line>)>,
    free: Free,
}

impl Points {
    pub(super) fn awaits(&self, point: Point) -> io::Result<Option<Sign>> {
        let told = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let asked = self.asks(&point, told.as_fd())?;
        Ok(Sign::of_a_point(told, point, asked))
    }

    fn asks(&self, point: &Point, told: BorrowedFd<'_>) -> io::Result<bool> {
        let card = self.card.as_ref().ok_or(io::ErrorKind::Unsupported)?;
        match card.tells(point.timeline.file.as_fd(), point.at, told) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == GONE => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(super) fn gone(&mut self) -> impl Iterator<Item = ClientId> {
        self.leaving
            .extract_if(.., |(_, timeline)| timeline.strong_count() == 0)
            .map(|(app, _)| app)
    }

    #[cfg(test)]
    pub(super) fn is_quiet(&self) -> bool {
        self.leaving.is_empty() && self.free.points().is_empty()
    }
}

impl Server {
    pub fn takes_points(&mut self, card: Option<Box<dyn Timelines>>) {
        if card.is_none() {
            if let Some(global) = self.points.global.take() {
                self.dma.retires(&self.handle, global);
            }
            return;
        }
        self.meets_card(card);
        if self.points.global.is_none() {
            self.points.global = Some(
                self.handle
                    .create_global::<Server, WpLinuxDrmSyncobjManagerV1, ()>(VERSION, ()),
            );
        }
    }

    pub fn meets_card(&mut self, card: Option<Box<dyn Timelines>>) {
        self.points.card = card;
        let mut let_go = HashSet::new();
        for (told, point, asked) in self.unfinished.unasked() {
            match self.points.asks(point, told.as_fd()) {
                Ok(now) => *asked = now,
                Err(_) => {
                    let_go.insert(point.timeline.app.clone());
                }
            }
        }
        for app in let_go {
            self.throws_out(&app, &Over::Untold);
        }
    }

    pub fn owes_points(&self) -> bool {
        !self.points.free.points().is_empty()
    }

    pub fn reaches_points(&mut self, once: Option<BorrowedFd<'_>>) {
        self.tries_points(|card, point| card.reaches(point.timeline.file.as_fd(), point.at, once));
    }

    pub fn misses_points(&mut self) {
        self.tries_points(|_, _| Err(io::ErrorKind::Other.into()));
    }

    fn tries_points(&mut self, tries: impl Fn(&dyn Timelines, &Point) -> io::Result<()>) {
        let card = self.points.card.as_deref();
        let mut let_go = HashSet::new();
        self.points.free.points().retain(|_, owed| {
            let app = &owed.point.timeline.app;
            let done = card.map_or_else(
                || Err(io::ErrorKind::InvalidInput.into()),
                |card| tries(card, &owed.point),
            );
            match done {
                Ok(()) => false,
                Err(error) if error.kind() == GONE => self.held.has(app),
                Err(error) => {
                    owed.failed += 1;
                    let again = error.kind() != io::ErrorKind::InvalidInput && owed.failed < TRIES;
                    if !again && self.held.has(app) {
                        let_go.insert(app.clone());
                    }
                    again
                }
            }
        });
        for app in let_go {
            self.throws_out(&app, &Over::Kept);
        }
    }

    pub(super) fn commits_points(&self, surface: &WlSurface) -> bool {
        with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            let picture = match &cached.pending().buffer {
                Some(BufferAssignment::NewBuffer(picture)) => Some(picture),
                _ => None,
            };
            let right = synced(states, |synced| {
                let Some(by) = synced.by.as_ref().and_then(|by| by.upgrade().ok()) else {
                    return true;
                };
                if let Some((error, why)) = wrong(picture, &synced.pair) {
                    by.post_error(error, why);
                    return false;
                }
                if let Some(release) = &mut synced.pair.release {
                    release.free = Some(self.points.free.clone());
                }
                true
            });
            right.unwrap_or(true)
        })
    }
}

impl GlobalDispatch<WpLinuxDrmSyncobjManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<WpLinuxDrmSyncobjManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }
}

impl Dispatch<WpLinuxDrmSyncobjManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WpLinuxDrmSyncobjManagerV1,
        request: wp_linux_drm_syncobj_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            wp_linux_drm_syncobj_manager_v1::Request::GetSurface { id, surface } => {
                with_states(&surface, |states| {
                    let of = states.data_map.get_or_insert_threadsafe(OfSurface::default);
                    let mut synced = of.now();
                    if synced.by.is_some() {
                        resource.post_error(
                            wp_linux_drm_syncobj_manager_v1::Error::SurfaceExists,
                            "the surface has a synchronization object already",
                        );
                        return;
                    }
                    let by = data_init.init(id, surface.downgrade());
                    synced.by = Some(by.downgrade());
                });
                state.made(client, Kind::View);
            }
            wp_linux_drm_syncobj_manager_v1::Request::ImportTimeline { id, fd } => {
                let card = state.points.card.as_ref();
                if card.is_some_and(|card| !card.knows(fd.as_fd())) {
                    resource.post_error(
                        wp_linux_drm_syncobj_manager_v1::Error::InvalidTimeline,
                        "the file is no timeline of a graphics card",
                    );
                    return;
                }
                let app = client.id();
                data_init.init(id, Timeline(Arc::new(Line { file: fd, app })));
                state.made(client, Kind::Timeline);
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WpLinuxDrmSyncobjManagerV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<WpLinuxDrmSyncobjTimelineV1, Timeline> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &WpLinuxDrmSyncobjTimelineV1,
        _request: wp_linux_drm_syncobj_timeline_v1::Request,
        _data: &Timeline,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WpLinuxDrmSyncobjTimelineV1,
        Timeline(timeline): &Timeline,
    ) {
        state
            .points
            .leaving
            .push((client, Arc::downgrade(timeline)));
    }
}

impl Dispatch<WpLinuxDrmSyncobjSurfaceV1, Weak<WlSurface>> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        resource: &WpLinuxDrmSyncobjSurfaceV1,
        request: wp_linux_drm_syncobj_surface_v1::Request,
        data: &Weak<WlSurface>,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let surface = data.upgrade();
        if let wp_linux_drm_syncobj_surface_v1::Request::Destroy = request {
            if let Ok(surface) = surface {
                with_states(&surface, |states| {
                    synced(states, |synced| *synced = Synced::default());
                });
            }
            return;
        }
        let Ok(surface) = surface else {
            resource.post_error(Error::NoSurface, "the surface of these points is gone");
            return;
        };
        with_states(&surface, |states| {
            synced(states, |synced| match request {
                wp_linux_drm_syncobj_surface_v1::Request::SetAcquirePoint {
                    timeline,
                    point_hi,
                    point_lo,
                } => synced.pair.acquire = Point::on(&timeline, (point_hi, point_lo)),
                wp_linux_drm_syncobj_surface_v1::Request::SetReleasePoint {
                    timeline,
                    point_hi,
                    point_lo,
                } => {
                    let point = Point::on(&timeline, (point_hi, point_lo));
                    synced.pair.release = point.map(|point| Release { point, free: None });
                }
                _ => {}
            });
        });
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WpLinuxDrmSyncobjSurfaceV1,
        _data: &Weak<WlSurface>,
    ) {
        state.held.gone(&client, Kind::View);
    }
}

use bach_model::{
    Drawn, Part, PlaceId, Placed, Point, PopupId, Rect, Size, Spot, Told, WINDOWS, WindowId,
    Windows,
};
use smithay::backend::renderer::buffer_dimensions;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_popup::XdgPopup;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_positioner;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_surface::{self, XdgSurface};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::{self, XdgToplevel};
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{DisplayHandle, Resource};
use smithay::utils::Serial;
use smithay::wayland::compositor::{Cacheable, with_states};
use smithay::wayland::shell::xdg::{
    Configure, PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface,
    XdgPopupSurfaceData, XdgShellHandler, XdgShellState, XdgShellSurfaceUserData,
    XdgToplevelSurfaceData,
};
use std::collections::{BTreeMap, BTreeSet};

use super::bare::DECORATED;
use super::fitted::fitted;
use super::held::Over;
use super::wm::{About, Ask};
use super::{SAID, Server};

pub const ASKS: usize = 8;
pub const REACH: u32 = 1 << 24;

#[derive(Clone, Copy, Debug, Default)]
struct Namings(u64);

impl Cacheable for Namings {
    fn commit(&mut self, _display: &DisplayHandle) -> Namings {
        *self
    }

    fn merge_into(self, into: &mut Namings, _display: &DisplayHandle) {
        *into = self;
    }
}

pub(super) struct Top {
    pub(super) id: WindowId,
    pub(super) surface: ToplevelSurface,
    pub(super) owes: bool,
    told: Option<Size>,
    active: bool,
    settled: Option<u64>,
    pub(super) frame: Option<Area>,
}

impl Top {
    pub(super) fn app_id(&self) -> Option<String> {
        with_states(self.surface.wl_surface(), |states| {
            let role = states.data_map.get::<XdgToplevelSurfaceData>();
            let role = role.and_then(|role| role.lock().ok());
            role.and_then(|role| role.app_id.clone())
        })
    }
}

pub(super) struct Pop {
    pub(super) id: PopupId,
    pub(super) surface: PopupSurface,
    token: Option<u32>,
}

struct Loose {
    surface: PopupSurface,
    positioner: PositionerState,
    token: Option<u32>,
}

pub(super) struct Shell {
    xdg: XdgShellState,
    pub(super) windows: Windows,
    pub(super) tops: Vec<Top>,
    pub(super) pops: Vec<Pop>,
    loose: Vec<Loose>,
    lit: Vec<Spot>,
    pub(super) dark: Vec<PlaceId>,
    next: u64,
}

impl Shell {
    pub(super) fn new(handle: &DisplayHandle) -> Shell {
        Shell {
            xdg: XdgShellState::new::<Server>(handle),
            windows: Windows::new(),
            tops: Vec::new(),
            pops: Vec::new(),
            loose: Vec::new(),
            lit: Vec::new(),
            dark: Vec::new(),
            next: 1,
        }
    }

    pub(super) fn top(&self, surface: &WlSurface) -> Option<&Top> {
        self.tops
            .iter()
            .find(|top| top.surface.wl_surface() == surface)
    }

    fn pop(&self, surface: &WlSurface) -> Option<&Pop> {
        self.pops
            .iter()
            .find(|pop| pop.surface.wl_surface() == surface)
    }

    fn part(&self, surface: &WlSurface) -> Option<Part> {
        let top = self.top(surface).map(|top| Part::Window(top.id));
        top.or_else(|| self.pop(surface).map(|pop| Part::Popup(pop.id)))
    }

    pub(super) fn next(&mut self) -> u64 {
        let next = self.next;
        self.next = self.next.saturating_add(1);
        next
    }
}

pub(super) fn wide(size: Size) -> smithay::utils::Size<i32, smithay::utils::Logical> {
    let fits = |length: u32| i32::try_from(length).unwrap_or(i32::MAX);
    (fits(size.width), fits(size.height)).into()
}

type Area = smithay::utils::Rectangle<i32, smithay::utils::Logical>;

fn area(rect: Rect) -> Area {
    Area::new((rect.at.x, rect.at.y).into(), wide(rect.size))
}

pub(super) fn within_reach(request: &xdg_positioner::Request) -> bool {
    let numbers = match *request {
        xdg_positioner::Request::SetSize { width, height } => [width, height, 0, 0],
        xdg_positioner::Request::SetAnchorRect {
            x,
            y,
            width,
            height,
        } => [x, y, width, height],
        xdg_positioner::Request::SetOffset { x, y } => [x, y, 0, 0],
        xdg_positioner::Request::SetParentSize {
            parent_width,
            parent_height,
        } => [parent_width, parent_height, 0, 0],
        _ => [0; 4],
    };
    numbers.iter().all(|number| number.unsigned_abs() <= REACH)
}

fn placed(positioner: PositionerState, room: Rect) -> Option<(Area, Rect)> {
    let near = [room.at.x, room.at.y]
        .iter()
        .all(|number| number.unsigned_abs() <= REACH);
    if !near || room.size.width > REACH || room.size.height > REACH {
        return None;
    }
    let area = positioner.get_unconstrained_geometry(area(room));
    let rect = Rect {
        at: Point {
            x: area.loc.x,
            y: area.loc.y,
        },
        size: bound(area.size),
    };
    Some((area, rect))
}

pub(super) fn bound(size: smithay::utils::Size<i32, smithay::utils::Logical>) -> Size {
    let fits = |length: i32| u32::try_from(length).unwrap_or(0);
    Size {
        width: fits(size.w),
        height: fits(size.h),
    }
}

pub(super) fn waiting(surface: &WlSurface) -> usize {
    with_states(surface, |states| {
        let top = states.data_map.get::<XdgToplevelSurfaceData>();
        let top = top.and_then(|role| role.lock().ok());
        let top = top.map(|role| role.pending_configures().len());
        let pop = states.data_map.get::<XdgPopupSurfaceData>();
        let pop = pop.and_then(|role| role.lock().ok());
        let pop = pop.map(|role| role.pending_configures().len());
        top.or(pop).unwrap_or(0)
    })
}

impl Server {
    #[cfg(test)]
    pub fn windows(&self) -> &Windows {
        &self.shell.windows
    }

    pub fn shows_unseen(&self) -> bool {
        self.shell.windows.shows_unseen() || self.motions.shows_unseen()
    }

    pub fn screens(&mut self, lit: &[Spot]) {
        self.stand_on(lit);
        self.captures_follow();
        self.tell_where();
    }

    pub(super) fn keeps_dark(&mut self, places: &[PlaceId]) {
        self.shell.windows.dark(places);
        self.shell.dark = places.to_vec();
    }

    pub(super) fn is_dark(&self, place: PlaceId) -> bool {
        self.shell.dark.contains(&place)
    }

    pub(super) fn stand_on(&mut self, lit: &[Spot]) {
        let rooms = self.rooms();
        let gone = self.lost_panels();
        let another = self.wm_stands_on(lit);
        let told = self.shell.windows.screens_without(lit, &gone);
        self.shell.lit = self.shell.windows.lit().to_vec();
        self.wm_hears_free();
        let moved = self.moved(rooms);
        self.heeds_also(told, moved);
        if another {
            self.begins_along();
        }
        self.aim();
        self.wm_settles();
    }

    pub(super) fn brings_up(&mut self, id: WindowId) {
        let rooms = self.rooms();
        if !self.shell.windows.bring_up(id) {
            return;
        }
        let moved = self.moved(rooms);
        self.heeds_also(Told::default(), moved);
        self.checks();
    }

    pub(super) fn brings_up_next(&mut self) {
        let rooms = self.rooms();
        if self.shell.windows.next_up().is_none() {
            return;
        }
        let moved = self.moved(rooms);
        self.heeds_also(Told::default(), moved);
        self.checks();
    }

    pub(super) fn seen(&self, surface: &WlSurface, shown: &[Spot]) -> bool {
        let Some(part) = self.shell.part(surface) else {
            return self.panel_seen(surface, shown);
        };
        self.shell
            .windows
            .drawn()
            .iter()
            .any(|drawn| drawn.part == part && is_in_sight(drawn, shown))
    }

    pub(super) fn windows_in_sight(&self, shown: &[Spot]) -> BTreeSet<WindowId> {
        let drawn = self.shell.windows.drawn().into_iter();
        let in_sight = drawn.filter(|drawn| is_in_sight(drawn, shown));
        let windows = in_sight.filter_map(|drawn| match drawn.part {
            Part::Window(id) => Some(id),
            _ => None,
        });
        windows.collect()
    }

    pub(super) fn app_of(&self, surface: &WlSurface) -> Option<String> {
        self.shell.top(surface)?.app_id()
    }

    pub(super) fn sends_onward(&mut self, id: WindowId) {
        let rooms = self.rooms();
        let Ok(told) = self.shell.windows.onward(id) else {
            return;
        };
        let moved = self.moved(rooms);
        self.heeds_also(told, moved);
        self.checks();
    }

    pub(super) fn asks_to_close(&self, id: WindowId) {
        if let Some(top) = self.shell.tops.iter().find(|top| top.id == id) {
            top.surface.send_close();
        }
    }

    pub(super) fn surface_of(&self, id: WindowId) -> Option<WlSurface> {
        let top = self.shell.tops.iter().find(|top| top.id == id)?;
        Some(top.surface.wl_surface().clone())
    }

    fn rooms(&self) -> Vec<(WindowId, Option<Size>)> {
        self.shell
            .tops
            .iter()
            .map(|top| (top.id, self.shell.windows.room(top.id)))
            .collect()
    }

    fn moved(&self, rooms: Vec<(WindowId, Option<Size>)>) -> Vec<WindowId> {
        rooms
            .into_iter()
            .filter(|(id, room)| self.shell.windows.room(*id) != *room)
            .map(|(id, _)| id)
            .collect()
    }

    pub(super) fn root(&self, part: Part) -> Option<(WlSurface, Area)> {
        match part {
            Part::Window(id) => {
                let top = self.shell.tops.iter().find(|top| top.id == id)?;
                let surface = top.surface.wl_surface().clone();
                Some((surface, top.frame.unwrap_or_default()))
            }
            Part::Popup(id) => {
                let pop = self.shell.pops.iter().find(|pop| pop.id == id)?;
                let surface = pop.surface.wl_surface().clone();
                let stated = with_states(&surface, |states| {
                    let mut cached = states.cached_state.get::<SurfaceCachedState>();
                    cached.current().geometry
                });
                Some((surface, stated.unwrap_or_default()))
            }
            Part::Panel(id) => Some((self.panel_surface(id)?, Area::default())),
        }
    }

    pub(super) fn pictured(&self, surface: &WlSurface, frame: Option<Area>) -> Option<Size> {
        let whole = self.whole(surface)?;
        Some(bound(frame.unwrap_or(whole).size))
    }

    pub(super) fn whole(&self, surface: &WlSurface) -> Option<Area> {
        let buffer = self.shown.on(&surface.id())?;
        let size = buffer_dimensions(buffer)?;
        let fitted = with_states(surface, |states| fitted(states, size));
        Some(Area::from_size(fitted.size))
    }

    fn framing(&mut self, surface: &WlSurface, whole: Area) -> Option<Area> {
        let (stated, namings) = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let stated = cached.current().geometry;
            drop(cached);
            let mut namings = states.cached_state.get::<Namings>();
            (stated, namings.current().0)
        });
        let mut tops = self.shell.tops.iter_mut();
        let top = tops.find(|top| top.surface.wl_surface() == surface)?;
        if top.settled != Some(namings) {
            top.frame = stated.and_then(|stated| stated.intersection(whole));
            top.settled = (top.frame == stated).then_some(namings);
        }
        top.frame
    }

    pub(super) fn framed(&self, xdg: &XdgSurface) {
        let named = |top: &&Top| {
            let role = top.surface.xdg_toplevel();
            let data = role.data::<XdgShellSurfaceUserData>();
            data.is_some_and(|data| data.xdg_surface() == xdg)
        };
        if let Some(top) = self.shell.tops.iter().find(named) {
            with_states(top.surface.wl_surface(), |states| {
                let mut namings = states.cached_state.get::<Namings>();
                let namings = namings.pending();
                namings.0 = namings.0.wrapping_add(1);
            });
        }
    }

    fn links(&self) {
        let surfaces: BTreeMap<WindowId, &WlSurface> = self
            .shell
            .tops
            .iter()
            .map(|top| (top.id, top.surface.wl_surface()))
            .collect();
        for window in self.shell.windows.stack() {
            let Some(surface) = surfaces.get(&window.id) else {
                continue;
            };
            let parent = window.parent.and_then(|parent| surfaces.get(&parent));
            let parent = parent.map(|parent| (*parent).clone());
            with_states(surface, |states| {
                let role = states.data_map.get::<XdgToplevelSurfaceData>();
                if let Some(mut role) = role.and_then(|role| role.lock().ok()) {
                    role.parent = parent;
                }
            });
        }
    }

    pub(super) fn window_committed(&mut self, surface: &WlSurface, painted: bool) {
        if let Some(pop) = self
            .shell
            .pops
            .iter_mut()
            .find(|pop| pop.surface.wl_surface() == surface)
        {
            let role = pop.surface.clone();
            if role.get_parent_surface().is_none() {
                self.popup_ends(&role);
            } else if !role.is_initial_configure_sent() {
                match pop.token.take() {
                    Some(token) => {
                        role.send_repositioned(token);
                    }
                    None => {
                        let _ = role.send_configure();
                    }
                }
            }
            return;
        }
        let Some(top) = self.shell.top(surface) else {
            return;
        };
        let (id, role) = (top.id, top.surface.clone());
        let before = self.shell.windows.get(id).and_then(|window| window.size);
        let Some(whole) = self.whole(surface) else {
            if before.is_some() {
                let told = self.shell.windows.sized(id, None);
                self.heeds(told.unwrap_or_default());
                with_states(surface, |states| {
                    let mut cached = states.cached_state.get::<SurfaceCachedState>();
                    let free = |wishes: &mut SurfaceCachedState| {
                        wishes.min_size = Default::default();
                        wishes.max_size = Default::default();
                    };
                    free(cached.pending());
                });
                self.links();
            } else if !role.is_initial_configure_sent() {
                self.first(id);
            }
            self.checks();
            if before.is_some() {
                self.wm_learns_all();
            } else {
                self.wm_learns(id);
            }
            return;
        };
        let frame = self.framing(surface, whole);
        let size = bound(frame.unwrap_or(whole).size);
        let (least, most) = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let current = cached.current();
            (bound(current.min_size), bound(current.max_size))
        });
        let mut all = Told::default();
        let mut heard = |told: Result<Told, bach_model::Refused>| {
            let told = told.unwrap_or_default();
            all.asks.extend(told.asks);
            all.dismissed.extend(told.dismissed);
        };
        heard(self.shell.windows.sized(id, Some(size)));
        heard(self.shell.windows.bounds(id, least, most));
        self.heeds(all);
        self.checks();
        self.wm_learns(id);
        self.wm_window_drew(id, size, painted);
    }

    pub(super) fn reparented(&mut self, role: &XdgToplevel) {
        let top = self.shell.tops.iter();
        let Some(top) = top
            .into_iter()
            .find(|top| top.surface.xdg_toplevel() == role)
        else {
            return;
        };
        let (id, parent) = (top.id, top.surface.parent());
        let above = parent.and_then(|parent| self.shell.top(&parent));
        let _ = self.shell.windows.parent(id, above.map(|top| top.id));
        self.links();
        self.checks();
        self.wm_learns(id);
    }

    pub(super) fn renamed(&mut self, role: &XdgToplevel) {
        let top = self.shell.tops.iter();
        let id = top
            .into_iter()
            .find(|top| top.surface.xdg_toplevel() == role)
            .map(|top| top.id);
        if let Some(id) = id {
            self.list_renames(id);
            self.wm_learns(id);
        }
    }

    fn wm_learns(&mut self, id: WindowId) {
        let mut tops = self.shell.tops.iter();
        let begun = tops.any(|top| top.id == id && top.surface.is_initial_configure_sent());
        let Some(about) = self.about(id) else {
            return;
        };
        if begun {
            self.wm_window_opened(id, about);
        } else {
            self.wm_window_about(id, about);
        }
    }

    pub(super) fn about(&self, id: WindowId) -> Option<About> {
        let top = self.shell.tops.iter().find(|top| top.id == id)?;
        let (app_id, title, least, most) = with_states(top.surface.wl_surface(), |states| {
            let role = states.data_map.get::<XdgToplevelSurfaceData>();
            let role = role.and_then(|role| role.lock().ok());
            let names = role.map(|role| (role.app_id.clone(), role.title.clone()));
            let (app_id, title) = names.unwrap_or_default();
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let current = cached.current();
            (
                app_id,
                title,
                bound(current.min_size),
                bound(current.max_size),
            )
        });
        let parent = self.shell.windows.get(id).and_then(|window| window.parent);
        Some(About {
            app_id,
            title,
            parent,
            least,
            most,
        })
    }

    pub(super) fn opened_by_x11(&self, id: WindowId) -> bool {
        let top = self.shell.tops.iter().find(|top| top.id == id);
        let client = top.and_then(|top| top.surface.wl_surface().client());
        client.is_some_and(|client| super::from_x11(&client))
    }

    pub(super) fn opened_by_process(&self, id: WindowId) -> Option<u32> {
        let top = self.shell.tops.iter().find(|top| top.id == id)?;
        let client = top.surface.wl_surface().client()?;
        let told = client.get_credentials(&self.handle).ok()?;
        u32::try_from(told.pid).ok().filter(|process| *process > 0)
    }

    pub(super) fn wm_tells_app(&mut self, id: WindowId) {
        self.tells(id);
    }

    pub(super) fn windows_follow(
        &mut self,
        change: impl FnOnce(&mut Windows) -> Told,
        also: Vec<WindowId>,
    ) {
        let rooms = self.rooms();
        let told = change(&mut self.shell.windows);
        let mut moved = self.moved(rooms);
        moved.extend(also);
        self.heeds_also(told, moved);
        self.checks();
        self.offers_blur();
    }

    pub(super) fn window_gone(&mut self, surface: &WlSurface) {
        let Some(id) = self.shell.top(surface).map(|top| top.id) else {
            return;
        };
        self.shell.tops.retain(|top| top.id != id);
        let told = self.shell.windows.close(id);
        self.heeds(told.unwrap_or_default());
        self.links();
        self.checks();
        self.wm_window_closed(id);
        self.wm_learns_all();
    }

    fn wm_learns_all(&mut self) {
        let all: Vec<WindowId> = self.shell.tops.iter().map(|top| top.id).collect();
        for id in all {
            self.wm_learns(id);
        }
    }

    pub(super) fn popup_gone(&mut self, surface: &WlSurface) {
        let loose = &mut self.shell.loose;
        loose.retain(|waits| waits.surface.wl_surface() != surface);
        let Some(id) = self.shell.pop(surface).map(|pop| pop.id) else {
            return;
        };
        self.shell.pops.retain(|pop| pop.id != id);
        if let Ok(gone) = self.shell.windows.closed(id) {
            self.dismisses(&gone);
        }
        self.checks();
    }

    pub(super) fn menus_end(&mut self, menus: &[PopupId]) {
        for menu in menus {
            if let Ok(mut gone) = self.shell.windows.closed(*menu) {
                gone.push(*menu);
                self.dismisses(&gone);
            }
        }
        self.checks();
    }

    fn dismisses(&mut self, gone: &[PopupId]) {
        for pop in self.shell.pops.iter().rev() {
            if gone.contains(&pop.id) {
                pop.surface.send_popup_done();
            }
        }
        let gone = self.shell.pops.extract_if(.., |pop| gone.contains(&pop.id));
        for pop in gone.collect::<Vec<Pop>>() {
            self.feedbacks_outdated(pop.surface.wl_surface());
        }
    }

    fn heeds(&mut self, told: Told) {
        self.heeds_also(told, Vec::new());
    }

    fn heeds_also(&mut self, told: Told, mut asked: Vec<WindowId>) {
        self.dismisses(&told.dismissed);
        asked.extend(told.asks.iter().map(|ask| ask.window));
        asked.sort();
        asked.dedup();
        for id in asked {
            self.tells(id);
        }
    }

    fn first(&mut self, id: WindowId) {
        self.answers(id, true);
    }

    pub(super) fn tells_of(&mut self, role: &XdgToplevel) {
        let tops = self.shell.tops.iter();
        let id = tops
            .into_iter()
            .find(|top| top.surface.xdg_toplevel() == role)
            .map(|top| top.id);
        if let Some(id) = id {
            self.tells(id);
        }
    }

    fn tells(&mut self, id: WindowId) {
        self.answers(id, false);
    }

    fn answers(&mut self, id: WindowId, first: bool) {
        let room = self.shell.windows.room(id);
        let mut asked = self.shell.windows.get(id).and_then(|window| window.asked);
        let mut placed = Placed::default();
        if self.wm.in_control() {
            placed = self.wm.placed(id).unwrap_or_default();
            asked = placed.size;
        }
        let active = self.active(id);
        let Some(top) = self.shell.tops.iter_mut().find(|top| top.id == id) else {
            return;
        };
        if !first && !top.surface.is_initial_configure_sent() {
            return;
        }
        if !first && waiting(top.surface.wl_surface()) >= ASKS {
            top.owes = true;
            return;
        }
        top.owes = false;
        top.surface.with_pending_state(|state| {
            state.size = asked.map(wide);
            state.bounds = room.map(wide);
            state.decoration_mode = Some(DECORATED);
            for (on, one) in [
                (placed.fullscreen, xdg_toplevel::State::Fullscreen),
                (placed.maximized, xdg_toplevel::State::Maximized),
                (placed.resizing, xdg_toplevel::State::Resizing),
                (active, xdg_toplevel::State::Activated),
                (placed.tiled.left, xdg_toplevel::State::TiledLeft),
                (placed.tiled.right, xdg_toplevel::State::TiledRight),
                (placed.tiled.top, xdg_toplevel::State::TiledTop),
                (placed.tiled.bottom, xdg_toplevel::State::TiledBottom),
            ] {
                if on {
                    state.states.set(one);
                } else {
                    state.states.unset(one);
                }
            }
        });
        let serial = top.surface.send_configure();
        top.told = room;
        top.active = active;
        if self.wm.in_control() {
            self.wm.told_app(id, placed.told());
        }
        self.motions.told(id, serial.into());
        if let Some(awaited) = self.wm.awaiting.get_mut(&id)
            && awaited.is_none()
        {
            *awaited = Some(serial);
        }
    }

    pub(super) fn rooms_follow(&mut self) {
        let stale: Vec<WindowId> = self
            .shell
            .tops
            .iter()
            .filter(|top| {
                top.surface.is_initial_configure_sent()
                    && !top.owes
                    && (self.shell.windows.room(top.id) != top.told
                        || self.active(top.id) != top.active)
            })
            .map(|top| top.id)
            .collect();
        for id in stale {
            self.tells(id);
        }
    }

    fn checks(&mut self) {
        self.heals();
        self.wm_bars_follow();
        self.list_follows();
        self.captures_follow();
    }

    fn heals(&mut self) {
        let Some(flaw) = self.shell.windows.broken() else {
            return;
        };
        if self.said.len() < SAID {
            self.said.push(format!(
                "Bach found a fault of its own in where the windows stand ({flaw:?}) and places them anew"
            ));
        }
        self.rebuilds();
    }

    pub(super) fn rebuilds(&mut self) {
        let all: Vec<PopupId> = self.shell.pops.iter().map(|pop| pop.id).collect();
        self.dismisses(&all);
        let mut windows = Windows::new();
        windows.screens(&self.shell.lit);
        windows.dark(&self.shell.dark);
        let old = std::mem::replace(&mut self.shell.windows, windows);
        self.panels_open_again(&old);
        let tops: Vec<(WindowId, WlSurface, Option<WindowId>, Option<Area>)> = self
            .shell
            .tops
            .iter()
            .map(|top| {
                let parent = old.get(top.id).and_then(|window| window.parent);
                (top.id, top.surface.wl_surface().clone(), parent, top.frame)
            })
            .collect();
        for (id, _, _, _) in &tops {
            let _ = self.shell.windows.open(*id);
            if old.unseen(*id) {
                self.shell.windows.hide_from_capture(*id);
            }
        }
        let mut all = Told::default();
        for (id, surface, _, frame) in &tops {
            let Some(size) = self.pictured(surface, *frame) else {
                continue;
            };
            let (least, most) = with_states(surface, |states| {
                let mut cached = states.cached_state.get::<SurfaceCachedState>();
                let current = cached.current();
                (bound(current.min_size), bound(current.max_size))
            });
            let sized = self.shell.windows.sized(*id, Some(size));
            let bounded = self.shell.windows.bounds(*id, least, most);
            for told in [sized, bounded].into_iter().flatten() {
                all.asks.extend(told.asks);
            }
        }
        for (id, _, parent, _) in &tops {
            if parent.is_some() {
                let _ = self.shell.windows.parent(*id, *parent);
            }
        }
        self.links();
        if self.wm.in_control() {
            let laid = self.wm.shown();
            let told = self.shell.windows.lay(laid);
            self.heeds(told);
            self.rooms_follow();
        } else {
            self.heeds(all);
        }
    }
}

impl Server {
    fn asked_to_drag(&mut self, surface: &ToplevelSurface, serial: Serial, edges: Option<u32>) {
        let Some(id) = self.shell.top(surface.wl_surface()).map(|top| top.id) else {
            return;
        };
        let Some(client) = surface.wl_surface().client() else {
            return;
        };
        self.wm_asked_to_drag(id, &client, serial, edges);
    }
}

fn refuses_a_second(role: Option<&XdgShellSurfaceUserData>) {
    if let Some(role) = role {
        role.xdg_surface().post_error(
            xdg_surface::Error::AlreadyConstructed,
            "the surface already has a window or a popup",
        );
    }
}

impl XdgShellHandler for Server {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell.xdg
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let on = surface.wl_surface();
        let tops = self.shell.xdg.toplevel_surfaces().iter();
        if tops.filter(|top| top.wl_surface() == on).count() > 1 {
            refuses_a_second(surface.xdg_toplevel().data());
            return;
        }
        let id = WindowId(self.shell.next());
        if self.shell.windows.open(id).is_err() {
            if let Some(client) = surface.wl_surface().client() {
                self.refuse(&client, Over::AllWindows(WINDOWS));
            }
            return;
        }
        self.shell.tops.push(Top {
            id,
            surface,
            owes: false,
            told: None,
            active: false,
            settled: None,
            frame: None,
        });
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        let on = surface.wl_surface();
        let popups = self.shell.xdg.popup_surfaces().iter();
        if popups.filter(|popup| popup.wl_surface() == on).count() > 1 {
            refuses_a_second(surface.xdg_popup().data());
            return;
        }
        if !surface.alive() {
            surface.send_popup_done();
            return;
        }
        let Some(above) = surface.get_parent_surface() else {
            self.shell.loose.push(Loose {
                surface,
                positioner,
                token: None,
            });
            return;
        };
        let above = self.shell.part(&above);
        self.pops_up(surface, positioner, None, above);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: WlSeat, serial: Serial) {
        self.asked_to_drag(&surface, serial, None);
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        self.asked_to_drag(&surface, serial, Some(u32::from(edges)));
    }

    fn grab(&mut self, surface: PopupSurface, _seat: WlSeat, serial: Serial) {
        let Some(id) = self.shell.pop(surface.wl_surface()).map(|pop| pop.id) else {
            return;
        };
        let client = surface.wl_surface().client().map(|client| client.id());
        if !self.menu(id, client, serial) {
            self.popup_ends(&surface);
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        let mut loose = self.shell.loose.iter_mut();
        if let Some(waits) = loose.find(|waits| waits.surface.xdg_popup() == surface.xdg_popup()) {
            waits.positioner = positioner;
            waits.token = Some(token);
            return;
        }
        let Some(id) = self.shell.pop(surface.wl_surface()).map(|pop| pop.id) else {
            return;
        };
        let popups = self.shell.windows.popups().iter();
        let above = popups
            .clone()
            .find(|popup| popup.id == id)
            .map(|popup| popup.above);
        let room = above.and_then(|above| self.shell.windows.within(above));
        let full = waiting(surface.wl_surface()) >= ASKS;
        let Some(room) = room.filter(|_| !full) else {
            self.popup_ends(&surface);
            return;
        };
        let placement = placed(positioner, room);
        let moved = placement.filter(|(_, rect)| self.shell.windows.moved(id, *rect).is_ok());
        let Some((area, _)) = moved else {
            self.popup_ends(&surface);
            return;
        };
        surface.with_pending_state(|state| {
            state.geometry = area;
            state.positioner = positioner;
        });
        if surface.is_initial_configure_sent() {
            surface.send_repositioned(token);
        } else if let Some(pop) = self.shell.pops.iter_mut().find(|pop| pop.id == id) {
            pop.token = Some(token);
        }
        self.checks();
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        self.popup_gone(surface.wl_surface());
        self.loses_its_role(surface.wl_surface());
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.answers_a_wish(&surface, Ask::Maximize);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.answers_a_wish(&surface, Ask::Unmaximize);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.answers_a_wish(&surface, Ask::ExitFullscreen);
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
        self.answers_a_wish(&surface, Ask::Fullscreen);
    }

    fn ack_configure(&mut self, surface: WlSurface, _configure: Configure) {
        let owed = self.shell.top(&surface).filter(|top| top.owes);
        if let Some(id) = owed.map(|top| top.id) {
            self.tells(id);
        }
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.window_gone(surface.wl_surface());
        self.loses_its_role(surface.wl_surface());
    }
}

impl Server {
    pub(super) fn handed(&mut self, surface: PopupSurface, above: Option<Part>) {
        let mut loose = self.shell.loose.iter();
        let Some(at) = loose.position(|waits| waits.surface.xdg_popup() == surface.xdg_popup())
        else {
            match self.shell.pop(surface.wl_surface()) {
                Some(_) => self.popup_ends(&surface),
                None => surface.send_popup_done(),
            }
            return;
        };
        let waits = self.shell.loose.swap_remove(at);
        self.pops_up(surface, waits.positioner, waits.token, above);
    }

    fn pops_up(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: Option<u32>,
        above: Option<Part>,
    ) {
        let id = PopupId(self.shell.next());
        let room = above.and_then(|above| Some((above, self.shell.windows.within(above)?)));
        let Some((above, room)) = room else {
            surface.send_popup_done();
            return;
        };
        let Some((area, rect)) = placed(positioner, room) else {
            surface.send_popup_done();
            return;
        };
        if self.shell.windows.pop(id, above, rect).is_err() {
            surface.send_popup_done();
            return;
        }
        surface.with_pending_state(|state| {
            state.geometry = area;
            state.positioner = positioner;
        });
        self.shell.pops.push(Pop { id, surface, token });
        self.checks();
    }

    pub(super) fn has_a_parent(&self, popup: &XdgPopup) -> bool {
        let popups = self.shell.xdg.popup_surfaces().iter();
        popups
            .filter(|known| known.xdg_popup() == popup)
            .any(|known| known.get_parent_surface().is_some())
    }

    fn popup_ends(&mut self, surface: &PopupSurface) {
        let Some(id) = self.shell.pop(surface.wl_surface()).map(|pop| pop.id) else {
            return;
        };
        let mut gone = self.shell.windows.closed(id).unwrap_or_default();
        gone.push(id);
        self.dismisses(&gone);
        self.checks();
    }

    fn answers_a_wish(&mut self, surface: &ToplevelSurface, ask: Ask) {
        if let Some(id) = self.shell.top(surface.wl_surface()).map(|top| top.id) {
            self.tells(id);
            self.wm_window_asks(id, ask);
        }
    }
}

fn is_in_sight(drawn: &Drawn, shown: &[Spot]) -> bool {
    let mut shown = shown.iter().filter(|spot| drawn.may_be_on(spot.place));
    shown.any(|spot| meets(drawn.at, drawn.size, spot))
}

fn meets(at: Point, size: Size, spot: &Spot) -> bool {
    let (left, top) = (i64::from(at.x), i64::from(at.y));
    let (right, bottom) = (
        left.saturating_add(i64::from(size.width)),
        top.saturating_add(i64::from(size.height)),
    );
    let (x, y) = (i64::from(spot.at.x), i64::from(spot.at.y));
    let (far_x, far_y) = (
        x.saturating_add(i64::from(spot.size.width)),
        y.saturating_add(i64::from(spot.size.height)),
    );
    left < far_x && x < right && top < far_y && y < bottom
}

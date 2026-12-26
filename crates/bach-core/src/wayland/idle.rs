use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use smithay::reexports::wayland_protocols::ext::idle_notify::v1::server::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use smithay::reexports::wayland_protocols::ext::idle_notify::v1::server::ext_idle_notifier_v1::{
    self, ExtIdleNotifierV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, Weak,
};
use smithay::wayland::compositor::get_parent;
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};

use bach_model::Spot;

use crate::control::{Holder, Holding, Why};
use crate::listener::ASKS;

use super::held::Kind;
use super::{Guest, Server};

pub const NOTIFIER_VERSION: u32 = 2;

pub(super) struct Watch {
    notification: ExtIdleNotificationV1,
    after: Duration,
    input_only: bool,
    made: Instant,
    idled: bool,
}

pub(super) struct Idle {
    watches: Vec<Watch>,
    holds: Vec<Weak<WlSurface>>,
    over_the_bus: BTreeMap<u32, Holder>,
    used: Instant,
    held: Option<Instant>,
    holding: bool,
    by: BTreeSet<Holder>,
}

impl Idle {
    pub(super) fn new(now: Instant) -> Idle {
        Idle {
            watches: Vec::new(),
            holds: Vec::new(),
            over_the_bus: BTreeMap::new(),
            used: now,
            held: None,
            holding: false,
            by: BTreeSet::new(),
        }
    }
}

pub struct Notified;

pub(super) fn holder(client: Option<&Client>, app: Option<String>, why: Why) -> Holder {
    let guest = client.and_then(|client| client.get_data::<Guest>());
    let program = guest.and_then(|guest| guest.leaves.program());
    let (process, name) = program.unzip();
    let app = app.filter(|app| !app.trim().is_empty());
    Holder {
        name: app.or_else(|| name.flatten().map(str::to_string)),
        program: None,
        process,
        why,
    }
}

struct Pane {
    app: Option<String>,
    of: Holder,
    in_sight: bool,
}

impl Pane {
    fn is_of(&self, who: &Holder) -> bool {
        self.of.process.is_some() && self.of.process == who.process
    }

    fn is_named_by(&self, who: &Holder) -> bool {
        self.app.is_some() && self.app == who.name
    }
}

fn judged(who: &Holder, panes: &[Pane], lit: bool) -> Option<(Holder, bool)> {
    let own: Vec<&Pane> = panes.iter().filter(|pane| pane.is_of(who)).collect();
    let named: Vec<&Pane> = panes.iter().filter(|pane| pane.is_named_by(who)).collect();
    let passed_on = !named.is_empty() && !named.iter().any(|pane| pane.is_of(who));
    let windows = if passed_on { named } else { own };
    let in_sight = windows.iter().find(|pane| pane.in_sight);
    let Some(window) = in_sight.or(windows.first()) else {
        return lit.then(|| (who.clone(), true));
    };
    let asker = if passed_on { who } else { &window.of };
    Some((asker.clone(), window.in_sight))
}

impl Server {
    pub fn offers_idle(&mut self) {
        IdleInhibitManagerState::new::<Server>(&self.handle);
        self.handle
            .create_global::<Server, ExtIdleNotifierV1, ()>(NOTIFIER_VERSION, ());
    }

    pub fn stirred(&mut self, now: Instant) {
        self.idle.used = now;
        self.idle.by.clear();
        for watch in &mut self.idle.watches {
            if watch.idled {
                watch.idled = false;
                watch.notification.resumed();
            }
        }
    }

    pub fn asked_over_the_bus(&mut self, number: u32, who: Holder) {
        let asks = &mut self.idle.over_the_bus;
        if asks.len() < ASKS || asks.contains_key(&number) {
            asks.insert(number, who);
        }
    }

    pub fn asks_no_more(&mut self, number: u32) {
        self.idle.over_the_bus.remove(&number);
    }

    pub fn forgets_the_bus(&mut self) {
        self.idle.over_the_bus.clear();
    }

    fn asks(&self, surface: WlSurface, shown: &[Spot]) -> (Holder, bool) {
        let mut root = surface;
        let mut drawn = self.shown.on(&root.id()).is_some();
        while let Some(parent) = get_parent(&root) {
            root = parent;
            drawn &= self.shown.on(&root.id()).is_some();
        }
        let app = self.app_of(&root);
        let who = holder(root.client().as_ref(), app, Why::Asks);
        (who, drawn && self.seen(&root, shown))
    }

    fn windows_with_a_picture(&self, shown: &[Spot]) -> Vec<Pane> {
        let in_sight = self.windows_in_sight(shown);
        let tops = self.shell.tops.iter();
        let tops = tops.map(|top| (top, top.surface.wl_surface()));
        let drawn = tops.filter(|(_, surface)| self.shown.on(&surface.id()).is_some());
        drawn
            .map(|(top, surface)| {
                let app = top.app_id();
                Pane {
                    app: app.clone(),
                    of: holder(surface.client().as_ref(), app, Why::Asks),
                    in_sight: in_sight.contains(&top.id),
                }
            })
            .collect()
    }

    fn askers(&self, shown: &[Spot]) -> (BTreeSet<Holder>, BTreeSet<Holder>) {
        let mut in_sight = BTreeSet::new();
        let mut out_of_sight = BTreeSet::new();
        let surfaces = self.idle.holds.iter();
        let surfaces = surfaces.filter_map(|surface| surface.upgrade().ok());
        let over_the_bus: BTreeSet<&Holder> = self.idle.over_the_bus.values().collect();
        let panes = match over_the_bus.is_empty() {
            true => Vec::new(),
            false => self.windows_with_a_picture(shown),
        };
        let lit = !shown.is_empty();
        let asks = (surfaces.map(|surface| self.asks(surface, shown)))
            .chain((over_the_bus.iter()).filter_map(|who| judged(who, &panes, lit)));
        for (who, counts) in asks {
            let askers: &mut BTreeSet<Holder> = match counts {
                true => &mut in_sight,
                false => &mut out_of_sight,
            };
            if !askers.iter().any(|asker| asker.is_of(&who)) {
                askers.insert(who);
            }
        }
        out_of_sight.retain(|who| !in_sight.iter().any(|held| held.is_of(who)));
        (in_sight, out_of_sight)
    }

    #[cfg(test)]
    pub(super) fn holds_screens_on(&self, shown: &[Spot]) -> bool {
        !self.askers(shown).0.is_empty()
    }

    pub fn holding(&self, shown: &[Spot]) -> Holding {
        if self.locked() {
            return Holding::default();
        }
        let (mut now, out_of_sight) = self.askers(shown);
        now.extend(self.capture_holds());
        Holding { now, out_of_sight }
    }

    pub fn held_since_used_by(&self) -> Option<&BTreeSet<Holder>> {
        let held = !self.locked() && !self.idle.by.is_empty();
        held.then_some(&self.idle.by)
    }

    pub fn screens_out_of_sight(&mut self) {
        self.idle.holding = false;
    }

    pub fn idle_check(&mut self, now: Instant, shown: &[Spot]) -> bool {
        let by = self.holding(shown).now;
        let holding = !by.is_empty();
        let kept = holding || self.idle.holding;
        self.idle.holding = holding;
        if holding {
            self.idle.by = by;
        }
        if kept {
            self.idle.held = Some(now);
        }
        let used = self.idle.used;
        let shown = self.idle.held.map_or(used, |held| held.max(used));
        for watch in &mut self.idle.watches {
            if watch.idled || (holding && !watch.input_only) {
                continue;
            }
            let since = if watch.input_only { used } else { shown }.max(watch.made);
            if now.saturating_duration_since(since) < watch.after {
                continue;
            }
            watch.idled = true;
            watch.notification.idled();
        }
        kept
    }
}

impl IdleInhibitHandler for Server {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle.holds.retain(|held| held.upgrade().is_ok());
        self.idle.holds.push(surface.downgrade());
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        let gone = self
            .idle
            .holds
            .iter()
            .position(|held| held.upgrade().ok().as_ref() == Some(&surface));
        if let Some(at) = gone {
            self.idle.holds.swap_remove(at);
        }
    }
}

impl GlobalDispatch<ExtIdleNotifierV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtIdleNotifierV1>,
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

impl Dispatch<ExtIdleNotifierV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        _resource: &ExtIdleNotifierV1,
        request: ext_idle_notifier_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let (id, timeout, input_only) = match request {
            ext_idle_notifier_v1::Request::GetIdleNotification { id, timeout, .. } => {
                (id, timeout, false)
            }
            ext_idle_notifier_v1::Request::GetInputIdleNotification { id, timeout, .. } => {
                (id, timeout, true)
            }
            _ => return,
        };
        let notification = data_init.init(id, Notified);
        state.idle.watches.push(Watch {
            notification,
            after: Duration::from_millis(u64::from(timeout)),
            input_only,
            made: Instant::now(),
            idled: false,
        });
        state.made(client, Kind::Device);
    }

    fn destroyed(state: &mut Server, client: ClientId, _resource: &ExtIdleNotifierV1, _data: &()) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtIdleNotificationV1, Notified> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ExtIdleNotificationV1,
        _request: ext_idle_notification_v1::Request,
        _data: &Notified,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtIdleNotificationV1,
        _data: &Notified,
    ) {
        state
            .idle
            .watches
            .retain(|watch| watch.notification.id() != resource.id());
        state.held.gone(&client, Kind::Device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: &str = "org.example.player";
    const PORTAL: &str = "xdg-desktop-portal-gtk";
    const ASKER: i32 = 7;
    const OTHER: i32 = 9;

    fn of(name: &str, process: i32) -> Holder {
        Holder {
            name: Some(name.to_string()),
            program: None,
            process: Some(process),
            why: Why::Asks,
        }
    }

    fn pane(app: &str, process: i32, in_sight: bool) -> Pane {
        Pane {
            app: Some(app.to_string()),
            of: of(app, process),
            in_sight,
        }
    }

    fn judged_in_any_order<const N: usize>(
        who: &Holder,
        mut panes: [Pane; N],
    ) -> Option<(Holder, bool)> {
        let one = judged(who, &panes, true);
        panes.reverse();
        assert_eq!(judged(who, &panes, true), one);
        one
    }

    #[test]
    fn of_two_copies_of_an_app_only_the_windows_of_the_one_that_asks_count() {
        let who = of(PLAYER, ASKER);
        for shown in [false, true] {
            let panes = [pane(PLAYER, ASKER, shown), pane(PLAYER, OTHER, !shown)];
            let told = judged_in_any_order(&who, panes);
            assert_eq!(told, Some((who.clone(), shown)));
        }
        let both = [pane(PLAYER, ASKER, false), pane(PLAYER, ASKER, true)];
        assert_eq!(judged_in_any_order(&who, both), Some((who, true)));
    }

    #[test]
    fn an_app_that_calls_itself_otherwise_than_its_windows_is_known_by_its_process() {
        let who = of("Example Player 3", ASKER);
        for shown in [false, true] {
            let panes = [pane(PLAYER, ASKER, shown), pane(PLAYER, OTHER, !shown)];
            let told = judged_in_any_order(&who, panes);
            assert_eq!(told, Some((of(PLAYER, ASKER), shown)));
        }
    }

    #[test]
    fn an_ask_passed_on_by_a_program_with_a_window_of_its_own_is_judged_by_the_app_it_names() {
        let who = of(PLAYER, ASKER);
        for shown in [false, true] {
            let panes = [pane(PORTAL, ASKER, !shown), pane(PLAYER, OTHER, shown)];
            let told = judged_in_any_order(&who, panes);
            assert_eq!(told, Some((who.clone(), shown)));
        }
    }

    #[test]
    fn an_app_that_gives_no_name_is_not_taken_for_one_whose_window_is_called_like_its_program() {
        let who = Holder {
            name: None,
            program: Some(PLAYER.to_string()),
            ..of(PLAYER, ASKER)
        };
        let panes = [pane(PLAYER, OTHER, false)];
        assert_eq!(judged(&who, &panes, true), Some((who.clone(), true)));
        assert_eq!(judged(&who, &panes, false), None);
    }

    #[test]
    fn an_ask_without_a_window_counts_while_a_screen_is_lit() {
        let mut who = of(PLAYER, ASKER);
        let panes = [pane(PORTAL, OTHER, false)];
        assert_eq!(judged(&who, &panes, true), Some((who.clone(), true)));
        assert_eq!(judged(&who, &panes, false), None);
        who.process = None;
        let mut nameless = pane(PORTAL, OTHER, false);
        nameless.app = None;
        nameless.of.process = None;
        who.name = None;
        assert_eq!(judged(&who, &[nameless], true), Some((who.clone(), true)));
    }
}

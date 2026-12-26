use std::os::fd::{AsFd, OwnedFd};

use smithay::input::dnd::{DndAction, Source, SourceMetadata};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_data_device::WlDataDevice;
use smithay::reexports::wayland_server::protocol::wl_data_device_manager::DndAction as Actions;
use smithay::reexports::wayland_server::protocol::wl_data_offer::{
    self, EVT_SOURCE_ACTIONS_SINCE, REQ_SET_ACTIONS_SINCE, WlDataOffer,
};
use smithay::reexports::wayland_server::protocol::wl_data_source::{
    EVT_ACTION_SINCE, EVT_DND_DROP_PERFORMED_SINCE, EVT_DND_FINISHED_SINCE, WlDataSource,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum,
};
use smithay::wayland::selection::data_device::default_action_chooser;

use super::Server;

type Spot = smithay::utils::Point<f64, smithay::utils::Logical>;

struct Hearer {
    device: WlDataDevice,
    offer: Option<WlDataOffer>,
    kind: Option<String>,
    action: Option<Actions>,
}

pub(super) struct Over {
    pub(super) surface: WlSurface,
    hearers: Vec<Hearer>,
}

#[derive(Default)]
pub(super) struct Told {
    of_a_kind: bool,
    kind: Option<String>,
    action: Option<Actions>,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Agreed,
    Asks,
    Finished,
}

pub(super) struct Dropped {
    takes_a_kind: bool,
    action: Actions,
    stage: Stage,
    says_when_done: bool,
}

pub(super) enum Goods {
    Own,
    Kinds(WlDataSource),
}

fn kinds_of(source: &WlDataSource) -> SourceMetadata {
    source.metadata().unwrap_or_default()
}

fn actions_of(source: &WlDataSource) -> Actions {
    if source.version() < EVT_ACTION_SINCE {
        return Actions::Copy;
    }
    let given = kinds_of(source).dnd_actions;
    given.iter().fold(Actions::empty(), |all, action| {
        all | match action {
            DndAction::Copy => Actions::Copy,
            DndAction::Move => Actions::Move,
            DndAction::Ask => Actions::Ask,
            _ => Actions::empty(),
        }
    })
}

fn negotiates(offer: &WlDataOffer) -> bool {
    offer.version() >= REQ_SET_ACTIONS_SINCE
}

fn finished(source: &WlDataSource) {
    if source.version() >= EVT_DND_FINISHED_SINCE {
        source.dnd_finished();
    }
}

pub(super) fn cancelled(source: &WlDataSource) {
    if source.version() >= EVT_DND_FINISHED_SINCE {
        source.cancelled();
    }
}

fn after_the_finish(offer: &WlDataOffer) {
    offer.post_error(
        wl_data_offer::Error::InvalidFinish,
        "a request for an offer that is finished",
    );
}

impl Hearer {
    fn takes(&self) -> bool {
        self.offer.as_ref().is_some_and(|offer| {
            self.action.is_some_and(|action| !action.is_empty())
                && (self.kind.is_some() || !negotiates(offer))
        })
    }
}

impl Over {
    pub(super) fn moves(&self, time: u32, spot: Spot) {
        for hearer in &self.hearers {
            hearer.device.motion(time, spot.x, spot.y);
        }
    }

    pub(super) fn leaves(self) {
        for hearer in self.hearers {
            hearer.device.leave();
        }
    }

    pub(super) fn falls_inside_its_own_app(self) {
        for hearer in self.hearers {
            hearer.device.drop();
            hearer.device.leave();
        }
    }

    fn leader(&self) -> Option<&Hearer> {
        let mut latest_first = self.hearers.iter().rev();
        latest_first
            .find(|hearer| hearer.takes())
            .or(self.hearers.last())
    }

    fn speaks(&mut self, offer: &WlDataOffer) -> Option<&mut Hearer> {
        let named = |hearer: &Hearer| hearer.offer.as_ref() == Some(offer);
        let at = self.hearers.iter().position(named)?;
        let hearer = self.hearers.remove(at);
        self.hearers.push(hearer);
        self.hearers.last_mut()
    }
}

impl Server {
    pub(super) fn hands_over(
        &mut self,
        surface: WlSurface,
        spot: Spot,
        serial: u32,
        what: &Goods,
    ) -> Option<Over> {
        if let Goods::Kinds(source) = what
            && kinds_of(source).mime_types.is_empty()
        {
            return None;
        }
        let client = surface.client()?;
        let mut hearers = Vec::new();
        for device in self.data_devices(&client) {
            let hearer = match what {
                Goods::Own => Hearer {
                    device,
                    offer: None,
                    kind: None,
                    action: None,
                },
                Goods::Kinds(source) => match self.offered(&client, device, source) {
                    Some(hearer) => hearer,
                    None => continue,
                },
            };
            let (device, offer) = (&hearer.device, hearer.offer.as_ref());
            device.enter(serial, &surface, spot.x, spot.y, offer);
            hearers.push(hearer);
        }
        Some(Over { surface, hearers })
    }

    fn data_devices(&self, client: &Client) -> Vec<WlDataDevice> {
        let mut found: Vec<ObjectId> = Vec::new();
        let backend = self.handle.backend_handle();
        let _ = backend.with_all_objects_for(client.id(), |object| {
            if object.interface().name == WlDataDevice::interface().name {
                found.push(object);
            }
        });
        found
            .into_iter()
            .filter_map(|id| WlDataDevice::from_id(&self.handle, id).ok())
            .collect()
    }

    fn offered(
        &self,
        client: &Client,
        device: WlDataDevice,
        source: &WlDataSource,
    ) -> Option<Hearer> {
        let offer: WlDataOffer = client
            .create_resource::<_, _, Server>(&self.handle, device.version(), source.clone())
            .ok()?;
        device.data_offer(&offer);
        for kind in kinds_of(source).mime_types {
            offer.offer(kind);
        }
        let actions = actions_of(source);
        if offer.version() >= EVT_SOURCE_ACTIONS_SINCE {
            offer.source_actions(actions);
        }
        let action = (!negotiates(&offer)).then_some(actions & Actions::Copy);
        Some(Hearer {
            device,
            offer: Some(offer),
            kind: None,
            action,
        })
    }

    pub(super) fn tells_the_kind(&mut self, source: &WlDataSource, kind: Option<String>) {
        let told = &mut self.load.told;
        if !told.of_a_kind || told.kind != kind {
            told.of_a_kind = true;
            told.kind.clone_from(&kind);
            source.target(kind);
        }
    }

    pub(super) fn tells_the_action(&mut self, source: &WlDataSource, action: Option<Actions>) {
        let told = &mut self.load.told.action;
        let action = action.or(told.map(|_| Actions::empty()));
        if *told != action {
            *told = action;
            if let Some(action) = action.filter(|_| source.version() >= EVT_ACTION_SINCE) {
                source.action(action);
            }
        }
    }

    fn follows_the_offers(&mut self, source: &WlDataSource) {
        let leader = self.load.over.as_ref().and_then(Over::leader);
        let (kind, action) =
            leader.map_or((None, None), |leader| (leader.kind.clone(), leader.action));
        self.tells_the_kind(source, kind);
        self.tells_the_action(source, action);
    }

    pub(super) fn copied_without_a_word(&mut self, source: &WlDataSource) {
        let leader = self.load.over.as_ref().and_then(Over::leader);
        let action = leader.and_then(|leader| leader.action);
        self.tells_the_action(source, action);
    }

    pub(super) fn falls_on(&mut self, source: &WlDataSource, over: Option<Over>) {
        let mut hearers = over.map_or_else(Vec::new, |over| over.hearers);
        let taker = hearers
            .iter()
            .rposition(Hearer::takes)
            .map(|at| hearers.remove(at));
        for hearer in hearers {
            hearer.device.leave();
        }
        let Some(Hearer {
            device,
            offer: Some(offer),
            kind,
            action: Some(action),
        }) = taker
        else {
            cancelled(source);
            return;
        };
        let dropped = Dropped {
            takes_a_kind: kind.is_some(),
            action,
            stage: if action == Actions::Ask {
                Stage::Asks
            } else {
                Stage::Agreed
            },
            says_when_done: negotiates(&offer),
        };
        self.dropped.insert(offer.id(), dropped);
        device.drop();
        if source.version() >= EVT_DND_DROP_PERFORMED_SINCE {
            source.dnd_drop_performed();
        }
        device.leave();
    }

    pub(super) fn ear_gone(&mut self, device: &WlDataDevice) {
        let Some(over) = &mut self.load.over else {
            return;
        };
        let before = over.hearers.len();
        over.hearers.retain(|hearer| hearer.device != *device);
        if over.hearers.len() != before
            && let Some(source) = self.carried_source()
        {
            self.follows_the_offers(&source);
        }
    }

    fn speaker(&mut self, offer: &WlDataOffer) -> Option<&mut Hearer> {
        self.load.over.as_mut()?.speaks(offer)
    }

    fn offer_accepts(&mut self, offer: &WlDataOffer, source: &WlDataSource, kind: Option<String>) {
        let kind = kind.filter(|kind| kinds_of(source).mime_types.contains(kind));
        if let Some(hearer) = self.speaker(offer) {
            hearer.kind = kind;
            self.follows_the_offers(source);
        } else if let Some(dropped) = self.dropped.get_mut(&offer.id()) {
            if dropped.stage == Stage::Finished {
                after_the_finish(offer);
                return;
            }
            dropped.takes_a_kind = kind.is_some();
            source.target(kind);
        }
    }

    fn offer_reads(
        &self,
        offer: &WlDataOffer,
        source: &WlDataSource,
        kind: String,
        into: &OwnedFd,
    ) {
        let current = match self.dropped.get(&offer.id()) {
            Some(dropped) if dropped.stage == Stage::Finished => {
                after_the_finish(offer);
                return;
            }
            Some(_) => true,
            None => self.load.over.as_ref().is_some_and(|over| {
                let mut hearers = over.hearers.iter();
                hearers.any(|hearer| hearer.offer.as_ref() == Some(offer))
            }),
        };
        if current && kinds_of(source).mime_types.contains(&kind) {
            source.send(kind, into.as_fd());
        }
    }

    fn offer_acts(
        &mut self,
        offer: &WlDataOffer,
        source: &WlDataSource,
        wanted: WEnum<Actions>,
        preferred: WEnum<Actions>,
    ) {
        let WEnum::Value(wanted) = wanted else {
            offer.post_error(
                wl_data_offer::Error::InvalidActionMask,
                "an action that does not exist",
            );
            return;
        };
        let one = |action: &Actions| {
            [Actions::Copy, Actions::Move, Actions::Ask].contains(action)
                && wanted.contains(*action)
        };
        let preferred = preferred.into_result().ok();
        let Some(preferred) = preferred.filter(|it| it.is_empty() || one(it)) else {
            offer.post_error(
                wl_data_offer::Error::InvalidAction,
                "the preferred action is not one of the actions given",
            );
            return;
        };
        let offered = actions_of(source);
        if let Some(hearer) = self.speaker(offer) {
            let action = default_action_chooser(offered & wanted, preferred);
            if hearer.action != Some(action) {
                hearer.action = Some(action);
                offer.action(action);
            }
            self.follows_the_offers(source);
        } else if let Some(dropped) = self.dropped.get_mut(&offer.id()) {
            match dropped.stage {
                Stage::Finished => after_the_finish(offer),
                Stage::Agreed => {}
                Stage::Asks if offered.contains(preferred) => dropped.action = preferred,
                Stage::Asks => offer.post_error(
                    wl_data_offer::Error::InvalidAction,
                    "the action chosen is not one the source offers",
                ),
            }
        }
    }

    fn offer_finishes(&mut self, offer: &WlDataOffer, source: &WlDataSource) {
        let Some(dropped) = self.dropped.get_mut(&offer.id()) else {
            offer.post_error(
                wl_data_offer::Error::InvalidFinish,
                "finished with nothing dropped",
            );
            return;
        };
        let action = dropped.action;
        if dropped.stage == Stage::Finished {
            after_the_finish(offer);
            return;
        }
        if !dropped.takes_a_kind || action.is_empty() || action == Actions::Ask {
            offer.post_error(
                wl_data_offer::Error::InvalidFinish,
                "finished with no kind or no action chosen",
            );
            return;
        }
        let asked = dropped.stage == Stage::Asks;
        dropped.stage = Stage::Finished;
        if asked && source.version() >= EVT_ACTION_SINCE {
            source.action(action);
        }
        finished(source);
    }

    fn offer_gone(&mut self, offer: &WlDataOffer, source: &WlDataSource) {
        if let Some(hearer) = self.speaker(offer) {
            hearer.offer = None;
            hearer.kind = None;
            hearer.action = None;
            self.follows_the_offers(source);
        } else if let Some(dropped) = self.dropped.remove(&offer.id())
            && dropped.stage != Stage::Finished
        {
            if dropped.says_when_done {
                cancelled(source);
            } else {
                finished(source);
            }
        }
    }
}

impl Dispatch<WlDataOffer, WlDataSource> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &WlDataOffer,
        request: wl_data_offer::Request,
        source: &WlDataSource,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            wl_data_offer::Request::Accept { mime_type, .. } => {
                state.offer_accepts(resource, source, mime_type);
            }
            wl_data_offer::Request::Receive { mime_type, fd } => {
                state.offer_reads(resource, source, mime_type, &fd);
            }
            wl_data_offer::Request::SetActions {
                dnd_actions,
                preferred_action,
            } => state.offer_acts(resource, source, dnd_actions, preferred_action),
            wl_data_offer::Request::Finish => state.offer_finishes(resource, source),
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &WlDataOffer,
        source: &WlDataSource,
    ) {
        state.offer_gone(resource, source);
    }
}

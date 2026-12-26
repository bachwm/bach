use smithay::reexports::wayland_protocols::wp::pointer_constraints::zv1::server::zwp_confined_pointer_v1::{
    self, ZwpConfinedPointerV1,
};
use smithay::reexports::wayland_protocols::wp::pointer_constraints::zv1::server::zwp_locked_pointer_v1::{
    self, ZwpLockedPointerV1,
};
use smithay::reexports::wayland_protocols::wp::pointer_constraints::zv1::server::zwp_pointer_constraints_v1::{
    self, Lifetime, ZwpPointerConstraintsV1,
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_region::WlRegion;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
};
use smithay::wayland::compositor::{
    Cacheable, RegionAttributes, get_region_attributes, with_states,
};

use bach_model::Keep;

use super::Server;
use super::held::Kind;
use super::kept::Area;
use super::regions::pieces;
use super::seat::Spot;

enum Voice {
    Lock(ZwpLockedPointerV1),
    Confine(ZwpConfinedPointerV1),
}

pub(super) struct Wish {
    voice: Voice,
    once: bool,
    first: Option<RegionAttributes>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Said {
    by: Option<ObjectId>,
    region: Option<Option<RegionAttributes>>,
    hint: Option<Spot>,
}

pub struct Of(Weak<WlSurface>);

impl Cacheable for Said {
    fn commit(&mut self, _display: &DisplayHandle) -> Said {
        self.clone()
    }

    fn merge_into(self, into: &mut Said, _display: &DisplayHandle) {
        *into = self;
    }
}

impl Wish {
    fn id(&self) -> ObjectId {
        match &self.voice {
            Voice::Lock(lock) => lock.id(),
            Voice::Confine(area) => area.id(),
        }
    }

    pub(super) fn how(&self) -> Keep {
        match &self.voice {
            Voice::Lock(_) => Keep::Still,
            Voice::Confine(_) => Keep::Inside,
        }
    }

    pub(super) fn areas(&self, surface: &WlSurface, whole: Area) -> Option<Vec<Area>> {
        with_states(surface, |states| {
            let mut cached = states.cached_state.get::<Said>();
            let said = cached.current();
            let own = said.by.as_ref() == Some(&self.id());
            let since = said.region.as_ref().filter(|_| own);
            let region = since.unwrap_or(&self.first).as_ref();
            region.map(|region| pieces(region, whole))
        })
    }

    pub(super) fn hint(&self, surface: &WlSurface) -> Option<Spot> {
        with_states(surface, |states| {
            let mut cached = states.cached_state.get::<Said>();
            let said = cached.current();
            let own = said.by.as_ref() == Some(&self.id());
            said.hint.filter(|_| own)
        })
    }
}

impl Server {
    pub(super) fn wish_begins(&self, surface: &WlSurface) {
        let wish = self.hands.wishes.get(&surface.id());
        match wish.map(|wish| &wish.voice) {
            Some(Voice::Lock(lock)) => lock.locked(),
            Some(Voice::Confine(area)) => area.confined(),
            None => {}
        }
    }

    pub(super) fn wish_ends(&mut self, surface: &WlSurface) {
        let Some(wish) = self.hands.wishes.get(&surface.id()) else {
            return;
        };
        match &wish.voice {
            Voice::Lock(lock) => lock.unlocked(),
            Voice::Confine(area) => area.unconfined(),
        }
        if wish.once {
            self.hands.wishes.remove(&surface.id());
        }
    }

    fn takes_wish(
        &mut self,
        client: &Client,
        door: &ZwpPointerConstraintsV1,
        surface: &WlSurface,
        wish: Wish,
    ) {
        self.made(client, Kind::Device);
        if self.hands.wishes.contains_key(&surface.id()) {
            door.post_error(
                zwp_pointer_constraints_v1::Error::AlreadyConstrained,
                "the surface has asked to hold the pointer already",
            );
            return;
        }
        self.hands.wishes.insert(surface.id(), wish);
        self.aim();
    }

    fn stands(&self, by: &ObjectId, of: &Of) -> bool {
        let wish = self.hands.wishes.get(&of.0.id());
        wish.is_some_and(|wish| wish.id() == *by)
    }

    fn says(&self, by: ObjectId, of: &Of, change: impl FnOnce(&mut Said)) {
        let Ok(surface) = of.0.upgrade() else {
            return;
        };
        if !self.stands(&by, of) {
            return;
        }
        with_states(&surface, |states| {
            let mut cached = states.cached_state.get::<Said>();
            let pending = cached.pending();
            if pending.by.as_ref() != Some(&by) {
                *pending = Said {
                    by: Some(by),
                    ..Said::default()
                };
            }
            change(pending);
        });
    }

    fn wishes_no_more(&mut self, client: &ClientId, by: &ObjectId, of: &Of) {
        self.held.gone(client, Kind::Device);
        if !self.stands(by, of) {
            return;
        }
        let wish = self.hands.wishes.remove(&of.0.id());
        if let (Some(wish), Ok(surface)) = (wish, of.0.upgrade()) {
            self.keeping_given_up(&surface, wish.hint(&surface));
        }
    }
}

fn once(lifetime: WEnum<Lifetime>) -> bool {
    lifetime == WEnum::Value(Lifetime::Oneshot)
}

fn region_of(region: Option<&WlRegion>) -> Option<RegionAttributes> {
    region.map(get_region_attributes)
}

impl GlobalDispatch<ZwpPointerConstraintsV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ZwpPointerConstraintsV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        data_init.init(resource, ());
        state.made(client, Kind::Door);
    }
}

impl Dispatch<ZwpPointerConstraintsV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwpPointerConstraintsV1,
        request: zwp_pointer_constraints_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let (surface, voice, region, lifetime) = match request {
            zwp_pointer_constraints_v1::Request::LockPointer {
                id,
                surface,
                region,
                lifetime,
                ..
            } => {
                let lock = data_init.init(id, Of(surface.downgrade()));
                (surface, Voice::Lock(lock), region, lifetime)
            }
            zwp_pointer_constraints_v1::Request::ConfinePointer {
                id,
                surface,
                region,
                lifetime,
                ..
            } => {
                let area = data_init.init(id, Of(surface.downgrade()));
                (surface, Voice::Confine(area), region, lifetime)
            }
            _ => return,
        };
        let wish = Wish {
            voice,
            once: once(lifetime),
            first: region_of(region.as_ref()),
        };
        state.takes_wish(client, resource, &surface, wish);
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwpPointerConstraintsV1,
        _data: &(),
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZwpLockedPointerV1, Of> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ZwpLockedPointerV1,
        request: zwp_locked_pointer_v1::Request,
        data: &Of,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            zwp_locked_pointer_v1::Request::SetCursorPositionHint {
                surface_x,
                surface_y,
            } => state.says(resource.id(), data, |said| {
                said.hint = Some(Spot::from((surface_x, surface_y)));
            }),
            zwp_locked_pointer_v1::Request::SetRegion { region } => {
                state.says(resource.id(), data, |said| {
                    said.region = Some(region_of(region.as_ref()));
                });
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, resource: &ZwpLockedPointerV1, data: &Of) {
        state.wishes_no_more(&client, &resource.id(), data);
    }
}

impl Dispatch<ZwpConfinedPointerV1, Of> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ZwpConfinedPointerV1,
        request: zwp_confined_pointer_v1::Request,
        data: &Of,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if let zwp_confined_pointer_v1::Request::SetRegion { region } = request {
            state.says(resource.id(), data, |said| {
                said.region = Some(region_of(region.as_ref()));
            });
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, resource: &ZwpConfinedPointerV1, data: &Of) {
        state.wishes_no_more(&client, &resource.id(), data);
    }
}

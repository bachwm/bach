use std::sync::atomic::{AtomicBool, Ordering};

use smithay::reexports::wayland_protocols::ext::background_effect::v1::server::ext_background_effect_manager_v1::{
    self, Capability, ExtBackgroundEffectManagerV1,
};
use smithay::reexports::wayland_protocols::ext::background_effect::v1::server::ext_background_effect_surface_v1::{
    self, ExtBackgroundEffectSurfaceV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, Weak,
};
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::background_effect::BackgroundEffectSurfaceCachedState;
use smithay::wayland::compositor::{get_region_attributes, with_states};

use super::Server;
use super::held::Kind;
use super::regions::pieces;

#[derive(Default)]
pub(super) struct Asked {
    pub(super) doors: Vec<ExtBackgroundEffectManagerV1>,
    drawn: bool,
    offered: bool,
}

struct Taken(AtomicBool);

pub struct Behind(Weak<WlSurface>);

impl Asked {
    pub(super) fn new(handle: &DisplayHandle) -> Asked {
        handle.create_global::<Server, ExtBackgroundEffectManagerV1, ()>(1, ());
        Asked::default()
    }
}

fn offer(offered: bool) -> Capability {
    if offered {
        Capability::Blur
    } else {
        Capability::empty()
    }
}

impl Server {
    pub fn can_blur(&mut self, can: bool) {
        self.asked.drawn = can;
        self.offers_blur();
    }

    pub(super) fn blur_for_apps(&self) -> Option<u32> {
        let size = self.shell.windows.apps_blur();
        size.filter(|_| self.asked.drawn)
    }

    pub(super) fn offers_blur(&mut self) {
        let offered = self.blur_for_apps().is_some();
        if self.asked.offered != offered {
            self.asked.offered = offered;
            for door in &self.asked.doors {
                door.capabilities(offer(offered));
            }
        }
    }
}

pub(super) fn blurs(
    surface: &WlSurface,
    whole: Rectangle<i32, Logical>,
) -> Vec<Rectangle<i32, Logical>> {
    with_states(surface, |states| {
        let mut cached = states
            .cached_state
            .get::<BackgroundEffectSurfaceCachedState>();
        let region = cached.current().blur_region.as_ref();
        region.map_or_else(Vec::new, |region| pieces(region, whole))
    })
}

impl GlobalDispatch<ExtBackgroundEffectManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtBackgroundEffectManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let door = data_init.init(resource, ());
        door.capabilities(offer(state.asked.offered));
        state.asked.doors.push(door);
        state.made(client, Kind::Door);
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ExtBackgroundEffectManagerV1,
        request: ext_background_effect_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let ext_background_effect_manager_v1::Request::GetBackgroundEffect { id, surface } =
            request
        else {
            return;
        };
        let taken = with_states(&surface, |states| {
            let taken = states
                .data_map
                .get_or_insert_threadsafe(|| Taken(AtomicBool::new(false)));
            taken.0.swap(true, Ordering::AcqRel)
        });
        if taken {
            resource.post_error(
                ext_background_effect_manager_v1::Error::BackgroundEffectExists,
                "the surface has a background effect object already",
            );
            return;
        }
        data_init.init(id, Behind(surface.downgrade()));
        state.made(client, Kind::View);
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtBackgroundEffectManagerV1,
        _data: &(),
    ) {
        state.asked.doors.retain(|door| door != resource);
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtBackgroundEffectSurfaceV1, Behind> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        resource: &ExtBackgroundEffectSurfaceV1,
        request: ext_background_effect_surface_v1::Request,
        data: &Behind,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let surface = data.0.upgrade().ok();
        let ends = matches!(request, ext_background_effect_surface_v1::Request::Destroy);
        let region = match request {
            ext_background_effect_surface_v1::Request::SetBlurRegion { region } => {
                if surface.is_none() {
                    resource.post_error(
                        ext_background_effect_surface_v1::Error::SurfaceDestroyed,
                        "the surface of this background effect is gone",
                    );
                    return;
                }
                region.as_ref().map(get_region_attributes)
            }
            ext_background_effect_surface_v1::Request::Destroy => None,
            _ => return,
        };
        let Some(surface) = surface else {
            return;
        };
        with_states(&surface, |states| {
            let mut cached = states
                .cached_state
                .get::<BackgroundEffectSurfaceCachedState>();
            cached.pending().blur_region = region;
            if let Some(taken) = states.data_map.get::<Taken>().filter(|_| ends) {
                taken.0.store(false, Ordering::Release);
            }
        });
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ExtBackgroundEffectSurfaceV1,
        _data: &Behind,
    ) {
        state.held.gone(&client, Kind::View);
    }
}

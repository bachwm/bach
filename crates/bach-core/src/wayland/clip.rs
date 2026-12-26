use std::collections::{HashMap, HashSet};

use smithay::input::Seat;
use smithay::reexports::wayland_protocols::wp::primary_selection::zv1::server::{
    zwp_primary_selection_device_manager_v1::{self, ZwpPrimarySelectionDeviceManagerV1},
    zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
    zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_data_device::{self, WlDataDevice};
use smithay::reexports::wayland_server::protocol::wl_data_device_manager::{
    self, WlDataDeviceManager,
};
use smithay::reexports::wayland_server::protocol::wl_data_source::{self, WlDataSource};
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use smithay::utils::Serial;
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, DataDeviceUserData, DataSourceUserData,
    WaylandDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::primary_selection::{
    PrimaryDeviceManagerGlobalData, PrimaryDeviceUserData, PrimarySelectionHandler,
    PrimarySelectionState, PrimarySourceUserData, set_primary_focus,
};
use smithay::wayland::{Dispatch2, GlobalData, GlobalDispatch2};

use super::Server;
use super::carried::Start;
use super::held::Kind;
use super::helpers::Helpers;

pub const KINDS: u32 = 64;
pub const KIND_NAME: usize = 256;

pub(super) struct Clip {
    data: DataDeviceState,
    primary: PrimarySelectionState,
    pub(super) helpers: Helpers,
    pub(super) kinds: HashMap<ObjectId, u32>,
    acted: HashSet<ObjectId>,
    dragged: HashSet<ObjectId>,
    focus: Option<Client>,
}

impl Clip {
    pub(super) fn new(handle: &DisplayHandle) -> Clip {
        let primary = PrimarySelectionState::new::<Server>(handle);
        Clip {
            data: DataDeviceState::new::<Server>(handle),
            helpers: Helpers::new(handle, &primary),
            primary,
            kinds: HashMap::new(),
            acted: HashSet::new(),
            dragged: HashSet::new(),
            focus: None,
        }
    }
}

impl Server {
    pub(super) fn clip_focus(&mut self, seat: &Seat<Server>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|surface| self.handle.get_client(surface.id()).ok());
        self.clip.focus = client.clone();
        set_data_device_focus(&self.handle, seat, client.clone());
        set_primary_focus(&self.handle, seat, client);
    }

    fn offers_again(&mut self, client: &Client, seat: &WlSeat, primary: bool) {
        if self.clip.focus.as_ref() != Some(client) {
            return;
        }
        let Some(seat) = Seat::<Server>::from_resource(seat) else {
            return;
        };
        if primary {
            set_primary_focus(&self.handle, &seat, None);
            set_primary_focus(&self.handle, &seat, Some(client.clone()));
        } else {
            set_data_device_focus(&self.handle, &seat, None);
            set_data_device_focus(&self.handle, &seat, Some(client.clone()));
        }
    }

    pub(super) fn named_kind(&mut self, client: &Client, source: ObjectId, name: &str) {
        if name.len() > KIND_NAME {
            self.refuse(client, super::held::Over::KindName(KIND_NAME));
            return;
        }
        let kinds = self.clip.kinds.entry(source).or_insert(0);
        *kinds = kinds.saturating_add(1);
        if *kinds > KINDS {
            self.too_many_kinds(client);
        }
    }

    pub(super) fn drags_for_the_first_time(&mut self, source: &WlDataSource) -> bool {
        self.clip.dragged.insert(source.id())
    }

    fn too_many_kinds(&mut self, client: &Client) {
        self.refuse(client, super::held::Over::Kinds(KINDS));
    }
}

impl SelectionHandler for Server {
    type SelectionUserData = ();
}

impl WaylandDndGrabHandler for Server {}

impl DataDeviceHandler for Server {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.clip.data
    }
}

impl PrimarySelectionHandler for Server {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.clip.primary
    }
}

impl GlobalDispatch<WlDataDeviceManager, GlobalData> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<WlDataDeviceManager>,
        data: &GlobalData,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<WlDataDeviceManager, Server>::bind(
            data, state, dhandle, client, resource, data_init,
        );
        state.made(client, Kind::Door);
    }
}

impl Dispatch<WlDataDeviceManager, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = matches!(
            request,
            wl_data_device_manager::Request::CreateDataSource { .. }
                | wl_data_device_manager::Request::GetDataDevice { .. }
        );
        let device = match &request {
            wl_data_device_manager::Request::GetDataDevice { seat, .. } => Some(seat.clone()),
            _ => None,
        };
        Dispatch2::<WlDataDeviceManager, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if makes {
            state.made(client, Kind::Device);
        }
        if let Some(seat) = device {
            state.offers_again(client, &seat, false);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &WlDataDeviceManager,
        _data: &GlobalData,
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<WlDataDevice, DataDeviceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlDataDevice,
        request: <WlDataDevice as Resource>::Request,
        data: &DataDeviceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let wl_data_device::Request::StartDrag {
            source,
            origin,
            icon,
            serial,
        } = request
        {
            let start = Start {
                source,
                origin,
                icon,
                serial: Serial::from(serial),
            };
            state.starts_to_carry(resource, start);
            return;
        }
        let copies = matches!(request, wl_data_device::Request::SetSelection { .. });
        if copies && state.locked() {
            return;
        }
        Dispatch2::<WlDataDevice, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WlDataDevice,
        data: &DataDeviceUserData,
    ) {
        Dispatch2::<WlDataDevice, Server>::destroyed(data, state, client.clone(), resource);
        state.ear_gone(resource);
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<WlDataSource, DataSourceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlDataSource,
        request: wl_data_source::Request,
        data: &DataSourceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let wl_data_source::Request::Offer { mime_type } = &request {
            state.named_kind(client, resource.id(), mime_type);
        }
        if let wl_data_source::Request::SetActions { dnd_actions } = &request {
            let known = matches!(dnd_actions, WEnum::Value(_));
            let clip = &mut state.clip;
            let late = clip.dragged.contains(&resource.id());
            if !known || late || !clip.acted.insert(resource.id()) {
                resource.post_error(
                    wl_data_source::Error::InvalidActionMask,
                    "actions are given once, before the drag, and only ones that exist",
                );
                return;
            }
        }
        Dispatch2::<WlDataSource, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &WlDataSource,
        data: &DataSourceUserData,
    ) {
        Dispatch2::<WlDataSource, Server>::destroyed(data, state, client.clone(), resource);
        state.source_gone(resource);
        state.clip.acted.remove(&resource.id());
        state.clip.dragged.remove(&resource.id());
        state.clip.kinds.remove(&resource.id());
        state.held.gone(&client, Kind::Device);
    }
}

impl GlobalDispatch<ZwpPrimarySelectionDeviceManagerV1, PrimaryDeviceManagerGlobalData> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ZwpPrimarySelectionDeviceManagerV1>,
        data: &PrimaryDeviceManagerGlobalData,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<ZwpPrimarySelectionDeviceManagerV1, Server>::bind(
            data, state, dhandle, client, resource, data_init,
        );
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, data: &PrimaryDeviceManagerGlobalData) -> bool {
        GlobalDispatch2::<ZwpPrimarySelectionDeviceManagerV1, Server>::can_view(data, &client)
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceManagerV1, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwpPrimarySelectionDeviceManagerV1,
        request: zwp_primary_selection_device_manager_v1::Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = matches!(
            request,
            zwp_primary_selection_device_manager_v1::Request::CreateSource { .. }
                | zwp_primary_selection_device_manager_v1::Request::GetDevice { .. }
        );
        let device = match &request {
            zwp_primary_selection_device_manager_v1::Request::GetDevice { seat, .. } => {
                Some(seat.clone())
            }
            _ => None,
        };
        Dispatch2::<ZwpPrimarySelectionDeviceManagerV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if makes {
            state.made(client, Kind::Device);
        }
        if let Some(seat) = device {
            state.offers_again(client, &seat, true);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwpPrimarySelectionDeviceManagerV1,
        _data: &GlobalData,
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, PrimaryDeviceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwpPrimarySelectionDeviceV1,
        request: <ZwpPrimarySelectionDeviceV1 as Resource>::Request,
        data: &PrimaryDeviceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let copies = matches!(
            request,
            zwp_primary_selection_device_v1::Request::SetSelection { .. }
        );
        if copies && state.locked() {
            return;
        }
        Dispatch2::<ZwpPrimarySelectionDeviceV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ZwpPrimarySelectionDeviceV1,
        data: &PrimaryDeviceUserData,
    ) {
        Dispatch2::<ZwpPrimarySelectionDeviceV1, Server>::destroyed(
            data,
            state,
            client.clone(),
            resource,
        );
        state.held.gone(&client, Kind::Device);
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, PrimarySourceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwpPrimarySelectionSourceV1,
        request: zwp_primary_selection_source_v1::Request,
        data: &PrimarySourceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        if let zwp_primary_selection_source_v1::Request::Offer { mime_type } = &request {
            state.named_kind(client, resource.id(), mime_type);
        }
        Dispatch2::<ZwpPrimarySelectionSourceV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ZwpPrimarySelectionSourceV1,
        data: &PrimarySourceUserData,
    ) {
        Dispatch2::<ZwpPrimarySelectionSourceV1, Server>::destroyed(
            data,
            state,
            client.clone(),
            resource,
        );
        state.clip.kinds.remove(&resource.id());
        state.held.gone(&client, Kind::Device);
    }
}

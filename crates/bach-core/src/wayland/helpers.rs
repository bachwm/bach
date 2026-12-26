use std::collections::HashSet;

use smithay::reexports::wayland_protocols::ext::data_control::v1::server::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::{self, ExtDataControlManagerV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use smithay::reexports::wayland_protocols_wlr::data_control::v1::server::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::{self, ZwlrDataControlManagerV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::selection::{ext_data_control, wlr_data_control};
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use super::held::Kind;
use super::{Guest, Server};

pub(super) struct Helpers {
    ext: ext_data_control::DataControlState,
    wlr: wlr_data_control::DataControlState,
    published: HashSet<ObjectId>,
}

impl Helpers {
    pub(super) fn new(handle: &DisplayHandle, primary: &PrimarySelectionState) -> Helpers {
        Helpers {
            ext: ext_data_control::DataControlState::new::<Server, _>(
                handle,
                Some(primary),
                may_help,
            ),
            wlr: wlr_data_control::DataControlState::new::<Server, _>(
                handle,
                Some(primary),
                may_help,
            ),
            published: HashSet::new(),
        }
    }
}

fn may_help(client: &Client) -> bool {
    client
        .get_data::<Guest>()
        .is_some_and(|guest| !guest.sandboxed && !guest.locks)
}

impl ext_data_control::DataControlHandler for Server {
    fn data_control_state(&mut self) -> &mut ext_data_control::DataControlState {
        &mut self.clip.helpers.ext
    }
}

impl wlr_data_control::DataControlHandler for Server {
    fn data_control_state(&mut self) -> &mut wlr_data_control::DataControlState {
        &mut self.clip.helpers.wlr
    }
}

macro_rules! helps {
    (
        $manager:ident, $manager_requests:ident, $global_data:ty, $manager_data:ty,
        $device:ident, $device_requests:ident, $device_data:ty,
        $source:ident, $source_requests:ident, $source_data:ty
    ) => {
        impl GlobalDispatch<$manager, $global_data> for Server {
            fn bind(
                state: &mut Server,
                dhandle: &DisplayHandle,
                client: &Client,
                resource: New<$manager>,
                data: &$global_data,
                data_init: &mut DataInit<'_, Server>,
            ) {
                GlobalDispatch2::<$manager, Server>::bind(
                    data, state, dhandle, client, resource, data_init,
                );
                state.made(client, Kind::Door);
            }

            fn can_view(client: Client, data: &$global_data) -> bool {
                GlobalDispatch2::<$manager, Server>::can_view(data, &client)
            }
        }

        impl Dispatch<$manager, $manager_data> for Server {
            fn request(
                state: &mut Server,
                client: &Client,
                resource: &$manager,
                request: $manager_requests::Request,
                data: &$manager_data,
                dhandle: &DisplayHandle,
                data_init: &mut DataInit<'_, Server>,
            ) {
                let makes = matches!(
                    request,
                    $manager_requests::Request::CreateDataSource { .. }
                        | $manager_requests::Request::GetDataDevice { .. }
                );
                Dispatch2::<$manager, Server>::request(
                    data, state, client, resource, request, dhandle, data_init,
                );
                if makes {
                    state.made(client, Kind::Device);
                }
            }

            fn destroyed(
                state: &mut Server,
                client: ClientId,
                _resource: &$manager,
                _data: &$manager_data,
            ) {
                state.held.gone(&client, Kind::Door);
            }
        }

        impl Dispatch<$device, $device_data> for Server {
            fn request(
                state: &mut Server,
                client: &Client,
                resource: &$device,
                request: $device_requests::Request,
                data: &$device_data,
                dhandle: &DisplayHandle,
                data_init: &mut DataInit<'_, Server>,
            ) {
                if let $device_requests::Request::SetSelection {
                    source: Some(source),
                }
                | $device_requests::Request::SetPrimarySelection {
                    source: Some(source),
                } = &request
                {
                    state.clip.helpers.published.insert(source.id());
                }
                Dispatch2::<$device, Server>::request(
                    data, state, client, resource, request, dhandle, data_init,
                );
            }

            fn destroyed(
                state: &mut Server,
                client: ClientId,
                resource: &$device,
                data: &$device_data,
            ) {
                Dispatch2::<$device, Server>::destroyed(data, state, client.clone(), resource);
                state.held.gone(&client, Kind::Device);
            }
        }

        impl Dispatch<$source, $source_data> for Server {
            fn request(
                state: &mut Server,
                client: &Client,
                resource: &$source,
                request: $source_requests::Request,
                data: &$source_data,
                dhandle: &DisplayHandle,
                data_init: &mut DataInit<'_, Server>,
            ) {
                if let $source_requests::Request::Offer { mime_type } = &request {
                    if state.clip.helpers.published.contains(&resource.id()) {
                        resource.post_error(
                            $source_requests::Error::InvalidOffer,
                            "a copy names its kinds of data before it is set",
                        );
                        return;
                    }
                    state.named_kind(client, resource.id(), mime_type);
                }
                Dispatch2::<$source, Server>::request(
                    data, state, client, resource, request, dhandle, data_init,
                );
            }

            fn destroyed(
                state: &mut Server,
                client: ClientId,
                resource: &$source,
                data: &$source_data,
            ) {
                Dispatch2::<$source, Server>::destroyed(data, state, client.clone(), resource);
                state.clip.helpers.published.remove(&resource.id());
                state.clip.kinds.remove(&resource.id());
                state.held.gone(&client, Kind::Device);
            }
        }
    };
}

helps!(
    ExtDataControlManagerV1,
    ext_data_control_manager_v1,
    ext_data_control::ExtDataControlManagerGlobalData,
    ext_data_control::ExtDataControlManagerUserData,
    ExtDataControlDeviceV1,
    ext_data_control_device_v1,
    ext_data_control::ExtDataControlDeviceUserData,
    ExtDataControlSourceV1,
    ext_data_control_source_v1,
    ext_data_control::ExtDataControlSourceUserData
);

helps!(
    ZwlrDataControlManagerV1,
    zwlr_data_control_manager_v1,
    wlr_data_control::DataControlManagerGlobalData,
    wlr_data_control::DataControlManagerUserData,
    ZwlrDataControlDeviceV1,
    zwlr_data_control_device_v1,
    wlr_data_control::DataControlDeviceUserData,
    ZwlrDataControlSourceV1,
    zwlr_data_control_source_v1,
    wlr_data_control::DataControlSourceUserData
);

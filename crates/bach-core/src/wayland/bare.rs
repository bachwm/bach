use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_decoration_manager_v1::{
    Request, ZxdgDecorationManagerV1,
};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::XdgToplevel;
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::{
    Mode as KdeMode, OrgKdeKwinServerDecoration,
};
use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode as KdeDefault;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle};
use smithay::wayland::compositor::with_states;
use smithay::wayland::{Dispatch2, GlobalData};
use smithay::wayland::shell::kde::decoration::{KdeDecorationHandler, KdeDecorationState};
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellHandler, XdgToplevelSurfaceData};
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};

use super::Server;
use super::held::Kind;

pub(super) const DECORATED: Mode = Mode::ServerSide;

pub(super) struct Bare {
    kde: KdeDecorationState,
}

impl Bare {
    pub(super) fn new(handle: &DisplayHandle) -> Bare {
        XdgDecorationState::new::<Server>(handle);
        Bare {
            kde: KdeDecorationState::new::<Server>(handle, KdeDefault::Server),
        }
    }
}

impl Dispatch<ZxdgDecorationManagerV1, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZxdgDecorationManagerV1,
        request: Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let decorated = match &request {
            Request::GetToplevelDecoration { toplevel, .. } => Some(toplevel.clone()),
            _ => None,
        };
        Dispatch2::<ZxdgDecorationManagerV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if let Some(role) = decorated {
            state.made(client, Kind::View);
            state.decorates(&role);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ZxdgDecorationManagerV1,
        data: &GlobalData,
    ) {
        Dispatch2::<ZxdgDecorationManagerV1, Server>::destroyed(
            data,
            state,
            client.clone(),
            resource,
        );
        state.held.gone(&client, Kind::Door);
    }
}

impl Server {
    fn decorates(&mut self, role: &XdgToplevel) {
        let Some(surface) = self.xdg_shell_state().get_toplevel(role) else {
            return;
        };
        with_states(surface.wl_surface(), |states| {
            let role = states.data_map.get::<XdgToplevelSurfaceData>();
            if let Some(mut role) = role.and_then(|role| role.lock().ok()) {
                role.initial_decoration_configure_sent = false;
            }
        });
        self.tells_of(role);
    }
}

impl XdgDecorationHandler for Server {
    fn new_decoration(&mut self, _toplevel: ToplevelSurface) {}

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: Mode) {
        self.tells_of(toplevel.xdg_toplevel());
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.tells_of(toplevel.xdg_toplevel());
    }

    fn decoration_destroyed(&mut self, _toplevel: ToplevelSurface) {}
}

impl KdeDecorationHandler for Server {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.bare.kde
    }

    fn new_decoration(&mut self, _surface: &WlSurface, decoration: &OrgKdeKwinServerDecoration) {
        decoration.mode(KdeMode::Server);
    }
}

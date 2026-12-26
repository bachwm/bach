use bach_model::{
    Edges, Layer, Listens, Margin, PANELS, Panel, PanelId, PanelWish, Part, PlaceId, Point, Rect,
    Side, Size, Spot, Typing, Windows, Zone,
};
use smithay::output::Output;
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_shell_v1::{
    self, ZwlrLayerShellV1,
};
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_surface_v1::{
    self, ZwlrLayerSurfaceV1,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource};
use smithay::utils::Serial;
use smithay::wayland::compositor::{
    BufferAssignment, RectangleKind, SurfaceAttributes, with_states,
};
use smithay::wayland::shell::wlr_layer::{
    Anchor, ExclusiveZone, KeyboardInteractivity, Layer as Asked, LayerSurface,
    LayerSurfaceConfigure, WlrLayerShellHandler, WlrLayerShellState, WlrLayerSurfaceUserData,
};
use smithay::wayland::shell::xdg::PopupSurface;
use smithay::wayland::{Dispatch2, GlobalData};

use super::Server;
use super::held::{Kind, Over};
use super::regions::obeyed;
use super::shell::{bound, wide};

pub(super) const OWED: usize = 8;

pub(super) struct Panels {
    shell: WlrLayerShellState,
    faces: Vec<Face>,
    redrawn: bool,
}

struct Face {
    id: PanelId,
    surface: LayerSurface,
    output: Option<Output>,
    ready: bool,
    told: Option<Size>,
    owed: Vec<Serial>,
}

impl Panels {
    pub(super) fn new(handle: &DisplayHandle) -> Panels {
        Panels {
            shell: WlrLayerShellState::new_with_filter::<Server, _>(handle, super::trusted),
            faces: Vec::new(),
            redrawn: false,
        }
    }

    pub(super) fn may_listen_elsewhere(&mut self) {
        self.redrawn = true;
    }

    fn face(&mut self, surface: &WlSurface) -> Option<&mut Face> {
        let mut faces = self.faces.iter_mut();
        faces.find(|face| face.surface.wl_surface() == surface)
    }
}

fn wish(surface: &LayerSurface) -> PanelWish {
    let length = |length: i32| u32::try_from(length).unwrap_or(i32::MAX.unsigned_abs());
    surface.with_cached_state(|asked| PanelWish {
        size: Size {
            width: length(asked.size.w),
            height: length(asked.size.h),
        },
        edges: Edges {
            top: asked.anchor.contains(Anchor::TOP),
            bottom: asked.anchor.contains(Anchor::BOTTOM),
            left: asked.anchor.contains(Anchor::LEFT),
            right: asked.anchor.contains(Anchor::RIGHT),
        },
        margin: Margin {
            top: asked.margin.top,
            bottom: asked.margin.bottom,
            left: asked.margin.left,
            right: asked.margin.right,
        },
        zone: match asked.exclusive_zone {
            ExclusiveZone::Exclusive(taken) => Zone::Takes(taken),
            ExclusiveZone::Neutral => Zone::Avoids,
            ExclusiveZone::DontCare => Zone::Ignores,
        },
        side: asked.exclusive_edge.and_then(side),
        layer: match asked.layer {
            Asked::Background => Layer::Background,
            Asked::Bottom => Layer::Bottom,
            Asked::Top => Layer::Top,
            Asked::Overlay => Layer::Overlay,
        },
        typing: match asked.keyboard_interactivity {
            KeyboardInteractivity::None => Typing::Never,
            KeyboardInteractivity::OnDemand => Typing::WhenClicked,
            KeyboardInteractivity::Exclusive => Typing::Always,
        },
    })
}

fn side(edge: Anchor) -> Option<Side> {
    [
        (Anchor::TOP, Side::Top),
        (Anchor::BOTTOM, Side::Bottom),
        (Anchor::LEFT, Side::Left),
        (Anchor::RIGHT, Side::Right),
    ]
    .into_iter()
    .find(|(anchor, _)| *anchor == edge)
    .map(|(_, side)| side)
}

fn listens(surface: &WlSurface, area: Rect) -> Listens {
    let parts = with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        let parts = obeyed(cached.current())?.rects.iter().map(|(kind, rect)| {
            let part = Rect {
                at: Point {
                    x: rect.loc.x,
                    y: rect.loc.y,
                },
                size: bound(rect.size),
            };
            (matches!(kind, RectangleKind::Add), part)
        });
        Some(parts.collect())
    });
    Listens { area, parts }
}

fn has_a_picture(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        let mut cached = states.cached_state.get::<SurfaceAttributes>();
        matches!(
            cached.pending().buffer,
            Some(BufferAssignment::NewBuffer(_))
        )
    })
}

impl Server {
    pub(super) fn panel(&self, surface: &WlSurface) -> Option<Part> {
        let mut faces = self.panels.faces.iter();
        faces
            .find(|face| face.surface.wl_surface() == surface)
            .map(|face| Part::Panel(face.id))
    }

    pub(super) fn panel_surface(&self, id: PanelId) -> Option<WlSurface> {
        let mut faces = self.panels.faces.iter();
        faces
            .find(|face| face.id == id)
            .map(|face| face.surface.wl_surface().clone())
    }

    pub(super) fn panel_place(&self, surface: &WlSurface) -> Option<PlaceId> {
        match self.panel(surface) {
            Some(Part::Panel(id)) => self.stated(id)?.on,
            _ => None,
        }
    }

    pub(super) fn panel_seen(&self, surface: &WlSurface, shown: &[Spot]) -> bool {
        let Some(Part::Panel(id)) = self.panel(surface) else {
            return false;
        };
        let panel = self.stated(id).filter(|panel| panel.size.is_some());
        panel.is_some_and(|panel| shown.iter().any(|spot| Some(spot.place) == panel.on))
    }

    fn stated(&self, id: PanelId) -> Option<&Panel> {
        self.shell
            .windows
            .panels()
            .iter()
            .find(|panel| panel.id == id)
    }

    pub(super) fn panel_committed(&mut self, surface: &WlSurface) {
        let size = self.whole(surface).map(|whole| bound(whole.size));
        let Some(face) = self.panels.face(surface) else {
            return;
        };
        let id = face.id;
        let wish = wish(&face.surface);
        let Some(panel) = self.stated(id) else {
            return;
        };
        let closes = panel.size.is_some() && size.is_none();
        let same = panel.wish == wish && panel.size == size;
        if let Some(face) = self.panels.face(surface) {
            face.ready = !closes;
            if closes {
                face.told = None;
            }
        }
        if !same {
            self.windows_follow(
                |windows| windows.panel_committed(id, wish, size).unwrap_or_default(),
                Vec::new(),
            );
        }
        self.panels_follow();
    }

    pub(super) fn panels_listen(&mut self) {
        if !std::mem::take(&mut self.panels.redrawn) {
            return;
        }
        for face in &self.panels.faces {
            let tree = self.surfaces_of(face.surface.wl_surface(), (0.0, 0.0).into());
            let listens = tree.iter().filter_map(|(surface, corner)| {
                let corner = corner.to_i32_round();
                let area = Rect {
                    at: Point {
                        x: corner.x,
                        y: corner.y,
                    },
                    size: bound(self.whole(surface)?.size),
                };
                Some(listens(surface, area))
            });
            let listens = listens.collect();
            self.shell.windows.panel_listens(face.id, listens);
        }
    }

    pub(super) fn panels_follow(&mut self) {
        let lit = self.shell.windows.lit();
        for panel in self.shell.windows.panels() {
            let lit = lit.iter().any(|spot| Some(spot.place) == panel.on);
            let Some(size) = panel.told.filter(|_| lit) else {
                continue;
            };
            let mut faces = self.panels.faces.iter_mut();
            let Some(face) = faces.find(|face| face.id == panel.id) else {
                continue;
            };
            if !face.ready || face.told == Some(size) || face.owed.len() >= OWED {
                continue;
            }
            face.surface
                .with_pending_state(|state| state.size = Some(wide(size)));
            face.owed.push(face.surface.send_configure());
            face.told = Some(size);
        }
    }

    pub(super) fn panel_gone(&mut self, surface: &WlSurface) {
        if self.panel(surface).is_none() {
            return;
        }
        let gone = self.take_panels(|_, face| {
            let its = face.surface.wl_surface();
            its == surface || !its.is_alive()
        });
        self.panels_go(&gone);
    }

    pub(super) fn panels_lose_their_screens(&mut self) {
        let gone = self.lost_panels();
        if !gone.is_empty() {
            self.panels_go(&gone);
            self.aim();
        }
    }

    pub(super) fn lost_panels(&mut self) -> Vec<PanelId> {
        self.take_panels(|server, face| {
            let output = face.output.as_ref();
            let lost = output.is_some_and(|output| server.place_of(output).is_none());
            if lost {
                face.surface.send_close();
            }
            lost
        })
    }

    fn take_panels(&mut self, goes: impl Fn(&Server, &Face) -> bool) -> Vec<PanelId> {
        let faces = std::mem::take(&mut self.panels.faces);
        let (gone, kept): (Vec<Face>, Vec<Face>) =
            faces.into_iter().partition(|face| goes(self, face));
        self.panels.faces = kept;
        for face in &gone {
            self.feedbacks_outdated(face.surface.wl_surface());
        }
        gone.iter().map(|face| face.id).collect()
    }

    fn panels_go(&mut self, gone: &[PanelId]) {
        self.windows_follow(|windows| windows.close_panels(gone), Vec::new());
    }

    pub(super) fn panels_open_again(&mut self, old: &Windows) {
        for face in &self.panels.faces {
            let named = face.output.as_ref();
            let on = match named {
                Some(output) => self.place_of(output),
                None => old
                    .panels()
                    .iter()
                    .find(|panel| panel.id == face.id)
                    .and_then(|panel| panel.on),
            };
            let size = self.whole(face.surface.wl_surface());
            let size = size.map(|whole| bound(whole.size));
            let windows = &mut self.shell.windows;
            let _ = windows.open_panel_again(face.id, on, named.is_some());
            let _ = windows.panel_committed(face.id, wish(&face.surface), size);
        }
        self.panels.may_listen_elsewhere();
        self.panels_listen();
    }

    pub(super) fn undrawn_panels(&self) -> Vec<(WlSurface, PlaceId)> {
        let panels = self.shell.windows.panels().iter();
        panels
            .filter(|panel| panel.size.is_none())
            .filter_map(|panel| Some((self.panel_surface(panel.id)?, panel.on?)))
            .collect()
    }

    fn may_be_a_panel(&self, shell: &ZwlrLayerShellV1, surface: &WlSurface) -> bool {
        let mut layers = self.panels.shell.layer_surfaces();
        if layers.any(|layer| layer.wl_surface() == surface) {
            shell.post_error(
                zwlr_layer_shell_v1::Error::Role,
                "the surface already has a layer surface",
            );
            return false;
        }
        let shown = self.shown.on(&surface.id()).is_some();
        if shown || self.queued.brings(&surface.id()) || has_a_picture(surface) {
            shell.post_error(
                zwlr_layer_shell_v1::Error::AlreadyConstructed,
                "the surface already has a picture",
            );
            return false;
        }
        true
    }
}

impl WlrLayerShellHandler for Server {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.panels.shell
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        output: Option<WlOutput>,
        _layer: Asked,
        _namespace: String,
    ) {
        let named = match output {
            Some(output) => match self.lit_output(&output) {
                Some(named) => Some(named),
                None => {
                    surface.send_close();
                    return;
                }
            },
            None => None,
        };
        let id = PanelId(self.shell.next());
        let on = named.as_ref().map(|(on, _)| *on);
        let near = self.pointer_on();
        if self.shell.windows.open_panel(id, on, near).is_err() {
            if let Some(client) = surface.wl_surface().client() {
                self.refuse(&client, Over::AllPanels(PANELS));
            }
            return;
        }
        self.panels.faces.push(Face {
            id,
            surface,
            output: named.map(|(_, output)| output),
            ready: false,
            told: None,
            owed: Vec::new(),
        });
    }

    fn new_popup(&mut self, parent: LayerSurface, popup: PopupSurface) {
        let above = self.panel(parent.wl_surface());
        self.handed(popup, above);
    }

    fn ack_configure(&mut self, surface: WlSurface, configure: LayerSurfaceConfigure) {
        if let Some(face) = self.panels.face(&surface) {
            face.owed.retain(|owed| *owed > configure.serial);
        }
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        self.panel_gone(surface.wl_surface());
        self.feedbacks_outdated(surface.wl_surface());
    }
}

impl Dispatch<ZwlrLayerShellV1, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwlrLayerShellV1,
        request: zwlr_layer_shell_v1::Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let makes = match &request {
            zwlr_layer_shell_v1::Request::GetLayerSurface { surface, .. } => {
                if !state.may_be_a_panel(resource, surface) {
                    return;
                }
                true
            }
            _ => false,
        };
        Dispatch2::<ZwlrLayerShellV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if makes {
            state.made(client, Kind::Shell);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwlrLayerShellV1,
        _data: &GlobalData,
    ) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, WlrLayerSurfaceUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwlrLayerSurfaceV1,
        request: zwlr_layer_surface_v1::Request,
        data: &WlrLayerSurfaceUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let request = match request {
            zwlr_layer_surface_v1::Request::SetSize { width, height } => {
                let most = i32::MAX.unsigned_abs();
                zwlr_layer_surface_v1::Request::SetSize {
                    width: width.min(most),
                    height: height.min(most),
                }
            }
            zwlr_layer_surface_v1::Request::GetPopup { popup } if state.has_a_parent(&popup) => {
                return;
            }
            request => request,
        };
        Dispatch2::<ZwlrLayerSurfaceV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ZwlrLayerSurfaceV1,
        data: &WlrLayerSurfaceUserData,
    ) {
        Dispatch2::<ZwlrLayerSurfaceV1, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Shell);
    }
}

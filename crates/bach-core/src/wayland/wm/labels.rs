use std::collections::BTreeSet;

use bach_model::{Label, LabelId, Line, Mark, PlaceId, Point, Why, WindowId, Wish};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, New, Resource, WEnum,
};
use smithay::wayland::compositor::give_role;

use super::super::Server;
use super::super::held::SURFACES;
use super::super::protocol::server::bach_wm_label_v1::{self, BachWmLabelV1};
use super::super::protocol::server::bach_wm_window_v1::Line as Lit;

const LABELS: usize = SURFACES;
const ROLE: &str = "bach_wm_label_v1";

pub(super) struct Labelled {
    label: BachWmLabelV1,
    surface: WlSurface,
}

pub(super) fn label_at(label: Option<BachWmLabelV1>, (x, y): (i32, i32)) -> Option<Label> {
    let picture = label?.data::<LabelId>().copied()?;
    Some(Label {
        picture,
        at: Point { x, y },
    })
}

impl Server {
    pub(super) fn wm_makes_label(
        &mut self,
        data_init: &mut DataInit<'_, Server>,
        id: New<BachWmLabelV1>,
        surface: WlSurface,
        ours: bool,
    ) {
        self.wm.made = self.wm.made.wrapping_add(1);
        let picture = LabelId(self.wm.made);
        let label = data_init.init(id, picture);
        if !ours || !self.wm.in_control() {
            return;
        }
        let mut labels = self.wm.labels.values();
        let taken = labels.any(|labelled| labelled.surface == surface);
        let full = self.wm.labels.len() >= LABELS;
        if taken || full || give_role(&surface, ROLE).is_err() {
            self.wm_drop(Why::Label);
            return;
        }
        self.wm.labels.insert(picture, Labelled { label, surface });
    }

    pub(super) fn wm_labels(
        &mut self,
        window: WindowId,
        label: Option<BachWmLabelV1>,
        at: (i32, i32),
    ) {
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            self.wm.workspaces.label(window, label_at(label, at));
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_marks(&mut self, window: WindowId, mark: Mark) {
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            self.wm.workspaces.mark(window, mark);
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_lights(&mut self, window: WindowId, line: WEnum<Lit>, light: Mark) {
        let line = match line {
            WEnum::Value(Lit::First) => Line::First,
            WEnum::Value(Lit::Second) => Line::Second,
            _ => return,
        };
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            self.wm.workspaces.light(window, line, light);
        }
        self.wm_hears(said);
    }

    pub(in crate::wayland) fn label_surface(&self, picture: LabelId) -> Option<&WlSurface> {
        let labelled = self.wm.labels.get(&picture)?;
        Some(&labelled.surface).filter(|surface| surface.is_alive())
    }

    pub(in crate::wayland) fn labels_on(&self) -> Vec<(WlSurface, BTreeSet<PlaceId>)> {
        let labels = self.wm.workspaces.labels_on(&self.shell.windows);
        labels
            .into_iter()
            .filter_map(|(picture, on)| Some((self.label_surface(picture)?.clone(), on)))
            .collect()
    }
}

impl Dispatch<BachWmLabelV1, LabelId> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &BachWmLabelV1,
        request: bach_wm_label_v1::Request,
        _data: &LabelId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            bach_wm_label_v1::Request::Destroy => {}
        }
    }

    fn destroyed(state: &mut Server, _client: ClientId, resource: &BachWmLabelV1, data: &LabelId) {
        let labels = &mut state.wm.labels;
        if labels.get(data).is_some_and(|one| one.label == *resource) {
            labels.remove(data);
        }
    }
}

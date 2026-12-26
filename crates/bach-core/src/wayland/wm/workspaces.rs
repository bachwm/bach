use bach_model::{
    Abilities, BarAsked, Card, CardLook, NotWorkspace, PlaceId, Point, States, Why, WindowId, Wish,
    WorkspaceId, Workspaces,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, New, Resource,
};

use super::super::Server;
use super::super::protocol::server::bach_wm_workspace_v1::{self, BachWmWorkspaceV1};
use super::labels::label_at;

const STATES: u32 = 7;
const ABILITIES: u32 = 15;

impl Server {
    pub(in crate::wayland) fn wm_workspaces(&self) -> &Workspaces {
        &self.wm.workspaces
    }

    pub(super) fn wm_makes_workspace(
        &mut self,
        data_init: &mut DataInit<'_, Server>,
        id: New<BachWmWorkspaceV1>,
        ours: bool,
    ) {
        self.wm.made = self.wm.made.wrapping_add(1);
        let workspace = WorkspaceId(self.wm.made);
        let resource = data_init.init(id, workspace);
        if !ours {
            return;
        }
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            match self.wm.workspaces.make(workspace) {
                Ok(()) => {
                    self.wm.spaces.insert(workspace, resource);
                }
                Err(_) => {
                    self.wm_drop(Why::Workspaces);
                    return;
                }
            }
        }
        self.wm_hears(said);
    }

    fn wm_space(&mut self, edit: impl FnOnce(&mut Workspaces) -> Result<(), NotWorkspace>) {
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            let edited = edit(&mut self.wm.workspaces);
            if let Err(NotWorkspace::LongName | NotWorkspace::EmptyCard | NotWorkspace::CardLook) =
                edited
            {
                self.wm_drop(Why::Workspace);
                return;
            }
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_puts(&mut self, window: WindowId, on: Option<BachWmWorkspaceV1>) {
        let on = on.and_then(|space| space.data::<WorkspaceId>().copied());
        let said = self.wm.rounds.wish(Wish::Workspaces);
        if said.is_empty() && self.wm.in_control() {
            self.wm.workspaces.put(window, on);
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_offers_making(&mut self, offered: u32) {
        match offered {
            0 | 1 => self.wm_space(|spaces| {
                spaces.offer_making(offered == 1);
                Ok(())
            }),
            _ => self.wm_drop(Why::Workspace),
        }
    }

    pub(in crate::wayland) fn bars_ask(&mut self, asks: Vec<BarAsked>) {
        let mut taken = false;
        for asked in asks {
            taken |= self.wm.workspaces.ask(asked);
        }
        if taken && self.wm.in_control() {
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }

    pub(super) fn wm_tells_bar_asks(&mut self) {
        for asked in self.wm.workspaces.asks() {
            let space = |id: &WorkspaceId| self.wm.spaces.get(id);
            match asked {
                BarAsked::Activate(id) => space(&id).map(|space| space.activate_requested()),
                BarAsked::Deactivate(id) => space(&id).map(|space| space.deactivate_requested()),
                BarAsked::Remove(id) => space(&id).map(|space| space.remove_requested()),
                BarAsked::Assign(id, place) => space(&id)
                    .zip(self.wm.outputs.get(&place))
                    .map(|(space, screen)| space.assign_requested(&screen.output)),
                BarAsked::Make(place, name) => self
                    .wm
                    .outputs
                    .get(&place)
                    .map(|screen| screen.output.workspace_requested(name)),
            };
        }
    }

    pub(super) fn wm_workspaces_shown(&mut self) {
        if self.wm.workspaces.apply() {
            self.bars_follow();
        }
    }

    pub(in crate::wayland) fn wm_bar_asks_on(&mut self, lit: &[PlaceId]) {
        self.wm.workspaces.asks_on(lit);
    }

    pub(super) fn wm_workspaces_go(&mut self) {
        self.bars_forget_asks();
        self.wm.spaces.clear();
        self.wm.labels.clear();
        if self.wm.workspaces.clear() {
            self.bars_follow();
        }
    }
}

fn abilities(bits: u32) -> Option<Abilities> {
    (bits & !ABILITIES == 0).then_some(Abilities {
        activate: bits & 1 != 0,
        deactivate: bits & 2 != 0,
        remove: bits & 4 != 0,
        assign: bits & 8 != 0,
    })
}

fn states(bits: u32) -> Option<States> {
    (bits & !STATES == 0).then_some(States {
        active: bits & 1 != 0,
        urgent: bits & 2 != 0,
        hidden: bits & 4 != 0,
    })
}

impl Dispatch<BachWmWorkspaceV1, WorkspaceId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmWorkspaceV1,
        request: bach_wm_workspace_v1::Request,
        data: &WorkspaceId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        let id = *data;
        if state.wm.spaces.get(&id) != Some(resource) {
            return;
        }
        match request {
            bach_wm_workspace_v1::Request::Destroy => {}
            bach_wm_workspace_v1::Request::SetName { name } => {
                state.wm_space(|spaces| spaces.name(id, &name));
            }
            bach_wm_workspace_v1::Request::SetNumber { number } => {
                let number = (number != 0).then_some(number);
                state.wm_space(|spaces| spaces.change(id, |workspace| workspace.number = number));
            }
            bach_wm_workspace_v1::Request::SetOutput { output } => {
                let screen = output.and_then(|output| output.data::<PlaceId>().copied());
                state.wm_space(|spaces| spaces.change(id, |workspace| workspace.screen = screen));
            }
            bach_wm_workspace_v1::Request::SetState { state: bits } => match states(bits) {
                Some(states) => state
                    .wm_space(|spaces| spaces.change(id, |workspace| workspace.states = states)),
                None => state.wm_drop(Why::Workspace),
            },
            bach_wm_workspace_v1::Request::SetAbilities { abilities: bits } => {
                match abilities(bits) {
                    Some(abilities) => state.wm_space(|spaces| {
                        spaces.change(id, |workspace| workspace.abilities = abilities)
                    }),
                    None => state.wm_drop(Why::Workspace),
                }
            }
            bach_wm_workspace_v1::Request::SetCard { x, y, width } => {
                let at = Point { x, y };
                state.wm_space(|spaces| spaces.lay(id, Some(Card { at, width })));
            }
            bach_wm_workspace_v1::Request::RemoveCard => {
                state.wm_space(|spaces| spaces.lay(id, None));
            }
            bach_wm_workspace_v1::Request::SetCardLook {
                corners,
                frame,
                color,
            } => {
                let look = CardLook {
                    corners,
                    frame,
                    color,
                };
                state.wm_space(|spaces| spaces.frame(id, look));
            }
            bach_wm_workspace_v1::Request::SetLabel { label, x, y } => {
                let label = label_at(label, (x, y));
                state.wm_space(|spaces| spaces.change(id, |workspace| workspace.label = label));
            }
        }
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &BachWmWorkspaceV1,
        data: &WorkspaceId,
    ) {
        if state.wm.spaces.get(data) == Some(resource) {
            state.wm.spaces.remove(data);
            state.wm.workspaces.remove(*data);
        }
    }
}

use std::collections::BTreeMap;

use bach_model::{BarAsked, Listed, NAME_BYTES, PlaceId, WORKSPACE_ASKS, WorkspaceId};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::ext::workspace::v1::server::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1, GroupCapabilities},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1, State, WorkspaceCapabilities},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::Server;
use super::held::Kind;

pub const MANAGER_VERSION: u32 = 1;

#[derive(Default)]
pub(super) struct Bars {
    bars: Vec<Bar>,
}

struct Bar {
    manager: ExtWorkspaceManagerV1,
    groups: BTreeMap<PlaceId, Group>,
    spaces: BTreeMap<WorkspaceId, Told>,
    making: bool,
    pending: Vec<BarAsked>,
}

struct Group {
    handle: ExtWorkspaceGroupHandleV1,
    entered: Vec<WlOutput>,
}

struct Told {
    handle: ExtWorkspaceHandleV1,
    listed: Listed,
    group: Option<PlaceId>,
}

fn seen(group: &Group, told: &Told) -> bool {
    group.handle.is_alive() && told.handle.is_alive()
}

fn coordinates(number: Option<u32>) -> Vec<u8> {
    number.map_or_else(Vec::new, |number| number.to_ne_bytes().to_vec())
}

fn abilities(listed: &Listed) -> WorkspaceCapabilities {
    let mut abilities = WorkspaceCapabilities::empty();
    abilities.set(WorkspaceCapabilities::Activate, listed.abilities.activate);
    abilities.set(
        WorkspaceCapabilities::Deactivate,
        listed.abilities.deactivate,
    );
    abilities.set(WorkspaceCapabilities::Remove, listed.abilities.remove);
    abilities.set(WorkspaceCapabilities::Assign, listed.abilities.assign);
    abilities
}

fn making(making: bool) -> GroupCapabilities {
    if making {
        GroupCapabilities::CreateWorkspace
    } else {
        GroupCapabilities::empty()
    }
}

fn state(listed: &Listed) -> State {
    let mut state = State::empty();
    state.set(State::Active, listed.states.active);
    state.set(State::Urgent, listed.states.urgent);
    state.set(State::Hidden, listed.states.hidden);
    state
}

impl Bar {
    fn follow(
        &mut self,
        handle: &DisplayHandle,
        lit: &[(PlaceId, Output)],
        listed: &BTreeMap<WorkspaceId, Listed>,
        offered: bool,
    ) {
        let Some(client) = self.manager.client() else {
            return;
        };
        let mut changed = false;
        if self.making != offered {
            self.making = offered;
            for group in self.groups.values().filter(|group| group.handle.is_alive()) {
                group.handle.capabilities(making(offered));
                changed = true;
            }
        }
        let groups = &mut self.groups;
        self.spaces.retain(|id, told| {
            if listed.contains_key(id) {
                return true;
            }
            if let Some(group) = told.group.and_then(|place| groups.get(&place))
                && seen(group, told)
            {
                group.handle.workspace_leave(&told.handle);
                changed = true;
            }
            if told.handle.is_alive() {
                told.handle.removed();
                changed = true;
            }
            false
        });
        for (id, told) in &mut self.spaces {
            let now = listed.get(id).and_then(|listed| listed.group);
            if told.group != now {
                if let Some(group) = told.group.and_then(|place| groups.get(&place))
                    && seen(group, told)
                {
                    group.handle.workspace_leave(&told.handle);
                    changed = true;
                }
                told.group = None;
            }
        }
        self.pending.retain(|asked| match asked {
            BarAsked::Assign(_, place) | BarAsked::Make(place, _) => {
                lit.iter().any(|(lit, _)| lit == place)
            }
            _ => true,
        });
        groups.retain(|place, group| {
            let kept = lit.iter().any(|(lit, _)| lit == place);
            if !kept && group.handle.is_alive() {
                group.handle.removed();
                changed = true;
            }
            kept
        });
        for (place, output) in lit {
            if !groups.contains_key(place) {
                let Ok(made) = client
                    .create_resource::<ExtWorkspaceGroupHandleV1, PlaceId, Server>(
                        handle,
                        MANAGER_VERSION,
                        *place,
                    )
                else {
                    continue;
                };
                self.manager.workspace_group(&made);
                made.capabilities(making(offered));
                groups.insert(
                    *place,
                    Group {
                        handle: made,
                        entered: Vec::new(),
                    },
                );
                changed = true;
            }
            let Some(group) = groups.get_mut(place) else {
                continue;
            };
            let current: Vec<WlOutput> = output.client_outputs(&client).collect();
            let shown = group.handle.is_alive();
            group.entered.retain(|wl_output| {
                let kept = current.contains(wl_output);
                if !kept && shown && wl_output.is_alive() {
                    group.handle.output_leave(wl_output);
                    changed = true;
                }
                kept
            });
            for wl_output in current {
                if !group.entered.contains(&wl_output) {
                    if shown {
                        group.handle.output_enter(&wl_output);
                        changed = true;
                    }
                    group.entered.push(wl_output);
                }
            }
        }
        for (id, listed) in listed {
            match self.spaces.get_mut(id) {
                Some(told) => {
                    let shown = told.handle.is_alive();
                    if shown && told.listed.name != listed.name {
                        told.handle.name(listed.name.clone());
                        changed = true;
                    }
                    if shown && told.listed.number != listed.number {
                        told.handle.coordinates(coordinates(listed.number));
                        changed = true;
                    }
                    if shown && told.listed.states != listed.states {
                        told.handle.state(state(listed));
                        changed = true;
                    }
                    if shown && told.listed.abilities != listed.abilities {
                        told.handle.capabilities(abilities(listed));
                        changed = true;
                    }
                    told.listed = listed.clone();
                }
                None => {
                    let Ok(made) = client
                        .create_resource::<ExtWorkspaceHandleV1, WorkspaceId, Server>(
                            handle,
                            MANAGER_VERSION,
                            *id,
                        )
                    else {
                        continue;
                    };
                    self.manager.workspace(&made);
                    made.name(listed.name.clone());
                    made.coordinates(coordinates(listed.number));
                    made.state(state(listed));
                    made.capabilities(abilities(listed));
                    self.spaces.insert(
                        *id,
                        Told {
                            handle: made,
                            listed: listed.clone(),
                            group: None,
                        },
                    );
                    changed = true;
                }
            }
        }
        for (id, told) in &mut self.spaces {
            let now = listed.get(id).and_then(|listed| listed.group);
            if told.group != now
                && let Some(group) = now.and_then(|place| self.groups.get(&place))
            {
                if seen(group, told) {
                    group.handle.workspace_enter(&told.handle);
                    changed = true;
                }
                told.group = now;
            }
        }
        if changed {
            self.manager.done();
        }
    }
}

impl Server {
    pub(super) fn bars_follow(&mut self) {
        let lit: Vec<(PlaceId, Output)> = self
            .shown_outputs()
            .into_iter()
            .map(|(spot, output)| (spot.place, output))
            .collect();
        let places: Vec<PlaceId> = lit.iter().map(|(place, _)| *place).collect();
        self.wm_bar_asks_on(&places);
        let listed = self.wm_workspaces().listed(&places);
        let offered = self.wm_workspaces().making();
        let handle = self.handle.clone();
        self.bars.bars.retain(|bar| bar.manager.is_alive());
        for bar in &mut self.bars.bars {
            bar.follow(&handle, &lit, &listed, offered);
        }
    }

    fn bars_hold(&mut self, of: impl Fn(&Bar) -> Option<BarAsked>) {
        if let Some((bar, asked)) = self
            .bars
            .bars
            .iter_mut()
            .find_map(|bar| of(bar).map(|asked| (bar, asked)))
            && bar.pending.len() < WORKSPACE_ASKS
        {
            bar.pending.push(asked);
        }
    }

    fn bars_hold_for(
        &mut self,
        workspace: &ExtWorkspaceHandleV1,
        ask: impl Fn(WorkspaceId) -> BarAsked,
    ) {
        self.bars_hold(|bar| {
            bar.spaces
                .iter()
                .find(|(_, told)| told.handle == *workspace)
                .map(|(id, _)| ask(*id))
        });
    }

    pub(super) fn bars_forget_asks(&mut self) {
        for bar in &mut self.bars.bars {
            bar.pending.clear();
        }
    }

    #[cfg(test)]
    pub(super) fn bars_pending(&self) -> Vec<usize> {
        self.bars.bars.iter().map(|bar| bar.pending.len()).collect()
    }

    fn bars_commit(&mut self, manager: &ExtWorkspaceManagerV1) {
        let asks = self
            .bars
            .bars
            .iter_mut()
            .find(|bar| bar.manager == *manager)
            .map(|bar| std::mem::take(&mut bar.pending))
            .unwrap_or_default();
        if !asks.is_empty() {
            self.bars_ask(asks);
        }
    }

    fn bars_bound(&mut self, manager: ExtWorkspaceManagerV1) {
        self.bars.bars.push(Bar {
            manager: manager.clone(),
            groups: BTreeMap::new(),
            spaces: BTreeMap::new(),
            making: false,
            pending: Vec::new(),
        });
        self.bars_follow();
        if let Some(bar) = self.bars.bars.iter().find(|bar| bar.manager == manager)
            && bar.groups.is_empty()
            && bar.spaces.is_empty()
        {
            manager.done();
        }
    }

    fn bars_gone(&mut self, manager: &ExtWorkspaceManagerV1) {
        self.bars.bars.retain(|bar| bar.manager != *manager);
    }
}

impl GlobalDispatch<ExtWorkspaceManagerV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtWorkspaceManagerV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let manager = data_init.init(resource, ());
        state.made(client, Kind::Door);
        state.bars_bound(manager);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ExtWorkspaceManagerV1,
        request: ext_workspace_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            ext_workspace_manager_v1::Request::Commit => state.bars_commit(resource),
            ext_workspace_manager_v1::Request::Stop => resource.finished(),
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ExtWorkspaceManagerV1,
        _data: &(),
    ) {
        state.bars_gone(resource);
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ExtWorkspaceGroupHandleV1, PlaceId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ExtWorkspaceGroupHandleV1,
        request: ext_workspace_group_handle_v1::Request,
        data: &PlaceId,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if let ext_workspace_group_handle_v1::Request::CreateWorkspace { workspace } = request
            && workspace.len() <= NAME_BYTES
        {
            let place = *data;
            state.bars_hold(|bar| {
                bar.groups
                    .values()
                    .any(|group| group.handle == *resource)
                    .then(|| BarAsked::Make(place, workspace.clone()))
            });
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, WorkspaceId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ExtWorkspaceHandleV1,
        request: ext_workspace_handle_v1::Request,
        _data: &WorkspaceId,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            ext_workspace_handle_v1::Request::Activate => {
                state.bars_hold_for(resource, BarAsked::Activate);
            }
            ext_workspace_handle_v1::Request::Deactivate => {
                state.bars_hold_for(resource, BarAsked::Deactivate);
            }
            ext_workspace_handle_v1::Request::Remove => {
                state.bars_hold_for(resource, BarAsked::Remove);
            }
            ext_workspace_handle_v1::Request::Assign { workspace_group } => {
                state.bars_hold(|bar| {
                    let id = bar
                        .spaces
                        .iter()
                        .find(|(_, told)| told.handle == *resource)
                        .map(|(id, _)| *id)?;
                    let place = bar
                        .groups
                        .iter()
                        .find(|(_, group)| group.handle == workspace_group)
                        .map(|(place, _)| *place)?;
                    Some(BarAsked::Assign(id, place))
                });
            }
            _ => {}
        }
    }
}

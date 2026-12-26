use std::collections::BTreeMap;

use bach_model::{Rect, Window, WindowId};
use smithay::reexports::wayland_protocols::ext::foreign_toplevel_list::v1::server::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::Server;
use super::held::Kind;
use crate::control::spoken::new_run;

pub const LIST_VERSION: u32 = 1;
const NAME_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Mapped {
    pub(super) id: WindowId,
    pub(super) mapping: u64,
}

struct Entry {
    number: u64,
    mapping: u64,
    title: String,
    app: String,
}

struct List {
    object: ExtForeignToplevelListV1,
    client: ClientId,
    stopped: bool,
    handles: BTreeMap<u64, ExtForeignToplevelHandleV1>,
}

pub struct Handed(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowTold {
    pub identifier: String,
    pub title: String,
    pub app: String,
    pub seen: Option<Rect>,
    pub active: bool,
}

pub(super) struct Listed {
    offered: bool,
    run: String,
    made: u64,
    entries: BTreeMap<WindowId, Entry>,
    lists: Vec<List>,
}

impl Default for Listed {
    fn default() -> Listed {
        Listed {
            offered: false,
            run: new_run(),
            made: 0,
            entries: BTreeMap::new(),
            lists: Vec::new(),
        }
    }
}

fn plain(name: &str) -> String {
    let end = name.floor_char_boundary(NAME_BYTES);
    let name = name.get(..end).unwrap_or_default().chars();
    name.map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}

fn identifier(run: &str, number: u64) -> String {
    format!("{run}{number:016x}")
}

impl List {
    fn tells(&mut self, handle: &DisplayHandle, run: &str, entry: &Entry) {
        if self.stopped || self.handles.contains_key(&entry.number) {
            return;
        }
        let Some(client) = self.object.client() else {
            return;
        };
        let made = client.create_resource::<ExtForeignToplevelHandleV1, Handed, Server>(
            handle,
            LIST_VERSION,
            Handed(entry.number),
        );
        if let Ok(made) = made {
            self.object.toplevel(&made);
            made.identifier(identifier(run, entry.number));
            made.title(entry.title.clone());
            made.app_id(entry.app.clone());
            made.done();
            self.handles.insert(entry.number, made);
        }
    }

    fn is_over(&self) -> bool {
        !self.object.is_alive() && self.handles.is_empty()
    }
}

impl Server {
    pub(super) fn offers_list(&mut self) {
        if !self.listed.offered {
            self.listed.offered = true;
            self.handle
                .create_global::<Server, ExtForeignToplevelListV1, ()>(LIST_VERSION, ());
        }
    }

    pub(super) fn list_follows(&mut self) {
        if !self.listed.offered {
            return;
        }
        let seen = |window: &&Window| window.size.is_some() && !window.unseen;
        let shown = || self.shell.windows.stack().iter().filter(seen);
        let entries = &self.listed.entries;
        let known = |window: &Window| {
            let entry = entries.get(&window.id);
            entry.is_some_and(|entry| entry.mapping == window.mapping)
        };
        if shown().count() == entries.len() && shown().all(known) {
            return;
        }
        let shown: BTreeMap<WindowId, u64> =
            shown().map(|window| (window.id, window.mapping)).collect();
        let Listed { entries, lists, .. } = &mut self.listed;
        entries.retain(|id, entry| {
            let kept = shown.get(id) == Some(&entry.mapping);
            if !kept {
                for list in lists.iter_mut() {
                    if let Some(handle) = list.handles.get(&entry.number) {
                        handle.closed();
                    }
                }
            }
            kept
        });
        self.lists_end();
        for (id, mapping) in shown {
            if self.listed.entries.contains_key(&id) {
                continue;
            }
            let (title, app) = self.named(id);
            let listed = &mut self.listed;
            listed.made = listed.made.wrapping_add(1);
            let entry = Entry {
                number: listed.made,
                mapping,
                title,
                app,
            };
            for list in &mut listed.lists {
                list.tells(&self.handle, &listed.run, &entry);
            }
            listed.entries.insert(id, entry);
        }
    }

    #[cfg(test)]
    pub(super) fn doors_of_a_lister(&self) -> usize {
        self.held.of(&self.listed.lists[0].client).doors
    }

    fn lists_end(&mut self) {
        let held = &mut self.held;
        self.listed.lists.retain(|list| {
            let over = list.is_over();
            if over {
                held.gone(&list.client, Kind::Door);
            }
            !over
        });
    }

    pub(super) fn list_renames(&mut self, id: WindowId) {
        let (title, app) = self.named(id);
        let Listed { entries, lists, .. } = &mut self.listed;
        let Some(entry) = entries.get_mut(&id) else {
            return;
        };
        let (new_title, new_app) = (entry.title != title, entry.app != app);
        if !new_title && !new_app {
            return;
        }
        (entry.title, entry.app) = (title, app);
        for handle in lists
            .iter()
            .filter_map(|list| list.handles.get(&entry.number))
        {
            if new_title {
                handle.title(entry.title.clone());
            }
            if new_app {
                handle.app_id(entry.app.clone());
            }
            handle.done();
        }
    }

    pub(super) fn named(&self, id: WindowId) -> (String, String) {
        let about = self.about(id);
        let name = |name: Option<String>| plain(&name.unwrap_or_default());
        about.map_or_else(Default::default, |about| {
            (name(about.title), name(about.app_id))
        })
    }

    pub fn windows_told(&self) -> Vec<WindowTold> {
        let seen = self.in_sight();
        let entries = &self.listed.entries;
        let order = self.shell.windows.stack().iter().rev();
        order
            .filter_map(|window| Some((window.id, entries.get(&window.id)?)))
            .map(|(id, entry)| WindowTold {
                identifier: identifier(&self.listed.run, entry.number),
                title: entry.title.clone(),
                app: entry.app.clone(),
                seen: seen.get(&id).copied(),
                active: self.active(id),
            })
            .collect()
    }

    fn in_sight(&self) -> BTreeMap<WindowId, Rect> {
        if self.locked() {
            return BTreeMap::new();
        }
        let sights = self.shell.windows.in_sight().into_iter();
        sights
            .filter(|sight| !self.shell.dark.contains(&sight.on))
            .map(|sight| (sight.window, sight.area))
            .collect()
    }

    pub(super) fn window_named_by(&self, handle: &ExtForeignToplevelHandleV1) -> Option<Mapped> {
        let Handed(number) = handle.data::<Handed>()?;
        let mut entries = self.listed.entries.iter();
        let (id, entry) = entries.find(|(_, entry)| entry.number == *number)?;
        Some(Mapped {
            id: *id,
            mapping: entry.mapping,
        })
    }
}

impl GlobalDispatch<ExtForeignToplevelListV1, ()> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ExtForeignToplevelListV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let object = data_init.init(resource, ());
        state.made(client, Kind::Door);
        let mut list = List {
            object,
            client: client.id(),
            stopped: false,
            handles: BTreeMap::new(),
        };
        for entry in state.listed.entries.values() {
            list.tells(dhandle, &state.listed.run, entry);
        }
        state.listed.lists.push(list);
    }

    fn can_view(client: Client, _data: &()) -> bool {
        super::trusted(&client)
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &ExtForeignToplevelListV1,
        request: ext_foreign_toplevel_list_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if matches!(request, ext_foreign_toplevel_list_v1::Request::Stop) {
            let mut lists = state.listed.lists.iter_mut();
            if let Some(list) = lists.find(|list| list.object == *resource)
                && !std::mem::replace(&mut list.stopped, true)
            {
                resource.finished();
            }
        }
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        _resource: &ExtForeignToplevelListV1,
        _data: &(),
    ) {
        state.lists_end();
    }
}

impl Dispatch<ExtForeignToplevelHandleV1, Handed> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ExtForeignToplevelHandleV1,
        _request: ext_foreign_toplevel_handle_v1::Request,
        _data: &Handed,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &ExtForeignToplevelHandleV1,
        Handed(number): &Handed,
    ) {
        for list in &mut state.listed.lists {
            if list.handles.get(number) == Some(resource) {
                list.handles.remove(number);
            }
        }
        state.lists_end();
    }
}

use std::collections::BTreeMap;

use crate::geometry::Rect;
use crate::rules::{Rule, Seen, fits};
use crate::{Layout, Output, OutputId, Placement, WindowId, Wm};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub mode: String,
    pub windows: Vec<WindowState>,
    pub workspaces: Vec<WorkspaceState>,
    pub monitors: Vec<MonitorState>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    pub number: Option<u64>,
    pub parent: Option<u64>,
    pub app_id: String,
    pub title: String,
    pub workspace: Option<u32>,
    pub scratchpad: Option<String>,
    pub behind: Option<u64>,
    pub monitor: Option<String>,
    pub rect: Option<Rect>,
    pub spot: Option<Rect>,
    pub stack: Option<usize>,
    pub process: Option<u32>,
    pub shown: bool,
    pub focused: bool,
    pub floating: bool,
    pub fullscreen: bool,
    pub fake_fullscreen: bool,
    pub maximized: bool,
    pub pinned: bool,
    pub urgent: bool,
    pub x11: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceState {
    pub number: u32,
    pub name: Option<String>,
    pub given_name: Option<String>,
    pub monitor: Option<String>,
    pub monitor_index: Option<usize>,
    pub shown: bool,
    pub focused: bool,
    pub urgent: bool,
    pub layout: Layout,
    pub windows: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MonitorState {
    pub name: Option<String>,
    pub own_name: Option<String>,
    pub rect: Rect,
    pub free: Rect,
    pub workspace: Option<u32>,
    pub focused: bool,
    pub held: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuledWindow {
    pub number: Option<u64>,
    pub app_id: String,
    pub title: String,
    pub dialog: bool,
    pub at_startup: bool,
    pub x11: bool,
}

impl RuledWindow {
    pub fn lines(&self, rules: &[Rule]) -> Vec<usize> {
        let seen = Seen {
            app_id: &self.app_id,
            title: &self.title,
            dialog: self.dialog,
            at_startup: self.at_startup,
            x11: self.x11,
        };
        let of_this = rules.iter().filter(|rule| fits(rule, seen));
        of_this.map(|rule| rule.line).collect()
    }
}

impl Output {
    fn name(&self) -> Option<String> {
        self.given.clone().or_else(|| self.identity.clone())
    }
}

impl Wm {
    fn number(&self, id: Option<WindowId>) -> Option<u64> {
        self.windows.get(&id?)?.number
    }

    fn monitor_of(&self, number: u32) -> Option<&Output> {
        self.outputs.get(&self.workspaces.get(&number)?.output?)
    }

    pub(crate) fn spots(&self) -> BTreeMap<WindowId, Placement> {
        let mut spots = self.placements.clone();
        for (number, workspace) in &self.workspaces {
            let output = workspace.output;
            let shown = |id| self.outputs.get(&id).and_then(|output| output.shown);
            if let Some(output) = output.filter(|id| shown(*id) != Some(*number)) {
                self.place_on(output, *number, &mut spots);
            }
        }
        spots
    }

    pub fn state(&self) -> State {
        let focus = self.focused_window();
        let stack = self.stack();
        let spots = self.spots();
        let mut windows: Vec<WindowState> = self
            .windows
            .iter()
            .filter(|(_, window)| window.has_a_spot())
            .map(|(id, window)| {
                let front = window.behind.and_then(|front| self.windows.get(&front));
                let stands = front.unwrap_or(window);
                let workspace = stands.placed.then_some(stands.workspace);
                let shown = self.visible(*id);
                let place = spots.get(id);
                let stands_at = |place: &Placement| {
                    let border = place.look.border.around();
                    place.rect.map(|rect| rect.inset(-border))
                };
                let uncovered = |place: &Placement| {
                    let look = |rect| self.look_of(*id).fitting(rect);
                    place
                        .home
                        .map(|rect| rect.inset(-look(rect).border.around()))
                };
                let rect = place.and_then(stands_at);
                WindowState {
                    number: window.number,
                    parent: self.number(window.parent),
                    app_id: window.app_id.clone().unwrap_or_default(),
                    title: window.title.clone().unwrap_or_default(),
                    workspace,
                    scratchpad: stands.pad.clone(),
                    behind: self.number(window.behind),
                    monitor: workspace
                        .and_then(|number| self.monitor_of(number))
                        .and_then(Output::name),
                    rect: rect.filter(|_| shown),
                    spot: place.and_then(uncovered).or(rect),
                    stack: stack.iter().position(|one| one == id).filter(|_| shown),
                    process: window.process,
                    shown,
                    focused: focus == Some(*id),
                    floating: window.floating,
                    fullscreen: window.fullscreen,
                    fake_fullscreen: window.fake_fullscreen,
                    maximized: window.maximized,
                    pinned: window.pinned,
                    urgent: window.urgent,
                    x11: window.x11,
                }
            })
            .collect();
        windows.sort_by_key(|window| {
            let away = window.workspace.is_none();
            let pad = window.scratchpad.clone().filter(|_| away);
            (away, window.workspace, pad, window.number)
        });
        let in_view = self.in_view();
        let workspaces = self
            .workspaces
            .iter()
            .map(|(number, workspace)| {
                let here = || {
                    windows.iter().filter(|window| {
                        window.workspace == Some(*number) && window.behind.is_none()
                    })
                };
                let monitor = self.monitor_of(*number);
                WorkspaceState {
                    number: *number,
                    name: self.name_of(*number).map(str::to_string),
                    given_name: workspace.by_hand_named.clone(),
                    monitor: monitor.and_then(Output::name),
                    monitor_index: workspace
                        .output
                        .and_then(|on| self.outputs.keys().position(|id| *id == on)),
                    shown: monitor.is_some_and(|monitor| monitor.shown == Some(*number)),
                    focused: in_view == Some(*number),
                    urgent: here().any(|window| window.urgent),
                    layout: self.layout_of(*number),
                    windows: here().count(),
                }
            })
            .collect();
        let monitor = |(id, output): (&OutputId, &Output)| MonitorState {
            name: output.name(),
            own_name: output.identity.clone(),
            rect: output.rect,
            free: output.room(),
            workspace: output.shown,
            focused: self.focused_output == Some(*id),
            held: output.held,
        };
        State {
            mode: self.mode.clone(),
            monitors: self.outputs.iter().map(monitor).collect(),
            workspaces,
            windows,
        }
    }

    pub fn ruled(&self) -> Vec<RuledWindow> {
        let mut windows: Vec<RuledWindow> = self
            .windows
            .values()
            .filter(|window| window.has_a_spot())
            .map(|window| {
                let seen = window.seen();
                RuledWindow {
                    number: window.number,
                    app_id: seen.app_id.to_string(),
                    title: seen.title.to_string(),
                    dialog: seen.dialog,
                    at_startup: seen.at_startup,
                    x11: seen.x11,
                }
            })
            .collect();
        windows.sort_by_key(|window| window.number);
        windows
    }
}

#[cfg(test)]
mod tests;

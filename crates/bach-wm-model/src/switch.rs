use std::collections::{BTreeMap, BTreeSet};

use crate::keys::{SHIFT, Way};
use crate::{Output, OutputId, Window, WindowId, Wm, Workspace};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Before {
    workspaces: BTreeMap<u32, Workspace>,
    outputs: BTreeMap<OutputId, Output>,
    windows: BTreeMap<WindowId, Window>,
    focused_output: Option<OutputId>,
    left_in: Option<u32>,
    adrift: BTreeSet<u32>,
    here: Option<u32>,
    previous: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Switch {
    order: Vec<WindowId>,
    at: Option<usize>,
    held: u32,
    before: Before,
    given: BTreeSet<WindowId>,
}

impl Switch {
    pub(crate) fn size_sent(&mut self, id: WindowId, size: (i32, i32)) {
        let its_own = self
            .before
            .windows
            .get(&id)
            .is_none_or(|old| [old.sent.size, old.own_size()].contains(&Some(size)));
        if its_own {
            self.given.remove(&id);
        } else {
            self.given.insert(id);
        }
    }

    pub(crate) fn size_back(&mut self, id: WindowId) {
        self.given.remove(&id);
    }

    pub(crate) fn size_taken(&mut self, id: WindowId, size: (i32, i32)) {
        if !self.given.contains(&id)
            && let Some(old) = self.before.windows.get_mut(&id)
        {
            old.size = size;
        }
    }
}

fn step(at: Option<usize>, count: usize, way: Way) -> usize {
    let last = count.saturating_sub(1);
    match (at, way) {
        (Some(at), Way::Next) if at < last => at + 1,
        (Some(at), Way::Previous) if at > 0 => at - 1,
        (_, Way::Next) => 0,
        (_, Way::Previous) => last,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Passed {
    window: Option<WindowId>,
}

impl Passed {
    pub(crate) fn by(self, id: WindowId) -> bool {
        self.window == Some(id)
    }
}

impl Wm {
    pub(crate) fn passes(&self) -> Passed {
        let shown = self.in_view();
        let workspace = shown.and_then(|number| self.workspaces.get(&number));
        Passed {
            window: workspace.and_then(|workspace| workspace.history.last().copied()),
        }
    }

    pub(crate) fn switch_window(&mut self, way: Way) {
        let held = self.pressed_with & !SHIFT;
        let mut switch = match self.switch.take() {
            Some(switch) if switch.held == held => {
                self.put_back(&switch);
                switch
            }
            _ => {
                self.remember_focus();
                let focused = self.focused_window();
                let order = self.last_used_first();
                Switch {
                    at: order.iter().position(|id| Some(*id) == focused),
                    order,
                    held,
                    before: self.as_it_stands(),
                    given: BTreeSet::new(),
                }
            }
        };
        let at = step(switch.at, switch.order.len(), way);
        switch.at = Some(at);
        if let Some(id) = switch.order.get(at).copied()
            && self.focused_window() != Some(id)
        {
            self.come_up(id);
        }
        self.switch = Some(switch);
        if held == 0 {
            self.switch_ends();
        }
    }

    pub fn modifiers_let_go(&mut self) {
        self.watch_sent = 0;
        self.switch_ends();
    }

    pub(crate) fn switch_ends(&mut self) {
        if self.switch.take().is_some() {
            self.remember_focus();
        }
    }

    pub(crate) fn is_switching(&self) -> bool {
        self.switch.is_some()
    }

    pub(crate) fn switches_with(&self, modifiers: u32) -> bool {
        self.switch
            .as_ref()
            .is_some_and(|switch| switch.held == modifiers & !SHIFT)
    }

    pub(crate) fn asks_while_switching(&mut self, id: WindowId) -> bool {
        let Some(switch) = &mut self.switch else {
            return false;
        };
        if let Some(window) = switch.before.windows.get_mut(&id) {
            window.urgent = true;
        }
        true
    }

    pub(crate) fn watch_wanted(&mut self) -> Option<u32> {
        let wanted = self.switch.as_ref().map_or(0, |switch| switch.held);
        (std::mem::replace(&mut self.watch_sent, wanted) != wanted).then_some(wanted)
    }

    pub(crate) fn remember_focus(&mut self) {
        if self.is_switching() || self.is_open() {
            return;
        }
        let windows = &self.windows;
        self.recent.retain(|id| windows.contains_key(id));
        let Some(id) = self.focused_window() else {
            return;
        };
        self.passed = self.passed.filter(|passed| passed.by(id));
        if self.passed.is_none() && self.recent.first() != Some(&id) {
            self.recent.retain(|other| *other != id);
            self.recent.insert(0, id);
        }
    }

    fn last_used_first(&self) -> Vec<WindowId> {
        let within_reach = |id: &WindowId| {
            self.windows
                .get(id)
                .is_some_and(|window| window.placed && self.can_be_seen(window.workspace))
        };
        let mut order: Vec<WindowId> = self.recent.iter().copied().filter(within_reach).collect();
        let mut listed: BTreeSet<WindowId> = order.iter().copied().collect();
        for workspace in self.workspaces.values() {
            for id in workspace.history.iter().rev() {
                if within_reach(id) && listed.insert(*id) {
                    order.push(*id);
                }
            }
        }
        order
    }

    pub(crate) fn can_come_up(&self, id: WindowId) -> bool {
        let window = self.windows.get(&self.in_front_of(id));
        window.is_some_and(|window| window.stowed || self.can_be_seen(window.workspace))
    }

    fn can_be_seen(&self, number: u32) -> bool {
        let on_a_held_screen = self
            .workspaces
            .get(&number)
            .and_then(|workspace| workspace.output)
            .and_then(|id| self.outputs.get(&id))
            .is_some_and(|output| output.held);
        !on_a_held_screen || self.outputs.values().all(|output| output.held)
    }

    fn as_it_stands(&self) -> Before {
        Before {
            workspaces: self.workspaces.clone(),
            outputs: self.outputs.clone(),
            windows: self.windows.clone(),
            focused_output: self.focused_output,
            left_in: self.left_in,
            adrift: self.adrift.clone(),
            here: self.here,
            previous: self.previous,
        }
    }

    fn put_back(&mut self, switch: &Switch) {
        let before = &switch.before;
        self.workspaces.clone_from(&before.workspaces);
        self.outputs.clone_from(&before.outputs);
        self.focused_output = before.focused_output;
        self.left_in = before.left_in;
        self.adrift.clone_from(&before.adrift);
        self.here = before.here;
        self.previous = before.previous;
        for (id, old) in &before.windows {
            let Some(window) = self.windows.get_mut(id) else {
                continue;
            };
            window.workspace = old.workspace;
            window.crossed = old.crossed;
            window.float_at = old.float_at;
            window.spot = old.spot;
            window.unsure = old.unsure;
            let mut sent = old.sent.clone();
            if switch.given.contains(id) {
                sent.size = sent.size.or(old.own_size());
                if old.own_size().is_some() {
                    window.size = old.size;
                    window.late = window.sent.size;
                }
            } else {
                sent.size = window.sent.size;
            }
            window.sent_before.get_or_insert(sent);
            window.fullscreen = old.fullscreen;
            window.fake_fullscreen = old.fake_fullscreen;
            window.maximized = old.maximized;
            window.pinned = old.pinned;
            window.pin_waits = old.pin_waits;
            window.pinned_home.clone_from(&old.pinned_home);
            window.urgent |= old.urgent;
        }
    }

    pub(crate) fn step_workspace(&mut self, way: Way) {
        let here = self.in_view();
        let mut numbers = self
            .workspaces
            .keys()
            .copied()
            .filter(|number| self.can_be_seen(*number));
        let next = match way {
            Way::Next => numbers
                .clone()
                .find(|number| here.is_some_and(|here| *number > here))
                .or_else(|| numbers.next()),
            Way::Previous => numbers
                .clone()
                .rfind(|number| here.is_some_and(|here| *number < here))
                .or_else(|| numbers.next_back()),
        };
        if let Some(number) = next {
            self.show_workspace(number);
        }
    }
}

#[cfg(test)]
mod tests;

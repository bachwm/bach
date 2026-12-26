use crate::pads::FIRST_SPOT;
use crate::places::Whose;
use crate::rules::Wanted;
use crate::{WindowId, Wm, wants_float};

impl Wm {
    pub fn window_process(&mut self, id: WindowId, process: u32, started_by: Vec<u32>) {
        if let Some(window) = self.windows.get_mut(&id) {
            window.process = Some(process);
            window.started_by = started_by;
        }
    }

    pub fn is_swallowed(&self, id: WindowId) -> bool {
        self.windows
            .get(&id)
            .is_some_and(|window| window.behind.is_some())
    }

    pub(crate) fn behind(&self, front: WindowId) -> Option<WindowId> {
        self.windows
            .iter()
            .find(|(_, window)| window.behind == Some(front))
            .map(|(id, _)| *id)
    }

    pub(crate) fn in_front_of(&self, id: WindowId) -> WindowId {
        self.windows
            .get(&id)
            .and_then(|window| window.behind)
            .unwrap_or(id)
    }

    pub(crate) fn stands_over(&self, id: WindowId) -> Option<WindowId> {
        let parent = self.windows.get(&id)?.parent?;
        Some(self.in_front_of(parent)).filter(|over| *over != id)
    }

    pub(crate) fn swallower_of(&self, id: WindowId, wanted: &Wanted) -> Option<WindowId> {
        let window = self.windows.get(&id)?;
        let own_place = wanted.place.is_some()
            || wanted.float == Some(true)
            || wanted.pin == Some(true)
            || window.parent.is_some()
            || wants_float(window);
        let swallowed = wanted.swallowed.unwrap_or(wanted.swallow != Some(true));
        if own_place || !swallowed {
            return None;
        }
        let owns = |process: &u32| {
            self.windows
                .iter()
                .any(|(other, window)| *other != id && window.process == Some(*process))
        };
        let starter = window.started_by.iter().copied().find(owns)?;
        let used_last = self
            .windows
            .iter()
            .filter(|(other, window)| {
                **other != id
                    && window.has_a_spot()
                    && window.parent.is_none()
                    && window.process == Some(starter)
            })
            .map(|(other, _)| *other)
            .min_by_key(|other| {
                let shown = self.in_front_of(*other);
                let used = self.recent.iter().position(|id| *id == shown);
                used.unwrap_or(usize::MAX)
            })?;
        let window = self.windows.get(&used_last)?;
        let free = window.placed && window.swallows && self.behind(used_last).is_none();
        free.then_some(used_last)
    }

    pub(crate) fn asks_with_front(&mut self, back: WindowId) {
        let Some(window) = self.windows.get(&back) else {
            return;
        };
        let (urgent, asked) = (window.urgent, window.asked);
        let front = window.behind.and_then(|front| self.windows.get_mut(&front));
        if let Some(front) = front {
            front.urgent |= urgent;
            front.asked = front.asked.max(asked);
        }
    }

    pub(crate) fn swallow(&mut self, back: WindowId, front: WindowId, wanted: &Wanted) {
        let Some(old) = self.windows.get_mut(&back) else {
            return;
        };
        old.behind = Some(front);
        let (fullscreen, maximized) = (old.fullscreen, old.maximized);
        self.stand_in_for(back, front);
        self.asks_with_front(back);
        let Some(new) = self.windows.get_mut(&front) else {
            return;
        };
        let asked_fullscreen = wanted.fullscreen.or(new.asked_fullscreen.take());
        let asked_maximized = wanted.maximize.or(new.asked_maximized.take());
        new.asked_fullscreen = None;
        new.asked_maximized = None;
        new.fullscreen = fullscreen;
        new.maximized = maximized;
        new.chosen = true;
        new.remembered = Whose::of(new.seen()).filter(|_| wanted.remember == Some(true));
        new.at_startup |= self.starting_up;
        new.look = None;
        let quiet = wanted.focus == Some(false);
        let here = (self.focused_output, self.left_in);
        if let Some(on) = asked_fullscreen {
            self.set_fullscreen(front, on);
        }
        if let Some(on) = asked_maximized {
            self.set_maximized(front, on);
        }
        if quiet {
            (self.focused_output, self.left_in) = here;
        }
        self.takes_activation(front, quiet);
    }

    pub(crate) fn give_back(&mut self, front: WindowId) {
        let Some(back) = self.behind(front) else {
            return;
        };
        let (fullscreen, maximized) = (self.is_fullscreen(front), self.is_maximized(front));
        self.stand_in_for(front, back);
        if let Some(window) = self.windows.get_mut(&back) {
            window.behind = None;
            window.chosen = true;
            window.fullscreen &= fullscreen;
            window.maximized &= maximized;
        }
    }

    fn stand_in_for(&mut self, old: WindowId, new: WindowId) {
        self.let_go_of(old);
        let Some(left) = self.windows.get_mut(&old) else {
            return;
        };
        let place = left.clone();
        left.placed = false;
        left.stowed = false;
        left.floating = false;
        left.float_at = None;
        left.spot = None;
        left.unsure = false;
        left.pinned = false;
        left.pin_waits = false;
        left.pinned_home = None;
        left.pad = None;
        if let Some(window) = self.windows.get_mut(&new) {
            window.placed = place.placed;
            window.stowed = place.stowed;
            window.floating = place.floating;
            window.float_at = place.float_at;
            window.share = place.share;
            window.spot = place.spot;
            window.unsure = place.unsure;
            window.pinned = place.pinned;
            window.pin_waits = place.pin_waits;
            window.pinned_home = place.pinned_home;
            window.pad = place.pad;
            window.workspace = place.workspace;
        }
        let rename = |ids: &mut Vec<WindowId>| {
            for id in ids.iter_mut().filter(|id| **id == old) {
                *id = new;
            }
        };
        rename(&mut self.shelf);
        self.recent.retain(|id| *id != new);
        rename(&mut self.recent);
        if let Some(workspace) = self.workspaces.get_mut(&place.workspace) {
            workspace.tree.hand_over(old, new);
            rename(&mut workspace.floats);
            rename(&mut workspace.history);
            workspace.eye.hand_over(old, new);
        }
        if self.pointer_over == Some(old) {
            self.pointer_over = None;
        }
        if let Some(placement) = self.placements.remove(&old) {
            self.placements.insert(new, placement);
        }
    }

    pub(crate) fn unswallow(&mut self, front: WindowId) {
        let Some(back) = self.behind(front) else {
            return;
        };
        let Some(window) = self.windows.get_mut(&front).filter(|window| window.placed) else {
            return;
        };
        window.fullscreen = false;
        window.maximized = false;
        let (number, floating) = (window.workspace, window.floating);
        let beside = self.beside(number, None).map(|_| front);
        let Some(window) = self.windows.get_mut(&back) else {
            return;
        };
        window.behind = None;
        window.placed = true;
        window.workspace = number;
        window.crossed = None;
        window.floating = floating;
        window.spot = floating.then_some(FIRST_SPOT);
        window.chosen = true;
        window.fullscreen = false;
        window.maximized = false;
        self.recent.retain(|id| *id != back);
        let used = self.recent.iter().position(|id| *id == front);
        let after = used.map_or(self.recent.len(), |at| at + 1);
        self.recent.insert(after, back);
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return;
        };
        let under = |ids: &[WindowId]| ids.iter().position(|id| *id == front).unwrap_or(0);
        if floating {
            workspace.floats.insert(under(&workspace.floats), back);
        } else {
            workspace.tree.insert(back, beside);
        }
        workspace.history.insert(under(&workspace.history), back);
    }
}

#[cfg(test)]
mod tests;

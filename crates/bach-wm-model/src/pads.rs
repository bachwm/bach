use std::time::Duration;

use crate::places::Whose;
use crate::rules::{Edge, Length, Place, Spot, Wanted};
use crate::{Order, Window, WindowId, Wm};

const STARTS_WITHIN: Duration = Duration::from_secs(10);
const COMES_WITHIN: Duration = Duration::from_secs(60);

const PAD_NAME_MOST: usize = 32;

pub(crate) const FIRST_SPOT: Spot = Spot {
    size: Some((Length::Percent(50), Length::Percent(75))),
    position: Some((Edge::Middle, Edge::Middle)),
};

pub(crate) fn is_a_name(pad: &str) -> bool {
    pad.len() <= PAD_NAME_MOST
        && pad
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    at: Duration,
    came: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Summoned {
    Window(WindowId),
    New(WindowId),
    Family(WindowId),
}

impl Summoned {
    fn id(self) -> WindowId {
        match self {
            Summoned::Window(id) | Summoned::New(id) | Summoned::Family(id) => id,
        }
    }
}

impl Window {
    pub(crate) fn has_a_spot(&self) -> bool {
        self.placed || self.stowed || self.behind.is_some()
    }
}

impl Wm {
    pub fn is_stowed(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| window.stowed)
    }

    pub(crate) fn send_to_pad(&mut self, id: WindowId, pad: String) {
        self.let_go_of(id);
        let rect = if self.is_floating(id) {
            let whole = self.is_fullscreen(id) || self.is_maximized(id);
            let unplaced = self
                .windows
                .get(&id)
                .is_some_and(|window| window.float_at.is_none());
            if whole && unplaced {
                self.home(id).map(|rect| self.relative(id, rect))
            } else {
                self.float_rect(id)
            }
        } else {
            None
        };
        let Some(window) = self.windows.get_mut(&id).filter(|window| window.placed) else {
            return;
        };
        if !window.floating {
            window.floating = true;
            window.float_at = None;
            window.spot = Some(FIRST_SPOT);
            window.unsure = false;
        } else if rect.is_some() {
            window.float_at = rect;
            window.spot = None;
            window.unsure = false;
        }
        window.chosen = true;
        window.fullscreen = false;
        window.maximized = false;
        window.pinned = false;
        window.pin_waits = false;
        window.pinned_home = None;
        self.calls.remove(&pad);
        if let Some(left) = window.pad.replace(pad) {
            self.calls.remove(&left);
        }
        window.placed = false;
        window.stowed = true;
        let number = window.workspace;
        if let Some(workspace) = self.workspaces.get_mut(&number) {
            workspace.tree.remove(id);
            workspace.floats.retain(|other| *other != id);
            workspace.history.retain(|other| *other != id);
        }
        self.end_maximize_under_focus(number);
        if self.pointer_over == Some(id) {
            self.pointer_over = None;
        }
        self.placements.remove(&id);
        self.shelf.push(id);
    }

    pub(crate) fn open_in_pad(&mut self, id: WindowId, pad: String, wanted: &Wanted) {
        let beside = self
            .focused_window()
            .and_then(|focused| self.windows.get(&focused))
            .is_some_and(|focused| focused.pad.as_ref() == Some(&pad));
        let now = self.now;
        let called = self.calls.get_mut(&pad).is_some_and(|call| {
            call.came = true;
            now.saturating_sub(call.at) < COMES_WITHIN
        });
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        window.remembered = Whose::of(window.seen()).filter(|_| wanted.remember == Some(true));
        let left = window
            .remembered
            .as_ref()
            .and_then(|whose| self.places.of(whose));
        window.spot = left.or(Some(Spot {
            size: wanted.size.or(FIRST_SPOT.size),
            position: wanted.position.or(FIRST_SPOT.position),
        }));
        window.at_startup |= self.starting_up;
        window.look = None;
        window.floating = true;
        window.chosen = false;
        window.fullscreen = false;
        window.maximized = false;
        window.asked_fullscreen = None;
        window.asked_maximized = None;
        window.pad = Some(pad);
        window.stowed = true;
        let activate = std::mem::take(&mut window.activate);
        self.shelf.push(id);
        if called || beside || activate {
            let later = self.summoned.clone();
            self.bring_back(id);
            if !later.is_empty() {
                self.summoned = later;
            }
        }
    }

    pub(crate) fn call_pad(&mut self, pad: &str) -> Vec<Order> {
        let of_pad = |id: &WindowId| {
            self.windows
                .get(id)
                .is_some_and(|window| window.pad.as_deref() == Some(pad))
        };
        if let Some(id) = self.focused_window().filter(of_pad) {
            self.send_to_pad(id, pad.to_string());
            return Vec::new();
        }
        let here = self.in_view();
        let out = self
            .windows
            .iter()
            .filter(|(id, window)| window.placed && of_pad(id))
            .max_by_key(|(id, window)| {
                let recent = self
                    .workspaces
                    .get(&window.workspace)
                    .and_then(|workspace| workspace.history.iter().position(|other| other == *id));
                (Some(window.workspace) == here, recent)
            })
            .map(|(id, _)| *id);
        if let Some(id) = out {
            self.let_go_of(id);
            if let Some(number) = here {
                self.send_to_workspace(id, number);
            }
            self.activation_requested(id, true);
        } else if let Some(id) = self
            .shelf
            .iter()
            .copied()
            .find(|id| of_pad(id) && self.waits_for(*id).is_none())
        {
            self.bring_back(id);
        } else {
            return self.start_for_pad(pad);
        }
        Vec::new()
    }

    fn start_for_pad(&mut self, pad: &str) -> Vec<Order> {
        let now = self.now;
        self.calls
            .retain(|_, call| now.saturating_sub(call.at) < COMES_WITHIN);
        if let Some(id) = self.opens_next_in(pad) {
            self.wish_for(Some(id));
            self.calls.insert(
                pad.to_string(),
                Call {
                    at: now,
                    came: true,
                },
            );
            return Vec::new();
        }
        let Some(program) = self.settings.scratchpads.get(pad) else {
            return Vec::new();
        };
        let starting = self
            .calls
            .get(pad)
            .is_some_and(|call| !call.came && now.saturating_sub(call.at) < STARTS_WITHIN);
        if starting {
            return Vec::new();
        }
        self.calls.insert(
            pad.to_string(),
            Call {
                at: now,
                came: false,
            },
        );
        vec![Order::SpawnForPad(pad.to_string(), program.clone())]
    }

    pub fn not_started(&mut self, pad: &str) {
        self.calls.remove(pad);
    }

    fn opens_next_in(&mut self, pad: &str) -> Option<WindowId> {
        for window in self.windows.values_mut() {
            window.at_startup |= self.starting_up && !window.has_a_spot();
        }
        let opens = |window: &Window| {
            !window.has_a_spot()
                && window.parent.is_none()
                && matches!(
                    self.wanted_at_first(window).place,
                    Some(Place::Scratchpad(ruled)) if ruled == pad
                )
        };
        let mut windows = self.windows.iter().rev();
        windows.find(|(_, window)| opens(window)).map(|(id, _)| *id)
    }

    fn waits_for(&self, id: WindowId) -> Option<WindowId> {
        self.windows
            .get(&id)
            .filter(|window| window.stowed && !window.chosen)
            .and_then(|_| self.stands_over(id))
            .filter(|parent| self.is_stowed(*parent))
    }

    pub(crate) fn wait_with(&mut self, id: WindowId, parent: WindowId) {
        let pad = self
            .windows
            .get(&parent)
            .and_then(|parent| parent.pad.clone())
            .unwrap_or_default();
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        window.at_startup |= self.starting_up;
        window.activate = false;
        window.look = None;
        window.floating = true;
        window.chosen = false;
        window.fullscreen = false;
        window.maximized = false;
        window.asked_fullscreen = None;
        window.asked_maximized = None;
        window.pad = Some(pad);
        window.stowed = true;
        self.shelf.push(id);
    }

    pub(crate) fn leave_pad_for_parent(&mut self, id: WindowId) {
        let Some(window) = self
            .windows
            .get(&id)
            .filter(|window| window.pad.is_some() && !window.chosen && window.parent.is_some())
        else {
            return;
        };
        let parent = self.stands_over(id);
        let waits_too = parent
            .and_then(|parent| self.windows.get(&parent))
            .is_some_and(|parent| !parent.has_a_spot());
        if window.placed && waits_too {
            return;
        }
        let parent = parent.filter(|parent| self.is_stowed(*parent));
        let number = window.workspace;
        let seen = window.placed && self.visible(id) && !self.covered(id);
        let had_focus = self.focused_window() == Some(id);
        self.place_anew(id);
        self.bring_dialogs_of(id);
        if let Some(parent) = parent.filter(|_| seen) {
            let first = self.first_waited_for(parent);
            self.stand_on(first, number);
            self.bring_dialogs_of(first);
            if had_focus && self.summoned.is_empty() {
                self.summon(Summoned::Window(id));
            }
        }
    }

    pub(crate) fn reconcile_pads(&mut self) {
        let late: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(id, window)| window.pad.is_some() && self.waits_for(**id).is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in late {
            self.leave_pad_for_parent(id);
        }
    }

    fn first_waited_for(&self, id: WindowId) -> WindowId {
        let mut id = id;
        let mut left = self.shelf.len();
        while let Some(parent) = self.waits_for(id).filter(|_| left > 0) {
            id = parent;
            left -= 1;
        }
        id
    }

    fn place_anew(&mut self, id: WindowId) {
        let Some(window) = self.windows.get_mut(&id) else {
            return;
        };
        self.releasing = true;
        if let Some(workspace) = self.workspaces.get_mut(&window.workspace) {
            workspace.floats.retain(|other| *other != id);
            workspace.history.retain(|other| *other != id);
        }
        window.placed = false;
        window.stowed = false;
        window.pad = None;
        window.fullscreen = false;
        window.maximized = false;
        window.float_at = None;
        window.spot = None;
        window.unsure = false;
        if self.drag.is_some_and(|drag| drag.window == id) {
            self.drag = None;
        }
        self.shelf.retain(|other| *other != id);
        self.placements.remove(&id);
    }

    fn bring_dialogs_of(&mut self, id: WindowId) {
        let mut parents = vec![id];
        while let Some(parent) = parents.pop() {
            let waiting: Vec<WindowId> = self
                .shelf
                .iter()
                .copied()
                .filter(|id| {
                    let waits = self.windows.get(id).is_some_and(|window| !window.chosen);
                    waits && self.stands_over(*id) == Some(parent)
                })
                .collect();
            for id in waiting {
                self.place_anew(id);
                parents.push(id);
            }
        }
    }

    pub(crate) fn bring_back(&mut self, asked: WindowId) {
        let id = self.first_waited_for(asked);
        let others_come = self.settling();
        self.stand_on(id, self.in_view().unwrap_or(1));
        self.activation_requested(id, true);
        if others_come {
            self.forget_earlier_wishes(Some(asked));
        }
        self.bring_dialogs_of(id);
        if !others_come {
            self.summoned.clear();
        }
        if asked != id {
            self.summon(Summoned::Window(asked));
        } else if others_come {
            self.summon(Summoned::Family(id));
        }
    }

    pub(crate) fn summon(&mut self, summoned: Summoned) {
        let same = |other: &Summoned| other.id() == summoned.id();
        let known = self.summoned.iter().position(same);
        let known = known.map(|at| self.summoned.remove(at));
        self.summoned.push(match (known, summoned) {
            (Some(known), Summoned::New(_)) => known,
            _ => summoned,
        });
    }

    pub(crate) fn is_summoned_last(&self, id: WindowId) -> bool {
        self.summoned.last().is_some_and(|last| last.id() == id)
    }

    pub(crate) fn last_summoned(&self) -> Option<WindowId> {
        let there = |summoned: &&Summoned| self.windows.contains_key(&summoned.id());
        match *self.summoned.iter().rev().find(there)? {
            Summoned::Window(id) | Summoned::New(id) => Some(id),
            Summoned::Family(id) => Some(self.front_of_family(id)),
        }
    }

    pub(crate) fn wish_for(&mut self, id: Option<WindowId>) {
        let Some(wished) = id.filter(|_| self.settling()) else {
            self.forget_earlier_wishes(id);
            self.summoned.clear();
            return;
        };
        self.forget_earlier_wishes(id);
        self.summon(Summoned::Window(wished));
    }

    pub(crate) fn settling(&self) -> bool {
        let asked = |window: &Window| window.activate && !window.has_a_spot();
        self.releasing || self.windows.values().any(asked)
    }

    pub(crate) fn forget_earlier_wishes(&mut self, but: Option<WindowId>) {
        let comes_anyway = |id: &WindowId| {
            let parent = self.stands_over(*id);
            let parent = parent.and_then(|parent| self.windows.get(&parent));
            parent.is_some_and(|parent| parent.placed)
        };
        let earlier: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(id, window)| Some(**id) != but && window.activate && comes_anyway(id))
            .map(|(id, _)| *id)
            .collect();
        self.releasing |= !earlier.is_empty();
        for id in earlier {
            if let Some(window) = self.windows.get_mut(&id) {
                window.activate = false;
            }
        }
    }

    pub(crate) fn front_of_family(&self, first: WindowId) -> WindowId {
        let Some(number) = self.windows.get(&first).map(|window| window.workspace) else {
            return first;
        };
        let family: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(id, window)| {
                window.placed && window.workspace == number && self.descends_from(**id, first)
            })
            .map(|(id, _)| *id)
            .collect();
        let whole = family.iter().find(|id| self.is_fullscreen(**id));
        let takes_focus = |id: &WindowId| self.is_maximized(*id) || !self.opens_quietly(*id);
        whole.copied().unwrap_or_else(|| {
            let mut order = self.parents_first(&family).into_iter().rev();
            order.find(takes_focus).unwrap_or(first)
        })
    }

    fn descends_from(&self, id: WindowId, first: WindowId) -> bool {
        let parent = |id: &WindowId| self.stands_over(*id);
        std::iter::successors(parent(&id), parent)
            .take(self.windows.len())
            .any(|above| above == first)
    }

    fn stand_on(&mut self, id: WindowId, number: u32) {
        let on = self.tied_to(number).or_else(|| self.lit());
        let Some(window) = self.windows.get_mut(&id).filter(|window| window.stowed) else {
            return;
        };
        window.stowed = false;
        window.placed = true;
        window.workspace = number;
        window.crossed = None;
        self.shelf.retain(|other| *other != id);
        let workspace = self.workspaces.entry(number).or_default();
        if workspace.output.is_none() {
            workspace.output = on;
        }
        workspace.floats.push(id);
        workspace.history.insert(0, id);
    }
}

#[cfg(test)]
mod tests;

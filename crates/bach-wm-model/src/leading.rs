use crate::{OutputId, PointerTo, Rect, WindowId, Wm};

pub(crate) type Focus = (Option<WindowId>, Option<OutputId>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Leads {
    focus: Option<Focus>,
    moves: Option<(Focus, Option<Rect>)>,
    to: Option<PointerTo>,
}

impl Wm {
    pub(crate) fn led<T>(&mut self, moves: bool, what: impl FnOnce(&mut Wm) -> T) -> T {
        let before = self.focus_now();
        let stood = before.0.and_then(|id| self.placement(id));
        let answer = what(self);
        let now = self.focus_now();
        if now != before {
            self.leads.focus = Some(now);
            self.pointer_on = None;
        }
        if moves {
            let earlier = self.leads.moves.filter(|(focus, _)| *focus == now);
            let stood = stood.filter(|_| now.0 == before.0);
            self.leads.moves = earlier.or(Some((now, stood)));
        }
        answer
    }

    pub(crate) fn leads_to_the_focus(&mut self) {
        self.leads.focus = Some(self.focus_now());
        self.pointer_on = None;
    }

    pub(crate) fn focus_now(&self) -> Focus {
        (self.focused_window(), self.focused_output)
    }

    fn owes_a_size(&self, id: WindowId) -> bool {
        self.windows.get(&id).is_some_and(|window| {
            let whole = window.fullscreen || window.fake_fullscreen;
            let rect = self.placement(id);
            let wanted = rect.map(|rect| (rect.width.max(1), rect.height.max(1)));
            window.sent.fullscreen != whole || wanted.is_some_and(|_| window.sent.size != wanted)
        })
    }

    pub(crate) fn lead_the_pointer(&mut self) {
        self.leads.to = None;
        if self.is_switching() {
            return;
        }
        let leads = std::mem::take(&mut self.leads);
        if self.zooms() {
            return;
        }
        let now = self.focus_now();
        let (window, output) = now;
        let stands = window.and_then(|id| self.placement(id));
        let moved = leads
            .moves
            .is_some_and(|(focus, stood)| focus == now && stands != stood);
        let wanted = self.settings.mouse_follows_focus && self.drag.is_none();
        if wanted && (leads.focus == Some(now) || moved) {
            self.pointer_on = None;
            self.leads.to = window
                .map(PointerTo::Window)
                .or(output.map(PointerTo::Output));
        }
    }

    pub(crate) fn pointer_led(&mut self) -> Option<PointerTo> {
        let (window, output) = self.focus_now();
        let to = self.leads.to.take().filter(|to| match to {
            PointerTo::Window(id) => window == Some(*id) && self.placements.contains_key(id),
            PointerTo::Output(id) => {
                (window, output) == (None, Some(*id))
                    && self.outputs.get(id).is_some_and(|output| !output.held)
            }
        });
        let resizes = window.is_some_and(|id| self.owes_a_size(id));
        let newer = resizes || self.leads.focus.is_some() || self.leads.moves.is_some();
        if to.is_some() && newer {
            self.leads.focus = Some((window, output));
            return None;
        }
        to
    }
}

#[cfg(test)]
mod tests;

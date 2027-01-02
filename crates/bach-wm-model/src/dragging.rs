use crate::dwindle::Side;
use crate::geometry::{Dir, EDGE_BOTTOM, EDGE_RIGHT, EDGE_TOP, Rect};
use crate::keys::Drag;
use crate::{Layout, Output, OutputId, WindowId, Wm, kept_in_view, master, resized};

pub(crate) const LIFTS_AFTER: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Taken {
    lifted: bool,
    pointer: (i32, i32),
    from: Rect,
    screen: Option<OutputId>,
    stood: Rect,
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dragging {
    pub(crate) window: WindowId,
    drag: Drag,
    edges: u32,
    from: Rect,
    stood: Rect,
    by: (i32, i32),
    pointer: Option<(i32, i32)>,
    taken: Option<Taken>,
    asked: bool,
}

impl Wm {
    pub fn drag_requested(&mut self, id: WindowId, drag: Drag, edges: u32) {
        self.switch_ends();
        let floating = self
            .windows
            .get(&id)
            .is_some_and(|window| window.placed && window.floating && !window.fullscreen);
        let free = self.drag.is_none() && self.press.is_none();
        if floating && self.visible(id) && !self.covered(id) && free {
            self.start_drag(id, drag, edges);
        }
    }

    pub fn drag_wanted(&mut self, drag: Drag) {
        if drag == Drag::Pick {
            return self.overview_pressed();
        }
        self.switch_ends();
        self.remember_focus();
        let Some(id) = self.pointer_over else {
            return;
        };
        let usable = self
            .windows
            .get(&id)
            .is_some_and(|window| window.placed && !window.fullscreen);
        let busy = self.drag.is_some() || self.press.is_some();
        if busy || !usable || !self.visible(id) || self.covered(id) {
            return;
        }
        self.passed = None;
        let grip = self.grips(id).filter(|_| drag == Drag::Resize);
        self.focus(id, true);
        self.start_drag(id, drag, EDGE_BOTTOM | EDGE_RIGHT);
        self.grip = grip;
    }

    pub fn drag_at(&mut self, x: i32, y: i32) {
        self.press_at((x, y));
        self.screens_open();
        if let Some(drag) = &mut self.drag {
            drag.pointer = Some((x, y));
            let still = drag.by == (0, 0);
            if drag.taken.is_some() {
                self.move_goes_on();
            }
            if still {
                self.grip_finds_its_edges((x, y));
            }
        }
    }

    pub fn drag_moved(&mut self, dx: i32, dy: i32) {
        self.press_moved((dx, dy));
        self.screens_open();
        let Some(drag) = &mut self.drag else {
            return;
        };
        let pressed = drag.pointer.filter(|_| drag.by == (0, 0));
        drag.by = (dx, dy);
        match drag.drag {
            Drag::Move => self.move_goes_on(),
            Drag::Resize => {
                if let Some((x, y)) = pressed {
                    self.grip_finds_its_edges((x.saturating_sub(dx), y.saturating_sub(dy)));
                }
                self.resize_goes_on();
            }
            Drag::Pick => {}
        }
    }

    pub fn drag_released(&mut self) {
        self.press_released();
        self.screens_open();
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.switch_ends();
        let id = drag.window;
        let Some(taken) = drag.taken.filter(|_| self.is_floating(id)) else {
            return;
        };
        self.end_maximize_under_each_focus();
        if taken.lifted && !self.is_pinned(id) {
            self.drop_tile(id, drag.pointer);
        } else {
            let shown = self.float_rect(id);
            if let Some(window) = self.windows.get_mut(&id) {
                window.float_at = shown.or(window.float_at);
            }
            if taken.moved {
                self.remember_place(id);
            }
        }
        self.placements = self.place();
    }

    pub(crate) fn let_go_of(&mut self, id: WindowId) {
        if self.drag.is_some_and(|drag| drag.window == id) {
            self.drag_released();
        }
    }

    pub(crate) fn in_hand(&self, id: WindowId) -> bool {
        self.drag.is_some_and(|drag| {
            drag.window == id && drag.drag == Drag::Move && drag.taken.is_some()
        })
    }

    pub(crate) fn carried(&self, id: WindowId) -> bool {
        let mut at = self.drag.map(|_| id);
        for _ in 0..self.windows.len() {
            let Some(id) = at else {
                return false;
            };
            if self.in_hand(id) {
                return true;
            }
            at = self.parent_of(id);
        }
        false
    }

    pub(crate) fn in_reach(&self, id: WindowId, rect: Rect, room: Rect) -> Rect {
        if self.in_hand(id) {
            rect
        } else {
            kept_in_view(rect, room)
        }
    }

    fn start_drag(&mut self, id: WindowId, drag: Drag, edges: u32) {
        self.grip = None;
        if let Some(from) = self.placement(id) {
            self.drag = Some(Dragging {
                window: id,
                drag,
                edges,
                from,
                stood: self.relative(id, from),
                by: (0, 0),
                pointer: None,
                taken: None,
                asked: false,
            });
        }
    }

    fn taken_up(&mut self) -> Option<(Dragging, Taken)> {
        let drag = self.drag?;
        if let Some(taken) = drag.taken {
            return Some((drag, taken));
        }
        let id = drag.window;
        let floats = self.is_floating(id);
        let least = if floats && !self.is_maximized(id) {
            1
        } else {
            LIFTS_AFTER
        };
        let (dx, dy) = drag.by;
        if dx.saturating_abs().max(dy.saturating_abs()) < least {
            return None;
        }
        let (x, y) = drag.at();
        let pointer = (x.saturating_sub(dx), y.saturating_sub(dy));
        self.placements = self.place();
        let lit = self.screen_of(id).is_some_and(|screen| !screen.held);
        let by_the_hand = |rect: &Rect| {
            drag.pointer.is_none() || *rect == drag.from || rect.contains(pointer.0, pointer.1)
        };
        let seen = self.placement(id);
        let taken = Taken {
            lifted: !floats && drag.drag == Drag::Move,
            pointer,
            from: seen
                .filter(|rect| lit && by_the_hand(rect))
                .unwrap_or_else(|| drag.from.under(pointer)),
            screen: self.screen_id(id),
            stood: seen.map_or(drag.stood, |rect| self.relative(id, rect)),
            moved: false,
        };
        self.float(id);
        if let Some(window) = self.windows.get_mut(&id) {
            window.maximized = false;
        }
        let drag = Dragging {
            taken: Some(taken),
            ..drag
        };
        self.drag = Some(drag);
        Some((drag, taken))
    }

    fn move_goes_on(&mut self) {
        if self.drag.is_none_or(|drag| drag.drag != Drag::Move) {
            return;
        }
        self.switch_ends();
        let Some((drag, taken)) = self.taken_up() else {
            return;
        };
        if let Some(pointer) = drag.pointer {
            self.follows_the_pointer(drag.window, pointer);
        }
        let (x, y) = drag.at();
        let dx = x.saturating_sub(taken.pointer.0);
        let dy = y.saturating_sub(taken.pointer.1);
        let rect = self.relative(drag.window, taken.from.moved(dx, dy));
        self.stands_by_the_hand(drag, taken, rect);
    }

    fn resize_goes_on(&mut self) {
        self.switch_ends();
        let Some(drag) = self.drag else {
            return;
        };
        if self.grip.is_some() {
            return self.grip_goes_on(drag.by);
        }
        if !self.is_floating(drag.window) {
            return;
        }
        let Some((drag, taken)) = self.taken_up() else {
            return;
        };
        let id = drag.window;
        let top = self
            .screen_of(id)
            .map_or(0, |screen| screen.room().y.saturating_sub(screen.rect.y));
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let (dx, dy) = drag.by;
        let dy = if drag.edges & EDGE_TOP != 0 {
            dy.max(top.saturating_sub(taken.stood.y))
        } else {
            dy
        };
        let rect = resized(taken.stood, drag.edges, dx, dy, window.min, window.max);
        self.stands_by_the_hand(drag, taken, rect);
    }

    fn stands_by_the_hand(&mut self, drag: Dragging, taken: Taken, rect: Rect) {
        let id = drag.window;
        if let Some(window) = self.windows.get_mut(&id) {
            window.stands_by_hand(Some(rect));
        }
        let moved = self.screen_id(id) != taken.screen
            || self.seen_at(id, rect) != self.seen_at(id, taken.stood);
        self.drag = Some(Dragging {
            taken: Some(Taken { moved, ..taken }),
            ..drag
        });
    }

    fn seen_at(&self, id: WindowId, rect: Rect) -> Rect {
        let (ox, oy) = self.origin(id);
        let rect = rect.moved(ox, oy);
        self.screen_of(id)
            .map_or(rect, |screen| kept_in_view(rect, screen.room()))
    }

    fn under(&self, (x, y): (i32, i32)) -> Option<&Output> {
        self.outputs
            .values()
            .find(|output| !output.held && output.rect.contains(x, y))
    }

    fn follows_the_pointer(&mut self, id: WindowId, pointer: (i32, i32)) {
        let there = self
            .under(pointer)
            .and_then(|output| output.shown)
            .filter(|number| self.fullscreen_on(*number).is_none());
        if let Some(number) = there
            && self.window_workspace(id) != Some(number)
        {
            self.send_to_workspace(id, number);
            self.focus(id, true);
            self.pointer_on = None;
        }
    }

    pub(crate) fn maximized_tile(&self, number: u32) -> Option<WindowId> {
        let windows = self.workspaces.get(&number)?.tree.windows();
        windows.into_iter().find(|id| self.is_maximized(*id))
    }

    fn drop_tile(&mut self, id: WindowId, pointer: Option<(i32, i32)>) {
        let covering = self
            .window_workspace(id)
            .and_then(|number| self.maximized_tile(number));
        self.tile(id);
        if let Some(point) = pointer {
            self.tile_at(id, covering, point);
        }
    }

    pub(crate) fn enters(&mut self, id: WindowId, number: u32, from: Rect, dir: Dir) {
        let covering = self.maximized_tile(number);
        self.send_to_workspace(id, number);
        if self.on_a_strip(id).is_some() && self.stands_at_the_end(id, number, dir) {
            return;
        }
        let Some(room) = self.screen_of(id).map(Output::room) else {
            return;
        };
        let (x, y) = from.centre();
        let point = match dir {
            Dir::Left => (room.right().saturating_sub(1), y),
            Dir::Right => (room.x, y),
            Dir::Up => (x, room.bottom().saturating_sub(1)),
            Dir::Down => (x, room.y),
        };
        self.tile_at(id, covering, point);
    }

    fn tile_at(&mut self, id: WindowId, covering: Option<WindowId>, point: (i32, i32)) {
        let area = self
            .screen_of(id)
            .map(|screen| screen.room().inset(self.settings.gaps_outer));
        let Some(area) = area else {
            return;
        };
        let Some(number) = self.window_workspace(id) else {
            return;
        };
        let layout = self.layout_of(number);
        let gap = self.settings.gaps_inner;
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return;
        };
        workspace.tree.remove(id);
        if layout == Layout::Scrolling {
            self.joins_the_strip(id, number, covering, point);
            return;
        }
        match layout {
            Layout::Dwindle => workspace.tree.drop_at(id, covering, area, gap, point),
            Layout::Master => {
                let share = workspace.share.unwrap_or(master::DEFAULT_SHARE);
                let windows = workspace.tree.windows();
                match master::dropped(&windows, covering, area, gap, share, point) {
                    Some((other, Side::Before)) => workspace.tree.insert_before(id, other),
                    other => workspace.tree.insert(id, other.map(|(other, _)| other)),
                }
            }
            Layout::Scrolling => {}
        }
    }

    fn stands_at_the_end(&mut self, id: WindowId, number: u32, dir: Dir) -> bool {
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return false;
        };
        let mut others = workspace.tree.windows();
        others.retain(|other| *other != id);
        let ends = others.first().copied().zip(others.last().copied());
        match (dir, ends) {
            (Dir::Right, Some((first, _))) => {
                workspace.tree.remove(id);
                workspace.tree.insert_before(id, first);
            }
            (Dir::Left, Some((_, last))) => {
                workspace.tree.remove(id);
                workspace.tree.insert(id, Some(last));
            }
            _ => return false,
        }
        true
    }

    fn joins_the_strip(
        &mut self,
        id: WindowId,
        number: u32,
        covering: Option<WindowId>,
        point: (i32, i32),
    ) {
        let strip = self.strip_of(number);
        let spot = strip.and_then(|(strip, eye)| strip.dropped(eye.at, covering, point));
        let Some(workspace) = self.workspaces.get_mut(&number) else {
            return;
        };
        match spot {
            Some((other, Side::Before)) => workspace.tree.insert_before(id, other),
            other => workspace.tree.insert(id, other.map(|(other, _)| other)),
        }
    }
}

impl Dragging {
    fn at(&self) -> (i32, i32) {
        self.pointer.unwrap_or(self.by)
    }

    pub(crate) fn is_new(&mut self) -> bool {
        !std::mem::replace(&mut self.asked, true)
    }
}

#[cfg(test)]
mod tests;

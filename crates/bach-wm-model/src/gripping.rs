use crate::carrying::Mark;
use crate::dwindle::{self, Dwindle};
use crate::geometry::{EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, Rect};
use crate::strip::{self, Eye, Strip};
use crate::{Layout, WindowId, Wm, master};

const LIGHT: i32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Grip {
    window: WindowId,
    number: u32,
    layout: Layout,
    from: Dwindle,
    now: Dwindle,
    share: i32,
    stood: Rect,
    seen: Rect,
    free: u32,
    edges: Option<u32>,
}

impl Grip {
    fn takes_the_nearest(&mut self, (x, y): (i32, i32)) {
        let (middle_x, middle_y) = self.seen.centre();
        let nearest = |beyond: bool, before: u32, after: u32| {
            let (near, far) = if beyond {
                (after, before)
            } else {
                (before, after)
            };
            match self.free & near {
                0 => self.free & far,
                near => near,
            }
        };
        let across = nearest(x >= middle_x, EDGE_LEFT, EDGE_RIGHT);
        let down = nearest(y >= middle_y, EDGE_TOP, EDGE_BOTTOM);
        self.edges = Some(across | down);
    }

    fn holds(&self, edge: u32) -> bool {
        self.edges.is_some_and(|edges| edges & edge != 0)
    }
}

impl Wm {
    pub(crate) fn grips(&self, id: WindowId) -> Option<Grip> {
        if self.is_floating(id) || self.is_maximized(id) {
            return None;
        }
        let number = self.window_workspace(id)?;
        let workspace = self.workspaces.get(&number)?;
        let area = self.area_of(workspace.output?)?;
        let placement = self.placements.get(&id)?;
        let tile = placement.tile()?;
        let seen = self.part_in_view(id, tile);
        let layout = self.layout_of(number);
        let free = match layout {
            Layout::Dwindle => placement.edges,
            Layout::Master => placement.edges & (EDGE_LEFT | EDGE_RIGHT),
            Layout::Scrolling => {
                let left = if seen.x == tile.x { EDGE_LEFT } else { 0 };
                let right = seen.right() == tile.right();
                left | if right { EDGE_RIGHT } else { 0 }
            }
        };
        let share = match layout {
            Layout::Master => workspace.share.unwrap_or(master::DEFAULT_SHARE),
            Layout::Dwindle | Layout::Scrolling => self.share_of(id),
        };
        Some(Grip {
            window: id,
            number,
            layout,
            from: workspace.tree.clone(),
            now: workspace.tree.clone(),
            share,
            stood: tile.moved(area.x.saturating_neg(), area.y.saturating_neg()),
            seen,
            free,
            edges: None,
        })
    }

    pub(crate) fn grip(&self) -> Option<&Grip> {
        let drag = self.drag?;
        let grip = self.grip.as_ref()?;
        let workspace = self.workspaces.get(&grip.number)?;
        let same = drag.window == grip.window
            && workspace.tree == grip.now
            && self.layout_of(grip.number) == grip.layout
            && !self.is_maximized(grip.window);
        same.then_some(grip)
    }

    pub(crate) fn grip_finds_its_edges(&mut self, pointer: (i32, i32)) {
        if let Some(grip) = &mut self.grip {
            grip.takes_the_nearest(pointer);
        }
    }

    pub(crate) fn grip_ends_by_a_change(&mut self) {
        if self.grip.is_some() && self.grip().is_none() {
            self.grip = None;
            self.drag = None;
        }
    }

    pub(crate) fn grip_goes_on(&mut self, (dx, dy): (i32, i32)) {
        self.grip_ends_by_a_change();
        let Some(mut grip) = self.grip.clone() else {
            return;
        };
        let area = self
            .workspaces
            .get(&grip.number)
            .and_then(|workspace| self.area_of(workspace.output?));
        let Some((area, workspace)) = area.zip(self.workspaces.get_mut(&grip.number)) else {
            return;
        };
        match grip.layout {
            Layout::Dwindle => {
                let edges = grip.edges.unwrap_or(0);
                grip.now = grip.from.pulled(grip.window, area, edges, (dx, dy));
                workspace.tree.clone_from(&grip.now);
                self.grip = Some(grip);
            }
            Layout::Master => {
                if grip.holds(EDGE_LEFT | EDGE_RIGHT) {
                    workspace.share = Some(dwindle::pushed(grip.share, dx, area.width));
                }
            }
            Layout::Scrolling => {
                let by = if grip.holds(EDGE_LEFT) {
                    dx.saturating_neg()
                } else {
                    dx
                };
                let share = strip::wider(grip.share, by, area, self.settings.gaps_inner);
                if let Some(window) = self.windows.get_mut(&grip.window)
                    && grip.holds(EDGE_LEFT | EDGE_RIGHT)
                {
                    window.share = Some(share);
                }
            }
        }
    }

    pub(crate) fn grip_in_row(&self, number: u32) -> Option<&Grip> {
        self.grip()
            .filter(|grip| grip.number == number && grip.layout == Layout::Scrolling)
    }

    pub(crate) fn held_tile(&self) -> Option<WindowId> {
        self.grip().map(|grip| grip.window)
    }

    pub(crate) fn lights(&self) -> [Option<(WindowId, Mark)>; 2] {
        [EDGE_LEFT | EDGE_RIGHT, EDGE_TOP | EDGE_BOTTOM].map(|either| self.light(either))
    }

    fn light(&self, either: u32) -> Option<(WindowId, Mark)> {
        let grip = self.grip()?;
        let edge = grip.edges? & either;
        let output = self.workspaces.get(&grip.number)?.output?;
        let screen = self.outputs.get(&output)?.rect;
        let area = self.area_of(output)?;
        let placement = self.placements.get(&grip.window)?;
        let tile = placement.tile()?;
        let along = match grip.layout {
            Layout::Dwindle => grip.now.split_beside(grip.window, area, edge)?,
            Layout::Master | Layout::Scrolling => area,
        };
        let gap = self.settings.gaps_inner.max(0);
        let after = (gap / 2).saturating_sub(LIGHT / 2);
        let before = gap.saturating_sub(gap / 2).saturating_add(LIGHT / 2);
        let last = screen.right().saturating_sub(LIGHT).max(screen.x);
        let in_sight = |edge: i32, light: i32| {
            if (screen.x..=screen.right()).contains(&edge) {
                light.clamp(screen.x, last)
            } else {
                light
            }
        };
        let (x, y, width, height) = match edge {
            EDGE_LEFT => (
                in_sight(tile.x, tile.x.saturating_sub(before)),
                along.y,
                LIGHT,
                along.height,
            ),
            EDGE_RIGHT => (
                in_sight(tile.right(), tile.right().saturating_add(after)),
                along.y,
                LIGHT,
                along.height,
            ),
            EDGE_TOP => (along.x, tile.y.saturating_sub(before), along.width, LIGHT),
            EDGE_BOTTOM => (
                along.x,
                tile.bottom().saturating_add(after),
                along.width,
                LIGHT,
            ),
            _ => return None,
        };
        let light = Mark {
            rect: Rect::new(x, y, width, height)
                .moved(screen.x.saturating_neg(), screen.y.saturating_neg()),
            color: placement.look.border.focused.from,
        };
        Some((grip.window, light))
    }

    pub(crate) fn row_held(&self, number: u32, strip: &Strip, eye: Eye) -> Option<Eye> {
        let grip = self.grip_in_row(number)?;
        let (left, right) = strip.ends_of(grip.window)?;
        let at = if grip.holds(EDGE_LEFT) {
            right.saturating_sub(grip.stood.right())
        } else {
            left.saturating_sub(grip.stood.x)
        };
        Some(Eye {
            at,
            on: Some((grip.window, left)),
            ..eye
        })
    }
}

#[cfg(test)]
mod tests;

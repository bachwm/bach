use crate::dragging::LIFTS_AFTER;
use crate::dwindle::{Dwindle, Gap, Side};
use crate::geometry::Rect;
use crate::overview::seen_through;
use crate::{Layout, Output, OutputId, WindowId, Wm, master};

pub const IN_HAND: u32 = 88;
const BETWEEN_SHARE: i32 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub rect: Rect,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lifted {
    window: WindowId,
    grip: (i32, i32),
    on: OutputId,
    from: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Press {
    asked: bool,
    at: Option<(i32, i32)>,
    by: (i32, i32),
    moved: bool,
    lifted: Option<Lifted>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pull {
    pub(crate) from: i32,
    pub(crate) to: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Aim {
    pub(crate) window: WindowId,
    pub(crate) number: u32,
    pub(crate) output: OutputId,
    pub(crate) at: (i32, i32),
    pub(crate) mark: Option<Rect>,
    goes: Goes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goes {
    Nowhere,
    Afloat,
    Alone,
    Beside(Gap),
}

fn off((x, y): (i32, i32), (dx, dy): (i32, i32)) -> (i32, i32) {
    (x.saturating_sub(dx), y.saturating_sub(dy))
}

fn between(gap: &Gap, inner_gap: i32, screen: Rect) -> Rect {
    let whole = gap.tile.rect;
    let wide = (screen.width / BETWEEN_SHARE).max(1);
    let apart = inner_gap.max(0) / 2;
    let middle = match gap.side {
        Side::Before => whole.x.saturating_sub(apart),
        Side::After => whole.right().saturating_add(apart),
    };
    let x = middle.saturating_sub(wide / 2);
    Rect::new(x, whole.y, wide, whole.height)
}

fn goes_into(tree: &mut Dwindle, id: WindowId, gap: Gap) {
    if id != gap.tile.window && tree.contains(gap.tile.window) {
        tree.remove(id);
        tree.insert_at(id, gap);
    }
}

impl Wm {
    pub(crate) fn overview_pressed(&mut self) {
        if self.is_open() && self.drag.is_none() && self.press.is_none() {
            self.press = Some(Press::default());
        }
    }

    pub(crate) fn press_starts(&mut self) -> bool {
        let press = self.press.as_mut();
        press.is_some_and(|press| !std::mem::replace(&mut press.asked, true))
    }

    pub(crate) fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    pub(crate) fn press_at(&mut self, at: (i32, i32)) {
        let there = self.screen_under(at);
        let Some(press) = &mut self.press else {
            return;
        };
        press.at = Some(at);
        if let Some((lifted, there)) = press.lifted.as_mut().zip(there)
            && lifted.on != there
        {
            lifted.on = there;
            lifted.from = at.1;
        }
    }

    pub(crate) fn press_moved(&mut self, by: (i32, i32)) {
        let Some(press) = &mut self.press else {
            return;
        };
        press.by = by;
        let far = by.0.saturating_abs().max(by.1.saturating_abs()) >= LIFTS_AFTER;
        if !far || std::mem::replace(&mut press.moved, true) {
            return;
        }
        let start = press.at.map(|at| off(at, by));
        let lifted = start.and_then(|start| self.lifted_at(start));
        if lifted.is_some() {
            self.overview.search.clears();
        }
        if let Some(press) = &mut self.press {
            press.lifted = lifted;
        }
        if let Some(at) = self.press.and_then(|press| press.at) {
            self.press_at(at);
        }
    }

    pub(crate) fn press_released(&mut self) {
        let aim = self.aim();
        let Some(press) = self.press.take() else {
            return;
        };
        if let Some(aim) = aim {
            self.lands(&aim);
            return;
        }
        let picked = press.at.filter(|_| !press.moved && self.is_open());
        let Some((number, window)) = picked.and_then(|at| self.picked(at)) else {
            return;
        };
        self.passed = None;
        self.leads = crate::Leads::default();
        match window {
            Some(id) => self.come_up(id),
            None => self.show_workspace(number),
        }
        self.wish_for(window);
        self.overview_closes();
    }

    pub(crate) fn puts_back(&mut self) -> bool {
        let press = self.press.as_mut();
        press.is_some_and(|press| {
            press.moved = true;
            press.lifted.take().is_some()
        })
    }

    fn screen_under(&self, (x, y): (i32, i32)) -> Option<OutputId> {
        let mut outputs = self.outputs.iter();
        let under = |output: &Output| !output.held && output.rect.contains(x, y);
        outputs.find(|(_, output)| under(output)).map(|(id, _)| *id)
    }

    fn lifted_at(&self, start: (i32, i32)) -> Option<Lifted> {
        let (number, window) = self.picked(start)?;
        let window = window?;
        let on = self.screen_under(start)?;
        let card = self.overview.cards.get(&number).copied()?;
        let screen = self.outputs.get(&on)?.rect;
        let rect = self.spots().get(&window)?.rect?;
        Some(Lifted {
            window,
            grip: off(seen_through(card, screen, start), (rect.x, rect.y)),
            on,
            from: start.1,
        })
    }

    fn lifted(&self) -> Option<(Lifted, (i32, i32))> {
        let press = self.press.as_ref().filter(|_| self.is_open())?;
        let lifted = press.lifted?;
        let there = self.windows.get(&lifted.window)?.placed;
        let at = press.at?;
        there.then_some((lifted, at))
    }

    pub(crate) fn pulled_by_hand(&self) -> Option<(OutputId, Pull)> {
        let (lifted, (_, to)) = self.lifted()?;
        let from = lifted.from;
        Some((lifted.on, Pull { from, to }))
    }

    pub(crate) fn aim(&self) -> Option<Aim> {
        let (lifted, pointer) = self.lifted()?;
        let output = self.outputs.get(&lifted.on)?;
        let cards = self.cards_on(lifted.on, output, 0.0).into_iter();
        let high = i64::from(output.rect.height);
        let off_card = |y: i32, width: u32| {
            let high = i64::from(width) * high / i64::from(output.rect.width.max(1));
            let middle = i64::from(output.rect.y) + i64::from(y) + high / 2;
            (middle - i64::from(pointer.1)).abs()
        };
        let (number, card) = cards.min_by_key(|(_, card)| off_card(card.y, card.width))?;
        let point = seen_through(card, output.rect, pointer);
        let id = lifted.window;
        let (goes, mark) = self.goes_at(id, number, output, point);
        Some(Aim {
            window: id,
            number,
            output: lifted.on,
            at: off(point, lifted.grip),
            mark: mark.map(|mark| {
                let (x, y) = (output.rect.x, output.rect.y);
                mark.moved(x.saturating_neg(), y.saturating_neg())
            }),
            goes,
        })
    }

    fn covers(&self, id: WindowId) -> bool {
        self.is_fullscreen(id) || self.is_maximized(id)
    }

    fn goes_at(
        &self,
        id: WindowId,
        number: u32,
        output: &Output,
        point: (i32, i32),
    ) -> (Goes, Option<Rect>) {
        if self.covers(id) && self.window_workspace(id) == Some(number) {
            let stands = self.spots().get(&id).and_then(|spot| spot.rect);
            return (Goes::Nowhere, stands);
        }
        if self.is_floating(id) && !self.covers(id) {
            return (Goes::Afloat, None);
        }
        let area = output.room().inset(self.settings.gaps_outer);
        let inner_gap = self.settings.gaps_inner;
        let covering = self.fullscreen_on(number);
        let covering = covering.or_else(|| self.maximized_tile(number));
        let layout = self.layout_of(number);
        let workspace = self.workspaces.get(&number);
        let share = workspace.and_then(|workspace| workspace.share);
        let share = share.unwrap_or(master::DEFAULT_SHARE);
        let gap = workspace.and_then(|workspace| match layout {
            Layout::Dwindle => {
                let tree = &workspace.tree;
                tree.dropped_from_within(id, covering, area, inner_gap, point)
            }
            Layout::Master => {
                let windows = workspace.tree.windows();
                master::gap(&windows, covering, area, inner_gap, share, point)
            }
            Layout::Scrolling => {
                let (strip, eye) = self.strip_shown(number)?;
                strip.gap(eye.at, covering, point)
            }
        });
        let Some((gap, workspace)) = gap.zip(workspace) else {
            return (Goes::Alone, Some(area));
        };
        let own = gap.tile.window == id;
        let then = || {
            let mut tree = workspace.tree.clone();
            goes_into(&mut tree, id, gap);
            tree
        };
        let mark = match layout {
            Layout::Scrolling => Some(between(&gap, inner_gap, output.rect)),
            _ if own => Some(gap.tile.rect),
            Layout::Dwindle => then().tile_of(id, area, inner_gap).map(|tile| tile.rect),
            Layout::Master => {
                let tiles = master::layout(&then().windows(), area, inner_gap, share);
                let mut tiles = tiles.into_iter().filter(|tile| tile.window == id);
                tiles.next().map(|tile| tile.rect)
            }
        };
        let goes = match own {
            true => Goes::Nowhere,
            false => Goes::Beside(gap),
        };
        (goes, mark)
    }

    fn lands(&mut self, aim: &Aim) {
        let id = aim.window;
        self.passed = None;
        self.leads = crate::Leads::default();
        if aim.goes != Goes::Nowhere {
            self.moves_to(aim);
        }
        self.come_up(id);
    }

    fn moves_to(&mut self, aim: &Aim) {
        let (id, number) = (aim.window, aim.number);
        let size = self.spots().get(&id).and_then(|spot| spot.rect);
        if let Some(window) = self.windows.get_mut(&id) {
            window.fullscreen = false;
            window.maximized = false;
        }
        let workspace = self.workspaces.entry(number).or_default();
        workspace.output = workspace.output.or(Some(aim.output));
        self.send_to_workspace(id, number);
        if aim.goes == Goes::Afloat {
            let (x, y) = aim.at;
            let rect = size.map(|size| Rect::new(x, y, size.width, size.height));
            let rect = rect.map(|rect| self.relative(id, rect));
            if let Some(window) = self.windows.get_mut(&id) {
                window.stands_by_hand(rect.or(window.float_at));
            }
            self.remember_place(id);
            return;
        }
        self.tile(id);
        if let Goes::Beside(gap) = aim.goes
            && let Some(workspace) = self.workspaces.get_mut(&number)
        {
            goes_into(&mut workspace.tree, id, gap);
        }
    }
}

#[cfg(test)]
mod tests;

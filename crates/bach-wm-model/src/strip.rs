use crate::dwindle::{Gap, Side, Tile, half_of, seen_at};
use crate::geometry::{EDGE_LEFT, EDGE_RIGHT, Rect};
use crate::swiping::GIVES;
use crate::{Layout, OutputId, WindowId, Wm};

pub const WIDTH_WHOLE: i32 = 1_000_000;
pub const WIDTH_RANGE: std::ops::RangeInclusive<i32> = 100_000..=1_000_000;
pub const DEFAULT_WIDTH: i32 = 500_000;
pub const WIDTHS: [i32; 4] = [333_333, 500_000, 666_667, WIDTH_WHOLE];
pub const PEEK: i32 = 70;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Eye {
    pub(crate) at: i32,
    pub(crate) on: Option<(WindowId, i32)>,
    pub(crate) glanced: Option<WindowId>,
    pub(crate) middle: Option<WindowId>,
}

impl Eye {
    pub(crate) fn hand_over(&mut self, old: WindowId, new: WindowId) {
        if let Some((on, _)) = self.on.as_mut().filter(|(on, _)| *on == old) {
            *on = new;
        }
        for held in [&mut self.glanced, &mut self.middle] {
            if *held == Some(old) {
                *held = Some(new);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Column {
    window: WindowId,
    x: i32,
    width: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Strip {
    area: Rect,
    screen: Rect,
    columns: Vec<Column>,
}

fn whole(area: Rect, gap: i32) -> i64 {
    (i64::from(area.width) + i64::from(gap.max(0))).max(1)
}

fn wide(share: i32, area: Rect, gap: i32) -> i32 {
    let share = i64::from(share.clamp(*WIDTH_RANGE.start(), *WIDTH_RANGE.end()));
    let width = whole(area, gap) * share / i64::from(WIDTH_WHOLE) - i64::from(gap.max(0));
    i32::try_from(width.max(1)).unwrap_or(i32::MAX)
}

pub(crate) fn wider(share: i32, by: i32, area: Rect, gap: i32) -> i32 {
    let width = i64::from(wide(share, area, gap)) + i64::from(by);
    let mut widths = WIDTHS.into_iter();
    if let Some(share) = widths.find(|share| i64::from(wide(*share, area, gap)) == width) {
        return share;
    }
    let whole = whole(area, gap);
    let width = (width + i64::from(gap.max(0))).clamp(0, whole);
    let share = (width * i64::from(WIDTH_WHOLE) + whole - 1) / whole;
    let most = *WIDTH_RANGE.end();
    i32::try_from(share)
        .unwrap_or(most)
        .clamp(*WIDTH_RANGE.start(), most)
}

pub(crate) fn next_width(share: i32) -> i32 {
    let [narrowest, ..] = WIDTHS;
    WIDTHS
        .into_iter()
        .find(|width| *width > share)
        .unwrap_or(narrowest)
}

impl Strip {
    pub(crate) fn new(windows: &[(WindowId, i32)], area: Rect, screen: Rect, gap: i32) -> Strip {
        let gap = gap.max(0);
        let beside = area.x.saturating_sub(screen.x);
        let beside = beside.max(screen.right().saturating_sub(area.right()));
        let mut columns: Vec<Column> = Vec::with_capacity(windows.len());
        for (window, share) in windows {
            let width = wide(*share, area, gap);
            let x = columns.last().map_or(0, |last| {
                let fills = last.width.max(width) >= area.width;
                let gap = if fills { gap.max(beside) } else { gap };
                last.x.saturating_add(last.width).saturating_add(gap)
            });
            columns.push(Column {
                window: *window,
                x,
                width,
            });
        }
        Strip {
            area,
            screen,
            columns,
        }
    }

    fn column(&self, window: WindowId) -> Option<Column> {
        let mut columns = self.columns.iter();
        columns.find(|column| column.window == window).copied()
    }

    pub(crate) fn ends_of(&self, window: WindowId) -> Option<(i32, i32)> {
        let column = self.column(window)?;
        Some((column.x, column.x.saturating_add(column.width)))
    }

    fn ends(&self) -> (i32, i32) {
        let length = self
            .columns
            .last()
            .map_or(0, |last| last.x.saturating_add(last.width));
        let over = length.saturating_sub(self.area.width);
        if over < 0 {
            (over / 2, over / 2)
        } else {
            (0, over)
        }
    }

    fn bounded(&self, at: i32) -> i32 {
        let (first, last) = self.ends();
        at.min(last).max(first)
    }

    fn in_the_middle(&self, column: Column) -> i32 {
        let spare = self.area.width.saturating_sub(column.width) / 2;
        column.x.saturating_sub(spare)
    }

    fn is_seen(&self, column: Column, at: i32) -> bool {
        let left = self.area.x.saturating_sub(at).saturating_add(column.x);
        left < self.screen.right() && left.saturating_add(column.width) > self.screen.x
    }

    fn brought(&self, column: Column, at: i32) -> i32 {
        let end = column.x.saturating_add(column.width);
        let before = self.columns.iter().rfind(|other| other.x < column.x);
        let before = before.map_or(0, |other| {
            let gap = column.x.saturating_sub(other.x.saturating_add(other.width));
            gap.saturating_add(PEEK)
        });
        let after = self.columns.iter().find(|other| other.x > column.x);
        let after = after.map_or(0, |other| other.x.saturating_sub(end).saturating_add(PEEK));
        let room = self.area.width.saturating_sub(column.width).max(0);
        let before = before.min(room.saturating_sub(after.min(room / 2)));
        let after = after.min(room.saturating_sub(before));
        let latest = column.x.saturating_sub(before);
        let earliest = end.saturating_add(after).saturating_sub(self.area.width);
        at.min(latest).max(earliest)
    }

    pub(crate) fn followed(&self, eye: Eye, focus: Option<WindowId>) -> Eye {
        let moved = eye
            .on
            .and_then(|(window, x)| Some(self.column(window)?.x.saturating_sub(x)))
            .unwrap_or(0);
        let middle = eye.middle.and_then(|window| self.column(window));
        let at = middle.map_or_else(
            || self.bounded(eye.at.saturating_add(moved)),
            |column| self.in_the_middle(column),
        );
        let glanced = eye.glanced.filter(|window| Some(*window) == focus);
        let Some(column) = focus.and_then(|focus| self.column(focus)) else {
            return Eye {
                at: self.bounded(at),
                ..Eye::default()
            };
        };
        let stays = glanced.is_some() && self.is_seen(column, at);
        let middle = middle.map(|middle| middle.window);
        let middle = middle.filter(|middle| stays || *middle == column.window);
        let at = if stays || middle.is_some() {
            at
        } else {
            self.bounded(self.brought(column, at))
        };
        Eye {
            at,
            on: Some((column.window, column.x)),
            glanced: glanced.filter(|_| stays),
            middle,
        }
    }

    pub(crate) fn pulled(&self, at: i32, by: i32) -> i32 {
        let to = at.saturating_add(by);
        let (first, last) = self.ends();
        let stands = to.min(last.max(at)).max(first.min(at));
        let most = (self.area.width / GIVES).max(0);
        let over = to.saturating_sub(stands) / GIVES;
        stands.saturating_add(over.clamp(-most, most))
    }

    pub(crate) fn rests_near(&self, at: i32) -> i32 {
        let wide = self.area.width;
        let edges = self.columns.iter().flat_map(|column| {
            let end = column.x.saturating_add(column.width);
            [column.x, end.saturating_sub(wide)]
        });
        let spots = edges.map(|edge| self.bounded(edge));
        spots
            .min_by_key(|spot| spot.abs_diff(at))
            .unwrap_or_else(|| self.bounded(at))
    }

    pub(crate) fn resting(&self, at: i32, focus: WindowId) -> Eye {
        let stood = self.column(focus);
        let far = |column: &Column| stood.map_or(0, |stood| stood.x.abs_diff(column.x));
        let end = at.saturating_add(self.area.width);
        let whole = self
            .columns
            .iter()
            .filter(|column| column.x >= at && column.x.saturating_add(column.width) <= end);
        let nearest = whole.min_by_key(|column| far(column)).copied().or(stood);
        Eye {
            at,
            on: nearest.map(|column| (column.window, column.x)),
            glanced: nearest.map(|column| column.window),
            middle: None,
        }
    }

    pub(crate) fn wide(&self) -> i32 {
        self.area.width
    }

    pub(crate) fn tiles(&self, at: i32) -> Vec<Tile> {
        let last = self.columns.len().saturating_sub(1);
        let start = self.area.x.saturating_sub(at);
        self.columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let left = if index > 0 { EDGE_LEFT } else { 0 };
                let right = if index < last { EDGE_RIGHT } else { 0 };
                Tile {
                    window: column.window,
                    rect: Rect::new(
                        start.saturating_add(column.x),
                        self.area.y,
                        column.width,
                        self.area.height,
                    ),
                    edges: left | right,
                }
            })
            .collect()
    }

    pub(crate) fn dropped(
        &self,
        at: i32,
        covering: Option<WindowId>,
        point: (i32, i32),
    ) -> Option<(WindowId, Side)> {
        let gap = self.gap(at, covering, point)?;
        Some((gap.tile.window, gap.side))
    }

    pub(crate) fn gap(
        &self,
        at: i32,
        covering: Option<WindowId>,
        point: (i32, i32),
    ) -> Option<Gap> {
        let tile = seen_at(&self.tiles(at), covering, self.area, point)?;
        Some(Gap {
            tile,
            side: half_of(tile.rect, true, point),
            flipped: false,
        })
    }
}

impl Wm {
    pub(crate) fn area_of(&self, output: OutputId) -> Option<Rect> {
        self.outputs
            .get(&output)
            .filter(|output| !output.rect.is_empty())
            .map(|output| output.room().inset(self.settings.gaps_outer))
    }

    pub(crate) fn strip_of(&self, number: u32) -> Option<(Strip, Eye)> {
        let (strip, eye) = self.strip_at_rest(number)?;
        let at = strip.pulled(eye.at, self.pulled_by(number, &strip));
        Some((strip, Eye { at, ..eye }))
    }

    pub(crate) fn strip_shown(&self, number: u32) -> Option<(Strip, Eye)> {
        if self.row_waits(number) {
            self.strip_at_rest(number)
        } else {
            self.strip_of(number)
        }
    }

    pub(crate) fn strip_at_rest(&self, number: u32) -> Option<(Strip, Eye)> {
        if self.layout_of(number) != Layout::Scrolling {
            return None;
        }
        let workspace = self.workspaces.get(&number)?;
        let output = workspace.output?;
        let area = self.area_of(output)?;
        let screen = self.outputs.get(&output)?.rect;
        let windows: Vec<(WindowId, i32)> = workspace
            .tree
            .windows()
            .into_iter()
            .map(|id| (id, self.share_of(id)))
            .collect();
        let strip = Strip::new(&windows, area, screen, self.settings.gaps_inner);
        let eye = self
            .row_held(number, &strip, workspace.eye)
            .unwrap_or_else(|| strip.followed(workspace.eye, self.last_tiled(number, None)));
        Some((strip, eye))
    }

    pub(crate) fn eyes_follow(&mut self) {
        let numbers: Vec<u32> = self.workspaces.keys().copied().collect();
        for number in numbers {
            if let Some((_, eye)) = self.strip_at_rest(number)
                && let Some(workspace) = self.workspaces.get_mut(&number)
            {
                workspace.eye = eye;
            }
        }
    }

    pub(crate) fn share_of(&self, id: WindowId) -> i32 {
        self.windows
            .get(&id)
            .and_then(|window| window.share)
            .unwrap_or(DEFAULT_WIDTH)
    }

    pub(crate) fn on_a_strip(&self, id: WindowId) -> Option<u32> {
        let window = self.windows.get(&id).filter(|window| window.placed)?;
        let scrolls = !window.floating && self.layout_of(window.workspace) == Layout::Scrolling;
        scrolls.then_some(window.workspace)
    }

    pub(crate) fn next_on_the_strip(&self, id: WindowId, after: bool) -> Option<WindowId> {
        let windows = self.tiled_windows(self.on_a_strip(id)?);
        let at = windows.iter().position(|other| *other == id)?;
        let next = if after {
            at.checked_add(1)
        } else {
            at.checked_sub(1)
        };
        windows.get(next?).copied()
    }

    pub(crate) fn part_in_view(&self, id: WindowId, rect: Rect) -> Rect {
        let screen = self.on_a_strip(id).and_then(|_| self.screen_of(id));
        screen
            .map(|screen| rect.within(screen.rect))
            .filter(|part| !part.is_empty())
            .unwrap_or(rect)
    }

    pub(crate) fn glance_ends(&mut self, id: WindowId) {
        if let Some(number) = self.window_workspace(id)
            && let Some(workspace) = self.workspaces.get_mut(&number)
        {
            workspace.eye.glanced = None;
        }
    }

    fn seen_on_a_strip(&self, id: WindowId) -> Option<u32> {
        let free = !self.is_fullscreen(id) && !self.is_maximized(id);
        self.on_a_strip(id).filter(|_| free)
    }

    pub(crate) fn center(&mut self, id: WindowId) {
        let number = self.seen_on_a_strip(id);
        if let Some(workspace) = number.and_then(|number| self.workspaces.get_mut(&number)) {
            let is = workspace.eye.middle == Some(id);
            workspace.eye.middle = (!is).then_some(id);
            workspace.eye.glanced = None;
        }
    }

    pub(crate) fn next_width(&mut self, id: WindowId) {
        if self.seen_on_a_strip(id).is_none() {
            return;
        }
        let share = next_width(self.share_of(id));
        if let Some(window) = self.windows.get_mut(&id) {
            window.share = Some(share);
        }
    }
}

#[cfg(test)]
mod tests;

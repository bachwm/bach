use crate::WindowId;
use crate::dwindle::{Gap, Side, Tile, gapped, half_of, seen_at};
use crate::geometry::Rect;

pub const SHARE_WHOLE: i32 = 1_000_000;
pub const SHARE_RANGE: std::ops::RangeInclusive<i32> = 100_000..=900_000;
pub const DEFAULT_SHARE: i32 = 500_000;

fn fitting_gap(
    inner_gap: i32,
    master_width: i32,
    stack_width: i32,
    height: i32,
    count: i32,
) -> i32 {
    let narrowest = master_width.min(stack_width).saturating_sub(1).max(0);
    let across = narrowest.saturating_mul(2);
    let down = if count > 1 {
        height.saturating_sub(count).max(0) / count.saturating_sub(1)
    } else {
        i32::MAX
    };
    inner_gap.max(0).min(across).min(down)
}

pub fn layout(windows: &[WindowId], area: Rect, inner_gap: i32, share: i32) -> Vec<Tile> {
    let Some((master, stack)) = windows.split_first() else {
        return Vec::new();
    };
    if stack.is_empty() {
        return gapped(vec![(*master, area)], area, inner_gap);
    }
    let share = share.clamp(*SHARE_RANGE.start(), *SHARE_RANGE.end());
    let width = i64::from(area.width) * i64::from(share) / i64::from(SHARE_WHOLE);
    let width = i32::try_from(width).unwrap_or(area.width);
    let mut raw = vec![(*master, Rect::new(area.x, area.y, width, area.height))];
    let x = area.x.saturating_add(width);
    let stack_width = area.width.saturating_sub(width);
    let count = i32::try_from(stack.len()).unwrap_or(i32::MAX);
    let inner_gap = fitting_gap(inner_gap, width, stack_width, area.height, count);
    let count = i64::from(count);
    let gap = i64::from(inner_gap);
    let rest = gap - gap / 2;
    let seen = (i64::from(area.height) - gap * (count - 1)).max(0);
    let top = i64::from(area.y);
    let bottom = i64::from(area.bottom());
    let boundary = |index: i64| -> i32 {
        let at = if index <= 0 {
            top
        } else if index >= count {
            bottom
        } else {
            top + seen * index / count + gap * index - rest
        };
        i32::try_from(at.clamp(top, bottom)).unwrap_or(area.y)
    };
    for (index, id) in stack.iter().enumerate() {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let from = boundary(index);
        let to = boundary(index.saturating_add(1));
        raw.push((
            *id,
            Rect::new(x, from, stack_width, to.saturating_sub(from)),
        ));
    }
    gapped(raw, area, inner_gap)
}

pub fn dropped(
    windows: &[WindowId],
    covering: Option<WindowId>,
    area: Rect,
    inner_gap: i32,
    share: i32,
    point: (i32, i32),
) -> Option<(WindowId, Side)> {
    let gap = gap(windows, covering, area, inner_gap, share, point)?;
    Some((gap.tile.window, gap.side))
}

pub(crate) fn gap(
    windows: &[WindowId],
    covering: Option<WindowId>,
    area: Rect,
    inner_gap: i32,
    share: i32,
    point: (i32, i32),
) -> Option<Gap> {
    let tiles = layout(windows, area, inner_gap, share);
    let tile = seen_at(&tiles, covering, area, point)?;
    let wide = tiles.len() == 1;
    let first = tiles.first().map(|master| master.window);
    let whole = !wide && first == Some(tile.window);
    let side = match whole {
        true => Side::Before,
        false => half_of(tile.rect, wide, point),
    };
    Some(Gap {
        tile,
        side,
        flipped: false,
    })
}

pub fn shared(share: i32, dx: i32, width: i32) -> i32 {
    if width <= 0 {
        return share;
    }
    let step = i64::from(dx) * i64::from(SHARE_WHOLE) / i64::from(width);
    let step = i32::try_from(step).unwrap_or(0);
    share
        .saturating_add(step)
        .clamp(*SHARE_RANGE.start(), *SHARE_RANGE.end())
}

#[cfg(test)]
mod tests;

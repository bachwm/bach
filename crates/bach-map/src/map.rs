use crate::told::{Area, Monitor, Told, Window};

pub const TALLEST: f64 = 34.0;
pub const SMALLEST: f64 = 14.0;
pub const WIDEST: f64 = 420.0;
pub const SCREEN: f64 = 108.0;
pub const FRAME: f64 = 4.0;
pub const THINNEST: f64 = 3.0;
const BARE: f64 = 0.166;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Urgent,
    Focused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub id: u64,
    pub area: Area,
    pub look: Look,
    pub over: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub workspace: u64,
    pub width: f64,
    pub height: f64,
    pub view: Area,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub corner: (f64, f64),
    pub widest: f64,
    pub tall: f64,
}

impl Map {
    pub fn of(told: &Told, room: Room) -> Option<Map> {
        let monitor = nearest(&told.monitors, room.corner)?;
        let free = monitor.free;
        if free.width <= 0.0 || free.height <= 0.0 {
            return None;
        }
        let here = |window: &&Window| window.workspace == monitor.workspace;
        let mut windows: Vec<&Window> = told.windows.iter().filter(here).collect();
        windows.sort_by_key(|window| window.stack);
        let tiled = windows
            .iter()
            .filter(|window| !window.floating && !window.covers);
        let covered = windows.iter().any(|window| window.covers);
        let (left, right) = ends(tiled.map(|window| window.area), covered, free);
        let across = (SCREEN / free.width).min((room.widest - FRAME).max(1.0) / (right - left));
        let height = room.tall.clamp(SMALLEST, TALLEST);
        let down = (height - 2.0 * FRAME) / free.height;
        let width = (right - left) * across + FRAME;
        let wide = free.width.mul_add(across, FRAME);
        let tile = |window: &&Window| {
            let over = window.floating || window.covers;
            let spot = within(window.area, free, (left, right));
            Tile {
                id: window.id,
                area: Area {
                    x: (spot.x - left).mul_add(across, FRAME / 2.0 + 0.5),
                    y: (spot.y - free.y).mul_add(down, FRAME + 0.5),
                    width: spot.width.mul_add(across, -1.0).max(THINNEST),
                    height: spot.height.mul_add(down, -1.0).max(THINNEST),
                },
                look: match (window.focused, window.urgent) {
                    (true, _) => Look::Focused,
                    (_, true) => Look::Urgent,
                    _ => Look::Plain,
                },
                over,
            }
        };
        Some(Map {
            workspace: monitor.workspace,
            width,
            height,
            view: Area {
                x: ((free.x - left) * across).clamp(0.0, (width - wide).max(0.0)),
                y: 0.0,
                width: wide,
                height,
            },
            tiles: windows.iter().map(tile).collect(),
        })
    }

    pub fn at(&self, spot: (f64, f64)) -> Option<u64> {
        let mut tiles = self.tiles.iter().rev();
        tiles.find(|tile| tile.area.holds(spot)).map(|tile| tile.id)
    }

    pub fn stands(&self, shift: f64, (width, height): (f64, f64)) -> (f64, f64) {
        let left = (width - self.width) / 2.0;
        let top = (height - self.height) / 2.0;
        (left, top + shift * height / self.height)
    }
}

pub fn nearest(monitors: &[Monitor], (x, y): (f64, f64)) -> Option<&Monitor> {
    let far = |monitor: &Monitor| (monitor.area.x - x).abs() + (monitor.area.y - y).abs();
    monitors
        .iter()
        .min_by(|one, other| far(one).total_cmp(&far(other)))
}

pub fn ends(tiled: impl Iterator<Item = Area>, covered: bool, free: Area) -> (f64, f64) {
    let (left, right) = tiled.fold((f64::MAX, f64::MIN), |(left, right), area| {
        (left.min(area.x), right.max(area.right()))
    });
    let whole = (left.min(free.x), right.max(free.right()));
    let bare = |wide: f64| wide > free.width * BARE;
    let (before, after) = (bare(left - free.x), bare(free.right() - right));
    let fits = right - left <= free.width;
    if covered || fits && (before || after) {
        whole
    } else if fits {
        (free.x, free.right())
    } else {
        (
            if before { whole.0 } else { left },
            if after { whole.1 } else { right },
        )
    }
}

fn within(area: Area, free: Area, (left, right): (f64, f64)) -> Area {
    let x = area.x.clamp(left, right);
    let y = area.y.clamp(free.y, free.bottom());
    Area {
        x,
        y,
        width: area.right().clamp(left, right) - x,
        height: area.bottom().clamp(free.y, free.bottom()) - y,
    }
}

#[cfg(test)]
mod tests;

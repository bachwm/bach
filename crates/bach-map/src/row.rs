use crate::map::{self, FRAME, SCREEN, THINNEST};
use crate::shape::Shape;
use crate::told::{Area, Tenant, Told, Workspace};
use bach_signs::Sign;

const BESIDE: f64 = 6.0;
pub const BEFORE: f64 = 9.0;
const END: f64 = 4.0;
const NARROWEST: f64 = 26.0;
const WIDEST_STRIP: f64 = 252.0;
const MOST_ICONS: usize = 10;
const MOST_NAME: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    Hidden,
    Shown,
    Focused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: Option<u64>,
    pub x: f64,
    pub width: f64,
    pub sign: Sign,
    pub sign_at: f64,
    pub filled: bool,
    pub focused: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub number: u64,
    pub text: String,
    pub stands: Stands,
    pub urgent: bool,
    pub x: f64,
    pub width: f64,
    pub inside: (f64, f64),
    pub view: Option<(f64, f64)>,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub shape: Shape,
    pub height: f64,
    pub labels: Vec<Label>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Window(u64),
    Workspace(u64),
}

struct Contents {
    width: f64,
    strip: f64,
    view: Option<(f64, f64)>,
    tiles: Vec<Tile>,
}

impl Row {
    pub fn of(
        told: &Told,
        shape: Shape,
        (corner, tall): ((f64, f64), f64),
        wide: impl Fn(&str) -> f64,
    ) -> Option<Row> {
        let monitor = map::nearest(&told.monitors, corner)?;
        let free = monitor.free;
        if free.width <= 0.0 || free.height <= 0.0 {
            return None;
        }
        let mut spaces: Vec<&Workspace> = told
            .workspaces
            .iter()
            .filter(|space| {
                space.number == monitor.workspace || space.monitor == Some(monitor.index)
            })
            .collect();
        spaces.sort_by_key(|space| space.number);
        let mut x = 0.0;
        let labels = spaces.into_iter().map(|space| {
            let here = told.tenants.iter();
            let here = here.filter(|tenant| tenant.workspace == space.number);
            let label = label(space, here.collect(), (free, &shape), &wide, x);
            x += label.width + shape.spacing;
            label
        });
        Some(Row {
            labels: labels.collect(),
            height: shape.tall(tall),
            shape,
        })
    }

    pub fn width(&self) -> f64 {
        let ends = self.labels.iter().map(|label| label.x + label.width);
        ends.fold(0.0, f64::max)
    }

    pub fn top(&self, height: f64) -> f64 {
        ((height - self.height) / 2.0).max(0.0)
    }

    pub fn at(&self, (x, y): (f64, f64), height: f64) -> Option<Hit> {
        let top = self.top(height);
        if !(top..top + self.height).contains(&y) {
            return None;
        }
        let hit = |label: &&Label| (label.x..label.x + label.width).contains(&x);
        let label = self.labels.iter().rev().find(hit)?;
        let x = x - label.x;
        let (from, to) = label.strip();
        let (above, below) = self.shape.down(self.height);
        let down = top + above..top + below;
        let mut tiles = label.tiles.iter().rev().filter(|_| down.contains(&y));
        let tile = tiles.find(|tile| {
            let inside = label.holds(tile) && (!tile.filled || (from..to).contains(&x));
            inside && (tile.x..tile.x + tile.width).contains(&x)
        });
        let window = tile.and_then(|tile| tile.id).map(Hit::Window);
        window.or_else(|| {
            let goes = label.stands != Stands::Focused;
            goes.then_some(Hit::Workspace(label.number))
        })
    }
}

impl Label {
    pub fn strip(&self) -> (f64, f64) {
        let (from, to) = self.inside;
        (from, to.min(self.width - END).max(from))
    }

    pub fn holds(&self, tile: &Tile) -> bool {
        tile.filled || tile.x + tile.width <= self.width
    }
}

fn label(
    space: &Workspace,
    mut tenants: Vec<&Tenant>,
    (free, shape): (Area, &Shape),
    wide: &impl Fn(&str) -> f64,
    x: f64,
) -> Label {
    tenants.sort_by(|one, other| {
        let floats = one.floating.cmp(&other.floating);
        let across = one.spot.x.total_cmp(&other.spot.x);
        let down = one.spot.y.total_cmp(&other.spot.y);
        floats.then(across).then(down).then(one.id.cmp(&other.id))
    });
    let name = space.name.as_ref();
    let name = name.map(|name| name.chars().filter(|letter| !letter.is_control()));
    let mut text = name.map_or_else(
        || space.number.to_string(),
        |name| name.take(MOST_NAME).collect(),
    );
    if !tenants.is_empty() {
        text.extend(shape.separator);
    }
    let after = BEFORE + wide(&text).max(0.0);
    let from = after + BESIDE;
    let contents = match (space.scrolls, space.shown) {
        (true, true) => strip(&tenants, (free, shape), from),
        (true, false) => cells(&in_view(&tenants, free), shape, from),
        _ => cells(&tenants, shape, from),
    };
    let width = if tenants.is_empty() {
        (after + BEFORE).max(NARROWEST)
    } else {
        from + contents.width + END
    };
    Label {
        number: space.number,
        text,
        stands: match (space.focused, space.shown) {
            (true, _) => Stands::Focused,
            (_, true) => Stands::Shown,
            _ => Stands::Hidden,
        },
        urgent: space.urgent,
        x,
        width,
        inside: (from, from + contents.strip),
        view: contents.view,
        tiles: contents.tiles,
    }
}

fn tile(tenant: &Tenant, x: f64, width: f64) -> Tile {
    Tile {
        id: Some(tenant.id),
        x,
        width,
        sign: tenant.sign.clone(),
        sign_at: width / 2.0,
        filled: false,
        focused: tenant.focused,
        urgent: tenant.urgent,
    }
}

fn cells(tenants: &[&Tenant], shape: &Shape, from: f64) -> Contents {
    let (cell, wide) = (shape.cell(), shape.tile());
    let left = |index: usize| cell.mul_add(index as f64, from + (cell - wide) / 2.0);
    let shown = if tenants.len() > MOST_ICONS {
        MOST_ICONS - 1
    } else {
        tenants.len()
    };
    let each = tenants.iter().take(shown).enumerate();
    let mut tiles: Vec<Tile> = each
        .map(|(index, tenant)| tile(tenant, left(index), wide))
        .collect();
    let rest = tenants.get(shown..).unwrap_or_default();
    if !rest.is_empty() {
        tiles.push(Tile {
            id: None,
            x: left(shown),
            width: wide,
            sign: Sign::Letters(format!("+{}", rest.len().min(99))),
            sign_at: wide / 2.0,
            filled: false,
            focused: rest.iter().any(|tenant| tenant.focused),
            urgent: rest.iter().any(|tenant| tenant.urgent),
        });
    }
    Contents {
        width: cell * tiles.len() as f64,
        strip: 0.0,
        view: None,
        tiles,
    }
}

fn in_view<'a>(tenants: &[&'a Tenant], free: Area) -> Vec<&'a Tenant> {
    let part = |tenant: &Tenant| {
        let right = tenant.spot.right().min(free.right());
        (right - tenant.spot.x.max(free.x)) / tenant.spot.width.max(1.0)
    };
    let tiled = tenants.iter().filter(|tenant| !tenant.floating);
    let most = tiled.max_by(|one, other| part(one).total_cmp(&part(other)));
    let most = most.map(|tenant| tenant.id);
    let seen = |tenant: &&&Tenant| tenant.floating || part(tenant) > 0.5 || Some(tenant.id) == most;
    tenants.iter().filter(seen).copied().collect()
}

fn strip(tenants: &[&Tenant], (free, shape): (Area, &Shape), from: f64) -> Contents {
    let floats = tenants.iter().position(|tenant| tenant.floating);
    let (tiled, floats) = tenants.split_at(floats.unwrap_or(tenants.len()));
    if tiled.is_empty() {
        return cells(floats, shape, from);
    }
    let (left, right) = map::ends(tiled.iter().map(|tenant| tenant.spot), false, free);
    let screen = SCREEN * shape.wider();
    let across = screen / free.width;
    let whole = (right - left).mul_add(across, FRAME);
    let width = whole.min(WIDEST_STRIP * shape.wider());
    let seen = screen + FRAME;
    let at = ((free.x - left) * across).clamp(0.0, (whole - seen).max(0.0));
    let cut = (at + (seen - width) / 2.0).clamp(0.0, whole - width);
    let view = (from + at - cut, seen);
    let over = |(x, wide): (f64, f64)| {
        let (first, last) = (x.max(from), (x + wide).min(from + width));
        let (before, after) = (view.0, view.0 + view.1);
        let parts = [
            (first.max(before + 2.0), last.min(after - 2.0)),
            (first, last.min(before)),
            (first.max(after), last),
        ];
        let long = |(from, to): (f64, f64)| to - from;
        let longest = parts.into_iter().reduce(|one, other| {
            if long(other) > long(one) + 0.5 {
                other
            } else {
                one
            }
        });
        longest.map_or(wide / 2.0, |(from, to)| (from + to) / 2.0 - x)
    };
    let mut tiles: Vec<Tile> = tiled
        .iter()
        .map(|tenant| {
            let x = (tenant.spot.x - left).mul_add(across, from + FRAME / 2.0 + 0.5 - cut);
            let wide = tenant.spot.width.mul_add(across, -1.0).max(THINNEST);
            Tile {
                filled: true,
                sign_at: over((x, wide)),
                ..tile(tenant, x, wide)
            }
        })
        .collect();
    let floats = cells(floats, shape, from + width);
    tiles.extend(floats.tiles);
    Contents {
        width: width + floats.width,
        strip: width,
        view: Some(view),
        tiles,
    }
}

impl Tile {
    pub fn part(&self, (from, to): (f64, f64)) -> (f64, f64) {
        let (first, last) = (self.x, self.x + self.width);
        if self.filled {
            (first.max(from), last.min(to))
        } else {
            (first, last)
        }
    }

    pub fn shows(&self, (from, to): (f64, f64), icon: f64) -> bool {
        let wide = match self.sign {
            Sign::Kind(_) | Sign::Icon(_) => icon,
            Sign::Letters(_) => icon * 0.75,
        };
        let at = self.x + self.sign_at;
        let beside = wide / 2.0;
        let room = self.width >= icon - 1.0;
        let inside = at - beside >= from - 1.0 && at + beside <= to + 1.0;
        !self.filled || room && inside
    }
}

#[cfg(test)]
mod tests;

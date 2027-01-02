const LEAST_SHARED: i64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    pub id: u64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Stand {
    fn right(&self) -> i64 {
        self.x + self.width
    }

    fn bottom(&self) -> i64 {
        self.y + self.height
    }

    fn at(self, (x, y): (i64, i64)) -> Stand {
        Stand { x, y, ..self }
    }

    fn turned(self) -> Stand {
        Stand {
            x: self.y,
            y: self.x,
            width: self.height,
            height: self.width,
            ..self
        }
    }

    fn overlaps(&self, other: &Stand) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    fn touches(&self, other: &Stand) -> bool {
        let beside = self.right() == other.x || other.right() == self.x;
        let above = self.bottom() == other.y || other.bottom() == self.y;
        (beside && self.y < other.bottom() && other.y < self.bottom())
            || (above && self.x < other.right() && other.x < self.right())
    }

    fn away_from(&self, (x, y): (i64, i64)) -> i64 {
        (self.x - x).pow(2) + (self.y - y).pow(2)
    }
}

pub fn is_sound(desk: &[Stand]) -> bool {
    let apart = desk
        .iter()
        .enumerate()
        .all(|(at, one)| !desk.iter().skip(at + 1).any(|other| one.overlaps(other)));
    let mut reached: Vec<&Stand> = desk.iter().take(1).collect();
    let mut rest: Vec<&Stand> = desk.iter().skip(1).collect();
    while let Some(at) = rest
        .iter()
        .position(|one| reached.iter().any(|other| one.touches(other)))
    {
        reached.push(rest.swap_remove(at));
    }
    apart && rest.is_empty()
}

pub fn in_the_corner(mut desk: Vec<Stand>) -> Vec<Stand> {
    let left = desk.iter().map(|one| one.x).min().unwrap_or(0);
    let top = desk.iter().map(|one| one.y).min().unwrap_or(0);
    for one in &mut desk {
        one.x -= left;
        one.y -= top;
    }
    desk
}

fn within_reach(at: i64, height: i64, neighbour: &Stand) -> i64 {
    let ends = |shared: i64| (neighbour.y - height + shared, neighbour.bottom() - shared);
    let (first, last) = ends(1);
    if (first..=last).contains(&at) {
        return at;
    }
    let (first, last) = ends((height.min(neighbour.height) / LEAST_SHARED).max(1));
    at.clamp(first, last)
}

fn beside(one: Stand, neighbour: &Stand, others: &[Stand], snap: i64) -> Vec<Stand> {
    let level = [
        neighbour.y,
        neighbour.bottom() - one.height,
        neighbour.y + (neighbour.height - one.height) / 2,
    ];
    let level = level
        .into_iter()
        .min_by_key(|at| (at - one.y).abs())
        .filter(|at| (at - one.y).abs() <= snap);
    let past = others
        .iter()
        .flat_map(|other| [other.y - one.height, other.bottom()]);
    let heights: Vec<i64> = [level.unwrap_or(one.y)]
        .into_iter()
        .chain(past)
        .map(|at| within_reach(at, one.height, neighbour))
        .collect();
    [neighbour.x - one.width, neighbour.right()]
        .into_iter()
        .flat_map(|x| heights.iter().map(move |y| one.at((x, *y))))
        .collect()
}

fn nearest(one: Stand, placed: &[Stand], snap: i64) -> Option<Stand> {
    let free = |spot: &Stand| !placed.iter().any(|other| spot.overlaps(other));
    if snap == 0 && free(&one) && placed.iter().any(|other| one.touches(other)) {
        return Some(one);
    }
    let lying: Vec<Stand> = placed.iter().map(|other| other.turned()).collect();
    let sides = placed
        .iter()
        .flat_map(|neighbour| beside(one, neighbour, placed, snap));
    let ends = lying.iter().flat_map(|neighbour| {
        beside(one.turned(), neighbour, &lying, snap)
            .into_iter()
            .map(Stand::turned)
    });
    sides
        .chain(ends)
        .filter(free)
        .min_by_key(|spot| spot.away_from((one.x, one.y)))
}

fn joined(desk: &[Stand], moved: Option<u64>, snap: i64) -> Vec<Stand> {
    in_the_corner(closed(desk, moved, snap))
}

fn closed(desk: &[Stand], moved: Option<u64>, snap: i64) -> Vec<Stand> {
    let mut rest = desk.to_vec();
    rest.sort_by_key(|one| (moved == Some(one.id), one.x, one.y, one.id));
    let mut placed: Vec<Stand> = Vec::new();
    while !rest.is_empty() {
        let next = rest
            .iter()
            .enumerate()
            .filter_map(|(at, one)| {
                let snap = if moved == Some(one.id) { snap } else { 0 };
                let spot = if placed.is_empty() {
                    *one
                } else {
                    nearest(*one, &placed, snap)?
                };
                let far = spot.away_from((one.x, one.y));
                Some((far, moved == Some(one.id), at, spot))
            })
            .min_by_key(|(far, last, at, _)| (*far, *last, *at));
        let Some((_, _, at, spot)) = next else {
            break;
        };
        rest.remove(at);
        placed.push(spot);
    }
    placed.sort_by_key(|one| desk.iter().position(|known| known.id == one.id));
    placed
}

pub fn dropped(desk: &[Stand], id: u64, to: (i64, i64), snap: i64) -> Vec<Stand> {
    let moved: Vec<Stand> = desk
        .iter()
        .map(|one| if one.id == id { one.at(to) } else { *one })
        .collect();
    joined(&moved, Some(id), snap)
}

pub fn resized(desk: &[Stand], id: u64, (width, height): (i64, i64)) -> Vec<Stand> {
    let Some(before) = desk.iter().find(|one| one.id == id).copied() else {
        return desk.to_vec();
    };
    let grown: Vec<Stand> = desk
        .iter()
        .map(|one| {
            let mut one = *one;
            if one.id == id {
                (one.width, one.height) = (width, height);
                return one;
            }
            if one.x >= before.right() {
                one.x += width - before.width;
            }
            if one.y >= before.bottom() {
                one.y += height - before.height;
            }
            one
        })
        .collect();
    joined(&grown, None, 0)
}

pub fn without(desk: &[Stand], id: u64) -> Vec<Stand> {
    let rest: Vec<Stand> = desk.iter().filter(|one| one.id != id).copied().collect();
    if in_a_row(desk).is_none() && in_a_row(&turned(desk)).is_some() {
        return turned(&closed(&turned(&rest), None, 0));
    }
    closed(&rest, None, 0)
}

pub fn with(desk: &[Stand], one: Stand) -> Vec<Stand> {
    let mut all = desk.to_vec();
    all.push(one);
    if is_sound(&all) {
        return all;
    }
    inserted(desk, one)
        .or_else(|| Some(turned(&inserted(&turned(desk), one.turned())?)))
        .unwrap_or_else(|| joined(&all, Some(one.id), 0))
}

pub fn at_the_end(desk: &[Stand]) -> Option<(i64, i64)> {
    let last = desk.iter().max_by_key(|one| (one.right(), -one.y))?;
    Some((last.right(), last.y))
}

fn inserted(desk: &[Stand], one: Stand) -> Option<Vec<Stand>> {
    let mut row = in_a_row(desk)?;
    let top = row.iter().map(|other| other.y).min()?;
    let low = row.iter().map(Stand::bottom).max()?;
    if one.bottom() <= top || low <= one.y {
        return None;
    }
    let before = row.iter().position(|other| one.x <= other.x);
    row.insert(before.unwrap_or(row.len()), one);
    lay(&mut row);
    row.sort_by_key(|one| {
        let known = desk.iter().position(|known| known.id == one.id);
        known.unwrap_or(desk.len())
    });
    Some(in_the_corner(row))
}

fn in_a_row(desk: &[Stand]) -> Option<Vec<Stand>> {
    let mut row = desk.to_vec();
    row.sort_by_key(|one| (one.x, one.id));
    let apart = row
        .iter()
        .zip(row.iter().skip(1))
        .all(|(one, next)| one.right() <= next.x);
    apart.then_some(row)
}

fn lay(row: &mut [Stand]) {
    let mut before: Option<Stand> = None;
    for one in row {
        one.x = before.map_or(0, |before| before.right());
        one.y = before.map_or(one.y, |before| within_reach(one.y, one.height, &before));
        before = Some(*one);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

pub fn moved(desk: &[Stand], id: u64, way: Way) -> Option<Vec<Stand>> {
    let back = matches!(way, Way::Left | Way::Up);
    let along = |desk: &[Stand]| swapped(desk, id, back).or_else(|| beyond(desk, id, back));
    let after = match way {
        Way::Left | Way::Right => along(desk)?,
        Way::Up | Way::Down => turned(&along(&turned(desk))?),
    };
    (after != desk).then_some(after)
}

fn turned(desk: &[Stand]) -> Vec<Stand> {
    desk.iter().map(|one| one.turned()).collect()
}

fn beyond(desk: &[Stand], id: u64, back: bool) -> Option<Vec<Stand>> {
    let one = desk.iter().find(|one| one.id == id)?;
    let others = desk.iter().filter(|other| other.id != id);
    let (last, x) = if back {
        let first = others.min_by_key(|other| other.x)?;
        (first, first.x - one.width)
    } else {
        let last = others.max_by_key(|other| other.right())?;
        (last, last.right())
    };
    let is_there = if back {
        one.right() <= last.x
    } else {
        last.right() <= one.x
    };
    if is_there {
        return None;
    }
    let (top, low) = (last.y, last.bottom() - one.height);
    let y = one.y.clamp(top.min(low), top.max(low));
    Some(dropped(desk, id, (x, y), 0))
}

fn swapped(desk: &[Stand], id: u64, back: bool) -> Option<Vec<Stand>> {
    let mut row = in_a_row(desk)?;
    let at = row.iter().position(|one| one.id == id)?;
    let with = if back { at.checked_sub(1)? } else { at + 1 };
    if with >= row.len() {
        return None;
    }
    row.swap(at, with);
    lay(&mut row);
    row.sort_by_key(|one| desk.iter().position(|known| known.id == one.id));
    Some(in_the_corner(row))
}

#[cfg(test)]
mod tests;

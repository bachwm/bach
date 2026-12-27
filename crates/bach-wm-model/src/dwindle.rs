use crate::WindowId;
use crate::geometry::{EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, Rect};

pub const RATIO_WHOLE: i32 = 1_000_000;
pub const RATIO_RANGE: std::ops::RangeInclusive<i32> = 100_000..=900_000;
const THOUSANDTHS: i32 = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Leaf(WindowId),
    Split {
        flipped: bool,
        ratio: i32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub window: WindowId,
    pub rect: Rect,
    pub edges: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap {
    pub(crate) tile: Tile,
    pub(crate) side: Side,
    pub(crate) flipped: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dwindle {
    root: Option<Node>,
}

fn side_by_side(area: Rect, flipped: bool) -> bool {
    (area.width > area.height) != flipped
}

fn halves(area: Rect, flipped: bool, ratio: i32) -> (Rect, Rect) {
    if side_by_side(area, flipped) {
        let first = part(area.width, ratio);
        (
            Rect::new(area.x, area.y, first, area.height),
            Rect::new(
                area.x.saturating_add(first),
                area.y,
                area.width.saturating_sub(first),
                area.height,
            ),
        )
    } else {
        let first = part(area.height, ratio);
        (
            Rect::new(area.x, area.y, area.width, first),
            Rect::new(
                area.x,
                area.y.saturating_add(first),
                area.width,
                area.height.saturating_sub(first),
            ),
        )
    }
}

pub(crate) fn seen_at(
    tiles: &[Tile],
    covering: Option<WindowId>,
    area: Rect,
    point: (i32, i32),
) -> Option<Tile> {
    let covering = tiles.iter().find(|tile| Some(tile.window) == covering);
    match covering {
        Some(tile) => Some(Tile {
            rect: area,
            ..*tile
        }),
        None => tiles
            .iter()
            .min_by_key(|tile| tile.rect.away_from(point))
            .copied(),
    }
}

pub(crate) fn half_of(rect: Rect, wide: bool, (x, y): (i32, i32)) -> Side {
    let (middle_x, middle_y) = rect.centre();
    let beyond = if wide { x >= middle_x } else { y >= middle_y };
    if beyond { Side::After } else { Side::Before }
}

pub(crate) fn pushed(ratio: i32, by: i32, whole: i32) -> i32 {
    if whole <= 0 {
        return ratio;
    }
    let whole = i64::from(whole);
    let step = (i64::from(by) * i64::from(RATIO_WHOLE) + whole - 1).div_euclid(whole);
    let wanted = i64::from(ratio).saturating_add(step);
    let within = wanted.clamp(
        i64::from(*RATIO_RANGE.start()),
        i64::from(*RATIO_RANGE.end()),
    );
    i32::try_from(within).unwrap_or(ratio)
}

pub(crate) fn part(whole: i32, ratio: i32) -> i32 {
    let product = i64::from(whole) * i64::from(ratio) / i64::from(RATIO_WHOLE);
    i32::try_from(product).unwrap_or(whole)
}

impl Node {
    fn contains(&self, window: WindowId) -> bool {
        match self {
            Node::Leaf(leaf) => *leaf == window,
            Node::Split { first, second, .. } => first.contains(window) || second.contains(window),
        }
    }

    fn collect(&self, into: &mut Vec<WindowId>) {
        match self {
            Node::Leaf(leaf) => into.push(*leaf),
            Node::Split { first, second, .. } => {
                first.collect(into);
                second.collect(into);
            }
        }
    }

    fn last(&self) -> WindowId {
        match self {
            Node::Leaf(leaf) => *leaf,
            Node::Split { second, .. } => second.last(),
        }
    }

    fn halved(first: WindowId, second: WindowId, flipped: bool) -> Node {
        Node::Split {
            flipped,
            ratio: RATIO_WHOLE / 2,
            first: Box::new(Node::Leaf(first)),
            second: Box::new(Node::Leaf(second)),
        }
    }

    fn split_at(&mut self, at: WindowId, new: WindowId, side: Side, flipped: bool) -> bool {
        match self {
            Node::Leaf(leaf) if *leaf == at => {
                *self = match side {
                    Side::Before => Node::halved(new, at, flipped),
                    Side::After => Node::halved(at, new, flipped),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { first, second, .. } => {
                first.split_at(at, new, side, flipped) || second.split_at(at, new, side, flipped)
            }
        }
    }

    fn without(self, window: WindowId) -> Option<Node> {
        match self {
            Node::Leaf(leaf) if leaf == window => None,
            Node::Leaf(_) => Some(self),
            Node::Split {
                flipped,
                ratio,
                first,
                second,
            } => match (first.without(window), second.without(window)) {
                (Some(first), Some(second)) => Some(Node::Split {
                    flipped,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
        }
    }

    fn flip_parent_of(&mut self, window: WindowId) -> bool {
        match self {
            Node::Leaf(_) => false,
            Node::Split {
                flipped,
                first,
                second,
                ..
            } => {
                let direct = matches!(**first, Node::Leaf(leaf) if leaf == window)
                    || matches!(**second, Node::Leaf(leaf) if leaf == window);
                if direct {
                    *flipped = !*flipped;
                    true
                } else {
                    first.flip_parent_of(window) || second.flip_parent_of(window)
                }
            }
        }
    }

    fn swap(&mut self, a: WindowId, b: WindowId) {
        match self {
            Node::Leaf(leaf) => {
                if *leaf == a {
                    *leaf = b;
                } else if *leaf == b {
                    *leaf = a;
                }
            }
            Node::Split { first, second, .. } => {
                first.swap(a, b);
                second.swap(a, b);
            }
        }
    }

    fn tiles(&self, area: Rect, into: &mut Vec<(WindowId, Rect)>) {
        match self {
            Node::Leaf(leaf) => into.push((*leaf, area)),
            Node::Split {
                flipped,
                ratio,
                first,
                second,
            } => {
                let (a, b) = halves(area, *flipped, *ratio);
                first.tiles(a, into);
                second.tiles(b, into);
            }
        }
    }

    fn resize(&mut self, window: WindowId, area: Rect, wide: bool, by: i32) -> bool {
        let Node::Split {
            flipped,
            ratio,
            first,
            second,
        } = self
        else {
            return false;
        };
        let (a, b) = halves(area, *flipped, *ratio);
        let in_first = first.contains(window);
        let inner = if in_first {
            first.resize(window, a, wide, by)
        } else if second.contains(window) {
            second.resize(window, b, wide, by)
        } else {
            return false;
        };
        if inner {
            return true;
        }
        if side_by_side(area, *flipped) != wide {
            return false;
        }
        let whole = if wide { area.width } else { area.height };
        if whole <= 0 {
            return false;
        }
        let by = if in_first { by } else { by.saturating_neg() };
        *ratio = pushed(*ratio, by, whole);
        true
    }

    fn split_at_edge(
        &mut self,
        window: WindowId,
        area: Rect,
        edge: u32,
    ) -> Option<(&mut i32, Rect)> {
        let Node::Split {
            flipped,
            ratio,
            first,
            second,
        } = self
        else {
            return None;
        };
        let wide = side_by_side(area, *flipped);
        let (a, b) = halves(area, *flipped, *ratio);
        let in_first = first.contains(window);
        let inner = if in_first {
            first.split_at_edge(window, a, edge)
        } else {
            second.split_at_edge(window, b, edge)
        };
        let own = match (wide, in_first) {
            (true, true) => EDGE_RIGHT,
            (true, false) => EDGE_LEFT,
            (false, true) => EDGE_BOTTOM,
            (false, false) => EDGE_TOP,
        };
        inner.or((own == edge).then_some((ratio, area)))
    }

    fn keeps_directions(&mut self, before: &Node, stood: Rect, area: Rect) {
        if let Node::Split {
            flipped: was_flipped,
            ratio: was_ratio,
            first: first_before,
            second: second_before,
        } = before
            && let Node::Split {
                flipped,
                ratio,
                first,
                second,
            } = self
        {
            let wide = side_by_side(stood, *was_flipped);
            *flipped = side_by_side(area, false) != wide;
            let (stood_first, stood_second) = halves(stood, *was_flipped, *was_ratio);
            let (a, b) = halves(area, *flipped, *ratio);
            first.keeps_directions(first_before, stood_first, a);
            second.keeps_directions(second_before, stood_second, b);
        }
    }
}

const DEPTH_MOST: usize = 512;

impl Node {
    fn write(&self, number: &dyn Fn(WindowId) -> Option<u64>, into: &mut Vec<String>) -> bool {
        match self {
            Node::Leaf(leaf) => match number(*leaf) {
                Some(n) => {
                    into.push(n.to_string());
                    true
                }
                None => false,
            },
            Node::Split {
                flipped,
                ratio,
                first,
                second,
            } => {
                let at = into.len();
                into.push("s".to_string());
                into.push(ratio.to_string());
                into.push(u8::from(*flipped).to_string());
                let mut first_words = Vec::new();
                let mut second_words = Vec::new();
                let first_ok = first.write(number, &mut first_words);
                let second_ok = second.write(number, &mut second_words);
                match (first_ok, second_ok) {
                    (true, true) => {
                        into.extend(first_words);
                        into.extend(second_words);
                        true
                    }
                    (true, false) => {
                        into.truncate(at);
                        into.extend(first_words);
                        true
                    }
                    (false, true) => {
                        into.truncate(at);
                        into.extend(second_words);
                        true
                    }
                    (false, false) => {
                        into.truncate(at);
                        false
                    }
                }
            }
        }
    }

    fn read(
        words: &[&str],
        at: &mut usize,
        depth: usize,
        window: &mut dyn FnMut(u64) -> Option<WindowId>,
    ) -> Result<Option<Node>, ()> {
        if depth > DEPTH_MOST {
            return Err(());
        }
        let word = *words.get(*at).ok_or(())?;
        *at += 1;
        if word != "s" {
            let number: u64 = word.parse().map_err(|_| ())?;
            return Ok(window(number).map(Node::Leaf));
        }
        let ratio: i32 = words.get(*at).ok_or(())?.parse().map_err(|_| ())?;
        let ratio = if ratio > THOUSANDTHS {
            ratio
        } else {
            ratio.saturating_mul(RATIO_WHOLE / THOUSANDTHS)
        };
        let flipped = match *words.get(*at + 1).ok_or(())? {
            "0" => false,
            "1" => true,
            _ => return Err(()),
        };
        *at += 2;
        let first = Node::read(words, at, depth + 1, window)?;
        let second = Node::read(words, at, depth + 1, window)?;
        Ok(match (first, second) {
            (Some(first), Some(second)) => Some(Node::Split {
                flipped,
                ratio: ratio.clamp(*RATIO_RANGE.start(), *RATIO_RANGE.end()),
                first: Box::new(first),
                second: Box::new(second),
            }),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        })
    }
}

impl Dwindle {
    pub fn written(&self, number: &dyn Fn(WindowId) -> Option<u64>) -> Vec<String> {
        let mut words = Vec::new();
        if let Some(root) = &self.root {
            root.write(number, &mut words);
        }
        words
    }

    pub fn read(
        words: &[&str],
        window: &mut dyn FnMut(u64) -> Option<WindowId>,
    ) -> Option<Dwindle> {
        if words.is_empty() {
            return Some(Dwindle::default());
        }
        let mut at = 0;
        let root = Node::read(words, &mut at, 0, window).ok()?;
        (at == words.len()).then_some(Dwindle { root })
    }

    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub fn contains(&self, window: WindowId) -> bool {
        self.root.as_ref().is_some_and(|root| root.contains(window))
    }

    pub fn windows(&self) -> Vec<WindowId> {
        let mut all = Vec::new();
        if let Some(root) = &self.root {
            root.collect(&mut all);
        }
        all
    }

    pub fn insert(&mut self, window: WindowId, beside: Option<WindowId>) {
        if self.contains(window) {
            return;
        }
        let Some(root) = &mut self.root else {
            self.root = Some(Node::Leaf(window));
            return;
        };
        let at = beside
            .filter(|beside| root.contains(*beside))
            .unwrap_or_else(|| root.last());
        root.split_at(at, window, Side::After, false);
    }

    pub fn insert_before(&mut self, window: WindowId, other: WindowId) {
        if !self.contains(window)
            && let Some(root) = &mut self.root
        {
            root.split_at(other, window, Side::Before, false);
        }
    }

    pub fn drop_at(
        &mut self,
        window: WindowId,
        covering: Option<WindowId>,
        area: Rect,
        inner_gap: i32,
        point: (i32, i32),
    ) {
        if self.contains(window) {
            return;
        }
        match self.dropped(covering, area, inner_gap, point) {
            Some(gap) => self.insert_at(window, gap),
            None => self.insert(window, None),
        }
    }

    pub(crate) fn dropped(
        &self,
        covering: Option<WindowId>,
        area: Rect,
        inner_gap: i32,
        point: (i32, i32),
    ) -> Option<Gap> {
        let tiles = self.layout(area, inner_gap);
        let tile = seen_at(&tiles, covering, area, point)?;
        self.beside(tile, tile.rect, area, point)
    }

    pub(crate) fn dropped_from_within(
        &self,
        window: WindowId,
        covering: Option<WindowId>,
        area: Rect,
        inner_gap: i32,
        point: (i32, i32),
    ) -> Option<Gap> {
        let seen = self.dropped(covering, area, inner_gap, point)?;
        if seen.tile.window == window || !self.contains(window) {
            return Some(seen);
        }
        let mut rest = self.clone();
        rest.remove(window);
        let grown = rest.tile_of(seen.tile.window, area, inner_gap)?;
        rest.beside(seen.tile, grown.rect, area, point)
    }

    fn beside(&self, tile: Tile, split: Rect, area: Rect, point: (i32, i32)) -> Option<Gap> {
        let wide = side_by_side(split, false);
        let flipped = self
            .layout(area, 0)
            .iter()
            .find(|whole| whole.window == tile.window)
            .is_some_and(|whole| side_by_side(whole.rect, false) != wide);
        Some(Gap {
            tile,
            side: half_of(tile.rect, wide, point),
            flipped,
        })
    }

    pub(crate) fn insert_at(&mut self, window: WindowId, gap: Gap) {
        if !self.contains(window)
            && let Some(root) = &mut self.root
        {
            root.split_at(gap.tile.window, window, gap.side, gap.flipped);
        }
    }

    pub fn remove(&mut self, window: WindowId) {
        if let Some(root) = self.root.take() {
            self.root = root.without(window);
        }
    }

    pub fn flip(&mut self, window: WindowId) -> bool {
        self.root
            .as_mut()
            .is_some_and(|root| root.flip_parent_of(window))
    }

    pub fn hand_over(&mut self, old: WindowId, new: WindowId) {
        if let Some(root) = self.root.as_mut().filter(|root| !root.contains(new)) {
            root.swap(old, new);
        }
    }

    pub fn swap(&mut self, a: WindowId, b: WindowId) {
        if a != b
            && self.contains(a)
            && self.contains(b)
            && let Some(root) = &mut self.root
        {
            root.swap(a, b);
        }
    }

    pub fn resize(&mut self, window: WindowId, area: Rect, dx: i32, dy: i32) -> bool {
        let Some(root) = &mut self.root else {
            return false;
        };
        let mut changed = false;
        if dx != 0 {
            changed |= root.resize(window, area, true, dx);
        }
        if dy != 0 {
            changed |= root.resize(window, area, false, dy);
        }
        changed
    }

    pub(crate) fn pulled(
        &self,
        window: WindowId,
        area: Rect,
        edges: u32,
        (dx, dy): (i32, i32),
    ) -> Dwindle {
        let mut tree = self.clone();
        for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM] {
            let before = tree.root.clone();
            if edges & edge != 0
                && let Some((root, before)) = tree.root.as_mut().zip(before)
                && let Some((ratio, split)) = root.split_at_edge(window, area, edge)
            {
                *ratio = match edge {
                    EDGE_LEFT | EDGE_RIGHT => pushed(*ratio, dx, split.width),
                    _ => pushed(*ratio, dy, split.height),
                };
                root.keeps_directions(&before, area, area);
            }
        }
        tree
    }

    pub(crate) fn split_beside(&self, window: WindowId, area: Rect, edge: u32) -> Option<Rect> {
        let mut root = self.root.clone()?;
        let (_, split) = root.split_at_edge(window, area, edge)?;
        Some(split)
    }

    pub(crate) fn tile_of(&self, window: WindowId, area: Rect, inner_gap: i32) -> Option<Tile> {
        let mut tiles = self.layout(area, inner_gap).into_iter();
        tiles.find(|tile| tile.window == window)
    }

    pub fn layout(&self, area: Rect, inner_gap: i32) -> Vec<Tile> {
        let mut raw = Vec::new();
        if let Some(root) = &self.root {
            root.tiles(area, &mut raw);
        }
        gapped(raw, area, inner_gap)
    }
}

pub(crate) fn gapped(raw: Vec<(WindowId, Rect)>, area: Rect, inner_gap: i32) -> Vec<Tile> {
    let half = inner_gap.max(0) / 2;
    let rest = inner_gap.max(0).saturating_sub(half);
    raw.into_iter()
        .map(|(window, rect)| {
            let mut edges = 0;
            let mut x = rect.x;
            let mut y = rect.y;
            let mut right = rect.right();
            let mut bottom = rect.bottom();
            if rect.x > area.x {
                edges |= EDGE_LEFT;
                x = x.saturating_add(rest);
            }
            if rect.right() < area.right() {
                edges |= EDGE_RIGHT;
                right = right.saturating_sub(half);
            }
            if rect.y > area.y {
                edges |= EDGE_TOP;
                y = y.saturating_add(rest);
            }
            if rect.bottom() < area.bottom() {
                edges |= EDGE_BOTTOM;
                bottom = bottom.saturating_sub(half);
            }
            Tile {
                window,
                rect: Rect::new(
                    x,
                    y,
                    right.saturating_sub(x).max(1),
                    bottom.saturating_sub(y).max(1),
                ),
                edges,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;

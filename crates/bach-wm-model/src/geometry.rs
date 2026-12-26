pub use bach_config::wm::Dir;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn opposite(dir: Dir) -> Dir {
    match dir {
        Dir::Left => Dir::Right,
        Dir::Right => Dir::Left,
        Dir::Up => Dir::Down,
        Dir::Down => Dir::Up,
    }
}

pub const EDGE_TOP: u32 = 1;
pub const EDGE_BOTTOM: u32 = 2;
pub const EDGE_LEFT: u32 = 4;
pub const EDGE_RIGHT: u32 = 8;

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }

    pub fn centre(self) -> (i32, i32) {
        (
            self.x.saturating_add(self.width / 2),
            self.y.saturating_add(self.height / 2),
        )
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn away_from(self, (x, y): (i32, i32)) -> i64 {
        let apart = |at: i32, from: i32, to: i32| {
            let at = i64::from(at);
            (i64::from(from) - at).max(at - i64::from(to) + 1).max(0)
        };
        let dx = apart(x, self.x, self.right());
        let dy = apart(y, self.y, self.bottom());
        dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
    }

    pub fn inset(self, by: i32) -> Rect {
        let twice = by.saturating_mul(2);
        Rect {
            x: self.x.saturating_add(by),
            y: self.y.saturating_add(by),
            width: self.width.saturating_sub(twice).max(1),
            height: self.height.saturating_sub(twice).max(1),
        }
    }

    pub fn centred_in(self, outer: Rect) -> Rect {
        let (cx, cy) = outer.centre();
        Rect {
            x: cx.saturating_sub(self.width / 2),
            y: cy.saturating_sub(self.height / 2),
            width: self.width,
            height: self.height,
        }
    }

    pub fn under(self, point: (i32, i32)) -> Rect {
        let (x, y) = point;
        if self.contains(x, y) {
            self
        } else {
            self.centred_in(Rect::new(x, y, 0, 0))
        }
    }

    pub fn within(self, outer: Rect) -> Rect {
        let x = self.x.max(outer.x);
        let y = self.y.max(outer.y);
        Rect {
            x,
            y,
            width: self.right().min(outer.right()).saturating_sub(x),
            height: self.bottom().min(outer.bottom()).saturating_sub(y),
        }
    }

    pub fn moved(self, dx: i32, dy: i32) -> Rect {
        Rect {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
            ..self
        }
    }
}

pub fn beyond(from: Rect, to: Rect, dir: Dir) -> Option<i64> {
    let (fx, fy) = from.centre();
    let (tx, ty) = to.centre();
    let (along, across) = match dir {
        Dir::Left => (i64::from(fx) - i64::from(tx), i64::from(ty) - i64::from(fy)),
        Dir::Right => (i64::from(tx) - i64::from(fx), i64::from(ty) - i64::from(fy)),
        Dir::Up => (i64::from(fy) - i64::from(ty), i64::from(tx) - i64::from(fx)),
        Dir::Down => (i64::from(ty) - i64::from(fy), i64::from(tx) - i64::from(fx)),
    };
    if along <= 0 {
        return None;
    }
    let penalty = if in_the_way(from, to, dir) {
        0
    } else {
        1_i64 << 40
    };
    Some(penalty + along + across.abs() * 2)
}

pub fn past(from: Rect, to: Rect, dir: Dir) -> bool {
    match dir {
        Dir::Left => to.right() <= from.x.saturating_add(1),
        Dir::Right => to.x >= from.right().saturating_sub(1),
        Dir::Up => to.bottom() <= from.y.saturating_add(1),
        Dir::Down => to.y >= from.bottom().saturating_sub(1),
    }
}

pub fn near_edge(rect: Rect, dir: Dir) -> i32 {
    match dir {
        Dir::Left => rect.right().saturating_neg(),
        Dir::Right => rect.x,
        Dir::Up => rect.bottom().saturating_neg(),
        Dir::Down => rect.y,
    }
}

pub fn in_the_way(from: Rect, to: Rect, dir: Dir) -> bool {
    let shares = match dir {
        Dir::Left | Dir::Right => spans(from.y, from.bottom(), to.y, to.bottom()),
        Dir::Up | Dir::Down => spans(from.x, from.right(), to.x, to.right()),
    };
    shares && past(from, to, dir)
}

fn spans(a0: i32, a1: i32, b0: i32, b1: i32) -> bool {
    a0 < b1 && b0 < a1
}

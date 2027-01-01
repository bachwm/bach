use crate::input::{Position, UNIT, clamped};
use crate::layout::{Point, Size, Spot};
use crate::scale::Turn;
use crate::windows::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawingArea {
    rect: Rect,
    of: Size,
}

impl DrawingArea {
    pub fn new(rect: Rect, of: Size) -> Option<DrawingArea> {
        let within = |from: i32, length: u32, of: u32| {
            let from = u32::try_from(from).ok()?;
            let ends = from.checked_add(length)?;
            (length > 0 && ends <= of).then_some(())
        };
        within(rect.at.x, rect.size.width, of.width)?;
        within(rect.at.y, rect.size.height, of.height)?;
        Some(DrawingArea { rect, of })
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn of(&self) -> Size {
        self.of
    }

    pub fn on(&self, screen: &Spot) -> Spot {
        let along = |from: i32, length: u32, of: u32, now: u32| {
            let from = u64::from(from.unsigned_abs());
            let (now, of) = (u64::from(now), u64::from(of.max(1)));
            let starts = (from * now / of) as u32;
            let ends = ((from + u64::from(length)) * now).div_ceil(of) as u32;
            (starts, ends.saturating_sub(starts))
        };
        let Rect { at, size } = self.rect;
        let (x, width) = along(at.x, size.width, self.of.width, screen.size.width);
        let (y, height) = along(at.y, size.height, self.of.height, screen.size.height);
        Spot {
            place: screen.place,
            at: Point {
                x: screen.at.x.saturating_add_unsigned(x),
                y: screen.at.y.saturating_add_unsigned(y),
            },
            size: Size { width, height },
        }
    }

    pub fn on_its_side(&self) -> DrawingArea {
        let Rect { at, size } = self.rect;
        let (wide, high) = (f64::from(size.height), f64::from(size.width));
        let room = (f64::from(self.of.width), f64::from(self.of.height));
        let share = (room.0 / wide).min(room.1 / high).min(1.0);
        let along = |from: i32, before: u32, now: f64, room: f64| {
            let now = (now * share).round().max(1.0);
            let from = f64::from(from) + ((f64::from(before) - now) / 2.0).trunc();
            (from.min(room - now).max(0.0) as i32, now as u32)
        };
        let (x, width) = along(at.x, size.width, wide, room.0);
        let (y, height) = along(at.y, size.height, high, room.1);
        DrawingArea {
            rect: Rect {
                at: Point { x, y },
                size: Size { width, height },
            },
            of: self.of,
        }
    }
}

pub fn turned_way(turn: Turn, (x, y): (f64, f64)) -> (f64, f64) {
    match turn {
        Turn::Upright => (x, y),
        Turn::Right => (-y, x),
        Turn::UpsideDown => (-x, -y),
        Turn::Left => (y, -x),
    }
}

pub fn under_the_pen(
    screen: &Spot,
    turn: Turn,
    sides: Option<(f64, f64)>,
    at: (f64, f64),
) -> Position {
    let size = (f64::from(screen.size.width), f64::from(screen.size.height));
    let known = |(wide, high): &(f64, f64)| *wide > 0.0 && *high > 0.0;
    let lie = |sides| {
        let (wide, high) = turned_way(turn, sides);
        (wide.abs(), high.abs())
    };
    let sides = sides.filter(known).map_or(size, lie);
    let scale = (size.0 / sides.0).max(size.1 / sides.1);
    let along = |from: i32, length: f64, side: f64, off: f64| {
        let middle = f64::from(from) + length / 2.0;
        ((middle + off * side * scale) * UNIT as f64) as i64
    };
    let off = turned_way(turn, (at.0 - 0.5, at.1 - 0.5));
    let point = Position {
        x: along(screen.at.x, size.0, sides.0, off.0),
        y: along(screen.at.y, size.1, sides.1, off.1),
    };
    clamped(screen, point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::PlaceId;

    fn screen(at: (i32, i32), width: u32, height: u32) -> Spot {
        Spot {
            place: PlaceId(1),
            at: Point { x: at.0, y: at.1 },
            size: Size { width, height },
        }
    }

    fn units(position: Position) -> (f64, f64) {
        let units = |at: i64| at as f64 / UNIT as f64;
        (units(position.x), units(position.y))
    }

    fn pen(screen: &Spot, sides: Option<(f64, f64)>, at: (f64, f64)) -> Position {
        under_the_pen(screen, Turn::Upright, sides, at)
    }

    fn last(at: i32) -> f64 {
        f64::from(at) - 1.0 / UNIT as f64
    }

    #[test]
    fn the_middle_of_the_tablet_is_the_middle_of_the_screen_wherever_it_stands() {
        for at in [(0, 0), (1920, -300), (-2560, 40)] {
            let screen = screen(at, 1600, 900);
            let middle = (f64::from(at.0) + 800.0, f64::from(at.1) + 450.0);
            for sides in [Some((160.0, 100.0)), Some((100.0, 160.0)), None] {
                assert_eq!(units(pen(&screen, sides, (0.5, 0.5))), middle);
            }
        }
    }

    #[test]
    fn a_way_on_the_tablet_is_as_long_across_as_down() {
        let screen = screen((0, 0), 1600, 900);
        let sides = (160.0, 100.0);
        let from = units(pen(&screen, Some(sides), (0.5, 0.5)));
        let across = units(pen(&screen, Some(sides), (0.5 + 10.0 / 160.0, 0.5)));
        let down = units(pen(&screen, Some(sides), (0.5, 0.5 + 10.0 / 100.0)));
        assert_eq!((across.0 - from.0, across.1), (100.0, from.1));
        assert_eq!((down.0, down.1 - from.1), (from.0, 100.0));
    }

    #[test]
    fn the_pen_reaches_every_corner_and_a_strip_of_a_higher_tablet_is_not_used() {
        let screen = screen((100, 50), 1600, 900);
        let sides = Some((160.0, 100.0));
        assert_eq!(units(pen(&screen, sides, (0.0, 0.0))), (100.0, 50.0));
        assert_eq!(units(pen(&screen, sides, (0.0, 0.05))), (100.0, 50.0));
        assert_eq!(units(pen(&screen, sides, (0.0, 0.06))), (100.0, 60.0));
        assert_eq!(
            units(pen(&screen, sides, (1.0, 1.0))),
            (last(1700), last(950))
        );
    }

    #[test]
    fn a_wider_tablet_leaves_a_strip_at_its_sides() {
        let screen = screen((0, 0), 1000, 1000);
        let sides = Some((200.0, 100.0));
        assert_eq!(units(pen(&screen, sides, (0.25, 0.0))), (0.0, 0.0));
        assert_eq!(units(pen(&screen, sides, (0.3, 0.1))), (100.0, 100.0));
        assert_eq!(
            units(pen(&screen, sides, (0.75, 1.0))),
            (last(1000), last(1000))
        );
    }

    #[test]
    fn a_tablet_that_does_not_say_its_size_covers_the_screen_exactly() {
        let screen = screen((0, 0), 1000, 500);
        for sides in [None, Some((0.0, 0.0)), Some((-3.0, 8.0))] {
            assert_eq!(units(pen(&screen, sides, (0.0, 0.0))), (0.0, 0.0));
            assert_eq!(units(pen(&screen, sides, (0.25, 0.5))), (250.0, 250.0));
        }
    }

    #[test]
    fn nothing_a_tablet_says_puts_the_pen_off_the_screen() {
        let screen = screen((-50, 20), 1000, 500);
        let odd = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -4.0, 9.0];
        for x in odd {
            for y in odd {
                for sides in [
                    None,
                    Some((160.0, 100.0)),
                    Some((f64::NAN, x)),
                    Some((x, y)),
                ] {
                    let (x, y) = units(pen(&screen, sides, (x, y)));
                    assert!((-50.0..950.0).contains(&x), "{x}");
                    assert!((20.0..520.0).contains(&y), "{y}");
                }
            }
        }
    }

    #[test]
    fn a_turned_tablet_draws_the_way_the_hand_goes_and_as_far() {
        let screen = screen((0, 0), 1600, 1600);
        let (x, y) = (10.0 / 160.0, 10.0 / 100.0);
        for (turn, right, down) in [
            (Turn::Upright, (x, 0.0), (0.0, y)),
            (Turn::Right, (0.0, -y), (x, 0.0)),
            (Turn::UpsideDown, (-x, 0.0), (0.0, -y)),
            (Turn::Left, (0.0, y), (-x, 0.0)),
        ] {
            let goes = |way: (f64, f64)| {
                let at = (0.5 + way.0, 0.5 + way.1);
                let to = units(under_the_pen(&screen, turn, Some((160.0, 100.0)), at));
                (to.0.round() - 800.0, to.1.round() - 800.0)
            };
            assert_eq!(goes((0.0, 0.0)), (0.0, 0.0), "{turn:?}");
            assert_eq!(goes(right), (160.0, 0.0), "{turn:?}");
            assert_eq!(goes(down), (0.0, 160.0), "{turn:?}");
        }
    }

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            at: Point { x, y },
            size: Size { width, height },
        }
    }

    #[test]
    fn an_area_stays_as_it_was_selected_while_the_screen_keeps_its_size() {
        let of = Size {
            width: 1707,
            height: 1067,
        };
        let area = DrawingArea::new(rect(333, 101, 777, 499), of).unwrap();
        let spot = area.on(&screen((-1707, 40), 1707, 1067));
        assert_eq!((spot.at.x, spot.at.y), (-1707 + 333, 141));
        assert_eq!((spot.size.width, spot.size.height), (777, 499));
        assert_eq!((area.rect(), area.of()), (rect(333, 101, 777, 499), of));
    }

    #[test]
    fn an_area_keeps_its_part_of_a_screen_that_changes_its_size() {
        let of = Size {
            width: 1600,
            height: 900,
        };
        let area = DrawingArea::new(rect(400, 90, 800, 450), of).unwrap();
        let larger = area.on(&screen((0, 0), 3200, 1800));
        assert_eq!(larger, screen((800, 180), 1600, 900));
        let turned = area.on(&screen((10, 20), 900, 1600));
        assert_eq!(turned, screen((10 + 225, 20 + 160), 450, 800));
    }

    #[test]
    fn an_area_is_never_empty_and_never_leaves_its_screen() {
        for (x, width) in [(0, 1), (999, 1), (0, 1000), (333, 334), (998, 2)] {
            let area = DrawingArea::new(
                rect(x, x, width, width),
                Size {
                    width: 1000,
                    height: 1000,
                },
            );
            for side in [1, 2, 3, 7, 500, 999, 1001, 16_384, u32::MAX] {
                let Spot { at, size, .. } = area.unwrap().on(&screen((0, 0), side, side));
                let ends = u64::from(at.x.unsigned_abs()) + u64::from(size.width);
                assert!(size.width > 0, "{x} {width} on {side}");
                assert!(ends <= u64::from(side), "{x} {width} on {side}");
                assert_eq!((at.x, size.width), (at.y, size.height));
            }
        }
    }

    #[test]
    fn an_area_turns_around_its_middle_and_shrinks_only_where_the_screen_is_too_small() {
        let of = Size {
            width: 1600,
            height: 900,
        };
        for (before, after, back) in [
            (
                rect(400, 200, 640, 400),
                rect(520, 80, 400, 640),
                rect(400, 200, 640, 400),
            ),
            (
                rect(0, 500, 640, 400),
                rect(120, 260, 400, 640),
                rect(0, 380, 640, 400),
            ),
            (
                rect(80, 0, 1440, 900),
                rect(518, 0, 563, 900),
                rect(350, 168, 900, 563),
            ),
            (
                rect(100, 100, 401, 250),
                rect(175, 25, 250, 401),
                rect(100, 100, 401, 250),
            ),
            (rect(7, 7, 1, 1), rect(7, 7, 1, 1), rect(7, 7, 1, 1)),
            (
                rect(0, 0, 1600, 1),
                rect(799, 0, 1, 900),
                rect(350, 449, 900, 1),
            ),
        ] {
            let turned = DrawingArea::new(before, of).unwrap().on_its_side();
            assert_eq!((turned.rect(), turned.of()), (after, of));
            assert_eq!(turned.on_its_side().rect(), back);
            assert_eq!(DrawingArea::new(after, of), Some(turned));
        }
    }

    #[test]
    fn an_area_that_is_empty_or_not_wholly_on_its_screen_is_none() {
        let of = Size {
            width: 1600,
            height: 900,
        };
        assert!(DrawingArea::new(rect(0, 0, 1600, 900), of).is_some());
        for wrong in [
            rect(0, 0, 0, 900),
            rect(0, 0, 1600, 0),
            rect(1, 0, 1600, 900),
            rect(0, 1, 1600, 900),
            rect(-1, 0, 100, 100),
            rect(0, -1, 100, 100),
            rect(1600, 0, 1, 1),
            rect(i32::MAX, 0, u32::MAX, 1),
        ] {
            assert_eq!(DrawingArea::new(wrong, of), None, "{wrong:?}");
        }
    }
}

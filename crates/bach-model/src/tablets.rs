use crate::input::{Position, UNIT, clamped};
use crate::layout::Spot;

pub fn under_the_pen(screen: &Spot, sides: Option<(f64, f64)>, at: (f64, f64)) -> Position {
    let size = (f64::from(screen.size.width), f64::from(screen.size.height));
    let known = |(wide, high): &(f64, f64)| *wide > 0.0 && *high > 0.0;
    let sides = sides.filter(known).unwrap_or(size);
    let scale = (size.0 / sides.0).max(size.1 / sides.1);
    let along = |from: i32, length: f64, side: f64, at: f64| {
        let middle = f64::from(from) + length / 2.0;
        ((middle + (at - 0.5) * side * scale) * UNIT as f64) as i64
    };
    let point = Position {
        x: along(screen.at.x, size.0, sides.0, at.0),
        y: along(screen.at.y, size.1, sides.1, at.1),
    };
    clamped(screen, point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Point, Size};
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

    fn last(at: i32) -> f64 {
        f64::from(at) - 1.0 / UNIT as f64
    }

    #[test]
    fn the_middle_of_the_tablet_is_the_middle_of_the_screen_wherever_it_stands() {
        for at in [(0, 0), (1920, -300), (-2560, 40)] {
            let screen = screen(at, 1600, 900);
            let middle = (f64::from(at.0) + 800.0, f64::from(at.1) + 450.0);
            for sides in [Some((160.0, 100.0)), Some((100.0, 160.0)), None] {
                assert_eq!(units(under_the_pen(&screen, sides, (0.5, 0.5))), middle);
            }
        }
    }

    #[test]
    fn a_way_on_the_tablet_is_as_long_across_as_down() {
        let screen = screen((0, 0), 1600, 900);
        let sides = (160.0, 100.0);
        let from = units(under_the_pen(&screen, Some(sides), (0.5, 0.5)));
        let across = units(under_the_pen(
            &screen,
            Some(sides),
            (0.5 + 10.0 / 160.0, 0.5),
        ));
        let down = units(under_the_pen(
            &screen,
            Some(sides),
            (0.5, 0.5 + 10.0 / 100.0),
        ));
        assert_eq!((across.0 - from.0, across.1), (100.0, from.1));
        assert_eq!((down.0, down.1 - from.1), (from.0, 100.0));
    }

    #[test]
    fn the_pen_reaches_every_corner_and_a_strip_of_a_higher_tablet_is_not_used() {
        let screen = screen((100, 50), 1600, 900);
        let sides = Some((160.0, 100.0));
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.0, 0.0))),
            (100.0, 50.0)
        );
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.0, 0.05))),
            (100.0, 50.0)
        );
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.0, 0.06))),
            (100.0, 60.0)
        );
        assert_eq!(
            units(under_the_pen(&screen, sides, (1.0, 1.0))),
            (last(1700), last(950))
        );
    }

    #[test]
    fn a_wider_tablet_leaves_a_strip_at_its_sides() {
        let screen = screen((0, 0), 1000, 1000);
        let sides = Some((200.0, 100.0));
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.25, 0.0))),
            (0.0, 0.0)
        );
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.3, 0.1))),
            (100.0, 100.0)
        );
        assert_eq!(
            units(under_the_pen(&screen, sides, (0.75, 1.0))),
            (last(1000), last(1000))
        );
    }

    #[test]
    fn a_tablet_that_does_not_say_its_size_covers_the_screen_exactly() {
        let screen = screen((0, 0), 1000, 500);
        for sides in [None, Some((0.0, 0.0)), Some((-3.0, 8.0))] {
            assert_eq!(units(under_the_pen(&screen, sides, (0.0, 0.0))), (0.0, 0.0));
            assert_eq!(
                units(under_the_pen(&screen, sides, (0.25, 0.5))),
                (250.0, 250.0)
            );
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
                    let (x, y) = units(under_the_pen(&screen, sides, (x, y)));
                    assert!((-50.0..950.0).contains(&x), "{x}");
                    assert!((20.0..520.0).contains(&y), "{y}");
                }
            }
        }
    }
}

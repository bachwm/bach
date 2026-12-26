use smithay::reexports::wayland_server::protocol::wl_region::{Request, WlRegion};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::compositor::{
    RectangleKind, RegionAttributes, SurfaceAttributes, SurfaceData, get_region_attributes,
};

pub(super) const PARTS: usize = 64;
const MOST_PIECES: usize = 256;

pub(super) fn taken(region: &WlRegion, request: &Request) -> bool {
    matches!(request, Request::Destroy) || get_region_attributes(region).rects.len() <= PARTS
}

pub(super) fn hears(states: &SurfaceData, at: Point<f64, Logical>) -> bool {
    let mut cached = states.cached_state.get::<SurfaceAttributes>();
    obeyed(cached.current()).is_none_or(|region| region.contains(at.to_i32_floor::<i32>()))
}

pub(super) fn obeyed(surface: &SurfaceAttributes) -> Option<&RegionAttributes> {
    let region = surface.input_region.as_ref();
    region.filter(|region| region.rects.len() <= PARTS)
}

pub(super) fn pieces(
    region: &RegionAttributes,
    whole: Rectangle<i32, Logical>,
) -> Vec<Rectangle<i32, Logical>> {
    if region.rects.len() > PARTS {
        return Vec::new();
    }
    let own = Rectangle::from_size(whole.size);
    let over_all = |(_, part): &(RectangleKind, Rectangle<i32, Logical>)| part.contains_rect(own);
    let from = region.rects.iter().rposition(over_all).unwrap_or(0);
    let mut pieces: Vec<Rectangle<i32, Logical>> = Vec::new();
    for (kind, part) in region.rects.iter().skip(from) {
        let Some(part) = part.intersection(own) else {
            continue;
        };
        let part = Rectangle::new(part.loc + whole.loc, part.size);
        pieces = Rectangle::subtract_rects_many_in_place(pieces, [part]);
        if matches!(kind, RectangleKind::Add) {
            pieces.push(part);
        }
        pieces.retain(|piece| !piece.is_empty());
        if pieces.len() > MOST_PIECES {
            return Vec::new();
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(parts: &[(RectangleKind, [i32; 4])]) -> RegionAttributes {
        let mut region = RegionAttributes::default();
        for (kind, [x, y, wide, high]) in parts {
            let part = Rectangle::new((*x, *y).into(), (*wide, *high).into());
            region.rects.push((*kind, part));
        }
        region
    }

    #[test]
    fn the_pieces_of_a_region_are_apart_and_follow_the_order_of_its_parts() {
        let whole = Rectangle::new((100, 50).into(), (30, 20).into());
        let mut seed = 7_u32;
        let mut next = |below: i32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as i32 % below
        };
        for _ in 0..300 {
            let parts: Vec<(RectangleKind, [i32; 4])> = (0..next(9))
                .map(|_| {
                    let kind = if next(3) > 0 {
                        RectangleKind::Add
                    } else {
                        RectangleKind::Subtract
                    };
                    let at = [next(40) - 5, next(30) - 5];
                    (kind, [at[0], at[1], next(25), next(25)])
                })
                .collect();
            let pieces = pieces(&region(&parts), whole);
            for y in -5..25 {
                for x in -5..35 {
                    let inside = (0..30).contains(&x) && (0..20).contains(&y);
                    let last = parts.iter().rev().find(|(_, [left, top, wide, high])| {
                        (*left..left + wide).contains(&x) && (*top..top + high).contains(&y)
                    });
                    let wanted = inside && matches!(last, Some((RectangleKind::Add, _)));
                    let at = Point::from((x + 100, y + 50));
                    let over = pieces.iter().filter(|piece| piece.contains(at)).count();
                    assert_eq!(over, usize::from(wanted), "{x} {y} {parts:?}");
                }
            }
        }
    }

    #[test]
    fn a_region_of_too_many_parts_or_pieces_has_none() {
        let whole = Rectangle::from_size((1_000, 1_000).into());
        let add = |at: i32| (RectangleKind::Add, [at * 2, 0, 1, 1_000]);
        let columns: Vec<_> = (0..64).map(add).collect();
        assert_eq!(pieces(&region(&columns), whole).len(), 64);
        let columns: Vec<_> = (0..65).map(add).collect();
        assert!(pieces(&region(&columns), whole).is_empty());
        let cut = |at: i32| (RectangleKind::Subtract, [0, at * 2 + 1, 1_000, 1]);
        let grid = |down: i32| -> Vec<_> { (0..32).map(add).chain((0..down).map(cut)).collect() };
        assert_eq!(pieces(&region(&grid(7)), whole).len(), 256);
        assert!(pieces(&region(&grid(8)), whole).is_empty());
        let all = |kind: RectangleKind| {
            let mut parts = grid(8);
            parts.push((kind, [-5, -5, i32::MAX, i32::MAX]));
            parts.push((RectangleKind::Subtract, [0, 0, 10, 1_000]));
            pieces(&region(&parts), whole)
        };
        let left = Rectangle::new((10, 0).into(), (990, 1_000).into());
        assert_eq!(all(RectangleKind::Add), [left]);
        assert!(all(RectangleKind::Subtract).is_empty());
    }
}

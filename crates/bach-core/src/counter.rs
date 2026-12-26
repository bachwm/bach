use bach_model::{Size, Turn, fitted};

pub type Rect = (i32, i32, i32, i32);

pub fn as_seen(turn: Turn, width: i32, height: i32) -> (i32, i32) {
    match turn {
        Turn::Upright | Turn::UpsideDown => (width, height),
        Turn::Right | Turn::Left => (height, width),
    }
}

pub fn within(turn: Turn, width: i32, height: i32, copied: Option<Size>) -> Rect {
    let (wide, high) = as_seen(turn, width, height);
    let whole = (0, 0, wide, high);
    let (Some(picture), Ok(across), Ok(down)) = (copied, u32::try_from(wide), u32::try_from(high))
    else {
        return whole;
    };
    let screen = Size {
        width: across,
        height: down,
    };
    let Some(fitted) = fitted(picture, screen) else {
        return whole;
    };
    let whole_number = |side: u32| i32::try_from(side).ok();
    match (
        whole_number(fitted.left),
        whole_number(fitted.top),
        whole_number(fitted.size.width),
        whole_number(fitted.size.height),
    ) {
        (Some(left), Some(top), Some(wide), Some(high)) => (left, top, wide, high),
        _ => whole,
    }
}

pub fn ground(within: Rect, turn: Turn, width: i32, height: i32) -> Option<Rect> {
    let (wide, high) = as_seen(turn, width, height);
    (within != (0, 0, wide, high)).then(|| onto_the_screen(within, turn, width, height))
}

pub fn picture(
    frames: u64,
    place: Option<u64>,
    width: i32,
    height: i32,
    turn: Turn,
    flipped: bool,
    within: Rect,
) -> impl Iterator<Item = Rect> {
    let (_, _, wide, high) = within;
    fitted_counter(frames, wide, high)
        .into_iter()
        .chain(
            place
                .into_iter()
                .flat_map(move |place| fitted_place(place, wide, high)),
        )
        .map(move |piece| laid(piece, within, (turn, flipped), width, height))
}

pub fn laid(
    piece: Rect,
    within: Rect,
    (turn, flipped): (Turn, bool),
    width: i32,
    height: i32,
) -> Rect {
    let (x, y, w, h) = piece;
    let (left, top, wide, _) = within;
    let x = if flipped { wide - x - w } else { x };
    onto_the_screen((x + left, y + top, w, h), turn, width, height)
}

pub fn onto_the_screen(seen: Rect, turn: Turn, width: i32, height: i32) -> Rect {
    let (x, y, wide, high) = seen;
    match turn {
        Turn::Upright => seen,
        Turn::Right => (y, height - x - wide, high, wide),
        Turn::Left => (width - y - high, x, high, wide),
        Turn::UpsideDown => (width - x - wide, height - y - high, wide, high),
    }
}

const SEGMENTS: [u8; 10] = [
    0b011_1111, 0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110, 0b110_1101, 0b111_1101, 0b000_0111,
    0b111_1111, 0b110_1111,
];

pub fn digit(value: u8, x: i32, y: i32, unit: i32) -> Vec<Rect> {
    let mask = SEGMENTS.get(usize::from(value)).copied().unwrap_or(0);
    let t = unit;
    let w = 4 * unit;
    let h = 7 * unit;
    let half = (h - t) / 2;
    let shapes: [Rect; 7] = [
        (x, y, w, t),
        (x + w - t, y, t, half + t),
        (x + w - t, y + half, t, h - half),
        (x, y + h - t, w, t),
        (x, y + half, t, h - half),
        (x, y, t, half + t),
        (x, y + half, w, t),
    ];
    shapes
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| mask & (1 << bit) != 0)
        .map(|(_, rect)| rect)
        .collect()
}

pub fn counter(value: u64, x: i32, y: i32, unit: i32) -> Vec<Rect> {
    let text = value.to_string();
    let advance = 6 * unit;
    let mut rects = Vec::new();
    let mut left = x;
    for ch in text.bytes() {
        rects.extend(digit(ch - b'0', left, y, unit));
        left += advance;
    }
    rects
}

pub fn fitted_counter(value: u64, width: i32, height: i32) -> Vec<Rect> {
    let count = i32::try_from(value.to_string().len()).unwrap_or(i32::MAX);
    let across = count.saturating_mul(6).saturating_add(6);
    let unit = small(height).min(width / across);
    if unit < 1 {
        return Vec::new();
    }
    counter(value, 4 * unit, 4 * unit, unit)
}

fn small(height: i32) -> i32 {
    (height / 60).max(1).min(height / 15)
}

pub fn fitted_place(value: u64, width: i32, height: i32) -> Vec<Rect> {
    let count = i32::try_from(value.to_string().len()).unwrap_or(i32::MAX);
    let across = count.saturating_mul(6).saturating_add(4);
    let unit = (height / 21).min(width / across);
    if unit < 1 {
        return Vec::new();
    }
    let top = (height - 7 * unit) / 2;
    if top <= 11 * small(height) {
        return Vec::new();
    }
    let wide = (count * 6 - 2) * unit;
    counter(value, (width - wide) / 2, top, unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(frames: u64, place: Option<u64>, width: i32, height: i32, turn: Turn) -> Vec<Rect> {
        let all = within(turn, width, height, None);
        assert_eq!(ground(all, turn, width, height), None);
        picture(frames, place, width, height, turn, false, all).collect()
    }

    #[test]
    fn eight_lights_every_segment_and_one_lights_two() {
        assert_eq!(digit(8, 0, 0, 2).len(), 7);
        assert_eq!(digit(1, 0, 0, 2).len(), 2);
        assert_eq!(digit(0, 0, 0, 2).len(), 6);
    }

    #[test]
    fn a_value_out_of_range_draws_nothing() {
        assert!(digit(10, 0, 0, 2).is_empty());
    }

    #[test]
    fn digits_stay_inside_their_cell() {
        for value in 0..10 {
            for (x, y, w, h) in digit(value, 10, 20, 3) {
                assert!(x >= 10 && y >= 20);
                assert!(x + w <= 10 + 12 && y + h <= 20 + 21);
            }
        }
    }

    #[test]
    fn counter_places_digits_left_to_right() {
        let rects = counter(18, 0, 0, 1);
        assert_eq!(rects.len(), 2 + 7);
        assert!(rects.iter().take(2).all(|(x, ..)| *x < 6));
        assert!(rects.iter().skip(2).all(|(x, ..)| *x >= 6));
    }

    fn inside(rects: &[Rect], width: i32, height: i32) -> bool {
        rects
            .iter()
            .all(|(x, y, w, h)| *x >= 0 && *y >= 0 && x + w <= width && y + h <= height)
    }

    #[test]
    fn a_narrow_window_keeps_every_digit_visible() {
        let rects = fitted_counter(1000, 400, 1200);
        assert_eq!(rects.len(), 2 + 6 + 6 + 6);
        assert!(inside(&rects, 400, 1200));
    }

    #[test]
    fn the_counter_shrinks_when_it_gains_a_digit() {
        for (width, height) in [(400, 1200), (130, 60), (1920, 1080), (61, 15)] {
            for value in [9, 10, 999, 1000, 99_999, 100_000] {
                let rects = fitted_counter(value, width, height);
                assert!(!rects.is_empty(), "{value} at {width}x{height}");
                assert!(inside(&rects, width, height), "{value} at {width}x{height}");
            }
        }
    }

    #[test]
    fn the_place_stands_large_in_the_middle_of_the_screen() {
        let rects = fitted_place(7, 1920, 1080);
        let left = rects.iter().map(|(x, ..)| *x).min().unwrap();
        let right = rects.iter().map(|(x, _, w, _)| x + w).max().unwrap();
        let top = rects.iter().map(|(_, y, ..)| *y).min().unwrap();
        let bottom = rects.iter().map(|(_, y, _, h)| y + h).max().unwrap();
        assert_eq!(bottom - top, 7 * (1080 / 21));
        assert!((left - (1920 - right)).abs() <= 1 + 3 * (1080 / 21));
        assert!((top - (1080 - bottom)).abs() <= 1);
    }

    #[test]
    fn the_place_stays_clear_of_the_frame_counter() {
        for (width, height) in [(1920, 1080), (3840, 2160), (1024, 768), (800, 1280)] {
            let frames = fitted_counter(u64::from(u32::MAX), width, height);
            let low = frames.iter().map(|(_, y, _, h)| y + h).max().unwrap();
            let place = fitted_place(12, width, height);
            let top = place.iter().map(|(_, y, ..)| *y).min().unwrap();
            assert!(top > low, "{width}x{height}");
        }
    }

    #[test]
    fn on_a_short_screen_the_place_is_left_out_rather_than_run_into_the_frame_counter() {
        for height in 1..=130 {
            for width in [20, 24, 61, 130, 400, 1920] {
                for frames in [0, 88, u64::MAX] {
                    for value in [1, 8, 12, 99_999] {
                        let low = fitted_counter(frames, width, height)
                            .iter()
                            .map(|(_, y, _, h)| y + h)
                            .max();
                        let top = fitted_place(value, width, height)
                            .iter()
                            .map(|(_, y, ..)| *y)
                            .min();
                        if let (Some(low), Some(top)) = (low, top) {
                            assert!(top > low, "{frames} and {value} at {width}x{height}");
                        }
                    }
                }
            }
        }
        assert!(fitted_place(8, 24, 21).is_empty());
        assert!(fitted_place(8, 24, 30).is_empty());
        assert!(!fitted_place(8, 24, 31).is_empty());
        assert!(!fitted_counter(88, 24, 21).is_empty());
    }

    #[test]
    fn a_place_of_any_size_fits_the_screen_or_is_left_out() {
        for (width, height) in [(1920, 1080), (400, 1200), (130, 60), (61, 21), (20, 20)] {
            for value in [1, 9, 10, 123, 99_999, u64::MAX] {
                let rects = fitted_place(value, width, height);
                assert!(inside(&rects, width, height), "{value} at {width}x{height}");
            }
        }
        assert!(!fitted_place(3, 1920, 1080).is_empty());
        assert!(fitted_place(3, 800, 20).is_empty());
        assert!(fitted_place(3, 0, 0).is_empty());
    }

    #[test]
    fn a_surface_too_small_draws_nothing() {
        assert!(fitted_counter(1000, 20, 1200).is_empty());
        assert!(fitted_counter(7, 800, 10).is_empty());
        assert!(fitted_counter(7, 0, 0).is_empty());
        assert!(fitted_counter(u64::MAX, 100, 100).is_empty());
    }

    #[test]
    fn a_screen_on_its_side_is_seen_with_its_sides_swapped() {
        assert_eq!(as_seen(Turn::Upright, 1920, 1080), (1920, 1080));
        assert_eq!(as_seen(Turn::UpsideDown, 1920, 1080), (1920, 1080));
        assert_eq!(as_seen(Turn::Right, 1920, 1080), (1080, 1920));
        assert_eq!(as_seen(Turn::Left, 1920, 1080), (1080, 1920));
    }

    #[test]
    fn what_is_seen_in_the_top_left_corner_lands_in_the_corner_the_turn_brings_there() {
        let seen = (0, 0, 10, 20);
        assert_eq!(
            onto_the_screen(seen, Turn::Upright, 1920, 1080),
            (0, 0, 10, 20)
        );
        assert_eq!(
            onto_the_screen(seen, Turn::Right, 1920, 1080),
            (0, 1070, 20, 10)
        );
        assert_eq!(
            onto_the_screen(seen, Turn::Left, 1920, 1080),
            (1900, 0, 20, 10)
        );
        assert_eq!(
            onto_the_screen(seen, Turn::UpsideDown, 1920, 1080),
            (1910, 1060, 10, 20)
        );
    }

    #[test]
    fn what_is_seen_to_the_right_or_below_moves_the_way_the_turn_says() {
        let right = (100, 0, 10, 20);
        let below = (0, 100, 10, 20);
        assert_eq!(
            onto_the_screen(right, Turn::Right, 1920, 1080),
            (0, 970, 20, 10)
        );
        assert_eq!(
            onto_the_screen(below, Turn::Right, 1920, 1080),
            (100, 1070, 20, 10)
        );
        assert_eq!(
            onto_the_screen(right, Turn::Left, 1920, 1080),
            (1900, 100, 20, 10)
        );
        assert_eq!(
            onto_the_screen(below, Turn::Left, 1920, 1080),
            (1800, 0, 20, 10)
        );
        assert_eq!(
            onto_the_screen(right, Turn::UpsideDown, 1920, 1080),
            (1810, 1060, 10, 20)
        );
        assert_eq!(
            onto_the_screen(below, Turn::UpsideDown, 1920, 1080),
            (1910, 960, 10, 20)
        );
    }

    #[test]
    fn the_picture_of_a_screen_that_is_not_turned_is_the_counter_and_the_place() {
        let mut plain = fitted_counter(4321, 1920, 1080);
        assert_eq!(whole(4321, None, 1920, 1080, Turn::Upright), plain);
        plain.extend(fitted_place(3, 1920, 1080));
        assert_eq!(whole(4321, Some(3), 1920, 1080, Turn::Upright), plain);
    }

    #[test]
    fn the_picture_of_a_turned_screen_is_drawn_for_how_it_is_seen_and_laid_onto_the_screen() {
        for turn in [Turn::Right, Turn::Left, Turn::UpsideDown] {
            let (wide, high) = as_seen(turn, 1920, 1080);
            let seen: Vec<Rect> = fitted_counter(4321, wide, high)
                .into_iter()
                .chain(fitted_place(3, wide, high))
                .collect();
            let shown: Vec<Rect> = seen
                .iter()
                .map(|rect| onto_the_screen(*rect, turn, 1920, 1080))
                .collect();
            assert!(!shown.is_empty());
            assert_ne!(shown, seen);
            assert_eq!(whole(4321, Some(3), 1920, 1080, turn), shown);
            assert!(inside(&shown, 1920, 1080));
        }
        assert_ne!(
            whole(4321, Some(3), 1920, 1080, Turn::Right),
            whole(4321, Some(3), 1920, 1080, Turn::Left)
        );
    }

    #[test]
    fn a_turned_picture_fills_the_same_room_and_stays_on_the_screen() {
        for (width, height) in [
            (1920, 1080),
            (1024, 768),
            (3840, 2160),
            (720, 1280),
            (64, 48),
        ] {
            for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
                let (wide, high) = as_seen(turn, width, height);
                let seen: Vec<Rect> = fitted_counter(987_654, wide, high)
                    .into_iter()
                    .chain(fitted_place(12, wide, high))
                    .chain([(0, 0, wide, high), (wide - 1, high - 1, 1, 1)])
                    .collect();
                let shown: Vec<Rect> = seen
                    .iter()
                    .map(|rect| onto_the_screen(*rect, turn, width, height))
                    .collect();
                assert!(inside(&shown, width, height), "{turn:?} {width}x{height}");
                for (seen, shown) in seen.iter().zip(&shown) {
                    assert!(shown.2 > 0 && shown.3 > 0);
                    assert_eq!(seen.2 * seen.3, shown.2 * shown.3);
                }
                assert_eq!(shown[shown.len() - 2], (0, 0, width, height));
                let mut distinct = shown.clone();
                distinct.sort_unstable();
                distinct.dedup();
                assert_eq!(distinct.len(), shown.len());
            }
        }
    }

    fn copy(width: u32, height: u32) -> Option<Size> {
        Some(Size { width, height })
    }

    #[test]
    fn a_screen_that_copies_nothing_draws_on_all_of_itself() {
        assert_eq!(within(Turn::Upright, 1920, 1080, None), (0, 0, 1920, 1080));
        assert_eq!(within(Turn::Left, 1920, 1080, None), (0, 0, 1080, 1920));
        for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
            let all = within(turn, 1920, 1080, None);
            assert_eq!(ground(all, turn, 1920, 1080), None);
        }
    }

    #[test]
    fn a_copied_picture_of_the_screens_shape_leaves_no_bar() {
        for picture in [copy(1920, 1080), copy(1280, 720), copy(3840, 2160)] {
            let all = within(Turn::Upright, 1920, 1080, picture);
            assert_eq!(all, (0, 0, 1920, 1080));
            assert_eq!(ground(all, Turn::Upright, 1920, 1080), None);
        }
        let all = within(Turn::Right, 1920, 1080, copy(1080, 1920));
        assert_eq!(all, (0, 0, 1080, 1920));
        assert_eq!(ground(all, Turn::Right, 1920, 1080), None);
    }

    #[test]
    fn a_copied_picture_of_another_shape_sits_in_the_middle_between_two_bars() {
        let fitted = within(Turn::Upright, 1920, 1080, copy(1920, 1200));
        assert_eq!(fitted, (96, 0, 1728, 1080));
        assert_eq!(
            ground(fitted, Turn::Upright, 1920, 1080),
            Some((96, 0, 1728, 1080))
        );
        let fitted = within(Turn::Upright, 1920, 1200, copy(1920, 1080));
        assert_eq!(fitted, (0, 60, 1920, 1080));
    }

    #[test]
    fn a_turned_mirror_fits_the_picture_to_how_it_is_seen_and_lays_it_onto_the_screen() {
        let fitted = within(Turn::Right, 1024, 768, copy(1024, 768));
        assert_eq!(fitted, (0, 224, 768, 576));
        assert_eq!(
            ground(fitted, Turn::Right, 1024, 768),
            Some((224, 0, 576, 768))
        );
        assert_eq!(
            ground(fitted, Turn::Left, 1024, 768),
            Some((224, 0, 576, 768))
        );
        let fitted = within(Turn::UpsideDown, 1920, 1080, copy(1280, 1024));
        assert_eq!(fitted, (285, 0, 1350, 1080));
        assert_eq!(
            ground(fitted, Turn::UpsideDown, 1920, 1080),
            Some((285, 0, 1350, 1080))
        );
    }

    #[test]
    fn a_copy_of_nothing_or_onto_nothing_is_drawn_like_an_ordinary_picture() {
        assert_eq!(
            within(Turn::Upright, 1920, 1080, copy(0, 1080)),
            (0, 0, 1920, 1080)
        );
        assert_eq!(
            within(Turn::Upright, 1920, 1080, copy(1920, 0)),
            (0, 0, 1920, 1080)
        );
        assert_eq!(within(Turn::Upright, 0, 0, copy(1920, 1080)), (0, 0, 0, 0));
        assert_eq!(
            within(Turn::Upright, -5, 1080, copy(1920, 1080)),
            (0, 0, -5, 1080)
        );
    }

    #[test]
    fn the_picture_of_a_copy_is_the_picture_of_a_screen_of_the_fitted_size_moved_past_the_bar() {
        let fitted = within(Turn::Upright, 1920, 1080, copy(1920, 1200));
        let copied: Vec<Rect> =
            picture(4321, Some(3), 1920, 1080, Turn::Upright, false, fitted).collect();
        let alone = whole(4321, Some(3), 1728, 1080, Turn::Upright);
        assert!(!alone.is_empty());
        let moved: Vec<Rect> = alone
            .iter()
            .map(|(x, y, w, h)| (x + 96, *y, *w, *h))
            .collect();
        assert_eq!(copied, moved);
        assert_ne!(copied, whole(4321, Some(3), 1920, 1080, Turn::Upright));
    }

    #[test]
    fn every_piece_of_a_copied_picture_stays_on_its_ground_whatever_the_turn() {
        for (width, height) in [(1920, 1080), (1024, 768), (720, 1280), (3840, 2160)] {
            for picture_size in [
                copy(1920, 1200),
                copy(1024, 768),
                copy(768, 1024),
                copy(64, 48),
            ] {
                for (turn, flipped) in TURNS
                    .into_iter()
                    .flat_map(|turn| [(turn, false), (turn, true)])
                {
                    let fitted = within(turn, width, height, picture_size);
                    let (left, top, wide, high) =
                        ground(fitted, turn, width, height).unwrap_or((0, 0, width, height));
                    assert!(left >= 0 && top >= 0);
                    assert!(left + wide <= width && top + high <= height);
                    let pieces: Vec<Rect> =
                        picture(987_654, Some(12), width, height, turn, flipped, fitted).collect();
                    assert!(!pieces.is_empty(), "{turn:?} {width}x{height}");
                    for (x, y, w, h) in pieces {
                        assert!(w > 0 && h > 0);
                        assert!(
                            x >= left && y >= top && x + w <= left + wide && y + h <= top + high,
                            "{turn:?} {flipped} {width}x{height} {picture_size:?}"
                        );
                    }
                }
            }
        }
    }

    const TURNS: [Turn; 4] = [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown];

    fn mirrored(pieces: &[Rect], left: i32, wide: i32) -> Vec<Rect> {
        pieces
            .iter()
            .map(|(x, y, w, h)| (2 * left + wide - x - w, *y, *w, *h))
            .collect()
    }

    #[test]
    fn a_flipped_picture_is_the_picture_seen_in_a_mirror_before_it_is_turned() {
        for turn in TURNS {
            let (wide, high) = as_seen(turn, 1920, 1080);
            let all = within(turn, 1920, 1080, None);
            let seen: Vec<Rect> =
                picture(4321, Some(3), wide, high, Turn::Upright, false, all).collect();
            let shown: Vec<Rect> = mirrored(&seen, 0, wide)
                .into_iter()
                .map(|rect| onto_the_screen(rect, turn, 1920, 1080))
                .collect();
            let flipped: Vec<Rect> = picture(4321, Some(3), 1920, 1080, turn, true, all).collect();
            assert_eq!(flipped, shown, "{turn:?}");
            assert_ne!(
                flipped,
                picture(4321, Some(3), 1920, 1080, turn, false, all).collect::<Vec<_>>()
            );
            assert!(inside(&flipped, 1920, 1080));
        }
    }

    #[test]
    fn a_flipped_copy_is_mirrored_inside_its_own_ground_and_leaves_the_bars_where_they_were() {
        let fitted = within(Turn::Upright, 1920, 1080, copy(1920, 1200));
        assert_eq!(fitted, (96, 0, 1728, 1080));
        let plain: Vec<Rect> =
            picture(4321, Some(3), 1920, 1080, Turn::Upright, false, fitted).collect();
        let flipped: Vec<Rect> =
            picture(4321, Some(3), 1920, 1080, Turn::Upright, true, fitted).collect();
        assert_eq!(flipped, mirrored(&plain, 96, 1728));
    }
}

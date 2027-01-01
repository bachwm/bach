use bach_kit::window::picture::Picture;
use bach_theme::Colour;
use tiny_skia::Pixmap;

const LONG: u32 = 640;
const REACH: usize = 18;
const SEEN: f32 = 0.36;

type Row = Vec<[f32; 3]>;

pub fn veiled(screen: &Picture, ground: Colour) -> Option<Pixmap> {
    let (width, height) = screen.size();
    let side = |side: u32| (side.saturating_mul(LONG) / width.max(height).max(1)).max(1);
    let mut small = screen.shrunk((side(width), side(height)))?;
    let across = small.width() as usize;
    let mut rows: Vec<Row> = small
        .data()
        .as_chunks::<4>()
        .0
        .chunks(across)
        .map(|row| {
            let dots = row.iter();
            dots.map(|&[red, green, blue, _]| [red, green, blue].map(f32::from))
                .collect()
        })
        .collect();
    for _ in 0..2 {
        for _ in 0..3 {
            rows = rows.iter().map(|row| smeared(row)).collect();
        }
        rows = turned(&rows);
    }
    let dots = small.data_mut().as_chunks_mut::<4>().0.iter_mut();
    for (dot, blurred) in dots.zip(rows.iter().flatten()) {
        for ((part, blurred), ground) in dot.iter_mut().zip(blurred).zip(ground) {
            *part = (blurred * SEEN + f32::from(ground) * (1.0 - SEEN)).round() as u8;
        }
    }
    Some(small)
}

fn smeared(row: &[[f32; 3]]) -> Row {
    let last = row.len().saturating_sub(1);
    let at = |place: usize| row.get(place.min(last)).copied().unwrap_or_default();
    let wide = (2 * REACH + 1) as f32;
    let mut sum = [0.0; 3];
    for near in 0..=2 * REACH {
        let dot = at(near.saturating_sub(REACH));
        sum.iter_mut().zip(dot).for_each(|(sum, part)| *sum += part);
    }
    let mean = |place: usize| {
        let here = sum.map(|part| part / wide);
        let (comes, goes) = (at(place + REACH + 1), at(place.saturating_sub(REACH)));
        for ((sum, comes), goes) in sum.iter_mut().zip(comes).zip(goes) {
            *sum += comes - goes;
        }
        here
    };
    (0..row.len()).map(mean).collect()
}

fn turned(rows: &[Row]) -> Vec<Row> {
    let across = rows.first().map_or(0, Vec::len);
    let column = |x: usize| rows.iter().filter_map(|row| row.get(x).copied()).collect();
    (0..across).map(column).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_text_cannot_be_read_through_the_veil() {
        let (width, height) = (800, 400);
        let dots = (0..height).flat_map(|y| (0..width).map(move |_| y / 8 % 2 == 0));
        let dots = dots.flat_map(|lit| [if lit { 255 } else { 0 }; 4]);
        let screen = Picture::new(width, height, dots.collect()).unwrap();
        let veiled = veiled(&screen, [10, 10, 10]).unwrap();
        assert_eq!((veiled.width(), veiled.height()), (640, 320));
        let dots = veiled.data().as_chunks::<4>().0.iter();
        let middle = dots.skip(640 * 60).take(640 * 200).map(|dot| dot[0]);
        let least = middle.clone().min().unwrap();
        assert!(middle.max().unwrap() - least < 12);
        assert!((45..60).contains(&least), "{least}");
    }
}

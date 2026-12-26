use std::collections::BTreeMap;

use super::{LEVELS, Run};

const ABOVE: f64 = 7.6;
const BELOW: f64 = 2.6;
const THICK: f64 = 0.95;
const BESIDE: f64 = 1.75;
const BLANK: f64 = 3.6;

#[derive(Clone, Copy)]
enum Stroke {
    Line([f64; 4]),
    Arc([f64; 5]),
}

use Stroke::{Arc, Line};

const BOWL: [Stroke; 4] = [
    Arc([2.1, 2.9, 2.1, 0.0, 180.0]),
    Arc([2.1, 2.1, 2.1, 180.0, 360.0]),
    Line([0.0, 2.1, 0.0, 2.9]),
    Line([4.2, 2.1, 4.2, 2.9]),
];

fn strokes(letter: char) -> (f64, Vec<Stroke>) {
    let with_a_bowl = |more: &[Stroke]| (4.2, [&BOWL, more].concat());
    let arch = [Arc([2.0, 3.0, 2.0, 0.0, 180.0]), Line([4.0, 0.0, 4.0, 3.0])];
    match letter {
        'a' => with_a_bowl(&[Line([4.2, 0.0, 4.2, 5.0])]),
        'b' => with_a_bowl(&[Line([0.0, 0.0, 0.0, 7.4])]),
        'c' => (
            3.8,
            vec![
                Arc([2.1, 2.9, 2.1, 38.0, 180.0]),
                Arc([2.1, 2.1, 2.1, 180.0, 322.0]),
                Line([0.0, 2.1, 0.0, 2.9]),
            ],
        ),
        'd' => with_a_bowl(&[Line([4.2, 0.0, 4.2, 7.4])]),
        'e' => (
            4.2,
            vec![
                Arc([2.1, 2.9, 2.1, 0.0, 180.0]),
                Arc([2.1, 2.1, 2.1, 180.0, 318.0]),
                Line([0.0, 2.1, 0.0, 2.9]),
                Line([4.2, 2.55, 4.2, 2.9]),
                Line([0.0, 2.55, 4.2, 2.55]),
            ],
        ),
        'g' => with_a_bowl(&[
            Line([4.2, -0.4, 4.2, 5.0]),
            Arc([2.3, -0.4, 1.9, 215.0, 360.0]),
        ]),
        'h' => (4.0, [&[Line([0.0, 0.0, 0.0, 7.4])], &arch[..]].concat()),
        'i' => (
            0.0,
            vec![Line([0.0, 0.0, 0.0, 5.0]), Line([0.0, 7.0, 0.0, 7.05])],
        ),
        'k' => (
            3.6,
            vec![
                Line([0.0, 0.0, 0.0, 7.4]),
                Line([3.4, 5.0, 0.0, 1.9]),
                Line([1.35, 3.1, 3.6, 0.0]),
            ],
        ),
        'l' => (0.0, vec![Line([0.0, 0.0, 0.0, 7.4])]),
        'm' => (
            6.8,
            vec![
                Line([0.0, 0.0, 0.0, 5.0]),
                Arc([1.7, 3.3, 1.7, 0.0, 180.0]),
                Line([3.4, 0.0, 3.4, 3.3]),
                Arc([5.1, 3.3, 1.7, 0.0, 180.0]),
                Line([6.8, 0.0, 6.8, 3.3]),
            ],
        ),
        'n' => (4.0, [&[Line([0.0, 0.0, 0.0, 5.0])], &arch[..]].concat()),
        'o' => with_a_bowl(&[]),
        'p' => with_a_bowl(&[Line([0.0, -2.2, 0.0, 5.0])]),
        'r' => (
            2.7,
            vec![
                Line([0.0, 0.0, 0.0, 5.0]),
                Arc([2.0, 3.0, 2.0, 62.0, 180.0]),
            ],
        ),
        's' => (
            3.4,
            vec![
                Arc([1.25, 3.75, 1.25, 90.0, 270.0]),
                Line([1.25, 5.0, 2.1, 5.0]),
                Arc([2.1, 3.75, 1.25, 35.0, 90.0]),
                Line([1.25, 2.5, 2.15, 2.5]),
                Arc([2.15, 1.25, 1.25, 270.0, 450.0]),
                Line([2.15, 0.0, 1.2, 0.0]),
                Arc([1.2, 1.25, 1.25, 215.0, 270.0]),
            ],
        ),
        't' => (
            2.7,
            vec![
                Line([0.9, 1.4, 0.9, 6.9]),
                Arc([2.3, 1.4, 1.4, 180.0, 275.0]),
                Line([0.0, 5.0, 2.6, 5.0]),
            ],
        ),
        'u' => (
            4.0,
            vec![
                Line([0.0, 2.0, 0.0, 5.0]),
                Arc([2.0, 2.0, 2.0, 180.0, 360.0]),
                Line([4.0, 0.0, 4.0, 5.0]),
            ],
        ),
        'v' => (
            3.9,
            vec![Line([0.0, 5.0, 1.95, 0.0]), Line([1.95, 0.0, 3.9, 5.0])],
        ),
        'w' => (
            6.0,
            vec![
                Line([0.0, 5.0, 1.5, 0.0]),
                Line([1.5, 0.0, 3.0, 5.0]),
                Line([3.0, 5.0, 4.5, 0.0]),
                Line([4.5, 0.0, 6.0, 5.0]),
            ],
        ),
        'y' => (
            4.0,
            vec![Line([0.0, 5.0, 2.05, 0.1]), Line([4.0, 5.0, 1.0, -2.2])],
        ),
        'L' => (
            3.7,
            vec![Line([0.0, 0.0, 0.0, 7.0]), Line([0.0, 0.0, 3.7, 0.0])],
        ),
        'N' => (
            4.8,
            vec![
                Line([0.0, 0.0, 0.0, 7.0]),
                Line([0.0, 7.0, 4.8, 0.0]),
                Line([4.8, 0.0, 4.8, 7.0]),
            ],
        ),
        'A' => (
            5.0,
            vec![
                Line([0.0, 0.0, 2.5, 7.0]),
                Line([2.5, 7.0, 5.0, 0.0]),
                Line([0.8, 2.3, 4.2, 2.3]),
            ],
        ),
        'C' => (
            5.0,
            vec![
                Arc([2.8, 4.2, 2.8, 38.0, 180.0]),
                Arc([2.8, 2.8, 2.8, 180.0, 322.0]),
                Line([0.0, 2.8, 0.0, 4.2]),
            ],
        ),
        'F' => (
            3.8,
            vec![
                Line([0.0, 0.0, 0.0, 7.0]),
                Line([0.0, 7.0, 3.8, 7.0]),
                Line([0.0, 3.7, 3.3, 3.7]),
            ],
        ),
        '3' => (
            3.9,
            vec![
                Arc([1.9, 5.25, 1.75, 270.0, 510.0]),
                Arc([1.95, 1.95, 1.95, 210.0, 450.0]),
                Line([1.4, 3.7, 1.95, 3.7]),
            ],
        ),
        '4' => (
            4.4,
            vec![
                Line([3.2, 0.0, 3.2, 7.0]),
                Line([3.2, 7.0, 0.0, 2.1]),
                Line([0.0, 2.1, 4.4, 2.1]),
            ],
        ),
        '+' => (
            4.2,
            vec![Line([0.0, 3.3, 4.2, 3.3]), Line([2.1, 1.2, 2.1, 5.4])],
        ),
        '(' => (1.5, vec![Arc([6.4, 3.0, 6.4, 140.0, 220.0])]),
        ')' => (1.5, vec![Arc([-4.9, 3.0, 6.4, -40.0, 40.0])]),
        '.' => (0.0, vec![Line([0.0, 0.0, 0.0, 0.05])]),
        ':' => (
            0.0,
            vec![Line([0.0, 0.3, 0.0, 0.35]), Line([0.0, 4.2, 0.0, 4.25])],
        ),
        _ => (BLANK - BESIDE, Vec::new()),
    }
}

fn away(stroke: Stroke, x: f64, y: f64) -> f64 {
    match stroke {
        Line([from_x, from_y, to_x, to_y]) => {
            let (along, up) = (to_x - from_x, to_y - from_y);
            let long = along * along + up * up;
            let share = if long > 0.0 {
                (((x - from_x) * along + (y - from_y) * up) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (x - from_x - share * along).hypot(y - from_y - share * up)
        }
        Arc([middle_x, middle_y, radius, from, to]) => {
            let (across, up) = (x - middle_x, y - middle_y);
            let turned = (up.atan2(across).to_degrees() - from).rem_euclid(360.0);
            if turned <= to - from {
                return (across.hypot(up) - radius).abs();
            }
            let end = |at: f64| {
                let (sine, cosine) = at.to_radians().sin_cos();
                (across - radius * cosine).hypot(up - radius * sine)
            };
            end(from).min(end(to))
        }
    }
}

pub fn wide(line: &str) -> f64 {
    let letters = line.chars().map(|letter| strokes(letter).0 + BESIDE);
    letters.sum::<f64>() - BESIDE + THICK
}

pub fn high() -> f64 {
    ABOVE + BELOW
}

pub fn written(line: &str, (left, top): (i32, i32), scale: f64, brightest: u8) -> Vec<Run> {
    let mut drawn: BTreeMap<char, Vec<Run>> = BTreeMap::new();
    let mut runs = Vec::new();
    let mut pen = 0.0;
    for letter in line.chars() {
        let shape = drawn
            .entry(letter)
            .or_insert_with(|| shape(letter, scale, brightest));
        let from = left + (pen * scale).round() as i32;
        runs.extend(
            shape
                .iter()
                .map(|((x, y, w, h), level)| ((from + x, top + y, *w, *h), *level)),
        );
        pen += strokes(letter).0 + BESIDE;
    }
    runs
}

fn shape(letter: char, scale: f64, brightest: u8) -> Vec<Run> {
    let (across, strokes) = strokes(letter);
    let columns = ((across + THICK) * scale).ceil() as i32 + 1;
    let rows = (high() * scale).ceil() as i32;
    let half = (THICK * scale / 2.0).max(0.6);
    let mut runs: Vec<Run> = Vec::new();
    if strokes.is_empty() {
        return runs;
    }
    for row in 0..rows {
        for column in 0..columns {
            let x = (f64::from(column) + 0.5) / scale - THICK / 2.0;
            let y = ABOVE - (f64::from(row) + 0.5) / scale;
            let near = strokes
                .iter()
                .map(|stroke| away(*stroke, x, y))
                .fold(f64::MAX, f64::min);
            let covered = (half - near * scale + 0.5).clamp(0.0, 1.0);
            let level = (covered * f64::from(brightest.min(LEVELS))).round() as u8;
            if level == 0 {
                continue;
            }
            match runs.last_mut() {
                Some(((from, at, wide, _), same))
                    if *at == row && *same == level && *from + *wide == column =>
                {
                    *wide += 1;
                }
                _ => runs.push(((column, row, 1, 1), level)),
            }
        }
    }
    stacked(runs)
}

fn stacked(rows: Vec<Run>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for ((x, y, wide, high), level) in rows {
        let above = runs
            .iter_mut()
            .rev()
            .find(|((left, top, across, tall), same)| {
                (*left, *across, *same, *top + *tall) == (x, wide, level, y)
            });
        match above {
            Some(((_, _, _, tall), _)) => *tall += high,
            None => runs.push(((x, y, wide, high), level)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::super::Help;
    use super::super::tests::EVERY_HELP;
    use super::*;

    fn letters() -> Vec<char> {
        let lines = EVERY_HELP.map(Help::lines);
        let mut letters: Vec<char> = lines
            .iter()
            .flatten()
            .flat_map(|(line, _)| line.chars())
            .filter(|letter| *letter != ' ')
            .collect();
        letters.sort_unstable();
        letters.dedup();
        letters
    }

    #[test]
    fn every_letter_of_the_lines_has_a_shape_of_its_own() {
        let shapes: Vec<Vec<Run>> = letters()
            .into_iter()
            .map(|letter| {
                let shape = shape(letter, 3.0, LEVELS);
                assert!(!shape.is_empty(), "{letter:?} is not drawn");
                shape
            })
            .collect();
        for (at, shape) in shapes.iter().enumerate() {
            assert!(!shapes[..at].contains(shape), "{:?}", letters()[at]);
        }
        assert!(shape(' ', 3.0, LEVELS).is_empty());
    }

    #[test]
    fn a_letter_keeps_to_its_own_place_and_height() {
        for scale in [1.6, 1.93, 3.86, 7.7] {
            for letter in letters() {
                let across = ((strokes(letter).0 + THICK) * scale).ceil() as i32 + 1;
                let next = ((strokes(letter).0 + BESIDE) * scale).round() as i32;
                assert!(across <= next + 1, "{letter:?} at {scale}");
                for ((x, y, wide, tall), level) in shape(letter, scale, LEVELS) {
                    assert!(x >= 0 && y >= 0 && wide > 0 && tall > 0);
                    assert!(x + wide <= across, "{letter:?} at {scale}");
                    assert!(f64::from(y + tall) <= (high() * scale).ceil());
                    assert!((1..=LEVELS).contains(&level));
                }
            }
        }
    }

    #[test]
    fn a_fainter_line_has_the_same_shape_and_is_never_brighter_than_asked() {
        let bright = shape('a', 3.0, LEVELS);
        let faint = shape('a', 3.0, 5);
        assert_eq!(bright.iter().map(|(_, level)| *level).max(), Some(LEVELS));
        assert_eq!(faint.iter().map(|(_, level)| *level).max(), Some(5));
    }
}

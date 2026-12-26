pub type Rgb = [u8; 3];

const QUARTERS: [char; 16] = [
    ' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛', '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█',
];
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    letter: char,
    ink: Rgb,
    paper: Rgb,
}

pub struct Canvas {
    columns: usize,
    rows: usize,
    dots: Vec<Rgb>,
    letters: Vec<Option<(char, Rgb)>>,
    shown: Vec<Cell>,
}

pub fn blend(from: Rgb, to: Rgb, part: f64) -> Rgb {
    let part = part.clamp(0.0, 1.0);
    let mut mixed = from;
    for (channel, to) in mixed.iter_mut().zip(to) {
        let value = f64::from(*channel) * (1.0 - part) + f64::from(to) * part;
        *channel = value.round() as u8;
    }
    mixed
}

fn apart(one: Rgb, other: Rgb) -> u32 {
    one.iter()
        .zip(other)
        .map(|(one, other)| {
            let gap = u32::from(one.abs_diff(other));
            gap.saturating_mul(gap)
        })
        .sum()
}

fn average(dots: impl Iterator<Item = Rgb>) -> Rgb {
    let (mut sum, mut count) = ([0_u32; 3], 0_u32);
    for dot in dots {
        for (sum, channel) in sum.iter_mut().zip(dot) {
            *sum = sum.saturating_add(u32::from(channel));
        }
        count = count.saturating_add(1);
    }
    sum.map(|sum| u8::try_from(sum.checked_div(count).unwrap_or(0)).unwrap_or(u8::MAX))
}

fn two_colours(dots: [Rgb; 4]) -> Cell {
    let mut ends = (dots[0], dots[0]);
    let mut widest = 0;
    for one in dots {
        for other in dots {
            let gap = apart(one, other);
            if gap > widest {
                widest = gap;
                ends = (one, other);
            }
        }
    }
    let (paper, ink) = ends;
    let is_ink = |dot: &Rgb| widest > 0 && apart(*dot, ink) < apart(*dot, paper);
    let mask = dots
        .iter()
        .zip([1_usize, 2, 4, 8])
        .filter(|(dot, _)| is_ink(dot))
        .fold(0, |mask, (_, bit)| mask | bit);
    let paper = average(dots.into_iter().filter(|dot| !is_ink(dot)));
    let ink = if mask == 0 {
        paper
    } else {
        average(dots.into_iter().filter(is_ink))
    };
    Cell {
        letter: QUARTERS.get(mask).copied().unwrap_or(' '),
        ink,
        paper,
    }
}

fn of_the_cube(colour: Rgb) -> u8 {
    let level = |channel: u8| {
        CUBE.iter()
            .zip(0_u8..)
            .min_by_key(|(value, _)| value.abs_diff(channel))
            .map_or(0, |(_, level)| level)
    };
    let [red, green, blue] = colour.map(level);
    16 + 36 * red + 6 * green + blue
}

fn dye(out: &mut String, ground: u8, colour: Rgb, all_colours: bool) {
    let [red, green, blue] = colour;
    out.push_str(&if all_colours {
        format!("\u{1b}[{ground};2;{red};{green};{blue}m")
    } else {
        format!("\u{1b}[{ground};5;{}m", of_the_cube(colour))
    });
}

impl Canvas {
    pub fn new(columns: usize, rows: usize) -> Canvas {
        let cells = columns.saturating_mul(rows);
        Canvas {
            columns,
            rows,
            dots: vec![[0; 3]; cells.saturating_mul(4)],
            letters: vec![None; cells],
            shown: Vec::new(),
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.columns, self.rows)
    }

    pub fn width(&self) -> usize {
        self.columns.saturating_mul(2)
    }

    pub fn height(&self) -> usize {
        self.rows.saturating_mul(2)
    }

    pub fn clear(&mut self) {
        self.letters.fill(None);
    }

    pub fn dot(&self, x: usize, y: usize) -> Rgb {
        self.index(x, y)
            .and_then(|at| self.dots.get(at))
            .copied()
            .unwrap_or_default()
    }

    fn index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width() && y < self.height())
            .then(|| y.saturating_mul(self.width()).saturating_add(x))
    }

    pub fn paint(&mut self, x: i64, y: i64, colour: Rgb, part: f64) {
        let at = usize::try_from(x)
            .ok()
            .zip(usize::try_from(y).ok())
            .and_then(|(x, y)| self.index(x, y));
        if let Some(dot) = at.and_then(|at| self.dots.get_mut(at)) {
            *dot = if part >= 1.0 {
                colour
            } else {
                blend(*dot, colour, part)
            };
        }
    }

    pub fn write(&mut self, row: usize, text: &str, colour: Rgb) {
        let length = text.chars().count();
        let column = self.columns.saturating_sub(length) / 2;
        if row >= self.rows {
            return;
        }
        let from = row.saturating_mul(self.columns).saturating_add(column);
        let room = self.columns.saturating_sub(column);
        for (slot, letter) in self
            .letters
            .iter_mut()
            .skip(from)
            .zip(text.chars().take(room))
        {
            *slot = Some((letter, colour));
        }
    }

    fn cell(&self, column: usize, row: usize) -> Cell {
        let (x, y) = (column.saturating_mul(2), row.saturating_mul(2));
        let (right, below) = (x.saturating_add(1), y.saturating_add(1));
        let dots = [
            self.dot(x, y),
            self.dot(right, y),
            self.dot(x, below),
            self.dot(right, below),
        ];
        let at = row.saturating_mul(self.columns).saturating_add(column);
        match self.letters.get(at).copied().flatten() {
            Some((letter, ink)) => Cell {
                letter,
                ink,
                paper: average(dots.into_iter()),
            },
            None => two_colours(dots),
        }
    }

    pub fn changes(&mut self, all_colours: bool) -> String {
        let mut now = Vec::with_capacity(self.letters.len());
        for row in 0..self.rows {
            for column in 0..self.columns {
                now.push(self.cell(column, row));
            }
        }
        let mut out = String::new();
        let mut pen: Option<(usize, usize)> = None;
        let mut ink = None;
        let mut paper = None;
        for (at, cell) in now.iter().enumerate() {
            if self.shown.get(at) == Some(cell) {
                continue;
            }
            let row = at.checked_div(self.columns).unwrap_or(0);
            let column = at.checked_rem(self.columns).unwrap_or(0);
            if pen != Some((row, column)) {
                let (row, column) = (row.saturating_add(1), column.saturating_add(1));
                out.push_str(&format!("\u{1b}[{row};{column}H"));
            }
            if paper != Some(cell.paper) {
                dye(&mut out, 48, cell.paper, all_colours);
                paper = Some(cell.paper);
            }
            if cell.letter != ' ' && ink != Some(cell.ink) {
                dye(&mut out, 38, cell.ink, all_colours);
                ink = Some(cell.ink);
            }
            out.push(cell.letter);
            pen = Some((row, column.saturating_add(1)));
        }
        self.shown = now;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [200, 0, 0];
    const SAND: Rgb = [200, 180, 120];

    #[test]
    fn a_cell_shows_its_four_dots_with_two_colours() {
        let cell = two_colours([RED, SAND, SAND, RED]);
        let drawn: Vec<Rgb> = [1, 2, 4, 8]
            .iter()
            .map(|bit| {
                let mask = QUARTERS.iter().position(|c| *c == cell.letter).unwrap();
                if mask & bit == 0 {
                    cell.paper
                } else {
                    cell.ink
                }
            })
            .collect();
        assert_eq!(drawn, [RED, SAND, SAND, RED]);
        let plain = two_colours([SAND; 4]);
        assert_eq!((plain.letter, plain.paper), (' ', SAND));
    }

    #[test]
    fn only_what_changed_is_sent() {
        let mut canvas = Canvas::new(4, 2);
        assert!(!canvas.changes(true).is_empty());
        assert_eq!(canvas.changes(true), "");
        canvas.paint(4, 2, RED, 1.0);
        let sent = canvas.changes(true);
        assert!(sent.starts_with("\u{1b}[2;3H"), "{sent:?}");
        assert_eq!(sent.matches('H').count(), 1);
        canvas.paint(-1, 0, RED, 1.0);
        canvas.paint(8, 0, RED, 1.0);
        canvas.paint(0, 4, RED, 1.0);
        assert_eq!(canvas.changes(true), "");
    }

    #[test]
    fn text_longer_than_the_screen_stays_on_its_row() {
        let mut canvas = Canvas::new(4, 2);
        canvas.write(0, "longer", RED);
        canvas.write(5, "below", RED);
        assert!(canvas.letters.iter().skip(4).all(Option::is_none));
        assert!(canvas.letters.iter().take(4).all(Option::is_some));
    }

    #[test]
    fn terminals_with_256_colours_get_the_nearest_one() {
        assert_eq!(of_the_cube([0, 0, 0]), 16);
        assert_eq!(of_the_cube([255, 255, 255]), 231);
        assert_eq!(of_the_cube([250, 100, 0]), 202);
    }
}

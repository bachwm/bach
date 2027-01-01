use std::iter;

use bach_config::theme::{BUILT_IN, Colours, contrast};
use bach_kit::look::{DARK, WHITE};
use bach_kit::window::Dots;

const MOST: usize = 640;
const BLUR: f32 = 0.018;
const DIMMED: f32 = 0.78;
const VIVID: f32 = 1.15;
const BRIGHT: f32 = 0.16;
const BENDS: f32 = 0.12;
const BRIGHTEST: f32 = 0.18;
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
const GAMMA: f32 = 2.2;
const ONE: i64 = 1 << 14;
const SAVED: &[u8] = b"bach-lock background 2\n";

const SHARED: (usize, usize) = (256, 160);
pub const SHARED_BYTES: usize = (SHARED.0 * SHARED.1 + 3) * 3;
const LIT: f32 = 0.21;
const SEEN: f64 = 3.0;

pub type Colour = [u16; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tones {
    pub edge: [[u8; 3]; 2],
    pub glow: [u8; 3],
}

impl Tones {
    pub const BUILT_IN: Self = Self::of(&BUILT_IN.dark);

    pub const fn of(colours: &Colours) -> Self {
        Self {
            edge: [colours.accent, colours.accent_end],
            glow: colours.glow,
        }
    }

    pub(super) fn caret(&self) -> [u8; 3] {
        let [accent, _] = self.edge;
        let is_seen = contrast(accent, DARK) >= SEEN;
        if is_seen { accent } else { WHITE }
    }

    fn bytes(&self) -> impl Iterator<Item = u8> {
        let [first, last] = self.edge;
        [first, last, self.glow].into_iter().flatten()
    }

    fn from_bytes([a, b, c, d, e, f, g, h, i]: [u8; 9]) -> Self {
        Self {
            edge: [[a, b, c], [d, e, f]],
            glow: [g, h, i],
        }
    }
}

pub struct Backdrop {
    width: usize,
    dots: Vec<Colour>,
    pub(super) tones: Tones,
}

pub(super) struct Shrinking {
    from: (usize, usize),
    to: (usize, usize),
    row: usize,
    sums: Vec<([u64; 3], u64)>,
}

impl Shrinking {
    pub fn new(width: usize, height: usize) -> Option<Self> {
        let longer = width.max(height);
        if width == 0 || height == 0 {
            return None;
        }
        let less = |side: usize| (side * MOST.min(longer) / longer).max(1);
        let to = (less(width), less(height));
        Some(Self {
            from: (width, height),
            to,
            row: 0,
            sums: vec![([0; 3], 0); to.0 * to.1],
        })
    }

    pub fn takes(&mut self, dots: impl Iterator<Item = [u8; 3]>) {
        let (width, height) = self.to;
        let y = self.row * height / self.from.1;
        self.row += 1;
        let Some(sums) = self.sums.get_mut(y * width..(y + 1) * width) else {
            return;
        };
        for (x, dot) in dots.take(self.from.0).enumerate() {
            if let Some((sum, count)) = sums.get_mut(x * width / self.from.0) {
                for (sum, part) in iter::zip(sum, dot) {
                    *sum += u64::from(part);
                }
                *count += 1;
            }
        }
    }

    pub fn finished(self) -> Backdrop {
        let dots = self
            .sums
            .into_iter()
            .map(|(sum, count)| {
                sum.map(|sum| u16::try_from(sum * 257 / count.max(1)).unwrap_or(u16::MAX))
            })
            .collect();
        Backdrop {
            width: self.to.0,
            dots,
            tones: Tones::BUILT_IN,
        }
        .blurred()
        .coloured()
    }
}

impl Backdrop {
    pub fn plain(tones: Tones) -> Self {
        const WIDTH: usize = 64;
        const HEIGHT: usize = 36;
        const GROUND: [f32; 3] = [5.0, 7.0, 11.0];
        let [accent, _] = tones.edge;
        let lights = [
            ([0.16, 0.10], 0.62, accent),
            ([0.90, 0.95], 0.70, tones.glow),
        ];
        let dots = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .map(|(x, y)| {
                let x = (x as f32 + 0.5) / WIDTH as f32;
                let y = (y as f32 + 0.5) / HEIGHT as f32;
                let mut colour = GROUND;
                for ([left, top], reach, light) in lights {
                    let far = ((x - left).powi(2) + ((y - top) * 0.5625).powi(2)).sqrt();
                    let near = (1.0 - far / reach).max(0.0);
                    let strength = near * near * (3.0 - 2.0 * near);
                    for (part, light) in iter::zip(&mut colour, light) {
                        *part += f32::from(light) * LIT * strength;
                    }
                }
                colour.map(|part| coded(part / 255.0))
            })
            .collect();
        Self {
            width: WIDTH,
            dots,
            tones,
        }
    }

    pub fn in_tones(self, tones: Tones) -> Self {
        Self { tones, ..self }
    }

    pub fn saved(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(SAVED.len() + 9 + 4 + 6 * self.dots.len());
        bytes.extend_from_slice(SAVED);
        bytes.extend(self.tones.bytes());
        for side in [self.width, self.height()] {
            bytes.extend(u16::try_from(side).unwrap_or_default().to_le_bytes());
        }
        bytes.extend(
            self.dots
                .iter()
                .flatten()
                .flat_map(|part| part.to_le_bytes()),
        );
        bytes
    }

    pub fn from_saved(bytes: &[u8]) -> Option<Self> {
        let (tones, bytes) = bytes.strip_prefix(SAVED)?.split_first_chunk::<9>()?;
        let (parts, []) = bytes.as_chunks::<2>() else {
            return None;
        };
        let mut parts = parts.iter().map(|part| u16::from_le_bytes(*part));
        let sides = [parts.next()?, parts.next()?].map(usize::from);
        let [width, height] = sides;
        if !sides.iter().all(|side| (1..=MOST).contains(side)) || parts.len() != width * height * 3
        {
            return None;
        }
        let dots = iter::from_fn(|| Some([parts.next()?, parts.next()?, parts.next()?])).collect();
        Some(Self {
            width,
            dots,
            tones: Tones::from_bytes(*tones),
        })
    }

    pub fn from_shared(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != SHARED_BYTES {
            return None;
        }
        let (dots, tones) = bytes.split_last_chunk::<9>()?;
        let tones = Tones::from_bytes(*tones);
        if dots.iter().all(|part| *part == 0) {
            return Some(Self::plain(tones));
        }
        let (dots, []) = dots.as_chunks::<3>() else {
            return None;
        };
        let dots = dots.iter().map(|dot| dot.map(|part| u16::from(part) * 257));
        let shared = Self {
            width: SHARED.0,
            dots: dots.collect(),
            tones,
        };
        Some(shared.blurred().darkened())
    }

    pub fn shared(&self) -> Vec<u8> {
        let (from, to) = ((self.width, self.height()), SHARED);
        let whole = from.0 * to.1 <= from.1 * to.0;
        let (width, height) = match whole {
            true => (from.0, (from.0 * to.1 / to.0).max(1)),
            false => ((from.1 * to.0 / to.1).max(1), from.1),
        };
        let (left, top) = ((from.0 - width) / 2, (from.1 - height) / 2);
        let middle = |at: usize, side: usize, dots: usize| (2 * at + 1) * side / (2 * dots);
        let spots = (0..to.1).flat_map(|y| (0..to.0).map(move |x| (x, y)));
        spots
            .filter_map(|(x, y)| {
                let row = top + middle(y, height, to.1);
                self.dots.get(row * from.0 + left + middle(x, width, to.0))
            })
            .flatten()
            .map(|part| u8::try_from(part / 257).unwrap_or(u8::MAX))
            .chain(self.tones.bytes())
            .collect()
    }

    fn height(&self) -> usize {
        self.dots.len() / self.width.max(1)
    }

    fn blurred(self) -> Self {
        let wide = self.width.max(self.height()) as f32 * BLUR;
        let reach = (wide - 0.5).round().max(0.0) as usize;
        let mut now = self;
        for _ in 0..2 {
            for _ in 0..3 {
                now = now.smeared(reach);
            }
            now = now.turned();
        }
        now
    }

    fn smeared(self, reach: usize) -> Self {
        let share = 2 * reach as u32 + 1;
        let mut dots = Vec::with_capacity(self.dots.len());
        for row in self.dots.chunks_exact(self.width.max(1)) {
            let (Some(&first), Some(&last)) = (row.first(), row.last()) else {
                continue;
            };
            let before = iter::repeat_n(first, reach + 1).chain(row.iter().copied());
            let after = row.iter().copied().chain(iter::repeat(last)).skip(reach);
            let mut sum = first.map(|part| u32::from(part) * (reach as u32 + 1));
            for dot in row.iter().copied().chain(iter::repeat(last)).take(reach) {
                add(&mut sum, dot);
            }
            for (gone, new) in before.zip(after).take(row.len()) {
                add(&mut sum, new);
                for (sum, part) in iter::zip(&mut sum, gone) {
                    *sum -= u32::from(part);
                }
                dots.push(
                    sum.map(|sum| u16::try_from((sum + share / 2) / share).unwrap_or(u16::MAX)),
                );
            }
        }
        Self {
            width: self.width,
            dots,
            tones: self.tones,
        }
    }

    fn turned(self) -> Self {
        let height = self.height();
        let dots = (0..self.width)
            .flat_map(|x| self.dots.iter().skip(x).step_by(self.width).copied())
            .collect();
        Self {
            width: height,
            dots,
            tones: self.tones,
        }
    }

    fn coloured(mut self) -> Self {
        for dot in &mut self.dots {
            let parts = dot.map(|part| f32::from(part) / 65535.0);
            let grey: f32 = iter::zip(parts, LUMA)
                .map(|(part, share)| part * share)
                .sum();
            *dot = parts.map(|part| coded((grey + (part - grey) * VIVID) * DIMMED));
        }
        self.darkened()
    }

    fn darkened(mut self) -> Self {
        let mut light: Vec<f32> = self.dots.iter().map(brightness).collect();
        light.sort_unstable_by(f32::total_cmp);
        let bright = light.get(light.len() * 49 / 50).copied().unwrap_or(0.0);
        let darker = (BRIGHT / bright.max(BRIGHT)).powf(1.0 / GAMMA);
        for dot in &mut self.dots {
            let now = brightness(dot) * darker.powf(GAMMA);
            let bent = if now > BENDS {
                let room = BRIGHTEST - BENDS;
                BENDS + room * (1.0 - ((BENDS - now) / room).exp())
            } else {
                now
            };
            let less = darker
                * (bent / now.max(f32::MIN_POSITIVE))
                    .powf(1.0 / GAMMA)
                    .min(1.0);
            *dot = dot.map(|part| coded(f32::from(part) / 65535.0 * less));
        }
        self
    }

    pub(super) fn spread(&self, size: (u32, u32), area: Dots) -> Vec<u8> {
        let (width, height) = (self.width, self.height());
        let across = i64::from(size.0) * height as i64 > i64::from(size.1) * width as i64;
        let (small, large) = if across {
            (width as i64, i64::from(size.0))
        } else {
            (height as i64, i64::from(size.1))
        };
        let place = |at: u32, screen: u32, side: usize| {
            let from_middle = 2 * i64::from(at) + 1 - i64::from(screen);
            let at = from_middle * small * ONE / (2 * large.max(1)) + (side as i64 - 1) * ONE / 2;
            let at = at.clamp(0, (side as i64 - 1).max(0) * ONE);
            let first = usize::try_from(at / ONE).unwrap_or(0);
            let share = i32::try_from(at % ONE).unwrap_or(0);
            (first, (first + 1).min(side.saturating_sub(1)), share)
        };
        let columns: Vec<_> = (area.x..area.x + area.width)
            .map(|x| place(x, size.0, width))
            .collect();
        let mut out = Vec::with_capacity(area.width as usize * area.height as usize * 4);
        let mut line = vec![[0_i32; 3]; width];
        for y in area.y..area.y + area.height {
            let (above, below, share) = place(y, size.1, height);
            let row = |row: usize| self.dots.iter().skip(row * width);
            for ((into, above), below) in line.iter_mut().zip(row(above)).zip(row(below)) {
                *into = between(above.map(i32::from), below.map(i32::from), share);
            }
            let grain = GRAIN.get(y as usize % 8).copied().unwrap_or_default();
            for (&(left, right, share), x) in columns.iter().zip(area.x..) {
                let (Some(&left), Some(&right)) = (line.get(left), line.get(right)) else {
                    continue;
                };
                let grain = grain.get(x as usize % 8).copied().unwrap_or(0) * 4 + 2;
                let [red, green, blue] = between(left, right, share)
                    .map(|part| u8::try_from((part - (part >> 8) + grain) >> 8).unwrap_or(u8::MAX));
                out.extend_from_slice(&[blue, green, red, u8::MAX]);
            }
        }
        out
    }
}

const GRAIN: [[i32; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

fn between(one: [i32; 3], other: [i32; 3], share: i32) -> [i32; 3] {
    let [a, b, c] = one;
    let [x, y, z] = other;
    let part = |one: i32, other: i32| one + (((other - one) * share) >> 14);
    [part(a, x), part(b, y), part(c, z)]
}

fn add(sum: &mut [u32; 3], dot: Colour) {
    for (sum, part) in iter::zip(sum, dot) {
        *sum += u32::from(part);
    }
}

fn coded(part: f32) -> u16 {
    (part.clamp(0.0, 1.0) * 65535.0).round() as u16
}

fn brightness(dot: &Colour) -> f32 {
    iter::zip(dot, LUMA)
        .map(|(&part, share)| (f32::from(part) / 65535.0).powf(GAMMA) * share)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(width: usize, height: usize, dot: impl Fn(usize, usize) -> [u8; 3]) -> Backdrop {
        let mut small = Shrinking::new(width, height).unwrap();
        for y in 0..height {
            small.takes((0..width).map(|x| dot(x, y)));
        }
        small.finished()
    }

    fn whole(size: (u32, u32)) -> Dots {
        Dots {
            x: 0,
            y: 0,
            width: size.0,
            height: size.1,
        }
    }

    fn contrast_of_white_text(backdrop: &Backdrop) -> f32 {
        let linear = |part: u16| {
            let part = f32::from(part) / 65535.0;
            if part <= 0.040_45 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        };
        let brightest = backdrop
            .dots
            .iter()
            .map(|dot| {
                iter::zip(dot, LUMA)
                    .map(|(&p, share)| linear(p) * share)
                    .sum()
            })
            .fold(0.0, f32::max);
        1.05 / (brightest + 0.05)
    }

    const ORANGE: Tones = Tones {
        edge: [[250, 140, 10], [240, 90, 20]],
        glow: [230, 100, 30],
    };

    #[test]
    fn the_caret_is_white_when_the_accent_is_too_dark_to_be_seen() {
        assert_eq!(ORANGE.caret(), [250, 140, 10]);
        for dark in [[0; 3], DARK, [0x20, 0x20, 0x60]] {
            let tones = Tones {
                edge: [dark; 2],
                ..ORANGE
            };
            assert_eq!(tones.caret(), WHITE);
        }
    }

    #[test]
    fn white_text_can_be_read_on_every_picture() {
        let white = made(1600, 900, |_, _| [255; 3]);
        let spot = made(1600, 900, |x, y| {
            let far = x.abs_diff(800).pow(2) + y.abs_diff(300).pow(2);
            if far < 90 * 90 { [255; 3] } else { [8, 10, 20] }
        });
        let stripes = made(1600, 900, |x, _| {
            if x / 400 % 2 == 0 {
                [255, 255, 0]
            } else {
                [0, 255, 255]
            }
        });
        let whitest = Tones {
            edge: [[255; 3]; 2],
            glow: [255; 3],
        };
        for backdrop in [
            Backdrop::plain(Tones::BUILT_IN),
            Backdrop::plain(whitest),
            white,
            spot,
            stripes,
        ] {
            let contrast = contrast_of_white_text(&backdrop);
            assert!(contrast >= 4.5, "{contrast}");
        }
    }

    #[test]
    fn a_dark_picture_keeps_its_colours_and_only_gets_a_little_darker() {
        let dark = made(320, 180, |_, _| [40, 60, 80]);
        let [red, green, blue] = dark.dots[0].map(|part| part / 257);
        assert!((25..32).contains(&red), "{red}");
        assert!((44..50).contains(&green), "{green}");
        assert!((62..70).contains(&blue), "{blue}");
        assert!(dark.dots.iter().all(|dot| *dot == dark.dots[0]));
    }

    #[test]
    fn a_picture_is_made_small_and_soft() {
        let half = made(4000, 1000, |x, _| if x < 2000 { [0; 3] } else { [100; 3] });
        assert_eq!((half.width, half.height()), (640, 160));
        let row: Vec<_> = half.dots[..640].iter().map(|dot| dot[0]).collect();
        assert!(row.is_sorted());
        assert_eq!(row[0], 0);
        let steps = row
            .iter()
            .filter(|part| (1..row[639]).contains(part))
            .count();
        assert!((40..80).contains(&steps), "{steps}");
        let tall = made(10, 5000, |_, _| [1; 3]);
        assert_eq!((tall.width, tall.height()), (1, 640));
        let dot = made(1, 1, |_, _| [90; 3]);
        assert_eq!(dot.spread((3, 2), whole((3, 2))).len(), 24);
        assert!(Shrinking::new(0, 10).is_none());
    }

    #[test]
    fn what_was_saved_comes_back_as_it_was_and_nothing_else_is_taken() {
        let backdrop = made(300, 200, |x, y| [x as u8, y as u8, 90]).in_tones(ORANGE);
        let saved = backdrop.saved();
        let back = Backdrop::from_saved(&saved).unwrap();
        assert_eq!(back.tones, ORANGE);
        assert_eq!((back.width, &back.dots), (backdrop.width, &backdrop.dots));
        let sided = |width: usize, height: usize| {
            let mut bytes = [SAVED, &[7; 9]].concat();
            bytes.extend((width as u16).to_le_bytes());
            bytes.extend((height as u16).to_le_bytes());
            bytes.resize(bytes.len() + width * height * 6, 9);
            bytes
        };
        assert!(Backdrop::from_saved(&sided(1, 1)).is_some());
        assert!(Backdrop::from_saved(&sided(MOST, 1)).is_some());
        for broken in [
            sided(0, 0),
            sided(0, 7),
            sided(MOST + 1, 1),
            [&saved[..], b"\0"].concat(),
            [&saved[..], b"\0\0"].concat(),
            saved[..saved.len() - 6].to_vec(),
            saved[..SAVED.len() + 8].to_vec(),
            saved[..SAVED.len() + 12].to_vec(),
            saved[1..].to_vec(),
            Vec::new(),
        ] {
            assert!(Backdrop::from_saved(&broken).is_none(), "{}", broken.len());
        }
    }

    #[test]
    fn what_the_login_gets_is_the_middle_of_the_same_picture() {
        let wide = made(3200, 1000, |x, _| match x / 800 {
            0 => [90, 0, 0],
            1 => [0, 90, 0],
            2 => [0, 0, 90],
            _ => [90, 90, 90],
        });
        let tall = made(1000, 3200, |_, y| match y / 1600 {
            0 => [0, 90, 0],
            _ => [0, 0, 90],
        });
        for (from, green, blue) in [(wide, (60, 80), (196, 80)), (tall, (128, 20), (128, 140))] {
            let shared = from.in_tones(ORANGE).shared();
            assert_eq!(shared.len(), SHARED_BYTES);
            let colours = [250, 140, 10, 240, 90, 20, 230, 100, 30];
            assert_eq!(shared[256 * 160 * 3..], colours);
            let back = Backdrop::from_shared(&shared).unwrap();
            assert_eq!(back.tones, ORANGE);
            let dot = |(x, y): (usize, usize)| back.dots[y * SHARED.0 + x].map(|part| part / 257);
            let [red, most, less] = dot(green);
            assert!(red < 6 && most > 50 && less < 6, "{:?}", dot(green));
            let [red, less, most] = dot(blue);
            assert!(red < 6 && most > 50 && less < 6, "{:?}", dot(blue));
        }
        let mut colours = Backdrop::plain(ORANGE).shared();
        colours[..256 * 160 * 3].fill(0);
        let without_dots = Backdrop::from_shared(&colours).unwrap();
        assert_eq!(without_dots.saved(), Backdrop::plain(ORANGE).saved());
        for (width, height) in [(1, 1), (10, 5000), (5000, 10)] {
            let small = made(width, height, |_, _| [40, 60, 80]);
            let back = Backdrop::from_shared(&small.shared()).unwrap();
            let now = back.dots[0].map(|part| i32::from(part / 257));
            let then = small.dots[0].map(|part| i32::from(part / 257));
            let near = now
                .iter()
                .zip(then)
                .all(|(now, then)| (now - then).abs() < 3);
            assert!(near, "{now:?} {then:?}");
        }
    }

    #[test]
    fn a_picture_with_missing_rows_or_dots_is_no_reason_to_fall() {
        let mut small = Shrinking::new(900, 600).unwrap();
        for row in 0..700 {
            small.takes((0..row * 2).map(|_| [200; 3]));
        }
        assert_eq!(small.finished().dots.len(), 640 * 426);
    }

    #[test]
    fn the_background_covers_every_screen_from_its_middle() {
        let sides = made(1600, 800, |x, _| {
            if x < 400 {
                [120, 0, 0]
            } else if x < 1200 {
                [0, 120, 0]
            } else {
                [0, 0, 120]
            }
        });
        let at = |size: (u32, u32), x: u32| {
            let area = Dots {
                x,
                y: size.1 / 2,
                width: 1,
                height: 1,
            };
            let dot = sides.spread(size, area);
            (0..3).max_by_key(|part| dot[*part]).unwrap()
        };
        let (blue, green, red) = (0, 1, 2);
        assert_eq!(at((2000, 1000), 10), red);
        assert_eq!(at((2000, 1000), 1000), green);
        assert_eq!(at((2000, 1000), 1990), blue);
        for x in [2, 400, 797] {
            assert_eq!(at((800, 800), x), green, "the sides are cut off");
        }
        for x in [20, 540, 1060] {
            assert_eq!(at((1080, 1920), x), green);
        }
    }

    #[test]
    fn a_soft_change_has_no_steps_wider_than_eight_dots() {
        let slow = made(1600, 900, |x, _| [u8::try_from(x / 80).unwrap(); 3]);
        let size = (3840, 2160);
        let area = Dots {
            x: 0,
            y: 1000,
            width: 3840,
            height: 8,
        };
        let dots = slow.spread(size, area);
        let column = |x: usize| -> u32 {
            (0..8)
                .flat_map(|y| (0..8).map(move |along| (y * 3840 + x + along) * 4))
                .map(|at| u32::from(dots[at]))
                .sum()
        };
        let means: Vec<u32> = (0..3840).step_by(8).map(column).collect();
        assert!(means.windows(2).all(|two| two[0].abs_diff(two[1]) <= 8));
        assert!(means[means.len() - 1] > means[0] + 700);
    }
}

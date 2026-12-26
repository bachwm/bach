use png::{BitDepth, ColorType, Decoder, Limits, Transformations};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, Options, Resolvers, Tree};

pub const SIDE: usize = 96;
const PNG: &[u8] = b"\x89PNG";
const LONGEST: u32 = 1024;
const MOST_BYTES: usize = 32 << 20;
const FAINT: u8 = 24;
const SOLID: u8 = 250;

#[derive(Clone, PartialEq, Eq)]
pub struct Shape(Vec<u8>);

impl std::fmt::Debug for Shape {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str("Shape")
    }
}

pub fn read(bytes: &[u8]) -> Result<Shape, &'static str> {
    let (shape, inner) = if bytes.starts_with(PNG) {
        picture(bytes)?
    } else {
        drawing(bytes)?
    };
    if shape.0.iter().all(|part| *part < FAINT) {
        return Err("nothing of it can be seen");
    }
    if inner.of(&shape).all(|part| part > SOLID) {
        return Err("it has no clear background");
    }
    Ok(shape)
}

struct Inner {
    left: usize,
    top: usize,
    wide: usize,
    high: usize,
}

impl Inner {
    fn fitting(width: f64, height: f64) -> Inner {
        let grows = SIDE as f64 / width.max(height);
        let long = |length: f64| ((length * grows).round() as usize).clamp(1, SIDE);
        let (wide, high) = (long(width), long(height));
        Inner {
            left: (SIDE - wide) / 2,
            top: (SIDE - high) / 2,
            wide,
            high,
        }
    }

    fn of(&self, shape: &Shape) -> impl Iterator<Item = u8> {
        let rows = shape.0.chunks_exact(SIDE).skip(self.top).take(self.high);
        let parts = rows.flat_map(|row| row.iter().skip(self.left).take(self.wide));
        parts.copied()
    }
}

fn drawing(bytes: &[u8]) -> Result<(Shape, Inner), &'static str> {
    let alone = Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = Tree::from_data(bytes, &Options::default(), &alone);
    let tree = tree.map_err(|_| "it is neither an SVG nor a PNG file")?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let inner = Inner::fitting(width.into(), height.into());
    let to = Transform::from_scale(inner.wide as f32 / width, inner.high as f32 / height)
        .post_translate(inner.left as f32, inner.top as f32);
    let mut pixels = Pixmap::new(SIDE as u32, SIDE as u32).ok_or("there is no room for it")?;
    resvg::render(&tree, to, &mut pixels.as_mut());
    let parts = pixels.pixels().iter().map(|pixel| pixel.alpha());
    Ok((Shape(parts.collect()), inner))
}

fn picture(bytes: &[u8]) -> Result<(Shape, Inner), &'static str> {
    const BROKEN: &str = "it is a broken PNG file";
    let mut decoder = Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(Limits { bytes: MOST_BYTES });
    decoder.set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|_| BROKEN)?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > LONGEST || height > LONGEST {
        return Err("it is larger than 1024 by 1024");
    }
    let mut pixels = vec![0; reader.output_buffer_size().ok_or(BROKEN)?];
    let frame = reader.next_frame(&mut pixels).map_err(|_| BROKEN)?;
    let each = match (frame.color_type, frame.bit_depth) {
        (ColorType::Rgba, BitDepth::Eight) => 4,
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => 2,
        _ => return Err("it has no clear background"),
    };
    let parts: Vec<u8> = pixels
        .chunks_exact(each)
        .filter_map(|pixel| pixel.last().copied())
        .collect();
    let (width, height) = (width as usize, height as usize);
    let inner = Inner::fitting(width as f64, height as f64);
    let fitted = sized((&parts, width, height), (inner.wide, inner.high));
    let mut shape = vec![0; SIDE * SIDE];
    let rows = shape.chunks_exact_mut(SIDE).skip(inner.top);
    for (row, from) in rows.zip(fitted.chunks_exact(inner.wide)) {
        for (to, from) in row.iter_mut().skip(inner.left).zip(from) {
            *to = *from;
        }
    }
    Ok((Shape(shape), inner))
}

fn sized((parts, width, height): (&[u8], usize, usize), (wide, high): (usize, usize)) -> Vec<u8> {
    let across = shares(width, wide);
    let down = shares(height, high);
    let lines: Vec<Vec<f32>> = parts
        .chunks_exact(width)
        .map(|row| across.iter().map(|share| gathers(share, row)).collect())
        .collect();
    let column = |x: usize| -> Vec<f32> {
        let column = lines.iter().map(|line| line.get(x).copied());
        column.map(Option::unwrap_or_default).collect()
    };
    let columns: Vec<Vec<f32>> = (0..wide).map(column).collect();
    let mut sized = Vec::with_capacity(wide * high);
    for share in &down {
        for column in &columns {
            sized.push(gathers(share, column).round().clamp(0.0, 255.0) as u8);
        }
    }
    sized
}

struct Share {
    first: usize,
    parts: Vec<f32>,
}

fn shares(from: usize, to: usize) -> Vec<Share> {
    let step = from as f32 / to as f32;
    let share = |index: usize| {
        let (start, end) = (index as f32 * step, (index + 1) as f32 * step);
        let first = start.floor() as usize;
        let last = (end.ceil() as usize).min(from).max(first + 1);
        let over = |part: usize| {
            let part = part as f32;
            (end.min(part + 1.0) - start.max(part)).max(0.0) / step
        };
        Share {
            first,
            parts: (first..last).map(over).collect(),
        }
    };
    (0..to).map(share).collect()
}

fn gathers<Part: Copy + Into<f32>>(share: &Share, line: &[Part]) -> f32 {
    let line = line.iter().skip(share.first);
    let parts = line.zip(&share.parts);
    parts.map(|(part, share)| (*part).into() * share).sum()
}

impl Shape {
    pub fn sized(&self, side: usize) -> Vec<u8> {
        sized((&self.0, SIDE, SIDE), (side, side))
    }
}

#[cfg(test)]
mod tests;

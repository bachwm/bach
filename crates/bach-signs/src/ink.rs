use tiny_skia::{
    BlendMode, Color, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point,
    Rect, Shader, Stroke, Transform,
};

use crate::shape::Shape as Mask;
use crate::sign::{Shape, Sign};

const PEN: f32 = 2.2;
const GRID: f64 = 24.0;

type Place = ((f64, f64), f64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Of([f32; 4]),
    CutOut,
}

pub fn draws(pixels: &mut Pixmap, sign: &Sign, place: Place, ink: Ink, to: Transform) {
    let ((x, y), size) = place;
    match sign {
        Sign::Kind(kind) => {
            let step = (size / GRID) as f32;
            let to = to.pre_translate(x as f32, y as f32).pre_scale(step, step);
            for shape in kind.shapes() {
                strokes(pixels, *shape, ink, to);
            }
        }
        Sign::Icon(icon) => stamped(pixels, &icon.shape, place, ink, to),
        Sign::Letters(_) => {}
    }
}

fn inked(ink: Ink) -> Option<Paint<'static>> {
    match ink {
        Ink::Of(shade) => Color::from_rgba(shade[0], shade[1], shade[2], shade[3])
            .map(Shader::SolidColor)
            .map(painted),
        Ink::CutOut => Some(Paint {
            blend_mode: BlendMode::DestinationOut,
            ..painted(Shader::SolidColor(Color::BLACK))
        }),
    }
}

fn painted(shader: Shader<'static>) -> Paint<'static> {
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

fn stamped(pixels: &mut Pixmap, shape: &Mask, ((x, y), size): Place, ink: Ink, to: Transform) {
    let mut corner = Point::from_xy(x as f32, y as f32);
    to.map_point(&mut corner);
    let side = (size as f32 * to.sx).round().max(1.0) as u32;
    let (shade, blend_mode) = match ink {
        Ink::Of(shade) => (shade, BlendMode::SourceOver),
        Ink::CutOut => ([0.0, 0.0, 0.0, 1.0], BlendMode::DestinationOut),
    };
    let Some(mut stamp) = Pixmap::new(side, side) else {
        return;
    };
    let [red, green, blue, alpha] = shade;
    let parts = shape.sized(side as usize);
    for (pixel, part) in stamp.pixels_mut().iter_mut().zip(parts) {
        let part = alpha * f32::from(part) / 255.0;
        if let Some(color) = Color::from_rgba(red, green, blue, part) {
            *pixel = color.premultiply().to_color_u8();
        }
    }
    let paint = PixmapPaint {
        blend_mode,
        ..PixmapPaint::default()
    };
    let (left, top) = (corner.x.round() as i32, corner.y.round() as i32);
    pixels.draw_pixmap(
        left,
        top,
        stamp.as_ref(),
        &paint,
        Transform::identity(),
        None,
    );
}

fn strokes(pixels: &mut Pixmap, shape: Shape, ink: Ink, to: Transform) {
    let Some(path) = traced(shape) else {
        return;
    };
    if let Some(paint) = inked(ink) {
        let stroke = Stroke {
            width: PEN,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixels.stroke_path(&path, &paint, &stroke, to, None);
    }
}

fn traced(shape: Shape) -> Option<Path> {
    let line = |points: &[(f32, f32)], closes: bool| {
        let mut path = PathBuilder::new();
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                path.move_to(*x, *y);
            } else {
                path.line_to(*x, *y);
            }
        }
        if closes {
            path.close();
        }
        path.finish()
    };
    match shape {
        Shape::Line(points) => line(points, false),
        Shape::Loop(points) => line(points, true),
        Shape::Oval((x, y), (wide, high)) => {
            let around = Rect::from_ltrb(x - wide, y - high, x + wide, y + high)?;
            PathBuilder::from_oval(around)
        }
        Shape::Frame((x, y), (width, height), round) => {
            let [x, y, width, height] = [x, y, width, height].map(f64::from);
            rounded([x, y, width, height], f64::from(round))
        }
    }
}

pub fn rounded([x, y, width, height]: [f64; 4], round: f64) -> Option<Path> {
    const BEND: f32 = 0.447_715_25;
    let round = round.min(width / 2.0).min(height / 2.0).max(0.0) as f32;
    let rect = Rect::from_xywh(x as f32, y as f32, width as f32, height as f32)?;
    let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let near = round * BEND;
    let mut path = PathBuilder::new();
    path.move_to(left + round, top);
    path.line_to(right - round, top);
    path.cubic_to(right - near, top, right, top + near, right, top + round);
    path.line_to(right, bottom - round);
    path.cubic_to(
        right,
        bottom - near,
        right - near,
        bottom,
        right - round,
        bottom,
    );
    path.line_to(left + round, bottom);
    path.cubic_to(
        left + near,
        bottom,
        left,
        bottom - near,
        left,
        bottom - round,
    );
    path.line_to(left, top + round);
    path.cubic_to(left, top + near, left + near, top, left + round, top);
    path.close();
    path.finish()
}

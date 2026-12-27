use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LinearGradient, Mask, Paint, Path, Pixmap, Point,
    Shader, SpreadMode, Stroke, Transform,
};

use bach_signs::{Ink, Sign, draws as draws_a_sign};

use crate::map::{Look, Map};
use crate::row::{self, Label, Row, Stands};
use crate::shape::Shape;
use crate::told::{Area, Shades};

pub const GREEN_TO_VIOLET: Shades = [[0x2f, 0xf0, 0xa8, 0xff], [0x9a, 0x86, 0xff, 0xff]];
const URGENT: [u8; 4] = [0xff, 0xb0, 0x2e, 0xff];
const PLAIN: f32 = 0.38;
const FLOATING: f32 = 0.62;
const LINE: f64 = 2.0;
const ROUND: f64 = 7.0;
const TILE_ROUND: f64 = 3.0;
const MOST_PIXELS: u32 = 8192;
const URGENT_SHARE: [f32; 4] = [1.0, 0.69, 0.18, 1.0];
const CHIP: f32 = 0.16;
const TILE: f32 = 0.16;
const HIDDEN_TEXT: f32 = 0.7;
const HIDDEN_ICON: f32 = 0.85;
const SHOWN_EDGE: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub text: [f32; 4],
    pub focus: Shades,
}

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub blue_first: Vec<u8>,
}

pub fn picture<'a>(
    maps: impl Iterator<Item = (&'a Map, f64)>,
    (width, height): (u32, u32),
    scale: u32,
    colours: Colours,
) -> Option<Picture> {
    let scale = scale.clamp(1, 8);
    let mut pixels = canvas((width, height), scale)?;
    for (map, shift) in maps {
        let (left, top) = map.stands(shift, (f64::from(width), f64::from(height)));
        let to = Transform::from_translate(left as f32, top as f32)
            .post_scale(scale as f32, scale as f32);
        draws(&mut pixels, map, to, colours);
    }
    Some(finished(pixels))
}

fn canvas((width, height): (u32, u32), scale: u32) -> Option<Pixmap> {
    let wide = width.checked_mul(scale)?;
    let high = height.checked_mul(scale)?;
    if wide > MOST_PIXELS || high > MOST_PIXELS {
        return None;
    }
    Pixmap::new(wide, high)
}

fn finished(pixels: Pixmap) -> Picture {
    let (width, height) = (pixels.width(), pixels.height());
    let mut blue_first = pixels.take();
    for pixel in blue_first.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Picture {
        width,
        height,
        blue_first,
    }
}

fn draws(pixels: &mut Pixmap, map: &Map, to: Transform, colours: Colours) {
    let [red, green, blue, alpha] = colours.text;
    let text = |share: f32| Color::from_rgba(red, green, blue, alpha * share);
    for tile in &map.tiles {
        if tile.over
            && let Some(path) = rounded(wider(tile.area), TILE_ROUND + 1.0)
        {
            let paint = Paint {
                blend_mode: BlendMode::Clear,
                ..painted(Shader::SolidColor(Color::BLACK))
            };
            pixels.fill_path(&path, &paint, FillRule::Winding, to, None);
        }
        let plain = if tile.over { FLOATING } else { PLAIN };
        let shader = match tile.look {
            Look::Focused => gradient(tile.area, colours.focus),
            Look::Urgent => Some(Shader::SolidColor(solid(URGENT))),
            Look::Plain => text(plain).map(Shader::SolidColor),
        };
        let path = rounded(tile.area, TILE_ROUND);
        if let (Some(shader), Some(path)) = (shader, path) {
            let paint = painted(shader);
            pixels.fill_path(&path, &paint, FillRule::Winding, to, None);
        }
    }
    let line = Area {
        x: map.view.x + LINE / 2.0,
        y: map.view.y + LINE / 2.0,
        width: map.view.width - LINE,
        height: map.view.height - LINE,
    };
    if let (Some(path), Some(color)) = (rounded(line, ROUND - LINE / 2.0), text(1.0)) {
        let stroke = Stroke {
            width: LINE as f32,
            ..Stroke::default()
        };
        let paint = painted(Shader::SolidColor(color));
        pixels.stroke_path(&path, &paint, &stroke, to, None);
    }
}

fn wider(area: Area) -> Area {
    Area {
        x: area.x - 1.0,
        y: area.y - 1.0,
        width: area.width + 2.0,
        height: area.height + 2.0,
    }
}

fn painted(shader: Shader<'static>) -> Paint<'static> {
    Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    }
}

fn solid([red, green, blue, alpha]: [u8; 4]) -> Color {
    Color::from_rgba8(red, green, blue, alpha)
}

fn gradient(area: Area, [from, to]: Shades) -> Option<Shader<'static>> {
    LinearGradient::new(
        Point::from_xy(area.x as f32, area.y as f32),
        Point::from_xy(area.right() as f32, area.bottom() as f32),
        vec![
            GradientStop::new(0.0, solid(from)),
            GradientStop::new(1.0, solid(to)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
}
type Shade = [f32; 4];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Own {
    pub workspace: Option<Shade>,
    pub active: Option<Shade>,
    pub active_text: Option<Shade>,
    pub active_icon: Option<Shade>,
    pub text: Option<Shade>,
    pub edge: Option<Shade>,
    pub window: Option<Shade>,
    pub icon: Option<Shade>,
    pub focused: Option<Shade>,
    pub focused_icon: Option<Shade>,
    pub urgent: Option<Shade>,
    pub view: Option<Shade>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub colours: Colours,
    pub own: Own,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub text: String,
    pub at: (f64, f64),
    pub room: Option<Area>,
    pub ink: Ink,
}

impl Written {
    pub fn stands(&self, (width, height): (f64, f64)) -> ((f64, f64), f64) {
        let (x, y) = self.at;
        let Some(room) = self.room else {
            return ((x, y - height / 2.0), 1.0);
        };
        let most = 2.0 * (x - room.x).min(room.right() - x) - 2.0;
        let fits = (most.max(0.0) / width.max(1.0)).min(room.height / height.max(1.0));
        let fits = fits.min(1.0);
        ((x - width * fits / 2.0, y - height * fits / 2.0), fits)
    }
}

impl Palette {
    fn part(&self, share: f32) -> Shade {
        let [red, green, blue, alpha] = self.colours.text;
        [red, green, blue, alpha * share]
    }

    fn urgent(&self) -> Shade {
        self.own.urgent.unwrap_or(URGENT_SHARE)
    }

    fn active(&self, label: &Label) -> Option<Shade> {
        self.own.active.filter(|_| label.stands == Stands::Focused)
    }

    fn lit(&self, label: &Label, x: f64) -> bool {
        let (first, last) = label.strip();
        let inside = |(from, wide)| (first.max(from)..last.min(from + wide)).contains(&x);
        self.active(label).is_some() && label.view.is_none_or(inside)
    }

    fn name(&self, label: &Label) -> Ink {
        let share = if label.stands == Stands::Hidden {
            HIDDEN_TEXT
        } else {
            1.0
        };
        Ink::Of(if label.urgent {
            self.urgent()
        } else {
            let lit = self.own.active_text.filter(|_| self.lit(label, 0.0));
            lit.or(self.own.text).unwrap_or_else(|| self.part(share))
        })
    }

    fn sign(&self, label: &Label, tile: &row::Tile) -> Ink {
        if tile.focused {
            return self.own.focused_icon.map_or(Ink::CutOut, Ink::Of);
        }
        let share = if label.stands == Stands::Hidden {
            HIDDEN_ICON
        } else {
            1.0
        };
        Ink::Of(if tile.urgent {
            self.urgent()
        } else {
            let middle = tile.x + tile.sign_at;
            let lit = self.own.active_icon.filter(|_| self.lit(label, middle));
            lit.or(self.own.icon).unwrap_or_else(|| self.part(share))
        })
    }
}

pub fn labels(
    row: &Row,
    (width, height): (u32, u32),
    scale: u32,
    palette: &Palette,
) -> Option<(Picture, Vec<Written>)> {
    let scale = scale.clamp(1, 8);
    let mut pixels = canvas((width, height), scale)?;
    let top = row.top(f64::from(height));
    let mut written = Vec::new();
    for label in &row.labels {
        let to = Transform::from_translate(label.x as f32, top as f32)
            .post_scale(scale as f32, scale as f32);
        written.extend(chip(
            &mut pixels,
            (label, &row.shape),
            (row.height, top),
            to,
            palette,
        ));
    }
    Some((finished(pixels), written))
}

fn chip(
    pixels: &mut Pixmap,
    (label, shape): (&Label, &Shape),
    (height, top): (f64, f64),
    to: Transform,
    palette: &Palette,
) -> Vec<Written> {
    let whole = Area {
        x: 0.0,
        y: 0.0,
        width: label.width,
        height,
    };
    let active = palette.active(label);
    let chip = active.filter(|_| label.view.is_none());
    let chip = chip.or(palette.own.workspace);
    let chip = chip.unwrap_or_else(|| palette.part(CHIP));
    fills(pixels, (whole, shape.radius), flat(chip), to, None);
    let mut written = vec![Written {
        text: label.text.clone(),
        at: (label.x + row::BEFORE, top + height / 2.0),
        room: None,
        ink: palette.name(label),
    }];
    let (from, end) = label.strip();
    let (above, below) = shape.down(height);
    let inside = Area {
        x: from,
        y: 0.0,
        width: end - from,
        height,
    };
    let clip = label
        .view
        .and_then(|_| mask(pixels, (inside, shape.tile_radius()), to));
    if let (Some(active), Some((x, width))) = (active, label.view) {
        let view = Area { x, width, ..whole };
        fills(
            pixels,
            (view, shape.radius),
            flat(active),
            to,
            clip.as_ref(),
        );
    }
    for tile in label.tiles.iter().filter(|tile| label.holds(tile)) {
        let clip = clip.as_ref().filter(|_| tile.filled);
        let area = Area {
            x: tile.x,
            y: above,
            width: tile.width,
            height: below - above,
        };
        let shade = if tile.focused {
            Some(palette.own.focused.unwrap_or_else(|| palette.part(1.0)))
        } else if tile.filled {
            Some(palette.own.window.unwrap_or_else(|| palette.part(TILE)))
        } else {
            None
        };
        if let Some(shade) = shade {
            fills(pixels, (area, shape.tile_radius()), flat(shade), to, clip);
        }
        if !tile.shows(label.strip(), shape.icon) {
            continue;
        }
        let ink = palette.sign(label, tile);
        let middle = tile.x + tile.sign_at;
        match &tile.sign {
            Sign::Kind(_) | Sign::Icon(_) => {
                let size = shape.icon.min(area.height - 2.0);
                let corner = (middle - size / 2.0, (height - size) / 2.0);
                draws_a_sign(pixels, &tile.sign, (corner, size), ink, to);
            }
            Sign::Letters(text) => {
                let (first, last) = tile.part(label.strip());
                let room = Area {
                    x: label.x + first,
                    y: top + above,
                    width: last - first,
                    height: below - above,
                };
                written.push(Written {
                    text: text.clone(),
                    at: (label.x + middle, top + height / 2.0),
                    room: Some(room),
                    ink,
                })
            }
        }
    }
    if let (None, Some((x, width))) = (active, label.view) {
        let inset = shape.view_inset(height);
        let view = Area {
            x,
            y: inset,
            width,
            height: height - 2.0 * inset,
        };
        let shade = palette.own.view.unwrap_or_else(|| palette.part(0.9));
        let round = shape.radius - inset;
        outlines(
            pixels,
            (view, round, shape.view_line()),
            flat(shade),
            to,
            clip.as_ref(),
        );
    }
    let edge = match (label.stands, palette.own.edge) {
        (Stands::Hidden, _) => None,
        (Stands::Focused, _) if active.is_some() => None,
        (Stands::Focused, Some(edge)) => flat(edge),
        (Stands::Focused, None) => gradient(whole, palette.colours.focus),
        (Stands::Shown, _) => flat(palette.part(SHOWN_EDGE)),
    };
    if edge.is_some() && shape.edge > 0.0 {
        outlines(
            pixels,
            (whole, shape.radius, shape.edge_in(height)),
            edge,
            to,
            None,
        );
    }
    written
}

fn flat([red, green, blue, alpha]: Shade) -> Option<Shader<'static>> {
    Color::from_rgba(red, green, blue, alpha).map(Shader::SolidColor)
}

fn rounded(area: Area, round: f64) -> Option<Path> {
    bach_signs::rounded([area.x, area.y, area.width, area.height], round)
}

fn mask(pixels: &Pixmap, (area, round): (Area, f64), to: Transform) -> Option<Mask> {
    let mut mask = Mask::new(pixels.width(), pixels.height())?;
    let path = rounded(area, round)?;
    mask.fill_path(&path, FillRule::Winding, true, to);
    Some(mask)
}

fn fills(
    pixels: &mut Pixmap,
    (area, round): (Area, f64),
    shader: Option<Shader<'static>>,
    to: Transform,
    clip: Option<&Mask>,
) {
    if let (Some(path), Some(shader)) = (rounded(area, round), shader) {
        pixels.fill_path(&path, &painted(shader), FillRule::Winding, to, clip);
    }
}

fn outlines(
    pixels: &mut Pixmap,
    (area, round, line): (Area, f64, f64),
    shader: Option<Shader<'static>>,
    to: Transform,
    clip: Option<&Mask>,
) {
    let inner = Area {
        x: area.x + line / 2.0,
        y: area.y + line / 2.0,
        width: area.width - line,
        height: area.height - line,
    };
    let path = rounded(inner, round - line / 2.0);
    if let (Some(path), Some(shader)) = (path, shader) {
        let stroke = Stroke {
            width: line as f32,
            ..Stroke::default()
        };
        pixels.stroke_path(&path, &painted(shader), &stroke, to, clip);
    }
}

#[cfg(test)]
mod tests;

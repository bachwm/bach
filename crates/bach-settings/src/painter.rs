use std::rc::Rc;

use bach_kit::look::{Face, Faces, fading, fill, glows, rounded};
use bach_kit::window::Dots;
use bach_theme::{Colour, Colours, STEPS, between};
use tiny_skia::{
    Color, GradientStop, LineCap, LinearGradient, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    Point, RadialGradient, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

use crate::plan::{Area, Edge, Fill, Fitted, Ink, Plan, Shape, Side};
use crate::told::Turn;

const LIT: u8 = 10;
const BARELY: f32 = 0.065;
const SOLID: f32 = 0.88;
const PALER: f32 = 0.7;
const TAGGED: f32 = 0.45;
const VEILED: f32 = 0.25;
const SCREEN_ROUND: f32 = 14.0;
const SCREEN_SHINES: f32 = 25.0;
const SHINING: f32 = 0.45;
const FAINT: f32 = 0.45;
const AROUND: u32 = 2;
const KEPT: usize = 16;
const LONGEST: f32 = 8192.0;
const RING_WIDE: f32 = 4.0;
const BAR: f32 = 0.085;

fn grown(part: Dots, most: Dots) -> Dots {
    let (x, y) = (part.x.saturating_sub(AROUND), part.y.saturating_sub(AROUND));
    Dots {
        x,
        y,
        width: (part.x + part.width + AROUND).min(most.width) - x,
        height: (part.y + part.height + AROUND).min(most.height) - y,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Glow { round: u32, spread: u32 },
    Screen { chosen: bool },
    Desk { colours: Colours, chosen: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    width: u32,
    height: u32,
    unit: u32,
    kind: Kind,
}

struct Shown {
    plan: Plan,
    fitted: Fitted,
    scale: f32,
    pixmap: Pixmap,
}

pub struct Painter {
    colours: Colours,
    faces: Rc<Faces>,
    kept: Vec<(Key, Rc<Pixmap>)>,
    shown: Option<Shown>,
}

struct Brush<'a> {
    colours: Colours,
    pixmap: &'a mut Pixmap,
    unit: f32,
    left: f32,
    top: f32,
    across: f32,
    down: f32,
}

impl Painter {
    pub fn new(faces: Rc<Faces>, colours: Colours) -> Self {
        Self {
            colours,
            faces,
            kept: Vec::new(),
            shown: None,
        }
    }

    pub fn wears(&mut self, colours: Colours) {
        if self.colours != colours {
            self.colours = colours;
            self.kept.clear();
            self.shown = None;
        }
    }

    pub fn faces(&self) -> &Faces {
        &self.faces
    }

    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.shown.as_ref().map(|shown| &shown.pixmap)
    }

    pub fn paint(
        &mut self,
        plan: Plan,
        fitted: Fitted,
        size: (u32, u32),
        scale: f32,
    ) -> Option<Dots> {
        let whole = Dots::whole(size);
        let same = self.shown.take().filter(|shown| {
            let there = (shown.pixmap.width(), shown.pixmap.height());
            there == size && shown.fitted == fitted && shown.scale == scale
        });
        let Some(mut shown) = same else {
            let pixmap = self.drawn(&plan, &fitted, whole, scale)?;
            self.shown = Some(Shown {
                plan,
                fitted,
                scale,
                pixmap,
            });
            return Some(whole);
        };
        let changed = self.changed(&shown.plan, &plan, &fitted, whole, scale);
        let part = changed.and_then(|area| {
            let around = grown(area, whole);
            let part = self.drawn(&plan, &fitted, around, scale)?;
            Some((area, around, part))
        });
        shown.plan = plan;
        let changed = part.map(|(area, around, part)| {
            let across = area.width as usize * 4;
            let rows = shown
                .pixmap
                .data_mut()
                .chunks_exact_mut(size.0 as usize * 4);
            let rows = rows.skip(area.y as usize);
            let new = part.data().chunks_exact(around.width as usize * 4);
            let new = new.skip((area.y - around.y) as usize);
            for (row, new) in rows.zip(new).take(area.height as usize) {
                let from = (area.x - around.x) as usize * 4;
                let left = area.x as usize * 4;
                let new = new.get(from..from + across);
                if let (Some(row), Some(new)) = (row.get_mut(left..left + across), new) {
                    row.copy_from_slice(new);
                }
            }
            area
        });
        self.shown = Some(shown);
        changed
    }

    fn changed(
        &self,
        before: &Plan,
        now: &Plan,
        fitted: &Fitted,
        whole: Dots,
        scale: f32,
    ) -> Option<Dots> {
        let (old, new) = (&before.shapes, &now.shapes);
        let same = |pair: &(&Shape, &Shape)| pair.0 == pair.1;
        let first = old.iter().zip(new).take_while(same).count();
        let rest = old.len().min(new.len()) - first;
        let ends = old.iter().rev().zip(new.iter().rev());
        let last = ends.take(rest).take_while(same).count();
        let middle = |shapes: &[Shape]| -> Vec<Shape> {
            let count = shapes.len().saturating_sub(first + last);
            shapes.iter().skip(first).take(count).cloned().collect()
        };
        let (old, new) = (middle(old), middle(new));
        let paired = old.len() == new.len();
        let kept =
            |at: usize, there: &[Shape], shape: &Shape| paired && there.get(at) == Some(shape);
        let gone = old
            .iter()
            .enumerate()
            .filter(|(at, shape)| !kept(*at, &new, shape));
        let come = new
            .iter()
            .enumerate()
            .filter(|(at, shape)| !kept(*at, &old, shape));
        gone.chain(come)
            .filter_map(|(_, shape)| on_the_dots(self.reaches(shape), fitted, whole, scale))
            .reduce(Dots::with)
    }

    fn reaches(&self, shape: &Shape) -> Area {
        match shape {
            Shape::Plate { area, shines, .. } => area.inset(-(3.0 * shines + 2.0)),
            Shape::Screen { area, .. } | Shape::Desk { area, .. } => {
                area.inset(-(3.0 * SCREEN_SHINES + 2.0))
            }
            Shape::Text {
                text,
                at: (x, y),
                high,
                light,
                side,
                ..
            } => {
                let face = self.face(*light);
                let width = face.width(text, *high);
                let left = match side {
                    Side::Left => *x,
                    Side::Middle => x - width / 2.0,
                    Side::Right => x - width,
                };
                Area::new(left, y - high, width, 2.0 * high).inset(-4.0)
            }
            Shape::Chevron { middle: (x, y), .. }
            | Shape::Cross { middle: (x, y) }
            | Shape::Arrow { middle: (x, y), .. } => Area::new(x - 16.0, y - 16.0, 32.0, 32.0),
        }
    }

    fn face(&self, light: bool) -> &Face {
        if light {
            &self.faces.light
        } else {
            &self.faces.medium
        }
    }

    fn drawn(&mut self, plan: &Plan, fitted: &Fitted, part: Dots, scale: f32) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(part.width, part.height)?;
        let [red, green, blue] = self.colours.background;
        pixmap.fill(Color::from_rgba8(red, green, blue, u8::MAX));
        let mut brush = Brush {
            colours: self.colours,
            pixmap: &mut pixmap,
            unit: fitted.zoom * scale,
            left: (fitted.left * scale).round(),
            top: (fitted.top * scale).round(),
            across: -(part.x as f32),
            down: -(part.y as f32),
        };
        for shape in &plan.shapes {
            let reached = on_the_dots(self.reaches(shape), fitted, part, scale);
            if reached.is_some() {
                self.shape(&mut brush, shape);
            }
        }
        Some(pixmap)
    }

    fn shape(&mut self, brush: &mut Brush<'_>, shape: &Shape) {
        match shape {
            Shape::Plate {
                area,
                round,
                fill,
                edge,
                shines,
            } => {
                let area = brush.placed(*area);
                let round = round * brush.unit;
                if *shines > 0.0 {
                    self.shines(brush, area, round, shines * brush.unit);
                }
                brush.plate(area, round, *fill, *edge);
            }
            Shape::Screen {
                area,
                chosen,
                ghost,
            } => {
                let area = brush.placed(*area);
                let round = SCREEN_ROUND * brush.unit;
                if *chosen {
                    self.shines(brush, area, round, SCREEN_SHINES * brush.unit);
                }
                if *ghost {
                    brush.ghost(area, round);
                } else {
                    self.screen(brush, area, round, *chosen);
                }
            }
            Shape::Desk {
                area,
                colours,
                chosen,
            } => {
                let area = brush.placed(*area);
                let round = SCREEN_ROUND * brush.unit;
                if *chosen {
                    self.shines(brush, area, round, SCREEN_SHINES * brush.unit);
                }
                let (colours, chosen) = (*colours, *chosen);
                self.pictured(
                    brush,
                    area,
                    Kind::Desk { colours, chosen },
                    colours,
                    |brush, area| {
                        brush.desk(area, round, chosen);
                    },
                );
            }
            Shape::Text {
                text,
                at,
                high,
                ink,
                light,
                side,
                faint,
            } => {
                let colour = match ink {
                    Ink::White => self.colours.text,
                    Ink::Soft => self.colours.soft_text,
                    Ink::Quiet => self.colours.quiet_text,
                    Ink::Mint => self.colours.accent_text,
                    Ink::Dark => self.colours.on_accent,
                    Ink::OnDanger => self.colours.background,
                    Ink::Troubled => self.colours.error,
                };
                let paint = tinted(colour, if *faint { FAINT } else { 1.0 });
                brush.text(self.face(*light), text, *at, *high, *side, &paint);
            }
            Shape::Chevron { middle, faint } => brush.chevron(*middle, *faint),
            Shape::Cross { middle } => brush.cross(*middle),
            Shape::Arrow { middle, turn } => brush.arrow(*middle, *turn),
        }
    }

    fn stamps(
        &mut self,
        brush: &mut Brush<'_>,
        area: Area,
        margin: f32,
        kind: Kind,
        make: impl FnOnce(&mut Pixmap, f32) -> Option<()>,
    ) {
        let side = |length: f32| (length + 2.0 * margin).clamp(1.0, LONGEST) as u32;
        let key = Key {
            width: side(area.width),
            height: side(area.height),
            unit: brush.unit.to_bits(),
            kind,
        };
        let known = self.kept.iter().position(|(known, _)| *known == key);
        let stamp = match known {
            Some(at) => self.kept.remove(at).1,
            None => {
                let Some(mut stamp) = Pixmap::new(key.width, key.height) else {
                    return;
                };
                if make(&mut stamp, margin).is_none() {
                    return;
                }
                Rc::new(stamp)
            }
        };
        self.kept.truncate(KEPT - 1);
        self.kept.insert(0, (key, Rc::clone(&stamp)));
        brush.pixmap.draw_pixmap(
            (area.x - margin + brush.across) as i32,
            (area.y - margin + brush.down) as i32,
            stamp.as_ref().as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    fn shines(&mut self, brush: &mut Brush<'_>, area: Area, round: f32, spread: f32) {
        let kind = Kind::Glow {
            round: round.to_bits(),
            spread: spread.to_bits(),
        };
        let margin = (3.0 * spread).ceil();
        let glow = brush.colours.glow;
        self.stamps(brush, area, margin, kind, |stamp, margin| {
            let path = rounded(margin, margin, area.width, area.height, round)?;
            fill(stamp, &path, &tinted(glow, 1.0), 0.0, 0.0);
            glows(stamp, spread, glow, SHINING);
            Some(())
        });
    }

    fn screen(&mut self, brush: &mut Brush<'_>, area: Area, round: f32, chosen: bool) {
        let colours = brush.colours;
        let kind = Kind::Screen { chosen };
        self.pictured(brush, area, kind, colours, |brush, area| {
            brush.screen(area, round, chosen);
        });
    }

    fn pictured(
        &mut self,
        brush: &mut Brush<'_>,
        area: Area,
        kind: Kind,
        colours: Colours,
        draws: impl FnOnce(&mut Brush<'_>, Area),
    ) {
        let unit = brush.unit;
        let margin = (RING_WIDE * unit).ceil() + 1.0;
        self.stamps(brush, area, margin, kind, |stamp, margin| {
            let mut brush = Brush {
                colours,
                pixmap: stamp,
                unit,
                left: 0.0,
                top: 0.0,
                across: 0.0,
                down: 0.0,
            };
            let area = Area::new(margin, margin, area.width, area.height);
            draws(&mut brush, area);
            Some(())
        });
    }
}

fn on_the_dots(area: Area, fitted: &Fitted, part: Dots, scale: f32) -> Option<Dots> {
    let unit = fitted.zoom * scale;
    let along = |from: f32, long: f32, start: f32, low: u32, count: u32| {
        let (low, high) = (low as f32, low as f32 + count as f32);
        let start = (start * scale).round();
        let begin = (start + from * unit - 1.0).floor().clamp(low, high);
        let end = (start + (from + long) * unit + 1.0).ceil().clamp(low, high);
        (end > begin).then_some((begin as u32, (end - begin) as u32))
    };
    let (x, width) = along(area.x, area.width, fitted.left, part.x, part.width)?;
    let (y, height) = along(area.y, area.height, fitted.top, part.y, part.height)?;
    Some(Dots {
        x,
        y,
        width,
        height,
    })
}

fn tinted([red, green, blue]: [u8; 3], strength: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(
        red,
        green,
        blue,
        (strength.clamp(0.0, 1.0) * 255.0).round() as u8,
    );
    paint
}

fn shaded(shader: Option<Shader<'static>>) -> Option<Paint<'static>> {
    Some(Paint {
        shader: shader?,
        ..Paint::default()
    })
}

fn stops(from: Color, to: Color) -> Vec<GradientStop> {
    vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)]
}

impl Brush<'_> {
    fn placed(&self, area: Area) -> Area {
        let x = (self.left + area.x * self.unit).round();
        let y = (self.top + area.y * self.unit).round();
        let right = (self.left + area.right() * self.unit).round();
        let bottom = (self.top + area.bottom() * self.unit).round();
        Area::new(x, y, (right - x).max(1.0), (bottom - y).max(1.0))
    }

    fn fills(&mut self, area: Area, round: f32, paint: &Paint<'_>) {
        if let Some(path) = rounded(area.x, area.y, area.width, area.height, round) {
            fill(self.pixmap, &path, paint, self.across, self.down);
        }
    }

    fn strokes(&mut self, path: Option<Path>, paint: &Paint<'_>, stroke: &Stroke) {
        if let Some(path) = path {
            let moved = Transform::from_translate(self.across, self.down);
            self.pixmap.stroke_path(&path, paint, stroke, moved, None);
        }
    }

    fn shade(&self) -> Colour {
        if self.colours.is_dark() {
            between(self.colours.background, [0; 3], STEPS / 2)
        } else {
            self.colours.card
        }
    }

    fn lifted(&self, strength: f32) -> Paint<'static> {
        if self.colours.is_dark() {
            tinted(self.colours.text, strength)
        } else if strength < BARELY {
            tinted(self.colours.card, SOLID)
        } else {
            tinted(self.colours.text, strength * PALER)
        }
    }

    fn sunk(&self, strength: f32) -> Paint<'static> {
        if self.colours.is_dark() {
            tinted(self.shade(), strength)
        } else {
            tinted(self.colours.text, strength * VEILED)
        }
    }

    fn plate(&mut self, area: Area, round: f32, fill: Fill, edge: Edge) {
        let edges = [self.colours.accent, self.colours.accent_end];
        let paint = match fill {
            Fill::Nothing => None,
            Fill::White(strength) => Some(self.lifted(strength)),
            Fill::Black(strength) => Some(self.sunk(strength)),
            Fill::Tag if self.colours.is_dark() => Some(self.sunk(TAGGED)),
            Fill::Tag => Some(tinted(self.colours.card, SOLID)),
            Fill::Card => Some(tinted(self.colours.card, 1.0)),
            Fill::Chosen => Some(tinted(self.colours.chosen, 1.0)),
            Fill::Danger => Some(tinted(self.colours.error, 1.0)),
            Fill::Glow => Some(fading(edges, area.x, area.y, area.width, area.height)),
        };
        let mut inner = (area, round);
        if let Edge::Glow(thick) = edge {
            let thick = (thick * self.unit).max(1.0);
            let glow = fading(edges, area.x, area.y, area.width, area.height);
            self.fills(area, round, &glow);
            inner = (area.inset(thick), round - thick);
        }
        if let Some(paint) = paint {
            self.fills(inner.0, inner.1, &paint);
        }
        let outline = |thick: f32| {
            let line = area.inset(thick / 2.0);
            rounded(line.x, line.y, line.width, line.height, round - thick / 2.0)
        };
        match edge {
            Edge::Dashed => {
                let stroke = Stroke {
                    width: self.unit.max(1.0),
                    dash: StrokeDash::new(vec![5.0 * self.unit, 4.0 * self.unit], 0.0),
                    ..Stroke::default()
                };
                self.strokes(
                    outline(stroke.width),
                    &tinted(self.colours.text, 0.4),
                    &stroke,
                );
            }
            Edge::Focus => {
                let stroke = Stroke {
                    width: 3.0 * self.unit,
                    ..Stroke::default()
                };
                self.strokes(
                    outline(stroke.width),
                    &tinted(self.colours.focus, 1.0),
                    &stroke,
                );
            }
            Edge::Nothing | Edge::Glow(_) => {}
        }
    }

    fn ghost(&mut self, area: Area, round: f32) {
        self.fills(area, round, &tinted(self.colours.ring, 0.1));
        let stroke = Stroke {
            width: 2.0 * self.unit,
            dash: StrokeDash::new(vec![7.0 * self.unit, 5.0 * self.unit], 0.0),
            ..Stroke::default()
        };
        let line = area.inset(self.unit);
        let path = rounded(line.x, line.y, line.width, line.height, round);
        self.strokes(path, &tinted(self.colours.ring, 0.8), &stroke);
    }

    fn screen(&mut self, area: Area, round: f32, chosen: bool) {
        self.lit(area, round, chosen, self.colours.glow);
        if !chosen {
            self.fills(area, round, &tinted(self.shade(), 0.38));
            self.lined(area, round);
        }
    }

    fn desk(&mut self, area: Area, round: f32, chosen: bool) {
        self.lit(area, round, chosen, self.colours.accent_end);
        let unit = self.unit;
        let ground = if self.colours.is_dark() {
            self.colours.background
        } else {
            self.colours.card
        };
        let [red, green, blue] = ground;
        let bar = Color::from_rgba8(red, green, blue, 224);
        let none = Color::from_rgba8(red, green, blue, 0);
        let bar = LinearGradient::new(
            Point::from_xy(0.0, area.y),
            Point::from_xy(0.0, area.bottom()),
            vec![
                GradientStop::new(0.0, bar),
                GradientStop::new(BAR, bar),
                GradientStop::new(BAR, none),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(paint) = shaded(bar) {
            self.fills(area, round, &paint);
        }
        let edges = [self.colours.accent, self.colours.accent_end];
        let (soft, quiet) = (self.colours.soft_text, self.colours.quiet_text);
        let first = [
            (self.colours.accent_text, 0.42),
            (soft, 0.8),
            (soft, 0.62),
            (self.colours.focus, 0.3),
        ];
        let others = [(soft, 0.7), (soft, 0.5)];
        let windows = [
            (0.07, 0.47, first.as_slice()),
            (0.58, 0.35, others.as_slice()),
        ];
        for (at, wide, lines) in windows {
            let window = Area::new(
                (area.x + area.width * at).round(),
                (area.y + area.height * 0.2).round(),
                (area.width * wide).round(),
                (area.height * 0.66).round(),
            );
            let edge = if at < 0.5 {
                fading(edges, window.x, window.y, window.width, window.height)
            } else {
                tinted(quiet, 0.33)
            };
            self.fills(window, 7.0 * unit, &edge);
            let inner = window.inset((1.5 * unit).max(1.0));
            self.fills(inner, 5.5 * unit, &tinted(ground, 1.0));
            let mut y = inner.y + 13.0 * unit;
            for (colour, part) in lines {
                let room = inner.width - 28.0 * unit;
                let line = Area::new(inner.x + 14.0 * unit, y, room * part, 4.0 * unit);
                self.fills(line, 2.0 * unit, &tinted(*colour, 0.7));
                y += 12.0 * unit;
            }
        }
        if !chosen {
            self.lined(area, round);
        }
    }

    fn lined(&mut self, area: Area, round: f32) {
        let stroke = Stroke {
            width: self.unit.max(1.0),
            ..Stroke::default()
        };
        let line = area.inset(stroke.width / 2.0);
        let path = rounded(line.x, line.y, line.width, line.height, round);
        self.strokes(path, &tinted(self.colours.text, 0.28), &stroke);
    }

    fn lit(&mut self, area: Area, round: f32, chosen: bool, other: Colour) {
        let unit = self.unit;
        let ground = self.colours.background;
        let dimly = u8::from(!self.colours.is_dark());
        let [red, green, blue] = self.shade();
        let shaded_by = |strength| Color::from_rgba8(red, green, blue, strength);
        if chosen {
            self.fills(
                area.inset(-RING_WIDE * unit),
                round + RING_WIDE * unit,
                &tinted(self.colours.ring, 1.0),
            );
            self.fills(
                area.inset(-2.0 * unit),
                round + 2.0 * unit,
                &tinted(self.colours.background, 1.0),
            );
        }
        self.fills(
            area,
            round,
            &tinted(between(ground, self.colours.accent, dimly), 1.0),
        );
        let reach = area.width.hypot(area.height) * 0.62;
        let lights = [((0.14, 0.05), self.colours.accent), ((0.92, 1.0), other)];
        for ((x, y), light) in lights {
            let [red, green, blue] = between(ground, light, LIT);
            let middle = Point::from_xy(area.x + area.width * x, area.y + area.height * y);
            let light = RadialGradient::new(
                middle,
                0.0,
                middle,
                reach,
                stops(
                    Color::from_rgba8(red, green, blue, 210),
                    Color::from_rgba8(red, green, blue, 0),
                ),
                SpreadMode::Pad,
                Transform::identity(),
            );
            if let Some(paint) = shaded(light) {
                self.fills(area, round, &paint);
            }
        }
        let shade = LinearGradient::new(
            Point::from_xy(0.0, area.bottom() - 72.0 * unit),
            Point::from_xy(0.0, area.bottom()),
            stops(shaded_by(0), shaded_by(205)),
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let Some(paint) = shaded(shade) {
            self.fills(area, round, &paint);
        }
    }

    fn text(
        &mut self,
        face: &Face,
        text: &str,
        at: (f32, f32),
        high: f32,
        side: Side,
        paint: &Paint<'_>,
    ) {
        let high = high * self.unit;
        let line = face.line(text, high, 0.0);
        let Some(path) = line.path else { return };
        let x = self.left + at.0 * self.unit;
        let x = match side {
            Side::Left => x,
            Side::Middle => x - line.width / 2.0,
            Side::Right => x - line.width,
        };
        let y = self.top + at.1 * self.unit + face.baseline(high, 0.0);
        let there = Transform::from_translate(x, y.round());
        if let Some(path) = path.transform(there) {
            fill(self.pixmap, &path, paint, self.across, self.down);
        }
    }

    fn chevron(&mut self, middle: (f32, f32), faint: bool) {
        let x = self.left + middle.0 * self.unit;
        let y = self.top + middle.1 * self.unit;
        let (wide, deep) = (5.0 * self.unit, 2.5 * self.unit);
        let mut path = PathBuilder::new();
        path.move_to(x - wide, y - deep);
        path.line_to(x, y + deep);
        path.line_to(x + wide, y - deep);
        self.sign(path, if faint { FAINT } else { 1.0 });
    }

    fn cross(&mut self, middle: (f32, f32)) {
        let x = self.left + middle.0 * self.unit;
        let y = self.top + middle.1 * self.unit;
        let arm = 5.5 * self.unit;
        let mut path = PathBuilder::new();
        path.move_to(x - arm, y - arm);
        path.line_to(x + arm, y + arm);
        path.move_to(x + arm, y - arm);
        path.line_to(x - arm, y + arm);
        self.sign(path, 1.0);
    }

    fn arrow(&mut self, middle: (f32, f32), turn: Turn) {
        let at = |way| {
            let (across, down) = turn.of(way);
            let x = self.left + (middle.0 + across) * self.unit;
            (x, self.top + (middle.1 + down) * self.unit)
        };
        let [tail, tip, left, right] =
            [(0.0, 13.0), (0.0, -13.0), (-8.0, -5.0), (8.0, -5.0)].map(at);
        let mut path = PathBuilder::new();
        path.move_to(tail.0, tail.1);
        path.line_to(tip.0, tip.1);
        path.move_to(left.0, left.1);
        path.line_to(tip.0, tip.1);
        path.line_to(right.0, right.1);
        self.sign(path, 1.0);
    }

    fn sign(&mut self, path: PathBuilder, strength: f32) {
        let stroke = Stroke {
            width: 2.0 * self.unit,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        self.strokes(path.finish(), &tinted(self.colours.text, strength), &stroke);
    }
}

#[cfg(test)]
mod tests;

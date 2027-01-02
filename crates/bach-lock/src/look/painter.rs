use std::rc::Rc;

use bach_kit::look::{
    DARK, Face, Faces, QUIET, TROUBLED, WHITE, fading, fill, flat, glows, rounded,
};
use bach_locale::Texts;
use tiny_skia::{Path, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

use super::around::{Around, Button, KEPT_FREE, Login, Panel, Spot};
use super::backdrop::{Backdrop, Tones};
use super::picture::{Picture, Stamp};

const BOARD: (f32, f32) = (620.0, 810.0);
const FIELD: (f32, f32) = (420.0, 62.0);
const ROUND: f32 = 16.0;
const EDGE: f32 = 2.0;
const GLOW: f32 = 44.0;
const INSIDE: f32 = 26.0;
const HALF_DAY: f32 = 40.0;
const BESIDE: f32 = 14.0;
const NOTE: f32 = 16.0;
const NOTE_HEIGHT: f32 = 24.0;
const NOTES_WIDE: f32 = 620.0;
const NARROWEST: f32 = 6.0;
const BELOW: f32 = 20.0;
const FIELD_AT: f32 = 460.0;
const LOGIN_FIELD_AT: f32 = 477.0;
const LINES: f32 = 7.0;
const LOGIN_LINES: f32 = 5.0;
const NAME: f32 = 26.0;
const NAME_HIGH: f32 = NAME * 1.366;
const TYPED: f32 = 18.0;
const CARET: (f32, f32) = (2.0, 24.0);
const SMALLEST: f32 = 0.05;
const DOT: (f32, f32) = (10.0, 8.0);
const SMALLEST_DOTS: f32 = 0.5;

const REFUSED_EDGE: [[u8; 3]; 2] = [[0xff, 0x66, 0x33], [0xff, 0x00, 0x66]];
const REFUSED_GLOW: [u8; 3] = [255, 60, 70];
const GLOWING: f32 = 0.2;
const SHADE: f32 = 12.0;
const SHADED: f32 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Plain,
    Quiet,
    Troubled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub ink: Ink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Dots(usize),
    Letters(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub prompt: String,
    pub typed: Typed,
    pub layout: String,
    pub refused: bool,
    pub notes: Vec<Note>,
    pub more: Vec<Note>,
    pub turn: u64,
    pub everywhere: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub clock: String,
    pub beside: String,
    pub date: String,
    pub field: Option<Field>,
    pub login: Option<Login>,
}

impl Scene {
    pub fn beside_the_pointer(&self) -> Scene {
        Scene {
            field: self.field.clone().filter(|field| field.everywhere),
            login: None,
            ..self.clone()
        }
    }
}

struct Part<K, V> {
    made: Option<(K, V)>,
}

type Drawn<K> = Part<K, Option<Rc<Stamp>>>;
type Lines = Vec<Note>;

impl<K: PartialEq, V: Clone> Part<K, V> {
    const fn new() -> Self {
        Self { made: None }
    }

    fn shown(&mut self, wanted: K, make: impl FnOnce(&K) -> V) -> V {
        if let Some((from, made)) = &self.made
            && *from == wanted
        {
            return made.clone();
        }
        let made = make(&wanted);
        self.made = Some((wanted, made.clone()));
        made
    }
}

struct Measures {
    scale: f32,
    big: f32,
    middle: f32,
    top: f32,
}

impl Measures {
    fn new(size: (u32, u32), scale: f32) -> Self {
        let width = size.0 as f32 / scale;
        let height = size.1 as f32 / scale;
        let big = (height / BOARD.1).min(width / BOARD.0).clamp(SMALLEST, 1.5);
        let top = (height - BOARD.1 * big).max(0.0) * 0.35;
        Self {
            scale,
            big: big * scale,
            middle: size.0 as f32 / 2.0,
            top: top * scale,
        }
    }

    fn at(&self, height: f32) -> f32 {
        self.top + height * self.big
    }

    fn small(&self, size: (f32, f32), from: f32, below: f32) -> f32 {
        let room = (size.1 - from) / (FIELD.1 + BELOW + below);
        ((1.0 + (self.big / self.scale - 1.0) * 0.4) * self.scale)
            .min(room)
            .min(size.0 / (FIELD.0 + 2.0 * NOTE))
            .max(SMALLEST * self.scale)
    }
}

pub struct Painter {
    faces: Rc<Faces>,
    texts: Rc<Texts>,
    backdrop: Rc<Backdrop>,
    size: (u32, u32),
    measures: Measures,
    clock: Drawn<(String, String)>,
    date: Drawn<String>,
    frame: Drawn<(bool, bool)>,
    entry: Drawn<(bool, String, Typed, String)>,
    pages: Part<(bool, Lines, Lines), Rc<[Lines]>>,
    page: Drawn<(bool, Lines)>,
    name: Drawn<String>,
    buttons: [Drawn<(Button, bool, bool)>; 4],
    list: Drawn<Panel>,
}

impl Painter {
    pub fn new(
        faces: Rc<Faces>,
        texts: Rc<Texts>,
        backdrop: Rc<Backdrop>,
        size: (u32, u32),
        scale: f32,
    ) -> Self {
        let scale = if scale.is_finite() {
            scale.clamp(0.25, 16.0)
        } else {
            1.0
        };
        Self {
            faces,
            texts,
            backdrop,
            size,
            measures: Measures::new(size, scale),
            clock: Part::new(),
            date: Part::new(),
            frame: Part::new(),
            entry: Part::new(),
            pages: Part::new(),
            page: Part::new(),
            name: Part::new(),
            buttons: [const { Part::new() }; 4],
            list: Part::new(),
        }
    }

    pub fn has_a_backdrop(&mut self, backdrop: Rc<Backdrop>) {
        let Self {
            faces, texts, size, ..
        } = self;
        let scale = self.measures.scale;
        *self = Self::new(Rc::clone(faces), Rc::clone(texts), backdrop, *size, scale);
    }

    pub fn picture(&mut self, scene: &Scene) -> Picture {
        self.picture_after(None, scene)
    }

    pub fn picture_after(&mut self, shown: Option<&Picture>, scene: &Scene) -> Picture {
        let (faces, measures, size) = (&self.faces, &self.measures, self.size);
        let tones = self.backdrop.tones;
        let leftwards = self.texts.run_leftwards();
        let wanted = (scene.clock.clone(), scene.beside.clone());
        let clock = self.clock.shown(wanted, |(clock, beside)| {
            let high = 176.0 * measures.big;
            let line = faces.light.line(clock, high, -0.05 * high);
            let baseline = measures.at(104.0) + faces.light.baseline(high, high);
            let beside = faces.medium.line(beside, HALF_DAY * measures.big, 0.0);
            let (path, width) = match beside.path {
                None => (line.path?, line.width),
                Some(path) => {
                    let from = line.width + BESIDE * measures.big;
                    let mut both = PathBuilder::new();
                    both.push_path(&line.path?);
                    both.push_path(&path.transform(Transform::from_translate(from, 0.0))?);
                    (both.finish()?, from + beside.width)
                }
            };
            let left = measures.middle - width / 2.0;
            written(path, left, baseline, WHITE).map(Rc::new)
        });
        let date = self.date.shown(scene.date.clone(), |date| {
            let high = 26.0 * measures.big;
            let baseline = measures.at(294.0) + faces.medium.baseline(high, high * 1.366);
            let middle = measures.middle;
            centred(&faces.medium, date, high, middle, baseline, WHITE).map(Rc::new)
        });
        let mut stamps: Vec<_> = clock.into_iter().chain(date).collect();
        if let Some(field) = &scene.field {
            let is_a_login = scene.login.is_some();
            let place = FieldPlace::new(measures, size, is_a_login, tones);
            let frame = self
                .frame
                .shown((is_a_login, field.refused), |&(_, refused)| {
                    place.frame(refused).map(Rc::new)
                });
            let typed = field.typed.clone();
            let entry = (
                is_a_login,
                field.prompt.clone(),
                typed,
                field.layout.clone(),
            );
            let entry = self.entry.shown(entry, |(_, prompt, typed, layout)| {
                let entry = place.entry(&faces.medium, prompt, typed, layout, leftwards);
                entry.map(Rc::new)
            });
            let notes = (is_a_login, field.notes.clone(), field.more.clone());
            let pages = self.pages.shown(notes, |(_, notes, more)| {
                place.pages(&faces.medium, &self.texts, notes, more).into()
            });
            let turned = field.turn.checked_rem(pages.len() as u64);
            let page = turned.and_then(|turned| pages.get(turned as usize));
            let page = (is_a_login, page.cloned().unwrap_or_default());
            let page = self.page.shown(page, |(_, lines)| {
                place.lines(&faces.medium, lines).map(Rc::new)
            });
            stamps.extend([frame, entry, page].into_iter().flatten());
        }
        let mut spots = Vec::new();
        let mut first = None;
        if let Some(login) = &scene.login {
            let place = FieldPlace::new(measures, size, true, tones);
            let name = self.name.shown(login.name.clone(), |name| {
                place.name(&faces.medium, name).map(Rc::new)
            });
            stamps.extend(name);
            let around = Around::new(&faces.medium, login, place.size, place.unit, leftwards);
            for (button, drawn) in around.buttons().iter().zip(&mut self.buttons) {
                let is_it = |spot: Option<Spot>| spot == Some(button.spot);
                let wanted = (button.clone(), is_it(login.lit), is_it(login.focus));
                stamps.extend(drawn.shown(wanted, |(button, lit, focused)| {
                    around.button(button, *lit, *focused).map(Rc::new)
                }));
                spots.push((Some(button.spot), button.place));
            }
            if let Some(panel) = around.panel(login, shown.and_then(|shown| shown.first)) {
                first = panel.first();
                let rows = panel.spots().map(|(spot, place)| (Some(spot), place));
                let above = rows.chain([(None, panel.place())]);
                spots.splice(..0, above.collect::<Vec<_>>());
                stamps.extend(
                    self.list
                        .shown(panel, |panel| around.list(panel).map(Rc::new)),
                );
            }
        }
        Picture {
            size,
            backdrop: Rc::clone(&self.backdrop),
            stamps,
            spots: spots.into(),
            first,
        }
    }
}

struct FieldPlace {
    left: f32,
    top: f32,
    unit: f32,
    middle: f32,
    size: (f32, f32),
    bottom: f32,
    tones: Tones,
}

impl FieldPlace {
    fn new(measures: &Measures, size: (u32, u32), is_a_login: bool, tones: Tones) -> Self {
        let size = (size.0 as f32, size.1 as f32);
        let (at, lines, free) = if is_a_login {
            (LOGIN_FIELD_AT, LOGIN_LINES, KEPT_FREE)
        } else {
            (FIELD_AT, LINES, 0.0)
        };
        let top = measures.at(at);
        let unit = measures.small(size, top, lines * NOTE_HEIGHT + 8.0 + free);
        Self {
            left: (measures.middle - FIELD.0 * unit / 2.0).round(),
            top: top.round(),
            unit,
            middle: measures.middle,
            size,
            bottom: size.1 - free * unit,
            tones,
        }
    }

    fn name(&self, face: &Face, name: &str) -> Option<Stamp> {
        let high = NAME * self.unit;
        let wide = (self.size.0 - 2.0 * high).min(NOTES_WIDE * self.unit);
        let name = face.broken(name, high, wide.max(high), 1).join(" ");
        let top = self.top - (BELOW + NAME_HIGH) * self.unit;
        let baseline = top + face.baseline(high, NAME_HIGH * self.unit);
        centred(face, &name, high, self.middle, baseline, WHITE)
    }

    fn frame(&self, refused: bool) -> Option<Stamp> {
        let unit = self.unit;
        let (width, height) = (FIELD.0 * unit, FIELD.1 * unit);
        let margin = (GLOW * 1.5 * unit).ceil();
        let (edge, glow) = if refused {
            (REFUSED_EDGE, REFUSED_GLOW)
        } else {
            (self.tones.edge, self.tones.glow)
        };
        let mut stamp = blank(
            self.left - margin,
            self.top - margin,
            width + 2.0 * margin,
            height + 2.0 * margin,
        )?;
        let outer = rounded(margin, margin, width, height, ROUND * unit)?;
        fill(&mut stamp.pixmap, &outer, &flat(WHITE), 0.0, 0.0);
        glows(&mut stamp.pixmap, GLOW * unit / 2.0, glow, GLOWING);
        fill(
            &mut stamp.pixmap,
            &outer,
            &fading(edge, margin, margin, width, height),
            0.0,
            0.0,
        );
        let thick = (EDGE * unit).round().max(1.0);
        let inner = rounded(
            margin + thick,
            margin + thick,
            width - 2.0 * thick,
            height - 2.0 * thick,
            ROUND * unit - thick,
        )?;
        fill(&mut stamp.pixmap, &inner, &flat(DARK), 0.0, 0.0);
        Some(stamp)
    }

    fn entry(
        &self,
        face: &Face,
        prompt: &str,
        typed: &Typed,
        layout: &str,
        leftwards: bool,
    ) -> Option<Stamp> {
        let unit = self.unit;
        let (inside, height) = (INSIDE * unit, FIELD.1 * unit);
        let width = FIELD.0 * unit - 2.0 * inside;
        let mut stamp = blank(self.left + inside, self.top, width, height)?;
        let small = 15.0 * unit;
        let layout = face.line(layout, small, 0.0);
        if let Some(path) = &layout.path {
            let baseline = face.baseline(small, height);
            let left = if leftwards { 0.0 } else { width - layout.width };
            fill(&mut stamp.pixmap, path, &flat(QUIET), left, baseline);
        }
        let room = width - layout.width - 12.0 * unit;
        let ink = match typed {
            Typed::Dots(0) => None,
            Typed::Letters(letters) if letters.is_empty() => None,
            Typed::Dots(dots) => dotted(*dots, room, height, unit).and_then(|path| {
                if leftwards {
                    path.transform(Transform::from_scale(-1.0, 1.0).post_translate(width, 0.0))
                } else {
                    Some(path)
                }
            }),
            Typed::Letters(letters) => {
                let window = self.letters(face, letters, room, leftwards)?;
                let left = if leftwards { width - room } else { 0.0 };
                stamp.pixmap.draw_pixmap(
                    left.round() as i32,
                    0,
                    window.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
                return Some(stamp);
            }
        };
        if let Some(path) = ink {
            fill(&mut stamp.pixmap, &path, &flat(WHITE), 0.0, 0.0);
            return Some(stamp);
        }
        let high = TYPED * unit;
        let prompt = face.broken(prompt, high, room, 1).join(" ");
        let prompt = face.line(&prompt, high, 0.0);
        if let Some(path) = &prompt.path {
            let baseline = face.baseline(high, height);
            let left = if leftwards { width - prompt.width } else { 0.0 };
            fill(&mut stamp.pixmap, path, &flat(QUIET), left, baseline);
        }
        Some(stamp)
    }

    fn letters(&self, face: &Face, letters: &str, room: f32, leftwards: bool) -> Option<Pixmap> {
        let (unit, high) = (self.unit, TYPED * self.unit);
        let height = FIELD.1 * unit;
        let mut window = Pixmap::new(room.max(1.0) as u32, height.max(1.0) as u32)?;
        let line = face.line(letters, high, 0.0);
        let caret = face.caret(letters, high, letters.len());
        let (thick, tall) = (CARET.0 * unit, CARET.1 * unit);
        let most = window.width() as f32 - thick;
        let ends_right = if line.width > most {
            caret > line.width / 2.0
        } else {
            leftwards
        };
        let mut left = if ends_right { most - line.width } else { 0.0 };
        if line.width > most {
            left = left.max((high - caret).min(0.0));
            left = left.min((most - high - caret).max(most - line.width));
        }
        if let Some(path) = &line.path {
            let baseline = face.baseline(high, height);
            fill(&mut window, path, &flat(WHITE), left, baseline);
        }
        let caret = Rect::from_xywh(left + caret, (height - tall) / 2.0, thick, tall)?;
        let caret = PathBuilder::from_rect(caret);
        fill(&mut window, &caret, &flat(self.tones.caret()), 0.0, 0.0);
        Some(window)
    }

    fn notes_from(&self) -> f32 {
        self.top + (FIELD.1 + BELOW) * self.unit
    }

    fn pages(&self, face: &Face, texts: &Texts, notes: &[Note], more: &[Note]) -> Vec<Lines> {
        let high = NOTE * self.unit;
        let wide = (self.size.0 - 2.0 * high).min(NOTES_WIDE * self.unit);
        let wide = wide.max(NARROWEST * high);
        let broken = |notes: &[Note]| -> Lines {
            let lines = notes.iter().flat_map(|note| {
                let lines = face.broken(&note.text, high, wide, usize::MAX);
                lines.into_iter().map(|text| Note {
                    text,
                    ink: note.ink,
                })
            });
            lines.collect()
        };
        let below = (self.bottom - self.notes_from()) / (NOTE_HEIGHT * self.unit);
        let room = below.max(1.0) as usize;
        let (mut first, mut rest) = (broken(notes), broken(more));
        if first.len() + rest.len() <= room {
            first.append(&mut rest);
            return vec![first];
        }
        if first.len() + 2 > room {
            first.append(&mut rest);
            rest = std::mem::take(&mut first);
        }
        let most = room.saturating_sub(first.len() + 1).max(1);
        let count = rest.len().div_ceil(most);
        let pages = rest.chunks(most).zip(1..).map(|(lines, number)| {
            let number = Note {
                text: texts.with("page", [("number", number.into()), ("count", count.into())]),
                ink: Ink::Quiet,
            };
            [&first, lines, &[number]].concat()
        });
        pages.collect()
    }

    fn lines(&self, face: &Face, lines: &[Note]) -> Option<Stamp> {
        let unit = self.unit;
        let (high, step) = (NOTE * unit, NOTE_HEIGHT * unit);
        let lines: Vec<_> = lines
            .iter()
            .map(|note| (face.line(&note.text, high, 0.0), note.ink))
            .collect();
        if lines.is_empty() {
            return None;
        }
        let widest = lines
            .iter()
            .fold(0.0, |widest: f32, (line, _)| widest.max(line.width));
        let deep = step * lines.len() as f32;
        let margin = (2.0 * SHADE * unit).ceil();
        let mut stamp = blank(
            self.middle - widest / 2.0 - margin,
            self.notes_from() - margin,
            widest + 2.0 * margin,
            deep + 2.0 * margin,
        )?;
        let shade = rounded(margin, margin, widest, deep, step / 2.0)?;
        fill(&mut stamp.pixmap, &shade, &flat(WHITE), 0.0, 0.0);
        glows(&mut stamp.pixmap, SHADE * unit, [0; 3], SHADED);
        let middle = self.middle - stamp.left as f32;
        let mut baseline = margin + face.baseline(high, step);
        for (line, ink) in lines {
            let colour = match ink {
                Ink::Plain => WHITE,
                Ink::Quiet => QUIET,
                Ink::Troubled => TROUBLED,
            };
            if let Some(path) = &line.path {
                let left = middle - line.width / 2.0;
                fill(&mut stamp.pixmap, path, &flat(colour), left, baseline);
            }
            baseline += step;
        }
        Some(stamp)
    }
}

fn centred(
    face: &Face,
    text: &str,
    high: f32,
    middle: f32,
    baseline: f32,
    colour: [u8; 3],
) -> Option<Stamp> {
    let line = face.line(text, high, 0.0);
    written(line.path?, middle - line.width / 2.0, baseline, colour)
}

fn written(path: Path, left: f32, baseline: f32, colour: [u8; 3]) -> Option<Stamp> {
    let bounds = path.bounds();
    let mut stamp = blank(
        left + bounds.left() - 1.0,
        baseline + bounds.top() - 1.0,
        bounds.width() + 2.0,
        bounds.height() + 2.0,
    )?;
    let (x, y) = (left - stamp.left as f32, baseline - stamp.top as f32);
    fill(&mut stamp.pixmap, &path, &flat(colour), x, y);
    Some(stamp)
}

pub(super) fn blank(left: f32, top: f32, width: f32, height: f32) -> Option<Stamp> {
    let (from_x, from_y) = (left.floor(), top.floor());
    let across = ((left + width).ceil() - from_x).clamp(1.0, 32768.0) as u32;
    let down = ((top + height).ceil() - from_y).clamp(1.0, 8192.0) as u32;
    Some(Stamp {
        left: from_x as i32,
        top: from_y as i32,
        pixmap: Pixmap::new(across, down)?,
    })
}

fn dotted(dots: usize, room: f32, height: f32, unit: f32) -> Option<Path> {
    let (dots, less) = fitted(dots, room, unit);
    let (dot, gap) = (DOT.0 * unit * less, DOT.1 * unit * less);
    let mut path = PathBuilder::new();
    for number in 0..dots {
        let middle = dot / 2.0 + number as f32 * (dot + gap);
        path.push_circle(middle, height / 2.0, dot / 2.0);
    }
    path.finish()
}

fn fitted(dots: usize, room: f32, unit: f32) -> (usize, f32) {
    let step = (DOT.0 + DOT.1) * unit;
    let gap = DOT.1 * unit;
    let most = (room / SMALLEST_DOTS + gap) / step;
    let dots = dots.min(most.floor().max(1.0) as usize);
    let wanted = dots as f32 * step - gap;
    (dots, (room / wanted).clamp(SMALLEST_DOTS, 1.0))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use bach_kit::window::Dots;

    pub const SCREENS: [((u32, u32), f32); 13] = [
        ((1920, 1080), 1.0),
        ((3840, 2160), 2.0),
        ((3840, 2160), 1.0),
        ((1920, 1200), 1.25),
        ((1080, 1920), 1.0),
        ((3440, 1440), 1.0),
        ((1366, 768), 1.0),
        ((1024, 768), 1.0),
        ((800, 600), 1.0),
        ((1024, 768), 3.0),
        ((1280, 720), 2.0),
        ((800, 600), 3.0),
        ((768, 1024), 3.0),
    ];

    fn painter(size: (u32, u32), scale: f32) -> Painter {
        speaking("en_US.UTF-8", size, scale)
    }

    pub fn speaking(language: &str, size: (u32, u32), scale: f32) -> Painter {
        let faces = Rc::new(Faces::built_in().unwrap());
        let texts = Rc::new(Texts::of_the_login(|_| Some(language.into())));
        Painter::new(
            faces,
            texts,
            Rc::new(Backdrop::plain(Tones::BUILT_IN)),
            size,
            scale,
        )
    }

    pub fn note(text: &str, ink: Ink) -> Note {
        Note {
            text: text.to_owned(),
            ink,
        }
    }

    pub fn scene(dots: usize) -> Scene {
        Scene {
            clock: "17:42".to_owned(),
            beside: String::new(),
            date: "Wednesday, 23 December".to_owned(),
            login: None,
            field: Some(Field {
                prompt: "Password".to_owned(),
                typed: Typed::Dots(dots),
                layout: "en".to_owned(),
                refused: false,
                notes: vec![
                    note("Wrong password. Try again.", Ink::Troubled),
                    note("Caps Lock is on", Ink::Plain),
                ],
                more: vec![note("3 wrong passwords since the lock", Ink::Quiet)],
                turn: 0,
                everywhere: false,
            }),
        }
    }

    pub fn field(scene: &mut Scene) -> &mut Field {
        scene.field.as_mut().unwrap()
    }

    pub fn end(area: &Dots) -> (u32, u32) {
        (area.x + area.width, area.y + area.height)
    }

    pub fn inked(picture: &Picture) -> Vec<Dots> {
        let areas = picture.stamps.iter().map(|stamp| {
            let width = stamp.pixmap.width() as usize;
            let dots = stamp.pixmap.data().as_chunks::<4>().0;
            let solid = dots.iter().enumerate().filter(|(_, dot)| dot[3] > 200);
            let places = solid.map(|(at, _)| ((at % width) as i32, (at / width) as i32));
            let places: Vec<_> = places.collect();
            let across = places.iter().map(|place| stamp.left + place.0);
            let down = places.iter().map(|place| stamp.top + place.1);
            let (x, y) = (across.clone().min().unwrap(), down.clone().min().unwrap());
            Dots {
                x: u32::try_from(x).unwrap(),
                y: u32::try_from(y).unwrap(),
                width: (across.max().unwrap() - x + 1) as u32,
                height: (down.max().unwrap() - y + 1) as u32,
            }
        });
        areas.collect()
    }

    #[test]
    fn everything_fits_on_every_screen_and_stands_under_one_another() {
        let clocks = [
            ("17:42", ""),
            ("12:48", "PM"),
            ("10:08", "p. m."),
            ("20 h 48", ""),
        ];
        for ((size, scale), (clock, beside)) in SCREENS
            .into_iter()
            .flat_map(|screen| clocks.map(|clock| (screen, clock)))
        {
            let mut scene = scene(9);
            (scene.clock, scene.beside) = (clock.to_owned(), beside.to_owned());
            let picture = painter(size, scale).picture(&scene);
            let inked = inked(&picture);
            let [clock, date, frame, entry, notes] = inked[..] else {
                panic!("{size:?}: {inked:?}");
            };
            for area in [clock, date, frame, entry, notes] {
                let (right, bottom) = end(&area);
                assert!(right <= size.0 && bottom <= size.1, "{size:?} {area:?}");
            }
            for area in [clock, date, frame, notes] {
                let middle = 2 * area.x + area.width;
                assert!(middle.abs_diff(size.0) < size.0 / 40, "{size:?} {area:?}");
            }
            assert!(end(&clock).1 < date.y && end(&date).1 < frame.y);
            assert!(end(&frame).1 < notes.y);
            assert!(entry.x > frame.x && entry.y > frame.y);
            assert!(end(&entry).0 < end(&frame).0 && end(&entry).1 < end(&frame).1);
        }
    }

    fn long(text: usize) -> Note {
        let words = (0..20).map(|word| format!("word-{text}-{word:02}"));
        let words: Vec<_> = words.collect();
        note(&words.join(" "), Ink::Plain)
    }

    #[test]
    fn all_that_is_said_can_be_read_on_every_screen_if_need_be_page_by_page() {
        let state = note("Wrong password. Try again.", Ink::Troubled);
        let few = [state.clone(), note("Caps Lock is on", Ink::Plain)];
        let many = [state, long(10), long(11), long(12)];
        let screens = SCREENS.into_iter();
        for ((size, scale), is_a_login) in screens.flat_map(|one| [(one, false), (one, true)]) {
            let painter = painter(size, scale);
            let place = FieldPlace::new(&painter.measures, size, is_a_login, Tones::BUILT_IN);
            let pages = |notes: &[Note], texts| {
                let more: Vec<_> = (0..texts).map(long).collect();
                place.pages(&painter.faces.medium, &painter.texts, notes, &more)
            };
            assert!(matches!(&pages(&few, 0)[..], [page] if *page == few));
            for (notes, texts) in [(&few[..], 1), (&few, 9), (&many, 0), (&many, 9)] {
                let pages = pages(notes, texts);
                let count = pages.len();
                let mut seen = Vec::new();
                for (number, page) in (1..).zip(&pages) {
                    let deep = page.len() as f32 * NOTE_HEIGHT * place.unit;
                    assert!(place.notes_from() + deep <= place.bottom + 0.1);
                    assert!(notes.len() > few.len() || page.starts_with(&few));
                    let last = page.last().unwrap();
                    assert!(count == 1 || last.text == format!("{number} of {count}"));
                    let lines = page.iter().filter(|line| line.text.starts_with("word-"));
                    seen.extend(lines.flat_map(|line| line.text.split(' ')));
                }
                let all: Vec<_> = notes.iter().cloned().chain((0..texts).map(long)).collect();
                let all = all.iter().flat_map(|note| note.text.split(' '));
                let all: Vec<_> = all.filter(|word| word.starts_with("word-")).collect();
                let once = seen == all;
                assert!(once || notes.len() > few.len(), "{size:?} {scale}");
                assert!(all.iter().all(|word| seen.contains(word)));
            }
        }
    }

    #[test]
    fn in_hebrew_the_field_starts_on_the_right() {
        let sides = |language, prompt: &str, dots| {
            let painter = speaking(language, (1920, 1080), 1.0);
            let place = FieldPlace::new(&painter.measures, painter.size, false, Tones::BUILT_IN);
            let leftwards = painter.texts.run_leftwards();
            let face = &painter.faces.medium;
            let stamp = place
                .entry(face, prompt, &Typed::Dots(dots), "il", leftwards)
                .unwrap();
            let (across, middle) = (stamp.pixmap.width(), stamp.pixmap.width() / 2);
            let inked = |x: u32| {
                let mut down = 0..stamp.pixmap.height();
                down.any(|y| stamp.pixmap.pixel(x, y).unwrap().alpha() > 0)
            };
            let left = (0..middle).filter(|&x| inked(x)).count();
            let right = (middle..across).filter(|&x| inked(x)).count();
            let first = (0..across).position(inked).unwrap();
            let last = (0..across).rev().position(inked).unwrap();
            assert!(first <= 4 && last <= 4, "{language}: {first} and {last}");
            (left, right)
        };
        for dots in [0, 3] {
            let english = sides("en_US.UTF-8", "Password", dots);
            let hebrew = sides("he_IL.UTF-8", "סיסמה", dots);
            assert!(english.0 > 2 * english.1, "{english:?}");
            assert!(hebrew.1 > 2 * hebrew.0, "{hebrew:?}");
        }
    }

    #[test]
    fn a_page_is_counted_in_the_language_of_the_session() {
        let mail = [note("You have mail", Ink::Plain)];
        let says: Vec<_> = mail.into_iter().chain((0..9).map(long)).collect();
        for (language, second) in [
            ("en_US.UTF-8", "2 of "),
            ("ru_RU.UTF-8", "2 из "),
            ("he_IL.UTF-8", "\u{200f}\u{2068}2\u{2069} מתוך \u{2068}"),
        ] {
            let painter = speaking(language, (1024, 768), 3.0);
            let place = FieldPlace::new(&painter.measures, painter.size, false, Tones::BUILT_IN);
            let pages = place.pages(&painter.faces.medium, &painter.texts, &[], &says);
            assert_eq!(pages[0][0].text, "You have mail");
            let counted = &pages[1].last().unwrap().text;
            assert_eq!(
                counted.trim_end_matches('\u{2069}'),
                format!("{second}{}", pages.len())
            );
        }
    }

    #[test]
    fn a_turn_shows_the_next_page_and_after_the_last_the_first_again() {
        let mut painter = painter((1920, 1080), 1.0);
        let mut scene = scene(0);
        let mut turned = |more: usize, turn| {
            field(&mut scene).more = (0..more).map(long).collect();
            field(&mut scene).turn = turn;
            painter.picture(&scene)
        };
        let one = turned(1, 0);
        assert_eq!(turned(1, 1).changed_since(Some(&one)), []);
        let pages: Vec<_> = (0..4).map(|turn| turned(9, turn)).collect();
        for (turn, page) in pages.iter().enumerate() {
            let next = turned(9, turn as u64 + 1);
            assert!(!next.changed_since(Some(page)).is_empty(), "{turn}");
        }
        let all = pages.iter().map(|page| page.dots(page.whole()));
        let all: Vec<_> = all.collect();
        assert!(all[0] == all[3] && all[0] != all[1] && all[1] != all[2]);
    }

    #[test]
    fn a_key_changes_the_inside_of_the_field_and_nothing_else() {
        let mut painter = painter((1920, 1080), 1.0);
        let one = painter.picture(&scene(1));
        assert_eq!(one.changed_since(None), [one.whole()]);
        assert_eq!(painter.picture(&scene(1)).changed_since(Some(&one)), []);
        let two = painter.picture(&scene(2));
        let changed = two.changed_since(Some(&one));
        let [area] = changed[..] else {
            panic!("{changed:?}");
        };
        assert!(area.width < 440 && area.height < 80, "{area:?}");
    }

    #[test]
    fn a_line_that_gets_shorter_changes_where_it_was_and_where_it_is() {
        let mut painter = painter((1920, 1080), 1.0);
        let mut scene = scene(0);
        let long = painter.picture(&scene);
        field(&mut scene).more.clear();
        let changed = painter.picture(&scene).changed_since(Some(&long));
        assert_eq!(changed.len(), 2);
        assert_ne!(changed.first(), changed.last());
    }

    #[test]
    fn each_letter_adds_one_dot_until_no_more_fit() {
        for unit in [0.4, 0.73, 1.0, 1.13, 2.3] {
            for room in 100_u16..900 {
                let room = f32::from(room) * unit;
                let shown = |dots| fitted(dots, room, unit);
                let (most, smallest) = shown(511);
                for dots in 1..=most {
                    let (shown, less) = shown(dots);
                    assert_eq!(shown, dots, "{room} {unit}");
                    let wide = (dots as f32 * (DOT.0 + DOT.1) - DOT.1) * unit * less;
                    assert!(wide <= room + 0.01, "{room} {unit}: {wide}");
                }
                assert_eq!(shown(most + 1), (most, smallest));
            }
        }
    }

    #[test]
    fn what_changed_is_all_that_differs() {
        let mut painter = painter((1366, 768), 1.0);
        let mut last = painter.picture(&scene(3));
        let mut shown = last.dots(last.whole());
        let mut next = scene(4);
        let changes: [fn(&mut Scene); 7] = [
            |scene| scene.clock = "17:43".to_owned(),
            |scene| scene.beside = "PM".to_owned(),
            |scene| scene.date = "Thursday, 24 December".to_owned(),
            |scene| field(scene).refused = true,
            |scene| field(scene).layout = "ru".to_owned(),
            |scene| field(scene).more.clear(),
            |scene| scene.field = None,
        ];
        for change in changes {
            change(&mut next);
            let picture = painter.picture(&next);
            let areas = picture.changed_since(Some(&last));
            assert!(!areas.is_empty());
            for area in areas {
                let part = picture.dots(area);
                let row = area.width as usize * 4;
                for (y, part) in part.chunks_exact(row).enumerate() {
                    let at = ((area.y as usize + y) * 1366 + area.x as usize) * 4;
                    shown[at..at + row].copy_from_slice(part);
                }
            }
            assert!(shown == picture.dots(picture.whole()));
            last = picture;
        }
    }

    #[test]
    fn a_long_password_stays_in_the_field_and_at_last_adds_no_dot() {
        let mut painter = painter((1920, 1080), 1.0);
        let shown = |painter: &mut Painter, dots| {
            let picture = painter.picture(&scene(dots));
            picture.dots(picture.whole())
        };
        let mut before = shown(&mut painter, 1);
        for dots in [2, 18, 19, 30, 36] {
            let now = shown(&mut painter, dots);
            assert!(now != before, "{dots}");
            before = now;
        }
        let many = shown(&mut painter, 60);
        assert!(many == shown(&mut painter, 511));
    }

    #[test]
    fn a_screen_without_the_field_shows_only_the_clock_and_the_date() {
        let mut painter = painter((1920, 1080), 1.0);
        let mut scene = scene(0);
        scene.field = None;
        assert_eq!(painter.picture(&scene).stamps.len(), 2);
    }

    #[test]
    fn a_strange_size_or_text_is_no_reason_to_fall() {
        for size in [(0, 0), (1, 1), (5, 4000), (4000, 5), (300, 200)] {
            for scale in [0.0, 1.0, 3.75, 1000.0, f32::NAN, f32::INFINITY, -2.0] {
                let mut painter = painter(size, scale);
                let mut scene = scene(511);
                field(&mut scene).layout = "w".repeat(300);
                field(&mut scene).turn = u64::MAX;
                let text = "\u{202e}שלום \0 ".repeat(100);
                field(&mut scene).more.push(note(&text, Ink::Quiet));
                let picture = painter.picture(&scene);
                let bytes = size.0 as usize * size.1 as usize * 4;
                assert_eq!(picture.dots(picture.whole()).len(), bytes);
                field(&mut scene).typed = Typed::Dots(0);
                painter.picture(&scene);
            }
        }
    }
}

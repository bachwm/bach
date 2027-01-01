use bach_kit::look::{Face, Faces, WHITE, fading, fill, flat, glows, rounded};
use bach_locale::{Texts, Value};
use bach_theme::{Colour, Colours, between};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Path, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform,
};

use crate::act::Act;
use crate::talk::Open;

const AROUND: f32 = 40.0;
const EDGE: f32 = 2.0;
const SPREAD: f32 = 12.0;
const SHINES: f32 = 0.45;

const TILE: (f32, f32) = (168.0, 176.0);
const TILE_ROUND: f32 = 22.0;
const TILE_GAP: f32 = 20.0;
const TILE_SEEN: f32 = 0.78;
const RAISED: u8 = 2;
const SIGN: f32 = 44.0;
const SIGN_BOX: f32 = 24.0;
const SIGN_LINE: f32 = 1.6;
const SIGN_TOP: f32 = 36.0;
const NAME_TOP: f32 = 94.0;
const NAME_HIGH: f32 = 26.0;
const NAME_TEXT: f32 = 19.0;
const KEY_TOP: f32 = 128.0;
const KEY_HIGH: f32 = 18.0;
const KEY_TEXT: f32 = 14.0;
const HINT_GAP: f32 = 40.0;
const HINT_HIGH: f32 = 24.0;
const HINT_TEXT: f32 = 17.0;

const WIDE: f32 = 580.0;
const ROUND: f32 = 20.0;
const PAD: f32 = 26.0;
const TITLE_HIGH: f32 = 28.0;
const TITLE_TEXT: f32 = 21.0;
const LINE_HIGH: f32 = 23.0;
const LINE_TEXT: f32 = 16.0;
const LINES_MOST: usize = 4;
const GAP: f32 = 16.0;
const ROW_HIGH: f32 = 56.0;
const ROW_GAP: f32 = 8.0;
const ROW_PAD: f32 = 16.0;
const ROWS_MOST: usize = 4;
const BUTTON_HIGH: f32 = 46.0;
const BUTTON_PAD: f32 = 20.0;
const BUTTON_ROUND: f32 = 12.0;
const BUTTON_TEXT: f32 = 16.0;
const BUTTON_GAP: f32 = 12.0;

type Boxed = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Act(Act),
    GoTo(u64),
    Anyway,
    Back,
}

struct Spot {
    area: Boxed,
    does: Does,
    text: String,
}

struct Said {
    area: Boxed,
    text: String,
    size: f32,
    ink: fn(&Colours) -> Colour,
}

pub struct Panel {
    size: (f32, f32),
    share: f32,
    leftwards: bool,
    card: Option<Boxed>,
    said: Vec<Said>,
    spots: Vec<Spot>,
    hints: Vec<String>,
    pub chosen: usize,
}

pub struct Look {
    pub faces: Faces,
    pub colours: Colours,
}

struct Words {
    title: String,
    text: String,
    rows: Vec<(u64, String)>,
    more: Option<String>,
    go: String,
    anyway: Option<String>,
    back: String,
}

fn counted(texts: &Texts, text: &str, count: usize) -> String {
    texts.with(text, [("count", Value::from(count))])
}

impl Panel {
    pub fn row(texts: &Texts) -> Self {
        let leftwards = texts.run_leftwards();
        let width = 5.0 * TILE.0 + 4.0 * TILE_GAP + 2.0 * AROUND;
        let height = TILE.1 + HINT_GAP + HINT_HIGH + 2.0 * AROUND;
        let spots = Act::ALL.iter().zip(0_u8..).map(|(act, place)| {
            let x = AROUND + f32::from(place) * (TILE.0 + TILE_GAP);
            let x = if leftwards { width - x - TILE.0 } else { x };
            Spot {
                area: [x, AROUND, TILE.0, TILE.1],
                does: Does::Act(*act),
                text: texts.text(act.text()),
            }
        });
        Self {
            size: (width, height),
            share: 1.0,
            leftwards,
            card: None,
            said: Vec::new(),
            spots: spots.collect(),
            hints: Act::ALL.map(|act| texts.text(act.hint())).into(),
            chosen: 0,
        }
    }

    pub fn still_open(act: Act, open: &[Open], texts: &Texts, faces: &Faces) -> Self {
        let rows = open.iter().take(ROWS_MOST).map(|window| {
            let names = [&window.title, &window.app];
            let name = names.into_iter().find(|name| !name.trim().is_empty());
            let name = name.cloned().unwrap_or_else(|| texts.text("no-name"));
            (window.window, name)
        });
        let more = open.len().saturating_sub(ROWS_MOST);
        let words = Words {
            title: counted(texts, "still-open", open.len()),
            text: texts.text(&format!("then-{}", act.text())),
            rows: rows.collect(),
            more: (more > 0).then(|| counted(texts, "and-more", more)),
            go: texts.text("go-to-it"),
            anyway: Some(texts.text(&format!("{}-anyway", act.text()))),
            back: texts.text("stay-here"),
        };
        Self::card(&words, texts.run_leftwards(), faces)
    }

    pub fn somebody_else(act: Act, names: &[String], texts: &Texts, faces: &Faces) -> Self {
        let who = texts.list(names);
        let words = Words {
            title: texts.text("somebody-else"),
            text: texts.with("their-apps", [("who", Value::from(who))]),
            rows: Vec::new(),
            more: None,
            go: String::new(),
            anyway: Some(texts.text(&format!("{}-anyway", act.text()))),
            back: texts.text("go-back"),
        };
        Self::card(&words, texts.run_leftwards(), faces)
    }

    pub fn trouble(act: Act, why: &str, texts: &Texts, faces: &Faces) -> Self {
        let words = Words {
            title: texts.text(&format!("no-{}", act.text())),
            text: why.to_owned(),
            rows: Vec::new(),
            more: None,
            go: String::new(),
            anyway: None,
            back: texts.text("close"),
        };
        Self::card(&words, texts.run_leftwards(), faces)
    }

    fn card(words: &Words, leftwards: bool, faces: &Faces) -> Self {
        let face = &faces.medium;
        let whole = WIDE + 2.0 * AROUND;
        let inner = WIDE - 2.0 * PAD;
        let mirrored = |x: f32, long: f32| if leftwards { whole - x - long } else { x };
        let left = AROUND + PAD;
        let mut said = Vec::new();
        let mut spots = Vec::new();
        let mut y = AROUND + PAD;
        let mut says = |text: String, size, high, ink, y: &mut f32| {
            let area = [left, *y, inner, high];
            said.push(Said {
                area,
                text,
                size,
                ink,
            });
            *y += high;
        };
        for line in face.broken(&words.title, TITLE_TEXT, inner, 2) {
            says(line, TITLE_TEXT, TITLE_HIGH, |colours| colours.text, &mut y);
        }
        y += ROW_GAP;
        let quiet = |colours: &Colours| colours.quiet_text;
        for line in face.broken(&words.text, LINE_TEXT, inner, LINES_MOST) {
            says(line, LINE_TEXT, LINE_HIGH, quiet, &mut y);
        }
        y += GAP;
        let go = face.width(&words.go, BUTTON_TEXT) + 2.0 * BUTTON_PAD;
        for (window, name) in &words.rows {
            let room = inner - go - 2.0 * ROW_PAD;
            let name = face.broken(name, HINT_TEXT, room, 1);
            said.push(Said {
                area: [mirrored(left + ROW_PAD, room), y, room, ROW_HIGH],
                text: name.into_iter().next().unwrap_or_default(),
                size: HINT_TEXT,
                ink: |colours| colours.text,
            });
            let x = left + inner - go;
            spots.push(Spot {
                area: [mirrored(x, go), y, go, ROW_HIGH],
                does: Does::GoTo(*window),
                text: words.go.clone(),
            });
            y += ROW_HIGH + ROW_GAP;
        }
        if let Some(more) = &words.more {
            said.push(Said {
                area: [mirrored(left + ROW_PAD, inner), y, inner, LINE_HIGH],
                text: more.clone(),
                size: LINE_TEXT,
                ink: quiet,
            });
            y += LINE_HIGH + ROW_GAP;
        }
        let mut x = left + inner;
        let mut buttons = Vec::new();
        for (does, text) in [
            (Does::Back, Some(&words.back)),
            (Does::Anyway, words.anyway.as_ref()),
        ] {
            let Some(text) = text else { continue };
            let wide = face.width(text, BUTTON_TEXT) + 2.0 * BUTTON_PAD;
            x -= wide;
            buttons.push(Spot {
                area: [mirrored(x, wide), y, wide, BUTTON_HIGH],
                does,
                text: text.clone(),
            });
            x -= BUTTON_GAP;
        }
        spots.extend(buttons.into_iter().rev());
        y += BUTTON_HIGH + PAD;
        Self {
            size: (whole, y + AROUND),
            share: 1.0,
            leftwards,
            card: Some([AROUND, AROUND, WIDE, y - AROUND]),
            said,
            chosen: spots.len().saturating_sub(1),
            spots,
            hints: Vec::new(),
        }
    }

    pub fn fits(&mut self, (width, height): (u32, u32)) {
        let share = |room: u32, side: f32| room as f32 / side;
        let least = share(width, self.size.0).min(share(height, self.size.1));
        self.share = least.min(1.0);
    }

    pub fn size(&self) -> (u32, u32) {
        let side = |side: f32| (side * self.share).ceil() as u32;
        (side(self.size.0), side(self.size.1))
    }

    pub fn at(&self, (x, y): (f64, f64)) -> Option<Does> {
        let (x, y) = (x as f32 / self.share, y as f32 / self.share);
        let mut spots = self.spots.iter();
        let there = spots.find(|spot| {
            let [left, top, width, height] = spot.area;
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        });
        there.map(|spot| spot.does)
    }

    pub fn does(&self) -> Option<Does> {
        self.spots.get(self.chosen).map(|spot| spot.does)
    }

    pub fn chooses(&mut self, does: Does) {
        let same = self.spots.iter().position(|spot| spot.does == does);
        self.chosen = same.unwrap_or(self.chosen);
    }

    pub fn act_on(&self, key: char) -> Option<Does> {
        let acts = self.spots.iter().map(|spot| spot.does);
        acts.into_iter()
            .find(|does| matches!(does, Does::Act(act) if act.key() == key))
    }

    pub fn steps(&mut self, forward: bool) {
        let count = self.spots.len().max(1);
        let step = if forward { 1 } else { count - 1 };
        self.chosen = (self.chosen + step) % count;
    }

    pub fn is_a_row(&self) -> bool {
        self.card.is_none()
    }

    pub fn runs_leftwards(&self) -> bool {
        self.leftwards
    }

    pub fn paint(&self, look: &Look, unit: f32) -> Option<Pixmap> {
        let (width, height) = self.size();
        let dots = |side: u32| (side as f32 * unit).round().max(1.0) as u32;
        let mut canvas = Canvas {
            pixmap: Pixmap::new(dots(width), dots(height))?,
            unit: unit * self.share,
            look,
        };
        if let Some(card) = self.card {
            canvas.framed(card, ROUND);
        }
        for said in &self.said {
            let ink = (said.ink)(&look.colours);
            let [x, y, width, height] = said.area;
            let long = look.faces.medium.width(&said.text, said.size);
            let x = if self.leftwards { x + width - long } else { x };
            canvas.writes(&said.text, said.size, (x, y, height), ink);
        }
        for (place, spot) in self.spots.iter().enumerate() {
            let chosen = place == self.chosen;
            match spot.does {
                Does::Act(act) => canvas.tile(spot, act, chosen),
                Does::GoTo(_) | Does::Anyway | Does::Back => canvas.button(spot, chosen),
            }
        }
        if let Some(hint) = self.hints.get(self.chosen) {
            let top = AROUND + TILE.1 + HINT_GAP;
            let area = [0.0, top, self.size.0, HINT_HIGH];
            canvas.centred(hint, HINT_TEXT, area, look.colours.soft_text);
        }
        Some(canvas.pixmap)
    }
}

struct Canvas<'a> {
    pixmap: Pixmap,
    unit: f32,
    look: &'a Look,
}

impl Canvas<'_> {
    fn fills(&mut self, area: Boxed, round: f32, colour: Colour, seen: f32) {
        let [x, y, width, height] = area;
        if let Some(path) = rounded(x, y, width, height, round) {
            let mut paint = flat(colour);
            paint.shader.apply_opacity(seen);
            let scaled = Transform::from_scale(self.unit, self.unit);
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, scaled, None);
        }
    }

    fn bright(&mut self, [x, y, width, height]: Boxed, round: f32) {
        if let Some(path) = rounded(x, y, width, height, round) {
            let colours = &self.look.colours;
            let paint = fading([colours.accent, colours.accent_end], x, y, width, height);
            let scaled = Transform::from_scale(self.unit, self.unit);
            self.pixmap
                .fill_path(&path, &paint, FillRule::Winding, scaled, None);
        }
    }

    fn framed(&mut self, area: Boxed, round: f32) {
        let [x, y, width, height] = area;
        let unit = self.unit;
        let dots = |side: f32| ((side + 2.0 * AROUND) * unit).ceil() as u32;
        let shape = rounded(
            AROUND * unit,
            AROUND * unit,
            width * unit,
            height * unit,
            round * unit,
        );
        if let (Some(mut light), Some(shape)) = (Pixmap::new(dots(width), dots(height)), shape) {
            fill(&mut light, &shape, &flat(WHITE), 0.0, 0.0);
            glows(&mut light, SPREAD * unit, self.look.colours.glow, SHINES);
            let at = |side: f32| ((side - AROUND) * unit).round() as i32;
            let paint = PixmapPaint::default();
            let nowhere = Transform::identity();
            self.pixmap
                .draw_pixmap(at(x), at(y), light.as_ref(), &paint, nowhere, None);
        }
        self.bright(area, round);
        let inner = [x + EDGE, y + EDGE, width - 2.0 * EDGE, height - 2.0 * EDGE];
        self.fills(inner, round - EDGE, self.look.colours.card, 1.0);
    }

    fn writes(&mut self, text: &str, size: f32, (x, y, high): (f32, f32, f32), ink: Colour) {
        let face = &self.look.faces.medium;
        let line = face.line(text, size * self.unit, 0.0);
        if let Some(path) = line.path {
            let y = (y + face.baseline(size, high)) * self.unit;
            fill(&mut self.pixmap, &path, &flat(ink), x * self.unit, y);
        }
    }

    fn centred(&mut self, text: &str, size: f32, area: Boxed, ink: Colour) {
        let [x, y, width, height] = area;
        let face: &Face = &self.look.faces.medium;
        let shown = face.broken(text, size, width, 1);
        for text in shown {
            let x = x + (width - face.width(&text, size)) / 2.0;
            self.writes(&text, size, (x, y, height), ink);
        }
    }

    fn tile(&mut self, spot: &Spot, act: Act, chosen: bool) {
        let colours = self.look.colours;
        if chosen {
            self.framed(spot.area, TILE_ROUND);
        } else {
            let raised = between(colours.card, colours.text, RAISED);
            self.fills(spot.area, TILE_ROUND, raised, TILE_SEEN);
        }
        let [x, y, width, _] = spot.area;
        let at = (x + (width - SIGN) / 2.0, y + SIGN_TOP);
        self.sign(act, at, colours.text);
        let across = |top: f32, high: f32| [x + EDGE, y + top, width - 2.0 * EDGE, high];
        let name = across(NAME_TOP, NAME_HIGH);
        self.centred(&spot.text, NAME_TEXT, name, colours.text);
        let key = act.key().to_ascii_uppercase().to_string();
        let area = across(KEY_TOP, KEY_HIGH);
        self.centred(&key, KEY_TEXT, area, colours.quiet_text);
    }

    fn button(&mut self, spot: &Spot, chosen: bool) {
        let colours = self.look.colours;
        let [x, y, width, height] = spot.area;
        let off = (height - BUTTON_HIGH) / 2.0;
        let area = [x, y + off, width, BUTTON_HIGH];
        let ink = if chosen {
            self.bright(area, BUTTON_ROUND);
            colours.on_accent
        } else {
            let raised = between(colours.card, colours.text, RAISED);
            self.fills(area, BUTTON_ROUND, raised, 1.0);
            colours.text
        };
        self.centred(&spot.text, BUTTON_TEXT, area, ink);
    }

    fn sign(&mut self, act: Act, (x, y): (f32, f32), ink: Colour) {
        let stroke = Stroke {
            width: SIGN_LINE,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let share = SIGN / SIGN_BOX;
        let at = Transform::from_scale(self.unit, self.unit)
            .pre_translate(x, y)
            .pre_scale(share, share);
        if let Some(path) = sign(act) {
            self.pixmap
                .stroke_path(&path, &flat(ink), &stroke, at, None);
        }
    }
}

fn sign(act: Act) -> Option<Path> {
    let mut path = PathBuilder::new();
    let mut line = |points: &[(f32, f32)]| {
        for (place, (x, y)) in points.iter().enumerate() {
            if place == 0 {
                path.move_to(*x, *y);
            } else {
                path.line_to(*x, *y);
            }
        }
    };
    match act {
        Act::Lock => {
            line(&[(6.0, 11.0), (18.0, 11.0), (18.0, 20.0), (6.0, 20.0)]);
            path.close();
            path.move_to(8.5, 11.0);
            path.line_to(8.5, 7.5);
            path.cubic_to(8.5, 2.83, 15.5, 2.83, 15.5, 7.5);
            path.line_to(15.5, 11.0);
        }
        Act::LogOut => {
            line(&[(10.0, 4.0), (5.0, 4.0), (5.0, 20.0), (10.0, 20.0)]);
            line(&[(14.5, 8.0), (18.5, 12.0), (14.5, 16.0)]);
            line(&[(18.5, 12.0), (9.5, 12.0)]);
        }
        Act::Sleep => {
            path.move_to(19.5, 14.5);
            path.cubic_to(12.6, 17.0, 6.9, 11.4, 9.5, 4.5);
            path.cubic_to(3.9, 6.5, 2.4, 13.5, 6.5, 17.6);
            path.cubic_to(10.6, 21.7, 17.5, 20.1, 19.5, 14.5);
            path.close();
        }
        Act::Restart => {
            line(&round((12.0, 12.0), 7.5, 0.0, 314.0));
            line(&[(19.5, 3.5), (19.5, 7.5), (15.5, 7.5)]);
        }
        Act::ShutDown => {
            line(&[(12.0, 3.0), (12.0, 12.0)]);
            line(&round((12.0, 12.4), 8.0, -45.0, 225.0));
        }
    }
    path.finish()
}

fn round(middle: (f32, f32), radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    const STEPS: u8 = 60;
    let at = |step: u8| {
        let turned = from + (to - from) * f32::from(step) / f32::from(STEPS);
        let (down, across) = turned.to_radians().sin_cos();
        (middle.0 + across * radius, middle.1 + down * radius)
    };
    (0..=STEPS).map(at).collect()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn texts(language: &str) -> Texts {
        let language = format!("{language}.UTF-8");
        Texts::of_the_logout(|name| (name == "LC_ALL").then(|| OsString::from(&language)))
    }

    fn open(count: u64) -> Vec<Open> {
        let window = |window| Open {
            window,
            title: format!("a very long name of a window that has no end {window}").repeat(3),
            app: String::new(),
        };
        (0..count).map(window).collect()
    }

    #[test]
    fn the_menu_begins_with_lock_and_goes_round() {
        let mut row = Panel::row(&texts("en_US"));
        assert_eq!(row.does(), Some(Does::Act(Act::Lock)));
        row.steps(false);
        assert_eq!(row.does(), Some(Does::Act(Act::ShutDown)));
        row.steps(true);
        assert_eq!(row.does(), Some(Does::Act(Act::Lock)));
        assert_eq!(row.act_on('l'), Some(Does::Act(Act::LogOut)));
        assert_eq!(row.act_on('x'), None);
    }

    #[test]
    fn what_loses_work_is_never_chosen_by_itself() {
        let faces = Faces::built_in().unwrap();
        let texts = texts("en_US");
        for act in [Act::LogOut, Act::Restart, Act::ShutDown] {
            let still = Panel::still_open(act, &open(9), &texts, &faces);
            let somebody = Panel::somebody_else(act, &["kid".into()], &texts, &faces);
            let trouble = Panel::trouble(act, "because", &texts, &faces);
            for card in [still, somebody, trouble] {
                assert_eq!(card.does(), Some(Does::Back));
                assert_eq!(card.act_on(act.key()), None);
            }
        }
    }

    #[test]
    fn everything_stays_inside_in_every_language_and_a_click_hits_what_is_drawn() {
        let faces = Faces::built_in().unwrap();
        for language in ["en_US", "ru_RU", "he_IL"] {
            let texts = texts(language);
            for act in [Act::LogOut, Act::Restart, Act::ShutDown] {
                let mut panels = [
                    Panel::row(&texts),
                    Panel::still_open(act, &open(9), &texts, &faces),
                    Panel::somebody_else(act, &["kid".into()], &texts, &faces),
                    Panel::trouble(act, &"why ".repeat(90), &texts, &faces),
                ];
                for panel in &mut panels {
                    panel.fits((500, 400));
                    let (width, height) = panel.size();
                    assert!(width <= 500 && height <= 400, "{width} {height}");
                    for spot in &panel.spots {
                        let [x, y, wide, high] = spot.area;
                        assert!(x >= AROUND && x + wide <= panel.size.0 - AROUND);
                        assert!(y >= AROUND && y + high <= panel.size.1 - AROUND);
                        let middle =
                            |from: f32, long: f32| f64::from((from + long / 2.0) * panel.share);
                        let at = (middle(x, wide), middle(y, high));
                        assert_eq!(panel.at(at), Some(spot.does));
                    }
                    assert_eq!(panel.at((0.0, 0.0)), None);
                }
            }
        }
    }
}

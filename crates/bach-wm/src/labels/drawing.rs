use bach_locale::Texts;
use bach_look::{Face, Faces, fading, fill, flat, rounded};
use bach_signs::{Ink, Sign, draws};
use bach_theme::{Colour, Colours, between};
use bach_wm_model::Layout;
use bach_wm_model::tags::CardTag;
use tiny_skia::{LineCap, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

use super::ONE;
use super::field::Text;

pub const CARD_AT: (i32, i32) = (0, -27);
pub const WINDOW_AT: (i32, i32) = (MARGIN as i32, -32);

const MARGIN: f32 = 6.0;
const BADGE: f32 = 26.0;
const BADGE_ROUND: f32 = 8.0;
const EDGE: f32 = 5.0;
const ICON: f32 = 16.0;
const GAP: f32 = 7.0;
const END: f32 = 10.0;
const TEXT: f32 = 13.0;
const WITH_NAME: u32 = 118;
const WITH_TITLE: u32 = 190;
const LIFTED: u8 = 2;
const SEEN: f32 = 0.95;
const UNLIT: f32 = 0.25;

pub const FIELD_AT: (i32, i32) = (20, 16);
pub const FIELD_SIZE: (u32, u32) = (480, 44);
const FIELD_ROUND: f32 = 14.0;
const FIELD_END: f32 = 20.0;
const FIELD_GAP: f32 = 12.0;
const FIELD_EDGE: f32 = 1.5;
const FIELD_TEXT: f32 = 17.0;
const FIELD_SEEN: f32 = 0.94;
const GLASS: f32 = 18.0;
const FAINT: f32 = 0.16;

const BOX: f32 = 22.0;
const BOX_ROUND: f32 = 7.0;
const NAME: f32 = 15.0;
const NAME_GAP: f32 = 10.0;
const NAME_MOST: f32 = 340.0;

#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub faces: &'a Faces,
    pub texts: &'a Texts,
    pub colours: Colours,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Card {
        number: u32,
        name: String,
        here: bool,
    },
    Window {
        sign: Sign,
        text: String,
        here: bool,
        lit: bool,
    },
    Field(Text),
}

pub struct Picture {
    pub pixels: Pixmap,
    pub width: u32,
    pub height: u32,
}

pub fn card(tag: &CardTag, texts: &Texts) -> Shown {
    let given = tag.name.as_deref().unwrap_or_default();
    let plain = |letter: &char| !matches!(letter, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..);
    let given: String = given.chars().filter(plain).collect();
    let given = given.split_whitespace().collect::<Vec<_>>().join(" ");
    let layout = match tag.layout {
        _ if tag.empty => "new-workspace",
        Layout::Dwindle => "dwindle",
        Layout::Master => "master",
        Layout::Scrolling => "scrolling",
    };
    let name = if given.is_empty() {
        texts.text(layout)
    } else {
        given
    };
    Shown::Card {
        number: tag.number,
        name,
        here: tag.here,
    }
}

pub fn text(faces: &Faces, (app_id, title): (&str, &str), width: u32) -> String {
    if width <= WITH_NAME {
        return String::new();
    }
    let mut text = called(app_id);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = known(&faces.medium, &title);
    let named = text.to_lowercase();
    text = bach_locale::piece(&text).into_owned();
    if width > WITH_TITLE && !title.is_empty() && title.to_lowercase() != named {
        if !text.is_empty() {
            text.push_str(", ");
        }
        text.push_str(&bach_locale::piece(&title));
    }
    let most = width as f32 - 2.0 * MARGIN - EDGE - ICON - GAP - END;
    let mut lines = faces.medium.broken(&text, TEXT, most, 1).into_iter();
    lines.next().unwrap_or_default()
}

fn known(face: &Face, title: &str) -> String {
    let all = title.chars().filter(|letter| !letter.is_whitespace());
    let all = all.count();
    let known: String = title.chars().filter(|letter| face.has(*letter)).collect();
    let words: Vec<&str> = known.split_whitespace().collect();
    let left = words.iter().map(|word| word.chars().count()).sum::<usize>();
    if left * 4 >= all * 3 {
        words.join(" ")
    } else {
        String::new()
    }
}

fn called(app_id: &str) -> String {
    let app_id = app_id.trim();
    if app_id.starts_with("chrome-") && app_id.contains("__") {
        return "Chrome".to_string();
    }
    let parts: Vec<&str> = app_id.split('.').filter(|part| !part.is_empty()).collect();
    let name = match parts.as_slice() {
        [.., before, last] if ["app", "client", "desktop"].contains(last) => before,
        [_, _, .., last] => last,
        _ => app_id,
    };
    let words = name.split(['-', '_']).filter(|word| !word.is_empty());
    let name = words.collect::<Vec<_>>().join(" ");
    let mut letters = name.chars().filter(|letter| !letter.is_control());
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

pub fn drawn(look: Look<'_>, shown: &Shown, scale: u32) -> Option<Picture> {
    let Look { faces, colours, .. } = look;
    let grows = scale as f32 / ONE as f32;
    match shown {
        Shown::Card { number, name, here } => {
            let digits = number.to_string();
            let face = &faces.medium;
            let wide = (face.width(&digits, TEXT) + 10.0).max(BOX);
            let name = face.broken(name, NAME, NAME_MOST, 1).pop();
            let name = name.unwrap_or_default();
            let whole = wide + NAME_GAP + face.width(&name, NAME);
            let mut picture = Picture::new(whole, BOX, grows)?;
            let behind = match here {
                true => fading(
                    [colours.accent, colours.accent_end],
                    0.0,
                    0.0,
                    wide * grows,
                    BOX * grows,
                ),
                false => flat(between(colours.chosen, colours.text, LIFTED)),
            };
            picture.boxed((wide, BOX), BOX_ROUND, &behind, grows);
            let number = if *here {
                colours.on_accent
            } else {
                colours.soft_text
            };
            let at = (wide - face.width(&digits, TEXT)) / 2.0;
            picture.written(face, &digits, (at, TEXT), number, grows);
            let named = if *here {
                colours.text
            } else {
                colours.soft_text
            };
            picture.written(face, &name, (wide + NAME_GAP, NAME), named, grows);
            Some(picture)
        }
        Shown::Field(text) => field(look, text, grows),
        Shown::Window {
            sign,
            text,
            here,
            lit,
        } => {
            let face = &faces.medium;
            let after = match text.is_empty() {
                true => EDGE,
                false => GAP + face.width(text, TEXT) + END,
            };
            let mut picture = Picture::new(EDGE + ICON + after, BADGE, grows)?;
            let (behind, ink) = match here {
                true => (flat(colours.soft_text), colours.background),
                false => (see_through(colours.card, SEEN), colours.soft_text),
            };
            picture.boxed((EDGE + ICON + after, BADGE), BADGE_ROUND, &behind, grows);
            picture.signed(face, sign, ink, grows);
            let at = EDGE + ICON + GAP;
            picture.written(face, text, (at, TEXT), ink, grows);
            if !lit {
                picture.fades(UNLIT);
            }
            Some(picture)
        }
    }
}

fn field(look: Look<'_>, text: &Text, grows: f32) -> Option<Picture> {
    let Look {
        faces,
        texts,
        colours,
    } = look;
    let face = &faces.medium;
    let (width, height) = FIELD_SIZE;
    let (whole, high) = (width as f32, height as f32);
    let found = match text.found {
        None => String::new(),
        Some(0) => texts.text("no-window"),
        Some(found) => texts.with("windows", [("count", found.into())]),
    };
    let known = |text: &&String| text.chars().all(|letter| face.has(letter));
    let typed = Some(&text.typed).filter(known).unwrap_or(&text.keys);
    let counted = match found.is_empty() {
        true => 0.0,
        false => FIELD_GAP + face.width(&found, NAME),
    };
    let start = FIELD_END + GLASS + FIELD_GAP;
    let most = whole - start - counted - FIELD_END;
    let mut said = typed.as_str();
    while face.width(said, FIELD_TEXT) > most {
        let mut letters = said.chars();
        letters.next()?;
        said = letters.as_str();
    }
    let asks = texts.text("type-to-find");
    let (said, ink) = match typed.is_empty() {
        true => (asks.as_str(), colours.quiet_text),
        false => (said, colours.text),
    };
    let long = face.width(said, FIELD_TEXT);
    let wide = (start + long + counted + FIELD_END).min(whole);
    let mut picture = Picture::new(whole, high, grows)?;
    let behind = see_through(colours.card, FIELD_SEEN);
    let leftwards = texts.run_leftwards();
    let from = |x: f32, width: f32| if leftwards { whole - x - width } else { x };
    picture.boxed_at(from(0.0, wide), (wide, high), FIELD_ROUND, &behind, grows);
    let edge = match typed.is_empty() {
        true => see_through(colours.text, FAINT),
        false => flat(colours.accent),
    };
    picture.edged(from(0.0, wide), (wide, high), &edge, grows);
    let glass = (from(FIELD_END, GLASS), (high - GLASS) / 2.0);
    picture.glass(glass, colours.quiet_text, grows);
    picture.written(face, said, (from(start, long), FIELD_TEXT), ink, grows);
    let at = from(start + long + FIELD_GAP, face.width(&found, NAME));
    picture.written(face, &found, (at, NAME), colours.quiet_text, grows);
    Some(picture)
}

fn see_through(color: [u8; 3], seen: f32) -> Paint<'static> {
    let mut paint = flat(color);
    paint.shader.apply_opacity(seen);
    paint
}

impl Picture {
    fn new(width: f32, height: f32, grows: f32) -> Option<Picture> {
        let (width, height) = (width.ceil(), height.ceil());
        let dots = |side: f32| (side * grows).round().max(1.0) as u32;
        Some(Picture {
            pixels: Pixmap::new(dots(width), dots(height))?,
            width: width as u32,
            height: height as u32,
        })
    }

    fn boxed(&mut self, size: (f32, f32), round: f32, paint: &Paint, grows: f32) {
        self.boxed_at(0.0, size, round, paint, grows);
    }

    fn boxed_at(
        &mut self,
        left: f32,
        (width, height): (f32, f32),
        round: f32,
        paint: &Paint,
        grows: f32,
    ) {
        let path = rounded(
            left * grows,
            0.0,
            width * grows,
            height * grows,
            round * grows,
        );
        if let Some(path) = path {
            fill(&mut self.pixels, &path, paint, 0.0, 0.0);
        }
    }

    fn edged(&mut self, left: f32, (width, height): (f32, f32), paint: &Paint, grows: f32) {
        let half = FIELD_EDGE / 2.0;
        let path = rounded(
            (left + half) * grows,
            half * grows,
            (width - FIELD_EDGE) * grows,
            (height - FIELD_EDGE) * grows,
            (FIELD_ROUND - half) * grows,
        );
        self.lined(path, FIELD_EDGE, paint, grows);
    }

    fn glass(&mut self, (x, y): (f32, f32), ink: Colour, grows: f32) {
        let at = |share: f32| share * GLASS / 24.0;
        let mut path = PathBuilder::new();
        path.push_circle(x + at(10.5), y + at(10.5), at(7.0));
        path.move_to(x + at(15.7), y + at(15.7));
        path.line_to(x + at(21.0), y + at(21.0));
        let to = Transform::from_scale(grows, grows);
        let path = path.finish().and_then(|path| path.transform(to));
        self.lined(path, at(2.2), &flat(ink), grows);
    }

    fn lined(&mut self, path: Option<Path>, width: f32, paint: &Paint, grows: f32) {
        let stroke = Stroke {
            width: width * grows,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        if let Some(path) = path {
            let to = Transform::identity();
            self.pixels.stroke_path(&path, paint, &stroke, to, None);
        }
    }

    fn fades(&mut self, share: f32) {
        for part in self.pixels.data_mut() {
            *part = (f32::from(*part) * share).round() as u8;
        }
    }

    fn written(
        &mut self,
        face: &Face,
        text: &str,
        (x, size): (f32, f32),
        color: [u8; 3],
        grows: f32,
    ) {
        let down = face.baseline(size, self.height as f32) * grows;
        if let Some(path) = face.line(text, size * grows, 0.0).path {
            let (x, down) = ((x * grows).round(), down.round());
            fill(&mut self.pixels, &path, &flat(color), x, down);
        }
    }

    fn signed(&mut self, face: &Face, sign: &Sign, ink: [u8; 3], grows: f32) {
        if let Sign::Letters(letters) = sign {
            let wide = face.width(letters, TEXT);
            let size = TEXT * (ICON / wide.max(1.0)).min(1.0);
            let at = EDGE + (ICON - face.width(letters, size)) / 2.0;
            self.written(face, letters, (at, size), ink, grows);
            return;
        }
        let [red, green, blue] = ink.map(|part| f32::from(part) / 255.0);
        let corner = (f64::from(EDGE), f64::from(EDGE));
        let place = (corner, f64::from(ICON));
        let to = Transform::from_scale(grows, grows);
        let ink = Ink::Of([red, green, blue, 1.0]);
        draws(&mut self.pixels, sign, place, ink, to);
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = self.pixels.data().to_vec();
        for dot in bytes.as_chunks_mut::<4>().0 {
            dot.swap(0, 2);
        }
        bytes
    }
}

#[cfg(test)]
mod tests;

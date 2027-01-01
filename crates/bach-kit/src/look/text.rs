use std::iter;

use harfrust::{Buffer, Direction, Font, ShapeOptions, ShaperFont, shape};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{Path, PathBuilder};
use unicode_bidi::{BidiClass, ParagraphBidiInfo, bidi_class, get_base_direction};

const LIGHT: &[u8] = include_bytes!("../../font/Manrope-Light.ttf");
const MEDIUM: &[u8] = include_bytes!("../../font/Manrope-Medium.ttf");
const HEBREW_LIGHT: &[u8] = include_bytes!("../../font/Heebo-Hebrew-Light.ttf");
const HEBREW_MEDIUM: &[u8] = include_bytes!("../../font/Heebo-Hebrew-Medium.ttf");
const UNKNOWN: char = '?';
const MORE: char = '…';
const TO_THE_RIGHT: char = '\u{200e}';
const TO_THE_LEFT: char = '\u{200f}';
const PIECE_RIGHTWARDS: char = '\u{2066}';
const PIECE_LEFTWARDS: char = '\u{2067}';
const PIECE: char = '\u{2068}';
const PIECE_ENDS: char = '\u{2069}';
pub const LONGEST: usize = 400;

pub struct Faces {
    pub light: Face,
    pub medium: Face,
}

impl Faces {
    pub fn built_in() -> Option<Self> {
        Some(Self {
            light: Face::open(LIGHT, HEBREW_LIGHT)?,
            medium: Face::open(MEDIUM, HEBREW_MEDIUM)?,
        })
    }
}

struct Cut {
    shaped: Font,
    drawn: FontRef<'static>,
}

struct Placed<'a> {
    cut: &'a Cut,
    glyph: GlyphId,
    from: usize,
    left: f32,
    right: f32,
    leftwards: bool,
    x: f32,
    y: f32,
}

struct Run<'a> {
    cut: &'a Cut,
    leftwards: bool,
    letters: Vec<(usize, char)>,
}

pub struct Face {
    own: Cut,
    hebrew: Cut,
    ascent: f32,
    descent: f32,
}

pub struct Line {
    pub path: Option<Path>,
    pub width: f32,
}

struct Pen {
    path: PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.y - y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.y - y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path
            .quad_to(self.x + cx, self.y - cy, self.x + x, self.y - y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.path.cubic_to(
            self.x + ax,
            self.y - ay,
            self.x + bx,
            self.y - by,
            self.x + x,
            self.y - y,
        );
    }

    fn close(&mut self) {
        self.path.close();
    }
}

impl Cut {
    fn open(bytes: &'static [u8]) -> Option<Self> {
        Some(Self {
            shaped: Font::new(bytes, 0)?,
            drawn: FontRef::new(bytes).ok()?,
        })
    }

    fn has(&self, letter: char) -> bool {
        self.drawn.charmap().map(letter).is_some()
    }
}

impl Face {
    fn open(own: &'static [u8], hebrew: &'static [u8]) -> Option<Self> {
        let own = Cut::open(own)?;
        let metrics = own.drawn.metrics(Size::new(1.0), LocationRef::default());
        Some(Self {
            own,
            hebrew: Cut::open(hebrew)?,
            ascent: metrics.ascent,
            descent: -metrics.descent,
        })
    }

    pub fn baseline(&self, size: f32, height: f32) -> f32 {
        (height - (self.ascent + self.descent) * size) / 2.0 + self.ascent * size
    }

    pub fn has(&self, letter: char) -> bool {
        letter.is_whitespace() || steers(letter) || self.own.has(letter) || self.hebrew.has(letter)
    }

    pub fn draws(&self, text: &str) -> bool {
        text.chars().all(|letter| self.has(letter))
    }

    fn known(&self, text: &str) -> String {
        text.chars()
            .map(|letter| match letter {
                letter if letter.is_control() || letter.is_whitespace() => ' ',
                letter if self.has(letter) => letter,
                _ => UNKNOWN,
            })
            .collect()
    }

    fn runs(&self, text: &str) -> Vec<Run<'_>> {
        if text.is_empty() {
            return Vec::new();
        }
        let order = ParagraphBidiInfo::new(text, None);
        let (levels, turns) = order.visual_runs(0..text.len());
        let mut runs = Vec::new();
        for turn in turns {
            let leftwards = levels.get(turn.start).is_some_and(|level| level.is_rtl());
            let mut parts: Vec<Run<'_>> = Vec::new();
            let mut last = None;
            let start = turn.start;
            let letters = text.get(turn).unwrap_or_default().char_indices();
            for (at, letter) in letters.filter(|(_, letter)| !steers(*letter)) {
                let own = self.own.has(letter);
                match parts.last_mut().filter(|_| last == Some(own)) {
                    Some(part) => part.letters.push((start + at, letter)),
                    None => parts.push(Run {
                        cut: if own { &self.own } else { &self.hebrew },
                        leftwards,
                        letters: vec![(start + at, letter)],
                    }),
                }
                last = Some(own);
            }
            if leftwards {
                parts.reverse();
            }
            runs.append(&mut parts);
        }
        runs
    }

    fn placed(&self, text: &str, size: f32, spacing: f32) -> (Vec<Placed<'_>>, f32) {
        let mut placed = Vec::new();
        let mut at = 0.0;
        for run in self.runs(&self.known(text)) {
            let cut = run.cut;
            let mut buffer = Buffer::new();
            for (at, letter) in run.letters {
                buffer.push(letter.into(), at as u32);
            }
            buffer.set_direction(if run.leftwards {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            buffer.guess_segment_properties();
            let shaper = ShaperFont::new(&cut.shaped);
            if shape(&shaper, &mut buffer, ShapeOptions::default()).is_err() {
                return (Vec::new(), 0.0);
            }
            let unit = size / f32::from(cut.shaped.units_per_em().max(1));
            for (info, position) in iter::zip(buffer.glyph_infos(), buffer.glyph_positions()) {
                let right = at + position.x_advance as f32 * unit;
                placed.push(Placed {
                    cut,
                    glyph: GlyphId::new(info.glyph_id),
                    from: info.cluster as usize,
                    left: at,
                    right,
                    leftwards: run.leftwards,
                    x: at + position.x_offset as f32 * unit,
                    y: -(position.y_offset as f32 * unit),
                });
                at = right + spacing;
            }
        }
        let width = if placed.is_empty() { 0.0 } else { at - spacing };
        (placed, width)
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.placed(text, size, 0.0).1
    }

    pub fn caret(&self, text: &str, size: f32, after: usize) -> f32 {
        let known = self.known(text);
        let letters = text.get(..after).unwrap_or(text).chars().count();
        let before = letters.checked_sub(1);
        let at = known.char_indices().nth(before.unwrap_or(0));
        let Some((at, _)) = at else { return 0.0 };
        let (placed, _) = self.placed(text, size, 0.0);
        let from = placed
            .iter()
            .map(|one| one.from)
            .filter(|from| *from <= at)
            .max();
        let mut around = placed.iter().filter(|one| Some(one.from) == from);
        let Some(first) = around.next() else {
            return 0.0;
        };
        let (left, right) = around.fold((first.left, first.right), |(left, right), one| {
            (left.min(one.left), right.max(one.right))
        });
        if first.leftwards == before.is_some() {
            left
        } else {
            right
        }
    }

    pub fn line(&self, text: &str, size: f32, spacing: f32) -> Line {
        let (glyphs, width) = self.placed(text, size, spacing);
        let mut pen = Pen {
            path: PathBuilder::new(),
            x: 0.0,
            y: 0.0,
        };
        for placed in glyphs {
            (pen.x, pen.y) = (placed.x, placed.y);
            let Some(outline) = placed.cut.drawn.outline_glyphs().get(placed.glyph) else {
                continue;
            };
            let settings = DrawSettings::unhinted(Size::new(size), LocationRef::default());
            if outline.draw(settings, &mut pen).is_err() {
                return Line { path: None, width };
            }
        }
        Line {
            path: pen.path.finish(),
            width,
        }
    }

    fn fits(&self, text: &str, wide: impl Fn(&str) -> bool) -> usize {
        let (mut fits, mut beyond) = (0, text.chars().count());
        while beyond - fits > 1 {
            let tried = fits.midpoint(beyond);
            if wide(first(text, tried)) {
                beyond = tried;
            } else {
                fits = tried;
            }
        }
        fits
    }

    pub fn broken(&self, text: &str, size: f32, width: f32, most: usize) -> Vec<String> {
        let wide = |text: &str| self.width(text, size) > width;
        let mut lines: Vec<String> = Vec::new();
        let text = first(text, LONGEST);
        for word in text.split_whitespace() {
            let longer = lines.last().map(|line| format!("{line} {word}"));
            if let Some(longer) = longer.filter(|longer| lines.len() >= most || !wide(longer)) {
                lines.pop();
                lines.push(longer);
                continue;
            }
            let mut rest = word;
            while !rest.is_empty() {
                let whole = lines.len() + 1 >= most || !wide(rest);
                let letters = if whole {
                    LONGEST
                } else {
                    self.fits(rest, wide).max(1)
                };
                let line = first(rest, letters);
                lines.push(line.to_owned());
                rest = rest.get(line.len()..).unwrap_or_default();
            }
        }
        if let Some(last) = lines.last_mut().filter(|last| wide(last)) {
            let fits = self.fits(last, |text| wide(&shortened(text)));
            *last = shortened(first(last, fits));
        }
        steered(text, lines)
    }
}

fn steers(letter: char) -> bool {
    matches!(
        letter,
        TO_THE_RIGHT | TO_THE_LEFT | PIECE_RIGHTWARDS..=PIECE_ENDS
    )
}

pub fn steered(whole: &str, mut lines: Vec<String>) -> Vec<String> {
    let leftwards = runs_leftwards(whole);
    let mut pieces = pieces(whole).into_iter();
    let mut open: Vec<char> = Vec::new();
    for line in &mut lines {
        let mut text: String = open.iter().collect();
        for letter in line.chars() {
            let letter = match letter {
                PIECE_RIGHTWARDS..=PIECE => pieces.next().unwrap_or(letter),
                _ => letter,
            };
            match letter {
                PIECE_RIGHTWARDS..=PIECE => open.push(letter),
                PIECE_ENDS => drop(open.pop()),
                _ => {}
            }
            text.push(letter);
        }
        if runs_leftwards(&text) != leftwards {
            text.insert(0, if leftwards { TO_THE_LEFT } else { TO_THE_RIGHT });
        }
        *line = text;
    }
    lines
}

fn pieces(whole: &str) -> Vec<char> {
    let mut pieces: Vec<char> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for letter in whole.chars() {
        let runs = match bidi_class(letter) {
            BidiClass::L => PIECE_RIGHTWARDS,
            BidiClass::R | BidiClass::AL => PIECE_LEFTWARDS,
            BidiClass::FSI | BidiClass::LRI | BidiClass::RLI => {
                open.push(pieces.len());
                pieces.push(letter);
                continue;
            }
            BidiClass::PDI => {
                open.pop();
                continue;
            }
            _ => continue,
        };
        let inside = open.last().and_then(|at| pieces.get_mut(*at));
        if let Some(piece) = inside.filter(|piece| **piece == PIECE) {
            *piece = runs;
        }
    }
    for piece in pieces.iter_mut().filter(|piece| **piece == PIECE) {
        *piece = PIECE_RIGHTWARDS;
    }
    pieces
}

pub fn unsteered(text: &str) -> String {
    text.chars().filter(|letter| !steers(*letter)).collect()
}

pub fn runs_leftwards(text: &str) -> bool {
    get_base_direction(text) == unicode_bidi::Direction::Rtl
}

fn first(text: &str, letters: usize) -> &str {
    let end = text.char_indices().nth(letters).map(|(at, _)| at);
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}

fn shortened(text: &str) -> String {
    format!("{}{MORE}", text.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces() -> Faces {
        Faces::built_in().expect("the fonts come with the program")
    }

    #[test]
    fn a_line_is_as_wide_as_its_letters_and_grows_with_its_size() {
        let faces = faces();
        let small = faces.medium.line("Password", 18.0, 0.0);
        let large = faces.medium.line("Password", 36.0, 0.0);
        assert!((78.0..84.0).contains(&small.width), "{}", small.width);
        assert!((large.width - 2.0 * small.width).abs() < 0.1);
        let bounds = small.path.expect("letters have a shape").bounds();
        assert!(bounds.left() >= 0.0 && bounds.right() <= small.width);
        assert!(bounds.top() < -10.0 && bounds.bottom() < 6.0);
    }

    #[test]
    fn a_letter_that_the_font_does_not_have_is_shown_as_a_question_mark() {
        let faces = faces();
        assert_eq!(faces.medium.known("Ко́стя שלום\u{7}!"), "Ко?стя שלום !");
        assert_eq!(faces.medium.known("سلام \u{202e}abc"), "???? ?abc");
        assert!(faces.medium.draws("четверг,\u{202f}24 декабря"));
        assert!(faces.medium.draws("\u{200f}יום חמישי, \u{2068}24\u{2069}"));
        assert!(!faces.medium.draws("الخميس"));
    }

    fn order(face: &Face, text: &str) -> String {
        let runs = face.runs(&face.known(text)).into_iter();
        let letters = runs.flat_map(|mut run| {
            if run.leftwards {
                run.letters.reverse();
            }
            run.letters
        });
        letters.map(|(_, letter)| letter).collect()
    }

    #[test]
    fn hebrew_runs_from_right_to_left_and_what_stands_in_it_does_not() {
        let face = faces().medium;
        for (text, seen) in [
            ("Password: 30", "Password: 30"),
            ("שלום", "םולש"),
            ("יום שישי, 25 בדצמבר", "רבמצדב 25 ,ישיש םוי"),
            ("Dell U2720Q", "Dell U2720Q"),
            ("מסך Dell U2720Q כבוי.", ".יובכ Dell U2720Q ךסמ"),
            ("Caps Lock פעיל", "Caps Lock ליעפ"),
            ("\u{200f}Caps Lock פעיל", "ליעפ Caps Lock"),
            ("\u{2068}Dell 4K\u{2069} פעיל", "ליעפ Dell 4K"),
            ("Monitor \u{2068}מסך 2\u{2069} is on", "Monitor 2 ךסמ is on"),
            ("\u{200f}סוללה: \u{2068}15%\u{2069}", "15% :הללוס"),
            ("Delete \u{2068}2 בית\u{2069}?", "Delete תיב 2?"),
            ("Delete \u{2068}בית 2\u{2069}?", "Delete 2 תיב?"),
        ] {
            assert_eq!(order(&face, text), seen, "{text}");
        }
    }

    #[test]
    fn a_caret_stands_after_the_letter_before_it() {
        let face = faces().medium;
        let at = |text: &str, letters: usize| {
            let after = text
                .char_indices()
                .nth(letters)
                .map_or(text.len(), |(at, _)| at);
            face.caret(text, 20.0, after)
        };
        let near = |one: f32, other: f32| assert!((one - other).abs() < 0.6, "{one} and {other}");
        assert_eq!(at("", 0), 0.0);
        near(at("Desk", 0), 0.0);
        near(at("Desk", 2), face.width("De", 20.0));
        near(at("Desk", 4), face.width("Desk", 20.0));
        let all = face.width("שלום", 20.0);
        near(at("שלום", 0), all);
        near(at("שלום", 1), all - face.width("ש", 20.0));
        near(at("שלום", 4), 0.0);
        near(at("\u{200f}שלום", 5), 0.0);
        near(at("Dell שלום", 5), face.width("Dell ", 20.0));
        near(at("Dell שלום", 9), face.width("Dell ", 20.0));
        near(at("שלום Dell", 9), face.width("Dell", 20.0));
        assert!(at("של\u{5bc}ום", 3) < at("של\u{5bc}ום", 1));
    }

    #[test]
    fn hebrew_letters_have_shapes_and_marks_that_steer_have_no_width() {
        let face = faces().medium;
        let word = face.line("שלום", 20.0, 0.0);
        let bounds = word.path.expect("letters have a shape").bounds();
        assert!((30.0..50.0).contains(&word.width), "{}", word.width);
        assert!(bounds.left() >= 0.0 && bounds.right() <= word.width);
        assert!((-16.0..-13.0).contains(&bounds.top()), "{bounds:?}");
        let marked = face.width("\u{200f}\u{2068}שלום\u{2069}", 20.0);
        assert!((marked - word.width).abs() < 0.01);
        let nothing = face.line("\u{200f}\u{2068}\u{2069}", 20.0, 3.0);
        assert!(nothing.path.is_none() && nothing.width == 0.0);
    }

    #[test]
    fn no_mixture_of_letters_and_marks_loses_a_letter_or_breaks_anything() {
        let face = faces().medium;
        let letters: Vec<char> =
            "אם ab7,.([{)]}-+%\u{5bc}\u{200e}\u{200f}\u{2066}\u{2067}\u{2068}\u{2069}\u{202e}😀ا"
                .chars()
                .collect();
        let mut seed = 7_u64;
        let mut next = |most: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        for _ in 0..800 {
            let length = next(24);
            let text: String = (0..length).map(|_| letters[next(letters.len())]).collect();
            let known = face.known(&text);
            let runs = face.runs(&known).into_iter();
            let mut seen: Vec<char> = runs
                .flat_map(|run| run.letters)
                .map(|(_, letter)| letter)
                .collect();
            let mut given: Vec<char> = known.chars().filter(|letter| !steers(*letter)).collect();
            seen.sort_unstable();
            given.sort_unstable();
            assert_eq!(seen, given, "{text:?}");
            let width = face.width(&text, 16.0);
            for (after, _) in text.char_indices() {
                assert!(
                    (-0.1..=width + 0.1).contains(&face.caret(&text, 16.0, after)),
                    "{text:?}"
                );
            }
            let lines = face.broken(&text, 16.0, 40.0, 3);
            assert!(
                lines.len() <= 3 && face.line(&text, 16.0, 0.0).width >= 0.0,
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_bracket_in_hebrew_is_turned_around() {
        let face = faces().medium;
        let open = face.placed("(", 20.0, 0.0).0[0].glyph;
        let close = face.placed(")", 20.0, 0.0).0[0].glyph;
        let hebrew = face.placed("(א)", 20.0, 0.0).0;
        let glyphs: Vec<_> = hebrew.iter().map(|placed| placed.glyph).collect();
        assert_eq!((glyphs[0], glyphs[2]), (open, close));
    }

    #[test]
    fn each_line_of_a_broken_text_runs_as_the_whole_text_does() {
        let face = faces().medium;
        let text = "המסך Dell U2720Q מחובר עכשיו";
        let lines = face.broken(text, 16.0, 1.0 + face.width("U2720Q מחובר", 16.0), 9);
        assert!(lines.len() > 1, "{lines:?}");
        assert!(lines.iter().all(|line| runs_leftwards(line)), "{lines:?}");
        assert!(lines.iter().any(|line| line.starts_with(TO_THE_LEFT)));
        let english = face.broken("Monitor מסך is on", 16.0, 1.0, 1);
        assert!(!runs_leftwards(&english[0]));
        let english = face.broken(
            "The screen מסך is on",
            16.0,
            face.width("The screen", 16.0),
            9,
        );
        assert!(
            english.iter().all(|line| !runs_leftwards(line)),
            "{english:?}"
        );
        assert!(english.iter().any(|line| line.starts_with(TO_THE_RIGHT)));
    }

    #[test]
    fn a_piece_that_goes_on_in_the_next_line_keeps_its_direction() {
        let face = faces().medium;
        let seen = |text: &str| -> Vec<String> {
            let lines = face.broken(text, 16.0, 1.0, usize::MAX);
            assert!(lines.len() > 1);
            let whole = text.split(' ').map(str::to_owned).collect();
            let lines = steered(text, whole);
            lines.iter().map(|line| order(&face, line)).collect()
        };
        let path = "\u{200f}לא: \u{2068}read /etc/pam.d: (os 13)\u{2069} כן";
        assert_eq!(
            seen(path),
            [":אל", "read", "/etc/pam.d:", "(os", "13)", "ןכ"]
        );
        let nested = "\u{200f}א \u{2068}Dell \u{2068}/מסך /2\u{2069} /4K\u{2069} /ב";
        assert_eq!(seen(nested), ["א", "Dell", "ךסמ/", "2/", "/4K", "ב/"]);
        let late = "Delete \u{2068}38 21 בית\u{2069}?";
        let width = face.width("Delete 38 21", 16.0) + 1.0;
        let lines = face.broken(late, 16.0, width, 2);
        let lines: Vec<String> = lines.iter().map(|line| order(&face, line)).collect();
        assert_eq!(lines, ["Delete 21 38", "תיב?"]);
        let english = "Delete \u{2068}בית (2\u{2069} (now)?";
        assert_eq!(seen(english), ["Delete", "תיב", "2(", "(now)?"]);
    }

    #[test]
    fn a_text_without_letters_has_no_shape_and_no_width() {
        let faces = faces();
        let nothing = faces.light.line("", 176.0, -8.8);
        assert!(nothing.path.is_none() && nothing.width == 0.0);
        assert!(faces.medium.broken(" \n ", 16.0, 300.0, 3).is_empty());
    }

    #[test]
    fn a_long_text_is_broken_between_words_and_cut_on_its_last_line() {
        let faces = faces();
        let text = "The account is locked because of too many failed logins, wait ten minutes";
        let all = faces.medium.broken(text, 16.0, 300.0, 3);
        assert_eq!(all.join(" "), text);
        assert!(
            all.iter()
                .all(|line| faces.medium.width(line, 16.0) <= 300.0)
        );
        let two = faces.medium.broken(&text.repeat(20), 16.0, 300.0, 2);
        assert_eq!(two.len(), 2);
        assert!(two.last().is_some_and(|line| line.ends_with(MORE)));
        assert!(
            two.iter()
                .all(|line| faces.medium.width(line, 16.0) <= 300.0)
        );
    }

    #[test]
    fn a_word_that_is_longer_than_a_line_goes_on_in_the_next_one() {
        let faces = faces();
        let broken = |text: &str, most| faces.medium.broken(text, 16.0, 300.0, most);
        let fit = |lines: &[String]| {
            lines
                .iter()
                .all(|line| faces.medium.width(line, 16.0) <= 300.0)
        };
        let path = "/a-folder/ж€".repeat(16);
        let text = format!("There is no {path} here");
        let whole = broken(&text, usize::MAX);
        assert!(fit(&whole) && whole.len() > 3, "{whole:?}");
        assert_eq!(whole.concat().replace(' ', ""), text.replace(' ', ""));
        let two = broken(&"w".repeat(5000), 2);
        assert!(fit(&two) && two.len() == 2, "{two:?}");
        assert!(two[1].ends_with(MORE) && !two[0].ends_with(MORE));
        let one = broken(&path, 1);
        assert!(fit(&one) && one.len() == 1 && one[0].ends_with(MORE));
        assert_eq!(faces.medium.broken("Wait", 16.0, 1.0, usize::MAX).len(), 4);
    }
}

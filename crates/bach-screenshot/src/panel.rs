use std::rc::Rc;

use bach_kit::look::Faces;
use bach_theme::between;
use tiny_skia::Pixmap;

use crate::draw::{AROUND, Canvas, Look};
use crate::pick::Area;

const HIGH: f32 = 118.0;
const LEAST: f32 = 368.0;
const PAD: f32 = 11.0;
const ROUND: f32 = 20.0;
const OFF: f64 = 14.0;
const TABLET: (f32, f32) = (117.0, 72.0);
const ON_ITS_SIDE: f32 = TABLET.1 / TABLET.0;
const TABLET_ROUND: f32 = 11.0;
const BODY: f32 = 0.12;
const FEELS: (f32, f32) = (105.0, 60.0);
const FEELS_ROUND: f32 = 5.0;
const FEELS_EDGE: f32 = 1.5;
const TINT: u8 = 3;
const ARROW: [[(f32, f32); 2]; 3] = [
    [(0.0, 9.0), (0.0, -9.0)],
    [(-6.0, -3.0), (0.0, -9.0)],
    [(6.0, -3.0), (0.0, -9.0)],
];
const ARROW_WIDE: f32 = 2.0;
const GAP: f32 = 12.0;
const NAME_TEXT: f32 = 14.0;
const NAME_HIGH: f32 = 22.0;
const BUTTON_HIGH: f32 = 44.0;
const BUTTON_ROUND: f32 = 12.0;
const BUTTON_TEXT: f32 = 14.0;
const BUTTON_PAD: f32 = 14.0;
const BUTTON_GAP: f32 = 6.0;
const EDGE: f32 = 1.5;
const RESTS: f32 = 0.08;
const LIT: f32 = 0.16;
const HINT_TEXT: f32 = 13.0;
const HINT_HIGH: f32 = 20.0;

type Boxed = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Active,
    Rotate,
    Save,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stands {
    pub active: bool,
    pub under: Option<Press>,
    pub unit: f32,
}

pub struct Words {
    pub name: String,
    pub active: String,
    pub rotate: String,
    pub save: String,
    pub hint: String,
}

pub struct Panel {
    words: Words,
    leftwards: bool,
    wide: f32,
    body: Boxed,
    feels: Boxed,
    quarters: usize,
    spots: [(Press, Boxed); 3],
    drawn: Option<(Stands, Rc<Pixmap>)>,
}

fn inside([x, y, wide, high]: Boxed, edge: f32) -> Boxed {
    [x + edge, y + edge, wide - 2.0 * edge, high - 2.0 * edge]
}

impl Panel {
    pub fn new(faces: &Faces, words: Words, leftwards: bool) -> Self {
        let face = &faces.medium;
        let button = |text: &str| face.width(text, BUTTON_TEXT) + 2.0 * BUTTON_PAD;
        let (active, rotate) = (button(&words.active), button(&words.rotate));
        let begins = PAD + TABLET.0 + GAP;
        let turns = begins + active + BUTTON_GAP;
        let after = turns + rotate + BUTTON_GAP;
        let buttons = after + button(&words.save) + PAD;
        let hint = face.width(&words.hint, HINT_TEXT) + 2.0 * PAD;
        let wide = buttons.max(hint).max(LEAST);
        let name = face.broken(&words.name, NAME_TEXT, wide - PAD - begins, 1);
        let top = PAD + TABLET.1 - BUTTON_HIGH;
        let placed = |x: f32, long: f32| {
            let x = if leftwards { wide - x - long } else { x };
            [x, top, long, BUTTON_HIGH]
        };
        Self {
            words: Words {
                name: name.into_iter().next().unwrap_or_default(),
                ..words
            },
            leftwards,
            wide,
            body: Boxed::default(),
            feels: Boxed::default(),
            quarters: 0,
            spots: [
                (Press::Active, placed(begins, active)),
                (Press::Rotate, placed(turns, rotate)),
                (Press::Save, placed(after, wide - PAD - after)),
            ],
            drawn: None,
        }
    }

    pub fn lies(&mut self, ratio: f64, quarters: usize) {
        let ratio = ratio as f32;
        let turned = |(wide, high): (f32, f32)| {
            if quarters % 2 == 1 {
                (high * ON_ITS_SIDE, wide * ON_ITS_SIDE)
            } else {
                (wide, high)
            }
        };
        let placed = |(wide, high): (f32, f32)| {
            let x = PAD + (TABLET.0 - wide) / 2.0;
            let x = if self.leftwards {
                self.wide - x - wide
            } else {
                x
            };
            [x, PAD + (TABLET.1 - high) / 2.0, wide, high]
        };
        let room = turned(FEELS);
        let across = room.0.min(room.1 * ratio).max(1.0);
        let (body, feels) = (turned(TABLET), (across, (across / ratio).max(1.0)));
        (self.body, self.feels) = (placed(body), placed(feels));
        self.quarters = quarters;
        self.drawn = None;
    }

    pub fn corner(&self, (wide, high): (f64, f64), taken: Option<Area>) -> (f64, f64) {
        let own = (f64::from(self.wide), f64::from(HIGH));
        let x = ((wide - own.0) / 2.0).max(0.0);
        let is_free = |y: f64| {
            let there = Area {
                x,
                y,
                width: own.0,
                height: own.1,
            };
            taken.is_none_or(|taken| taken.within(there).is_none())
        };
        let below = high - own.1 - OFF;
        let above = !is_free(below) && is_free(OFF);
        (x, if above { OFF } else { below })
    }

    pub fn holds(&self, (x, y): (f64, f64)) -> bool {
        (0.0..f64::from(self.wide)).contains(&x) && (0.0..f64::from(HIGH)).contains(&y)
    }

    pub fn at(&self, (x, y): (f64, f64)) -> Option<Press> {
        let (x, y) = (x as f32, y as f32);
        let mut spots = self.spots.iter();
        let there = spots.find(|(_, [left, top, wide, high])| {
            (*left..left + wide).contains(&x) && (*top..top + high).contains(&y)
        });
        there.map(|(press, _)| *press)
    }

    pub fn on_the_tablet(&self, share: (f64, f64)) -> (f64, f64) {
        let [x, y, wide, high] = self.feels.map(f64::from);
        (x + share.0 * wide, y + share.1 * high)
    }

    pub fn paint(&mut self, look: &Look, stands: Stands) -> Option<Rc<Pixmap>> {
        if let Some((before, drawn)) = &self.drawn
            && *before == stands
        {
            return Some(Rc::clone(drawn));
        }
        let (face, colours) = (&look.faces.medium, look.colours);
        let (wide, high) = (self.wide + 2.0 * AROUND, HIGH + 2.0 * AROUND);
        let mut canvas = Canvas::new(wide, high, stands.unit, colours)?;
        let at = |[x, y, wide, high]: Boxed| [x + AROUND, y + AROUND, wide, high];
        let begins = |x: f32, long: f32| {
            let x = if self.leftwards {
                self.wide - x - long
            } else {
                x
            };
            x + AROUND
        };
        canvas.glass(at([0.0, 0.0, self.wide, HIGH]), ROUND);
        canvas.boxed(at(self.body), TABLET_ROUND, BODY);
        canvas.bright(at(self.feels), FEELS_ROUND);
        let feels = inside(at(self.feels), FEELS_EDGE);
        let tint = between(colours.background, colours.accent, TINT);
        canvas.coloured(feels, FEELS_ROUND - FEELS_EDGE, tint);
        let [x, y, wide, high] = feels;
        let placed = |way: (f32, f32)| {
            let turns = 0..self.quarters;
            let way = turns.fold(way, |(across, down), _| (-down, across));
            (x + wide / 2.0 + way.0, y + high / 2.0 + way.1)
        };
        for [from, to] in ARROW {
            canvas.stroke(placed(from), placed(to), ARROW_WIDE, colours.text);
        }
        let name = &self.words.name;
        let left = begins(PAD + TABLET.0 + GAP, face.width(name, NAME_TEXT));
        let down = AROUND + PAD + face.baseline(NAME_TEXT, NAME_HIGH);
        canvas.writes(face, name, NAME_TEXT, (left, down), colours.text);
        for (press, place) in self.spots {
            let place = at(place);
            let (text, ink) = match press {
                Press::Active => (&self.words.active, colours.text),
                Press::Rotate => (&self.words.rotate, colours.text),
                Press::Save => (&self.words.save, colours.on_accent),
            };
            let is_on = press == Press::Active && stands.active;
            if press == Press::Save || is_on {
                canvas.bright(place, BUTTON_ROUND);
            }
            if press != Press::Save {
                let inner = inside(place, if is_on { EDGE } else { 0.0 });
                let seen = if stands.under == Some(press) {
                    LIT
                } else {
                    RESTS
                };
                canvas.coloured(inner, BUTTON_ROUND - EDGE, colours.background);
                canvas.boxed(inner, BUTTON_ROUND - EDGE, seen);
            }
            let [x, y, wide, high] = place;
            let left = x + (wide - face.width(text, BUTTON_TEXT)) / 2.0;
            let down = y + face.baseline(BUTTON_TEXT, high);
            canvas.writes(face, text, BUTTON_TEXT, (left, down), ink);
        }
        let hint = &self.words.hint;
        let left = AROUND + (self.wide - face.width(hint, HINT_TEXT)) / 2.0;
        let top = PAD + TABLET.1 + (HIGH - 2.0 * PAD - TABLET.1 - HINT_HIGH);
        let down = AROUND + top + face.baseline(HINT_TEXT, HINT_HIGH);
        canvas.writes(face, hint, HINT_TEXT, (left, down), colours.quiet_text);
        let drawn = Rc::new(canvas.done());
        self.drawn = Some((stands, Rc::clone(&drawn)));
        Some(drawn)
    }
}

#[cfg(test)]
mod tests;

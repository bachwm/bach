use bach_kit::look::{DARK, Face, WHITE, fill, flat, rounded};
use tiny_skia::{Paint, Stroke, Transform};

use super::icons::Icon;
use super::painter::blank;
use super::picture::Stamp;

const MARGIN: f32 = 32.0;
const HIGH: f32 = 48.0;
const ROUND: f32 = 14.0;
const INSIDE: f32 = 18.0;
const GAP: f32 = 10.0;
const APART: f32 = 24.0;
const TEXT: f32 = 16.0;
const ICON: f32 = 20.0;
const WIDEST: f32 = 320.0;
const RING: f32 = 3.0;
const ROW: f32 = 44.0;
const ROW_ROUND: f32 = 10.0;
const FRAME: f32 = 6.0;
const EDGE: f32 = 1.0;
const ROUNDED: f32 = 2.0;
const DIM: u8 = 148;
const DENSE: u8 = 240;
const LIT: [u8; 3] = [0x3a, 0x46, 0x55];
const LIT_ALPHA: u8 = 190;
const ROW_LIT: u8 = 36;
const EDGE_ALPHA: u8 = 40;

pub const KEPT_FREE: f32 = MARGIN + HIGH + 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Session,
    Choice(usize),
    Sleep,
    Restart,
    PowerOff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub titles: Vec<String>,
    pub chosen: usize,
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Login {
    pub name: String,
    pub session: String,
    pub list: Option<List>,
    pub powers: [String; 3],
    pub lit: Option<Spot>,
    pub focus: Option<Spot>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Place {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub spot: Spot,
    pub place: Place,
    text: String,
    icon: Option<Icon>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    place: Place,
    rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    number: usize,
    title: String,
    place: Place,
    lit: bool,
    chosen: bool,
}

pub struct Around<'a> {
    face: &'a Face,
    size: (f32, f32),
    unit: f32,
    leftwards: bool,
    buttons: Vec<Button>,
}

impl<'a> Around<'a> {
    pub fn new(
        face: &'a Face,
        login: &Login,
        size: (f32, f32),
        unit: f32,
        leftwards: bool,
    ) -> Self {
        let [sleep, restart, off] = &login.powers;
        let session = face.broken(&login.session, TEXT, WIDEST, 1).join(" ");
        let wanted = [
            (Spot::Session, session, None),
            (Spot::Sleep, sleep.clone(), Some(Icon::Moon)),
            (Spot::Restart, restart.clone(), Some(Icon::Around)),
            (Spot::PowerOff, off.clone(), Some(Icon::Power)),
        ];
        let wide = |(_, text, icon): &(Spot, String, Option<Icon>)| {
            let icon = icon.map_or(0.0, |_| ICON + GAP);
            2.0 * INSIDE + icon + face.width(text, TEXT)
        };
        let all = wanted.iter().map(wide).sum::<f32>() + 2.0 * (MARGIN + GAP) + APART;
        let unit = unit.min(size.0 / all);
        let mut around = Self {
            face,
            size,
            unit,
            leftwards,
            buttons: Vec::new(),
        };
        let y = size.1 - (MARGIN + HIGH) * unit;
        let mut right = size.0 - MARGIN * unit;
        for (spot, text, icon) in wanted.into_iter().rev() {
            if text.is_empty() {
                continue;
            }
            let width = wide(&(spot, text.clone(), icon)) * unit;
            let x = if spot == Spot::Session {
                MARGIN * unit
            } else {
                right - width
            };
            right = x - GAP * unit;
            let place = around.turned(x, y, width, HIGH * unit);
            around.buttons.push(Button {
                spot,
                place,
                text,
                icon,
            });
        }
        around
    }

    fn turned(&self, x: f32, y: f32, width: f32, height: f32) -> Place {
        let x = if self.leftwards {
            self.size.0 - x - width
        } else {
            x
        };
        Place {
            x: x.round(),
            y: y.round(),
            width: width.round(),
            height: height.round(),
        }
    }

    pub fn buttons(&self) -> &[Button] {
        &self.buttons
    }

    pub fn panel(&self, login: &Login, before: Option<usize>) -> Option<Panel> {
        let list = login.list.as_ref()?;
        let unit = self.unit;
        let most = self.size.0 - 2.0 * MARGIN * unit;
        let besides = 2.0 * (INSIDE + FRAME) + GAP + ICON;
        let widest = list.titles.iter().map(|title| self.face.width(title, TEXT));
        let width = widest.fold(0.0, f32::max).min(WIDEST) + besides;
        let width = (width * unit).min(most);
        let bottom = self.size.1 - (MARGIN + HIGH + GAP) * unit;
        let room = (bottom - (MARGIN + 2.0 * FRAME) * unit) / (ROW * unit);
        let shown = list.titles.len().min(room.max(1.0) as usize);
        let last = list.titles.len() - shown;
        let first = match before {
            None => list.at.saturating_sub(shown / 2),
            Some(before) => before.min(list.at).max((list.at + 1).saturating_sub(shown)),
        };
        let first = first.min(last);
        let height = (shown as f32 * ROW + 2.0 * FRAME) * unit;
        let (x, y) = (MARGIN * unit, bottom - height);
        let titles = list.titles.iter().enumerate().skip(first).take(shown);
        let rows = titles.zip(0_u16..).map(|((number, title), at)| Row {
            number,
            title: title.clone(),
            place: self.turned(
                x + FRAME * unit,
                y + (FRAME + f32::from(at) * ROW) * unit,
                width - 2.0 * FRAME * unit,
                ROW * unit,
            ),
            lit: number == list.at,
            chosen: number == list.chosen,
        });
        let rows = rows.collect();
        Some(Panel {
            place: self.turned(x, y, width, height),
            rows,
        })
    }

    pub fn button(&self, button: &Button, lit: bool, focused: bool) -> Option<Stamp> {
        let unit = self.unit;
        let place = button.place;
        let margin = (2.0 * RING * unit).ceil() + 1.0;
        let mut stamp = blank(
            place.x - margin,
            place.y - margin,
            place.width + 2.0 * margin,
            place.height + 2.0 * margin,
        )?;
        let shape = rounded(margin, margin, place.width, place.height, ROUND * unit)?;
        let ground = if lit {
            clear(LIT, LIT_ALPHA)
        } else {
            clear(DARK, DIM)
        };
        fill(&mut stamp.pixmap, &shape, &ground, 0.0, 0.0);
        let thin = (EDGE * unit).max(1.0);
        let edge = rounded(
            margin + thin / 2.0,
            margin + thin / 2.0,
            place.width - thin,
            place.height - thin,
            ROUND * unit - thin / 2.0,
        )?;
        stamp.strokes(&edge, &clear(WHITE, EDGE_ALPHA), thin);
        if focused {
            let out = RING * unit;
            let ring = rounded(
                margin - out,
                margin - out,
                place.width + 2.0 * out,
                place.height + 2.0 * out,
                ROUND * unit + out,
            )?;
            stamp.strokes(&ring, &flat(WHITE), RING * unit);
        }
        let mut from = margin + INSIDE * unit;
        if let Some(icon) = button.icon {
            let side = ICON * unit;
            let x = self.inside(&stamp, from, side);
            let y = margin + (place.height - side) / 2.0;
            fill(&mut stamp.pixmap, &icon.drawn(side)?, &flat(WHITE), x, y);
            from += side + GAP * unit;
        }
        self.writes(&mut stamp, &button.text, from, margin, place.height);
        Some(stamp)
    }

    fn inside(&self, stamp: &Stamp, from: f32, width: f32) -> f32 {
        if self.leftwards {
            stamp.pixmap.width() as f32 - from - width
        } else {
            from
        }
    }

    fn writes(&self, stamp: &mut Stamp, text: &str, from: f32, top: f32, high: f32) {
        let size = TEXT * self.unit;
        let line = self.face.line(text, size, 0.0);
        if let Some(path) = &line.path {
            let x = self.inside(stamp, from, line.width);
            let baseline = top + self.face.baseline(size, high);
            fill(&mut stamp.pixmap, path, &flat(WHITE), x, baseline);
        }
    }

    pub fn list(&self, panel: &Panel) -> Option<Stamp> {
        let unit = self.unit;
        let Place {
            x,
            y,
            width,
            height,
        } = panel.place;
        let mut stamp = blank(x, y, width, height)?;
        let round = (ROW_ROUND + FRAME) * unit;
        let shape = rounded(0.0, 0.0, width, height, round)?;
        fill(&mut stamp.pixmap, &shape, &clear(DARK, DENSE), 0.0, 0.0);
        let thin = (EDGE * unit).max(1.0);
        let half = thin / 2.0;
        let edge = rounded(half, half, width - thin, height - thin, round - half)?;
        stamp.strokes(&edge, &clear(WHITE, EDGE_ALPHA), thin);
        for row in &panel.rows {
            let (left, top) = (row.place.x - x, row.place.y - y);
            let (width, height) = (row.place.width, row.place.height);
            if row.lit {
                let shape = rounded(left, top, width, height, ROW_ROUND * unit)?;
                fill(&mut stamp.pixmap, &shape, &clear(WHITE, ROW_LIT), 0.0, 0.0);
            }
            let from = (FRAME + INSIDE) * unit;
            let side = ICON * unit;
            let room = width - (2.0 * INSIDE + GAP) * unit - side;
            let fits = room.max(0.0) + ROUNDED;
            let title = self.face.broken(&row.title, TEXT * unit, fits, 1);
            self.writes(&mut stamp, &title.join(" "), from, top, height);
            if row.chosen {
                let x = self.inside(&stamp, from + room + GAP * unit, side);
                let icon = Icon::Chosen.drawn(side)?;
                let y = top + (height - side) / 2.0;
                fill(&mut stamp.pixmap, &icon, &flat(WHITE), x, y);
            }
        }
        Some(stamp)
    }
}

impl Panel {
    pub fn spots(&self) -> impl Iterator<Item = (Spot, Place)> + '_ {
        self.rows
            .iter()
            .map(|row| (Spot::Choice(row.number), row.place))
    }

    pub fn first(&self) -> Option<usize> {
        self.rows.first().map(|row| row.number)
    }

    pub fn place(&self) -> Place {
        self.place
    }
}

impl Stamp {
    fn strokes(&mut self, path: &tiny_skia::Path, paint: &Paint<'_>, width: f32) {
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(path, paint, &stroke, Transform::identity(), None);
    }
}

fn clear([red, green, blue]: [u8; 3], alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(red, green, blue, alpha);
    paint
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::super::backdrop::{Backdrop, SHARED_BYTES};
    use super::super::painter::tests::{SCREENS, end, field, inked, note, scene, speaking};
    use super::super::painter::{Ink, Scene, Typed};
    use super::super::picture::Picture;
    use super::*;
    use bach_kit::window::Dots;

    type Change = fn(&mut Login);

    const POWERS: [Spot; 3] = [Spot::Sleep, Spot::Restart, Spot::PowerOff];
    const LANGUAGES: [&str; 3] = ["en_US.UTF-8", "ru_RU.UTF-8", "he_IL.UTF-8"];

    fn logs_in(language: &str) -> Scene {
        let texts = bach_locale::Texts::of_the_login(|_| Some(language.into()));
        let mut scene = scene(5);
        scene.login = Some(Login {
            name: "Kim O'Hara".to_owned(),
            session: texts.with("session", [("name", "Plasma (Wayland)".into())]),
            list: None,
            powers: ["sleep", "restart", "shut-down"].map(|name| texts.text(name)),
            lit: None,
            focus: None,
        });
        scene
    }

    fn login(scene: &mut Scene) -> &mut Login {
        scene.login.as_mut().unwrap()
    }

    fn opens(scene: &mut Scene, sessions: usize, at: usize) {
        login(scene).list = Some(List {
            titles: (0..sessions).map(|one| format!("Session {one}")).collect(),
            chosen: 0,
            at,
        });
    }

    fn found(picture: &Picture, spot: Spot) -> Dots {
        let size = picture.size();
        let mut found: Option<Dots> = None;
        for y in (0..size.1).step_by(2) {
            for x in (0..size.0).step_by(2) {
                if picture.spot(x as f32, y as f32) == Some(spot) {
                    let area = found.get_or_insert(Dots {
                        x,
                        y,
                        width: 0,
                        height: 0,
                    });
                    area.width = area.width.max(x + 1 - area.x);
                    area.height = y + 1 - area.y;
                }
            }
        }
        found.unwrap()
    }

    fn apart(one: &Dots, other: &Dots) -> bool {
        end(one).0 <= other.x
            || end(other).0 <= one.x
            || end(one).1 <= other.y
            || end(other).1 <= one.y
    }

    #[test]
    fn a_login_fits_on_every_screen_in_every_language() {
        for ((size, scale), language) in SCREENS
            .into_iter()
            .flat_map(|screen| LANGUAGES.map(|language| (screen, language)))
        {
            let mut painter = speaking(language, size, scale);
            let mut scene = logs_in(language);
            for number in 0..9 {
                let text = format!("The system says something, and this is part {number} of it");
                field(&mut scene).more.push(note(&text, Ink::Plain));
            }
            let picture = painter.picture(&scene);
            let inked = inked(&picture);
            let [clock, date, frame, entry, notes, name, ..] = inked[..] else {
                panic!("{size:?}: {inked:?}");
            };
            let screen = format!("{size:?} {scale} {language}");
            assert!(end(&clock).1 < date.y && end(&date).1 <= name.y, "{screen}");
            assert!(
                end(&name).1 < frame.y && end(&frame).1 < notes.y,
                "{screen}"
            );
            assert!(!apart(&frame, &entry), "{screen}");
            assert!((2 * name.x + name.width).abs_diff(size.0) < size.0 / 40);
            let [first, others @ ..] =
                [Spot::Session, POWERS[0], POWERS[1], POWERS[2]].map(|spot| found(&picture, spot));
            for (number, button) in [&first].into_iter().chain(&others).enumerate() {
                let (right, bottom) = end(button);
                assert!(right < size.0 && bottom < size.1, "{screen}");
                assert!(end(&notes).1 <= button.y, "{screen}: {notes:?} {button:?}");
                let mut before = [&first].into_iter().chain(&others).take(number);
                assert!(before.all(|other| apart(other, button)), "{screen}");
            }
            let starts = if language.starts_with("he") {
                first.x > size.0 / 2
            } else {
                first.x < size.0 / 2
            };
            assert!(starts, "{screen}");
        }
    }

    #[test]
    fn the_session_that_the_keys_are_at_is_always_on_the_list_and_can_be_clicked() {
        for (size, scale) in SCREENS {
            let mut painter = speaking("en_US.UTF-8", size, scale);
            let mut scene = logs_in("en_US.UTF-8");
            for (sessions, at) in [(1, 0), (3, 2), (64, 0), (64, 31), (64, 63)] {
                opens(&mut scene, sessions, at);
                let picture = painter.picture(&scene);
                let row = found(&picture, Spot::Choice(at));
                let button = found(&picture, Spot::Session);
                assert!(row.height > 4 && end(&row).1 < button.y, "{size:?}");
            }
            login(&mut scene).list = None;
            let picture = painter.picture(&scene);
            for x in 0..size.0 {
                let spot = picture.spot(x as f32, size.1 as f32 / 2.0);
                assert_eq!(spot, None);
            }
        }
    }

    #[test]
    fn a_list_that_is_open_moves_only_when_the_session_marked_would_leave_it() {
        let mut painter = speaking("en_US.UTF-8", (1280, 720), 1.0);
        let mut scene = logs_in("en_US.UTF-8");
        let mut before = None;
        let mut comes = |at, is_shown| {
            opens(&mut scene, 64, at);
            let picture = painter.picture_after(before.as_ref(), &scene);
            let on = |choice: &usize| {
                let spot = Some(Spot::Choice(*choice));
                (0..720).any(|y| picture.spot(60.0, y as f32) == spot)
            };
            let on: Vec<_> = (0..64).filter(on).collect();
            if is_shown {
                before = Some(picture);
            }
            (on[0], on[on.len() - 1])
        };
        let mut shown = |at| comes(at, true);
        let (first, last) = shown(30);
        assert!(first > 0 && last < 63 && (first + last).abs_diff(60) <= 1);
        for at in [first, last, 30] {
            assert_eq!(shown(at), (first, last));
        }
        assert_eq!(shown(last + 2), (first + 2, last + 2));
        assert_eq!(shown(last), (first + 2, last + 2));
        assert_eq!(shown(first), (first, last));
        assert_eq!(comes(last + 9, false), (first + 9, last + 9));
        assert_eq!(comes(last, true), (first, last));
    }

    #[test]
    fn a_click_beside_a_session_on_the_list_is_no_click_on_what_lies_under_it() {
        let size = (1024, 768);
        let mut painter = speaking("en_US.UTF-8", size, 3.0);
        let mut scene = logs_in("en_US.UTF-8");
        opens(&mut scene, 9, 0);
        let picture = painter.picture(&scene);
        let first = found(&picture, Spot::Choice(0));
        let edge = picture.spot(first.x as f32 - 2.0, first.y as f32 + 2.0);
        assert_eq!(edge, None);
        scene.login = None;
        let picture = painter.picture(&scene);
        assert_eq!(picture.spot(first.x as f32, first.y as f32), None);
    }

    #[test]
    fn what_the_pointer_or_the_keys_are_at_changes_and_nothing_else_does() {
        let size = (1920, 1080);
        let mut painter = speaking("en_US.UTF-8", size, 1.0);
        let mut scene = logs_in("en_US.UTF-8");
        let mut last = painter.picture(&scene);
        let changes: [(Spot, Change); 4] = [
            (Spot::Sleep, |login| login.lit = Some(Spot::Sleep)),
            (Spot::Sleep, |login| login.lit = None),
            (Spot::PowerOff, |login| login.focus = Some(Spot::PowerOff)),
            (Spot::PowerOff, |login| login.focus = None),
        ];
        for (spot, change) in changes {
            change(login(&mut scene));
            let picture = painter.picture(&scene);
            let changed = picture.changed_since(Some(&last));
            let button = found(&picture, spot);
            let [area] = changed[..] else {
                panic!("{spot:?}: {changed:?}");
            };
            assert!(area.x + 20 > button.x && area.y + 20 > button.y);
            assert!(end(&area).0 < end(&button).0 + 20 && end(&area).1 < end(&button).1 + 20);
            last = picture;
        }
        assert_eq!(painter.picture(&scene).changed_since(Some(&last)), []);
    }

    #[test]
    fn the_ring_around_a_button_is_seen_on_a_picture_in_the_colour_of_the_accent() {
        let grey = vec![0x60; SHARED_BYTES];
        let mut painter = speaking("en_US.UTF-8", (1920, 1080), 1.0);
        painter.has_a_backdrop(Rc::new(Backdrop::from_shared(&grey).unwrap()));
        let mut scene = logs_in("en_US.UTF-8");
        let mut above = |focus| {
            login(&mut scene).focus = focus;
            let picture = painter.picture(&scene);
            let button = found(&picture, Spot::PowerOff);
            let area = Dots {
                x: button.x + button.width / 2,
                y: button.y - 4,
                width: 1,
                height: 4,
            };
            picture
                .dots(area)
                .into_iter()
                .filter(|part| *part != 255)
                .count()
        };
        let (without, with) = (above(None), above(Some(Spot::PowerOff)));
        assert!(with + 3 <= without, "{with} {without}");
    }

    #[test]
    fn a_name_is_typed_in_sight_and_its_end_always_stands_in_the_field() {
        for language in LANGUAGES {
            for (before, letters, after) in [
                ("", "kim", ""),
                ("", "קים", ""),
                ("", "W", "א"),
                ("", "א", "W"),
                ("אW", "אW", "7"),
            ] {
                let mut painter = speaking(language, (1920, 1080), 1.0);
                let mut scene = logs_in(language);
                login(&mut scene).name.clear();
                let mut shown = |typed: String| {
                    field(&mut scene).typed = Typed::Letters(typed);
                    painter.picture(&scene)
                };
                let mut last = shown(String::new());
                for times in [1, 2, 20, 21, 85] {
                    let picture = shown(
                        [before, letters, after]
                            .map(|part| part.repeat(times))
                            .concat(),
                    );
                    let changed = picture.changed_since(Some(&last));
                    let [area] = changed[..] else {
                        panic!("{language} {letters}{after} {times}: {changed:?}");
                    };
                    assert!(area.width < 440 && area.height < 80, "{area:?}");
                    let dots = picture.dots(area);
                    let is_the_caret = |dot: &[u8; 4]| *dot == [0xa8, 0xf0, 0x2f, 0xff];
                    let caret = dots
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|dot| is_the_caret(dot));
                    assert!(caret.count() > 20, "{language} {letters}{after} {times}");
                    last = picture;
                }
            }
        }
    }

    #[test]
    fn every_icon_stays_in_its_box() {
        for icon in [Icon::Moon, Icon::Around, Icon::Power, Icon::Chosen] {
            for side in [3.0, 20.0, 71.5] {
                let bounds = icon.drawn(side).unwrap().bounds();
                assert!(bounds.left() > 0.0 && bounds.top() > 0.0, "{icon:?}");
                assert!(bounds.right() < side && bounds.bottom() < side, "{icon:?}");
                assert!(bounds.width() > side * 0.4 && bounds.height() > side * 0.4);
            }
        }
    }
}

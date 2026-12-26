use crate::geometry::Rect;
use crate::rules::{Edge, Length, Seen, Spot};

const HEADER: &str = "bach-wm places 1";
pub const PLACES_MOST: usize = 256;
const TEXT_MOST: usize = 64 * 1024;
const NAME_MOST: usize = 128;
const KINDS: [(&str, bool); 2] = [("dialog", true), ("main", false)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Whose {
    app_id: String,
    dialog: bool,
}

impl Whose {
    pub fn of(seen: Seen<'_>) -> Option<Whose> {
        usable(seen.app_id).then(|| Whose {
            app_id: seen.app_id.to_string(),
            dialog: seen.dialog,
        })
    }

    pub fn written(&self) -> String {
        let kind = if self.dialog { "dialog" } else { "main" };
        format!("{kind} {}", self.app_id)
    }

    pub fn read(text: &str) -> Option<Whose> {
        let (kind, app_id) = text.split_once(' ')?;
        let (_, dialog) = KINDS.iter().find(|(written, _)| *written == kind)?;
        usable(app_id).then(|| Whose {
            app_id: app_id.to_string(),
            dialog: *dialog,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    whose: Whose,
    rect: Rect,
    change: u64,
}

impl Place {
    fn read(line: &str) -> Option<Place> {
        let mut parts = line.strip_prefix("place ")?.splitn(5, ' ');
        let mut number = || parts.next()?.parse::<i32>().ok();
        let (x, y, width, height) = (number()?, number()?, number()?, number()?);
        let whose = Whose::read(parts.next()?)?;
        let rect = Rect::new(x, y, width, height);
        (width > 0 && height > 0).then_some(Place {
            whose,
            rect,
            change: 0,
        })
    }

    fn written(&self) -> String {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let whose = self.whose.written();
        format!("place {x} {y} {width} {height} {whose}\n")
    }

    fn read_change(line: &str) -> Option<Place> {
        let (change, place) = line.split_once(' ')?;
        Some(Place {
            change: change.parse().ok()?,
            ..Place::read(place)?
        })
    }
}

fn usable(app_id: &str) -> bool {
    (1..=NAME_MOST).contains(&app_id.len()) && !app_id.contains(char::is_control)
}

pub fn joined(there: &str, before: &str, now: &str) -> Option<String> {
    let mut places = Places::read(there)?;
    let last = before.lines().filter_map(Place::read_change).next_back();
    let last = last.map_or(0, |place| place.change);
    for place in now.lines().filter_map(Place::read_change) {
        if place.change > last {
            places.leave(place.whose, place.rect);
        }
    }
    Some(places.written())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Places {
    kept: Vec<Place>,
    changes: u64,
}

impl Places {
    pub fn read(text: &str) -> Option<Places> {
        let mut places = Places::default();
        let mut lines = text.lines();
        if text.len() > TEXT_MOST || lines.next().is_some_and(|first| first != HEADER) {
            return None;
        }
        for place in lines.filter_map(Place::read) {
            places.take(place);
        }
        Some(places)
    }

    pub fn written(&self) -> String {
        let places = self.kept.iter().map(Place::written);
        std::iter::once(format!("{HEADER}\n"))
            .chain(places)
            .collect()
    }

    pub fn changed(&self) -> String {
        let changed = self.kept.iter().filter(|place| place.change > 0);
        changed
            .map(|place| format!("{} {}", place.change, place.written()))
            .collect()
    }

    fn take(&mut self, place: Place) {
        self.kept.retain(|kept| kept.whose != place.whose);
        if self.kept.len() >= PLACES_MOST {
            self.kept.remove(0);
        }
        self.kept.push(place);
    }

    pub fn leave(&mut self, whose: Whose, rect: Rect) {
        self.changes = self.changes.saturating_add(1);
        self.take(Place {
            whose,
            rect,
            change: self.changes,
        });
    }

    pub fn of(&self, whose: &Whose) -> Option<Spot> {
        let place = self.kept.iter().find(|place| place.whose == *whose)?;
        let Rect {
            x,
            y,
            width,
            height,
        } = place.rect;
        Some(Spot {
            size: Some((Length::Units(width), Length::Units(height))),
            position: Some((Edge::Start(x), Edge::Start(y))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whose(app_id: &str, dialog: bool) -> Option<Whose> {
        Whose::of(Seen {
            app_id,
            dialog,
            ..Seen::default()
        })
    }

    fn of(places: &Places, app_id: &str, dialog: bool) -> Option<Spot> {
        places.of(&whose(app_id, dialog).unwrap())
    }

    fn spot(x: i32, y: i32, width: i32, height: i32) -> Option<Spot> {
        Some(Spot {
            size: Some((Length::Units(width), Length::Units(height))),
            position: Some((Edge::Start(x), Edge::Start(y))),
        })
    }

    #[test]
    fn a_place_is_kept_for_each_app_and_its_dialogs_apart() {
        let mut places = Places::default();
        places.leave(
            whose("two words", false).unwrap(),
            Rect::new(-5, 2, 300, 200),
        );
        places.leave(whose("two words", true).unwrap(), Rect::new(1, 2, 3, 4));
        places.leave(
            whose("two words", false).unwrap(),
            Rect::new(7, 8, 300, 200),
        );
        let text =
            "bach-wm places 1\nplace 1 2 3 4 dialog two words\nplace 7 8 300 200 main two words\n";
        assert_eq!(places.written(), text);
        let read = Places::read(text).unwrap();
        assert_eq!(of(&read, "two words", false), spot(7, 8, 300, 200));
        assert_eq!(of(&read, "two words", true), spot(1, 2, 3, 4));
        assert_eq!(of(&read, "two", false), None);
    }

    #[test]
    fn the_places_left_longest_ago_go_first_and_a_full_file_is_read_back() {
        let mut places = Places::default();
        let name = |number: usize| format!("{number:0>NAME_MOST$}");
        let far = Rect::new(-100_000, -100_000, 100_000, 100_000);
        for number in 0..=PLACES_MOST {
            places.leave(whose(&name(number), true).unwrap(), far);
        }
        assert_eq!(places.kept.len(), PLACES_MOST);
        assert_eq!(of(&places, &name(0), true), None);
        assert!(of(&places, &name(1), true).is_some());
        let read = Places::read(&places.written()).unwrap();
        assert_eq!(read.written(), places.written());
    }

    #[test]
    fn lines_that_make_no_sense_are_passed_over() {
        let text = "bach-wm places 1\nplace 1 2 3 dialog a\nplace 1 2 0 4 main a\nplace 1 2 3 4 other a\nplace 1 2 3 4 main \nplace 1 2 3 4 main\nhello\nplace 1 2 3 4 main b\n";
        let read = Places::read(text).unwrap();
        assert_eq!(read.kept.len(), 1);
        assert_eq!(of(&read, "b", false), spot(1, 2, 3, 4));
        for app_id in ["", "a\nb", &"x".repeat(NAME_MOST + 1)] {
            assert_eq!(whose(app_id, false), None);
        }
    }

    #[test]
    fn only_what_changed_here_goes_into_a_file_that_another_one_wrote_too() {
        let text = |lines: &str| format!("{HEADER}\n{lines}");
        let read = text("place 1 1 1 1 main a\nplace 2 2 2 2 main b\n");
        let mut places = Places::read(&read).unwrap();
        let first = places.changed();
        assert_eq!(first, "");
        places.leave(whose("b", false).unwrap(), Rect::new(3, 3, 3, 3));
        places.leave(whose("c", false).unwrap(), Rect::new(4, 4, 4, 4));
        let there = text("place 2 2 2 2 main b\nplace 5 5 5 5 main a\nplace 6 6 6 6 main d\n");
        let both = text(
            "place 5 5 5 5 main a\nplace 6 6 6 6 main d\nplace 3 3 3 3 main b\nplace 4 4 4 4 main c\n",
        );
        let second = places.changed();
        assert_eq!(joined(&there, &first, &second), Some(both));
        places.leave(whose("a", false).unwrap(), Rect::new(1, 1, 1, 1));
        let there = text("place 7 7 7 7 main b\n");
        let both = text("place 7 7 7 7 main b\nplace 1 1 1 1 main a\n");
        assert_eq!(joined(&there, &second, &places.changed()), Some(both));
        assert_eq!(
            joined("bach-wm places 2\n", &first, &places.changed()),
            None
        );
    }

    #[test]
    fn a_window_moved_away_and_back_counts_as_moved_last() {
        let name = |number: usize| whose(&format!("app{number}"), false).unwrap();
        let mut places = Places::default();
        for number in 0..PLACES_MOST {
            places.leave(name(number), Rect::new(1, 1, 1, 1));
        }
        let there = places.written();
        let mut places = Places::read(&there).unwrap();
        for x in [2, 1] {
            places.leave(name(0), Rect::new(x, 1, 1, 1));
        }
        let first = places.changed();
        let there = joined(&there, "", &first).unwrap();
        places.leave(name(PLACES_MOST), Rect::new(1, 1, 1, 1));
        let there = joined(&there, &first, &places.changed()).unwrap();
        let read = Places::read(&there).unwrap();
        assert_eq!(read.kept.len(), PLACES_MOST);
        assert!(read.of(&name(0)).is_some() && read.of(&name(1)).is_none());
    }

    #[test]
    fn a_text_of_another_kind_is_no_list_of_places() {
        assert_eq!(Places::read(""), Some(Places::default()));
        assert_eq!(
            Places::read(&format!("{HEADER}\n")),
            Some(Places::default())
        );
        let long = format!("{HEADER}\n{}", "#\n".repeat(TEXT_MOST / 2));
        for text in ["bach-wm places 2\nplace 1 2 3 4 main b\n", "\n", &long] {
            assert_eq!(Places::read(text), None);
        }
    }
}

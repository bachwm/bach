use bach_config::MAX_MAIN_SCREENS;
use bach_model::{Kind, PlaceId, Setting};

use super::super::{Wish, laid_over, off_wished, stands_for};
use super::{Darkness, Display, Driver, Origin, called_as, origin_said};

impl<D: Display> Driver<D> {
    pub fn names_main(&mut self, names: Vec<String>) {
        self.file_main = names;
    }

    pub(super) fn main_named(&self) -> Vec<(&str, Origin)> {
        let using = self.in_use();
        let whole = using.is_some_and(|profile| profile.saved);
        let on_trial = self.commanded.main_on_trial();
        let commanded = mains(self.commanded.all()).map(|name| match Some(name) == on_trial {
            true => (name, Origin::Trial),
            false => (name, Origin::Kept),
        });
        let profile = using.iter().flat_map(|profile| &profile.main);
        let beneath = self.shelves.without.iter();
        let beneath = mains(beneath.map(|(name, setting)| (name.as_str(), setting)));
        let file = self.file_main.iter();
        commanded
            .chain(profile.map(|name| (name.as_str(), Origin::Profile)))
            .chain(
                beneath
                    .map(|name| (name, Origin::Kept))
                    .chain(file.map(|name| (name.as_str(), Origin::File)))
                    .filter(|_| !whole),
            )
            .collect()
    }

    pub(super) fn named_main_by(&self, own: &str) -> Option<Origin> {
        self.main_named()
            .into_iter()
            .find(|(name, _)| self.stands_for_it(name, own))
            .map(|(_, origin)| origin)
    }

    fn stands_for_it(&self, name: &str, own: &str) -> bool {
        match stands_for(&self.named, name) {
            Some(monitors) => monitors.iter().any(|monitor| monitor == own),
            None => name == own,
        }
    }

    fn places_called(&self, name: &str) -> Vec<PlaceId> {
        let mut places: Vec<PlaceId> = self
            .names
            .iter()
            .filter(|(_, own)| self.stands_for_it(name, own))
            .map(|(place, _)| *place)
            .collect();
        places.sort_unstable();
        places
    }

    pub fn main_wanted(&self) -> Vec<PlaceId> {
        let mut wanted: Vec<PlaceId> = Vec::new();
        for (name, _) in self.main_named() {
            for place in self.places_called(name) {
                if !wanted.contains(&place) {
                    wanted.push(place);
                }
            }
        }
        wanted
    }

    pub(super) fn main_to_save(&self) -> Vec<String> {
        self.main_wanted()
            .into_iter()
            .filter_map(|place| self.name(place))
            .take(MAX_MAIN_SCREENS)
            .map(str::to_string)
            .collect()
    }

    pub(super) fn refuses_main(
        &self,
        place: PlaceId,
        name: &str,
        with: &[(&str, &Setting)],
    ) -> Option<String> {
        let after = laid_over(&self.wishes, with.iter().copied());
        let Darkness { dark, .. } = self.darkness(&after, &self.unlit);
        let why = if dark.contains(&place) {
            match off_wished(&after, name) {
                true => "is switched off",
                false => "is dark, because the lid is closed",
            }
        } else if self.would_mirror(place, &after, &dark, with) {
            "shows the picture of another one"
        } else {
            return None;
        };
        Some(format!(
            "the monitor of place {} {why}; it has no screen of its own that could be the main one",
            place.0
        ))
    }

    fn would_mirror(
        &self,
        place: PlaceId,
        after: &[Wish],
        dark: &[PlaceId],
        with: &[(&str, &Setting)],
    ) -> bool {
        let known: Vec<(PlaceId, &str)> = self
            .names
            .iter()
            .map(|(place, name)| (*place, name.as_str()))
            .collect();
        let lit: Vec<(PlaceId, &str)> = known
            .iter()
            .copied()
            .filter(|(place, _)| !dark.contains(place) && !self.unlit.contains(place))
            .collect();
        let own_name = |name: &str| {
            let asked = |(named, setting): &(&str, &Setting)| {
                *named == name && setting.kind() == Kind::Mirror
            };
            with.iter().any(asked) || self.mirrors_by_own_name(name)
        };
        self.copying(after, dark, &known, &lit, own_name)
            .iter()
            .any(|(mirror, _)| *mirror == place)
    }

    pub fn main_is(&mut self, place: Option<PlaceId>) {
        if self.main == place {
            return;
        }
        self.main = place;
        let recorded = match place {
            Some(place) => format!("place {} is the main screen", place.0),
            None => "there is no main screen".to_string(),
        };
        self.write_down("main", &recorded);
    }

    pub fn main(&self) -> Option<PlaceId> {
        self.main
    }

    pub fn main_chosen(&self) -> bool {
        let named = self.main_named();
        let Some((first, _)) = named.first() else {
            return false;
        };
        self.main
            .is_some_and(|main| self.places_called(first).contains(&main))
    }

    pub(super) fn main_shown(&self) -> Vec<String> {
        let mut passed: Vec<String> = Vec::new();
        let mut from =
            "nobody named one that is there, so it is the one that has been there longest";
        for (name, origin) in self.main_named() {
            let places = self.places_called(name);
            if self.main.is_some_and(|main| places.contains(&main)) {
                from = origin_said(origin);
                break;
            }
            let why = match places.is_empty() {
                true => "is not here",
                false => "has no screen of its own on the desktop now",
            };
            passed.push(format!("  \"{name}\" ({}) {why}", origin_said(origin)));
        }
        let main = match self.main {
            Some(main) => {
                let own = self.name(main).unwrap_or_default();
                let called = called_as(own, self.given_to(main));
                format!("main screen: place {} {called} ({from})", main.0)
            }
            None => "main screen: none, because no screen is there".to_string(),
        };
        let mut lines = vec![main];
        lines.extend(passed);
        lines
    }
}

pub(super) fn mains<'a>(
    settings: impl Iterator<Item = (&'a str, &'a Setting)>,
) -> impl Iterator<Item = &'a str> {
    settings
        .filter(|(_, setting)| setting.kind() == Kind::Main)
        .map(|(name, _)| name)
}

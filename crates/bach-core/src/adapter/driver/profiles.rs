use bach_model::{Kind, PlaceId, Setting, fits};

use super::super::{Profile, Wish, file_gives, hidden, in_place_of, laid_over, under_profile};
use super::{Display, Driver, Origin, TRIAL_ENDED_BY_A_PROFILE};
use crate::kept::Kept;

impl<D: Display> Driver<D> {
    pub(super) fn gather_profiles(&mut self) {
        let written = &self.written_profiles;
        let saved = self
            .shelves
            .saved
            .iter()
            .filter(|saved| !written.iter().any(|profile| profile.name == saved.name))
            .map(Profile::saved);
        self.profiles = written.iter().cloned().chain(saved).collect();
    }

    pub(super) fn shelve(&mut self) -> bool {
        self.trying = None;
        let (ended, kept) = self.commanded.exchange(Vec::new());
        self.shelves.put(self.using.as_deref(), kept);
        ended
    }

    pub(super) fn unshelve(&mut self) {
        let using = self.using.as_deref();
        self.commanded.exchange(self.shelves.of(using));
        self.shelves.put(using, Vec::new());
        let mut base = self.file.clone();
        if let Some(profile) = self.in_use() {
            let kept = &self.shelves.without;
            base = laid_over(&base, kept.iter().map(|(name, held)| (name.as_str(), held)));
            base = match profile.saved {
                true => in_place_of(&base, &profile.wishes),
                false => under_profile(&base, &profile.wishes),
            };
        }
        self.base = base;
        self.lay_wishes();
    }

    pub(super) fn lay_wishes(&mut self) {
        self.wishes = laid_over(&self.base, self.commanded.all());
    }

    pub(super) fn drop_what_the_file_gives(&mut self) {
        let (file, file_main) = (&self.file, &self.file_main);
        self.shelves
            .without
            .retain(|(name, setting)| match setting.kind() {
                Kind::Main => file_main.is_empty(),
                kind => !file_gives(file, name, kind),
            });
        let profiles = &self.profiles;
        self.shelves.within.retain(|named, kept| {
            let Some(profile) = profiles.iter().find(|profile| profile.name == *named) else {
                return false;
            };
            if profile.saved {
                return false;
            }
            let given = under_profile(file, &profile.wishes);
            kept.retain(|(name, setting)| {
                let kind = setting.kind();
                match kind {
                    Kind::Main => profile.main.is_empty(),
                    _ => !file_gives(&given, name, kind) && !hidden(&profile.wishes, name, kind),
                }
            });
            !kept.is_empty()
        });
    }

    pub(super) fn all_kept(&self) -> Kept {
        let kept = self
            .commanded
            .kept()
            .map(|(name, setting)| (name.to_string(), setting.clone()))
            .collect();
        let mut all = self.shelves.clone();
        all.put(self.using.as_deref(), kept);
        all
    }

    pub(super) fn in_use(&self) -> Option<&Profile> {
        let using = self.using.as_deref()?;
        self.profiles.iter().find(|profile| profile.name == using)
    }

    fn picked(&self) -> Option<(usize, &str)> {
        let here: Vec<&str> = self.names.iter().map(|(_, name)| name.as_str()).collect();
        let fitting = || {
            self.profiles
                .iter()
                .enumerate()
                .filter(|(_, profile)| fits(&profile.monitors, &here))
                .map(|(at, profile)| (at, profile.name.as_str()))
        };
        match self.chosen(&self.monitors_here()) {
            Some(None) => None,
            Some(Some(chosen)) => fitting()
                .find(|(_, name)| *name == chosen)
                .or_else(|| fitting().next()),
            None => fitting().next(),
        }
    }

    pub(super) fn tell_profile(&mut self, display: &mut D) {
        if let Some(said) = self.untold_profile.take() {
            display.tell(&said);
        }
    }

    pub(super) fn pick(&mut self) {
        let picked = self.picked();
        let name = picked.map(|(_, name)| name.to_string());
        let number = picked.map(|(at, _)| (at.saturating_add(1), self.profiles.len()));
        let same = name == self.using;
        if same && number == self.using_told {
            return;
        }
        let (said, recorded) = match picked {
            Some((_, name)) => (
                format!(
                    "the screen profile \"{name}\" is in use; it is for the monitors that are here"
                ),
                number
                    .map(|(number, of)| format!("{number} of {of} is in use"))
                    .unwrap_or_default(),
            ),
            None if self.chosen(&self.monitors_here()) == Some(None) => {
                (AUTOMATIC.to_string(), "none is in use".to_string())
            }
            None => (NO_PROFILE.to_string(), "none is in use".to_string()),
        };
        if !same {
            self.untold_profile = Some(said);
        }
        self.write_down("profile", &recorded);
        self.using = name;
        self.using_told = number;
    }

    pub(super) fn follow_the_monitors(&mut self, display: &mut D) -> bool {
        let elsewhere = self
            .trying
            .as_ref()
            .is_some_and(|trying| trying.monitors != self.monitors_here());
        if !elsewhere && self.picked().map(|(_, name)| name) == self.using.as_deref() {
            return false;
        }
        if self.shelve() {
            display.tell(TRIAL_ENDED_BY_A_PROFILE);
            self.write_down("command", TRIAL_ENDED_BY_A_PROFILE);
            self.layouts.put_back();
        }
        self.pick();
        self.tell_profile(display);
        self.unshelve();
        true
    }

    pub(super) fn profile_gives(&self, name: &str, kind: Kind) -> bool {
        self.in_use().is_some_and(|profile| match profile.saved {
            true => profile.wishes.iter().any(|wish| wish.name == name),
            false => hidden(&profile.wishes, name, kind),
        })
    }

    pub(super) fn profile_wish(&self, name: &str) -> Option<&Wish> {
        self.in_use()?.wishes.iter().find(|wish| wish.name == name)
    }

    pub(super) fn mirrors_by_own_name(&self, name: &str) -> bool {
        let kind = Kind::Mirror;
        if self.commanded.get(name, kind).is_some() {
            return true;
        }
        let Some(profile) = self.in_use() else {
            return false;
        };
        match self.profile_gives(name, kind) {
            true => profile.saved,
            false => self
                .shelves
                .without
                .iter()
                .any(|(known, setting)| known == name && setting.kind() == kind),
        }
    }

    pub(super) fn changed_with_bachctl(&self) -> Vec<(&str, &Setting, Origin)> {
        let on_top = self
            .commanded
            .all()
            .map(|(name, setting)| (name, setting, self.commanded_origin(name, setting)));
        let whole = self.in_use().is_some_and(|profile| profile.saved);
        let beneath = self.shelves.without.iter().filter_map(|(name, setting)| {
            let kind = setting.kind();
            let counts = self.using.is_some()
                && self.commanded.get(name, kind).is_none()
                && !self.profile_gives(name, kind)
                && !(whole && kind == Kind::Main);
            counts.then_some((name.as_str(), setting, Origin::Kept))
        });
        on_top.chain(beneath).collect()
    }

    pub(super) fn lights_the_panel_when_the_others_are_gone(
        &self,
        asked: &mut [(PlaceId, bool)],
        unlit: &[PlaceId],
    ) {
        let here = |place: PlaceId| {
            self.seats.iter().any(|(_, seat)| *seat == place) && !unlit.contains(&place)
        };
        if self.using.is_none() || asked.iter().any(|(place, off)| !off && here(*place)) {
            return;
        }
        for (place, off) in asked {
            if here(*place) && self.built_in(*place) {
                *off = false;
            }
        }
    }
}

const AUTOMATIC: &str = "no screen profile is in use, as chosen for these monitors";
const NO_PROFILE: &str = "no screen profile is for exactly the monitors that are here; Bach arranges them as without one";

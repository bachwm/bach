use std::time::Instant;

use bach_config::{
    MAX_MAIN_SCREENS, MAX_PROFILE_OUTPUTS, MAX_PROFILES, POSITION_RANGE, profile_name_fits,
};
use bach_model::{Kind, PlaceId, Point, Setting, Time, fits};

use super::super::{Profile, Saved, Wish, laid_over, wish_settings, wishing};
use super::{Display, Driver, main_screen, no, setting_as_written};
use crate::control;
use crate::control::changing::{Done, No};
use crate::control::profiles::{Asked, Profiles, Told};
use crate::control::spoken::Code;

const A_TRIAL_RUNS: &str =
    "a change waits to be kept; `bachctl keep` or `bachctl revert` settles it first";
const NO_NAME: &str = "a profile's name is 1 to 32 letters, digits, spaces, `.`, `_`, `+` and `-`, with no space at either end and no `-` at the beginning";
const NO_MONITOR: &str = "no monitor is plugged in";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Trying {
    pub monitors: Vec<String>,
    pub choice: Option<String>,
    pub before: Option<String>,
}

impl<D: Display> Driver<D> {
    pub fn profiles_told(&self) -> Profiles {
        let here = self.monitors_here();
        Profiles {
            all: self
                .profiles
                .iter()
                .map(|profile| Told {
                    name: profile.name.clone(),
                    saved: profile.saved,
                    fits: self.fits_here(profile),
                    monitors: profile.called.clone(),
                })
                .collect(),
            in_use: self.using.clone(),
            automatic: self.using.is_none()
                && self.chosen(&here) == Some(None)
                && self.profiles.iter().any(|profile| self.fits_here(profile)),
        }
    }

    pub fn switches(&self) -> Option<Option<&str>> {
        self.trying.as_ref().map(|trying| trying.before.as_deref())
    }

    pub(super) fn profile_said(&self) -> String {
        match &self.using {
            Some(name) => format!("screen profile: \"{name}\""),
            None if self.profiles_told().automatic => {
                "screen profile: none, as chosen with --automatic".to_string()
            }
            None => "screen profile: none fits".to_string(),
        }
    }

    pub fn profiles_listed(&self) -> String {
        if self.profiles.is_empty() {
            return control::answered(
                "there is no screen profile yet; `bachctl profile save NAME` saves how the screens are now",
            );
        }
        let mut lines = vec![self.profile_said()];
        for profile in &self.profiles {
            let stands = match (self.using.as_ref() == Some(&profile.name), &self.trying) {
                (true, Some(_)) => "on trial",
                (true, None) => "in use",
                (false, _) if self.fits_here(profile) => "fits",
                (false, _) => "for other monitors",
            };
            let from = match profile.saved {
                true => "saved",
                false => "from the settings",
            };
            lines.push(format!(
                "\"{}\": {stands}, {from}, for {}",
                profile.name,
                profile.called.join(", ")
            ));
        }
        control::answered(&lines.join("\n"))
    }

    pub fn profile_command(&mut self, display: &mut D, now: Instant, asked: Asked) -> String {
        let said = match &asked {
            Asked::Use(Some(name)) => format!("the screen profile \"{name}\""),
            Asked::Use(None) => "no screen profile".to_string(),
            Asked::Save(name) => {
                format!("the screens as they are now are saved as the screen profile \"{name}\"")
            }
            Asked::Rename(old, new) => {
                format!("the screen profile \"{old}\" is called \"{new}\" now")
            }
            Asked::Delete(name) => format!("the screen profile \"{name}\" is deleted"),
            Asked::Show(_) => String::new(),
        };
        let time = self.time(now);
        self.watch_trial(time);
        self.tell_run_out(display);
        match self.profile_asked(display, now, asked) {
            Err(no) => super::refused(&no.text),
            Ok(Done::Shown(text)) => control::answered(text.trim_end()),
            Ok(Done::Settled) => control::answered(&said),
            Ok(Done::Changed(None)) => control::answered(&format!("{said} is in use")),
            Ok(Done::Changed(Some(_))) => {
                let left = self.commanded.left(time).unwrap_or_default();
                control::answered(&format!(
                    "{said} is in use; this is put back in {} s unless `bachctl keep` keeps it",
                    left.div_ceil(1_000)
                ))
            }
        }
    }

    pub(super) fn profile_asked(
        &mut self,
        display: &mut D,
        now: Instant,
        asked: Asked,
    ) -> Result<Done, No> {
        let time = self.time(now);
        let waits = matches!(asked, Asked::Save(_) | Asked::Rename(..) | Asked::Delete(_));
        if waits && self.commanded.on_trial() {
            return Err(no(Code::Trial, None, A_TRIAL_RUNS.to_string()));
        }
        match asked {
            Asked::Show(name) => {
                let profile = self.profile(&name)?;
                Ok(Done::Shown(written(profile)))
            }
            Asked::Use(choice) => {
                self.uses(display, time, choice)?;
                Ok(Done::Changed(self.trial(now).map(|trial| trial.number)))
            }
            Asked::Save(name) => {
                self.free(&name)?;
                if self.shelves.saved.len() >= MAX_PROFILES {
                    let why = format!("Bach keeps at most {MAX_PROFILES} saved profiles");
                    return Err(no(Code::Full, None, why));
                }
                let wishes = self.as_it_is()?;
                let monitors = self.monitors_here();
                let main = self.main_to_save();
                self.shelve();
                self.saves(&name, wishes, Some(main));
                self.shelves.pick(monitors, Some(name));
                self.write_down("profile", "one is saved");
                self.takes_up(display, time);
                Ok(Done::Settled)
            }
            Asked::Rename(old, new) => {
                self.own(&old)?;
                self.free(&new)?;
                for saved in &mut self.shelves.saved {
                    if saved.name == old {
                        saved.name.clone_from(&new);
                    }
                }
                for pick in &mut self.shelves.picks {
                    if pick.profile.as_ref() == Some(&old) {
                        pick.profile = Some(new.clone());
                    }
                }
                if self.spots_due.remove(&old) {
                    self.spots_due.insert(new.clone());
                }
                if self.using.as_ref() == Some(&old) {
                    self.using = Some(new);
                }
                self.gather_profiles();
                self.write_kept(display);
                self.write_down("profile", "a saved one has another name");
                Ok(Done::Settled)
            }
            Asked::Delete(name) => {
                self.own(&name)?;
                self.shelve();
                self.shelves.saved.retain(|saved| saved.name != name);
                self.shelves.within.remove(&name);
                self.spots_due.remove(&name);
                self.shelves
                    .picks
                    .retain(|pick| pick.profile.as_ref() != Some(&name));
                self.write_down("profile", "a saved one is deleted");
                self.takes_up(display, time);
                Ok(Done::Settled)
            }
        }
    }

    fn takes_up(&mut self, display: &mut D, time: Time) {
        self.gather_profiles();
        self.pick();
        self.tell_profile(display);
        self.unshelve();
        self.write_kept(display);
        self.lay_over(time);
    }

    fn uses(&mut self, display: &mut D, time: Time, choice: Option<String>) -> Result<(), No> {
        if let Some(name) = &choice {
            let profile = self.profile(name)?;
            if !self.fits_here(profile) {
                let why = format!(
                    "the screen profile \"{name}\" is for other monitors than those that are here"
                );
                return Err(no(Code::Fits, None, why));
            }
        }
        let monitors = self.monitors_here();
        if choice == self.using && !self.commanded.on_trial() {
            self.picks(monitors, choice);
            self.write_kept(display);
            return Ok(());
        }
        if self.shelve() {
            self.write_down("command", super::TRIAL_REVERTED);
        }
        self.pick();
        if choice != self.using {
            self.trying = Some(Trying {
                monitors,
                choice,
                before: self.using.clone(),
            });
            self.pick();
        } else {
            self.picks(monitors, choice);
        }
        self.untold_profile = None;
        self.unshelve();
        self.write_kept(display);
        if self.trying.is_some() {
            self.layouts.put_back();
            self.commanded.switch(time);
            self.layouts.hold();
            self.watch_trial(time);
        }
        self.lay_over(time);
        Ok(())
    }

    fn picks(&mut self, monitors: Vec<String>, choice: Option<String>) {
        if self.profiles.iter().any(|profile| self.fits_here(profile)) {
            self.shelves.pick(monitors, choice);
        }
    }

    pub(super) fn switch_back(&mut self) -> bool {
        if self.trying.take().is_none() {
            return false;
        }
        self.shelve();
        self.pick();
        self.unshelve();
        true
    }

    pub(super) fn keep_in_profile(&mut self, time: Time) {
        if let Some(trying) = self.trying.take() {
            self.shelves.pick(trying.monitors, trying.choice);
        }
        let Some(name) = self
            .in_use()
            .filter(|profile| profile.saved)
            .map(|profile| profile.name.clone())
        else {
            return;
        };
        if self.commanded.all().next().is_none() {
            self.requested |= self.spots_due.contains(&name);
            return;
        }
        let Ok(wishes) = self.as_it_is() else {
            return;
        };
        for (known, setting) in self.commanded.all() {
            if wishes.iter().any(|wish| wish.name == known) {
                continue;
            }
            let kind = setting.kind();
            self.shelves
                .without
                .retain(|(name, held)| name != known || held.kind() != kind);
            self.shelves
                .without
                .push((known.to_string(), setting.clone()));
        }
        let chosen = main_screen::mains(self.commanded.all()).next();
        let main = chosen.map(|chosen| {
            let line = self.in_use().into_iter().flat_map(|profile| &profile.main);
            std::iter::once(chosen)
                .chain(line.map(String::as_str).filter(|name| *name != chosen))
                .take(MAX_MAIN_SCREENS)
                .map(str::to_string)
                .collect()
        });
        self.saves(&name, wishes, main);
        self.gather_profiles();
        self.unshelve();
        self.lay_over(time);
    }

    fn profile(&self, name: &str) -> Result<&Profile, No> {
        self.profiles
            .iter()
            .find(|profile| profile.name == name)
            .ok_or_else(|| {
                let why = format!("there is no screen profile \"{name}\"");
                no(Code::Profile, None, why)
            })
    }

    fn own(&self, name: &str) -> Result<(), No> {
        if self.profile(name)?.saved {
            return Ok(());
        }
        let why =
            format!("the screen profile \"{name}\" stands in the settings file; change it there");
        Err(no(Code::File, None, why))
    }

    fn free(&self, name: &str) -> Result<(), No> {
        if !profile_name_fits(name) {
            return Err(no(Code::Name, None, NO_NAME.to_string()));
        }
        let taken = self.profiles.iter().any(|profile| profile.name == name)
            || self.shelves.saved.iter().any(|saved| saved.name == name);
        if taken {
            let why = format!("there is a screen profile \"{name}\" already");
            return Err(no(Code::Taken, None, why));
        }
        Ok(())
    }

    fn fits_here(&self, profile: &Profile) -> bool {
        let here: Vec<&str> = self.names.iter().map(|(_, name)| name.as_str()).collect();
        fits(&profile.monitors, &here)
    }

    pub(super) fn monitors_here(&self) -> Vec<String> {
        let mut here: Vec<String> = self.names.iter().map(|(_, name)| name.clone()).collect();
        here.sort_unstable();
        here
    }

    pub(super) fn chosen(&self, here: &[String]) -> Option<Option<&str>> {
        if let Some(trying) = &self.trying
            && trying.monitors == here
        {
            return Some(trying.choice.as_deref());
        }
        self.shelves
            .picks
            .iter()
            .find(|pick| pick.monitors == here)
            .map(|pick| pick.profile.as_deref())
    }

    fn as_it_is(&self) -> Result<Vec<Wish>, No> {
        let here = self.monitors_here();
        if here.is_empty() {
            return Err(no(Code::Monitor, None, NO_MONITOR.to_string()));
        }
        if let Some((twice, _)) = here.iter().zip(here.iter().skip(1)).find(|(a, b)| a == b) {
            let why = format!(
                "more than one monitor is called {twice}; a profile cannot tell them apart"
            );
            return Err(no(Code::Ambiguous, None, why));
        }
        if here.len() > MAX_PROFILE_OUTPUTS {
            let why = format!("a profile holds at most {MAX_PROFILE_OUTPUTS} monitors");
            return Err(no(Code::Full, None, why));
        }
        let mut names = self.names.clone();
        names.sort_by_key(|(place, _)| *place);
        let held: Vec<(PlaceId, String, Vec<Setting>)> = names
            .into_iter()
            .map(|(place, name)| {
                let settings = self.held_by(place, &name);
                (place, name, settings)
            })
            .collect();
        let spots = self.stands_still().then(|| self.spots_of(&held));
        Ok(held
            .into_iter()
            .map(|(place, name, mut settings)| {
                if let Some(spots) = &spots {
                    settings.retain(|setting| setting.kind() != Kind::Position);
                    let spot = spots.iter().find(|(known, _)| *known == place);
                    settings.extend(spot.map(|(_, at)| Setting::Position(*at)));
                }
                let given = settings.iter().map(|setting| (name.as_str(), setting));
                laid_over(&[wishing(&name)], given)
            })
            .flat_map(|wishes| wishes.into_iter().take(1))
            .collect())
    }

    pub(super) fn tell_the_login(&mut self, display: &mut D) {
        if self.commanded.on_trial() || !self.stands_still() {
            return;
        }
        let text = match self.as_it_is() {
            Ok(wishes) => for_the_login(&self.main_to_save(), &wishes),
            Err(_) if self.names.is_empty() => return,
            Err(_) => for_the_login(&[], &[]),
        };
        if self.told_the_login.as_ref() != Some(&text) {
            display.for_the_login(&text);
            self.told_the_login = Some(text);
        }
    }

    fn stands_still(&self) -> bool {
        self.settles.is_none() && self.informed() && !self.desk.is_empty() && !self.around
    }

    fn spots_of(&self, held: &[(PlaceId, String, Vec<Setting>)]) -> Vec<(PlaceId, Point)> {
        let shown = self.layouts.shown();
        let given = |settings: &[Setting]| {
            settings.iter().find_map(|setting| match setting {
                Setting::Position(at) => Some(*at),
                _ => None,
            })
        };
        let stands = |place: PlaceId| shown.iter().find(|spot| spot.place == place);
        let mut moved: Vec<(i32, i32)> = held
            .iter()
            .filter_map(|(place, _, settings)| {
                let (spot, given) = (stands(*place)?.at, given(settings)?);
                Some((spot.x.checked_sub(given.x)?, spot.y.checked_sub(given.y)?))
            })
            .collect();
        moved.dedup();
        let moved = match moved.as_slice() {
            [one] if self.layouts.unsound().is_none() => Some(*one),
            _ => None,
        };
        held.iter()
            .filter_map(|(place, _, settings)| {
                if let Some(spot) = stands(*place) {
                    return Some((*place, spot.at));
                }
                let (at, (x, y)) = (given(settings)?, moved?);
                let at = Point {
                    x: at.x.checked_add(x)?,
                    y: at.y.checked_add(y)?,
                };
                let written = POSITION_RANGE.contains(&at.x) && POSITION_RANGE.contains(&at.y);
                written.then_some((*place, at))
            })
            .collect()
    }

    fn saves(&mut self, name: &str, wishes: Vec<Wish>, main: Option<Vec<String>>) {
        match self.stands_still() {
            true => self.spots_due.remove(name),
            false => self.spots_due.insert(name.to_string()),
        };
        match self
            .shelves
            .saved
            .iter_mut()
            .find(|saved| saved.name == name)
        {
            Some(saved) => {
                saved.wishes = wishes;
                if let Some(main) = main {
                    saved.main = main;
                }
            }
            None => self.shelves.saved.push(Saved {
                name: name.to_string(),
                main: main.unwrap_or_default(),
                wishes,
            }),
        }
    }

    pub(super) fn save_the_spots(&mut self, display: &mut D, time: Time) {
        let Some(name) = self
            .in_use()
            .filter(|profile| profile.saved && self.spots_due.contains(&profile.name))
            .map(|profile| profile.name.clone())
        else {
            return;
        };
        if self.commanded.on_trial() || !self.stands_still() {
            return;
        }
        let Ok(wishes) = self.as_it_is() else {
            return;
        };
        self.shelve();
        for name in self.saved_alike(&name) {
            self.saves(&name, wishes.clone(), None);
        }
        self.gather_profiles();
        self.unshelve();
        self.write_kept(display);
        self.lay_over(time);
    }

    fn saved_alike(&self, name: &str) -> Vec<String> {
        let saved = &self.shelves.saved;
        let Some(one) = saved.iter().find(|saved| saved.name == name) else {
            return Vec::new();
        };
        saved
            .iter()
            .filter(|other| self.spots_due.contains(&other.name) && other.wishes == one.wishes)
            .map(|other| other.name.clone())
            .collect()
    }

    fn copied_with(&self, name: &str, settings: &[Setting]) -> Option<String> {
        let copied = settings.iter().find_map(|setting| match setting {
            Setting::Mirror(copied) => copied.as_ref(),
            _ => None,
        })?;
        match self.mirrors_by_own_name(name) {
            true => Some(copied.clone()),
            false => self.copied_by_the_file(copied),
        }
    }

    fn held_by(&self, place: PlaceId, name: &str) -> Vec<Setting> {
        let settings: Vec<Setting> = self
            .settings_of(Some(place), name)
            .into_iter()
            .map(|(setting, _)| setting)
            .collect();
        let copied = self.copied_with(name, &settings).filter(|own| {
            let of = |(_, known): &&(PlaceId, String)| known == own;
            let there = self.names.iter().find(of);
            own != name
                && there.is_some_and(|(place, _)| {
                    let its = self.settings_of(Some(*place), own);
                    !its.iter().any(|(setting, _)| {
                        matches!(setting, Setting::Off(true) | Setting::Mirror(Some(_)))
                    })
                })
        });
        settings
            .into_iter()
            .filter(|setting| match setting.kind() {
                Kind::Mirror | Kind::Main => false,
                Kind::Scale | Kind::Position => copied.is_none(),
                Kind::Mode | Kind::Turn | Kind::Screen | Kind::Flip => true,
            })
            .chain(copied.iter().map(|own| Setting::Mirror(Some(own.clone()))))
            .collect()
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn as_a_line(setting: &Setting) -> Option<String> {
    let line = setting_as_written(setting);
    match setting {
        Setting::Mode(_) | Setting::Mirror(Some(_)) => {
            let (kind, value) = line.split_once(' ').unwrap_or((&line, ""));
            Some(format!("{kind} {}", quoted(value)))
        }
        Setting::Turn(bach_model::Turn::Upright) => None,
        _ => Some(line),
    }
}

fn for_the_login(main: &[String], wishes: &[Wish]) -> String {
    let mut text = "version 1\n".to_string();
    if !main.is_empty() {
        let names: Vec<String> = main.iter().map(|name| quoted(name)).collect();
        text.push_str(&format!("main-screen {}\n", names.join(" ")));
    }
    for wish in wishes {
        let settings = wish_settings(wish).into_iter().filter(|setting| {
            matches!(
                setting.kind(),
                Kind::Scale | Kind::Turn | Kind::Flip | Kind::Position
            )
        });
        let lines = settings.filter_map(|setting| as_a_line(&setting));
        let lines: String = lines.map(|line| format!("    {line}\n")).collect();
        text.push_str(&format!("output {} {{\n{lines}}}\n", quoted(&wish.name)));
    }
    text
}

fn written(profile: &Profile) -> String {
    let mut text = format!("profile {} {{\n", quoted(&profile.name));
    if !profile.main.is_empty() {
        let names: Vec<String> = profile.main.iter().map(|name| quoted(name)).collect();
        text.push_str(&format!("    main-screen {}\n", names.join(" ")));
    }
    for (called, monitors) in profile.called.iter().zip(&profile.monitors) {
        let lines: Vec<String> = profile
            .wishes
            .iter()
            .find(|wish| monitors.contains(&wish.name))
            .map(wish_settings)
            .unwrap_or_default()
            .iter()
            .filter_map(as_a_line)
            .map(|line| format!("        {line}\n"))
            .collect();
        text.push_str(&match lines.concat() {
            none if none.is_empty() => format!("    output {} {{ }}\n", quoted(called)),
            lines => format!("    output {} {{\n{lines}    }}\n", quoted(called)),
        });
    }
    text.push_str("}\n");
    text
}

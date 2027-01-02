use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use bach_model::{
    Arrangement, Asked, COMMANDED, Change, Chosen, Command, Commanded, Config, Connected,
    ConnectorId, CrtcId, Event, Fit, Grace, Hold, InstanceId, Key, Kind, Layouts, Mode, Model,
    OnTrial, Outcome, PlaceId, Places, Scale, Screen, Seen, Setting, Shows, Size, Snapshot, Spot,
    Standing, Time, Turn, Unsound, Wanted, built_in, closest, on_the_desktop, shows, stays_lit,
};

use crate::blackbox::Journal;
use crate::control;
use crate::control::changing::{self, Done, No, Tried, What};
use crate::control::profiles::Asked as Asks;
use crate::control::spoken::Code;
use crate::control::state::{self, Origin};
use crate::flip::Dark;
use crate::kept::{Kept, Tablet};

use super::repeats::Looks;
use super::{
    Answer, Called, CardId, Clocks, Copied, GIVEN_BACK_ASKED_EVERY, GIVEN_BACK_HELD, Look, Naps,
    Order, PLACES_TOLD, Picture, Profile, Request, Rereads, Socket, Unlit, WAKE_UP_OVERDUE, Wish,
    clock, flip_wished, given_names, hertz, mirror_wished, mode_wished, name_of, off_wished,
    position_wished, preferred_first, shape, since_start, stands_for, turn_wished, wish_settings,
};

mod card;
mod main_screen;
mod profiles;
mod saving;
mod tablets;

use card::{Card, Offer, Plugged, Under};

const STALLED: &str = "a frame did not complete within a second";
pub const FAILING: &str = "its frames keep failing";
const LOST: &str = "its mode could not be changed and the mode it had could not be put back";
const LINK_BROKEN: &str = "its link stays broken";
pub const SCREENS_OFF: &str =
    "the screens are asked off; `bachctl screens on` or a key press lights them again";
pub const SCREENS_ON: &str = "the screens are asked on again";
pub const STARTS_OVER: &str = "Bach found a fault in what it keeps of the screens and starts over; the screens go dark for a moment";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    Asked,
    Dark,
}

pub trait Display {
    type Mode: Clone + PartialEq;

    fn describe(mode: &Self::Mode) -> Mode;
    fn look(&mut self, request: Request) -> bool;
    fn answers_later(&self, card: CardId) -> bool;
    fn can_darken(&self, card: CardId) -> bool;
    fn order(&mut self, card: CardId, order: Order<Self::Mode>);
    fn owned(&mut self, card: CardId) -> bool;
    fn reset(&mut self, card: CardId, until: Until) -> Result<Dark, String>;
    fn light(
        &mut self,
        card: CardId,
        connector: ConnectorId,
        crtc: CrtcId,
        mode: &Self::Mode,
    ) -> Result<(), Unlit>;
    fn fits_beside(
        &mut self,
        card: CardId,
        new: (ConnectorId, CrtcId, &Self::Mode),
        lowered: (ConnectorId, CrtcId, &Self::Mode),
    ) -> Result<(), Unlit>;
    fn switch_off(&mut self, card: CardId, crtc: CrtcId) -> Result<(), String>;
    fn drain(&mut self, card: CardId) -> bool;
    fn blocked(&self, card: CardId) -> Vec<u32>;
    fn let_sleep(&mut self);
    fn asleep_total(&mut self) -> Option<Duration>;
    fn placed(&mut self, places: &[(Socket, PlaceId)]);
    fn turned(&mut self, turns: &[(Socket, Turn)]);
    fn flipped(&mut self, flips: &[Socket]);
    fn mirrored(&mut self, copies: &[(Socket, Copied)]);
    fn arranged(&mut self, spots: &[Spot]);
    fn remember(&mut self, known: &[Arrangement]);
    fn changes_kept(&mut self, kept: &Kept);
    fn for_the_login(&mut self, monitors: &str);
    fn note(&mut self, message: &str);
    fn remark(&mut self, message: &str);
    fn tell(&mut self, message: &str);
    fn now(&self) -> Instant;
}

type Wished = (PlaceId, Setting);

struct Numbered {
    place: PlaceId,
    key: Option<Key>,
    port: bach_model::Port,
    name: String,
    number: u64,
}

struct Darkness {
    dark: Vec<PlaceId>,
    shut: Vec<PlaceId>,
    all_shut: bool,
    kept: Option<PlaceId>,
}

pub struct Driver<D: Display> {
    cards: Vec<Card<D::Mode>>,
    places: Places,
    given: Vec<PlaceId>,
    untold: u64,
    seats: Vec<(Socket, PlaceId)>,
    desk: Vec<Screen>,
    lit: Vec<(PlaceId, Size)>,
    wishes: Vec<Wish>,
    file: Vec<Wish>,
    base: Vec<Wish>,
    profiles: Vec<Profile>,
    written_profiles: Vec<Profile>,
    file_main: Vec<String>,
    main: Option<PlaceId>,
    tablet: Tablet,
    trying: Option<saving::Trying>,
    untold_profile: Option<String>,
    spots_due: BTreeSet<String>,
    told_the_login: Option<String>,
    using: Option<String>,
    using_told: Option<(usize, usize)>,
    shelves: Kept,
    commanded: Commanded,
    modes: Vec<(PlaceId, Vec<Mode>)>,
    run_out_untold: bool,
    written: Kept,
    called: Vec<(Socket, Called)>,
    numbers: Vec<Numbered>,
    numbered: u64,
    looks: Vec<(PlaceId, String, Look, Option<String>)>,
    mirrored: Vec<(Socket, Copied)>,
    names: Vec<(PlaceId, String)>,
    named: Vec<bach_config::Name>,
    aliases: Vec<(PlaceId, String)>,
    fits: Vec<(PlaceId, Wanted, Chosen)>,
    dark: Vec<PlaceId>,
    lid: Option<bool>,
    lit_when_alone: bool,
    shut: Vec<PlaceId>,
    all_shut: bool,
    kept: Option<PlaceId>,
    unlit: Vec<PlaceId>,
    unsound: Option<Unsound>,
    layouts: Layouts,
    grace: Grace,
    settles: Option<Time>,
    around: bool,
    requested: bool,
    stopped: bool,
    places_held: bool,
    asleep: bool,
    naps: Naps,
    unannounced: bool,
    found: bool,
    jumped: bool,
    slept_at: Option<Instant>,
    deadline: Option<Time>,
    started: Instant,
    journal: Option<Journal>,
    check: fn(&Model) -> Option<String>,
    mends: bool,
    fault: Option<String>,
    mended: Option<(u64, String)>,
}

impl<D: Display> Driver<D> {
    pub fn new(
        config: Config,
        cards: &[CardId],
        grace: Grace,
        layouts: Vec<Arrangement>,
        started: Instant,
    ) -> Self {
        Self {
            cards: cards.iter().map(|id| Card::new(*id, config)).collect(),
            places: Places::new(grace),
            given: Vec::new(),
            untold: 0,
            seats: Vec::new(),
            desk: Vec::new(),
            lit: Vec::new(),
            wishes: Vec::new(),
            file: Vec::new(),
            base: Vec::new(),
            profiles: Vec::new(),
            written_profiles: Vec::new(),
            file_main: Vec::new(),
            main: None,
            tablet: Tablet::default(),
            trying: None,
            untold_profile: None,
            spots_due: BTreeSet::new(),
            told_the_login: None,
            using: None,
            using_told: None,
            shelves: Kept::default(),
            commanded: Commanded::default(),
            modes: Vec::new(),
            run_out_untold: false,
            written: Kept::default(),
            called: Vec::new(),
            numbers: Vec::new(),
            numbered: 0,
            looks: Vec::new(),
            mirrored: Vec::new(),
            names: Vec::new(),
            named: Vec::new(),
            aliases: Vec::new(),
            fits: Vec::new(),
            dark: Vec::new(),
            lid: None,
            lit_when_alone: false,
            shut: Vec::new(),
            all_shut: false,
            kept: None,
            unlit: Vec::new(),
            unsound: None,
            layouts: Layouts::new(layouts),
            grace,
            settles: None,
            around: false,
            requested: true,
            stopped: false,
            places_held: false,
            asleep: false,
            naps: Naps::default(),
            unannounced: false,
            found: false,
            jumped: false,
            slept_at: None,
            deadline: None,
            started,
            journal: None,
            check: Model::broken,
            mends: !cfg!(debug_assertions),
            fault: None,
            mended: None,
        }
    }

    pub fn opens(&mut self, id: CardId, config: Config, now: Instant) {
        let time = self.time(now);
        if self.card(id).is_some() {
            return;
        }
        let mut card = Card::new(id, config);
        card.away = self.away();
        card.offer = self.cards.iter().find_map(|other| other.offer);
        let now = [
            (self.standing_by(), Event::Standby),
            (self.asleep, Event::Sleeping),
            (card.away, Event::Paused),
        ];
        self.cards.push(card);
        for (_, event) in now.into_iter().filter(|(holds, _)| *holds) {
            self.handle(id, event, time);
        }
        self.requested = true;
    }

    #[cfg(test)]
    pub fn mend(&mut self, mends: bool) {
        self.mends = mends;
    }

    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    pub fn mended(&self) -> Option<(u64, &str)> {
        self.mended
            .as_ref()
            .map(|(times, last)| (*times, last.as_str()))
    }

    pub fn keep(&mut self, journal: Journal) {
        self.journal = Some(journal);
    }

    pub fn give_profiles(&mut self, profiles: Vec<Profile>) {
        self.written_profiles = profiles;
        self.gather_profiles();
    }

    pub fn wish(&mut self, wishes: Vec<Wish>) {
        self.file = wishes;
        self.shelve();
        self.unshelve();
    }

    pub fn keeps_the_panel_lit_when_alone(&mut self, lit: bool) {
        self.lit_when_alone = lit;
    }

    pub fn lid(&mut self, display: &mut D, closed: bool, now: Instant) {
        let was = self.lid.replace(closed).unwrap_or_default();
        if was == closed {
            return;
        }
        let said = if closed { LID_CLOSED } else { LID_OPEN };
        display.tell(said);
        self.write_down("lid", said);
        self.handle_all(&Event::Hotplug, self.time(now));
        self.requested = true;
    }

    fn built_in(&self, place: PlaceId) -> bool {
        self.places
            .places()
            .iter()
            .any(|known| known.id == place && built_in(&known.port))
    }

    pub fn docked(&self) -> bool {
        self.lid.is_some()
            && self
                .places
                .places()
                .iter()
                .any(|place| !built_in(&place.port))
    }

    pub fn dark_under_the_lid(&self) -> bool {
        self.all_shut
    }

    pub fn lid_is_closed(&self) -> bool {
        self.lid == Some(true)
    }

    pub fn lid_told(&self) -> Option<Vec<u64>> {
        self.lid_is_closed()
            .then(|| self.shut.iter().map(|place| place.0).collect())
    }

    pub fn restore(&mut self, display: &mut D, kept: Kept) {
        self.shelve();
        self.written = kept.clone();
        self.tablet.clone_from(&kept.tablet);
        self.shelves = kept;
        self.gather_profiles();
        self.drop_what_the_file_gives();
        self.unshelve();
        self.write_kept(display);
    }

    fn write_kept(&mut self, display: &mut D) {
        let kept = self.all_kept();
        if kept != self.written {
            display.changes_kept(&kept);
            self.written = kept;
        }
    }

    pub fn settings_changed(
        &mut self,
        display: &mut D,
        wishes: Vec<Wish>,
        grace: Grace,
        now: Instant,
    ) {
        if self.shelve() {
            display.tell(TRIAL_ENDED_BY_A_SAVE);
            self.write_down("command", TRIAL_ENDED_BY_A_SAVE);
            self.layouts.put_back();
        }
        self.file = wishes;
        self.drop_what_the_file_gives();
        self.pick();
        self.tell_profile(display);
        self.unshelve();
        self.write_kept(display);
        self.grace = grace;
        self.places.keep_for(grace);
        self.handle_all(&Event::Hotplug, self.time(now));
        self.requested = true;
    }

    pub fn command(
        &mut self,
        display: &mut D,
        now: Instant,
        who: &control::Who,
        setting: Setting,
    ) -> String {
        let said = setting_as_written(&setting);
        let place = match self.told(who, setting).and_then(|wished| {
            let place = wished.0;
            self.change(display, now, &[wished], BACHCTL)
                .map(|()| place)
        }) {
            Ok(place) => place,
            Err(no) => return refused(&no.text),
        };
        let changed = format!("{}: {said}", self.place_shown(place));
        match self.commanded.left(self.time(now)) {
            Some(left) => control::answered(&format!(
                "{changed}; it is put back in {} s unless `bachctl keep` keeps it",
                left.div_ceil(1_000)
            )),
            None => control::answered(&format!("{changed}; {NOTHING_ON_TRIAL}")),
        }
    }

    fn told(&self, who: &control::Who, setting: Setting) -> Result<Wished, No> {
        let unknown = |who: String| {
            let why = format!("{who} is not a monitor Bach knows");
            no(Code::Monitor, None, why)
        };
        let (place, _) = self.monitor(who).ok_or_else(|| unknown(who_written(who)))?;
        let setting = match setting {
            Setting::Mirror(Some(copied)) => match self.copied_monitor(&copied) {
                Some((_, own)) => Setting::Mirror(Some(own)),
                None => return Err(unknown(copied)),
            },
            other => other,
        };
        Ok((place, setting))
    }

    pub fn screen_tool_asks(
        &mut self,
        display: &mut D,
        now: Instant,
        asked: Vec<(Socket, Vec<Setting>)>,
        test: bool,
    ) -> Result<(), String> {
        let mut wished: Vec<Wished> = Vec::new();
        for (socket, settings) in asked {
            let seat = self.seats.iter().find(|(known, _)| *known == socket);
            let Some((_, place)) = seat else {
                return Err(format!(
                    "connector {} is not a monitor Bach knows",
                    socket.connector.0
                ));
            };
            wished.extend(settings.into_iter().map(|setting| (*place, setting)));
        }
        let done = match test {
            true => self.would_change(display, now, &wished).map(|_| ()),
            false => self.change(display, now, &wished, "a screen tool"),
        };
        done.map_err(|no| no.text)
    }

    fn would_change(
        &mut self,
        display: &mut D,
        now: Instant,
        wished: &[Wished],
    ) -> Result<Commanded, No> {
        let time = self.time(now);
        self.watch_trial(time);
        self.tell_run_out(display);
        let mut named: Vec<(&str, &Setting)> = Vec::new();
        for (at, (place, setting)) in wished.iter().enumerate() {
            let line = Some(at.saturating_add(1));
            let name = self.only_name(*place, line)?;
            if let Setting::Mirror(Some(copied)) = setting {
                self.only_one(copied, line)?;
            }
            if let Some(why) = self.refuses(*place, name, setting) {
                return Err(no(Code::Setting, line, why));
            }
            named.push((name, setting));
        }
        for (at, ((place, setting), (name, _))) in wished.iter().zip(&named).enumerate() {
            if *setting == Setting::Main
                && let Some(why) = self.refuses_main(*place, name, &named)
            {
                return Err(no(Code::Setting, Some(at.saturating_add(1)), why));
            }
        }
        let mut commanded = self.commanded.clone();
        for (name, setting) in named {
            commanded
                .change(name, setting.clone(), time)
                .map_err(|_| no(Code::Full, None, no_room()))?;
        }
        Ok(commanded)
    }

    fn change(
        &mut self,
        display: &mut D,
        now: Instant,
        wished: &[Wished],
        by: &str,
    ) -> Result<(), No> {
        let commanded = self.would_change(display, now, wished)?;
        if wished.is_empty() {
            return Ok(());
        }
        let time = self.time(now);
        let fresh = !self.commanded.on_trial();
        self.commanded = commanded;
        if fresh && self.commanded.on_trial() {
            self.layouts.hold();
        }
        self.watch_trial(time);
        for (place, setting) in wished {
            display.tell(&format!(
                "{by} changed {}: {}",
                self.place_shown(*place),
                setting_as_written(setting)
            ));
            let written = self.setting_written_down(setting);
            self.write_down("command", &format!("{by}: place {} {written}", place.0));
        }
        self.lay_over(time);
        Ok(())
    }

    fn place_shown(&self, place: PlaceId) -> String {
        let name = self.given_to(place).or_else(|| self.name(place));
        format!("place {} ({})", place.0, name.unwrap_or_default())
    }

    fn only_name(&self, place: PlaceId, line: Option<usize>) -> Result<&str, No> {
        let name = self.name(place).ok_or_else(|| {
            let why = format!("place {} has no monitor any more", place.0);
            no(Code::Monitor, line, why)
        })?;
        self.only_one(name, line).map(|()| name)
    }

    fn only_one(&self, name: &str, line: Option<usize>) -> Result<(), No> {
        let same = self.names.iter().filter(|(_, known)| known == name);
        match same.count() > 1 {
            true => Err(no(
                Code::Ambiguous,
                line,
                format!("more than one monitor is called {name}; a change cannot tell them apart"),
            )),
            false => Ok(()),
        }
    }

    pub fn tried(&mut self, display: &mut D, now: Instant, tried: Tried) -> Result<Done, No> {
        let time = self.time(now);
        self.watch_trial(time);
        self.tell_run_out(display);
        let saw = match &tried {
            Tried::Change { saw, .. } => *saw,
            Tried::Keep(trial) | Tried::Revert(trial) => Some(*trial),
            Tried::Profile { saw, .. } => *saw,
            Tried::Tablet(_) => None,
        };
        let names_none = match &tried {
            Tried::Profile { asked, .. } => !matches!(asked, Asks::Use(_)),
            Tried::Tablet(_) => true,
            Tried::Change { .. } | Tried::Keep(_) | Tried::Revert(_) => false,
        };
        let runs = self.trial(now).map(|trial| trial.number);
        if !names_none && saw != runs {
            return Err(no(Code::Trial, None, OTHER_TRIAL.to_string()));
        }
        match tried {
            Tried::Change { asked, .. } => {
                let wished = self.numbered(&asked)?;
                self.change(display, now, &wished, "a program")?;
                Ok(Done::Changed(self.trial(now).map(|trial| trial.number)))
            }
            Tried::Profile { asked, .. } => self.profile_asked(display, now, asked),
            Tried::Tablet(asked) => self.tablet_asked(display, asked),
            Tried::Keep(_) => {
                self.keep_trial(display, now);
                Ok(Done::Settled)
            }
            Tried::Revert(_) => {
                self.revert_trial(display, now);
                Ok(Done::Settled)
            }
        }
    }

    fn place_numbered(&self, number: u64, line: Option<usize>) -> Result<PlaceId, No> {
        let place = self
            .numbers
            .iter()
            .find(|numbered| numbered.number == number)
            .map(|numbered| numbered.place)
            .filter(|place| self.seats.iter().any(|(_, seat)| seat == place));
        place.ok_or_else(|| {
            let why = format!("there is no monitor with the number {number} any more");
            no(Code::Monitor, line, why)
        })
    }

    fn numbered(&self, asked: &[changing::Asked]) -> Result<Vec<Wished>, No> {
        let wished = asked.iter().zip(1..).map(|(asked, line)| {
            let line = Some(line);
            let place = self.place_numbered(asked.monitor, line)?;
            let setting = match &asked.what {
                What::Mirror(copied) => {
                    let copied = self.only_name(self.place_numbered(*copied, line)?, line)?;
                    Setting::Mirror(Some(copied.to_string()))
                }
                What::Setting(setting) => setting.clone(),
            };
            Ok((place, setting))
        });
        wished.collect()
    }

    pub fn keep_trial(&mut self, display: &mut D, now: Instant) -> String {
        let time = self.time(now);
        self.watch_trial(time);
        self.tell_run_out(display);
        if self.commanded.keep(time) {
            self.layouts.let_go();
            self.keep_in_profile(time);
            self.requested = true;
            self.write_kept(display);
            self.write_down("command", TRIAL_KEPT);
            control::answered(TRIAL_KEPT)
        } else {
            control::answered(NO_TRIAL)
        }
    }

    pub fn revert_trial(&mut self, display: &mut D, now: Instant) -> String {
        let time = self.time(now);
        self.watch_trial(time);
        if self.tell_run_out(display) {
            return control::answered(NO_TRIAL);
        }
        if self.commanded.revert() {
            self.write_down("command", TRIAL_REVERTED);
            if self.switch_back() {
                self.tell_profile(display);
            }
            self.lay_over(time);
            control::answered(TRIAL_REVERTED)
        } else {
            control::answered(NO_TRIAL)
        }
    }

    pub fn commanded(&self, now: Instant) -> control::Commanded {
        let time = self.time(now);
        let settings = self
            .changed_with_bachctl()
            .into_iter()
            .map(|(name, setting, _)| {
                let place = self
                    .names
                    .iter()
                    .find(|(_, known)| known == name)
                    .map(|(place, _)| *place);
                let shown = place.and_then(|place| self.given_to(place)).unwrap_or(name);
                (
                    place.map(|place| place.0),
                    shown.to_string(),
                    setting_as_written(setting),
                )
            })
            .collect();
        control::Commanded {
            settings,
            left_ms: self.commanded.left(time),
            stopped: self.unseen(),
            switches: self.trying.as_ref().map(|trying| {
                trying
                    .choice
                    .as_ref()
                    .map_or_else(|| "none".to_string(), |name| format!("\"{name}\""))
            }),
        }
    }

    fn monitor(&self, who: &control::Who) -> Option<(PlaceId, String)> {
        let place = match who {
            control::Who::Place(number) => PlaceId(*number),
            control::Who::Named(named) => self
                .aliases
                .iter()
                .find(|(_, given)| given == named)
                .or_else(|| self.names.iter().find(|(_, name)| name == named))
                .map(|(place, _)| *place)?,
        };
        self.names
            .iter()
            .find(|(known, _)| *known == place)
            .map(|(place, name)| (*place, name.clone()))
    }

    pub fn grace(&self) -> Grace {
        self.grace
    }

    fn commanded_origin(&self, name: &str, setting: &Setting) -> Origin {
        if *setting == Setting::Main && self.commanded.main_on_trial() == Some(name) {
            return Origin::Trial;
        }
        let kept = self
            .commanded
            .kept()
            .any(|(known, held)| known == name && held == setting);
        if kept { Origin::Kept } else { Origin::Trial }
    }

    fn settings_of(&self, place: Option<PlaceId>, name: &str) -> Vec<(Setting, Origin)> {
        let file: Vec<Setting> = self
            .file
            .iter()
            .find(|wish| wish.name == name)
            .map(wish_settings)
            .unwrap_or_default();
        let guessed = self
            .looks
            .iter()
            .find(|(known, called, look, _)| {
                Some(*known) == place && called == name && look.guessed && look.shows == Shows::Own
            })
            .map(|(_, _, look, _)| Setting::Scale(look.scale));
        let profile = self
            .profile_wish(name)
            .map(wish_settings)
            .unwrap_or_default();
        let beneath = &self.shelves.without;
        KINDS_SHOWN
            .into_iter()
            .filter_map(|kind| {
                if let Some(setting) = self.commanded.get(name, kind) {
                    let origin = self.commanded_origin(name, setting);
                    return Some((setting.clone(), origin));
                }
                let given = |settings: &[Setting], origin: Origin| {
                    settings
                        .iter()
                        .find(|setting| setting.kind() == kind)
                        .map(|setting| (setting.clone(), origin))
                };
                let kept = || {
                    beneath
                        .iter()
                        .find(|(known, setting)| known == name && setting.kind() == kind)
                        .map(|(_, setting)| (setting.clone(), Origin::Kept))
                };
                let found = match self.profile_gives(name, kind) {
                    true => given(&profile, Origin::Profile),
                    false => kept().or_else(|| given(&file, Origin::File)),
                };
                found.or_else(|| {
                    guessed
                        .clone()
                        .filter(|_| kind == Kind::Scale)
                        .map(|setting| (setting, Origin::Guess))
                })
            })
            .chain(
                self.named_main_by(name)
                    .map(|origin| (Setting::Main, origin)),
            )
            .collect()
    }

    pub fn trial(&self, now: Instant) -> Option<OnTrial> {
        self.commanded.trial(self.time(now))
    }

    pub fn numbers(&self) -> BTreeMap<u64, u64> {
        self.numbers
            .iter()
            .map(|numbered| (numbered.place.0, numbered.number))
            .collect()
    }

    pub fn number_of(&self, place: u64) -> Option<u64> {
        self.numbers
            .iter()
            .find(|numbered| numbered.place.0 == place)
            .map(|numbered| numbered.number)
    }

    pub fn monitors_told(&self) -> Vec<state::Monitor> {
        let statuses: Vec<(Socket, control::MonitorStatus)> = self.statuses().collect();
        let mut told: Vec<state::Monitor> = self
            .names
            .iter()
            .map(|(place, name)| {
                let socket = self
                    .seats
                    .iter()
                    .find(|(_, seat)| seat == place)
                    .map(|(socket, _)| *socket);
                let port = socket.and_then(|socket| {
                    self.called
                        .iter()
                        .find(|(known, _)| *known == socket)
                        .map(|(_, called)| called.port.clone())
                });
                let status = socket.and_then(|socket| {
                    statuses
                        .iter()
                        .find(|(known, _)| *known == socket)
                        .map(|(_, status)| status)
                });
                let standing = match (status, &port) {
                    (_, None) => UNPLUGGED,
                    (Some(status), _) => standing_told(status.showing),
                    (None, _) if self.shut.contains(place) => LID_STANDING,
                    (None, _) if self.dark.contains(place) => SWITCHED_OFF,
                    (None, _) => SETTING_UP,
                };
                state::Monitor {
                    id: self.number_of(place.0),
                    place: Some(place.0),
                    name: name.clone(),
                    given: self.given_to(*place).map(str::to_string),
                    port,
                    standing,
                    why: status.and_then(|status| status.why.clone()),
                    shows: None,
                    modes: socket
                        .map(|socket| self.modes_of(socket))
                        .unwrap_or_default()
                        .into_iter()
                        .map(mode_seen)
                        .collect(),
                    settings: self.settings_of(Some(*place), name),
                }
            })
            .collect();
        let mut absent: Vec<&str> = self
            .changed_with_bachctl()
            .into_iter()
            .map(|(name, ..)| name)
            .filter(|name| !self.names.iter().any(|(_, known)| known == name))
            .collect();
        absent.sort_unstable();
        absent.dedup();
        told.extend(absent.into_iter().map(|name| state::Monitor {
            id: None,
            place: None,
            name: name.to_string(),
            given: name_of(&self.named, name).map(str::to_string),
            port: None,
            standing: UNPLUGGED,
            why: None,
            shows: None,
            modes: Vec::new(),
            settings: self.settings_of(None, name),
        }));
        told
    }

    fn number(&mut self, sockets: &[Socket], connected: &[Connected], seen: &Seen) {
        for ((socket, monitor), given) in sockets.iter().zip(connected).zip(&seen.places) {
            let name = self
                .called
                .iter()
                .find(|(known, _)| known == socket)
                .map(|(_, called)| called.name.clone())
                .unwrap_or_default();
            let returned = seen.changes.iter().any(
                |change| matches!(change, Change::Returned { place, .. } if *place == given.place),
            );
            let alike = |key: &Option<Key>| *key == monitor.key;
            let sure = monitor.key.as_ref().is_some_and(|key| key.serial.is_some())
                && connected.iter().filter(|other| alike(&other.key)).count() == 1
                && self
                    .numbers
                    .iter()
                    .filter(|numbered| alike(&numbered.key))
                    .count()
                    <= 1;
            let known = self.numbers.iter_mut().find(|numbered| {
                numbered.place == given.place
                    && alike(&numbered.key)
                    && numbered.name == name
                    && (sure || (!returned && numbered.port == monitor.port))
            });
            if let Some(known) = known {
                known.port.clone_from(&monitor.port);
                continue;
            }
            self.numbers
                .retain(|numbered| numbered.place != given.place);
            self.numbered = self.numbered.saturating_add(1);
            self.numbers.push(Numbered {
                place: given.place,
                key: monitor.key.clone(),
                port: monitor.port.clone(),
                name,
                number: self.numbered,
            });
        }
    }

    pub fn settings_shown(&self) -> Vec<String> {
        let mut places: Vec<&(PlaceId, String)> = self.names.iter().collect();
        places.sort_by_key(|(place, _)| *place);
        let mut lines: Vec<String> = Vec::new();
        if !self.profiles.is_empty() {
            lines.push(self.profile_said());
        }
        if self.main.is_some() || !self.main_named().is_empty() {
            lines.extend(self.main_shown());
        }
        for (place, name) in places.into_iter().take(PLACES_TOLD) {
            let parts: Vec<String> = self
                .settings_of(Some(*place), name)
                .iter()
                .map(|(setting, origin)| {
                    format!("{} ({})", setting_as_written(setting), origin_said(*origin))
                })
                .collect();
            let shown = if parts.is_empty() {
                NOTHING_SET.to_string()
            } else {
                parts.join(", ")
            };
            lines.push(format!(
                "place {} {}: {shown}",
                place.0,
                called_as(name, self.given_to(*place))
            ));
        }
        let away: Vec<String> = self
            .changed_with_bachctl()
            .into_iter()
            .filter(|(name, ..)| !self.names.iter().any(|(_, known)| known == name))
            .map(|(name, setting, origin)| {
                format!(
                    "\"{name}\", not here: {} ({})",
                    setting_as_written(setting),
                    origin_said(origin)
                )
            })
            .take(PLACES_TOLD)
            .collect();
        lines.extend(away);
        lines.iter().map(|line| visible(line)).collect()
    }

    pub fn held(&self) -> Vec<PlaceId> {
        self.places
            .places()
            .iter()
            .filter(|place| matches!(place.standing, Standing::Held { .. }))
            .map(|place| place.id)
            .collect()
    }

    pub fn named_places(&self) -> Vec<(PlaceId, String, Option<String>)> {
        self.names
            .iter()
            .map(|(place, own)| {
                (
                    *place,
                    own.clone(),
                    name_of(&self.named, own).map(str::to_string),
                )
            })
            .collect()
    }

    fn given_to(&self, place: PlaceId) -> Option<&str> {
        self.aliases
            .iter()
            .find(|(known, _)| *known == place)
            .map(|(_, given)| given.as_str())
    }

    fn copied_monitor(&self, copied: &str) -> Option<(PlaceId, String)> {
        self.monitor(&control::Who::Named(copied.to_string()))
            .or_else(|| self.lowest_seated(stands_for(&self.named, copied)?))
    }

    fn lowest_seated(&self, monitors: &[String]) -> Option<(PlaceId, String)> {
        self.seats
            .iter()
            .filter_map(|(_, place)| {
                self.names
                    .iter()
                    .find(|(known, name)| known == place && monitors.contains(name))
            })
            .min_by_key(|(place, _)| *place)
            .map(|(place, name)| (*place, name.clone()))
    }

    fn copied_by_the_file(&self, copied: &str) -> Option<String> {
        match stands_for(&self.named, copied) {
            Some(monitors) => self.lowest_seated(monitors).map(|(_, name)| name),
            None => Some(copied.to_string()),
        }
    }

    pub fn give_names(&mut self, named: Vec<bach_config::Name>) {
        let before = std::mem::take(&mut self.aliases);
        let same: Vec<(PlaceId, String)> = before
            .into_iter()
            .filter(|(place, _)| {
                self.names
                    .iter()
                    .find(|(known, _)| known == place)
                    .is_some_and(|(_, monitor)| {
                        name_of(&self.named, monitor) == name_of(&named, monitor)
                    })
            })
            .collect();
        self.named = named;
        self.aliases = given_names(&self.named, &self.names, &same);
    }

    fn refuses(&self, place: PlaceId, name: &str, setting: &Setting) -> Option<String> {
        match setting {
            Setting::Mode(wanted) => {
                let modes = self
                    .modes
                    .iter()
                    .find(|(known, _)| *known == place)
                    .map(|(_, modes)| modes.as_slice())
                    .unwrap_or_default();
                if modes.is_empty() {
                    return Some(format!(
                        "the monitor of place {} is not plugged in; Bach does not know its modes",
                        place.0
                    ));
                }
                let fits =
                    closest(*wanted, modes).is_some_and(|chosen| chosen.fit == Fit::AsWanted);
                (!fits).then(|| lacks(place, *wanted, modes))
            }
            Setting::Mirror(Some(copied)) => (copied == name).then(|| MIRRORS_ITSELF.to_string()),
            Setting::Off(false) if self.shut.contains(&place) => Some(format!(
                "the lid is closed; open it, and ask again if the monitor of place {} is dark then",
                place.0
            )),
            _ => None,
        }
    }

    fn setting_written_down(&self, setting: &Setting) -> String {
        match setting {
            Setting::Mirror(Some(copied)) => {
                let place = self.copied_monitor(copied);
                match place {
                    Some((place, _)) => format!("mirror place {}", place.0),
                    None => "mirror a monitor that is gone".to_string(),
                }
            }
            other => setting_as_written(other),
        }
    }

    fn unseen(&self) -> bool {
        self.away() || self.asleep || self.standing_by()
    }

    fn watch_trial(&mut self, time: Time) {
        if self.commanded.ran_out(time) {
            self.write_down("command", TRIAL_RAN_OUT);
            self.run_out_untold = true;
            self.layouts.put_back();
            if !self.switch_back() {
                self.lay_wishes();
            }
            for card in self.ids() {
                self.feed(card, Event::Hotplug, time);
                self.sound(card, time);
            }
            self.requested = true;
        }
        if self.unseen() {
            self.commanded.stop(time);
        } else {
            self.commanded.go_on(time);
        }
    }

    fn tell_run_out(&mut self, display: &mut D) -> bool {
        let untold = std::mem::take(&mut self.run_out_untold);
        if untold {
            display.tell(TRIAL_RAN_OUT);
        }
        self.tell_profile(display);
        untold
    }

    fn forget_gone(&mut self, display: &mut D, before: Vec<String>, time: Time) {
        let gone: Vec<String> = before
            .into_iter()
            .filter(|name| !self.names.iter().any(|(_, known)| known == name))
            .collect();
        let mut undone = false;
        for name in gone {
            if self.commanded.gone(&name) {
                display.tell(&format!(
                    "{name} is gone; its changes made with bachctl are put back"
                ));
                self.write_down(
                    "command",
                    "a monitor is gone; its changes made with bachctl are put back",
                );
                undone = true;
            }
        }
        if undone {
            self.lay_over(time);
        }
    }

    fn lay_over(&mut self, time: Time) {
        if !self.commanded.on_trial() {
            self.layouts.put_back();
        }
        self.lay_wishes();
        self.handle_all(&Event::Hotplug, time);
        self.requested = true;
    }

    pub fn called(&self) -> &[(Socket, Called)] {
        &self.called
    }

    pub fn modes_of(&self, socket: Socket) -> Vec<Mode> {
        self.seats
            .iter()
            .find(|(known, _)| *known == socket)
            .and_then(|(_, place)| self.modes.iter().find(|(known, _)| known == place))
            .map(|(_, modes)| modes.clone())
            .unwrap_or_default()
    }

    pub fn looks(&self) -> Vec<(PlaceId, Look)> {
        self.looks
            .iter()
            .map(|(place, _, look, _)| (*place, *look))
            .collect()
    }

    fn write_down(&self, kind: &'static str, text: &str) {
        if let Some(journal) = &self.journal {
            journal.record(kind, text);
        }
    }

    fn said_of(&self, card: CardId, text: &str) -> String {
        match self.cards.len() > 1 {
            true => format!("{card}: {text}"),
            false => text.to_string(),
        }
    }

    fn write_of(&self, card: CardId, kind: &'static str, text: &str) {
        self.write_down(kind, &self.said_of(card, text));
    }

    fn write_looks(&self, card: CardId, looks: &Looks) {
        if let Some(journal) = &self.journal {
            let count = self.said_of(card, &looks.count);
            let whole = self.said_of(card, &looks.whole);
            journal.record_or_whole("quiet", &count, &whole);
        }
    }

    fn write_untold(&mut self, card: CardId) {
        let untold = self.card_mut(card).and_then(|card| card.repeats.untold());
        if let Some(looks) = untold {
            self.write_looks(card, &looks);
        }
    }

    fn ids(&self) -> Vec<CardId> {
        self.cards.iter().map(|card| card.id).collect()
    }

    fn card(&self, id: CardId) -> Option<&Card<D::Mode>> {
        self.cards.iter().find(|card| card.id == id)
    }

    fn card_mut(&mut self, id: CardId) -> Option<&mut Card<D::Mode>> {
        self.cards.iter_mut().find(|card| card.id == id)
    }

    fn away(&self) -> bool {
        self.cards.iter().all(|card| card.away)
    }

    fn standing_by(&self) -> bool {
        self.cards.iter().any(|card| card.model.standby())
    }

    fn handle_all(&mut self, event: &Event, time: Time) {
        for card in self.ids() {
            self.handle(card, event.clone(), time);
        }
    }

    fn handle(&mut self, card: CardId, event: Event, time: Time) {
        self.feed(card, event, time);
        self.sound(card, time);
        self.watch_trial(time);
    }

    fn feed(&mut self, id: CardId, event: Event, time: Time) {
        if let Some(lost) = self.journal.as_ref().map(Journal::dropped) {
            let news = self.card_mut(id).is_some_and(|card| {
                card.repeats.lost(lost);
                !card.repeats.holds(&event, time)
            });
            if news {
                self.write_untold(id);
                self.write_of(id, "event", &format!("{event:?}"));
            }
        }
        if let Some(card) = self.card_mut(id) {
            card.model.handle(event, time);
        }
    }

    fn sound(&mut self, id: CardId, time: Time) -> bool {
        let Some(found) = self.card(id).and_then(|card| (self.check)(&card.model)) else {
            return true;
        };
        let found: String = found.chars().take(control::WHY_CAP).collect();
        self.write_of(id, "broken", &found);
        if !self.mends {
            self.fault.get_or_insert(found);
            self.stop();
            return false;
        }
        let times = self.mended.as_ref().map_or(0, |(times, _)| *times);
        self.mended = Some((times.saturating_add(1), found));
        if let Some(card) = self.card_mut(id) {
            card.untold_fault = true;
            card.troubles.clear();
            card.gave_way.clear();
            card.current = false;
            card.probing.something_changed();
        }
        self.feed(id, Event::Broken, time);
        self.requested = true;
        false
    }

    fn time(&self, now: Instant) -> Time {
        clock(now.saturating_duration_since(self.started))
    }

    pub fn hotplug(&mut self, id: CardId, now: Instant) {
        if let Some(card) = self.card_mut(id) {
            card.probing.something_changed();
        }
        self.handle(id, Event::Hotplug, self.time(now));
        self.requested = true;
    }

    pub fn retry(&mut self, now: Instant) -> usize {
        self.put_aside();
        let aside = self.cards.iter().map(|card| card.aside.len()).sum();
        self.handle_all(&Event::Retry, self.time(now));
        self.requested = true;
        aside
    }

    pub fn standby(&mut self, display: &mut D, now: Instant, why: &str) -> bool {
        if self.stopped || self.standing_by() {
            return false;
        }
        self.write_down("power", &format!("screens off: {why}"));
        self.handle_all(&Event::Standby, self.time(now));
        self.tell_run_out(display);
        for card in &mut self.cards {
            card.current = false;
        }
        self.requested = true;
        display.remark(SCREENS_OFF);
        true
    }

    pub fn rouse(&mut self, display: &mut D, now: Instant, why: &str) -> bool {
        if self.stopped || !self.standing_by() {
            return false;
        }
        self.write_down("power", &format!("screens on: {why}"));
        self.handle_all(&Event::Roused, self.time(now));
        self.requested = true;
        display.remark(SCREENS_ON);
        true
    }

    pub fn power(&self) -> control::Power {
        let waits = |card: &Card<D::Mode>| card.away || card.model.needs_reset();
        if !self.standing_by() {
            control::Power::On
        } else if self.asleep || self.cards.iter().any(waits) {
            control::Power::AskedOff
        } else {
            control::Power::Off
        }
    }

    pub fn stalled(&mut self, card: CardId, crtc: CrtcId, now: Instant) -> bool {
        self.set_up_again(card, crtc, now, STALLED.to_owned())
    }

    pub fn lost(&mut self, card: CardId, crtc: CrtcId, now: Instant) -> bool {
        self.set_up_again(card, crtc, now, LOST.to_owned())
    }

    pub fn failing(&mut self, card: CardId, crtc: CrtcId, now: Instant, failure: &str) -> bool {
        self.set_up_again(card, crtc, now, format!("{FAILING}: {failure}"))
    }

    fn set_up_again(&mut self, id: CardId, crtc: CrtcId, now: Instant, why: String) -> bool {
        let lit = self
            .card(id)
            .map(|card| card.lit_on(crtc))
            .unwrap_or_default();
        self.handle(id, Event::Stalled { crtc }, self.time(now));
        self.requested = true;
        let Some(card) = self.card_mut(id) else {
            return false;
        };
        let taken: Vec<InstanceId> = lit
            .into_iter()
            .filter(|id| {
                card.model
                    .outputs()
                    .get(id)
                    .is_some_and(|output| output.hold == Hold::Unknown { crtc })
            })
            .collect();
        for id in &taken {
            card.troubles.insert(*id, why.clone());
        }
        !taken.is_empty()
    }

    pub fn paused(&mut self, display: &mut D, now: Instant) {
        self.places.freeze(self.time(now));
        for id in self.ids() {
            if let Some(card) = self.card_mut(id) {
                for failure in card.doubts.explained(now) {
                    display.note(&failure);
                }
                card.offer = None;
            }
            self.handle(id, Event::Paused, self.time(now));
            if let Some(card) = self.card_mut(id) {
                card.current = false;
                card.away = true;
                card.lets_go();
            }
        }
        self.watch_trial(self.time(now));
        self.tell_run_out(display);
        self.requested = true;
    }

    pub fn resumed(&mut self, display: &mut D, now: Instant) -> bool {
        self.places_held = false;
        let mut back = false;
        for id in self.ids() {
            if display.owned(id) {
                self.take_back(display, id, now);
                back = true;
                continue;
            }
            if self.stopped {
                continue;
            }
            display.remark(
                "the seat gave the display back, but the kernel says it is not Bach's; asking the kernel again for a short while",
            );
            if let Some(card) = self.card_mut(id) {
                card.offer = Some(Offer {
                    since: now,
                    asked: now,
                });
            }
        }
        back
    }

    pub fn confirmed(&mut self, display: &mut D, now: Instant) -> bool {
        let mut back = false;
        for id in self.ids() {
            let Some(offer) = self.card_mut(id).and_then(|card| card.offer.as_mut()) else {
                continue;
            };
            let last = now.saturating_duration_since(offer.since) >= GIVEN_BACK_HELD;
            if !last && now.saturating_duration_since(offer.asked) < GIVEN_BACK_ASKED_EVERY {
                continue;
            }
            offer.asked = now;
            if display.owned(id) {
                self.take_back(display, id, now);
                back = true;
                continue;
            }
            if last {
                let withheld = self.card_mut(id).is_some_and(|card| {
                    card.offer = None;
                    card.away
                });
                display.remark(
                    "the kernel still says the display is not Bach's; waiting for the seat to give it again",
                );
                for other in self.ids() {
                    if withheld && self.card(other).is_some_and(|card| !card.away) {
                        self.handle(other, Event::Hotplug, self.time(now));
                        self.requested = true;
                    }
                }
            }
        }
        back
    }

    fn take_back(&mut self, display: &mut D, id: CardId, now: Instant) {
        self.watch(display, now);
        if let Some(card) = self.card_mut(id) {
            card.offer = None;
            card.away = false;
            card.current = false;
            card.dark_asleep = false;
            card.probing.something_changed();
        }
        if !std::mem::replace(&mut self.places_held, true) {
            self.places.freeze(self.time(now));
        }
        self.handle(id, Event::Resumed, self.time(now));
        self.requested = true;
    }

    pub fn card_replaced(&mut self, display: &mut D, id: CardId, now: Instant) {
        if let Some(card) = self.card_mut(id) {
            for failure in card.doubts.card_gone(now) {
                display.note(&failure);
            }
            card.current = false;
            card.dark_asleep = false;
            card.under = None;
            card.held = None;
            card.rereads = Rereads::default();
            card.reread_raised = false;
            card.directory.forget();
            card.troubles.clear();
            card.gave_way.clear();
            card.probing.something_changed();
        }
        self.handle(id, Event::CardReplaced, self.time(now));
        self.requested = true;
    }

    pub fn sleeping(&mut self, display: &mut D, now: Instant) {
        self.falls_asleep(display, now);
        display.let_sleep();
    }

    pub fn falls_asleep(&mut self, display: &mut D, now: Instant) {
        if self.watch(display, now) == Clocks::Unread {
            self.naps.forget();
        }
        self.places.freeze(self.time(now));
        self.handle_all(&Event::Sleeping, self.time(now));
        for card in &mut self.cards {
            card.current = false;
            card.dark_asleep = false;
            card.lets_go();
        }
        self.asleep = true;
        self.watch_trial(self.time(now));
        self.tell_run_out(display);
        self.unannounced = false;
        self.slept_at = None;
        self.requested = true;
        if self.stopped {
            return;
        }
        for id in self.to_darken() {
            if let Err(error) = self.darkens(display, id) {
                let now = display.now();
                self.doubt(display, id, now, error);
            }
        }
    }

    fn to_darken(&self) -> Vec<CardId> {
        self.cards
            .iter()
            .filter(|card| !card.away && !card.dark_asleep)
            .map(|card| card.id)
            .collect()
    }

    fn darkens(&mut self, display: &mut D, id: CardId) -> Result<(), String> {
        if display.answers_later(id) {
            if let Some(card) = self
                .card_mut(id)
                .filter(|card| card.under.is_none() && display.can_darken(id))
            {
                card.under = Some(Under::Darkening);
                display.order(id, Order::Reset);
            }
            return Ok(());
        }
        let dark = display
            .reset(id, Until::Dark)
            .and_then(|_| self.settle(display, id));
        if let Some(card) = self.card_mut(id) {
            card.dark_asleep = dark.is_ok();
        }
        dark
    }

    pub fn darkens_again(&mut self, display: &mut D) {
        if self.asleep && !self.stopped {
            for id in self.to_darken() {
                let _ = self.darkens(display, id);
            }
        }
    }

    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    pub fn sleeps_dark(&self) -> bool {
        let dark = || self.cards.iter().all(|card| card.dark_asleep);
        self.asleep && (self.stopped || self.away() || dark())
    }

    pub fn looks_since(
        &mut self,
        asleep_total: Option<Duration>,
        display: &mut D,
        now: Instant,
    ) -> Clocks {
        self.naps = asleep_total.map_or_else(Naps::default, Naps::since);
        let clocks = self.watch(display, now);
        self.found = false;
        if clocks == Clocks::Unread {
            self.naps.forget();
        }
        clocks
    }

    pub fn found_a_sleep(&mut self) -> bool {
        std::mem::take(&mut self.found)
    }

    pub fn has_slept(&mut self) -> bool {
        std::mem::take(&mut self.jumped)
    }

    pub fn dark_while_asleep(&self) -> bool {
        self.asleep && self.cards.iter().all(|card| card.dark_asleep)
    }

    pub fn woke(&mut self, display: &mut D, now: Instant) {
        let clocks = self.naps.read(display.asleep_total());
        self.jumped = true;
        let known = self.unannounced && clocks != Clocks::Jumped;
        self.unannounced = false;
        if !known {
            if clocks == Clocks::Unread {
                self.naps.forget();
            }
            self.found = !self.asleep;
            self.start_afresh(now);
        }
    }

    pub fn deaf(&mut self, display: &mut D, now: Instant) {
        if self.asleep {
            self.woke(display, now);
        }
    }

    fn start_afresh(&mut self, now: Instant) {
        self.asleep = false;
        for card in &mut self.cards {
            card.current = false;
            card.probing.something_changed();
        }
        self.places.freeze(self.time(now));
        self.handle_all(&Event::Woke, self.time(now));
        self.requested = true;
    }

    pub fn scanned(&mut self, display: &mut D, answer: Answer<D::Mode>, now: Instant) {
        self.watch(display, now);
        self.requested = true;
        let id = answer.card;
        let time = self.time(now);
        let Some(card) = self.card_mut(id) else {
            return;
        };
        if !card.model.awaits(answer.scan) {
            return;
        }
        let mut picture = match answer.picture {
            Ok(picture) => picture,
            Err(error) => return display.note(&error),
        };
        card.sees(&picture, D::describe);
        let blocked = display.blocked(id);
        for port in &mut picture.ports {
            port.crtcs.retain(|crtc| !blocked.contains(crtc));
        }
        if answer.probed_all {
            card.probing.probed(answer.asked);
        }
        let wishes = self.wishes.clone();
        self.place(display, now);
        let seen = picture.clone();
        let fits = self.wanted_first(id, &mut picture);
        let Some(card) = self.card_mut(id) else {
            return;
        };
        card.rereads.seen(&picture, time);
        let lit: Vec<ConnectorId> = card
            .model
            .published()
            .iter()
            .map(|shown| shown.connector)
            .collect();
        let mut snapshot = card.directory.snapshot(&seen, &picture, &lit, D::describe);
        let dark = self.dark.clone();
        self.switch_off(display, id, &mut snapshot);
        self.other_modes(display, id, fits);
        let event = Event::Scanned {
            scan: answer.scan,
            snapshot,
        };
        self.handle(id, event, time);
        self.others_look_again(id, self.wishes != wishes, &dark, time);
        self.shown(display);
    }

    fn others_look_again(&mut self, seen: CardId, wishes: bool, dark: &[PlaceId], time: Time) {
        let others: BTreeSet<CardId> = self
            .seats
            .iter()
            .filter(|(socket, place)| {
                socket.card != seen && (wishes || dark.contains(place) != self.dark.contains(place))
            })
            .map(|(socket, _)| socket.card)
            .collect();
        for card in others {
            self.handle(card, Event::Hotplug, time);
        }
    }

    fn plugged(&self) -> impl Iterator<Item = &Plugged> {
        self.cards.iter().flat_map(|card| &card.plugged)
    }

    fn place(&mut self, display: &mut D, now: Instant) {
        let (sockets, connected): (Vec<Socket>, Vec<Connected>) = self
            .plugged()
            .map(|plugged| (plugged.socket, plugged.monitor.clone()))
            .unzip();
        let seen = self.places.seen(&connected, self.time(now));
        self.called = self
            .plugged()
            .map(|plugged| (plugged.socket, plugged.called.clone()))
            .collect();
        self.number(&sockets, &connected, &seen);
        let placed: Vec<(Socket, PlaceId)> = sockets
            .into_iter()
            .zip(seen.places.iter().map(|given| given.place))
            .collect();
        display.placed(&placed);
        self.seats = placed;
        let open: Vec<PlaceId> = self.places.places().iter().map(|place| place.id).collect();
        self.layouts.closed(&open);
        self.numbers
            .retain(|numbered| open.contains(&numbered.place));
        let before: Vec<String> = self.names.iter().map(|(_, name)| name.clone()).collect();
        self.names.retain(|(place, _)| open.contains(place));
        for (socket, place) in &self.seats {
            let called = self.called.iter().find(|(known, _)| known == socket);
            if let Some((_, called)) = called {
                self.names.retain(|(known, _)| known != place);
                self.names.push((*place, called.name.clone()));
            }
        }
        self.aliases = given_names(&self.named, &self.names, &self.aliases);
        self.modes = self
            .seats
            .iter()
            .filter_map(|(socket, place)| {
                let plugged = self.plugged().find(|plugged| plugged.socket == *socket)?;
                Some((*place, plugged.modes.clone()))
            })
            .collect();
        self.forget_gone(display, before, self.time(now));
        self.follow_the_monitors(display);
        let turns: Vec<(Socket, Turn)> = self
            .called
            .iter()
            .map(|(socket, called)| (*socket, turn_wished(&self.wishes, called)))
            .collect();
        display.turned(&turns);
        let flips: Vec<Socket> = self
            .called
            .iter()
            .filter(|(_, called)| flip_wished(&self.wishes, called))
            .map(|(socket, _)| *socket)
            .collect();
        display.flipped(&flips);
        for change in seen.changes {
            let (Change::Opened { place } | Change::Returned { place, .. }) = change else {
                continue;
            };
            if self.given.len() < PLACES_TOLD {
                self.given.push(place);
            } else {
                self.untold = self.untold.saturating_add(1);
            }
        }
    }

    fn name(&self, place: PlaceId) -> Option<&str> {
        self.names
            .iter()
            .find(|(known, _)| *known == place)
            .map(|(_, name)| name.as_str())
    }

    fn wanted_first(
        &self,
        card: CardId,
        picture: &mut Picture<D::Mode>,
    ) -> Vec<(PlaceId, Wanted, Chosen)> {
        let mut fits: Vec<(PlaceId, Wanted, Chosen)> = Vec::new();
        for port in &mut picture.ports {
            let socket = card.socket(ConnectorId(port.id));
            let seat = self.seats.iter().find(|(known, _)| *known == socket);
            let (Some((_, place)), Some(modes)) = (seat, port.modes.as_mut()) else {
                continue;
            };
            let wanted = self
                .name(*place)
                .and_then(|name| mode_wished(&self.wishes, name));
            let Some(wanted) = wanted else {
                continue;
            };
            let described: Vec<Mode> = modes.iter().map(D::describe).collect();
            let Some(chosen) = closest(wanted, &described) else {
                continue;
            };
            *modes = preferred_first(modes, |mode| D::describe(mode) == chosen.mode);
            fits.push((*place, wanted, chosen));
        }
        fits
    }

    fn other_modes(
        &mut self,
        display: &mut D,
        card: CardId,
        mut fits: Vec<(PlaceId, Wanted, Chosen)>,
    ) {
        fits.retain(|(place, _, _)| !self.dark.contains(place));
        for fit in &fits {
            let (place, wanted, chosen) = *fit;
            if chosen.fit == Fit::AsWanted || self.fits.contains(fit) {
                continue;
            }
            let name = self.name(place).unwrap_or_default().to_string();
            display.tell(&other_mode(place, &name, wanted, chosen));
            self.write_down("mode", &other_mode_written_down(place, wanted, chosen));
        }
        self.fits.retain(|(place, _, _)| {
            self.seats
                .iter()
                .any(|(socket, seat)| seat == place && socket.card != card)
        });
        self.fits.extend(fits);
    }

    fn darkness(&self, wishes: &[Wish], unlit: &[PlaceId]) -> Darkness {
        let off = |place: PlaceId| {
            self.name(place)
                .is_some_and(|name| off_wished(wishes, name))
        };
        let mut asked: Vec<(PlaceId, bool)> = self
            .places
            .places()
            .iter()
            .map(|place| (place.id, off(place.id)))
            .collect();
        self.lights_the_panel_when_the_others_are_gone(&mut asked, unlit);
        let mut counted: Vec<(PlaceId, bool)> = asked
            .iter()
            .copied()
            .filter(|(place, _)| !unlit.contains(place))
            .collect();
        let closed = self.lid == Some(true);
        let mut shut: Vec<PlaceId> = asked
            .iter()
            .map(|(place, _)| *place)
            .filter(|place| closed && self.built_in(*place))
            .collect();
        if self.lit_when_alone && counted.iter().all(|(place, _)| shut.contains(place)) {
            shut.clear();
        }
        counted.retain(|(place, _)| !shut.contains(place));
        let all_shut = !shut.is_empty() && counted.is_empty();
        let kept = stays_lit(&counted);
        let dark: Vec<PlaceId> = asked
            .iter()
            .filter(|(place, off)| (*off && Some(*place) != kept) || shut.contains(place))
            .map(|(place, _)| *place)
            .collect();
        Darkness {
            dark,
            shut,
            all_shut,
            kept,
        }
    }

    fn switch_off(&mut self, display: &mut D, card: CardId, snapshot: &mut Snapshot) {
        let withheld: BTreeSet<CardId> = self
            .cards
            .iter()
            .filter(|card| card.away && card.offer.is_none())
            .map(|card| card.id)
            .collect();
        let unlit: Vec<PlaceId> = self
            .places
            .places()
            .iter()
            .map(|place| place.id)
            .filter(|place| {
                let seat = self.seats.iter().find(|(_, seat)| seat == place);
                match seat {
                    Some((socket, _)) => {
                        withheld.contains(&socket.card)
                            || self
                                .plugged()
                                .any(|plugged| plugged.socket == *socket && plugged.hopeless)
                    }
                    None => self.unlit.contains(place),
                }
            })
            .collect();
        let Darkness {
            dark,
            shut,
            all_shut,
            kept,
        } = self.darkness(&self.wishes, &unlit);
        for report in &mut snapshot.connectors {
            let socket = card.socket(report.id);
            let seat = self.seats.iter().find(|(known, _)| *known == socket);
            if seat.is_some_and(|(_, place)| dark.contains(place)) {
                report.monitor = None;
            }
        }
        for place in &shut {
            if self.shut.contains(place) {
                continue;
            }
            let name = self.name(*place).unwrap_or_default().to_string();
            display.tell(&format!(
                "place {} is the monitor \"{name}\": dark, because the lid is closed",
                place.0
            ));
            self.write_down("look", &format!("place {} dark under the lid", place.0));
        }
        let switched_off = |place: &PlaceId| dark.contains(place) && !shut.contains(place);
        for place in dark.iter().filter(|place| switched_off(place)) {
            if self.dark.contains(place) && !self.shut.contains(place) {
                continue;
            }
            let name = self.name(*place).unwrap_or_default().to_string();
            display.tell(&format!(
                "place {} is the monitor \"{name}\": switched off by the settings",
                place.0
            ));
            self.write_down("look", &format!("place {} switched off", place.0));
        }
        if let Some(place) = kept
            && self.kept != kept
        {
            let name = self.name(place).unwrap_or_default().to_string();
            display.tell(&format!(
                "the settings switch off every monitor that can show a picture; the monitor \"{name}\" (place {}) stays on",
                place.0
            ));
            self.write_down(
                "look",
                &format!("place {} stays on, all switched off", place.0),
            );
        }
        self.dark = dark;
        self.shut = shut;
        self.all_shut = all_shut;
        self.kept = kept;
        self.unlit = unlit;
    }

    pub fn given(&self) -> (&[PlaceId], u64) {
        (&self.given, self.untold)
    }

    pub fn desktop(&self) -> &[Spot] {
        self.layouts.shown()
    }

    fn desk_now(&self) -> Vec<Screen> {
        let mut sizes: Vec<(PlaceId, Size)> = self
            .desk
            .iter()
            .filter(|screen| self.lit.iter().any(|(place, _)| *place == screen.place))
            .map(|screen| (screen.place, screen.size))
            .collect();
        for lit in &self.lit {
            put(&mut sizes, *lit);
        }
        sizes
            .into_iter()
            .filter_map(|(id, size)| {
                let place = self.places.places().iter().find(|place| place.id == id)?;
                Some(Screen {
                    place: id,
                    monitor: Connected {
                        key: place.key.clone(),
                        port: place.port.clone(),
                    },
                    size,
                    wished: self
                        .name(id)
                        .and_then(|name| position_wished(&self.wishes, name)),
                })
            })
            .collect()
    }

    fn copies(&self, fresh: &[(PlaceId, String, Look, Size)]) -> Vec<(PlaceId, PlaceId)> {
        let here: Vec<(PlaceId, &str)> = self
            .seats
            .iter()
            .filter_map(|(socket, place)| {
                let (_, called) = self.called.iter().find(|(known, _)| known == socket)?;
                Some((*place, called.name.as_str()))
            })
            .collect();
        let lit: Vec<(PlaceId, &str)> = self
            .lit
            .iter()
            .filter_map(|(place, _)| {
                let fresh = fresh.iter().map(|(known, name, ..)| (known, name));
                let looks = self.looks.iter().map(|(known, name, ..)| (known, name));
                let (_, name) = fresh.chain(looks).find(|(known, _)| *known == place)?;
                Some((*place, name.as_str()))
            })
            .collect();
        let own_name = |name: &str| self.mirrors_by_own_name(name);
        self.copying(&self.wishes, &self.dark, &here, &lit, own_name)
    }

    fn copying(
        &self,
        wishes: &[Wish],
        dark: &[PlaceId],
        here: &[(PlaceId, &str)],
        lit: &[(PlaceId, &str)],
        own_name: impl Fn(&str) -> bool,
    ) -> Vec<(PlaceId, PlaceId)> {
        let mirrors: Vec<(PlaceId, &str, Option<String>)> = here
            .iter()
            .filter(|(place, _)| !dark.contains(place))
            .filter_map(|(place, name)| {
                let mirror = mirror_wished(wishes, name)?;
                let copied = match own_name(name) {
                    true => Some(mirror.to_string()),
                    false => self.copied_by_the_file(mirror),
                };
                Some((*place, *name, copied))
            })
            .collect();
        let mut asked: Vec<Asked<'_>> = mirrors
            .iter()
            .map(|(place, name, copied)| Asked {
                place: *place,
                name,
                mirror: copied.as_deref(),
            })
            .collect();
        asked.extend(
            lit.iter()
                .filter(|(_, name)| mirror_wished(wishes, name).is_none())
                .map(|(place, name)| Asked {
                    place: *place,
                    name,
                    mirror: None,
                }),
        );
        shows(&asked)
            .into_iter()
            .filter_map(|(place, shown)| match shown {
                Shows::Copy(copied) => Some((place, copied)),
                Shows::Own => None,
            })
            .collect()
    }

    fn shown(&mut self, display: &mut D) {
        let open: Vec<PlaceId> = self
            .places
            .places()
            .iter()
            .map(|place| place.id)
            .filter(|place| !self.dark.contains(place))
            .collect();
        self.lit.retain(|(place, _)| open.contains(place));
        self.looks.retain(|(place, ..)| open.contains(place));
        let mut fresh: Vec<(PlaceId, String, Look, Size)> = Vec::new();
        let published = self.cards.iter().flat_map(|card| {
            let shown = card.model.published().into_iter();
            shown.map(|lit| (card.id.socket(lit.connector), lit.mode))
        });
        for (socket, mode) in published {
            let seat = self.seats.iter().find(|(known, _)| *known == socket);
            let Some((_, place)) = seat else {
                continue;
            };
            let pixels = Size {
                width: mode.width,
                height: mode.height,
            };
            let called = self
                .called
                .iter()
                .find(|(known, _)| *known == socket)
                .map(|(_, called)| called);
            let look = shape(&self.wishes, called, pixels);
            let name = called.map(|called| called.name.clone()).unwrap_or_default();
            let size = on_the_desktop(pixels, look.scale, look.turn);
            if mirror_wished(&self.wishes, &name).is_none() {
                put(&mut self.lit, (*place, size));
            }
            fresh.push((*place, name, look, size));
        }
        let copies = self.copies(&fresh);
        self.lit
            .retain(|(place, _)| !copies.iter().any(|(mirror, _)| mirror == place));
        for (place, name, mut look, size) in fresh {
            match copies.iter().find(|(mirror, _)| *mirror == place) {
                Some((_, copied)) => look.shows = Shows::Copy(*copied),
                None => put(&mut self.lit, (place, size)),
            }
            let given = self.given_to(place).map(str::to_string);
            let known = self.looks.iter_mut().find(|(known, ..)| *known == place);
            let news = match known {
                Some((_, known_name, known_look, known_given)) => {
                    let news =
                        (&*known_name, &*known_look, &*known_given) != (&name, &look, &given);
                    *known_name = name.clone();
                    *known_look = look;
                    known_given.clone_from(&given);
                    news
                }
                None => {
                    self.looks.push((place, name.clone(), look, given.clone()));
                    true
                }
            };
            if news {
                display.tell(&said(place, &name, given.as_deref(), look));
                self.write_down("look", &written_down(place, look));
            }
        }
        let mirrored: Vec<(Socket, Copied)> = self
            .seats
            .iter()
            .filter_map(|(socket, place)| {
                let (_, copied) = copies.iter().find(|(mirror, _)| mirror == place)?;
                let (_, picture) = self.lit.iter().find(|(known, _)| known == copied)?;
                let copied = Copied {
                    place: *copied,
                    picture: *picture,
                };
                Some((*socket, copied))
            })
            .collect();
        if mirrored != self.mirrored {
            display.mirrored(&mirrored);
            self.mirrored = mirrored;
        }
    }

    fn informed(&self) -> bool {
        !self.requested && !self.cards.iter().any(|card| card.model.scanning())
    }

    fn arrange(&mut self, display: &mut D, now: Time) {
        let desk = self.desk_now();
        let held = desk.iter().any(|screen| {
            self.places
                .places()
                .iter()
                .any(|place| place.id == screen.place && place.standing != Standing::Attached)
        });
        if desk != self.desk || (self.around && !held) {
            self.desk = desk;
            let arranged = if held {
                self.layouts.arrange_around(&self.desk)
            } else {
                self.layouts.arrange(&self.desk)
            };
            self.around = held;
            let unsound = self.layouts.unsound();
            if unsound != self.unsound {
                self.unsound = unsound;
                if let Some(unsound) = unsound {
                    display.tell(&self.positions_not_obeyed(unsound));
                }
                self.write_down("positions", &positions_written_down(unsound));
            }
            if arranged.moved {
                display.arranged(self.layouts.shown());
            }
            let grace = self.grace.millis();
            self.settles = (!self.desk.is_empty()).then(|| now.after(grace));
        }
    }

    fn remember(&mut self, display: &mut D, now: Time) {
        if self.settles.is_none_or(|at| now < at) {
            return;
        }
        if !self.informed() {
            return;
        }
        let here_to_stay = self.desk.iter().all(|screen| {
            self.places
                .places()
                .iter()
                .find(|place| place.id == screen.place)
                .is_some_and(|place| place.standing == Standing::Attached && !place.temporary(now))
        });
        if !here_to_stay {
            return;
        }
        self.settles = None;
        if self.layouts.remember() {
            display.remember(self.layouts.known());
        }
        self.tell_the_login(display);
    }

    fn positions_not_obeyed(&self, unsound: Unsound) -> String {
        let monitor = |place: PlaceId| {
            format!(
                "\"{}\" (place {})",
                self.name(place).unwrap_or_default(),
                place.0
            )
        };
        let why = match unsound {
            Unsound::Overlap(a, b) => format!(
                "the positions the settings give the monitors {} and {} overlap",
                monitor(a),
                monitor(b)
            ),
            Unsound::Apart(place) => format!(
                "the position the settings give the monitor {} leaves it apart from the others",
                monitor(place)
            ),
        };
        format!("{why}; Bach obeys no position and arranges the screens itself")
    }

    fn doubt(&mut self, display: &mut D, card: CardId, now: Instant, failure: String) {
        let owned = display.owned(card);
        self.doubt_as(display, card, now, failure, owned);
    }

    pub fn doubt_as(
        &mut self,
        display: &mut D,
        card: CardId,
        now: Instant,
        failure: String,
        owned: bool,
    ) {
        let unexplained = self
            .card_mut(card)
            .and_then(|card| card.doubts.hold(now, failure, !owned));
        if let Some(unexplained) = unexplained {
            display.note(&unexplained);
        }
    }

    pub fn tick(&mut self, display: &mut D, now: Instant) {
        for card in &mut self.cards {
            for failure in card.doubts.unexplained(now) {
                display.note(&failure);
            }
        }
        self.watch(display, now);
        let time = self.time(now);
        self.watch_trial(time);
        self.tell_run_out(display);
        if !self.places.expire(time).is_empty() {
            self.requested = true;
            let before: Vec<String> = self.names.iter().map(|(_, name)| name.clone()).collect();
            let open: Vec<PlaceId> = self.places.places().iter().map(|place| place.id).collect();
            self.layouts.closed(&open);
            self.numbers
                .retain(|numbered| open.contains(&numbered.place));
            self.names.retain(|(place, _)| open.contains(place));
            self.aliases = given_names(&self.named, &self.names, &self.aliases);
            self.modes.retain(|(place, _)| open.contains(place));
            self.forget_gone(display, before, time);
            let another = self.follow_the_monitors(display);
            if another
                || self.lid == Some(true)
                || self.wishes.iter().any(|wish| wish.off == Some(true))
            {
                self.handle_all(&Event::Hotplug, time);
            }
            self.shown(display);
        }
        self.remember(display, time);
        if let Some(lost) = self.journal.as_ref().map(Journal::dropped) {
            for id in self.ids() {
                self.write_quiet(id, lost, time);
            }
        }
    }

    fn write_quiet(&mut self, id: CardId, lost: u64, time: Time) {
        let Some(card) = self.card_mut(id) else {
            return;
        };
        card.repeats.lost(lost);
        let looks = card.repeats.due(time);
        let model = card
            .repeats
            .checkpoint(&card.model, time)
            .then(|| format!("{:?}", card.model));
        if let Some(looks) = looks {
            self.write_looks(id, &looks);
        }
        if let Some(model) = model {
            self.write_of(id, "model", &model);
        }
    }

    pub fn watch(&mut self, display: &mut D, now: Instant) -> Clocks {
        let clocks = self.naps.read(display.asleep_total());
        self.jumped |= clocks == Clocks::Jumped;
        match (clocks, self.asleep) {
            (Clocks::Unread, _) | (Clocks::Steady, false) => {}
            (Clocks::Jumped, false) => {
                display.remark("the machine slept without a notice from logind");
                self.found = true;
                self.start_afresh(now);
                self.unannounced = true;
            }
            (Clocks::Jumped, true) => self.slept_at = Some(now),
            (Clocks::Steady, true) => {
                let overdue = self
                    .slept_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= WAKE_UP_OVERDUE);
                if overdue {
                    display.remark("the machine woke up and logind did not say so");
                    self.start_afresh(now);
                    self.unannounced = true;
                }
            }
        }
        clocks
    }

    pub fn finish(&mut self, display: &mut D) {
        let now = self.time(display.now());
        self.arrange(display, now);
        for card in &mut self.cards {
            for failure in card.doubts.rest() {
                display.note(&failure);
            }
        }
    }

    pub fn stop(&mut self) {
        self.stopped = true;
        for id in self.ids() {
            if let Some(card) = self.card_mut(id) {
                card.offer = None;
            }
            self.write_untold(id);
        }
    }

    fn statuses(&self) -> impl Iterator<Item = (Socket, control::MonitorStatus)> + '_ {
        self.cards
            .iter()
            .flat_map(|card| card.statuses(self.asleep))
    }

    pub fn monitors(
        &self,
        named: impl Fn(CardId) -> Option<String>,
    ) -> Vec<control::MonitorStatus> {
        self.statuses()
            .map(|(socket, status)| control::MonitorStatus {
                other_card: named(socket.card),
                ..status
            })
            .collect()
    }

    pub fn session(&self) -> &'static str {
        if self.stopped {
            "stopping"
        } else if self.asleep {
            "asleep"
        } else if self.away() {
            "switched away"
        } else {
            "active"
        }
    }

    pub fn draws(&self, card: CardId) -> bool {
        self.card(card).is_some_and(|card| card.current)
    }

    pub fn certain(&self) -> bool {
        self.cards
            .iter()
            .all(|card| card.current && !card.model.needs_reset())
    }

    pub fn due(&self, now: Instant) -> bool {
        !self.stopped && (self.requested || self.deadline.is_some_and(|at| at <= self.time(now)))
    }

    pub fn wake(&self) -> Option<Instant> {
        self.deadline
            .and_then(|at| self.started.checked_add(since_start(at)))
    }

    pub fn turn(&mut self, display: &mut D) -> Option<Instant> {
        if self.stopped {
            return None;
        }
        let now = display.now();
        self.watch(display, now);
        self.requested = false;
        let mut answered = false;
        for id in self.ids() {
            answered |= self.turn_of(display, id, now);
            if self.stopped {
                return None;
            }
        }
        let now = display.now();
        let time = self.time(now);
        self.deadline = self
            .cards
            .iter()
            .flat_map(|card| {
                let reread = card.rereads.wake_at(time, card.reread_raised);
                [card.model.wake_at(time), reread]
            })
            .flatten()
            .min();
        self.put_aside();
        if answered {
            self.requested = true;
            return Some(now);
        }
        let now = self.time(now);
        self.arrange(display, now);
        self.remember(display, now);
        self.save_the_spots(display, now);
        self.tell_the_login(display);
        self.wake()
    }

    fn turn_of(&mut self, display: &mut D, id: CardId, now: Instant) -> bool {
        let time = self.time(now);
        let Some(card) = self.card_mut(id) else {
            return false;
        };
        if !card.reread_raised && !card.rereads.due(time).is_empty() {
            card.reread_raised = true;
            self.handle(id, Event::Hotplug, time);
        }
        let asked = self.time(display.now());
        let Some(card) = self.card_mut(id) else {
            return false;
        };
        let mut commands = card.model.reconcile(asked);
        commands.sort_by_key(|command| matches!(command, Command::Scan { .. }));
        let mut whole = self.sound(id, asked);
        let mut answered = self.told_fault(display, id);
        for command in commands {
            if !whole {
                break;
            }
            if self.journal.is_some() {
                self.write_of(id, "command", &format!("{command:?}"));
            }
            answered |= self.carry_out(display, id, command);
            whole = !self.stopped && self.card(id).is_some_and(|card| !card.untold_fault);
        }
        answered | self.told_fault(display, id)
    }

    fn told_fault(&mut self, display: &mut D, id: CardId) -> bool {
        let untold = self
            .card_mut(id)
            .is_some_and(|card| std::mem::take(&mut card.untold_fault));
        if untold {
            display.remark(STARTS_OVER);
        }
        untold
    }

    fn put_aside(&mut self) {
        let mut lines: Vec<(CardId, String)> = Vec::new();
        for card in &mut self.cards {
            lines.extend(card.puts_aside().into_iter().map(|line| (card.id, line)));
        }
        for (card, line) in lines {
            self.write_of(card, "quarantine", &line);
        }
    }

    fn carry_out(&mut self, display: &mut D, id: CardId, command: Command) -> bool {
        match command {
            Command::Scan { scan } => {
                let now = self.time(display.now());
                let Some(card) = self.card_mut(id) else {
                    return false;
                };
                let probe = card.rereads.due(now);
                let request = Request {
                    card: id,
                    scan,
                    asked: card.probing.asked(),
                    probe_all: card.probing.owed(),
                    probe: probe.clone(),
                };
                card.reread_raised = false;
                if display.look(request) {
                    card.rereads.sent(&probe, now);
                } else {
                    display.note("an earlier look for monitors is still running");
                }
                false
            }
            change if display.answers_later(id) => {
                self.hand_over(display, id, change);
                false
            }
            change => {
                let done = self.changes_now(display, id, &change);
                let later = matches!(done, Ok(Dark::Later));
                if let Some(card) = self.card_mut(id) {
                    card.under = later.then(|| Under::Command(change.clone()));
                    card.current |= later;
                }
                if !later {
                    self.changed(display, id, change, done.map(|_| ()));
                }
                !later
            }
        }
    }

    fn hand_over(&mut self, display: &mut D, id: CardId, change: Command) {
        let Some(card) = self.card_mut(id) else {
            return;
        };
        if card.under.is_some() {
            card.held = Some(change);
            return;
        }
        match card.order(&change, D::describe) {
            Ok(order) => {
                card.under = Some(Under::Command(change));
                display.order(id, order);
            }
            Err(why) => self.changed(display, id, change, Err(why.into())),
        }
    }

    pub fn answered(&mut self, display: &mut D, id: CardId, done: Result<(), Unlit>) {
        let asleep = self.asleep;
        let Some(card) = self.card_mut(id) else {
            return;
        };
        match card.under.take() {
            Some(Under::Command(change)) => self.changed(display, id, change, done),
            Some(Under::Darkening) => card.dark_asleep = asleep && done.is_ok(),
            Some(Under::Left) => self.darkens_again(display),
            None => return,
        }
        self.requested = true;
        if let Some(held) = self.card_mut(id).and_then(|card| card.held.take()) {
            self.hand_over(display, id, held);
        }
    }

    fn changes_now(
        &mut self,
        display: &mut D,
        id: CardId,
        change: &Command,
    ) -> Result<Dark, Unlit> {
        if matches!(change, Command::Enable { .. })
            && self.card(id).is_some_and(|card| card.undrained)
        {
            self.settle(display, id)?;
        }
        let order = self
            .card(id)
            .ok_or_else(|| "the card is gone".to_string())
            .and_then(|card| card.order(change, D::describe))?;
        match order {
            Order::Reset => {
                let dark = display.reset(id, Until::Asked)?;
                if dark == Dark::Later {
                    return Ok(dark);
                }
                self.settle(display, id)?;
            }
            Order::Off { crtc } => {
                display.switch_off(id, crtc)?;
                self.settle(display, id)?;
            }
            Order::Light {
                connector,
                crtc,
                mode,
            } => display.light(id, connector, crtc, &mode)?,
            Order::Test { new, lowered } => display.fits_beside(
                id,
                (new.0, new.1, &new.2),
                (lowered.0, lowered.1, &lowered.2),
            )?,
        }
        Ok(Dark::Now)
    }

    fn changed(&mut self, display: &mut D, id: CardId, change: Command, done: Result<(), Unlit>) {
        match change {
            Command::Scan { .. } => {}
            Command::Reset { command } => {
                if let Some(card) = self.card_mut(id) {
                    card.current = done.is_ok();
                }
                let (outcome, time) = self.outcome(display, id, done.map_err(Unlit::why));
                self.handle(id, Event::Reset { command, outcome }, time);
            }
            Command::Enable {
                command,
                instance,
                connector,
                crtc,
                mode,
            } => {
                let Some(card) = self.card_mut(id) else {
                    return;
                };
                card.troubled(instance, mode, &done);
                let gives = card.gives.take();
                if let (Ok(()), Some((giver, lower, wanting, new))) = (&done, gives)
                    && giver == connector
                    && lower == mode
                {
                    display.remark(&format!(
                        "{connector:?} now runs {}: it stepped down so that {new:?} fits beside it",
                        mode_as_written(mode)
                    ));
                    card.gave_way.insert(instance, wanting);
                }
                let (outcome, time) = match done {
                    Ok(()) => self.outcome(display, id, Ok(())),
                    Err(Unlit::Failed(why)) => self.outcome(display, id, Err(why)),
                    Err(Unlit::Refused(why)) => {
                        display.remark(&format!(
                            "the display refuses {} by {} at {} Hz for {connector:?}, so a lower mode is next: {why}",
                            mode.width,
                            mode.height,
                            mode.refresh_mhz.saturating_add(500) / 1000,
                        ));
                        (Outcome::Refused, self.time(display.now()))
                    }
                };
                if outcome == Outcome::Failed && display.blocked(id).contains(&crtc.0) {
                    self.handle(id, Event::Hotplug, time);
                }
                let event = Event::Completed {
                    command,
                    instance,
                    outcome,
                };
                self.handle(id, event, time);
                self.shown(display);
            }
            Command::Disable {
                command, instance, ..
            } => {
                let done = done.map_err(Unlit::why);
                if let (Err(why), Some(card)) = (&done, self.card_mut(id)) {
                    let why: String = why.chars().take(control::WHY_CAP + 1).collect();
                    card.troubles.insert(instance, why);
                }
                let (outcome, time) = self.outcome(display, id, done);
                let event = Event::Completed {
                    command,
                    instance,
                    outcome,
                };
                self.handle(id, event, time);
            }
            Command::Test {
                command,
                instance,
                new,
                lowered,
            } => {
                let Some(card) = self.card_mut(id) else {
                    return;
                };
                let outcome = match done {
                    Ok(()) => {
                        card.gives =
                            Some((lowered.connector, lowered.mode, instance, new.connector));
                        card.untested = None;
                        Outcome::Done
                    }
                    Err(Unlit::Refused(_)) => {
                        card.untested = None;
                        Outcome::Refused
                    }
                    Err(Unlit::Failed(why)) => {
                        if card.untested.as_ref() != Some(&why) {
                            display.remark(&format!(
                                "cannot tell whether {:?} would fit if {:?} ran a lower mode: {why}",
                                new.connector, lowered.connector
                            ));
                            card.untested = Some(why);
                        }
                        Outcome::Failed
                    }
                };
                let event = Event::Completed {
                    command,
                    instance,
                    outcome,
                };
                self.handle(id, event, self.time(display.now()));
            }
        }
    }

    fn settle(&mut self, display: &mut D, id: CardId) -> Result<(), String> {
        let undrained = !display.drain(id);
        if let Some(card) = self.card_mut(id) {
            card.undrained = undrained;
        }
        if undrained {
            Err("cannot tell which old frames are still pending".to_string())
        } else {
            Ok(())
        }
    }

    fn outcome(
        &mut self,
        display: &mut D,
        id: CardId,
        done: Result<(), String>,
    ) -> (Outcome, Time) {
        let now = display.now();
        let outcome = match done {
            Ok(()) => Outcome::Done,
            Err(error) => {
                self.doubt(display, id, now, error);
                Outcome::Failed
            }
        };
        (outcome, self.time(now))
    }
}

pub const TRIAL_KEPT: &str = "the changes made with bachctl are kept";
pub const TRIAL_REVERTED: &str = "the changes made with bachctl are put back";
pub const TRIAL_RAN_OUT: &str =
    "the changes made with bachctl were not kept in time; they are put back";
pub const TRIAL_ENDED_BY_A_SAVE: &str =
    "the settings file was saved; the changes made with bachctl that were not kept are put back";
pub const TRIAL_ENDED_BY_A_PROFILE: &str =
    "another screen profile is in use now; the changes that were not kept are put back";
pub const NOTHING_ON_TRIAL: &str = "this is what was kept, so nothing is on trial";
const BACHCTL: &str = "bachctl";
const MIRRORS_ITSELF: &str = "a monitor cannot mirror itself";
const OTHER_TRIAL: &str = "what is on trial is not what you saw; ask for the state and try again";
pub const NO_TRIAL: &str = "no change made with bachctl waits to be kept";
const MODES_LISTED: usize = 32;
const KINDS_SHOWN: [Kind; 7] = [
    Kind::Mode,
    Kind::Scale,
    Kind::Turn,
    Kind::Flip,
    Kind::Position,
    Kind::Screen,
    Kind::Mirror,
];
pub const KEPT_ORIGIN: &str = "kept with bachctl";
pub const TRIAL_ORIGIN: &str = "on trial";
pub const PROFILE_ORIGIN: &str = "from the screen profile";
pub const FILE_ORIGIN: &str = "from the settings";
pub const GUESS_ORIGIN: &str = "Bach's guess";
pub const NOTHING_SET: &str = "nothing set; Bach chooses";

const UNPLUGGED: &str = "unplugged";
const SWITCHED_OFF: &str = "switched off";
const LID_STANDING: &str = "lid closed";
const LID_CLOSED: &str = "the lid is closed";
const LID_OPEN: &str = "the lid is open";
const SETTING_UP: &str = "setting up";
pub const LIT: &str = "lit";
pub const UNSURE: &str = "unsure";

fn origin_said(origin: Origin) -> &'static str {
    match origin {
        Origin::Guess => GUESS_ORIGIN,
        Origin::File => FILE_ORIGIN,
        Origin::Kept => KEPT_ORIGIN,
        Origin::Profile => PROFILE_ORIGIN,
        Origin::Trial => TRIAL_ORIGIN,
    }
}

fn standing_told(showing: control::Showing) -> &'static str {
    match showing {
        control::Showing::Lit(_) => LIT,
        control::Showing::SettingUp => SETTING_UP,
        control::Showing::Dark => "dark",
        control::Showing::Away => "away",
        control::Showing::Unsure => UNSURE,
        control::Showing::NoPipe => "no pipe",
        control::Showing::NoModes => "no modes",
        control::Showing::NoRoom => "no room",
        control::Showing::PutAside => "put aside",
        control::Showing::Off => "screens off",
    }
}

#[cfg(test)]
pub fn standings() -> Vec<&'static str> {
    use control::Showing;
    let lit = control::ModeSeen {
        width: 1,
        height: 1,
        refresh_mhz: 1,
    };
    [
        Showing::Lit(lit),
        Showing::SettingUp,
        Showing::Dark,
        Showing::Away,
        Showing::Unsure,
        Showing::NoPipe,
        Showing::NoModes,
        Showing::NoRoom,
        Showing::PutAside,
        Showing::Off,
    ]
    .map(standing_told)
    .into_iter()
    .chain([UNPLUGGED, SWITCHED_OFF, LID_STANDING])
    .collect()
}

fn mode_seen(mode: Mode) -> control::ModeSeen {
    control::ModeSeen {
        width: mode.width,
        height: mode.height,
        refresh_mhz: mode.refresh_mhz,
    }
}

fn refused(why: &str) -> String {
    control::answered(&format!("refused: {why}; nothing changes"))
}

fn who_written(who: &control::Who) -> String {
    match who {
        control::Who::Place(place) => format!("place {place}"),
        control::Who::Named(name) => name.clone(),
    }
}

fn visible(line: &str) -> String {
    line.chars()
        .map(|letter| match letter.is_control() {
            true => letter.escape_default().to_string(),
            false => letter.to_string(),
        })
        .collect()
}

pub fn setting_as_written(setting: &Setting) -> String {
    match setting {
        Setting::Mode(wanted) => match wanted.refresh_mhz {
            Some(rate) => format!("mode {}x{}@{}", wanted.width, wanted.height, hertz(rate)),
            None => format!("mode {}x{}", wanted.width, wanted.height),
        },
        Setting::Scale(scale) => format!("scale {}", scale_written(*scale)),
        Setting::Turn(turn) => format!("turned {}", turn_as_written(*turn).unwrap_or("upright")),
        Setting::Position(at) => format!("position x={} y={}", at.x, at.y),
        Setting::Off(true) => "screen off".to_string(),
        Setting::Off(false) => "screen on".to_string(),
        Setting::Mirror(Some(copied)) => format!("mirror {copied}"),
        Setting::Mirror(None) => "mirror none".to_string(),
        Setting::Flip(true) => "flipped yes".to_string(),
        Setting::Flip(false) => "flipped no".to_string(),
        Setting::Main => "main yes".to_string(),
    }
}

fn no(code: Code, line: Option<usize>, text: String) -> No {
    No { code, line, text }
}

fn no_room() -> String {
    format!(
        "Bach keeps the changes of at most {COMMANDED} monitors; `bachctl revert` or a save of the settings file makes room"
    )
}

fn lacks(place: PlaceId, wanted: Wanted, modes: &[Mode]) -> String {
    let mut listed: Vec<String> = Vec::new();
    for mode in modes {
        let written = format!("{}x{}@{}", mode.width, mode.height, hertz(mode.refresh_mhz));
        if !listed.contains(&written) {
            listed.push(written);
        }
    }
    let more = listed.len().saturating_sub(MODES_LISTED);
    listed.truncate(MODES_LISTED);
    let mut all = listed.join(", ");
    if more > 0 {
        all.push_str(&format!(" and {more} more"));
    }
    format!(
        "the monitor of place {} has no {}; it has {all}",
        place.0,
        setting_as_written(&Setting::Mode(wanted))
    )
}

fn scale_written(scale: Scale) -> String {
    let whole = scale.in_120ths() / Scale::ONE.in_120ths();
    let rest = scale.in_120ths() % Scale::ONE.in_120ths() * 100 / Scale::ONE.in_120ths();
    match rest {
        0 => format!("{whole}"),
        rest if rest % 10 == 0 => format!("{whole}.{}", rest / 10),
        rest => format!("{whole}.{rest:02}"),
    }
}

pub fn scale_as_written(look: Look) -> String {
    scale_written(look.scale)
}

pub fn turn_as_written(turn: Turn) -> Option<&'static str> {
    match turn {
        Turn::Upright => None,
        Turn::Right => Some("right"),
        Turn::Left => Some("left"),
        Turn::UpsideDown => Some("upside-down"),
    }
}

fn mode_as_written(mode: Mode) -> String {
    format!(
        "{}x{} at {} Hz",
        mode.width,
        mode.height,
        hertz(mode.refresh_mhz)
    )
}

fn hopeless<M>(picture: &Picture<M>) -> Vec<ConnectorId> {
    picture
        .ports
        .iter()
        .filter(|port| {
            port.modes.as_ref().is_some_and(|modes| {
                modes.is_empty() || !port.crtcs.iter().any(|crtc| picture.crtcs.contains(crtc))
            })
        })
        .map(|port| ConnectorId(port.id))
        .collect()
}

fn other_mode(place: PlaceId, name: &str, wanted: Wanted, chosen: Chosen) -> String {
    let size = format!("{}x{}", wanted.width, wanted.height);
    let lacks = match (chosen.fit, wanted.refresh_mhz) {
        (Fit::OtherRate, Some(rate)) => format!("no mode {size} at {} Hz", hertz(rate)),
        _ => format!("no mode of {size}"),
    };
    let gets = match chosen.fit {
        Fit::OtherRate => "the nearest rate at that size",
        _ => "its own best mode",
    };
    format!(
        "the monitor \"{name}\" (place {}) has {lacks}; it gets {}, {gets}",
        place.0,
        mode_as_written(chosen.mode)
    )
}

fn other_mode_written_down(place: PlaceId, wanted: Wanted, chosen: Chosen) -> String {
    format!(
        "place {} wanted {}x{} mhz {:?} gets {}x{} mhz {} {:?}",
        place.0,
        wanted.width,
        wanted.height,
        wanted.refresh_mhz,
        chosen.mode.width,
        chosen.mode.height,
        chosen.mode.refresh_mhz,
        chosen.fit
    )
}

fn positions_written_down(unsound: Option<Unsound>) -> String {
    match unsound {
        Some(Unsound::Overlap(a, b)) => format!("not obeyed: places {} and {} overlap", a.0, b.0),
        Some(Unsound::Apart(place)) => format!("not obeyed: place {} stands apart", place.0),
        None => "obeyed, or none given".to_string(),
    }
}

fn said(place: PlaceId, name: &str, given: Option<&str>, look: Look) -> String {
    let turn = match turn_as_written(look.turn) {
        Some(turn) => format!("turned {turn}"),
        None => "not turned".to_string(),
    };
    let shown = match look.shows {
        Shows::Copy(copied) => format!("mirrors place {}", copied.0),
        Shows::Own => {
            let whose = if look.guessed {
                "Bach's guess"
            } else {
                "from the settings"
            };
            format!("scale {} ({whose})", scale_as_written(look))
        }
    };
    let flip = if look.flipped { ", flipped" } else { "" };
    format!(
        "place {} is the monitor {}: {shown}, {turn}{flip}",
        place.0,
        called_as(name, given)
    )
}

fn called_as(name: &str, given: Option<&str>) -> String {
    match given {
        Some(given) => format!("\"{given}\" (\"{name}\")"),
        None => format!("\"{name}\""),
    }
}

fn written_down(place: PlaceId, look: Look) -> String {
    let flip = if look.flipped { " flipped" } else { "" };
    match look.shows {
        Shows::Copy(copied) => format!(
            "place {} mirrors {} turn {:?}{flip}",
            place.0, copied.0, look.turn
        ),
        Shows::Own => format!(
            "place {} scale_120 {} turn {:?}{flip} guessed {}",
            place.0,
            look.scale.in_120ths(),
            look.turn,
            look.guessed
        ),
    }
}

fn put(sizes: &mut Vec<(PlaceId, Size)>, lit: (PlaceId, Size)) {
    match sizes.iter_mut().find(|(place, _)| *place == lit.0) {
        Some(known) => *known = lit,
        None => sizes.push(lit),
    }
}

#[cfg(test)]
mod tests;

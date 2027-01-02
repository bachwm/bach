use std::rc::Rc;
use std::time::{Duration, Instant};

use bach_theme::{Shade, Theme};

use crate::asked::{self, Change, Draft, PERCENTS, Step, Wish};
use crate::desk::{Stand, Way, dropped};
use crate::dialog::{About, Dialog};
use crate::power::{MANAGE, Power, Setting};
use crate::told::{Mode, Monitor, Profile, Refused, State, Turn};
use crate::words::{self, Speech};

const ANSWERED_WITHIN: Duration = Duration::from_secs(2);
const SECOND: u64 = 1000;
const COMES_BACK: [&str; 4] = ["screens off", "away", "setting up", "unsure"];
const STILL: f64 = 5.0;
const SNAPS: f64 = 12.0;
pub const ROWS_SHOWN: usize = 8;
pub const PROFILES_SHOWN: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Sizes,
    Rates,
    Percents,
    Mirrors,
    Profiles,
    Power(&'static Setting),
}

impl List {
    fn shows(self) -> usize {
        match self {
            List::Profiles => PROFILES_SHOWN,
            _ => ROWS_SHOWN,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Displays,
    Colours,
    Power,
    Tablet,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worn {
    pub themes: Vec<(&'static str, Theme)>,
    pub name: String,
    pub mode: Shade,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Tab(Tab),
    Theme(&'static str),
    Mode(Shade),
    Manage(bool),
    Select,
    Rotate(Turn),
    Screen(u64),
    Lit(bool),
    Opens(List),
    Row(usize),
    Turn(Turn),
    Move(Way),
    Main,
    Discard,
    Apply,
    Close,
    Keep,
    Back,
    Name,
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Front {
    #[default]
    Page,
    Question,
    Name,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Next,
    Before,
    Up,
    Down,
    Press,
    Escape,
    Left,
    Right,
    First,
    Last,
    Rub,
    Erase,
    Typed(char),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Change(Change),
    Keep(u64),
    Revert(u64),
    Rotate(Turn),
    Use {
        name: Option<String>,
        trial: Option<u64>,
    },
    Save(String),
    Rename(String, String),
    Delete(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Wish(Wish),
    Use(Option<String>),
    Opens(About),
    Set(&'static Setting, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub id: u64,
    pub from: (f64, f64),
    pub by: (f64, f64),
    pub desk: Vec<Stand>,
    pub moving: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Waiting,
    Lost(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub below: String,
    pub tag: String,
    pub on: bool,
    pub can: bool,
    pub act: Act,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    spot: Spot,
    chosen: Option<u64>,
    open: Option<List>,
    dialog: Option<About>,
    trial: Option<u64>,
}

pub struct Page {
    pub speech: Rc<Speech>,
    pub tab: Tab,
    pub worn: Worn,
    pub picked: Option<(String, Shade)>,
    pub power: Power,
    pub sets: Option<(&'static Setting, &'static str)>,
    pub selects: bool,
    pub saved: Option<Result<&'static str, String>>,
    pub line: Line,
    pub state: Option<State>,
    pub chosen: Option<u64>,
    pub open: Option<List>,
    pub dialog: Option<Dialog>,
    pub scrolled: usize,
    pub focus: Option<Spot>,
    pub under: Option<Spot>,
    pub drag: Option<Drag>,
    pub held: Option<Held>,
    pub trouble: Option<String>,
    pub is_done: bool,
    pub draft: Option<Draft>,
    told: Option<State>,
    asked: Option<Instant>,
    heard: Option<Instant>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            speech: Rc::new(Speech::named(|_| None)),
            tab: Tab::default(),
            worn: Worn::default(),
            picked: None,
            power: Power::default(),
            sets: None,
            selects: false,
            saved: None,
            line: Line::Waiting,
            state: None,
            chosen: None,
            open: None,
            dialog: None,
            scrolled: 0,
            focus: None,
            under: None,
            drag: None,
            held: None,
            trouble: None,
            is_done: false,
            draft: None,
            told: None,
            asked: None,
            heard: None,
        }
    }
}

impl Page {
    pub fn with(speech: Rc<Speech>) -> Self {
        Self {
            speech,
            ..Self::default()
        }
    }

    pub fn hears(&mut self, state: State, now: Instant) {
        let before = self.trial();
        let offered = self.offered();
        let set = self.set();
        self.line = Line::Waiting;
        let stood = self.told.as_ref().map(asked::desk).unwrap_or_default();
        let desk = asked::desk(&state);
        let moved = stood.iter().any(|one| {
            let monitor = state.monitor(one.id);
            let waits = monitor.is_some_and(|monitor| {
                monitor.shows.is_none() && COMES_BACK.contains(&monitor.standing.as_str())
            });
            !waits && !desk.contains(one)
        });
        self.told = Some(state);
        self.heard = Some(now);
        self.asked = None;
        self.lays_the_draft();
        if self.trial().is_some() || self.set() != set || moved {
            self.discards();
        }
        let there = |id: u64| {
            let state = self.state.as_ref()?;
            state.monitor(id).map(|_| id)
        };
        if self.chosen.and_then(there).is_none() {
            self.chosen = self.first();
            self.open = None;
        }
        if self.trial().is_some() && self.trial() != before {
            self.tab = Tab::Displays;
            self.open = None;
            self.dialog = None;
            self.drag = None;
            self.trouble = None;
            self.focus = Some(Spot::Back);
        } else if self.trial().is_none() && before.is_some() {
            self.focus = None;
        }
        if self.offered() != offered {
            self.shuts();
        }
        if self.set() != set {
            self.closes();
        }
        let gone = self
            .drag
            .as_ref()
            .is_some_and(|drag| self.desk() != drag.desk);
        if gone {
            self.drag = None;
        }
    }

    pub fn is_lost(&mut self, why: &str) {
        let speech = Rc::clone(&self.speech);
        let stays = self.tab != Tab::Displays;
        *self = Self {
            line: Line::Lost(speech.text(why)),
            tab: self.tab,
            worn: std::mem::take(&mut self.worn),
            picked: self.picked.take(),
            power: std::mem::take(&mut self.power),
            sets: self.sets.take(),
            saved: self.saved.take(),
            open: self.open.filter(|_| stays),
            focus: self.focus.filter(|_| stays),
            ..Self::with(speech)
        };
    }

    pub fn is_answered(&mut self, refused: Option<Refused>, now: Instant) {
        let dialog = self.dialog.as_mut().filter(|dialog| dialog.sent);
        match refused {
            Some(refused) => {
                let why = self.speech.refused(&refused);
                self.asked = None;
                match dialog {
                    Some(dialog) => {
                        dialog.sent = false;
                        dialog.refused = Some(why);
                    }
                    None => self.trouble = Some(why),
                }
            }
            None => {
                self.asked = self.asked.map(|_| now);
                if dialog.is_some() {
                    self.closes();
                }
            }
        }
    }

    pub fn is_waiting(&self, now: Instant) -> bool {
        self.asked
            .is_some_and(|asked| now < asked + ANSWERED_WITHIN)
    }

    fn lays_the_draft(&mut self) {
        let told = self.told.as_ref();
        self.state = match &self.draft {
            Some(draft) => told.map(|told| draft.over(told)),
            None => told.cloned(),
        };
    }

    fn discards(&mut self) {
        if self.draft.take().is_some() {
            self.lays_the_draft();
        }
    }

    fn set(&self) -> Option<(Option<String>, Vec<u64>)> {
        let state = self.state.as_ref()?;
        let in_use = state.profiles.as_ref().and_then(|told| told.in_use.clone());
        let mut here: Vec<u64> = state.plugged().map(|(id, _)| id).collect();
        here.sort_unstable();
        Some((in_use, here))
    }

    pub fn is_typing(&self) -> bool {
        let named = self.dialog.as_ref().is_some_and(Dialog::names);
        named && self.focus == Some(Spot::Name)
    }

    pub fn front(&self) -> Front {
        if self.is_typing() {
            Front::Name
        } else if self.dialog.is_some() || self.trial().is_some() {
            Front::Question
        } else {
            Front::Page
        }
    }

    fn closes(&mut self) {
        if let Some(dialog) = self.dialog.take() {
            self.focus = dialog.back;
        }
    }

    pub fn trial(&self) -> Option<u64> {
        self.state.as_ref()?.trial.map(|trial| trial.number)
    }

    pub fn left(&self, now: Instant) -> Option<Duration> {
        let trial = self.state.as_ref()?.trial?;
        let left = Duration::from_millis(trial.left_ms);
        let since = now.saturating_duration_since(self.heard?);
        Some(if trial.stands {
            left
        } else {
            left.saturating_sub(since)
        })
    }

    pub fn wakes_in(&self, now: Instant) -> Option<Duration> {
        let waits = self
            .asked
            .map(|asked| (asked + ANSWERED_WITHIN).saturating_duration_since(now))
            .filter(|left| !left.is_zero());
        let stands = self.state.as_ref()?.trial.is_none_or(|trial| trial.stands);
        let ticks = self
            .left(now)
            .filter(|left| !stands && !left.is_zero())
            .map(|left| {
                let past = u64::try_from(left.as_millis()).unwrap_or(u64::MAX) % SECOND;
                Duration::from_millis(if past == 0 { SECOND } else { past })
            });
        waits.into_iter().chain(ticks).min()
    }

    fn first(&self) -> Option<u64> {
        let state = self.state.as_ref()?;
        let shown = state
            .plugged()
            .find(|(_, monitor)| monitor.on_the_desk().is_some());
        shown.or_else(|| state.plugged().next()).map(|(id, _)| id)
    }

    pub fn desk(&self) -> Vec<Stand> {
        self.state.as_ref().map(asked::desk).unwrap_or_default()
    }

    pub fn rows(&self, list: List) -> Vec<Row> {
        self.listed(list).unwrap_or_default()
    }

    fn listed(&self, list: List) -> Option<Vec<Row>> {
        if let List::Power(setting) = list {
            return Some(self.power.rows(&self.speech, setting));
        }
        let state = self.state.as_ref()?;
        if list == List::Profiles {
            return profiles(&self.speech, state);
        }
        let speech = &*self.speech;
        let id = self.chosen?;
        let monitor = state.monitor(id)?;
        let now = monitor.shows.map(|shows| shows.mode);
        let row = |label: String, on: bool, wish: Wish| Row {
            label,
            below: String::new(),
            tag: String::new(),
            on,
            can: true,
            act: Act::Wish(wish),
        };
        Some(match list {
            List::Sizes => asked::sizes(&monitor.modes)
                .into_iter()
                .filter_map(|size| {
                    let best = asked::best_of(&monitor.modes, size)?;
                    let on = now.is_some_and(|mode| mode.size() == size);
                    let wish = Wish::Mode(now.filter(|_| on).unwrap_or(best));
                    let first = monitor.modes.first().map(Mode::size) == Some(size);
                    Some(Row {
                        tag: if first {
                            speech.text("best")
                        } else {
                            String::new()
                        },
                        ..row(words::size(size), on, wish)
                    })
                })
                .collect(),
            List::Rates => {
                let rates = asked::rates(&monitor.modes, now?.size());
                rates
                    .iter()
                    .map(|mode| {
                        let label = words::rate(*mode, &rates, speech);
                        row(label, now == Some(*mode), Wish::Mode(*mode))
                    })
                    .collect()
            }
            List::Percents => {
                let percent = monitor.shows.map(|shows| shows.percent);
                PERCENTS
                    .into_iter()
                    .map(|one| row(format!("{one}%"), percent == Some(one), Wish::Percent(one)))
                    .collect()
            }
            List::Mirrors => {
                let copied = monitor.shows.and_then(|shows| shows.mirrors);
                let nothing = row(speech.text("nothing"), copied.is_none(), Wish::Mirror(None));
                let others = state.plugged().filter(|(other, _)| *other != id);
                let others = others.map(|(other, monitor)| Row {
                    can: asked::may_copy(state, id, other),
                    ..row(
                        words::title(speech, state, monitor),
                        copied == Some(other),
                        Wish::Mirror(Some(other)),
                    )
                });
                [nothing].into_iter().chain(others).collect()
            }
            List::Profiles | List::Power(_) => return None,
        })
    }

    fn offered(&self) -> Option<Vec<Row>> {
        let list = self.open.filter(|list| self.can(Spot::Opens(*list)))?;
        Some(self.rows(list))
    }

    pub fn wish(&self, spot: Spot) -> Option<Wish> {
        Some(match spot {
            Spot::Lit(lit) => Wish::Lit(lit),
            Spot::Turn(turn) => Wish::Turn(turn),
            Spot::Move(way) => Wish::Move(way),
            Spot::Main => Wish::Main,
            _ => return None,
        })
    }

    fn change(&self, id: u64, wish: Wish) -> Option<Step> {
        asked::change(self.state.as_ref()?, id, wish)
    }

    pub fn can(&self, spot: Spot) -> bool {
        match spot {
            Spot::Opens(list @ (List::Rates | List::Sizes)) => {
                !self.is_off() && !self.rows(list).is_empty()
            }
            Spot::Opens(List::Percents) => self.stands(),
            Spot::Opens(List::Power(setting)) => self.power.can_change(setting),
            Spot::Manage(_) => self.power.knows_what_runs(),
            Spot::Opens(List::Profiles) => !self.rows(List::Profiles).is_empty(),
            Spot::Yes => self.dialog.as_ref().and_then(Dialog::does).is_some(),
            Spot::Select | Spot::Rotate(_) => {
                let tablets = self.state.as_ref().and_then(|state| state.tablets.as_ref());
                tablets.is_some_and(|tablets| !tablets.all.is_empty())
            }
            Spot::Opens(List::Mirrors) => self
                .rows(List::Mirrors)
                .iter()
                .any(|row| row.can && !row.on),
            Spot::Lit(_) | Spot::Move(_) | Spot::Turn(_) | Spot::Main => {
                let shown = !matches!(spot, Spot::Turn(_)) || self.stands();
                let change = |wish| self.change(self.chosen?, wish);
                shown && self.wish(spot).and_then(change).is_some()
            }
            _ => true,
        }
    }

    pub fn is_off(&self) -> bool {
        self.monitor().is_none_or(Monitor::is_off)
    }

    pub fn stands(&self) -> bool {
        self.monitor()
            .is_some_and(|monitor| monitor.on_the_desk().is_some())
    }

    pub fn monitor(&self) -> Option<&Monitor> {
        self.state.as_ref()?.monitor(self.chosen?)
    }

    fn drafts(&mut self, id: u64, wish: Wish, now: Instant) {
        if self.is_waiting(now) {
            return;
        }
        let (Some(step), Some(told)) = (self.change(id, wish), &self.told) else {
            return;
        };
        self.draft = self.draft.take().unwrap_or_default().with(step, told);
        self.trouble = None;
        self.lays_the_draft();
    }

    fn sends(&mut self, does: Does, now: Instant) -> Option<Does> {
        if self.is_waiting(now) {
            return None;
        }
        self.asked = Some(now);
        self.trouble = None;
        Some(does)
    }

    fn held(&self, spot: Spot) -> Held {
        Held {
            spot,
            chosen: self.chosen,
            open: self.open,
            dialog: self.dialog.as_ref().map(|dialog| dialog.about.clone()),
            trial: self.trial(),
        }
    }

    pub fn holds(&mut self, spot: Spot) {
        self.held = Some(self.held(spot));
    }

    pub fn lets_go(&mut self, over: Option<Spot>, now: Instant) -> Option<Does> {
        let held = self.held.take()?;
        let spot = over.filter(|spot| held == self.held(*spot))?;
        self.press(spot, now)
    }

    pub fn press(&mut self, spot: Spot, now: Instant) -> Option<Does> {
        match spot {
            Spot::Tab(tab) => {
                self.tab = tab;
                self.trouble = None;
                self.saved = None;
                None
            }
            Spot::Theme(name) => {
                self.picked = Some((name.to_owned(), self.worn.mode));
                None
            }
            Spot::Mode(mode) => {
                self.picked = Some((self.worn.name.clone(), mode));
                None
            }
            Spot::Manage(on) => {
                self.sets = Some((&MANAGE, if on { "yes" } else { "no" }));
                None
            }
            Spot::Select => {
                self.selects = self.can(spot);
                self.trouble = None;
                None
            }
            Spot::Rotate(turn) => {
                let does = self.can(spot).then_some(Does::Rotate(turn))?;
                self.sends(does, now)
            }
            Spot::Screen(id) => {
                self.chosen = Some(id);
                self.trouble = None;
                None
            }
            Spot::Opens(list) => {
                if self.can(spot) {
                    let on = self.rows(list).iter().position(|row| row.on);
                    self.open = Some(list);
                    self.scrolled = 0;
                    self.reveals(on.unwrap_or(0));
                    if self.focus.is_some() {
                        self.focus = Some(Spot::Row(on.unwrap_or(0)));
                    }
                }
                None
            }
            Spot::Row(at) => {
                let list = self.open?;
                let row = self.rows(list).into_iter().nth(at)?;
                if !row.can {
                    return None;
                }
                self.shuts();
                match row.act {
                    Act::Set(setting, value) => {
                        self.sets = Some((setting, value));
                        None
                    }
                    Act::Wish(wish) => {
                        self.drafts(self.chosen?, wish, now);
                        None
                    }
                    Act::Use(_) if row.on => None,
                    Act::Use(name) => {
                        let trial = self.trial();
                        self.sends(Does::Use { name, trial }, now)
                    }
                    Act::Opens(about) => {
                        let dialog = Dialog::new(about, self.focus);
                        self.focus = Some(dialog.first());
                        self.trouble = None;
                        self.dialog = Some(dialog);
                        None
                    }
                }
            }
            Spot::Lit(_) | Spot::Turn(_) | Spot::Move(_) | Spot::Main => {
                let wish = self.wish(spot).filter(|_| self.can(spot))?;
                self.drafts(self.chosen?, wish, now);
                None
            }
            Spot::Discard => {
                self.discards();
                self.trouble = None;
                self.focus = None;
                None
            }
            Spot::Apply => {
                let lines = self.draft.as_ref()?.lines.clone();
                let saw = self.trial();
                self.sends(Does::Change(Change { saw, lines }), now)
            }
            Spot::Close => {
                self.is_done = true;
                None
            }
            Spot::Keep => self.trial().map(Does::Keep),
            Spot::Back => self.trial().map(Does::Revert),
            Spot::Name => {
                self.focus = Some(Spot::Name);
                None
            }
            Spot::Yes => {
                let does = self.dialog.as_ref()?.does()?;
                let does = self.sends(does, now)?;
                if let Some(dialog) = &mut self.dialog {
                    dialog.sent = true;
                    dialog.refused = None;
                }
                Some(does)
            }
            Spot::No => {
                self.closes();
                None
            }
        }
    }

    pub fn shuts(&mut self) {
        if let Some(list) = self.open.take()
            && self.focus.is_some()
        {
            self.focus = Some(Spot::Opens(list));
        }
    }

    pub fn reveals(&mut self, at: usize) {
        let Some(list) = self.open else { return };
        if at < scrolling(&self.rows(list)) {
            let first = (at + 1).saturating_sub(list.shows());
            self.scrolled = self.scrolled.clamp(first, at);
        }
    }

    pub fn scrolls(&mut self, by: isize) {
        let Some(list) = self.open else { return };
        let most = scrolling(&self.rows(list)).saturating_sub(list.shows());
        self.scrolled = self.scrolled.saturating_add_signed(by).min(most);
    }

    pub fn key(&mut self, key: Key, spots: &[Spot], now: Instant) -> Option<Does> {
        if key == Key::Escape {
            return self.escapes();
        }
        if self.is_typing() {
            if key == Key::Press {
                return self.press(Spot::Yes, now);
            }
            if self.dialog.as_mut().is_some_and(|dialog| dialog.edits(key)) {
                return None;
            }
        }
        if key == Key::Press {
            let spot = self.focus.filter(|spot| spots.contains(spot))?;
            return self.press(spot, now);
        }
        let rows: Vec<Spot> = self
            .open
            .map(|list| self.rows(list))
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(|(_, row)| row.can)
            .map(|(at, _)| Spot::Row(at))
            .collect();
        let spots = if self.open.is_some() { &rows } else { spots };
        let count = spots.len();
        let at = spots.iter().position(|spot| Some(*spot) == self.focus);
        let ahead = match key {
            Key::Left => self.speech.texts.run_leftwards(),
            Key::Right => !self.speech.texts.run_leftwards(),
            _ => matches!(key, Key::Next | Key::Down),
        };
        let next = match (at, ahead) {
            (None, true) => 0,
            (None, false) => count.saturating_sub(1),
            (Some(at), true) => (at + 1) % count.max(1),
            (Some(at), false) => at.checked_sub(1).unwrap_or(count.saturating_sub(1)),
        };
        self.focus = spots.get(next).copied();
        if let Some(Spot::Row(at)) = self.focus {
            self.reveals(at);
        }
        None
    }

    fn escapes(&mut self) -> Option<Does> {
        if self.drag.take().is_some() {
            return None;
        }
        if self.dialog.is_some() {
            self.closes();
            return None;
        }
        if self.open.is_some() {
            self.shuts();
            return None;
        }
        if self.trial().is_none() {
            self.focus = None;
        }
        self.trial().map(Does::Revert)
    }

    pub fn grabs(&mut self, id: u64, from: (f64, f64), now: Instant) {
        let desk = self.desk();
        if !self.is_waiting(now) && desk.iter().any(|one| one.id == id) {
            self.chosen = Some(id);
            self.drag = Some(Drag {
                id,
                from,
                by: (0.0, 0.0),
                desk,
                moving: false,
            });
        }
    }

    pub fn drags(&mut self, to: (f64, f64)) {
        if let Some(drag) = &mut self.drag {
            drag.by = (to.0 - drag.from.0, to.1 - drag.from.1);
            drag.moving |= drag.by.0.hypot(drag.by.1) > STILL;
        }
    }

    pub fn lands(&self, unit: f64) -> Option<Vec<Stand>> {
        let drag = self.drag.as_ref().filter(|drag| drag.moving)?;
        let (to, snap) = drag.to(unit)?;
        Some(dropped(&drag.desk, drag.id, to, snap))
    }

    pub fn drops(&mut self, unit: f64, now: Instant) {
        let drag = self.drag.take().filter(|drag| drag.moving);
        if let Some(drag) = drag
            && let Some(((x, y), snap)) = drag.to(unit)
        {
            self.drafts(drag.id, Wish::Drop { x, y, snap }, now);
        }
    }
}

pub fn scrolling(rows: &[Row]) -> usize {
    rows.iter()
        .filter(|row| !matches!(row.act, Act::Opens(_)))
        .count()
}

fn profiles(speech: &Speech, state: &State) -> Option<Vec<Row>> {
    let profiles = state.profiles.as_ref()?;
    let row = |label: String, act: Act| Row {
        label,
        below: String::new(),
        tag: String::new(),
        on: false,
        can: true,
        act,
    };
    let one = |profile: &Profile| Row {
        below: words::needs(speech, state, profile),
        tag: if profile.saved {
            String::new()
        } else {
            speech.text("from-file")
        },
        on: profiles.in_use.as_ref() == Some(&profile.name),
        can: profile.fits,
        ..row(profile.name.clone(), Act::Use(Some(profile.name.clone())))
    };
    let automatic = Row {
        below: speech.text("automatic-does"),
        on: profiles.in_use.is_none(),
        ..row(words::automatic(speech, state), Act::Use(None))
    };
    let that = |fits: bool| profiles.all.iter().filter(move |one| one.fits == fits);
    let mut rows: Vec<Row> = that(true).map(one).collect();
    rows.push(automatic);
    rows.extend(that(false).map(one));
    let new = speech.text("save-as-new");
    rows.push(row(new, Act::Opens(About::New)));
    if let Some(Profile { name, .. }) = profiles.used().filter(|used| used.saved) {
        for (word, about) in [
            ("rename-this", About::Rename(name.clone())),
            ("delete-this", About::Delete(name.clone())),
        ] {
            rows.push(row(speech.about(word, "name", name), Act::Opens(about)));
        }
    }
    Some(rows)
}

impl Drag {
    fn to(&self, unit: f64) -> Option<((i64, i64), i64)> {
        let one = self.desk.iter().find(|one| one.id == self.id)?;
        let along = |at: i64, by: f64| at + (by / unit.max(f64::MIN_POSITIVE)).round() as i64;
        let snap = (SNAPS / unit.max(f64::MIN_POSITIVE)).round() as i64;
        Some(((along(one.x, self.by.0), along(one.y, self.by.1)), snap))
    }
}

#[cfg(test)]
mod tests;

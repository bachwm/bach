use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::layout::Point;
use crate::places::PlaceId;
use crate::windows::{Part, WindowId, Windows};

pub const WORKSPACES: usize = 256;
pub const NAME_BYTES: usize = 64;
pub const ASKS: usize = 256;
pub const CARD_CORNERS_MOST: u32 = 64;
pub const CARD_FRAME_MOST: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorkspaceId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct States {
    pub active: bool,
    pub urgent: bool,
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    pub activate: bool,
    pub deactivate: bool,
    pub remove: bool,
    pub assign: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub at: Point,
    pub width: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardLook {
    pub corners: u32,
    pub frame: u32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LabelId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    pub picture: LabelId,
    pub at: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub at: Point,
    pub width: u32,
    pub height: u32,
    pub color: u32,
}

impl Mark {
    fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line {
    First,
    Second,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    pub name: String,
    pub number: Option<u32>,
    pub screen: Option<PlaceId>,
    pub states: States,
    pub abilities: Abilities,
    pub card: Option<Card>,
    pub look: CardLook,
    pub label: Option<Label>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub number: Option<u32>,
    pub group: Option<PlaceId>,
    pub states: States,
    pub abilities: Abilities,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    Activate(WorkspaceId),
    Deactivate(WorkspaceId),
    Remove(WorkspaceId),
    Assign(WorkspaceId, PlaceId),
    Make(PlaceId, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Many,
    Twice,
    Unknown,
    LongName,
    EmptyCard,
    CardLook,
}

#[derive(Clone, Debug, Default)]
pub struct Workspaces {
    shown: BTreeMap<WorkspaceId, Workspace>,
    wished: BTreeMap<WorkspaceId, Option<Workspace>>,
    making: bool,
    wished_making: Option<bool>,
    asks: VecDeque<Asked>,
    members: BTreeMap<WindowId, WorkspaceId>,
    wished_members: BTreeMap<WindowId, Option<WorkspaceId>>,
    labels: BTreeMap<WindowId, Label>,
    wished_labels: BTreeMap<WindowId, Option<Label>>,
    marks: BTreeMap<WindowId, Mark>,
    wished_marks: BTreeMap<WindowId, Mark>,
    lights: BTreeMap<(WindowId, Line), Mark>,
    wished_lights: BTreeMap<(WindowId, Line), Mark>,
}

pub(crate) fn seen_on(
    only: Option<PlaceId>,
    home: Option<(WorkspaceId, PlaceId)>,
) -> Option<PlaceId> {
    only.or(home.map(|(_, stays)| stays))
}

impl Workspaces {
    pub fn new() -> Workspaces {
        Workspaces::default()
    }

    pub fn shown(&self) -> &BTreeMap<WorkspaceId, Workspace> {
        &self.shown
    }

    pub fn shows_cards(&self, place: PlaceId) -> bool {
        let shown = self.shown.values();
        let active = shown.filter(|one| one.states.active && one.screen == Some(place));
        let mut cards = active.map(|one| one.card.is_some()).peekable();
        cards.peek().is_some() && cards.all(|has| has)
    }

    fn live(&self, id: WorkspaceId) -> Option<&Workspace> {
        match self.wished.get(&id) {
            Some(wished) => wished.as_ref(),
            None => self.shown.get(&id),
        }
    }

    fn count(&self) -> usize {
        let gone = self
            .wished
            .iter()
            .filter(|(id, wished)| wished.is_none() && self.shown.contains_key(id))
            .count();
        let new = self
            .wished
            .iter()
            .filter(|(id, wished)| wished.is_some() && !self.shown.contains_key(id))
            .count();
        (self.shown.len() + new).saturating_sub(gone)
    }

    pub fn make(&mut self, id: WorkspaceId) -> Result<(), Refused> {
        if self.live(id).is_some() || self.shown.contains_key(&id) {
            return Err(Refused::Twice);
        }
        if self.count() >= WORKSPACES {
            return Err(Refused::Many);
        }
        self.wished.insert(id, Some(Workspace::default()));
        Ok(())
    }

    pub fn change(
        &mut self,
        id: WorkspaceId,
        edit: impl FnOnce(&mut Workspace),
    ) -> Result<(), Refused> {
        let mut workspace = self.live(id).cloned().ok_or(Refused::Unknown)?;
        edit(&mut workspace);
        self.wished.insert(id, Some(workspace));
        Ok(())
    }

    pub fn name(&mut self, id: WorkspaceId, name: &str) -> Result<(), Refused> {
        if name.len() > NAME_BYTES {
            return Err(Refused::LongName);
        }
        self.change(id, |workspace| workspace.name = name.to_string())
    }

    pub fn lay(&mut self, id: WorkspaceId, card: Option<Card>) -> Result<(), Refused> {
        if card.is_some_and(|card| card.width == 0) {
            return Err(Refused::EmptyCard);
        }
        self.change(id, |workspace| workspace.card = card)
    }

    pub fn frame(&mut self, id: WorkspaceId, look: CardLook) -> Result<(), Refused> {
        if look.corners > CARD_CORNERS_MOST || look.frame > CARD_FRAME_MOST {
            return Err(Refused::CardLook);
        }
        self.change(id, |workspace| workspace.look = look)
    }

    pub fn label(&mut self, window: WindowId, label: Option<Label>) {
        self.wished_labels.insert(window, label);
    }

    pub fn mark(&mut self, window: WindowId, mark: Mark) {
        self.wished_marks.insert(window, mark);
    }

    pub fn mark_of(&self, window: WindowId) -> Option<Mark> {
        self.marks.get(&window).copied()
    }

    pub fn light(&mut self, window: WindowId, line: Line, light: Mark) {
        self.wished_lights.insert((window, line), light);
    }

    pub fn lights_of(&self, window: WindowId) -> impl Iterator<Item = Mark> {
        let both = [Line::First, Line::Second].into_iter();
        both.filter_map(move |line| self.lights.get(&(window, line)).copied())
    }

    pub fn label_of(&self, window: WindowId) -> Option<Label> {
        self.labels.get(&window).copied()
    }

    pub fn labels_on(&self, windows: &Windows) -> BTreeMap<LabelId, BTreeSet<PlaceId>> {
        let mut seen: BTreeMap<LabelId, BTreeSet<PlaceId>> = BTreeMap::new();
        let named = self.shown.values();
        for (label, on) in named.filter_map(|one| one.label.zip(one.screen)) {
            seen.entry(label.picture).or_default().insert(on);
        }
        if self.labels.is_empty() {
            return seen;
        }
        let drawn = windows.drawn().into_iter();
        let drawn = drawn.filter_map(|one| match one.part {
            Part::Window(id) => Some((id, one.on)),
            Part::Popup(_) | Part::Panel(_) => None,
        });
        let drawn: BTreeMap<WindowId, PlaceId> = drawn.collect();
        for (window, label) in &self.labels {
            let only = windows.laid().and_then(|laid| laid.only_on.get(window));
            let on =
                seen_on(only.copied(), self.stays(*window)).or_else(|| drawn.get(window).copied());
            if let Some(on) = on {
                seen.entry(label.picture).or_default().insert(on);
            }
        }
        seen
    }

    pub fn remove(&mut self, id: WorkspaceId) {
        if self.shown.contains_key(&id) {
            self.wished.insert(id, None);
        } else {
            self.wished.remove(&id);
        }
    }

    pub fn put(&mut self, window: WindowId, on: Option<WorkspaceId>) {
        self.wished_members.insert(window, on);
    }

    pub fn closed(&mut self, window: WindowId) -> bool {
        self.wished_members.remove(&window);
        self.wished_labels.remove(&window);
        self.labels.remove(&window);
        self.wished_marks.remove(&window);
        self.marks.remove(&window);
        self.wished_lights.retain(|(id, _), _| *id != window);
        self.lights.retain(|(id, _), _| *id != window);
        self.members.remove(&window).is_some()
    }

    pub fn on(&self, window: WindowId) -> Option<WorkspaceId> {
        self.members.get(&window).copied()
    }

    pub(crate) fn stays(&self, window: WindowId) -> Option<(WorkspaceId, PlaceId)> {
        let home = self.on(window)?;
        Some((home, self.shown.get(&home)?.screen?))
    }

    pub fn windows_on(&self, id: WorkspaceId) -> Vec<WindowId> {
        self.members
            .iter()
            .filter(|(_, on)| **on == id)
            .map(|(window, _)| *window)
            .collect()
    }

    pub fn making(&self) -> bool {
        self.making
    }

    pub fn offer_making(&mut self, making: bool) {
        self.wished_making = Some(making);
    }

    pub fn ask(&mut self, asked: Asked) -> bool {
        let able = |id: &WorkspaceId, can: fn(&Abilities) -> bool| {
            self.shown
                .get(id)
                .is_some_and(|workspace| can(&workspace.abilities))
        };
        let taken = match &asked {
            Asked::Activate(id) => able(id, |abilities| abilities.activate),
            Asked::Deactivate(id) => able(id, |abilities| abilities.deactivate),
            Asked::Remove(id) => able(id, |abilities| abilities.remove),
            Asked::Assign(id, _) => able(id, |abilities| abilities.assign),
            Asked::Make(_, name) => self.making && name.len() <= NAME_BYTES,
        };
        if !taken || self.asks.len() >= ASKS {
            return false;
        }
        self.asks.push_back(asked);
        true
    }

    pub fn asks_on(&mut self, lit: &[PlaceId]) {
        self.asks.retain(|asked| match asked {
            Asked::Assign(_, place) | Asked::Make(place, _) => lit.contains(place),
            _ => true,
        });
    }

    pub fn asks(&mut self) -> Vec<Asked> {
        self.asks.drain(..).collect()
    }

    pub fn apply(&mut self) -> bool {
        let mut changed = false;
        if let Some(making) = self.wished_making.take() {
            changed |= std::mem::replace(&mut self.making, making) != making;
        }
        for (id, wished) in std::mem::take(&mut self.wished) {
            changed |= match wished {
                Some(new) => self.shown.insert(id, new.clone()).as_ref() != Some(&new),
                None => self.shown.remove(&id).is_some(),
            };
        }
        for (window, on) in std::mem::take(&mut self.wished_members) {
            match on {
                Some(on) => self.members.insert(window, on),
                None => self.members.remove(&window),
            };
        }
        for (window, label) in std::mem::take(&mut self.wished_labels) {
            match label {
                Some(label) => self.labels.insert(window, label),
                None => self.labels.remove(&window),
            };
        }
        self.marks.extend(std::mem::take(&mut self.wished_marks));
        self.marks.retain(|_, mark| !mark.is_empty());
        self.lights.extend(std::mem::take(&mut self.wished_lights));
        self.lights.retain(|_, light| !light.is_empty());
        let shown = &self.shown;
        self.members.retain(|_, on| shown.contains_key(on));
        changed
    }

    pub fn clear(&mut self) -> bool {
        self.wished.clear();
        self.wished_making = None;
        self.asks.clear();
        self.members.clear();
        self.wished_members.clear();
        self.labels.clear();
        self.wished_labels.clear();
        self.marks.clear();
        self.wished_marks.clear();
        self.lights.clear();
        self.wished_lights.clear();
        let had = !self.shown.is_empty() || self.making;
        self.shown.clear();
        self.making = false;
        had
    }

    pub fn listed(&self, lit: &[PlaceId]) -> BTreeMap<WorkspaceId, Listed> {
        let mut numbered = BTreeSet::new();
        let mut listed: BTreeMap<WorkspaceId, Listed> = self
            .shown
            .iter()
            .map(|(id, workspace)| {
                let group = workspace.screen.filter(|place| lit.contains(place));
                let number = workspace
                    .number
                    .filter(|number| group.is_none() || numbered.insert((group, *number)));
                let listed = Listed {
                    name: workspace.name.clone(),
                    number,
                    group,
                    states: workspace.states,
                    abilities: workspace.abilities,
                };
                (*id, listed)
            })
            .collect();
        let mut next: BTreeMap<PlaceId, u32> = BTreeMap::new();
        for one in listed.values_mut() {
            let Some(group) = one.group else {
                continue;
            };
            if one.number.is_some() {
                continue;
            }
            let free = next.entry(group).or_insert(1);
            while numbered.contains(&(Some(group), *free)) {
                *free = free.saturating_add(1);
            }
            numbered.insert((Some(group), *free));
            one.number = Some(*free);
        }
        listed
    }
}

#[cfg(test)]
mod tests;

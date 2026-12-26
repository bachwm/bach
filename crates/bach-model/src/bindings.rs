use std::collections::{BTreeMap, BTreeSet};

use crate::contract::Time;
use crate::input::DeviceId;

pub const BINDINGS: usize = 1024;
pub const HELD: usize = 256;
pub const LAYOUTS: usize = 4;
pub const REPEAT_DELAY_MS: u64 = 600;
pub const REPEAT_PER_SECOND: u64 = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Mods(u32);

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const SHIFT: Mods = Mods(1);
    pub const CTRL: Mods = Mods(4);
    pub const ALT: Mods = Mods(8);
    pub const MOD3: Mods = Mods(32);
    pub const LOGO: Mods = Mods(64);
    pub const MOD5: Mods = Mods(128);
    const ALL: u32 = 1 | 4 | 8 | 32 | 64 | 128;

    pub fn wire(bits: u32) -> Option<Mods> {
        (bits & !Mods::ALL == 0).then_some(Mods(bits))
    }

    pub fn held(bits: u32) -> Mods {
        Mods(bits & Mods::ALL)
    }

    pub fn bits(self) -> u32 {
        self.0
    }

    pub fn with(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }

    fn meets(self, other: Mods) -> bool {
        self.0 & other.0 != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub trigger: Trigger,
    pub mods: Mods,
    pub layout: Option<u32>,
    pub repeat: bool,
    pub while_locked: bool,
    pub enabled: bool,
    pub made: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Key(u32),
    Button(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Enabled(bool),
    Layout(Option<u32>),
    Repeat(bool),
    WhileLocked(bool),
}

impl Change {
    fn slot(self) -> u8 {
        match self {
            Change::Enabled(_) => 0,
            Change::Layout(_) => 1,
            Change::Repeat(_) => 2,
            Change::WhileLocked(_) => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Struck {
    pub device: DeviceId,
    pub code: u32,
    pub mods: Mods,
    pub layout: u32,
    pub syms: [Option<u32>; LAYOUTS],
    pub modifier: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    App,
    Pressed(BindingId),
    Released(BindingId),
    Repeated(BindingId),
    AteUnbound,
    LetGo,
    Swallowed,
}

impl Heard {
    pub fn tells(self) -> bool {
        matches!(
            self,
            Heard::Pressed(_)
                | Heard::Released(_)
                | Heard::Repeated(_)
                | Heard::AteUnbound
                | Heard::LetGo
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Full,
    Taken(BindingId),
    Unknown(BindingId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Many,
    Staged(BindingId),
    Held(BindingId),
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    App,
    Binding(BindingId),
    Swallowed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Repeating {
    binding: BindingId,
    key: (DeviceId, u32),
    next: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rate {
    delay_ms: u64,
    interval_ms: Option<u64>,
}

impl Default for Rate {
    fn default() -> Rate {
        Rate::new(REPEAT_DELAY_MS, REPEAT_PER_SECOND)
    }
}

impl Rate {
    fn new(delay_ms: u64, per_second: u64) -> Rate {
        Rate {
            delay_ms,
            interval_ms: (per_second > 0).then(|| (1000 / per_second).max(1)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Bindings {
    table: BTreeMap<BindingId, Binding>,
    staged: BTreeMap<(BindingId, u8), Change>,
    eat_staged: Option<bool>,
    eating: bool,
    watch_staged: Option<Mods>,
    watched: Mods,
    staged_let_go: bool,
    watched_let_go: bool,
    held: BTreeMap<(DeviceId, u32), Hold>,
    clicked: BTreeSet<(DeviceId, u32)>,
    repeat: Option<Repeating>,
    rate: Rate,
    locked: bool,
    made: u64,
}

fn lower(sym: u32) -> u32 {
    if (0x41..=0x5a).contains(&sym) {
        sym + 0x20
    } else {
        sym
    }
}

fn latin(sym: u32) -> bool {
    (0x20..=0x7e).contains(&sym)
}

impl Bindings {
    pub fn new() -> Bindings {
        Bindings::default()
    }

    pub fn binding(&self, id: BindingId) -> Option<Binding> {
        self.table.get(&id).copied()
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    pub fn eating(&self) -> bool {
        self.eating
    }

    pub fn bind(&mut self, id: BindingId, sym: u32, mods: Mods) -> Result<(), Refused> {
        self.make(id, Trigger::Key(lower(sym)), mods)
    }

    pub fn bind_button(&mut self, id: BindingId, button: u32, mods: Mods) -> Result<(), Refused> {
        self.make(id, Trigger::Button(button), mods)
    }

    fn make(&mut self, id: BindingId, trigger: Trigger, mods: Mods) -> Result<(), Refused> {
        if self.table.contains_key(&id) {
            return Err(Refused::Taken(id));
        }
        if self.table.len() >= BINDINGS {
            return Err(Refused::Full);
        }
        self.made = self.made.saturating_add(1);
        self.table.insert(
            id,
            Binding {
                trigger,
                mods,
                layout: None,
                repeat: false,
                while_locked: false,
                enabled: false,
                made: self.made,
            },
        );
        Ok(())
    }

    pub fn unbind(&mut self, id: BindingId) {
        if self.table.remove(&id).is_none() {
            return;
        }
        self.staged.retain(|(binding, _), _| *binding != id);
        for hold in self.held.values_mut() {
            if *hold == Hold::Binding(id) {
                *hold = Hold::Swallowed;
            }
        }
        if self.repeat.is_some_and(|repeat| repeat.binding == id) {
            self.repeat = None;
        }
    }

    pub fn stage(&mut self, id: BindingId, change: Change) -> Result<(), Refused> {
        if !self.table.contains_key(&id) {
            return Err(Refused::Unknown(id));
        }
        self.staged.insert((id, change.slot()), change);
        Ok(())
    }

    pub fn stage_eat(&mut self, eat: bool) {
        self.eat_staged = Some(eat);
    }

    pub fn stop_eating(&mut self) {
        self.eat_staged = None;
        self.eating = false;
    }

    pub fn stage_watch(&mut self, mods: Mods) {
        self.watch_staged = Some(mods);
        self.staged_let_go = false;
    }

    pub fn stop_watching(&mut self) {
        self.watch_staged = None;
        self.watched = Mods::NONE;
        self.staged_let_go = false;
        self.watched_let_go = false;
    }

    pub fn watches(&self) -> bool {
        self.watched != Mods::NONE || self.watch_staged.is_some_and(|mods| mods != Mods::NONE)
    }

    pub fn modifiers_are(&mut self, held: Mods) {
        self.watched_let_go |= !self.watched.meets(held);
        self.staged_let_go |= self.watch_staged.is_some_and(|mods| !mods.meets(held));
    }

    pub fn let_go_due(&mut self) -> Option<Heard> {
        let let_go = std::mem::take(&mut self.watched_let_go);
        if self.watched == Mods::NONE || !let_go {
            return None;
        }
        self.watched = Mods::NONE;
        Some(Heard::LetGo)
    }

    pub fn land(&mut self) {
        for ((id, _), change) in std::mem::take(&mut self.staged) {
            let Some(binding) = self.table.get_mut(&id) else {
                continue;
            };
            match change {
                Change::Enabled(on) => binding.enabled = on,
                Change::Layout(layout) => binding.layout = layout,
                Change::Repeat(on) => binding.repeat = on,
                Change::WhileLocked(on) => binding.while_locked = on,
            }
        }
        if let Some(eat) = self.eat_staged.take() {
            self.eating = eat;
        }
        if let Some(watch) = self.watch_staged.take() {
            self.watched = watch;
            self.watched_let_go = std::mem::take(&mut self.staged_let_go);
        }
        if let Some(repeat) = self.repeat {
            let goes_on = self.table.get(&repeat.binding).is_some_and(|binding| {
                binding.enabled && binding.repeat && (binding.while_locked || !self.locked)
            });
            if !goes_on {
                self.repeat = None;
            }
        }
    }

    pub fn reset(&mut self) {
        self.table.clear();
        self.staged.clear();
        self.stop_eating();
        self.stop_watching();
        self.repeat = None;
        for hold in self.held.values_mut() {
            if matches!(hold, Hold::Binding(_)) {
                *hold = Hold::Swallowed;
            }
        }
    }

    pub fn set_locked(&mut self, locked: bool) {
        if locked != self.locked {
            self.repeat = None;
        }
        self.locked = locked;
    }

    pub fn set_rate(&mut self, delay_ms: u64, per_second: u64) {
        self.rate = Rate::new(delay_ms, per_second);
        if self.rate.interval_ms.is_none() {
            self.repeat = None;
        }
    }

    pub fn press(&mut self, struck: Struck, now: Time) -> Heard {
        let key = (struck.device, struck.code);
        if self.held.contains_key(&key) {
            return Heard::Swallowed;
        }
        if !struck.modifier {
            self.repeat = None;
        }
        if self.held.len() >= HELD {
            return Heard::App;
        }
        let (heard, hold) = if struck.modifier {
            (Heard::App, Hold::App)
        } else if let Some(id) = self.matching(&struck) {
            self.eating &= self.locked;
            if self.rate.interval_ms.is_some()
                && self.table.get(&id).is_some_and(|binding| binding.repeat)
            {
                self.repeat = Some(Repeating {
                    binding: id,
                    key,
                    next: now.after(self.rate.delay_ms),
                });
            }
            (Heard::Pressed(id), Hold::Binding(id))
        } else if self.eating && !self.locked {
            self.eating = false;
            (Heard::AteUnbound, Hold::Swallowed)
        } else {
            (Heard::App, Hold::App)
        };
        self.held.insert(key, hold);
        heard
    }

    pub fn click(&mut self, device: DeviceId, button: u32, mods: Mods) -> Heard {
        let found = (!self.locked)
            .then(|| self.first(mods, &|binding| binding.trigger == Trigger::Button(button)))
            .flatten();
        self.clicks(device, button, found)
    }

    pub fn click_on_a_bar(&mut self, device: DeviceId, button: u32, mods: Mods) -> Heard {
        if mods == Mods::NONE {
            self.clicks(device, button, None)
        } else {
            self.click(device, button, mods)
        }
    }

    fn clicks(&mut self, device: DeviceId, button: u32, found: Option<BindingId>) -> Heard {
        let key = (device, button);
        if self.held.contains_key(&key) {
            return Heard::Swallowed;
        }
        if self.held.len() >= HELD {
            return Heard::App;
        }
        let (heard, hold) = match found {
            Some(id) => (Heard::Pressed(id), Hold::Binding(id)),
            None => (Heard::App, Hold::App),
        };
        self.held.insert(key, hold);
        self.clicked.insert(key);
        heard
    }

    pub fn clicking(&self) -> bool {
        !self.clicked.is_empty()
    }

    pub fn buttons_go(&mut self) -> Vec<Heard> {
        let buttons: Vec<(DeviceId, u32)> = self.clicked.iter().copied().collect();
        self.let_go(buttons)
    }

    pub fn release(&mut self, device: DeviceId, code: u32) -> Heard {
        self.clicked.remove(&(device, code));
        if self
            .repeat
            .is_some_and(|repeat| repeat.key == (device, code))
        {
            self.repeat = None;
        }
        match self.held.remove(&(device, code)) {
            None | Some(Hold::App) => Heard::App,
            Some(Hold::Swallowed) => Heard::Swallowed,
            Some(Hold::Binding(id)) => Heard::Released(id),
        }
    }

    pub fn device_gone(&mut self, device: DeviceId) -> Vec<Heard> {
        let keys: Vec<(DeviceId, u32)> = self
            .held
            .keys()
            .copied()
            .filter(|(held, _)| *held == device)
            .collect();
        self.let_go(keys)
    }

    pub fn release_all(&mut self) -> Vec<Heard> {
        let keys: Vec<(DeviceId, u32)> = self.held.keys().copied().collect();
        self.let_go(keys)
    }

    pub fn tick(&mut self, now: Time) -> Option<Heard> {
        let interval = self.rate.interval_ms?;
        let repeat = self.repeat.as_mut()?;
        if now.0 < repeat.next.0 {
            return None;
        }
        repeat.next = now.after(interval);
        Some(Heard::Repeated(repeat.binding))
    }

    pub fn deadline(&self) -> Option<Time> {
        self.repeat.map(|repeat| repeat.next)
    }

    pub fn holds(&self, device: DeviceId) -> bool {
        self.held.keys().any(|(held, _)| *held == device)
    }

    pub fn broken(&self) -> Option<Flaw> {
        if self.table.len() > BINDINGS
            || self.held.len() > HELD
            || self.clicked.iter().any(|key| !self.held.contains_key(key))
        {
            return Some(Flaw::Many);
        }
        if let Some((id, _)) = self
            .staged
            .keys()
            .find(|(id, _)| !self.table.contains_key(id))
        {
            return Some(Flaw::Staged(*id));
        }
        for hold in self.held.values() {
            if let Hold::Binding(id) = hold
                && !self.table.contains_key(id)
            {
                return Some(Flaw::Held(*id));
            }
        }
        if let Some(repeat) = self.repeat {
            let sound = self.rate.interval_ms.is_some()
                && self.held.get(&repeat.key) == Some(&Hold::Binding(repeat.binding))
                && self.table.get(&repeat.binding).is_some_and(|binding| {
                    binding.enabled && binding.repeat && (binding.while_locked || !self.locked)
                });
            if !sound {
                return Some(Flaw::Repeat);
            }
        }
        None
    }

    fn let_go(&mut self, keys: Vec<(DeviceId, u32)>) -> Vec<Heard> {
        keys.into_iter()
            .map(|(device, code)| self.release(device, code))
            .filter(|heard| matches!(heard, Heard::Released(_)))
            .collect()
    }

    fn matching(&self, struck: &Struck) -> Option<BindingId> {
        let at = |layout: u32| {
            usize::try_from(layout)
                .ok()
                .and_then(|layout| struck.syms.get(layout).copied().flatten())
                .map(lower)
        };
        let active = at(struck.layout);
        let first = |fits: &dyn Fn(&Binding) -> bool| self.first(struck.mods, fits);
        let found = first(&|binding: &Binding| {
            match binding.layout {
                Some(layout) => at(layout),
                None => active,
            }
            .is_some_and(|sym| binding.trigger == Trigger::Key(sym))
        });
        if found.is_some() || active.is_some_and(latin) {
            return found;
        }
        struck
            .syms
            .iter()
            .copied()
            .flatten()
            .map(lower)
            .filter(|sym| latin(*sym))
            .find_map(|sym| {
                first(&|binding: &Binding| {
                    binding.layout.is_none() && binding.trigger == Trigger::Key(sym)
                })
            })
    }

    fn first(&self, mods: Mods, fits: &dyn Fn(&Binding) -> bool) -> Option<BindingId> {
        self.table
            .iter()
            .filter(|(_, binding)| binding.while_locked || !self.locked)
            .filter(|(_, binding)| binding.enabled && binding.mods == mods && fits(binding))
            .min_by_key(|(_, binding)| binding.made)
            .map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests;

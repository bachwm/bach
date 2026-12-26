use std::collections::BTreeMap;

use crate::bindings::BindingId;
use crate::input::DeviceId;

pub const FINGERS: [u32; 2] = [3, 4];
pub const STEPS: i64 = 256;
pub const ENDED_MOST: usize = 4;
pub const PASSED_MOST: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Fingers,
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swiped {
    Began(BindingId),
    Passed(BindingId, Passed),
    Moved(BindingId, i32, i32),
    Ended(BindingId, bool),
}

impl Swiped {
    pub fn binding(self) -> BindingId {
        match self {
            Swiped::Began(id)
            | Swiped::Passed(id, _)
            | Swiped::Moved(id, ..)
            | Swiped::Ended(id, _) => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passed {
    pub after: u32,
    pub at: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bound {
    fingers: u32,
    enabled: bool,
    staged: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Swipe {
    binding: BindingId,
    device: DeviceId,
    since: u64,
    moved: (i64, i64),
    told: (i32, i32),
    passed: Vec<Passed>,
    began: bool,
}

impl Swipe {
    fn stands(&self) -> (i32, i32) {
        (told(self.moved.0), told(self.moved.1))
    }

    fn passes(&mut self, now: u64) {
        if self.passed.len() >= PASSED_MOST {
            self.passed.remove(PASSED_MOST / 2);
        }
        let after = now.saturating_sub(self.since);
        self.passed.push(Passed {
            after: u32::try_from(after).unwrap_or(u32::MAX),
            at: self.stands(),
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Swipes {
    bound: BTreeMap<BindingId, Bound>,
    swipe: Option<Swipe>,
    ended: Vec<(Swipe, bool)>,
}

pub fn steps(by: f64) -> i64 {
    let stepped = (by * STEPS as f64).round();
    if stepped.is_nan() {
        0
    } else {
        stepped.clamp(i64::MIN as f64, i64::MAX as f64) as i64
    }
}

fn fresh(swipe: &Swipe) -> bool {
    !swipe.began || !swipe.passed.is_empty()
}

fn told_of(swipe: &mut Swipe, news: &mut Vec<Swiped>) {
    if !swipe.began {
        swipe.began = true;
        news.push(Swiped::Began(swipe.binding));
    }
    for passed in swipe.passed.drain(..) {
        news.push(Swiped::Passed(swipe.binding, passed));
    }
    let moved = swipe.stands();
    if moved != swipe.told {
        swipe.told = moved;
        news.push(Swiped::Moved(swipe.binding, moved.0, moved.1));
    }
}

fn told(moved: i64) -> i32 {
    i32::try_from(moved).unwrap_or(if moved < 0 { i32::MIN } else { i32::MAX })
}

impl Swipes {
    pub fn new() -> Swipes {
        Swipes::default()
    }

    pub fn bind(&mut self, id: BindingId, fingers: u32) -> Result<(), Refused> {
        if !FINGERS.contains(&fingers) {
            return Err(Refused::Fingers);
        }
        if self.bound.values().any(|bound| bound.fingers == fingers) {
            return Err(Refused::Taken);
        }
        self.bound.insert(
            id,
            Bound {
                fingers,
                enabled: false,
                staged: None,
            },
        );
        Ok(())
    }

    pub fn unbind(&mut self, id: BindingId) {
        self.bound.remove(&id);
        let its = |swipe: &Swipe| swipe.binding == id;
        if self.swipe.as_ref().is_some_and(its) {
            self.swipe = None;
        }
        self.ended.retain(|(swipe, _)| swipe.binding != id);
    }

    pub fn stage(&mut self, id: BindingId, enabled: bool) {
        if let Some(bound) = self.bound.get_mut(&id) {
            bound.staged = Some(enabled);
        }
    }

    pub fn land(&mut self) {
        for bound in self.bound.values_mut() {
            if let Some(enabled) = bound.staged.take() {
                bound.enabled = enabled;
            }
        }
    }

    pub fn heard_by(&self, fingers: u32) -> Option<BindingId> {
        let mut bound = self.bound.iter();
        let hears = bound.find(|(_, bound)| bound.enabled && bound.fingers == fingers);
        hears.map(|(id, _)| *id)
    }

    pub fn begin(&mut self, device: DeviceId, binding: BindingId, now: u64) -> bool {
        if self.swipe.is_some() || self.ended.len() >= ENDED_MOST {
            return false;
        }
        if !self.bound.contains_key(&binding) {
            return false;
        }
        self.swipe = Some(Swipe {
            binding,
            device,
            since: now,
            moved: (0, 0),
            told: (0, 0),
            passed: Vec::new(),
            began: false,
        });
        true
    }

    pub fn moved(&mut self, device: DeviceId, (dx, dy): (i64, i64), now: u64) -> bool {
        if let Some(swipe) = &mut self.swipe
            && swipe.device == device
        {
            let stood = swipe.stands();
            swipe.moved = (
                swipe.moved.0.saturating_add(dx),
                swipe.moved.1.saturating_add(dy),
            );
            if swipe.stands() != stood {
                swipe.passes(now);
            }
        }
        self.waits()
    }

    pub fn end(&mut self, device: DeviceId, cancelled: bool, now: u64) -> bool {
        if !self.runs_on(device) {
            return false;
        }
        if let Some(swipe) = &mut self.swipe {
            swipe.passes(now);
        }
        self.finish(cancelled)
    }

    pub fn gone(&mut self, device: DeviceId) -> bool {
        self.runs_on(device) && self.finish(true)
    }

    pub fn cancel(&mut self) -> bool {
        self.finish(true)
    }

    pub fn runs(&self) -> Option<(DeviceId, BindingId)> {
        let swipe = self.swipe.as_ref()?;
        Some((swipe.device, swipe.binding))
    }

    fn runs_on(&self, device: DeviceId) -> bool {
        self.runs().is_some_and(|(on, _)| on == device)
    }

    fn finish(&mut self, cancelled: bool) -> bool {
        let ended = self.swipe.take().map(|swipe| (swipe, cancelled));
        let ends = ended.is_some();
        self.ended.extend(ended);
        ends
    }

    pub fn swiping(&self) -> bool {
        self.swipe.is_some()
    }

    pub fn waits(&self) -> bool {
        !self.ended.is_empty() || self.swipe.as_ref().is_some_and(fresh)
    }

    pub fn news(&mut self) -> Vec<Swiped> {
        let mut news = Vec::new();
        for (mut swipe, cancelled) in std::mem::take(&mut self.ended) {
            told_of(&mut swipe, &mut news);
            news.push(Swiped::Ended(swipe.binding, cancelled));
        }
        if let Some(swipe) = &mut self.swipe {
            told_of(swipe, &mut news);
        }
        news
    }

    pub fn reset(&mut self) {
        *self = Swipes::default();
    }
}

#[cfg(test)]
mod tests;

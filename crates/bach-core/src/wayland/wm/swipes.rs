use bach_model::{
    BindingId, DeviceId, ENDED_MOST, Passed, Pointed, Swiped, Why, Wish, swipe_steps,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, New};

use super::super::Server;
use super::super::gestures::{Gesture, Spread, Touched};
use super::super::protocol::server::bach_wm_swipe_binding_v1::{self, BachWmSwipeBindingV1};
use super::bindings::{Felt, Held, Step, Swiping};

const STEPS: f64 = 256.0;

#[derive(Debug)]
pub(super) enum Earlier {
    Hands(Pointed),
    Swipes(Vec<Swiped>),
}

fn ends(swiped: &Swiped) -> bool {
    matches!(swiped, Swiped::Ended(..))
}

impl Server {
    pub fn swipe_began(&mut self, device: DeviceId, fingers: u32, at: u64) {
        self.touchpad_begins_anew(device, at);
        let Some(binding) = self.wm.swipes.heard_by(fingers) else {
            self.gesture_began(device, Gesture::Swipe, fingers);
            return;
        };
        if self.wm_hears_swipes() && self.wm_swiper().is_none() {
            self.hold(Held::Swipe(device, binding, Swiping::Begins { at }));
        }
    }

    pub(in crate::wayland) fn touchpad_begins_anew(&mut self, device: DeviceId, at: u64) {
        if self.wm_swipes_on(device).is_some() {
            self.swipe_ended(device, true, at);
        }
        if let Some(what) = self.app_gesture_of(device) {
            self.gesture_ended(device, what, true);
        }
    }

    pub fn swipe_moved(&mut self, device: DeviceId, by: (f64, f64), at: u64) {
        if let Some(binding) = self.wm_swipes_on(device) {
            let by = (swipe_steps(by.0), swipe_steps(by.1));
            let steps = vec![Step { by, at }];
            self.hold(Held::Swipe(device, binding, Swiping::Moves(steps)));
        } else {
            self.gesture_moved(device, Gesture::Swipe, Spread::straight(by));
        }
    }

    pub fn swipe_ended(&mut self, device: DeviceId, cancelled: bool, at: u64) {
        if let Some(binding) = self.wm_swipes_on(device) {
            self.hold(Held::Swipe(
                device,
                binding,
                Swiping::Ends { cancelled, at },
            ));
        } else {
            self.gesture_ended(device, Gesture::Swipe, cancelled);
        }
    }

    fn wm_swipes_on(&self, device: DeviceId) -> Option<BindingId> {
        let (on, binding) = self.wm_swiper()?;
        (on == device).then_some(binding)
    }

    fn app_gesture_of(&self, device: DeviceId) -> Option<Gesture> {
        let gesture = |felt: &Felt| matches!(felt.held, Held::Gesture(of, ..) if of == device);
        match self.wm.waiting.last(gesture).map(|felt| &felt.held) {
            Some(Held::Gesture(_, _, Touched::Ends { .. })) => None,
            Some(Held::Gesture(_, what, _)) => Some(*what),
            _ => {
                let running = self.hands.touching.filter(|(on, _)| *on == device);
                running.map(|(_, what)| what)
            }
        }
    }

    fn wm_swiper(&self) -> Option<(DeviceId, BindingId)> {
        let swipe = |felt: &Felt| matches!(felt.held, Held::Swipe(..));
        let last = self.wm.waiting.last(swipe);
        match last.map(|felt| &felt.held) {
            Some(Held::Swipe(_, _, Swiping::Ends { .. })) => None,
            Some(Held::Swipe(device, binding, _)) => Some((*device, *binding)),
            _ => self.wm.swipes.runs(),
        }
    }

    fn wm_hears_swipes(&self) -> bool {
        self.wm.in_control()
            && !self.locked()
            && !self.wm.pointing.dragging()
            && !self.pen_presses()
    }

    pub(super) fn swipe_now(&mut self, device: DeviceId, binding: BindingId, swiping: Swiping) {
        match swiping {
            Swiping::Begins { at } => {
                let ended =
                    |one: &&Earlier| matches!(one, Earlier::Swipes(all) if all.iter().any(ends));
                let full = self.wm.earlier.iter().filter(ended).count() >= ENDED_MOST;
                if !full && self.wm_hears_swipes() && self.wm.swipes.begin(device, binding, at) {
                    self.wm_swipe_turns();
                }
            }
            Swiping::Moves(steps) => {
                for step in steps {
                    self.wm.swipes.moved(device, step.by, step.at);
                }
            }
            Swiping::Ends { cancelled, at } => {
                if self.wm.swipes.end(device, cancelled, at) {
                    self.wm_swipe_turns();
                }
            }
        }
        self.wm_swipe_waits();
    }

    pub(in crate::wayland) fn wm_swipe_ends(&mut self) {
        if self.wm.swipes.cancel() {
            self.wm_swipe_turns();
        }
        self.wm_swipe_waits();
    }

    pub(in crate::wayland) fn wm_swipe_gone(&mut self, device: DeviceId) {
        if self.wm.swipes.gone(device) {
            self.wm_swipe_turns();
        }
        self.wm_swipe_waits();
    }

    fn wm_swipe_forgets(&mut self, binding: BindingId) {
        self.forget_held(|held| matches!(held, Held::Swipe(_, of, _) if *of == binding));
        for earlier in &mut self.wm.earlier {
            if let Earlier::Swipes(swiped) = earlier {
                swiped.retain(|one| one.binding() != binding);
            }
        }
    }

    fn wm_swipe_turns(&mut self) {
        let windows = &self.wm.windows;
        let known = |id| windows.contains_key(&id);
        let pointed = self.wm.pointing.news_of_hands(known);
        if !pointed.is_empty() {
            self.wm.earlier.push(Earlier::Hands(pointed));
        }
        let swiped = self.wm.swipes.news();
        self.wm.earlier.push(Earlier::Swipes(swiped));
    }

    fn wm_swipe_waits(&mut self) {
        let waits = !self.wm.earlier.is_empty() || self.wm.swipes.waits();
        if waits && self.wm.in_control() && !self.wm.taking {
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }

    pub(super) fn wm_tells_earlier(&mut self) {
        for earlier in std::mem::take(&mut self.wm.earlier) {
            match earlier {
                Earlier::Hands(pointed) => self.wm_tells(pointed),
                Earlier::Swipes(swiped) => self.wm_tells_swiped(swiped),
            }
        }
    }

    pub(super) fn wm_tells_swipes(&mut self) {
        let swiped = self.wm.swipes.news();
        self.wm_tells_swiped(swiped);
    }

    fn wm_tells_swiped(&mut self, all: Vec<Swiped>) {
        for swiped in all {
            let Some(binding) = self.wm.swiped.get(&swiped.binding()) else {
                continue;
            };
            match swiped {
                Swiped::Began(_) => binding.began(),
                Swiped::Passed(_, Passed { after, at }) => {
                    let (dx, dy) = (f64::from(at.0) / STEPS, f64::from(at.1) / STEPS);
                    binding.passed(after, dx, dy);
                }
                Swiped::Moved(_, dx, dy) => {
                    binding.moved(f64::from(dx) / STEPS, f64::from(dy) / STEPS);
                }
                Swiped::Ended(_, cancelled) => binding.ended(u32::from(cancelled)),
            }
        }
    }

    pub(super) fn wm_binds_swipe(
        &mut self,
        data_init: &mut DataInit<'_, Server>,
        id: New<BachWmSwipeBindingV1>,
        fingers: u32,
        ours: bool,
    ) {
        self.wm.made = self.wm.made.wrapping_add(1);
        let binding = BindingId(self.wm.made);
        let resource = data_init.init(id, binding);
        if !ours {
            return;
        }
        if self.wm.swipes.bind(binding, fingers).is_err() {
            self.wm_drop(Why::Swipe);
            return;
        }
        self.wm.swiped.insert(binding, resource);
    }

    fn wm_swipe_wish(&mut self, binding: BindingId, enabled: bool) {
        let said = self.wm.rounds.wish(Wish::Bindings);
        if said.is_empty() && self.wm.in_control() {
            self.wm.swipes.stage(binding, enabled);
        }
        self.wm_hears(said);
    }
}

impl Dispatch<BachWmSwipeBindingV1, BindingId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmSwipeBindingV1,
        request: bach_wm_swipe_binding_v1::Request,
        data: &BindingId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if state.wm.swiped.get(data) != Some(resource) {
            return;
        }
        match request {
            bach_wm_swipe_binding_v1::Request::Enable => state.wm_swipe_wish(*data, true),
            bach_wm_swipe_binding_v1::Request::Disable => state.wm_swipe_wish(*data, false),
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &BachWmSwipeBindingV1,
        data: &BindingId,
    ) {
        if state.wm.swiped.get(data) == Some(resource) {
            state.wm.swiped.remove(data);
            state.wm.swipes.unbind(*data);
            state.wm_swipe_forgets(*data);
        }
    }
}

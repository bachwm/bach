use bach_config::wm::works_while_locked;
use bach_model::{
    BindingChange, BindingId, DeviceId, Entry, Heard, LAYOUTS, Merge, Mods, PASSED_MOST, Struck,
    Trigger, Wait, Why, Wish,
};
use smithay::backend::input::InputTime;
use smithay::input::keyboard::{KeysymHandle, ModifiersState};
use smithay::input::pointer::AxisFrame;
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, New};

use super::super::Server;
use super::super::bound::Bound;
use super::super::gestures::{Gesture, Touched};
use super::super::kept::Moved;
use super::super::pens::Stroke;
use super::super::protocol::server::bach_wm_key_binding_v1::{self, BachWmKeyBindingV1};

const KEYBOARD: DeviceId = DeviceId(u64::MAX);

#[derive(Clone, Debug)]
pub(in crate::wayland) enum Held {
    Key(DeviceId, u32, bool),
    Button(DeviceId, u32, bool),
    To((f64, f64), Option<Moved>),
    By(Moved),
    Scroll(AxisFrame),
    Swipe(DeviceId, BindingId, Swiping),
    Gesture(DeviceId, Gesture, Touched),
    Pen(DeviceId, Option<Stroke>),
}

#[derive(Clone, Debug)]
pub(in crate::wayland) struct Felt {
    pub(super) held: Held,
    at: Option<InputTime>,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::wayland) struct Step {
    pub(super) by: (i64, i64),
    pub(super) at: u64,
}

#[derive(Clone, Debug)]
pub(in crate::wayland) enum Swiping {
    Begins { at: u64 },
    Moves(Vec<Step>),
    Ends { cancelled: bool, at: u64 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Motion,
    Swipe,
    Gesture(DeviceId),
}

impl Held {
    pub(in crate::wayland) fn device(&self) -> Option<DeviceId> {
        match self {
            Held::Key(device, ..)
            | Held::Button(device, ..)
            | Held::Swipe(device, ..)
            | Held::Gesture(device, ..)
            | Held::Pen(device, _) => Some(*device),
            Held::To(..) | Held::By(..) | Held::Scroll(_) => None,
        }
    }

    fn flows(&self) -> Option<Flow> {
        match self {
            Held::To(..) | Held::By(..) | Held::Scroll(_) | Held::Pen(_, Some(_)) => {
                Some(Flow::Motion)
            }
            Held::Swipe(_, _, Swiping::Moves(_)) => Some(Flow::Swipe),
            Held::Gesture(device, _, Touched::Moves(_)) => Some(Flow::Gesture(*device)),
            _ => None,
        }
    }
}

impl Merge for Held {
    fn merge(&mut self, next: &Held) -> bool {
        match (self, next) {
            (Held::To(to, all), Held::To(next, moved)) => {
                *to = *next;
                *all = match (*all, *moved) {
                    (Some(all), Some(moved)) => Some(all.and(moved)),
                    (all, moved) => all.or(moved),
                };
                true
            }
            (Held::By(all), Held::By(next)) => {
                *all = all.and(*next);
                true
            }
            (Held::Swipe(device, on, all), Held::Swipe(of, by, next))
                if (*device, *on) == (*of, *by) =>
            {
                all.merge(next)
            }
            (Held::Gesture(device, what, all), Held::Gesture(of, other, next))
                if (*device, *what) == (*of, *other) =>
            {
                all.merge(next)
            }
            (Held::Pen(device, Some(all)), Held::Pen(of, Some(next))) if device == of => {
                all.merge(next)
            }
            _ => false,
        }
    }

    fn lets_by(&self, next: &Held) -> bool {
        matches!((self.flows(), next.flows()), (Some(one), Some(other)) if one != other)
    }

    fn stands_last(&self) -> bool {
        matches!(self, Held::Gesture(..))
    }
}

impl Merge for Felt {
    fn merge(&mut self, next: &Felt) -> bool {
        let merged = self.held.merge(&next.held);
        if merged {
            self.at = next.at;
        }
        merged
    }

    fn lets_by(&self, next: &Felt) -> bool {
        self.held.lets_by(&next.held)
    }

    fn stands_last(&self) -> bool {
        self.held.stands_last()
    }
}

impl Swiping {
    fn merge(&mut self, next: &Swiping) -> bool {
        let (Swiping::Moves(steps), Swiping::Moves(more)) = (self, next) else {
            return false;
        };
        for step in more {
            steps.push(*step);
            if steps.len() > PASSED_MOST {
                let joined = steps.remove(PASSED_MOST / 2);
                if let Some(next) = steps.get_mut(PASSED_MOST / 2) {
                    next.by.0 = next.by.0.saturating_add(joined.by.0);
                    next.by.1 = next.by.1.saturating_add(joined.by.1);
                }
            }
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::wayland) enum Caught {
    Bach(Bound),
    Wm(Heard),
}

fn struck(code: u32, mods: &ModifiersState, sym: &KeysymHandle<'_>) -> Struck {
    let modifier = sym.raw_syms().iter().any(|one| one.is_modifier_key());
    let mut syms = [None; LAYOUTS];
    let mut layout = 0;
    if let Ok(xkb) = sym.xkb().lock() {
        layout = xkb.active_layout().0;
        for (slot, each) in syms.iter_mut().zip(xkb.layouts()) {
            *slot = xkb
                .raw_syms_for_key_in_layout(sym.raw_code(), each)
                .first()
                .map(|first| first.raw());
        }
    }
    Struck {
        device: KEYBOARD,
        code,
        mods: mods_of(mods),
        layout,
        syms,
        modifier,
    }
}

pub(super) fn mods_of(held: &ModifiersState) -> Mods {
    [
        (held.shift, Mods::SHIFT),
        (held.ctrl, Mods::CTRL),
        (held.alt, Mods::ALT),
        (held.iso_level5_shift, Mods::MOD3),
        (held.logo, Mods::LOGO),
        (held.iso_level3_shift, Mods::MOD5),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(Mods::NONE, |all, (_, one)| all.with(one))
}

impl Server {
    pub(in crate::wayland) fn hold(&mut self, held: Held) {
        let swipes_first = matches!(held, Held::Swipe(..)) && self.wm.waiting.is_empty();
        if self.locked() || swipes_first {
            self.handle(held);
            return;
        }
        let at = self.hands.at;
        match self.wm.waiting.hold(Felt { held, at }) {
            Entry::Now(felt) => self.handle(felt.held),
            Entry::Queued => {}
            Entry::Over(felt) => {
                self.wm_drop(Why::Backlog);
                self.wm.waiting.ended();
                self.wm_drains();
                self.handle(felt.held);
            }
        }
    }

    pub(in crate::wayland) fn releases_before_the_lock(&mut self) {
        for felt in self.wm.waiting.take() {
            let up = matches!(
                felt.held,
                Held::Key(_, _, false) | Held::Button(_, _, false) | Held::Pen(_, None)
            );
            if up {
                self.handle_late(felt);
            }
        }
    }

    pub(in crate::wayland) fn forget_held(&mut self, gone: impl Fn(&Held) -> bool) {
        self.wm.waiting.forget(|felt| gone(&felt.held));
    }

    fn handle_late(&mut self, felt: Felt) {
        let now = std::mem::replace(&mut self.hands.at, felt.at);
        self.handle(felt.held);
        self.hands.at = now;
    }

    fn handle(&mut self, held: Held) {
        match held {
            Held::Key(device, code, down) => self.key_now(device, code, down),
            Held::Button(device, button, down) => self.button_now(device, button, down),
            Held::To(to, moved) => self.pointer_to_now(to, moved),
            Held::By(moved) => self.pointer_by_now(moved),
            Held::Scroll(frame) => self.scroll_now(frame),
            Held::Swipe(device, binding, swiping) => self.swipe_now(device, binding, swiping),
            Held::Gesture(device, what, touched) => self.gesture_now(device, what, touched),
            Held::Pen(device, stroke) => self.pen_now(device, stroke),
        }
    }

    pub(super) fn wm_drains(&mut self) {
        if self.wm.draining {
            return;
        }
        self.wm.draining = true;
        while let Some(felt) = self.wm.waiting.freed() {
            self.handle_late(felt);
        }
        self.wm.draining = false;
    }

    pub(in crate::wayland) fn wm_presses(
        &mut self,
        code: u32,
        mods: &ModifiersState,
        sym: &KeysymHandle<'_>,
    ) -> Heard {
        let locked = self.locked();
        self.wm.bindings.set_locked(locked);
        let now = self.wm_now();
        let mut struck = struck(code, mods, sym);
        if locked {
            let types = Some(sym.modified_sym().raw()).filter(|types| works_while_locked(*types));
            for (slot, layout) in struck.syms.iter_mut().zip(0..) {
                *slot = types.filter(|_| layout == struck.layout);
            }
        }
        self.wm.bindings.press(struck, now)
    }

    pub(in crate::wayland) fn wm_keys_at_the_lock(&mut self, locked: bool) {
        self.wm.bindings.set_locked(locked);
    }

    pub(in crate::wayland) fn wm_releases(&mut self, code: u32) -> Heard {
        self.wm.bindings.release(KEYBOARD, code)
    }

    pub(in crate::wayland) fn wm_heard(&mut self, heard: Heard) {
        if matches!(heard, Heard::App | Heard::Swallowed) {
            return;
        }
        self.wm_tells_earlier();
        self.wm_tells_hands();
        self.wm_tells_swipes();
        let binding = |id: &BindingId| self.wm.keys.get(id).cloned();
        let button = |id: &BindingId| self.wm.buttons.get(id).cloned();
        let sent = match heard {
            Heard::Pressed(id) => binding(&id)
                .map(|key| key.pressed())
                .or_else(|| button(&id).map(|click| click.pressed()))
                .is_some(),
            Heard::Released(id) => binding(&id)
                .map(|key| key.released())
                .or_else(|| button(&id).map(|click| click.released()))
                .is_some(),
            Heard::Repeated(id) => binding(&id).map(|key| key.repeated()).is_some(),
            Heard::AteUnbound => self
                .wm
                .seat
                .as_ref()
                .map(|seat| seat.ate_unbound_key())
                .is_some(),
            Heard::LetGo => self
                .wm
                .seat
                .as_ref()
                .map(|seat| seat.modifiers_let_go())
                .is_some(),
            Heard::App | Heard::Swallowed => false,
        };
        if sent {
            self.wm.waiting.told();
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }

    pub(in crate::wayland) fn wm_modifiers(&mut self) {
        if !self.wm.bindings.watches() {
            return;
        }
        let held = if self.locked() {
            Mods::NONE
        } else {
            mods_of(&self.modifiers())
        };
        self.wm.bindings.modifiers_are(held);
        if self.wm.waiting.wait() == Wait::Free
            && let Some(heard) = self.wm.bindings.let_go_due()
        {
            self.wm_heard(heard);
        }
    }

    pub(super) fn wm_repeats(&mut self) {
        let locked = self.locked();
        self.wm.bindings.set_locked(locked);
        if self.wm.waiting.wait() != Wait::Free || !self.wm.waiting.is_empty() {
            return;
        }
        if let Some(heard) = self.wm.bindings.tick(self.wm_now()) {
            self.wm_heard(heard);
        }
    }

    pub(in crate::wayland) fn wm_repeats_at(&mut self, delay_ms: u32, per_second: u32) {
        self.wm
            .bindings
            .set_rate(u64::from(delay_ms), u64::from(per_second));
    }

    pub(super) fn wm_binds(
        &mut self,
        data_init: &mut DataInit<'_, Server>,
        id: New<BachWmKeyBindingV1>,
        keysym: u32,
        modifiers: u32,
        ours: bool,
    ) {
        self.wm.made = self.wm.made.wrapping_add(1);
        let binding = BindingId(self.wm.made);
        let resource = data_init.init(id, binding);
        if !ours {
            return;
        }
        let Some(mods) = Mods::wire(modifiers) else {
            self.wm_drop(Why::Modifiers);
            return;
        };
        if self.wm.bindings.bind(binding, keysym, mods).is_err() {
            self.wm_drop(Why::Bindings);
            return;
        }
        self.wm.keys.insert(binding, resource);
    }

    pub(super) fn wm_eats(&mut self, eat: bool) {
        let said = self.wm.rounds.wish(Wish::Bindings);
        if said.is_empty() && self.wm.in_control() {
            self.wm.bindings.stage_eat(eat);
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_watches(&mut self, modifiers: u32) {
        let Some(mods) = Mods::wire(modifiers) else {
            self.wm_drop(Why::Modifiers);
            return;
        };
        let said = self.wm.rounds.wish(Wish::Bindings);
        if said.is_empty() && self.wm.in_control() {
            self.wm.bindings.stage_watch(mods);
        }
        self.wm_hears(said);
    }

    pub(super) fn wm_changes(&mut self, binding: BindingId, change: BindingChange) {
        let said = self.wm.rounds.wish(Wish::Bindings);
        if said.is_empty() && self.wm.in_control() {
            let _ = self.wm.bindings.stage(binding, change);
        }
        self.wm_hears(said);
    }
}

impl Dispatch<BachWmKeyBindingV1, BindingId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmKeyBindingV1,
        request: bach_wm_key_binding_v1::Request,
        data: &BindingId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if state.wm.keys.get(data) != Some(resource) {
            return;
        }
        let change = match request {
            bach_wm_key_binding_v1::Request::Enable => BindingChange::Enabled(true),
            bach_wm_key_binding_v1::Request::Disable => BindingChange::Enabled(false),
            bach_wm_key_binding_v1::Request::PinLayout { layout } => {
                BindingChange::Layout(Some(layout))
            }
            bach_wm_key_binding_v1::Request::UnpinLayout => BindingChange::Layout(None),
            bach_wm_key_binding_v1::Request::Repeat => BindingChange::Repeat(true),
            bach_wm_key_binding_v1::Request::NoRepeat => BindingChange::Repeat(false),
            bach_wm_key_binding_v1::Request::WorkWhileLocked => {
                let bound = state.wm.bindings.binding(*data);
                let may = bound.is_some_and(|binding| match binding.trigger {
                    Trigger::Key(keysym) => works_while_locked(keysym),
                    Trigger::Button(_) => false,
                });
                BindingChange::WhileLocked(may)
            }
            bach_wm_key_binding_v1::Request::RestWhileLocked => BindingChange::WhileLocked(false),
            _ => return,
        };
        state.wm_changes(*data, change);
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &BachWmKeyBindingV1,
        data: &BindingId,
    ) {
        if state.wm.keys.get(data) == Some(resource) {
            state.wm.keys.remove(data);
            state.wm.bindings.unbind(*data);
        }
    }
}

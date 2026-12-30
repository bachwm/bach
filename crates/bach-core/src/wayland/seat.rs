use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use bach_config::{Keyboard, Tablet};
use bach_model::{DEVICES, DeviceId, Heard, Input, PlaceId, PopupId, Position, Time, UNIT};
use smithay::backend::input::{
    Axis, AxisRelativeDirection, AxisSource, ButtonState, InputBackend, InputTime, KeyState,
    PointerAxisEvent,
};
use smithay::input::keyboard::{
    FilterResult, KeyboardHandle, KeyboardSource, Keycode, Keysym, KeysymHandle, ModifiersState,
    XkbConfig, xkb,
};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorImageStatus, MotionEvent, PointerHandle,
};
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::backend::{ClientId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, DisplayHandle, GlobalDispatch, New, Resource,
};
use smithay::utils::{Logical, SERIAL_COUNTER, Serial};
use smithay::wayland::GlobalDispatch2;
use smithay::wayland::compositor::{
    SUBSURFACE_ROLE, SubsurfaceCachedState, SurfaceData, TraversalAction, with_states,
    with_surface_tree_upward,
};
use smithay::wayland::pointer_constraints::PointerConstraintsHandler;
use smithay::wayland::seat::SeatGlobalData;

use super::Server;
use super::bound::{Bound, bound};
use super::gestures::Gesture;
use super::gripped::Grip;
use super::held::Kind;
use super::kept::Moved;
use super::layouts::Layouts;
use super::pens::{Board, DrawsOn, Pen};
use super::regions::hears;
use super::wishes::Wish;
use super::wm::{Caught, Held};

pub const SEAT: &str = "seat0";
pub const REPEAT_DELAY_MS: u32 = 600;
pub const REPEAT_RATE: u32 = 25;
pub const NESTED: DeviceId = DeviceId(0);
pub const KEYS: usize = 128;
const NOTCH: f64 = 15.0;
const HEARD: usize = 16;
pub(super) const LOCK_BUTTONS: usize = 64;

type At = smithay::utils::Point<i32, Logical>;
pub(super) type Spot = smithay::utils::Point<f64, Logical>;

#[derive(Clone, Copy)]
pub(super) struct Pointed {
    desktop: Option<(f64, f64, i32, i32)>,
    to: (f64, f64),
}

#[derive(Clone, Copy)]
enum Hears {
    Keys,
    Buttons,
}

pub(super) struct Hands {
    state: SeatState<Server>,
    pub(super) seat: Seat<Server>,
    pub(super) keyboard: Option<KeyboardHandle<Server>>,
    pub(super) layouts: Layouts,
    pub(super) pointer: PointerHandle<Server>,
    keyed: Keyboard,
    pub(super) input: Input,
    pub(super) aimed: Option<(WlSurface, Spot)>,
    pub(super) kept: Option<WlSurface>,
    pub(super) wishes: HashMap<ObjectId, Wish>,
    pub(super) unframed: bool,
    pub(super) pointed: BTreeMap<DeviceId, Pointed>,
    pub(super) spot: Spot,
    pub(super) keys: BTreeMap<DeviceId, BTreeSet<u32>>,
    heard: VecDeque<(Serial, ClientId, Time)>,
    down: BTreeMap<u32, (Serial, WlSurface)>,
    bound: BTreeSet<u32>,
    lock_buttons: BTreeSet<(DeviceId, u32)>,
    pub(super) grip: Grip,
    pub(super) touching: Option<(DeviceId, Gesture)>,
    pub(super) tablet: Tablet,
    pub(super) tablet_buttons: BTreeMap<(DeviceId, u32), Vec<u32>>,
    pub(super) tablets: BTreeMap<DeviceId, Board>,
    pub(super) draws_on: Option<DrawsOn>,
    pub(super) pen: Option<Pen>,
    pub(super) at: Option<InputTime>,
}

impl Hands {
    pub(super) fn new(handle: &DisplayHandle) -> (Hands, Option<String>) {
        let mut state = SeatState::new();
        let mut seat = state.new_wl_seat(handle, SEAT);
        let pointer = seat.add_pointer();
        let delay = wide(REPEAT_DELAY_MS);
        let rate = wide(REPEAT_RATE);
        let keyboard = xkb_usable()
            .then(|| seat.add_keyboard(XkbConfig::default(), delay, rate).ok())
            .flatten();
        let said = keyboard
            .is_none()
            .then(|| String::from("cannot build a keymap: apps get no keyboard"));
        let hands = Hands {
            state,
            seat,
            keyboard,
            layouts: Layouts::default(),
            pointer,
            keyed: Keyboard::default(),
            input: Input::new(),
            aimed: None,
            kept: None,
            wishes: HashMap::new(),
            unframed: false,
            pointed: BTreeMap::new(),
            heard: VecDeque::new(),
            down: BTreeMap::new(),
            bound: BTreeSet::new(),
            lock_buttons: BTreeSet::new(),
            at: None,
            spot: Spot::default(),
            keys: BTreeMap::new(),
            grip: Grip::default(),
            touching: None,
            tablet: Tablet::default(),
            tablet_buttons: BTreeMap::new(),
            tablets: BTreeMap::new(),
            draws_on: None,
            pen: None,
        };
        (hands, said)
    }

    #[cfg(test)]
    pub(super) fn input(&self) -> &Input {
        &self.input
    }

    #[cfg(test)]
    pub(super) fn presses_heard(&self) -> usize {
        self.heard.len()
    }
}

impl Server {
    pub fn keyboard(&mut self, block: Option<&Keyboard>) {
        let none = Keyboard::default();
        let block = block.unwrap_or(&none);
        if *block == self.hands.keyed && self.hands.keyboard.is_some() {
            return;
        }
        self.hands.keyed = block.clone();
        self.hands.grip.forget_the_board();
        self.hands.layouts.are_new();
        self.wm_repeats_at(
            block.repeat_delay_ms.unwrap_or(REPEAT_DELAY_MS),
            block.repeat_rate.unwrap_or(REPEAT_RATE),
        );
        let name = |name: &Option<String>| name.clone().unwrap_or_default();
        let (model, layout, variant) = (
            name(&block.model),
            name(&block.layout),
            name(&block.variant),
        );
        let wanted = XkbConfig {
            rules: "",
            model: &model,
            layout: &layout,
            variant: &variant,
            options: block.options.clone(),
        };
        let delay = wide(block.repeat_delay_ms.unwrap_or(REPEAT_DELAY_MS));
        let rate = wide(block.repeat_rate.unwrap_or(REPEAT_RATE));
        let named = [&block.model, &block.layout, &block.variant, &block.options]
            .iter()
            .any(|name| name.is_some());
        let Some(keyboard) = self.hands.keyboard.clone() else {
            if !xkb_usable() {
                self.tell(String::from("cannot build a keymap: apps get no keyboard"));
                return;
            }
            let built = self.hands.seat.add_keyboard(wanted, delay, rate).ok();
            self.hands
                .layouts
                .are_those_of(built.is_some().then_some(block));
            self.hands.keyboard = match built {
                Some(keyboard) => Some(keyboard),
                None if named => {
                    let default = self
                        .hands
                        .seat
                        .add_keyboard(XkbConfig::default(), delay, rate)
                        .ok();
                    if default.is_some() {
                        self.tell(refused(block));
                    }
                    default
                }
                None => None,
            };
            if self.hands.keyboard.is_none() {
                self.tell(String::from("cannot build a keymap: apps get no keyboard"));
            }
            return;
        };
        if keyboard.set_xkb_config(self, wanted).is_ok() {
            self.hands.layouts.are_those_of(Some(block));
        } else {
            self.tell(refused(block));
            if named && keyboard.set_xkb_config(self, XkbConfig::default()).is_ok() {
                self.hands.layouts.are_those_of(None);
            } else if named {
                self.tell(String::from(
                    "cannot build the default keymap either: apps keep the keymap they have",
                ));
            }
        }
        keyboard.change_repeat_info(rate, delay);
    }

    pub fn key(&mut self, code: u32, down: bool) {
        self.key_from(NESTED, code, down);
    }

    pub fn key_from(&mut self, device: DeviceId, code: u32, down: bool) {
        self.wm_used();
        if !self.gripped(device, code, down) {
            self.hold(Held::Key(device, code, down));
        }
    }

    pub(super) fn keymap(&mut self) -> Option<String> {
        let keyboard = self.hands.keyboard.clone()?;
        keyboard.with_xkb_state(self, |context| {
            let xkb = context.xkb().lock().ok()?;
            Some(xkb.keymap_as_string())
        })
    }

    pub(super) fn key_now(&mut self, device: DeviceId, code: u32, down: bool) {
        self.aim();
        let Some(keyboard) = self.hands.keyboard.clone() else {
            return;
        };
        if down && self.hands.keys.is_empty() {
            self.layout_before_the_keys();
        }
        let known = self.hands.keys.len();
        let held = match self.hands.keys.get_mut(&device) {
            Some(held) => held,
            None if down && known < DEVICES => self.hands.keys.entry(device).or_default(),
            None => return,
        };
        let heard = if down {
            held.len() < KEYS && held.insert(code)
        } else {
            held.remove(&code)
        };
        if held.is_empty() {
            self.hands.keys.remove(&device);
        }
        if heard {
            self.press(&keyboard, device, code, down);
        }
    }

    pub fn unfocused(&mut self) {
        self.hands.grip.let_go();
        self.keys_up();
        self.hands.pointed.remove(&NESTED);
    }

    pub fn keys_up(&mut self) {
        self.hands.tablet_buttons.clear();
        self.forget_held(|held| matches!(held, Held::Key(..)));
        let held = std::mem::take(&mut self.hands.keys);
        let Some(keyboard) = self.hands.keyboard.clone() else {
            self.hands.bound.clear();
            return;
        };
        for (device, codes) in held {
            for code in codes {
                self.press(&keyboard, device, code, false);
            }
        }
        self.hands.bound.clear();
    }

    pub(crate) fn no_key_is_down(&self) -> bool {
        self.hands.keys.is_empty() && !self.hands.grip.holds_a_key()
    }

    pub fn hands_away(&mut self) {
        self.hands.grip.let_go();
        self.wm_swipe_ends();
        self.gesture_ends(true);
        self.forget_held(|_| true);
        self.hands.pointed.clear();
        self.keys_up();
        self.wm_buttons_go(None);
        self.aim();
        let released = self.hands.input.paused(&self.shell.windows);
        self.lets_go(released);
        self.lock_buttons_go(None);
        self.tablets_go(None);
        self.aim();
    }

    fn press(
        &mut self,
        keyboard: &KeyboardHandle<Server>,
        device: DeviceId,
        code: u32,
        down: bool,
    ) {
        let state = if down {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        let serial = SERIAL_COUNTER.next_serial();
        let focus = keyboard.current_focus().filter(|_| down);
        let unheard = self.locked() && focus.is_none();
        let key = Keycode::new(code.saturating_add(8));
        let taken = keyboard.input_intercept(
            KeyboardSource::Auxiliary(device.0),
            self,
            key,
            state,
            |server, mods, sym| {
                if down && unheard && server.hands.bound.len() < KEYS {
                    let heard = server.heard_in_the_dark(code, mods, &sym);
                    if heard.is_none() {
                        server.hands.bound.insert(code);
                    }
                    return FilterResult::Intercept(heard.map(Caught::Wm));
                }
                let filtered = server.filtered(code, down, mods, &sym);
                if matches!(filtered, FilterResult::Forward) {
                    if focus.is_some() {
                        server.lock_typed();
                    }
                    server.heard_by(serial, focus, Hears::Keys);
                }
                filtered
            },
        );
        match taken {
            Some((FilterResult::Forward, changes)) => {
                let at = self.input_time();
                keyboard.input_forward(self, key, state, serial, at, changes);
            }
            Some((FilterResult::Intercept(caught), changes)) => {
                if changes {
                    keyboard.advertise_modifier_state(self);
                }
                match caught {
                    Some(Caught::Bach(bound)) => self.carry(bound),
                    Some(Caught::Wm(heard)) => self.wm_heard(heard),
                    None => {}
                }
            }
            None => {}
        }
        self.layout_after_a_key(down);
        self.wm_modifiers();
    }

    fn heard_in_the_dark(
        &mut self,
        code: u32,
        mods: &ModifiersState,
        sym: &KeysymHandle<'_>,
    ) -> Option<Heard> {
        if !self.wm.in_control() {
            return None;
        }
        let heard = self.wm_presses(code, mods, sym);
        if heard == Heard::App {
            self.wm_releases(code);
            return None;
        }
        Some(heard)
    }

    fn filtered(
        &mut self,
        code: u32,
        down: bool,
        mods: &ModifiersState,
        sym: &KeysymHandle<'_>,
    ) -> FilterResult<Option<Caught>> {
        if !down {
            if self.hands.bound.remove(&code) {
                return FilterResult::Intercept(None);
            }
            return match self.wm_releases(code) {
                Heard::App => FilterResult::Forward,
                heard => FilterResult::Intercept(Some(Caught::Wm(heard))),
            };
        }
        if self.hands.input.is_carrying()
            && sym.modified_sym() == Keysym::Escape
            && self.hands.bound.len() < KEYS
        {
            self.hands.bound.insert(code);
            return FilterResult::Intercept(Some(Caught::Bach(Bound::PutBack)));
        }
        if self.wm.in_control() {
            return match self.wm_presses(code, mods, sym) {
                Heard::App => FilterResult::Forward,
                heard => FilterResult::Intercept(Some(Caught::Wm(heard))),
            };
        }
        if self.locked() {
            return FilterResult::Forward;
        }
        match bound(mods, sym.raw_latin_sym_or_raw_current_sym(), code, || {
            q_anywhere(sym)
        }) {
            Some(bound) if self.hands.bound.len() < KEYS => {
                self.hands.bound.insert(code);
                FilterResult::Intercept(Some(Caught::Bach(bound)))
            }
            _ => FilterResult::Forward,
        }
    }

    pub(super) fn carry(&mut self, bound: Bound) {
        self.aim();
        let typing = self.hands.input.typing(&self.shell.windows);
        match (bound, typing) {
            (Bound::Emergency, _) if self.locked() => self.lock_emergency(),
            (Bound::Emergency, _) => self.wm_lives(super::wm::Life::EmergencyKey),
            (Bound::Restart, _) => self.wm_lives(super::wm::Life::RestartKey),
            (Bound::Lock, _) => self.lock_key_pressed(),
            (Bound::PutBack, _) => self.carries_no_more(),
            (Bound::Next, _) => self.brings_up_next(),
            (Bound::Close, Some(window)) => self.asks_to_close(window),
            (Bound::Onward, Some(window)) => self.sends_onward(window),
            (_, None) => {}
        }
        self.aim();
        self.tell_where();
    }

    pub fn felt_at(&mut self, at: InputTime, then: impl FnOnce(&mut Server)) {
        let before = self.hands.at.replace(at);
        then(self);
        self.hands.at = before;
    }

    pub(super) fn input_time(&self) -> InputTime {
        self.hands.at.unwrap_or_else(InputTime::now)
    }

    pub fn pointer_to(&mut self, x: f64, y: f64) {
        self.pointer_to_from(NESTED, (x, y), InputTime::now());
    }

    pub fn pointer_to_from(&mut self, device: DeviceId, to: (f64, f64), at: InputTime) {
        self.wm_used();
        let pointed = Pointed {
            desktop: self.desktop(),
            to,
        };
        let known = &mut self.hands.pointed;
        let was = if known.len() < DEVICES || known.contains_key(&device) {
            known.insert(device, pointed)
        } else {
            None
        };
        let moved = was
            .filter(|was| was.desktop == pointed.desktop)
            .map(|was| (to.0 - was.to.0, to.1 - was.to.1))
            .map(|by| Moved { by, raw: by, at });
        self.hold(Held::To(to, moved));
    }

    pub(super) fn pointer_to_now(&mut self, (x, y): (f64, f64), moved: Option<Moved>) {
        if !self.heard_beside_the_pen(None) {
            return;
        }
        self.aim();
        if let Some(moved) = moved {
            self.tells_movement(moved);
        }
        self.goes_by_hand(Position {
            x: fixed(x),
            y: fixed(y),
        });
    }

    fn goes_by_hand(&mut self, target: Position) {
        let before = self.pointer_at();
        self.pointer_goes(target);
        self.wm.by_hand = self.pointer_at() != before;
        self.aim();
        self.wm.by_hand = false;
        self.ends_the_frame();
    }

    pub fn desktop(&self) -> Option<(f64, f64, i32, i32)> {
        let lit = self.shell.windows.lit();
        let left = lit.iter().map(|spot| i64::from(spot.at.x)).min()?;
        let top = lit.iter().map(|spot| i64::from(spot.at.y)).min()?;
        let right = lit
            .iter()
            .map(|spot| i64::from(spot.at.x) + i64::from(spot.size.width))
            .max()?;
        let bottom = lit
            .iter()
            .map(|spot| i64::from(spot.at.y) + i64::from(spot.size.height))
            .max()?;
        let width = i32::try_from(right - left).ok()?;
        let height = i32::try_from(bottom - top).ok()?;
        Some((left as f64, top as f64, width, height))
    }

    pub fn pointer_by(&mut self, moved: Moved) {
        self.wm_used();
        self.hold(Held::By(moved));
    }

    pub(super) fn pointer_by_now(&mut self, moved: Moved) {
        if !self.heard_beside_the_pen(None) {
            return;
        }
        self.aim();
        self.tells_movement(moved);
        let from = self.hands.input.pointer();
        self.goes_by_hand(Position {
            x: from.x.saturating_add(fixed(moved.by.0)),
            y: from.y.saturating_add(fixed(moved.by.1)),
        });
    }

    pub fn button(&mut self, device: DeviceId, button: u32, down: bool) {
        self.wm_used();
        self.hold(Held::Button(device, button, down));
    }

    pub(super) fn button_now(&mut self, device: DeviceId, button: u32, down: bool) {
        if down && !self.heard_beside_the_pen(Some(device)) {
            return;
        }
        self.aim();
        if down {
            self.wm_pointer_clicked();
        }
        if self.locked() {
            self.lock_button(device, button, down);
            self.aim();
            return;
        }
        if !(down && self.hands.input.is_carrying())
            && let Some(heard) = self.wm_clicks(device, button, down)
        {
            self.wm_heard(heard);
            self.aim();
            return;
        }
        if !down {
            let released = self
                .hands
                .input
                .released(device, button, &self.shell.windows);
            self.lets_go(released);
            self.aim();
            return;
        }
        let menu = !self.hands.input.menus().is_empty();
        let Some(press) = self
            .hands
            .input
            .pressed(device, button, &self.shell.windows)
        else {
            return;
        };
        let on = press.to.map(|under| under.part);
        let hands = &self.hands.input;
        if !hands.is_away() && !hands.is_carrying() && !(menu && on.is_none()) {
            self.shell.windows.clicked(on);
        }
        if let Some(window) = press.raise {
            self.shell.windows.raise(window);
        }
        self.aim();
        if press.to.is_some() {
            self.pass(button, ButtonState::Pressed);
            self.let_menus_lead();
            self.wm_interacted();
            if self.pen_presses() {
                self.wm_swipe_ends();
            }
        }
        self.aim();
    }

    pub(super) fn pointer_over(&self) -> Option<bach_model::WindowId> {
        if self.locked() {
            return None;
        }
        self.hands.input.over(&self.shell.windows)
    }

    pub(super) fn pointer_beneath(&self) -> Option<bach_model::WindowId> {
        if self.locked() {
            return None;
        }
        self.hands.input.beneath(&self.shell.windows)
    }

    pub(crate) fn pointer_on(&self) -> Option<PlaceId> {
        self.hands.input.on()
    }

    pub(crate) fn pointer_at(&self) -> Position {
        self.hands.input.pointer()
    }

    pub(super) fn buttons_held(&self) -> bool {
        self.hands.input.held() > 0
    }

    pub(super) fn modifiers(&self) -> ModifiersState {
        self.hands
            .keyboard
            .as_ref()
            .map(|keyboard| keyboard.modifier_state())
            .unwrap_or_default()
    }

    pub(super) fn pointer_away(&mut self, away: bool) {
        self.aim();
        let released = self.hands.input.away(away, &self.shell.windows);
        self.lets_go(released);
        self.aim();
    }

    pub(super) fn keyboard_focus(&self) -> Option<WlSurface> {
        self.hands.keyboard.as_ref()?.current_focus()
    }

    pub(super) fn latest_press_of(&self, client: &ClientId) -> Option<(Serial, Time)> {
        self.hands
            .heard
            .iter()
            .rev()
            .find(|(_, by, _)| by == client)
            .map(|(serial, _, at)| (*serial, *at))
    }

    pub(super) fn presses_forgotten(&mut self) {
        self.hands.heard.clear();
    }

    pub(super) fn holds(&self, serial: Serial, surface: &WlSurface) -> bool {
        let mut down = self.hands.down.values();
        down.any(|(pressed, on)| *pressed == serial && on == surface)
    }

    pub(super) fn pressed_for(&self, serial: Serial, client: &Client) -> bool {
        let id = client.id();
        self.hands
            .heard
            .iter()
            .any(|(heard, by, _)| *heard == serial && *by == id)
    }

    fn lock_button(&mut self, device: DeviceId, button: u32, down: bool) {
        let held = |hands: &Hands| hands.lock_buttons.iter().any(|(_, code)| *code == button);
        if down {
            if self.hands.lock_buttons.len() >= LOCK_BUTTONS {
                return;
            }
            let first = !held(&self.hands);
            if self.hands.lock_buttons.insert((device, button)) && first {
                self.pass(button, ButtonState::Pressed);
            }
        } else if self.hands.lock_buttons.remove(&(device, button)) && !held(&self.hands) {
            self.pass(button, ButtonState::Released);
        }
    }

    pub(super) fn lock_buttons_go(&mut self, device: Option<DeviceId>) {
        let before: BTreeSet<u32> = self
            .hands
            .lock_buttons
            .iter()
            .map(|(_, code)| *code)
            .collect();
        self.hands
            .lock_buttons
            .retain(|(holder, _)| device.is_some_and(|device| device != *holder));
        let after: BTreeSet<u32> = self
            .hands
            .lock_buttons
            .iter()
            .map(|(_, code)| *code)
            .collect();
        for button in before.difference(&after) {
            self.pass(*button, ButtonState::Released);
        }
    }

    pub(super) fn hands_off_the_desktop(&mut self) {
        self.aim();
        let released = self.hands.input.paused(&self.shell.windows);
        self.lets_go(released);
        self.lock_buttons_go(None);
        self.lets_go_of_the_pointer();
    }

    fn let_menus_lead(&mut self) {
        let pointer = self.hands.pointer.clone();
        let hands = &self.hands.input;
        if !hands.menus().is_empty() && !hands.is_carrying() && pointer.is_grabbed() {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        }
    }

    pub fn scroll(&mut self, frame: AxisFrame) {
        self.wm_used();
        self.hold(Held::Scroll(frame));
    }

    pub(super) fn scroll_now(&mut self, frame: AxisFrame) {
        let heard = self.heard_beside_the_pen(None);
        self.aim();
        if !heard || self.hands.aimed.is_none() {
            return;
        }
        let pointer = self.hands.pointer.clone();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    pub fn device_gone(&mut self, device: DeviceId) {
        self.hands.grip.gone(device);
        let buttons = &mut self.hands.tablet_buttons;
        buttons.retain(|(held, _), _| *held != device);
        self.forget_held(|held| held.device() == Some(device));
        self.hands.pointed.remove(&device);
        self.aim();
        if let (Some(codes), Some(keyboard)) =
            (self.hands.keys.remove(&device), self.hands.keyboard.clone())
        {
            for code in codes {
                self.press(&keyboard, device, code, false);
            }
        }
        self.wm_buttons_go(Some(device));
        self.wm_swipe_gone(device);
        self.gesture_gone(device);
        let released = self.hands.input.gone(device, &self.shell.windows);
        self.lets_go(released);
        self.lock_buttons_go(Some(device));
        self.tablets_go(Some(device));
        self.aim();
    }

    pub(super) fn follow_windows(&mut self) {
        self.panels_listen();
        let before: BTreeSet<u32> = self.hands.input.pressing().clone();
        self.follow_screens();
        let lost: Vec<u32> = before
            .difference(self.hands.input.pressing())
            .copied()
            .collect();
        for button in lost {
            self.pass(button, ButtonState::Released);
        }
    }

    pub(super) fn active(&self, id: bach_model::WindowId) -> bool {
        !self.locked() && self.shell.windows.active() == Some(id)
    }

    pub(super) fn aim(&mut self) {
        self.lock_follows();
        self.follow_windows();
        let pressed_gone = self
            .hands
            .aimed
            .as_ref()
            .is_some_and(|(surface, _)| !surface.is_alive());
        let hands = &self.hands.input;
        if pressed_gone && !hands.is_carrying() && !hands.pressing().is_empty() {
            let released = self.hands.input.paused(&self.shell.windows);
            self.lets_go(released);
        }
        self.keeping_ends();
        self.point();
        self.give_keyboard();
        let dismissed = self.hands.input.dismissed();
        if !dismissed.is_empty() {
            self.menus_end(&dismissed);
            self.follow_windows();
            self.point();
            self.give_keyboard();
        }
        self.keeping_starts();
        self.rooms_follow();
        self.panels_follow();
        self.wm_points();
    }

    pub(super) fn menu(
        &mut self,
        popup: PopupId,
        client: Option<ClientId>,
        serial: Serial,
    ) -> bool {
        let given = client.is_some_and(|client| {
            self.hands
                .heard
                .iter()
                .any(|(heard, by, _)| *heard == serial && *by == client)
        });
        if !given {
            return false;
        }
        self.follow_windows();
        if !self.hands.input.menu(popup, &self.shell.windows) {
            return false;
        }
        self.let_menus_lead();
        self.aim();
        true
    }

    fn heard_by(&mut self, serial: Serial, surface: Option<WlSurface>, hears: Hears) -> bool {
        let Some(client) = surface.and_then(|surface| surface.client()) else {
            return false;
        };
        let listens = match hears {
            Hears::Keys => self
                .hands
                .keyboard
                .as_ref()
                .is_some_and(|keyboard| keyboard.client_keyboards(&client).next().is_some()),
            Hears::Buttons => {
                self.pen_on().is_some()
                    || self.hands.pointer.client_pointers(&client).next().is_some()
            }
        };
        if !listens {
            return false;
        }
        if self.hands.heard.len() >= HEARD {
            self.hands.heard.pop_front();
        }
        let now = self.wm_now();
        self.hands.heard.push_back((serial, client.id(), now));
        true
    }

    pub(super) fn pointer_spot(&self) -> Spot {
        let position = self.hands.input.pointer();
        Spot::from((loose(position.x), loose(position.y)))
    }

    fn point(&mut self) {
        if self.hands.input.stands_still() {
            return;
        }
        let location = self.pointer_spot();
        let surfaces = self.surfaces(location);
        let target = self.hit(&surfaces, location);
        let pointer = self.hands.pointer.clone();
        let moved = self.pen_news() || location != self.hands.spot;
        if self.hands.input.is_carrying() {
            if moved || target != self.hands.aimed {
                self.hands.spot = location;
                self.hands.aimed.clone_from(&target);
                self.motion(None, location);
                self.carried_to(target, location);
            }
            return;
        }
        if pointer.is_grabbed() || self.pen_presses() {
            let held = self.hands.aimed.as_ref().and_then(|(held, _)| {
                surfaces
                    .iter()
                    .find(|(surface, _)| surface == held)
                    .cloned()
            });
            let changed = held.is_some() && held != self.hands.aimed;
            if !moved && !changed {
                return;
            }
            if held.is_some() {
                self.hands.aimed.clone_from(&held);
            }
            self.hands.spot = location;
            self.motion(held.or(target), location);
            return;
        }
        let focus = self.pen_on().cloned().or_else(|| pointer.current_focus());
        let wanted = target.as_ref().map(|(surface, _)| surface);
        let send =
            wanted != focus.as_ref() || target != self.hands.aimed || (target.is_some() && moved);
        if !send {
            return;
        }
        self.hands.spot = location;
        self.hands.aimed.clone_from(&target);
        self.motion(target, location);
    }

    pub(super) fn motion(&mut self, target: Option<(WlSurface, Spot)>, location: Spot) {
        let target = self.pen_over(target, location);
        let pointer = self.hands.pointer.clone();
        let event = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time: self.input_time(),
        };
        pointer.motion(self, target, &event);
        self.hands.unframed = true;
        self.ends_the_frame();
    }

    pub(super) fn may_set_cursor(&self, client: &Client, serial: u32) -> bool {
        let Some(pointer) = self.hands.seat.get_pointer() else {
            return false;
        };
        let its = |surface: &WlSurface| {
            let focused = surface.client();
            focused.is_some_and(|focused| focused.id() == client.id())
        };
        self.pen_on().is_some_and(its)
            || pointer.last_enter() == Some(Serial::from(serial))
                && pointer.current_focus().as_ref().is_some_and(its)
    }

    pub(super) fn surfaces(&self, location: Spot) -> Vec<(WlSurface, Spot)> {
        let found = if self.locked() {
            self.lock_under((location.x, location.y)).map(|(root, at)| {
                let corner = Spot::from((f64::from(at.x), f64::from(at.y)));
                (root, corner)
            })
        } else {
            self.window_under(location)
        };
        found.map_or_else(Vec::new, |(root, origin)| self.surfaces_of(&root, origin))
    }

    pub(super) fn surfaces_of(&self, root: &WlSurface, origin: Spot) -> Vec<(WlSurface, Spot)> {
        let mut found: Vec<(WlSurface, Spot)> = Vec::new();
        let shown = &self.shown;
        with_surface_tree_upward(
            root,
            At::default(),
            |surface, states, offset| match shown.on(&surface.id()) {
                Some(_) => TraversalAction::DoChildren(*offset + placed(states)),
                None => TraversalAction::SkipChildren,
            },
            |surface, states, offset| {
                if shown.on(&surface.id()).is_some() {
                    let corner = origin + (*offset + placed(states)).to_f64();
                    found.push((surface.clone(), corner));
                }
            },
            |_, _, _| true,
        );
        found
    }

    fn window_under(&self, location: Spot) -> Option<(WlSurface, Spot)> {
        let under = self.hands.input.under()?;
        let (root, frame) = self.root(under.part)?;
        let inside = Spot::from((loose(under.at.x), loose(under.at.y)));
        Some((root, location - inside - frame.loc.to_f64()))
    }

    pub(super) fn hit(
        &self,
        surfaces: &[(WlSurface, Spot)],
        location: Spot,
    ) -> Option<(WlSurface, Spot)> {
        surfaces.iter().rev().find_map(|(surface, corner)| {
            let whole = self.whole(surface)?;
            let local = location - *corner;
            let within = local.x >= 0.0
                && local.y >= 0.0
                && local.x < f64::from(whole.size.w)
                && local.y < f64::from(whole.size.h);
            let hears = within && with_states(surface, |states| hears(states, local));
            hears.then(|| (surface.clone(), *corner))
        })
    }

    fn give_keyboard(&mut self) {
        let Some(keyboard) = self.hands.keyboard.clone() else {
            return;
        };
        let target = if self.locked() {
            let at = self.hands.input.pointer();
            self.lock_keyed((loose(at.x), loose(at.y)))
        } else {
            self.hands
                .input
                .keyed()
                .and_then(|part| self.root(part))
                .map(|(surface, _)| surface)
        };
        if keyboard.current_focus() != target {
            keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
    }

    pub(super) fn pass(&mut self, button: u32, state: ButtonState) {
        let pointer = self.hands.pointer.clone();
        let event = ButtonEvent {
            serial: SERIAL_COUNTER.next_serial(),
            time: self.input_time(),
            button,
            state,
        };
        if state == ButtonState::Pressed {
            let focus = self.pen_on().cloned().or_else(|| pointer.current_focus());
            if self.heard_by(event.serial, focus.clone(), Hears::Buttons)
                && let Some(surface) = focus
            {
                self.hands.down.insert(button, (event.serial, surface));
            }
        } else {
            self.hands.down.remove(&button);
        }
        if !self.pen_passes(button, state, event.serial) {
            pointer.button(self, &event);
            pointer.frame(self);
        }
    }

    pub(super) fn pressed_surface(&self) -> Option<WlSurface> {
        self.hands
            .pointer
            .grab_start_data()?
            .focus
            .map(|(surface, _)| surface)
    }

    pub(super) fn lets_go_of_the_pointer(&mut self) {
        let pointer = self.hands.pointer.clone();
        if pointer.is_grabbed() {
            pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), InputTime::now());
        }
    }

    pub(super) fn tell(&mut self, line: String) {
        if self.said.len() < super::SAID {
            self.said.push(line);
        }
    }
}

fn q_anywhere(sym: &KeysymHandle<'_>) -> bool {
    let Ok(keymap) = sym.xkb().lock() else {
        return true;
    };
    keymap.layouts().any(|layout| {
        (8..=255).any(|code| {
            keymap
                .raw_syms_for_key_in_layout(Keycode::new(code), layout)
                .iter()
                .any(|sym| *sym == xkb::Keysym::q || *sym == xkb::Keysym::Q)
        })
    })
}

impl SeatHandler for Server {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Server> {
        &mut self.hands.state
    }

    fn cursor_image(&mut self, _seat: &Seat<Server>, image: CursorImageStatus) {
        self.cursor.told(image);
    }

    fn focus_changed(&mut self, seat: &Seat<Server>, focused: Option<&WlSurface>) {
        self.clip_focus(seat, focused.filter(|_| !self.locked()));
    }
}

impl PointerConstraintsHandler for Server {}

impl GlobalDispatch<WlSeat, SeatGlobalData<Server>> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<WlSeat>,
        data: &SeatGlobalData<Server>,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<WlSeat, Server>::bind(data, state, dhandle, client, resource, data_init);
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, data: &SeatGlobalData<Server>) -> bool {
        GlobalDispatch2::<WlSeat, Server>::can_view(data, &client)
    }
}

fn refused(block: &Keyboard) -> String {
    let names = [
        ("layout", &block.layout),
        ("variant", &block.variant),
        ("options", &block.options),
        ("model", &block.model),
    ];
    let given: Vec<String> = names
        .iter()
        .filter_map(|(what, name)| name.as_ref().map(|name| format!("{what} \"{name}\"")))
        .collect();
    format!(
        "XKB refused the keyboard block ({}): apps get the default keymap",
        given.join(", ")
    )
}

pub fn scrolled<B: InputBackend>(event: &impl PointerAxisEvent<B>) -> AxisFrame {
    folded(AxisFrame::new(event.time()), event.source(), |axis| {
        (
            event.amount(axis),
            event.amount_v120(axis),
            event.relative_direction(axis),
        )
    })
}

pub(super) fn folded(
    frame: AxisFrame,
    source: AxisSource,
    of: impl Fn(Axis) -> (Option<f64>, Option<f64>, AxisRelativeDirection),
) -> AxisFrame {
    let ends = matches!(source, AxisSource::Finger | AxisSource::Continuous);
    [Axis::Horizontal, Axis::Vertical]
        .into_iter()
        .fold(frame.source(source), |frame, axis| {
            let (amount, steps, direction) = of(axis);
            turned(
                frame.relative_direction(axis, direction),
                axis,
                amount,
                steps,
                ends,
            )
        })
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn turned(
    frame: AxisFrame,
    axis: Axis,
    amount: Option<f64>,
    steps: Option<f64>,
    ends: bool,
) -> AxisFrame {
    let amount = amount.or_else(|| steps.map(|steps| steps / 120.0 * NOTCH));
    let frame = match amount {
        Some(amount) if ends && amount == 0.0 => frame.stop(axis),
        Some(amount) => frame.value(axis, amount),
        None => frame,
    };
    match steps {
        Some(steps) => frame.v120(axis, steps as i32),
        None => frame,
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static UNKEYED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn xkb_usable() -> bool {
    #[cfg(test)]
    if UNKEYED.with(std::cell::Cell::get) {
        return false;
    }
    !xkb::Context::new(xkb::CONTEXT_NO_FLAGS)
        .get_raw_ptr()
        .is_null()
}

fn placed(states: &SurfaceData) -> At {
    if states.role != Some(SUBSURFACE_ROLE) {
        return At::default();
    }
    let mut cached = states.cached_state.get::<SubsurfaceCachedState>();
    cached.current().location
}

fn wide(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn fixed(units: f64) -> i64 {
    (units * UNIT as f64) as i64
}

#[allow(clippy::cast_precision_loss)]
fn loose(fixed: i64) -> f64 {
    fixed as f64 / UNIT as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_of_the_settings_file_says_how_a_keyboard_is_by_itself() {
        let shown = crate::settings::template().keyboard.unwrap();
        assert_eq!(shown.layout.as_deref(), Some("us"));
        assert_eq!(shown.repeat_delay_ms, Some(REPEAT_DELAY_MS));
        assert_eq!(shown.repeat_rate, Some(REPEAT_RATE));
    }
}

use bach_model::{
    BindingChange, BindingId, DeviceId, Goal, Heard, Hover, Layer, Mods, Op, Owner, PlaceId,
    Pointed, PointingAct, Request, Why, WindowId, Wish,
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::{Client, DataInit, Dispatch, DisplayHandle, New};
use smithay::utils::Serial;

use super::super::Server;
use super::super::protocol::server::bach_wm_output_v1::BachWmOutputV1;
use super::super::protocol::server::bach_wm_pointer_binding_v1::{self, BachWmPointerBindingV1};
use super::bindings::mods_of;
use super::edges_of;

impl Server {
    pub(in crate::wayland) fn wm_clicks(
        &mut self,
        device: DeviceId,
        button: u32,
        down: bool,
    ) -> Option<Heard> {
        let heard = if down {
            if !self.wm.in_control() || self.locked() {
                return None;
            }
            self.wm.bindings.set_locked(false);
            let mods = mods_of(&self.modifiers());
            if self.pointer_on_a_bar() || !self.hands.input.menus().is_empty() {
                self.wm.bindings.click_on_a_bar(device, button, mods)
            } else {
                self.wm.bindings.click(device, button, mods)
            }
        } else {
            self.wm.bindings.release(device, button)
        };
        (heard != Heard::App).then_some(heard)
    }

    fn pointer_on_a_bar(&self) -> bool {
        let windows = &self.shell.windows;
        let under = self.hands.input.under().map(|under| under.part);
        let Some(Owner::Panel(id)) = under.and_then(|part| windows.owner(part)) else {
            return false;
        };
        let mut panels = windows.panels().iter();
        panels.any(|panel| panel.id == id && panel.wish.layer != Layer::Background)
    }

    pub(in crate::wayland) fn wm_or_app_holds(&self) -> bool {
        self.wm.bindings.clicking() || self.buttons_held()
    }

    pub(in crate::wayland) fn wm_points(&mut self) {
        if !self.wm.in_control() {
            return;
        }
        let over = self.pointer_over();
        let beneath = self.pointer_beneath();
        let seen = !self.locked() && !self.hands.input.is_away();
        let bare = self
            .pointer_on()
            .filter(|place| beneath.is_none() && self.wm_sees(*place).is_some());
        let kept = self.hands.input.is_held() || !self.hands.input.menus().is_empty();
        let held = self.wm_or_app_holds();
        let at = self.pointer_at();
        let pointing = &mut self.wm.pointing;
        pointing.holds_moves_back(self.hands.input.is_held());
        if seen {
            pointing.bare(bare, self.wm.by_hand, kept);
        }
        pointing.beneath(beneath, self.wm.by_hand);
        let mut waits = pointing.over(over);
        waits |= pointing.moved(at);
        waits |= pointing.buttons(held);
        if waits && !self.wm.taking {
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }

    fn wm_sees(&self, place: PlaceId) -> Option<&BachWmOutputV1> {
        let screen = self.wm.outputs.get(&place)?;
        let lit = !screen.held && !self.is_dark(place);
        lit.then_some(&screen.output)
    }

    pub(in crate::wayland) fn wm_pointer_clicked(&mut self) {
        self.wm.pointing.clicked();
    }

    pub(in crate::wayland) fn wm_interacted(&mut self) {
        if !self.wm.in_control() {
            return;
        }
        if let Some(window) = self.pointer_over()
            && self.wm.pointing.interacted(window)
        {
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }

    pub(super) fn wm_tells_pointer(&mut self) {
        let windows = &self.wm.windows;
        let pointed = self.wm.pointing.news(|id| windows.contains_key(&id));
        self.wm_tells(pointed);
    }

    pub(super) fn wm_tells_hands(&mut self) {
        let windows = &self.wm.windows;
        let known = |id| windows.contains_key(&id);
        let pointed = self.wm.pointing.news_of_hands(known);
        self.wm_tells(pointed);
        if self.wm.rounds.screens_known() {
            self.wm_tells_drag();
        }
    }

    pub(super) fn wm_tells_drag(&mut self) {
        let pointed = self.wm.pointing.news_of_drag();
        self.wm_tells(pointed);
    }

    pub(super) fn wm_tells(&mut self, pointed: Pointed) {
        let Some(seat) = self.wm.seat.clone() else {
            return;
        };
        let Pointed {
            hover,
            acts,
            requested,
            place,
            moved,
            released,
        } = pointed;
        let windows = &self.wm.windows;
        self.wm.entered = self.wm.entered.filter(|id| windows.contains_key(id));
        for one in hover {
            if self.wm.entered.take().is_some() {
                seat.pointer_leave();
            }
            if let Hover::Entered(id) = one
                && let Some(window) = self.wm.windows.get(&id)
            {
                seat.pointer_enter(window);
                self.wm.entered = Some(id);
            }
        }
        for act in acts {
            match act {
                PointingAct::Arrived(place) => {
                    if let Some(output) = self.wm_sees(place) {
                        seat.pointer_output(output);
                    }
                }
                PointingAct::Moved if self.wm.entered.is_some() => seat.pointer_moved(),
                PointingAct::Moved => {}
                PointingAct::Clicked(id) => {
                    if let Some(window) = self.wm.windows.get(&id) {
                        seat.window_interaction(window);
                    }
                }
            }
        }
        for (id, request) in requested {
            let Some(window) = self.wm.windows.get(&id) else {
                continue;
            };
            match request {
                Request::Move => window.pointer_move_requested(&seat),
                Request::Resize(edges) => {
                    let bits = u32::from(edges.top)
                        | u32::from(edges.bottom) << 1
                        | u32::from(edges.left) << 2
                        | u32::from(edges.right) << 3;
                    window.pointer_resize_requested(&seat, bits);
                }
            }
        }
        if let Some((x, y)) = place {
            seat.op_position(x, y);
        }
        if let Some((dx, dy)) = moved {
            seat.op_delta(dx, dy);
        }
        if released {
            seat.op_release();
        }
    }

    pub(in crate::wayland) fn follow_screens(&mut self) {
        let (input, windows) = (&mut self.hands.input, &self.shell.windows);
        let pointing = &mut self.wm.pointing;
        pointing.screens_carry_ends(|at| input.along_with_its_screen(at, windows));
        let was = input.pointer();
        input.follow(windows);
        pointing.screens_carry(was, input.pointer());
    }

    pub(super) fn wm_brings(&mut self) -> Option<Goal> {
        let goal = self.wm.rounds.brings();
        let newer = self.wm.pointing.hand_went() || self.wm.bindings.clicking();
        goal.filter(|_| !newer && !self.locked())
    }

    pub(super) fn wm_brings_pointer(&mut self, goal: Goal) {
        if self.hands.input.brought(goal, &self.shell.windows) {
            self.aim();
        }
    }

    pub(super) fn wm_drags(&mut self) {
        let held = self.wm_or_app_holds();
        let at = self.pointer_at();
        match self.wm.pointing.land(at, held) {
            Some(Op::Started) => self.pointer_away(true),
            Some(Op::Ended) => self.pointer_away(false),
            None => {}
        }
    }

    pub(super) fn wm_drag_wish(&mut self, start: bool) {
        let said = self.wm.rounds.wish(Wish::Pointer);
        if said.is_empty() && self.wm.in_control() {
            if start && self.locked() {
                self.wm.pointing.refuse();
                self.wm_points();
            } else {
                self.wm.pointing.stage(start);
            }
        }
        self.wm_hears(said);
    }

    pub(in crate::wayland) fn wm_buttons_go(&mut self, device: Option<DeviceId>) {
        let heard = match device {
            Some(device) => self.wm.bindings.device_gone(device),
            None => self.wm.bindings.buttons_go(),
        };
        for one in heard {
            self.wm_heard(one);
        }
    }

    pub(in crate::wayland) fn wm_drag_ends(&mut self) {
        if self.wm.pointing.cancel() {
            self.pointer_away(false);
        }
    }

    pub(super) fn wm_binds_button(
        &mut self,
        data_init: &mut DataInit<'_, Server>,
        id: New<BachWmPointerBindingV1>,
        button: u32,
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
        if self.wm.bindings.bind_button(binding, button, mods).is_err() {
            self.wm_drop(Why::Bindings);
            return;
        }
        self.wm.buttons.insert(binding, resource);
    }

    pub(in crate::wayland) fn wm_asked_to_drag(
        &mut self,
        id: WindowId,
        client: &Client,
        serial: Serial,
        edges: Option<u32>,
    ) {
        let committed = self.wm.rounds.placed(id).is_some();
        if !self.wm.in_control() || !committed || !self.pressed_for(serial, client) {
            return;
        }
        let request = match edges {
            None => Request::Move,
            Some(edges) => match edges_of(edges) {
                Some(edges) => Request::Resize(edges),
                None => return,
            },
        };
        if self.wm.pointing.requested(id, request) {
            let said = self.wm.rounds.dirty(self.wm_now());
            self.wm_hears(said);
        }
    }
}

impl Dispatch<BachWmPointerBindingV1, BindingId> for Server {
    fn request(
        state: &mut Server,
        _client: &Client,
        resource: &BachWmPointerBindingV1,
        request: bach_wm_pointer_binding_v1::Request,
        data: &BindingId,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
        if state.wm.buttons.get(data) != Some(resource) {
            return;
        }
        let change = match request {
            bach_wm_pointer_binding_v1::Request::Enable => BindingChange::Enabled(true),
            bach_wm_pointer_binding_v1::Request::Disable => BindingChange::Enabled(false),
            _ => return,
        };
        state.wm_changes(*data, change);
    }

    fn destroyed(
        state: &mut Server,
        _client: ClientId,
        resource: &BachWmPointerBindingV1,
        data: &BindingId,
    ) {
        if state.wm.buttons.get(data) == Some(resource) {
            state.wm.buttons.remove(data);
            state.wm.bindings.unbind(*data);
        }
    }
}

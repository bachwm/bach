use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use bach_wm_model::geometry::Rect;
use bach_wm_model::keys::{Act, Action, BindingId, Button, Drag, Key};
use bach_wm_model::{
    Backdrop, Manage, Mark, NOTE_MOST, NOTE_PART, Order, OutputId, Pace, PassStyle, PointerTo,
    Render, Row, Settings, Style, View, WindowId, Wm, WorkspaceView, Zoom,
};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_callback::{self, WlCallback};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

use crate::labels::{CARD_AT, Labels, On, WINDOW_AT};
use crate::lineage::started_by;
use crate::protocol::bach_wm_key_binding_v1::{self, BachWmKeyBindingV1};
use crate::protocol::bach_wm_node_v1::BachWmNodeV1;
use crate::protocol::bach_wm_output_v1::{self, BachWmOutputV1};
use crate::protocol::bach_wm_pointer_binding_v1::{self, BachWmPointerBindingV1};
use crate::protocol::bach_wm_seat_v1::{self, BachWmSeatV1};
use crate::protocol::bach_wm_swipe_binding_v1::{self, BachWmSwipeBindingV1};
use crate::protocol::bach_wm_v1::{self, BachWmV1};
use crate::protocol::bach_wm_window_v1::{self, BachWmWindowV1, Line};
use crate::protocol::bach_wm_workspace_v1::{self, BachWmWorkspaceV1};
use crate::session::{Begin, STARTUP};
use crate::talk::Telling;
use crate::tell::{self, Question, Standing, Told};

pub const GLOBAL: &str = "bach_wm_v1";
pub const STATE_ACTIVE: u32 = 1;
pub const STATE_URGENT: u32 = 2;
pub const STATE_HIDDEN: u32 = 4;
const LINGERS: Duration = Duration::from_secs(1);
pub const ABILITY_ACTIVATE: u32 = 1;
pub const ACTIVATION_TRUSTED: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Manage,
    Render,
}

struct Window {
    proxy: BachWmWindowV1,
    node: Option<BachWmNodeV1>,
}

struct KeyBound {
    proxy: BachWmKeyBindingV1,
    mode: String,
    key: Key,
    repeats: bool,
}

struct ButtonBound {
    proxy: BachWmPointerBindingV1,
    button: Button,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Swipes {
    Workspaces,
    Overview,
}

struct SwipeBound {
    proxy: BachWmSwipeBindingV1,
    of: Swipes,
    fingers: u32,
    enabled: bool,
}

struct Workspace {
    proxy: BachWmWorkspaceV1,
    view: Option<WorkspaceView>,
}

#[derive(Clone, Copy, Debug)]
enum Begins {
    Never,
    AfterRound { login: bool },
    AfterNote { login: bool },
    Now { login: bool },
}

pub struct NoteKept;
pub struct DefaultTold(u64);

pub struct Shell {
    pub wm: Wm,
    pub manager: Option<BachWmV1>,
    pub due: Option<Due>,
    pub orders: Vec<Order>,
    pub default_told: u64,
    pub default_heard: u64,
    pub acted: bool,
    pub finished: bool,
    pub unavailable: bool,
    pub standing: Standing,
    pub labels: Labels,
    seat: Option<BachWmSeatV1>,
    windows: BTreeMap<WindowId, Window>,
    window_ids: HashMap<ObjectId, WindowId>,
    outputs: BTreeMap<OutputId, BachWmOutputV1>,
    output_ids: HashMap<ObjectId, OutputId>,
    keys: BTreeMap<BindingId, KeyBound>,
    key_ids: HashMap<ObjectId, BindingId>,
    buttons: Vec<ButtonBound>,
    button_ids: HashMap<ObjectId, usize>,
    keys_leaving: Vec<KeyBound>,
    buttons_leaving: Vec<ButtonBound>,
    swipes: Vec<SwipeBound>,
    workspaces: BTreeMap<u32, Workspace>,
    lingering: BTreeMap<u32, (Instant, Workspace)>,
    workspace_ids: HashMap<ObjectId, u32>,
    next: u64,
    note_heard: Vec<u8>,
    note_kept: String,
    begins: Begins,
    once: Vec<Vec<String>>,
    always: Vec<Vec<String>>,
    login: Option<Instant>,
    began: Instant,
}

impl Shell {
    pub fn new(wm: Wm, standing: Standing) -> Shell {
        let once = wm.settings().autostart.clone();
        let always = wm.settings().autostart_always.clone();
        Shell {
            wm,
            manager: None,
            due: None,
            orders: Vec::new(),
            default_told: 0,
            default_heard: 0,
            acted: false,
            finished: false,
            unavailable: false,
            standing,
            labels: Labels::default(),
            seat: None,
            windows: BTreeMap::new(),
            window_ids: HashMap::new(),
            outputs: BTreeMap::new(),
            output_ids: HashMap::new(),
            keys: BTreeMap::new(),
            key_ids: HashMap::new(),
            buttons: Vec::new(),
            button_ids: HashMap::new(),
            keys_leaving: Vec::new(),
            buttons_leaving: Vec::new(),
            swipes: Vec::new(),
            workspaces: BTreeMap::new(),
            lingering: BTreeMap::new(),
            workspace_ids: HashMap::new(),
            next: 0,
            note_heard: Vec::new(),
            note_kept: String::new(),
            begins: Begins::Never,
            once,
            always,
            login: None,
            began: Instant::now(),
        }
    }

    fn fresh(&mut self) -> u64 {
        self.next = self.next.saturating_add(1);
        self.next
    }

    fn window(&self, proxy: &BachWmWindowV1) -> Option<WindowId> {
        self.window_ids.get(&proxy.id()).copied()
    }

    fn output(&self, proxy: &BachWmOutputV1) -> Option<OutputId> {
        self.output_ids.get(&proxy.id()).copied()
    }

    pub fn close(&self, id: WindowId) {
        if let Some(window) = self.windows.get(&id) {
            window.proxy.close();
        }
    }

    pub fn kill(&self, id: WindowId) {
        if let Some(window) = self.windows.get(&id) {
            window.proxy.kill();
        }
    }

    pub fn manage(&mut self, connection: &Connection, handle: &QueueHandle<Shell>) {
        for window in self.windows.values_mut() {
            if window.node.is_none() {
                window.node = Some(window.proxy.get_node(handle, ()));
            }
        }
        self.acted = false;
        self.tell_the_time();
        let plan = self.wm.manage();
        self.apply_manage(&plan);
        if self.wm.zooms() {
            self.labels.toaster.goes();
        }
        self.labels.tells(self.wm.toast(), handle);
        if let Some(manager) = &self.manager {
            manager.manage_finish();
        }
        if plan.default_output.is_some() {
            self.default_told = self.default_told.saturating_add(1);
            let told = DefaultTold(self.default_told);
            connection.display().sync(handle, told);
        }
    }

    fn apply_manage(&mut self, plan: &Manage) {
        for (id, width, height) in &plan.sizes {
            if let Some(window) = self.windows.get(id) {
                window.proxy.propose_dimensions(*width, *height);
            }
        }
        for (id, on) in &plan.fullscreen {
            if let Some(window) = self.windows.get(id) {
                if *on {
                    window.proxy.fullscreen();
                } else {
                    window.proxy.exit_fullscreen();
                }
            }
        }
        for (id, on) in &plan.maximized {
            if let Some(window) = self.windows.get(id) {
                if *on {
                    window.proxy.inform_maximized();
                } else {
                    window.proxy.inform_unmaximized();
                }
            }
        }
        for (id, edges) in &plan.tiled {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_tiled(*edges);
            }
        }
        if let (Some(focus), Some(seat)) = (plan.focus, &self.seat) {
            match focus.and_then(|id| self.windows.get(&id)) {
                Some(window) => seat.focus_window(&window.proxy),
                None => seat.clear_focus(),
            }
        }
        if let (Some(modifiers), Some(seat)) = (plan.watch, &self.seat) {
            seat.watch_modifiers(modifiers);
        }
        if let Some(output) = plan.default_output.and_then(|id| self.outputs.get(&id)) {
            output.set_default();
        }
        for (id, on) in &plan.keys {
            let Some(bound) = self.keys.get_mut(id) else {
                continue;
            };
            if *on {
                if bound.key.repeat && !bound.repeats {
                    bound.proxy.repeat();
                } else if !bound.key.repeat && bound.repeats {
                    bound.proxy.no_repeat();
                }
                bound.repeats = bound.key.repeat;
                if matches!(bound.key.action, Act::Named(Action::RunWhileLocked(_))) {
                    bound.proxy.work_while_locked();
                }
                bound.proxy.enable();
            } else {
                bound.proxy.disable();
            }
        }
        for (at, on) in &plan.buttons {
            if let Some(bound) = self.buttons.get(*at) {
                if *on {
                    bound.proxy.enable();
                } else {
                    bound.proxy.disable();
                }
            }
        }
        for bound in self.swipes.iter_mut().filter(|bound| !bound.enabled) {
            bound.enabled = true;
            bound.proxy.enable();
        }
        if let Some(seat) = &self.seat {
            for starts in &plan.drag {
                if *starts {
                    seat.op_start_pointer();
                } else {
                    seat.op_end();
                }
            }
        }
    }

    pub fn render(&mut self, handle: &QueueHandle<Shell>) {
        let plan = self.wm.render();
        self.apply_render(&plan, handle);
        self.hangs_labels(handle);
        self.labels.follow_the_search(self.wm.finding(), handle);
        if let Some(manager) = &self.manager {
            manager.render_finish();
            if plan.again {
                manager.manage_dirty();
            }
        }
        self.keep_note();
    }

    pub fn lingers_until(&self) -> Option<Instant> {
        let since = self.lingering.values().map(|(since, _)| *since).min();
        let spares = since.and_then(|since| since.checked_add(LINGERS));
        spares.into_iter().chain(self.labels.toaster.until()).min()
    }

    pub fn asks_for_the_note(&mut self, connection: &Connection, handle: &QueueHandle<Shell>) {
        if let Begins::AfterRound { login } = self.begins {
            self.begins = Begins::AfterNote { login };
            connection.display().sync(handle, NoteKept);
        }
    }

    pub fn begins(&mut self) -> Option<Begin> {
        let Begins::Now { login } = self.begins else {
            return None;
        };
        self.begins = Begins::Never;
        let once = std::mem::take(&mut self.once);
        let always = std::mem::take(&mut self.always);
        let programs = once.into_iter().filter(|_| login).chain(always).collect();
        Some(Begin { login, programs })
    }

    pub fn takes_what_was_typed(&mut self) {
        for typed in self.labels.field.typed() {
            self.wm.typed(typed, || self.labels.programs());
        }
    }

    pub fn old_bindings_go(&mut self) {
        for bound in self.keys_leaving.drain(..) {
            bound.proxy.destroy();
        }
        for bound in self.buttons_leaving.drain(..) {
            bound.proxy.destroy();
        }
    }

    pub fn take_settings(&mut self, settings: Settings, handle: &QueueHandle<Shell>) {
        let same = settings.bindings == self.wm.settings().bindings;
        let orders = self.wm.settings_changed(settings);
        self.orders.extend(orders);
        self.bind_the_swipes(handle);
        if same {
            return;
        }
        for bound in self.keys.values() {
            bound.proxy.disable();
        }
        for bound in &self.buttons {
            bound.proxy.disable();
        }
        if let Some(seat) = self.seat.clone() {
            self.bind_all(&seat, handle);
        }
    }

    fn bind_the_swipes(&mut self, handle: &QueueHandle<Shell>) {
        let settings = self.wm.settings();
        let wanted = [
            (Swipes::Workspaces, settings.workspace_swipe),
            (Swipes::Overview, settings.overview_swipe),
        ];
        let stays = |bound: &SwipeBound| wanted.contains(&(bound.of, Some(bound.fingers)));
        let old = std::mem::take(&mut self.swipes);
        let (kept, gone): (Vec<_>, Vec<_>) = old.into_iter().partition(stays);
        self.swipes = kept;
        for bound in gone {
            bound.proxy.destroy();
        }
        let Some(seat) = &self.seat else {
            return;
        };
        for (of, fingers) in wanted {
            let Some(fingers) = fingers.filter(|_| !self.swipes.iter().any(|one| one.of == of))
            else {
                continue;
            };
            self.swipes.push(SwipeBound {
                proxy: seat.get_swipe_binding(fingers, handle, ()),
                of,
                fingers,
                enabled: false,
            });
        }
    }

    pub fn question(&self, words: &[String]) -> Option<(Question, bool)> {
        let modes = &self.wm.settings().bindings;
        let enters_a_mode = matches!(words, [word, name] if word == "mode" && modes.has_mode(name));
        tell::question(words).filter(|_| !enters_a_mode)
    }

    pub fn tells(&self, question: Question, json: bool) -> Telling {
        let told = self.told(question);
        Box::new(move || told.written(json))
    }

    pub fn asked(&mut self, words: &[String]) -> Result<Vec<Order>, String> {
        let action =
            bach_config::wm::action_written(words).map_err(|why| tell::refusal(words, why))?;
        if let Action::Mode(name) = &action
            && !self.wm.settings().bindings.has_mode(name)
        {
            return Err(format!("the settings have no mode `{name}`"));
        }
        self.tell_the_time();
        Ok(self.wm.act(action))
    }

    fn tell_the_time(&mut self) {
        self.wm.time_is(self.began.elapsed());
        self.login = self.login.filter(|login| login.elapsed() < STARTUP);
        self.wm.starting_up(self.login.is_some());
    }

    fn told(&self, question: Question) -> Told {
        let settings = self.wm.settings();
        match question {
            Question::Windows => Told::Windows(self.wm.state().windows),
            Question::Workspaces => Told::Workspaces(self.wm.state().workspaces),
            Question::Monitors => Told::Monitors(self.wm.state().monitors),
            Question::Mode => Told::Mode(self.wm.mode().to_string()),
            Question::Settings => Told::Settings(Box::new(settings.clone()), self.standing.clone()),
            Question::Rules => Told::Rules(self.wm.ruled(), settings.rules.clone()),
        }
    }

    fn keep_note(&mut self) {
        let Some(manager) = &self.manager else {
            return;
        };
        let Some(note) = self.wm.note_to_keep(&self.note_kept) else {
            return;
        };
        for part in note.as_bytes().chunks(NOTE_PART) {
            manager.write_note(part.to_vec());
        }
        manager.keep_note();
        self.note_kept = note;
    }

    fn apply_render(&mut self, plan: &Render, handle: &QueueHandle<Shell>) {
        for (id, shown) in &plan.shown {
            if let Some(window) = self.windows.get(id) {
                if *shown {
                    window.proxy.show();
                } else {
                    window.proxy.hide();
                }
            }
        }
        for (id, x, y) in &plan.positions {
            if let Some(node) = self.windows.get(id).and_then(|window| window.node.as_ref()) {
                node.set_position(*x, *y);
            }
        }
        if let Some(stack) = &plan.stack {
            for id in stack {
                if let Some(node) = self.windows.get(id).and_then(|window| window.node.as_ref()) {
                    node.place_top();
                }
            }
        }
        self.show_workspaces(&plan.workspaces, handle);
        for (id, number) in &plan.window_workspaces {
            let workspace = number
                .and_then(|number| self.workspaces.get(&number))
                .map(|workspace| &workspace.proxy);
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_workspace(workspace);
            }
        }
        for (id, view) in &plan.views {
            let Some(output) = self.outputs.get(id) else {
                continue;
            };
            match *view {
                View::Held { beside, by } => {
                    let beside = beside.and_then(|number| self.workspaces.get(&number));
                    output.hold_view(beside.map(|workspace| &workspace.proxy), by);
                }
                View::LetGo { speed, ms, bounce } => output.let_go_of_view(speed, ms, bounce),
            }
        }
        for (id, row) in &plan.rows {
            let Some(output) = self.outputs.get(id) else {
                continue;
            };
            match *row {
                Row::Held => output.hold_row(),
                Row::LetGo { speed, ms, bounce } => output.let_go_of_row(speed, ms, bounce),
            }
        }
        self.shows_the_overview(plan);
        for (id, border) in &plan.borders {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_gradient_border(
                    border.width,
                    border.focused.from,
                    border.focused.to,
                    border.other.from,
                    border.other.to,
                    border.angle,
                );
            }
        }
        for (id, shadow) in &plan.shadows {
            if let Some(window) = self.windows.get(id) {
                window
                    .proxy
                    .set_shadow(shadow.size, shadow.color, shadow.x, shadow.y);
            }
        }
        for (id, glow) in &plan.glows {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_glow(glow.size, glow.color);
            }
        }
        for (id, on) in &plan.kept {
            if let Some(window) = self.windows.get(id) {
                let output = on.and_then(|on| self.outputs.get(&on));
                window.proxy.keep_on_output(output);
            }
        }
        for (id, opacity) in &plan.opacities {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_opacity(opacity.focused, opacity.other);
            }
        }
        if let Some((manager, size)) = self.manager.as_ref().zip(plan.apps_blur) {
            manager.set_apps_blur(size);
        }
        if let Some((manager, all)) = self.manager.as_ref().zip(plan.animations) {
            animates(manager, bach_wm_v1::Animation::Move, all.moves);
            animates(manager, bach_wm_v1::Animation::Open, all.open);
            animates(manager, bach_wm_v1::Animation::Close, all.close);
            animates(manager, bach_wm_v1::Animation::Fade, all.fade);
            animates(
                manager,
                bach_wm_v1::Animation::BorderColor,
                all.border_color,
            );
            animates(manager, bach_wm_v1::Animation::Workspace, all.workspace);
            manager.set_workspace_style(match all.passes {
                PassStyle::Slide => bach_wm_v1::WorkspaceStyle::Slide,
                PassStyle::Fade => bach_wm_v1::WorkspaceStyle::Fade,
            });
            let styled = |style| match style {
                Style::Fade => (bach_wm_v1::Style::Fade, 0),
                Style::Pop { share } => (bach_wm_v1::Style::Pop, share),
            };
            let (style, from) = styled(all.opens);
            manager.set_open_style(style, from);
            let (style, to) = styled(all.closes);
            manager.set_close_style(style, to);
        }
        if let Some((manager, real)) = self.manager.as_ref().zip(plan.apps_real_blur) {
            manager.set_apps_real_blur(u32::from(real));
        }
        match (plan.pointer, &self.seat) {
            (Some(PointerTo::Window(id)), Some(seat)) => {
                if let Some(window) = self.windows.get(&id) {
                    seat.pointer_to_window(&window.proxy);
                }
            }
            (Some(PointerTo::Output(id)), Some(seat)) => {
                if let Some(output) = self.outputs.get(&id) {
                    seat.pointer_to_output(output);
                }
            }
            _ => {}
        }
        for (id, real) in &plan.real_blurs {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_real_blur(u32::from(*real));
            }
        }
        for (id, size) in &plan.blurs {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_wallpaper_blur(*size);
            }
        }
        for (id, dimming) in &plan.dimmings {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_dimming(*dimming);
            }
        }
        for (id, radius) in &plan.corners {
            if let Some(window) = self.windows.get(id) {
                window.proxy.set_corners(*radius);
            }
        }
    }

    fn hangs_labels(&mut self, handle: &QueueHandle<Shell>) {
        let Some((manager, tags)) = self.manager.clone().zip(self.wm.tags()) else {
            self.labels.rest();
            return;
        };
        for (on, label) in self.labels.follow(tags, &manager, handle) {
            match on {
                On::Card(number) => {
                    let (x, y) = CARD_AT;
                    if let Some(workspace) = self.workspaces.get(&number) {
                        workspace.proxy.set_label(Some(&label), x, y);
                    }
                }
                On::Window(id) => {
                    let (x, y) = WINDOW_AT;
                    if let Some(window) = self.windows.get(&id) {
                        window.proxy.set_label(Some(&label), x, y);
                    }
                }
                On::Field | On::Toast => {}
            }
        }
    }

    fn shows_the_overview(&self, plan: &Render) {
        if let Some((manager, backdrop)) = self.manager.as_ref().zip(plan.backdrop) {
            let Backdrop {
                blur,
                dimming,
                color,
            } = backdrop;
            if manager.version() >= bach_wm_v1::REQ_SET_TINTED_BACKDROP_SINCE {
                manager.set_tinted_backdrop(blur, dimming, color);
            } else {
                manager.set_backdrop(blur, dimming);
            }
        }
        for (number, card) in &plan.cards {
            if let Some(workspace) = self.workspaces.get(number) {
                workspace.proxy.set_card(card.x, card.y, card.width);
            }
        }
        for (id, mark) in &plan.marks {
            if let Some(window) = self.windows.get(id) {
                let ((x, y), (width, height), color) = boxed(*mark);
                window.proxy.set_mark(x, y, width, height, color);
            }
        }
        for (id, line, light) in &plan.lights {
            let window = self.windows.get(id).map(|window| &window.proxy);
            let lights = bach_wm_window_v1::REQ_SET_LIGHT_SINCE;
            if let Some(window) = window.filter(|window| window.version() >= lights) {
                let line = match line {
                    0 => Line::First,
                    _ => Line::Second,
                };
                let ((x, y), (width, height), color) = boxed(*light);
                window.set_light(line, x, y, width, height, color);
            }
        }
        for (number, look) in &plan.card_looks {
            if let Some(workspace) = self.workspaces.get(number) {
                let proxy = &workspace.proxy;
                proxy.set_card_look(look.corners, look.frame, look.color);
            }
        }
        for (id, run) in &plan.cards_run {
            if let Some(output) = self.outputs.get(id) {
                output.let_go_of_cards(run.speed, run.ms, run.bounce);
            }
        }
        for (id, zoom) in &plan.zooms {
            let Some(output) = self.outputs.get(id) else {
                continue;
            };
            match *zoom {
                Zoom::Held { by } => output.hold_overview(by),
                Zoom::LetGo {
                    open,
                    speed,
                    ms,
                    bounce,
                } => output.let_go_of_overview(u32::from(open), speed, ms, bounce),
            }
        }
    }

    fn lets_go_of(&mut self, number: u32, workspace: &Workspace) {
        self.workspace_ids.remove(&workspace.proxy.id());
        self.labels.goes(On::Card(number));
        workspace.proxy.destroy();
    }

    fn show_workspaces(&mut self, views: &[WorkspaceView], handle: &QueueHandle<Shell>) {
        let gone: Vec<u32> = self
            .workspaces
            .keys()
            .filter(|number| !views.iter().any(|view| view.number == **number))
            .copied()
            .collect();
        let closes = self.wm.tags().is_none();
        for number in gone {
            if let Some(workspace) = self.workspaces.remove(&number) {
                let spare = workspace.view.as_ref().is_some_and(|view| view.spare);
                if spare && closes {
                    self.lingering.insert(number, (Instant::now(), workspace));
                } else {
                    self.lets_go_of(number, &workspace);
                }
            }
        }
        for view in views {
            if let Some((_, workspace)) = self.lingering.remove(&view.number) {
                self.workspaces.insert(view.number, workspace);
            }
        }
        let over = |since: &Instant| !closes || since.elapsed() >= LINGERS;
        let over: Vec<u32> = self
            .lingering
            .iter()
            .filter(|(_, (since, _))| over(since))
            .map(|(number, _)| *number)
            .collect();
        for number in over {
            if let Some((_, workspace)) = self.lingering.remove(&number) {
                self.lets_go_of(number, &workspace);
            }
        }
        let Some(manager) = self.manager.clone() else {
            return;
        };
        for view in views {
            if !self.workspaces.contains_key(&view.number) {
                let proxy = manager.get_workspace(handle, ());
                proxy.set_number(view.number);
                proxy.set_abilities(ABILITY_ACTIVATE);
                self.workspace_ids.insert(proxy.id(), view.number);
                self.workspaces
                    .insert(view.number, Workspace { proxy, view: None });
            }
            let Some(workspace) = self.workspaces.get_mut(&view.number) else {
                continue;
            };
            let before = workspace.view.replace(view.clone());
            if before.as_ref().map(|before| &before.name) != Some(&view.name) {
                workspace.proxy.set_name(view.name.clone());
            }
            if before.as_ref().map(|before| before.output) != Some(view.output) {
                let output = view.output.and_then(|output| self.outputs.get(&output));
                workspace.proxy.set_output(output);
            }
            let state = |view: &WorkspaceView| {
                u32::from(view.active) * STATE_ACTIVE
                    + u32::from(view.urgent) * STATE_URGENT
                    + u32::from(view.spare) * STATE_HIDDEN
            };
            if before.as_ref().map(state) != Some(state(view)) {
                workspace.proxy.set_state(state(view));
            }
        }
    }

    fn bind_all(&mut self, seat: &BachWmSeatV1, handle: &QueueHandle<Shell>) {
        let bindings = &self.wm.settings().bindings;
        let mut old: Vec<KeyBound> = std::mem::take(&mut self.keys).into_values().collect();
        self.key_ids.clear();
        for (id, mode, key) in bindings.keys() {
            let same = |bound: &KeyBound| {
                bound.mode == mode
                    && bound.key.keysym == key.keysym
                    && bound.key.modifiers == key.modifiers
                    && bound.key.action == key.action
            };
            let bound = match old.iter().position(same) {
                Some(at) => {
                    let bound = old.remove(at);
                    KeyBound {
                        key: key.clone(),
                        ..bound
                    }
                }
                None => KeyBound {
                    proxy: seat.get_key_binding(key.keysym, key.modifiers, handle, ()),
                    mode: mode.to_string(),
                    key: key.clone(),
                    repeats: false,
                },
            };
            self.key_ids.insert(bound.proxy.id(), id);
            self.keys.insert(id, bound);
        }
        self.keys_leaving.append(&mut old);
        let mut old = std::mem::take(&mut self.buttons);
        self.button_ids.clear();
        for (at, button) in bindings.buttons().iter().enumerate() {
            let proxy = match old.iter().position(|bound| bound.button == *button) {
                Some(at) => old.remove(at).proxy,
                None => seat.get_pointer_binding(button.button, button.modifiers, handle, ()),
            };
            self.button_ids.insert(proxy.id(), at);
            self.buttons.push(ButtonBound {
                proxy,
                button: *button,
            });
        }
        self.buttons_leaving.append(&mut old);
    }
}

impl Dispatch<WlRegistry, ()> for Shell {
    fn event(
        shell: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            let labels = &mut shell.labels;
            match interface.as_str() {
                GLOBAL if shell.manager.is_none() => {
                    let ours = BachWmV1::interface().version;
                    shell.manager = Some(registry.bind(name, version.min(ours), handle, ()));
                }
                "wl_compositor" if version >= 4 => {
                    labels.compositor = Some(registry.bind(name, 4, handle, ()));
                }
                "wl_shm" => labels.shm = Some(registry.bind(name, 1, handle, ())),
                "wp_viewporter" => {
                    labels.viewporter = Some(registry.bind(name, 1, handle, ()));
                }
                "wp_fractional_scale_manager_v1" => {
                    labels.fractions = Some(registry.bind(name, 1, handle, ()));
                }
                "zwlr_layer_shell_v1" => {
                    labels.field.shell = Some(registry.bind(name, 1, handle, ()));
                }
                "wl_seat" if version >= 5 && labels.field.seat.is_none() => {
                    labels.field.seat = Some(registry.bind(name, 5, handle, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<BachWmV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        _: &BachWmV1,
        event: bach_wm_v1::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            bach_wm_v1::Event::Unavailable => shell.unavailable = true,
            bach_wm_v1::Event::Finished => shell.finished = true,
            bach_wm_v1::Event::ManageStart => shell.due = Some(Due::Manage),
            bach_wm_v1::Event::RenderStart => shell.due = Some(Due::Render),
            bach_wm_v1::Event::Window { id } => {
                let window = WindowId(shell.fresh());
                shell.window_ids.insert(id.id(), window);
                shell.windows.insert(
                    window,
                    Window {
                        proxy: id,
                        node: None,
                    },
                );
                shell.wm.window_opened(window);
            }
            bach_wm_v1::Event::Output { id } => {
                let output = OutputId(shell.fresh());
                shell.output_ids.insert(id.id(), output);
                shell.outputs.insert(output, id);
                shell.wm.output_added(output);
            }
            bach_wm_v1::Event::Seat { id } => {
                shell.bind_all(&id, handle);
                shell.seat = Some(id);
                shell.bind_the_swipes(handle);
            }
            bach_wm_v1::Event::LabelRoom { labels } => shell.labels.has_room_for(labels),
            bach_wm_v1::Event::MainOutput { output } => {
                let main = output.and_then(|output| shell.output(&output));
                shell.wm.main_output(main);
            }
            bach_wm_v1::Event::Note { part } => {
                if shell.note_heard.len().saturating_add(part.len()) <= NOTE_MOST {
                    shell.note_heard.extend_from_slice(&part);
                }
            }
            bach_wm_v1::Event::NoteEnd => {
                let heard = std::mem::take(&mut shell.note_heard);
                shell.begins = Begins::AfterRound {
                    login: heard.is_empty(),
                };
                shell.login = heard.is_empty().then(Instant::now);
                if let Ok(text) = String::from_utf8(heard) {
                    shell.wm.note_read(&text);
                    shell.note_kept = text;
                }
            }
        }
    }

    wayland_client::event_created_child!(Shell, BachWmV1, [
        bach_wm_v1::EVT_WINDOW_OPCODE => (BachWmWindowV1, ()),
        bach_wm_v1::EVT_OUTPUT_OPCODE => (BachWmOutputV1, ()),
        bach_wm_v1::EVT_SEAT_OPCODE => (BachWmSeatV1, ()),
    ]);
}

impl Dispatch<BachWmWindowV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmWindowV1,
        event: bach_wm_window_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(id) = shell.window(proxy) else {
            return;
        };
        match event {
            bach_wm_window_v1::Event::Closed => {
                shell.wm.window_closed(id);
                shell.window_ids.remove(&proxy.id());
                shell.labels.goes(On::Window(id));
                if let Some(window) = shell.windows.remove(&id) {
                    if let Some(node) = window.node {
                        node.destroy();
                    }
                    window.proxy.destroy();
                }
            }
            bach_wm_window_v1::Event::DimensionsHint {
                min_width,
                min_height,
                max_width,
                max_height,
            } => shell
                .wm
                .window_hint(id, (min_width, min_height), (max_width, max_height)),
            bach_wm_window_v1::Event::Dimensions { width, height } => {
                shell.wm.window_dimensions(id, width, height);
            }
            bach_wm_window_v1::Event::Process { process } => {
                shell.wm.window_process(id, process, started_by(process));
            }
            bach_wm_window_v1::Event::X11 => shell.wm.window_x11(id),
            bach_wm_window_v1::Event::AppId { app_id } => shell.wm.window_app_id(id, app_id),
            bach_wm_window_v1::Event::Title { title } => shell.wm.window_title(id, title),
            bach_wm_window_v1::Event::Parent { parent } => {
                let parent = parent.and_then(|parent| shell.window(&parent));
                shell.wm.window_parent(id, parent);
            }
            bach_wm_window_v1::Event::FullscreenRequested => {
                shell.wm.fullscreen_requested(id, true);
            }
            bach_wm_window_v1::Event::ExitFullscreenRequested => {
                shell.wm.fullscreen_requested(id, false);
            }
            bach_wm_window_v1::Event::MaximizeRequested => {
                shell.wm.maximize_requested(id, true);
            }
            bach_wm_window_v1::Event::UnmaximizeRequested => {
                shell.wm.maximize_requested(id, false);
            }
            bach_wm_window_v1::Event::PointerMoveRequested { .. } => {
                shell.wm.drag_requested(id, Drag::Move, 0);
            }
            bach_wm_window_v1::Event::PointerResizeRequested { edges, .. } => {
                shell.wm.drag_requested(id, Drag::Resize, edges);
            }
            bach_wm_window_v1::Event::ActivationRequested { activation } => {
                let trusted = matches!(
                    activation,
                    wayland_client::WEnum::Value(bach_wm_window_v1::Activation::Trusted)
                );
                shell.wm.activation_requested(id, trusted);
            }
            bach_wm_window_v1::Event::HiddenFromCapture => {}
            bach_wm_window_v1::Event::Identifier { hi, lo } => {
                shell
                    .wm
                    .window_identified(id, (u64::from(hi) << 32) | u64::from(lo));
            }
        }
    }
}

impl Dispatch<BachWmOutputV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmOutputV1,
        event: bach_wm_output_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(id) = shell.output(proxy) else {
            return;
        };
        match event {
            bach_wm_output_v1::Event::Removed => {
                shell.wm.output_removed(id);
                shell.output_ids.remove(&proxy.id());
                if let Some(output) = shell.outputs.remove(&id) {
                    output.destroy();
                }
            }
            bach_wm_output_v1::Event::Position { x, y } => shell.wm.output_position(id, x, y),
            bach_wm_output_v1::Event::Dimensions { width, height } => {
                shell.wm.output_dimensions(id, width, height);
            }
            bach_wm_output_v1::Event::Identity { name } => shell.wm.output_identity(id, name),
            bach_wm_output_v1::Event::Held => shell.wm.output_held(id, true),
            bach_wm_output_v1::Event::Lit => shell.wm.output_held(id, false),
            bach_wm_output_v1::Event::GivenName { name } => {
                shell.wm.output_given_name(id, name);
            }
            bach_wm_output_v1::Event::FreeArea {
                x,
                y,
                width,
                height,
            } => shell.wm.output_free(id, Rect::new(x, y, width, height)),
            bach_wm_output_v1::Event::WorkspaceRequested { .. } => {}
        }
    }
}

impl Dispatch<BachWmSeatV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        _: &BachWmSeatV1,
        event: bach_wm_seat_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            bach_wm_seat_v1::Event::PointerEnter { window } => {
                let id = shell.window(&window);
                shell.wm.pointer_entered(id);
            }
            bach_wm_seat_v1::Event::PointerMoved => shell.wm.pointer_moved(),
            bach_wm_seat_v1::Event::PointerLeave => shell.wm.pointer_entered(None),
            bach_wm_seat_v1::Event::WindowInteraction { window } => {
                if let Some(id) = shell.window(&window) {
                    shell.wm.clicked(id);
                }
            }
            bach_wm_seat_v1::Event::OpPosition { x, y } => shell.wm.drag_at(x, y),
            bach_wm_seat_v1::Event::OpDelta { dx, dy } => shell.wm.drag_moved(dx, dy),
            bach_wm_seat_v1::Event::OpRelease => shell.wm.drag_released(),
            bach_wm_seat_v1::Event::AteUnboundKey => {}
            bach_wm_seat_v1::Event::ModifiersLetGo => shell.wm.modifiers_let_go(),
            bach_wm_seat_v1::Event::PointerOutput { output } => {
                if let Some(id) = shell.output(&output) {
                    shell.wm.pointer_arrived(id);
                }
            }
        }
    }
}

impl Dispatch<BachWmKeyBindingV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmKeyBindingV1,
        event: bach_wm_key_binding_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let leaving = shell
            .keys_leaving
            .iter()
            .find(|bound| bound.proxy == *proxy)
            .map(|bound| bound.key.clone());
        let id = shell.key_ids.get(&proxy.id()).copied();
        shell.acted |= !matches!(event, bach_wm_key_binding_v1::Event::Released);
        shell.tell_the_time();
        shell.takes_what_was_typed();
        if matches!(event, bach_wm_key_binding_v1::Event::Pressed) {
            shell.labels.field.starts_anew();
        }
        let orders = match (event, id, leaving) {
            (bach_wm_key_binding_v1::Event::Pressed, Some(id), _) => shell.wm.key_pressed(id),
            (bach_wm_key_binding_v1::Event::Repeated, Some(id), _) => shell.wm.key_repeated(id),
            (bach_wm_key_binding_v1::Event::Pressed, None, Some(key)) => shell.wm.act(key.action),
            _ => Vec::new(),
        };
        shell.orders.extend(orders);
    }
}

impl Dispatch<WlCallback, NoteKept> for Shell {
    fn event(
        shell: &mut Shell,
        _callback: &WlCallback,
        _event: wl_callback::Event,
        _data: &NoteKept,
        _connection: &Connection,
        _handle: &QueueHandle<Shell>,
    ) {
        if let Begins::AfterNote { login } = shell.begins {
            shell.begins = Begins::Now { login };
        }
    }
}

impl Dispatch<WlCallback, DefaultTold> for Shell {
    fn event(
        shell: &mut Shell,
        _callback: &WlCallback,
        _event: wl_callback::Event,
        told: &DefaultTold,
        _connection: &Connection,
        _handle: &QueueHandle<Shell>,
    ) {
        shell.default_heard = told.0;
    }
}

impl Dispatch<BachWmPointerBindingV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmPointerBindingV1,
        event: bach_wm_pointer_binding_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let bach_wm_pointer_binding_v1::Event::Pressed = event {
            let leaving = shell
                .buttons_leaving
                .iter()
                .find(|bound| bound.proxy == *proxy)
                .map(|bound| bound.button.drag);
            if let Some(at) = shell.button_ids.get(&proxy.id()).copied() {
                shell.wm.button_pressed(at);
            } else if let Some(drag) = leaving {
                shell.wm.drag_wanted(drag);
            }
        }
    }
}

impl Dispatch<BachWmWorkspaceV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmWorkspaceV1,
        event: bach_wm_workspace_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(number) = shell.workspace_ids.get(&proxy.id()).copied() else {
            return;
        };
        if let bach_wm_workspace_v1::Event::ActivateRequested = event {
            shell.wm.workspace_requested(number);
        }
    }
}

fn boxed(mark: Option<Mark>) -> ((i32, i32), (u32, u32), u32) {
    let Some(Mark { rect, color }) = mark else {
        return Default::default();
    };
    let long = |side: i32| u32::try_from(side).unwrap_or(0);
    (
        (rect.x, rect.y),
        (long(rect.width), long(rect.height)),
        color,
    )
}

fn animates(manager: &BachWmV1, what: bach_wm_v1::Animation, pace: Option<Pace>) {
    match pace {
        None => manager.do_not_animate(what),
        Some(Pace::Spring { ms, bounce }) => manager.animate_with_spring(what, ms, bounce),
        Some(Pace::Curve { ms, ease }) => {
            let [x1, y1, x2, y2] = ease;
            manager.animate_with_curve(what, ms, x1, y1, x2, y2);
        }
    }
}

impl Dispatch<BachWmNodeV1, ()> for Shell {
    fn event(
        _: &mut Self,
        _: &BachWmNodeV1,
        _: <BachWmNodeV1 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<BachWmSwipeBindingV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &BachWmSwipeBindingV1,
        event: bach_wm_swipe_binding_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut swipes = shell.swipes.iter();
        let Some(of) = swipes.find(|one| one.proxy == *proxy).map(|one| one.of) else {
            return;
        };
        match event {
            bach_wm_swipe_binding_v1::Event::Began => match of {
                Swipes::Workspaces => shell.wm.swipe_began(),
                Swipes::Overview => shell.wm.overview_swipe_began(),
            },
            bach_wm_swipe_binding_v1::Event::Passed { msec, dx, dy } => {
                let after = Duration::from_millis(msec.into());
                shell.wm.swipe_passed(after, dx, dy);
            }
            bach_wm_swipe_binding_v1::Event::Moved { .. } => {}
            bach_wm_swipe_binding_v1::Event::Ended { cancelled } => {
                shell.wm.swipe_ended(cancelled != 0);
            }
        }
    }
}

#[cfg(test)]
mod tests;

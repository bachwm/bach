use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use bach_model::{Part, PlaceId, Point, Size, Spot, Turn};
use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_manager_v1::{
    self, ZxdgOutputManagerV1,
};
use smithay::reexports::wayland_protocols::xdg::xdg_output::zv1::server::zxdg_output_v1::ZxdgOutputV1;
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, Weak,
};
use smithay::utils::Transform;
use smithay::wayland::compositor::{
    SurfaceData, TraversalAction, with_states, with_surface_tree_downward,
};
use smithay::wayland::fractional_scale::{FractionalScaleHandler, with_fractional_scale};
use smithay::wayland::output::{
    OutputHandler, OutputManagerState, OutputUserData, WlOutputData, XdgOutputUserData,
};
use smithay::wayland::{Dispatch2, GlobalData, GlobalDispatch2};

use super::Server;
use super::drawn::{Onto, screen_transform, undoing};
use super::held::{Held, Kind};
use crate::counter;

pub const LINGER: Duration = Duration::from_secs(10);
pub const LINGERING: usize = 16;
pub const SCALE_UNIT: f64 = 120.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Lit {
    pub place: u64,
    pub port: String,
    pub called: String,
    pub millimetres: (u32, u32),
    pub width: i32,
    pub height: i32,
    pub refresh: i32,
    pub at: Point,
    pub size: Size,
    pub scale: u32,
    pub turn: Turn,
    pub flipped: bool,
}

impl Lit {
    pub(super) fn spot(&self) -> Spot {
        Spot {
            place: bach_model::PlaceId(self.place),
            at: self.at,
            size: self.size,
        }
    }

    fn same_monitor(&self, other: &Lit) -> bool {
        self.place == other.place
            && self.port == other.port
            && self.called == other.called
            && self.millimetres == other.millimetres
    }

    fn mode(&self) -> Mode {
        Mode {
            size: (self.width, self.height).into(),
            refresh: self.refresh,
        }
    }

    pub(super) fn transform(&self) -> Transform {
        told_turn(self.turn, self.flipped)
    }

    fn scale(&self) -> Scale {
        Scale::Fractional(f64::from(self.scale.max(1)) / SCALE_UNIT)
    }
}

pub(super) fn told_turn(turn: Turn, flipped: bool) -> Transform {
    undoing(screen_transform(turn, flipped))
}

struct Shown {
    lit: Lit,
    output: Output,
    global: GlobalId,
}

pub(super) struct Outputs {
    _manager: OutputManagerState,
    shown: Vec<Shown>,
    leaving: VecDeque<(GlobalId, Instant)>,
    entered: HashMap<(ObjectId, GlobalId), (Weak<WlSurface>, Output)>,
    bound: HashMap<ObjectId, Output>,
}

impl Outputs {
    pub(super) fn new(handle: &DisplayHandle) -> Outputs {
        Outputs {
            _manager: OutputManagerState::new_with_xdg_output::<Server>(handle),
            shown: Vec::new(),
            leaving: VecDeque::new(),
            entered: HashMap::new(),
            bound: HashMap::new(),
        }
    }

    fn show(
        &mut self,
        handle: &DisplayHandle,
        held: &mut Held<ClientId>,
        lit: &[Lit],
        now: Instant,
    ) {
        let (kept, gone): (Vec<Shown>, Vec<Shown>) = std::mem::take(&mut self.shown)
            .into_iter()
            .partition(|shown| lit.iter().any(|new| new.same_monitor(&shown.lit)));
        if !gone.is_empty() {
            held.forgets_outputs();
        }
        for shown in gone {
            shown.output.leave_all();
            handle.disable_global::<Server>(shown.global.clone());
            self.leaving.push_back((shown.global, now));
        }
        self.shown = kept;
        for new in lit {
            match self
                .shown
                .iter_mut()
                .find(|shown| shown.lit.same_monitor(new))
            {
                Some(shown) => {
                    if shown.lit != *new {
                        change(&shown.output, &shown.lit, new);
                        shown.lit = new.clone();
                    }
                }
                None => {
                    let output = made(new);
                    let global = output.create_global::<Server>(handle);
                    self.shown.push(Shown {
                        lit: new.clone(),
                        output,
                        global,
                    });
                }
            }
        }
        self.tidy(handle, now);
    }

    pub(super) fn tidy(&mut self, handle: &DisplayHandle, now: Instant) {
        while let Some((global, since)) = self.leaving.front() {
            let due = now.saturating_duration_since(*since) >= LINGER;
            if !due && self.leaving.len() <= LINGERING {
                break;
            }
            handle.remove_global::<Server>(global.clone());
            self.leaving.pop_front();
        }
    }

    fn scale_under(&self, x: f64, y: f64) -> Option<u32> {
        let under = |lit: &Lit| {
            let within = |start: i32, length: u32, at: f64| {
                at >= f64::from(start) && at < f64::from(start) + f64::from(length)
            };
            within(lit.at.x, lit.size.width, x) && within(lit.at.y, lit.size.height, y)
        };
        self.shown
            .iter()
            .find(|shown| under(&shown.lit))
            .or(self.shown.first())
            .map(|shown| shown.lit.scale)
    }

    fn told_scale(&self, place: PlaceId) -> Option<u32> {
        self.shown
            .iter()
            .find(|shown| shown.lit.place == place.0)
            .map(|shown| shown.lit.scale)
    }

    pub(super) fn scale_of(&self, place: PlaceId) -> Option<f64> {
        let scale = self.told_scale(place)?;
        Some(f64::from(scale.max(1)) / SCALE_UNIT)
    }

    pub(super) fn lit_of(&self, output: &Output) -> Option<&Lit> {
        let mut shown = self.shown.iter();
        shown
            .find(|shown| shown.output == *output)
            .map(|shown| &shown.lit)
    }

    fn spot_of(&self, output: &WlOutput) -> Option<Spot> {
        let output = Output::from_resource(output)?;
        self.shown
            .iter()
            .find(|shown| shown.output == output)
            .map(|shown| shown.lit.spot())
    }
}

fn prefers(root: &WlSurface, scale: u32) {
    with_surface_tree_downward(
        root,
        (),
        |_, _, ()| TraversalAction::DoChildren(()),
        |_, states, ()| prefers_alone(states, scale),
        |_, _, ()| true,
    );
}

fn prefers_alone(states: &SurfaceData, scale: u32) {
    let scale = f64::from(scale.max(1)) / SCALE_UNIT;
    with_fractional_scale(states, |told| told.set_preferred_scale(scale));
}

fn made(lit: &Lit) -> Output {
    let (wide, high) = lit.millimetres;
    let physical = PhysicalProperties {
        size: (
            i32::try_from(wide).unwrap_or(0),
            i32::try_from(high).unwrap_or(0),
        )
            .into(),
        subpixel: Subpixel::Unknown,
        make: lit.called.clone(),
        model: format!("place {}", lit.place),
        serial_number: String::new(),
    };
    let output = Output::new(lit.port.clone(), physical);
    output.change_current_state(
        Some(lit.mode()),
        Some(lit.transform()),
        Some(lit.scale()),
        Some((lit.at.x, lit.at.y).into()),
    );
    output
}

fn change(output: &Output, was: &Lit, now: &Lit) {
    let mode = (was.mode() != now.mode()).then(|| now.mode());
    let transform = (was.transform() != now.transform()).then(|| now.transform());
    let scale = (was.scale != now.scale).then(|| now.scale());
    let location = (was.at != now.at).then_some((now.at.x, now.at.y).into());
    output.change_current_state(mode, transform, scale, location);
    if mode.is_some() {
        output.delete_mode(was.mode());
    }
}

fn overlaps(lit: &Lit, at: Point, size: Size) -> bool {
    let reach = |start: i32, length: u32| i64::from(start) + i64::from(length);
    let across = i64::from(at.x) < reach(lit.at.x, lit.size.width)
        && i64::from(lit.at.x) < reach(at.x, size.width);
    let down = i64::from(at.y) < reach(lit.at.y, lit.size.height)
        && i64::from(lit.at.y) < reach(at.y, size.height);
    across && down && size.width > 0 && size.height > 0
}

impl Server {
    pub(super) fn tell_where(&mut self) {
        if self.outputs.shown.is_empty() && self.outputs.entered.is_empty() {
            return;
        }
        let mut wanted: HashMap<(ObjectId, GlobalId), (WlSurface, Output)> = HashMap::new();
        for drawn in self.shell.windows.drawn() {
            let on: Vec<&Shown> = self
                .outputs
                .shown
                .iter()
                .filter(|shown| {
                    let its_own = PlaceId(shown.lit.place) == drawn.on;
                    match drawn.part {
                        Part::Panel(_) => its_own,
                        Part::Window(_) | Part::Popup(_) => {
                            (its_own || !drawn.confined)
                                && overlaps(&shown.lit, drawn.at, drawn.size)
                        }
                    }
                })
                .collect();
            let told = on.iter().map(|shown| shown.lit.scale).max();
            let own = drawn.confined.then_some(drawn.on);
            let told = told.or_else(|| self.outputs.told_scale(own?));
            let Some(scale) = told else {
                continue;
            };
            let Some((root, _)) = self.root(drawn.part) else {
                continue;
            };
            with_surface_tree_downward(
                &root,
                (),
                |_, _, ()| TraversalAction::DoChildren(()),
                |surface, states, ()| {
                    prefers_alone(states, scale);
                    for shown in &on {
                        wanted.insert(
                            (surface.id(), shown.global.clone()),
                            (surface.clone(), shown.output.clone()),
                        );
                    }
                },
                |_, _, ()| true,
            );
        }
        for (panel, on) in self.undrawn_panels() {
            if let Some(scale) = self.outputs.told_scale(on) {
                prefers(&panel, scale);
            }
        }
        for (label, places) in self.labels_on() {
            let scales = places.into_iter();
            let scales = scales.filter_map(|place| self.outputs.told_scale(place));
            if let Some(scale) = scales.max() {
                prefers(&label, scale);
            }
        }
        for (face, spot) in self.faces_on() {
            let lit = self.outputs.shown.iter().map(|shown| &shown.lit);
            if let Some(lit) = lit.into_iter().find(|lit| lit.spot() == spot) {
                prefers(&face, lit.scale);
            }
        }
        let before = std::mem::take(&mut self.outputs.entered);
        let mut forgetting: HashMap<GlobalId, &Output> = HashMap::new();
        for (key, (surface, output)) in &before {
            if wanted.contains_key(key) {
                continue;
            }
            match surface.upgrade() {
                Ok(surface) => output.leave(&surface),
                Err(_) => {
                    forgetting.insert(key.1.clone(), output);
                }
            }
        }
        for output in forgetting.into_values() {
            output.cleanup();
        }
        for (key, (surface, output)) in wanted {
            if !before.contains_key(&key) {
                output.enter(&surface);
            }
            self.outputs
                .entered
                .insert(key, (surface.downgrade(), output));
        }
    }

    pub fn onto(
        &self,
        spot: Spot,
        (width, height): (i32, i32),
        turn: Turn,
        flipped: bool,
    ) -> Option<Onto> {
        if spot.size.width == 0 {
            return None;
        }
        let (seen, _) = counter::as_seen(turn, width, height);
        let scale = self
            .outputs
            .scale_of(spot.place)
            .unwrap_or_else(|| f64::from(seen) / f64::from(spot.size.width));
        Some(Onto {
            scale,
            turn,
            flipped,
            ..Onto::upright(width, height)
        })
    }

    pub(super) fn tell_scale_on(&self, place: PlaceId, surface: &WlSurface) {
        if let Some(scale) = self.outputs.told_scale(place) {
            prefers(surface, scale);
        }
    }

    pub(super) fn tell_pointer_scale(&self, surface: &WlSurface) {
        let spot = self.pointer_spot();
        if let Some(scale) = self.outputs.scale_under(spot.x, spot.y) {
            prefers(surface, scale);
        }
    }

    pub fn outputs(&mut self, lit: &[Lit]) {
        self.show_outputs(lit, Instant::now());
    }

    pub fn screens_and_outputs(&mut self, spots: Option<&[Spot]>, lit: Option<&[Lit]>) {
        if let Some(lit) = lit {
            self.outputs
                .show(&self.handle, &mut self.held, lit, Instant::now());
            self.bars_follow();
        }
        match spots {
            Some(spots) => self.stand_on(spots),
            None => self.panels_lose_their_screens(),
        }
        self.captures_follow();
        self.tell_where();
    }

    pub(super) fn show_outputs(&mut self, lit: &[Lit], now: Instant) {
        self.outputs.show(&self.handle, &mut self.held, lit, now);
        self.panels_lose_their_screens();
        self.bars_follow();
        self.captures_follow();
        self.tell_where();
    }

    pub fn spot_of(&self, output: &WlOutput) -> Option<Spot> {
        self.outputs.spot_of(output)
    }

    pub(super) fn shows_on_a_screen(&self) -> bool {
        !self.outputs.shown.is_empty()
    }

    pub(super) fn lit_output(&self, output: &WlOutput) -> Option<(PlaceId, Output)> {
        let output = Output::from_resource(output)?;
        Some((self.place_of(&output)?, output))
    }

    pub(super) fn output_of(&self, place: PlaceId) -> Option<Output> {
        let mut shown = self.outputs.shown.iter();
        shown
            .find(|shown| PlaceId(shown.lit.place) == place)
            .map(|shown| shown.output.clone())
    }

    pub(super) fn place_of(&self, output: &Output) -> Option<PlaceId> {
        let mut shown = self.outputs.shown.iter();
        shown
            .find(|shown| shown.output == *output)
            .map(|shown| PlaceId(shown.lit.place))
    }

    pub fn shown_outputs(&self) -> Vec<(Spot, Output)> {
        self.outputs
            .shown
            .iter()
            .map(|shown| (shown.lit.spot(), shown.output.clone()))
            .collect()
    }
}

impl FractionalScaleHandler for Server {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let spot = self.pointer_spot();
        let scale = self
            .panel_place(&surface)
            .and_then(|on| self.outputs.told_scale(on))
            .or_else(|| self.outputs.scale_under(spot.x, spot.y));
        with_states(&surface, |states| {
            let told = with_fractional_scale(states, |told| told.preferred_scale());
            if let (None, Some(scale)) = (told, scale) {
                prefers_alone(states, scale);
            }
        });
    }
}

impl OutputHandler for Server {
    fn output_bound(&mut self, output: Output, wl_output: WlOutput) {
        self.outputs.bound.insert(wl_output.id(), output);
        self.bars_follow();
    }
}

impl GlobalDispatch<WlOutput, WlOutputData> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<WlOutput>,
        data: &WlOutputData,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<WlOutput, Server>::bind(
            data, state, dhandle, client, resource, data_init,
        );
        state.made(client, Kind::Output);
    }

    fn can_view(client: Client, data: &WlOutputData) -> bool {
        GlobalDispatch2::<WlOutput, Server>::can_view(data, &client)
    }
}

impl GlobalDispatch<ZxdgOutputManagerV1, GlobalData> for Server {
    fn bind(
        state: &mut Server,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ZxdgOutputManagerV1>,
        data: &GlobalData,
        data_init: &mut DataInit<'_, Server>,
    ) {
        GlobalDispatch2::<ZxdgOutputManagerV1, Server>::bind(
            data, state, dhandle, client, resource, data_init,
        );
        state.made(client, Kind::Door);
    }

    fn can_view(client: Client, data: &GlobalData) -> bool {
        GlobalDispatch2::<ZxdgOutputManagerV1, Server>::can_view(data, &client)
    }
}

impl Dispatch<WlOutput, OutputUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlOutput,
        request: <WlOutput as Resource>::Request,
        data: &OutputUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        Dispatch2::<WlOutput, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &WlOutput,
        data: &OutputUserData,
    ) {
        Dispatch2::<WlOutput, Server>::destroyed(data, state, client.clone(), resource);
        state.outputs.bound.remove(&resource.id());
        state.held.gone(&client, Kind::Output);
    }
}

impl Dispatch<ZxdgOutputManagerV1, GlobalData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZxdgOutputManagerV1,
        request: zxdg_output_manager_v1::Request,
        data: &GlobalData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let made = matches!(
            request,
            zxdg_output_manager_v1::Request::GetXdgOutput { .. }
        );
        Dispatch2::<ZxdgOutputManagerV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
        if made {
            state.made(client, Kind::Output);
        }
    }

    fn destroyed(
        state: &mut Server,
        client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &ZxdgOutputManagerV1,
        data: &GlobalData,
    ) {
        Dispatch2::<ZxdgOutputManagerV1, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZxdgOutputV1, XdgOutputUserData> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZxdgOutputV1,
        request: <ZxdgOutputV1 as Resource>::Request,
        data: &XdgOutputUserData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        Dispatch2::<ZxdgOutputV1, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(
        state: &mut Server,
        client: smithay::reexports::wayland_server::backend::ClientId,
        resource: &ZxdgOutputV1,
        data: &XdgOutputUserData,
    ) {
        Dispatch2::<ZxdgOutputV1, Server>::destroyed(data, state, client.clone(), resource);
        state.held.gone(&client, Kind::Output);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::{Duration, Instant};

    use bach_model::{DeviceId, Point, Size, Turn};
    use smithay::reexports::wayland_server::Resource;
    use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;

    use super::super::lifecycle::server;
    use super::super::toplevels::events as messages;
    use super::super::toplevels::{App, name};
    use super::super::wire::{Wire, answered, answers, bind, error, globals, text, word, words};
    use super::super::{Server, held};
    use super::{LINGER, LINGERING, Lit};

    pub(in super::super) fn lit(place: u64, port: &str) -> Lit {
        Lit {
            place,
            port: String::from(port),
            called: format!("DEL-U2720Q-{place}"),
            millimetres: (600, 340),
            width: 1024,
            height: 768,
            refresh: 60_000,
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1024,
                height: 768,
            },
            scale: 120,
            turn: Turn::Upright,
            flipped: false,
        }
    }

    struct Client {
        wire: Wire,
        registry: u32,
    }

    impl Client {
        fn new(server: &mut Server) -> Client {
            let mut wire = Wire::new(server);
            let registry = wire.id();
            wire.send(1, 1, &words(&[registry]));
            Client { wire, registry }
        }

        fn outputs(&mut self, server: &mut Server) -> Vec<u32> {
            let events = self.wire.read(server);
            names(&events, self.registry, "wl_output")
        }

        fn bound(&mut self, name: u32, version: u32) -> u32 {
            let output = self.wire.id();
            self.wire
                .send(self.registry, 0, &bind(name, "wl_output", version, output));
            output
        }

        fn tells_sizes(&mut self, server: &mut Server) -> u32 {
            let events = self.wire.read(server);
            let name = names(&events, self.registry, "zxdg_output_manager_v1")[0];
            let door = self.wire.id();
            let asked = bind(name, "zxdg_output_manager_v1", 3, door);
            self.wire.send(self.registry, 0, &asked);
            door
        }

        fn sized(&mut self, door: u32, output: u32) -> u32 {
            let size = self.wire.id();
            self.wire.send(door, 1, &words(&[size, output]));
            size
        }
    }

    pub(in super::super) fn names(events: &[u8], registry: u32, interface: &str) -> Vec<u32> {
        globals(events, registry)
            .into_iter()
            .filter(|(_, found)| found == interface)
            .map(|(name, _)| name)
            .collect()
    }

    fn said(args: &[u8], at: usize) -> (String, usize) {
        let length = word(args, at) as usize;
        let said = String::from_utf8(args[at + 4..at + 4 + length - 1].to_vec()).unwrap();
        (said, at + 4 + length.div_ceil(4) * 4)
    }

    fn signed(args: &[u8], at: usize) -> i32 {
        i32::from_ne_bytes(args[at..at + 4].try_into().unwrap())
    }

    #[derive(Debug, Default, PartialEq)]
    struct Heard {
        geometry: Option<(i32, i32, i32, i32, String, String, i32)>,
        modes: Vec<(u32, i32, i32, i32)>,
        scale: Option<i32>,
        name: Option<String>,
        description: Option<String>,
        done: usize,
    }

    fn heard(events: &[u8], output: u32) -> Heard {
        let mut heard = Heard::default();
        for (object, opcode, args) in messages(events) {
            if object != output {
                continue;
            }
            match opcode {
                0 => {
                    let (make, at) = said(&args, 20);
                    let (model, at) = said(&args, at);
                    heard.geometry = Some((
                        signed(&args, 0),
                        signed(&args, 4),
                        signed(&args, 8),
                        signed(&args, 12),
                        make,
                        model,
                        signed(&args, at),
                    ));
                }
                1 => heard.modes.push((
                    word(&args, 0),
                    signed(&args, 4),
                    signed(&args, 8),
                    signed(&args, 12),
                )),
                2 => heard.done += 1,
                3 => heard.scale = Some(signed(&args, 0)),
                4 => heard.name = Some(said(&args, 0).0),
                5 => heard.description = Some(said(&args, 0).0),
                _ => {}
            }
        }
        heard
    }

    fn removed(events: &[u8], registry: u32) -> Vec<u32> {
        messages(events)
            .into_iter()
            .filter(|(object, opcode, _)| *object == registry && *opcode == 1)
            .map(|(_, _, args)| word(&args, 0))
            .collect()
    }

    #[test]
    fn each_lit_screen_is_one_output_that_tells_its_name_place_mode_and_scale() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        assert!(client.outputs(&mut server).is_empty());
        let mut second = lit(2, "HDMI-A-1");
        second.at = Point { x: 1024, y: 0 };
        server.outputs(&[lit(1, "DP-1"), second]);
        let found = client.outputs(&mut server);
        assert_eq!(found.len(), 2);
        let output = client.bound(found[1], 4);
        let events = client.wire.read(&mut server);
        let heard = heard(&events, output);
        assert_eq!(heard.name.as_deref(), Some("HDMI-A-1"));
        assert_eq!(
            heard.description.as_deref(),
            Some("DEL-U2720Q-2 - place 2 - HDMI-A-1")
        );
        assert_eq!(
            heard.geometry,
            Some((
                1024,
                0,
                600,
                340,
                String::from("DEL-U2720Q-2"),
                String::from("place 2"),
                0
            ))
        );
        assert_eq!(heard.modes, [(1, 1024, 768, 60_000)]);
        assert_eq!(heard.scale, Some(1));
        assert_eq!(heard.done, 1);
    }

    #[test]
    fn a_change_of_mode_scale_turn_or_spot_is_told_on_the_same_output() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        server.outputs(&[lit(1, "DP-1")]);
        let found = client.outputs(&mut server);
        let output = client.bound(found[0], 4);
        client.wire.read(&mut server);
        let mut changed = lit(1, "DP-1");
        changed.width = 800;
        changed.height = 600;
        changed.refresh = 75_000;
        changed.scale = 180;
        changed.turn = Turn::Right;
        changed.at = Point { x: 10, y: 20 };
        server.outputs(&[changed]);
        let events = client.wire.read(&mut server);
        assert!(names(&events, client.registry, "wl_output").is_empty());
        assert!(removed(&events, client.registry).is_empty());
        let heard = heard(&events, output);
        assert_eq!(heard.modes, [(1, 800, 600, 75_000)]);
        assert_eq!(heard.scale, Some(2));
        assert_eq!(
            heard.geometry.map(|seen| (seen.0, seen.1, seen.6)),
            Some((10, 20, 1))
        );
        assert_eq!(heard.done, 1);
        let shown = server.shown_outputs();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].1.modes().len(), 1);
    }

    #[test]
    fn nothing_is_told_when_the_screens_stay_as_they_were() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        server.outputs(&[lit(1, "DP-1")]);
        let found = client.outputs(&mut server);
        client.bound(found[0], 4);
        client.wire.read(&mut server);
        server.outputs(&[lit(1, "DP-1")]);
        assert!(client.wire.read(&mut server).is_empty());
    }

    #[test]
    fn another_monitor_in_a_place_is_another_output() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        server.outputs(&[lit(1, "DP-1")]);
        let first = client.outputs(&mut server);
        let mut other = lit(1, "DP-1");
        other.called = String::from("GSM-27GL850-9");
        server.outputs(&[other]);
        let events = client.wire.read(&mut server);
        assert_eq!(removed(&events, client.registry), first);
        let second = names(&events, client.registry, "wl_output");
        assert_eq!(second.len(), 1);
        assert_ne!(second, first);
    }

    #[test]
    fn an_app_that_binds_an_output_just_taken_away_is_answered_and_not_let_go() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        let now = Instant::now();
        server.show_outputs(&[lit(1, "DP-1")], now);
        let found = client.outputs(&mut server);
        server.show_outputs(&[], now);
        let output = client.bound(found[0], 4);
        let events = client.wire.read(&mut server);
        assert_eq!(error(&events), None);
        assert_eq!(heard(&events, output).name.as_deref(), Some("DP-1"));
        assert!(answers(&mut client.wire, &mut server));
        server.show_outputs(&[], now + LINGER - Duration::from_millis(1));
        let late = client.bound(found[0], 4);
        let events = client.wire.read(&mut server);
        assert_eq!(error(&events), None);
        assert_eq!(heard(&events, late).done, 1);
        server.show_outputs(&[], now + LINGER);
        assert!(server.outputs.leaving.is_empty());
        assert!(answers(&mut client.wire, &mut server));
    }

    #[test]
    fn an_app_asking_the_desktop_size_of_an_output_long_gone_is_answered() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        let now = Instant::now();
        server.show_outputs(&[lit(1, "DP-1")], now);
        let events = client.wire.read(&mut server);
        let found = names(&events, client.registry, "wl_output")[0];
        let manager = names(&events, client.registry, "zxdg_output_manager_v1")[0];
        let output = client.bound(found, 4);
        let door = client.wire.id();
        let mut asked = words(&[manager]);
        asked.extend(text("zxdg_output_manager_v1"));
        asked.extend(words(&[3, door]));
        client.wire.send(client.registry, 0, &asked);
        assert!(answered(&mut client.wire, &mut server));
        server.show_outputs(&[], now);
        server.show_outputs(&[], now + LINGER);
        assert!(server.outputs.leaving.is_empty());
        let xdg = client.wire.id();
        client.wire.send(door, 1, &words(&[xdg, output]));
        let events = client.wire.read(&mut server);
        assert_eq!(error(&events), None);
        assert!(answered(&mut client.wire, &mut server));
        assert_eq!(server.outputs.bound.len(), 1);
        client.wire.send(output, 0, &[]);
        assert!(answered(&mut client.wire, &mut server));
        assert!(server.outputs.bound.is_empty());
    }

    #[test]
    fn outputs_taken_away_wait_in_a_bounded_line() {
        let mut server = server();
        let now = Instant::now();
        for turn in 0..LINGERING * 3 {
            let port = format!("DP-{turn}");
            server.show_outputs(&[lit(1, &port)], now);
        }
        assert_eq!(server.outputs.leaving.len(), LINGERING);
        assert_eq!(server.outputs.shown.len(), 1);
    }

    #[test]
    fn the_output_of_an_app_tells_its_spot_on_the_desktop() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        let mut second = lit(2, "DP-2");
        second.at = Point { x: 1024, y: 0 };
        second.size = Size {
            width: 683,
            height: 512,
        };
        server.outputs(&[lit(1, "DP-1"), second.clone()]);
        let found = client.outputs(&mut server);
        client.bound(found[1], 4);
        client.wire.read(&mut server);
        let backend = server.handle.backend_handle();
        let mut apps = Vec::new();
        backend.with_all_clients(|app| apps.push(app));
        let mut ids = Vec::new();
        for app in apps {
            let _ = backend.with_all_objects_for(app, |object| {
                if object.interface().name == "wl_output" {
                    ids.push(object);
                }
            });
        }
        let resources: Vec<WlOutput> = ids
            .into_iter()
            .map(|id| WlOutput::from_id(&server.handle, id).unwrap())
            .collect();
        assert_eq!(resources.len(), 1);
        let spot = server.spot_of(&resources[0]).unwrap();
        assert_eq!(
            (spot.place.0, spot.at, spot.size),
            (2, second.at, second.size)
        );
        assert!(resources[0].is_alive());
        server.outputs(&[lit(1, "DP-1")]);
        assert_eq!(server.spot_of(&resources[0]), None);
    }

    #[test]
    fn the_desktop_size_an_output_tells_through_xdg_output_is_its_spot() {
        for (scale, turn, size) in [
            (120, Turn::Upright, (1024, 768)),
            (180, Turn::Upright, (683, 512)),
            (150, Turn::Right, (614, 819)),
            (240, Turn::Left, (384, 512)),
        ] {
            let mut server = server();
            let mut client = Client::new(&mut server);
            let mut shown = lit(1, "DP-1");
            shown.scale = scale;
            shown.turn = turn;
            server.outputs(&[shown]);
            let events = client.wire.read(&mut server);
            let output = names(&events, client.registry, "wl_output")[0];
            let manager = names(&events, client.registry, "zxdg_output_manager_v1")[0];
            let output = client.bound(output, 4);
            let door = client.wire.id();
            let mut asked = words(&[manager]);
            asked.extend(text("zxdg_output_manager_v1"));
            asked.extend(words(&[3, door]));
            client.wire.send(client.registry, 0, &asked);
            let xdg = client.wire.id();
            client.wire.send(door, 1, &words(&[xdg, output]));
            let events = client.wire.read(&mut server);
            let logical = messages(&events)
                .into_iter()
                .find(|(object, opcode, _)| *object == xdg && *opcode == 1)
                .map(|(_, _, args)| (signed(&args, 0), signed(&args, 4)));
            assert_eq!(logical, Some(size), "scale {scale}, turn {turn:?}");
            let place = bach_model::on_the_desktop(
                bach_model::Size {
                    width: 1024,
                    height: 768,
                },
                bach_model::Scale::new(scale).unwrap(),
                turn,
            );
            assert_eq!((place.width, place.height), (size.0 as u32, size.1 as u32));
        }
    }

    pub(in super::super) fn surface_told(events: &[u8], surface: u32) -> Vec<(u32, u32)> {
        messages(events)
            .into_iter()
            .filter(|(object, opcode, _)| *object == surface && *opcode <= 1)
            .map(|(_, opcode, args)| (opcode, word(&args, 0)))
            .collect()
    }

    fn spots(lit: &[Lit]) -> Vec<bach_model::Spot> {
        lit.iter().map(Lit::spot).collect()
    }

    #[test]
    fn a_window_is_told_which_output_it_stands_on_and_when_it_moves_to_another() {
        let mut server = server();
        let mut app = App::new(&mut server, &name("outputs-told"));
        let mut second = lit(2, "DP-2");
        second.at = Point { x: 1024, y: 0 };
        let both = [lit(1, "DP-1"), second.clone()];
        server.screens(&spots(&both));
        server.outputs(&both);
        let desk = &mut app.easel.desk;
        let events = desk.wire.read(&mut server);
        let found = names(&events, desk.registry, "wl_output");
        assert_eq!(found.len(), 2);
        let mut bound = Vec::new();
        for name in found {
            let output = desk.wire.id();
            desk.wire
                .send(desk.registry, 0, &bind(name, "wl_output", 4, output));
            bound.push(output);
        }
        let win = app.shows(&mut server, 100, 100);
        let events = app.easel.desk.wire.read(&mut server);
        let told = surface_told(&events, win.surface);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].0, 0);
        let first = told[0].1;
        assert!(bound.contains(&first));
        let kept = if bound[0] == first {
            vec![second]
        } else {
            vec![lit(1, "DP-1")]
        };
        server.screens(&spots(&kept));
        server.outputs(&kept);
        let events = app.easel.desk.wire.read(&mut server);
        let mut told = surface_told(&events, win.surface);
        told.sort();
        let other = *bound.iter().find(|output| **output != first).unwrap();
        assert_eq!(told, [(0, other), (1, first)]);
        server.screens(&[]);
        server.outputs(&[]);
        let events = app.easel.desk.wire.read(&mut server);
        assert_eq!(surface_told(&events, win.surface), [(1, other)]);
    }

    #[test]
    fn a_window_leaves_an_output_before_the_output_goes_and_enters_the_next_after_it() {
        let mut server = server();
        let mut app = App::new(&mut server, &name("outputs-left"));
        let mut second = lit(2, "DP-2");
        second.at = Point { x: 1024, y: 0 };
        let both = [lit(1, "DP-1"), second];
        server.screens(&spots(&both));
        server.outputs(&both);
        let desk = &mut app.easel.desk;
        let registry = desk.registry;
        let found = names(&desk.wire.read(&mut server), registry, "wl_output");
        let bound = [found[0], found[1]].map(|name| {
            let output = desk.wire.id();
            desk.wire
                .send(registry, 0, &bind(name, "wl_output", 4, output));
            output
        });
        let win = app.shows(&mut server, 100, 100);
        let events = app.easel.desk.wire.read(&mut server);
        let on = surface_told(&events, win.surface)[0].1;
        let here = bound.iter().position(|output| *output == on).unwrap();
        let there = 1 - here;
        let told = |app: &mut App| -> Vec<(u32, u32, u32)> {
            messages(&app.easel.desk.wire.take())
                .into_iter()
                .filter(|(from, _, _)| [win.surface, registry].contains(from))
                .map(|(from, opcode, args)| (from, opcode, word(&args, 0)))
                .collect()
        };
        let kept = &both[there..=there];
        server.screens_and_outputs(Some(&spots(kept)), Some(kept));
        server.flush().unwrap();
        assert_eq!(
            told(&mut app),
            [
                (win.surface, 1, bound[here]),
                (registry, 1, found[here]),
                (win.surface, 0, bound[there]),
            ]
        );
        server.screens_and_outputs(Some(&[]), Some(&[]));
        server.flush().unwrap();
        assert_eq!(
            told(&mut app),
            [(win.surface, 1, bound[there]), (registry, 1, found[there]),]
        );
    }

    #[test]
    fn a_window_sent_to_the_next_screen_by_its_keys_is_told_at_once_which_output_it_stands_on() {
        let mut server = server();
        let mut app = App::new(&mut server, &name("outputs-keyed"));
        let mut second = lit(2, "DP-2");
        second.at = Point { x: 1024, y: 0 };
        let both = [lit(1, "DP-1"), second];
        server.screens(&spots(&both));
        server.outputs(&both);
        let desk = &mut app.easel.desk;
        let events = desk.wire.read(&mut server);
        let mut bound = Vec::new();
        for found in names(&events, desk.registry, "wl_output") {
            let output = desk.wire.id();
            desk.wire
                .send(desk.registry, 0, &bind(found, "wl_output", 4, output));
            bound.push(output);
        }
        let win = app.shows(&mut server, 100, 100);
        let events = app.easel.desk.wire.read(&mut server);
        let first = surface_told(&events, win.surface)[0].1;
        let other = *bound.iter().find(|output| **output != first).unwrap();
        for (code, down) in [
            (125, true),
            (42, true),
            (106, true),
            (106, false),
            (42, false),
            (125, false),
        ] {
            server.key_from(DeviceId(1), code, down);
        }
        server.flush().unwrap();
        let mut told = surface_told(&app.easel.desk.wire.take(), win.surface);
        told.sort();
        assert_eq!(told, [(0, other), (1, first)]);
    }

    #[test]
    fn two_screens_that_swap_places_tell_a_window_that_stays_on_its_own_nothing() {
        let mut server = server();
        let mut app = App::new(&mut server, &name("outputs-swapped"));
        let mut second = lit(2, "DP-2");
        second.at = Point { x: 1024, y: 0 };
        let both = [lit(1, "DP-1"), second];
        server.screens(&spots(&both));
        server.outputs(&both);
        let desk = &mut app.easel.desk;
        let events = desk.wire.read(&mut server);
        for found in names(&events, desk.registry, "wl_output") {
            let output = desk.wire.id();
            desk.wire
                .send(desk.registry, 0, &bind(found, "wl_output", 4, output));
        }
        let win = app.shows(&mut server, 100, 100);
        let events = app.easel.desk.wire.read(&mut server);
        assert_eq!(surface_told(&events, win.surface).len(), 1);
        let mut swapped = both.clone();
        swapped[0].at = Point { x: 1024, y: 0 };
        swapped[1].at = Point { x: 0, y: 0 };
        server.screens_and_outputs(Some(&spots(&swapped)), Some(&swapped));
        server.flush().unwrap();
        let events = app.easel.desk.wire.take();
        assert_eq!(surface_told(&events, win.surface), []);
    }

    #[test]
    fn an_app_that_never_hands_back_an_output_stays_however_often_the_monitors_go() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        let door = client.tells_sizes(&mut server);
        let monitors = [1, 2, 3].map(|place| lit(place, &format!("DP-{place}")));
        for time in 1..=100 {
            server.outputs(&monitors);
            let found = client.outputs(&mut server);
            assert_eq!(found.len(), monitors.len(), "time {time}");
            for name in found {
                let output = client.bound(name, 2);
                client.sized(door, output);
            }
            assert!(answered(&mut client.wire, &mut server), "time {time}");
            server.outputs(&[]);
        }
    }

    #[test]
    fn an_app_that_hands_its_outputs_back_opens_them_as_often_as_it_likes() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        let door = client.tells_sizes(&mut server);
        server.outputs(&[lit(1, "DP-1")]);
        let found = client.outputs(&mut server);
        for _ in 0..held::OUTPUTS {
            let output = client.bound(found[0], 4);
            let size = client.sized(door, output);
            client.wire.send(size, 0, &[]);
            client.wire.send(output, 0, &[]);
        }
        assert!(answered(&mut client.wire, &mut server));
    }

    #[test]
    fn an_app_that_opens_an_output_again_and_again_is_let_go_unless_a_monitor_went() {
        let mut server = server();
        let mut client = Client::new(&mut server);
        server.outputs(&[lit(1, "DP-1"), lit(2, "DP-2")]);
        let found = client.outputs(&mut server);
        for _ in 0..held::OUTPUTS {
            client.bound(found[0], 4);
        }
        assert!(answered(&mut client.wire, &mut server));
        server.outputs(&[lit(1, "DP-1")]);
        for _ in 0..held::OUTPUTS {
            client.bound(found[0], 4);
        }
        assert!(answered(&mut client.wire, &mut server));
        server.outputs(&[lit(1, "DP-1"), lit(2, "DP-2")]);
        client.bound(found[0], 4);
        let events = client.wire.read(&mut server);
        assert!(error(&events).is_some());
    }
}

use std::collections::BTreeSet;

use bach_model::{PANELS, PlaceId, Point, Size, Spot};
use smithay::backend::renderer::gles::GlesTexture;

use super::drawing::on_software;
use super::hands::{BUTTON, ENTER, FOCUSED, Hand, Heard, LEFT, MOUSE};
use super::lifecycle::server;
use super::locking::Locker;
use super::outputs::Lit;
use super::outputs::tests::lit as monitor;
use super::panels::OWED;
use super::pictures::ends_clean;
use super::toplevels::{ACTIVATED, Win, heard_by};
use super::wire::{bind, error, globals, text, word, words};
use super::*;
use crate::backend::gpu::Drawing;
use crate::smooth::Loaded;

const SHELL: &str = "zwlr_layer_shell_v1";
const TOP: u32 = 1;
const LEFT_EDGE: u32 = 4;
const RIGHT_EDGE: u32 = 8;
const ACROSS: u32 = TOP | LEFT_EDGE | RIGHT_EDGE;
pub(super) const ALL: u32 = 15;
pub(super) const BACKGROUND: u32 = 0;
const UPPER: u32 = 2;
pub(super) const OVERLAY: u32 = 3;
const KEY: u32 = 3;
const SIZED: u32 = 0;
const ROLE: u32 = 0;
const CONSTRUCTED: u32 = 2;
const UNREADY: u32 = 0;

fn spot(place: u64, x: i32, width: u32, height: u32) -> Spot {
    Spot {
        place: PlaceId(place),
        at: Point { x, y: 0 },
        size: Size { width, height },
    }
}

fn lit(spot: Spot, scale: u32) -> Lit {
    Lit {
        at: spot.at,
        size: spot.size,
        scale,
        ..monitor(spot.place.0, &format!("DP-{}", spot.place.0))
    }
}

pub(super) fn one() -> Spot {
    spot(1, 0, 1280, 720)
}

pub(super) fn two() -> Spot {
    spot(2, 1280, 1000, 600)
}

pub(super) fn show(server: &mut Server, spots: &[Spot]) {
    let scales = [120, 180];
    let lit: Vec<Lit> = spots
        .iter()
        .map(|spot| lit(*spot, scales[spot.place.0 as usize - 1]))
        .collect();
    server.screens_and_outputs(Some(spots), Some(&lit));
}

pub(super) fn both() -> Server {
    let mut server = server();
    show(&mut server, &[one(), two()]);
    server
}

#[derive(Clone, Copy)]
pub(super) struct Asks {
    pub(super) layer: u32,
    pub(super) output: u32,
    pub(super) size: (u32, u32),
    pub(super) edges: u32,
    pub(super) zone: i32,
    pub(super) typing: u32,
}

const DAMAGE_BUFFER: u32 = 9;

pub(super) const BAR: Asks = Asks {
    layer: UPPER,
    output: 0,
    size: (0, 30),
    edges: ACROSS,
    zone: 30,
    typing: 0,
};

pub(super) const LAUNCHER: Asks = Asks {
    layer: UPPER,
    output: 0,
    size: (400, 200),
    edges: 0,
    zone: 0,
    typing: 1,
};

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) surface: u32,
    pub(super) role: u32,
}

pub(super) struct Shelf {
    pub(super) hand: Hand,
    shell: u32,
    pub(super) outputs: Vec<u32>,
}

impl Shelf {
    pub(super) fn new(server: &mut Server, what: &str) -> Shelf {
        let mut hand = Hand::new(server, what);
        let desk = &mut hand.app.easel.desk;
        let shell = desk.door(server, SHELL, 5);
        let registry = desk.wire.id();
        desk.wire.send(1, 1, &words(&[registry]));
        let found = globals(&desk.wire.read(server), registry);
        let outputs = found
            .iter()
            .filter(|(_, interface)| interface == "wl_output")
            .map(|(name, _)| {
                let output = desk.wire.id();
                desk.wire
                    .send(registry, 0, &bind(*name, "wl_output", 4, output));
                output
            })
            .collect();
        hand.heard(server);
        Shelf {
            hand,
            shell,
            outputs,
        }
    }

    pub(super) fn send(&mut self, object: u32, opcode: u32, args: &[u32]) {
        let wire = &mut self.hand.app.easel.desk.wire;
        wire.send(object, opcode, &words(args));
    }

    fn role(&mut self, surface: u32, asks: Asks) -> u32 {
        let wire = &mut self.hand.app.easel.desk.wire;
        let role = wire.id();
        let mut args = words(&[role, surface, asks.output, asks.layer]);
        args.extend(text("panel"));
        wire.send(self.shell, 0, &args);
        role
    }

    fn asks(&mut self, face: Face, asks: Asks) {
        self.send(face.role, 0, &[asks.size.0, asks.size.1]);
        self.send(face.role, 1, &[asks.edges]);
        self.send(face.role, 2, &[asks.zone as u32]);
        self.send(face.role, 4, &[asks.typing]);
    }

    fn opens(&mut self, asks: Asks) -> Face {
        self.opens_with(asks, |_, _| {})
    }

    fn opens_with(&mut self, asks: Asks, more: impl FnOnce(&mut Shelf, Face)) -> Face {
        let surface = self.hand.app.easel.surface();
        let role = self.role(surface, asks);
        let face = Face { surface, role };
        self.asks(face, asks);
        more(self, face);
        self.hand.app.easel.commit(surface);
        face
    }

    fn draws(&mut self, face: Face, width: u32, height: u32) {
        let picture = self.hand.app.picture(width, height);
        self.hand.app.easel.gives(face.surface, picture);
    }

    pub(super) fn shows(&mut self, server: &mut Server, asks: Asks) -> (Face, Heard) {
        self.shows_with(server, asks, |_, _| {})
    }

    pub(super) fn shows_with(
        &mut self,
        server: &mut Server,
        asks: Asks,
        more: impl FnOnce(&mut Shelf, Face),
    ) -> (Face, Heard) {
        let face = self.opens_with(asks, more);
        let heard = self.hand.heard(server);
        let (serial, width, height) = told(&heard, face)[0];
        self.send(face.role, 6, &[serial]);
        self.draws(face, width, height);
        (face, self.hand.heard(server))
    }
}

fn told(heard: &Heard, face: Face) -> Vec<(u32, u32, u32)> {
    heard
        .iter()
        .filter(|(from, opcode, _)| *from == face.role && *opcode == SIZED)
        .map(|(_, _, body)| (word(body, 0), word(body, 4), word(body, 8)))
        .collect()
}

fn sizes(heard: &Heard, face: Face) -> Vec<(u32, u32)> {
    told(heard, face)
        .into_iter()
        .map(|(_, width, height)| (width, height))
        .collect()
}

fn closed(heard: &Heard, face: Face) -> bool {
    heard
        .iter()
        .any(|(from, opcode, _)| *from == face.role && *opcode == 1)
}

pub(super) type Placed = (u32, (i32, i32), (f64, f64));

pub(super) fn placed(server: &Server, on: Spot) -> Vec<Placed> {
    server
        .shown_on(on)
        .iter()
        .filter_map(|picture| {
            let surface = picture.surface()?;
            let bounds = picture.bounds();
            Some((
                surface.id().protocol_id(),
                (picture.at.x, picture.at.y),
                (bounds.size.w, bounds.size.h),
            ))
        })
        .collect()
}

pub(super) fn on_screen(server: &Server, on: Spot) -> Vec<u32> {
    placed(server, on).iter().map(|(id, _, _)| *id).collect()
}

pub(super) fn typed(hand: &mut Hand, server: &mut Server) -> usize {
    hand.heard(server);
    server.key(30, true);
    server.key(30, false);
    let heard = hand.heard(server);
    hand.keyboard_heard(&heard, KEY).len()
}

pub(super) fn clicked(hand: &mut Hand, server: &mut Server) -> usize {
    hand.heard(server);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = hand.heard(server);
    hand.pointer_heard(&heard, BUTTON).len()
}

pub(super) fn states(heard: &Heard, win: Win) -> Vec<Vec<u32>> {
    heard_by(heard, win).states
}

#[test]
fn a_bar_is_told_its_size_stands_at_the_top_and_leaves_the_rest_to_the_windows() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-app");
    let win = app.app.shows(&mut server, 300, 200);
    app.heard(&mut server);
    assert_eq!(placed(&server, one())[0].1, (490, 260));
    let mut shelf = Shelf::new(&mut server, "panel-bar");
    let face = shelf.opens(BAR);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(1280, 30)]);
    assert_eq!(on_screen(&server, one()), [win.surface]);
    let serial = told(&heard, face)[0].0;
    shelf.send(face.role, 6, &[serial]);
    shelf.draws(face, 1280, 30);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), []);
    let heard = heard_by(&app.heard(&mut server), win);
    assert_eq!(heard.rooms, [(1280, 690)]);
    assert_eq!(
        placed(&server, one())
            .iter()
            .map(|(_, at, _)| *at)
            .collect::<Vec<_>>(),
        [(490, 260), (0, 0)]
    );
    app.shows(&mut server, 1280, 690);
    let at = placed(&server, one())[1].1;
    assert_eq!(at, (0, 30));
    shelf.send(face.role, 7, &[]);
    shelf.hand.heard(&mut server);
    let heard = heard_by(&app.heard(&mut server), win);
    assert_eq!(heard.rooms.last(), Some(&(1280, 720)));
    assert_eq!(server.windows().panels(), []);
    shelf.shows(&mut server, BAR);
    drop(app);
    ends_clean(shelf.hand.app.easel, server);
}

#[test]
fn a_launcher_has_the_keys_while_it_is_there_and_no_window_is_active_meanwhile() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-under");
    let win = app.shows(&mut server, 300, 200);
    assert_eq!(typed(&mut app, &mut server), 2);
    let mut shelf = Shelf::new(&mut server, "panel-launcher");
    let (face, heard) = shelf.shows(&mut server, LAUNCHER);
    let entered = shelf.hand.keyboard_heard(&heard, FOCUSED);
    assert_eq!(entered.len(), 1);
    assert_eq!(word(&entered[0], 4), face.surface);
    let heard = app.heard(&mut server);
    assert_eq!(states(&heard, win), [vec![0u32; 0]]);
    assert_eq!(placed(&server, one()).last().unwrap().1, (440, 260));
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    assert_eq!(typed(&mut app, &mut server), 0);
    let new = app.app.shows(&mut server, 200, 100);
    app.heard(&mut server);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    assert_eq!(
        on_screen(&server, one()).last(),
        Some(&face.surface),
        "the launcher stays over a window that opens"
    );
    shelf.send(face.role, 7, &[]);
    shelf.hand.heard(&mut server);
    let heard = app.heard(&mut server);
    assert_eq!(states(&heard, new), [vec![ACTIVATED]]);
    assert_eq!(typed(&mut app, &mut server), 2);
    assert_eq!(typed(&mut shelf.hand, &mut server), 0);
}

#[test]
fn a_panel_that_waits_for_a_click_has_the_keys_until_the_person_clicks_elsewhere() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-elsewhere");
    app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-clicked");
    let asks = Asks { typing: 2, ..BAR };
    let (_, heard) = shelf.shows(&mut server, asks);
    assert_eq!(shelf.hand.keyboard_heard(&heard, FOCUSED).len(), 0);
    server.pointer_to(600.0, 10.0);
    server.button(MOUSE, LEFT, true);
    server.button(MOUSE, LEFT, false);
    let heard = shelf.hand.heard(&mut server);
    let order: Vec<(u32, u32)> = heard
        .iter()
        .filter(|(from, opcode, _)| {
            (*from == shelf.hand.keyboard && *opcode == FOCUSED)
                || (*from == shelf.hand.pointer && *opcode == BUTTON)
        })
        .map(|(from, opcode, _)| (*from, *opcode))
        .collect();
    assert_eq!(
        order,
        [
            (shelf.hand.keyboard, FOCUSED),
            (shelf.hand.pointer, BUTTON),
            (shelf.hand.pointer, BUTTON)
        ]
    );
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    server.pointer_to(640.0, 400.0);
    assert_eq!(clicked(&mut app, &mut server), 2);
    assert_eq!(typed(&mut shelf.hand, &mut server), 0);
    assert_eq!(typed(&mut app, &mut server), 2);
    server.pointer_to(600.0, 10.0);
    clicked(&mut shelf.hand, &mut server);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    server.pointer_to(20.0, 700.0);
    clicked(&mut shelf.hand, &mut server);
    assert_eq!(typed(&mut app, &mut server), 2);
    assert!(server.windows().typed().is_none());
}

#[test]
fn a_panel_shows_only_on_the_screen_it_names_and_is_told_that_one() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panel-named");
    let scales = shelf
        .hand
        .app
        .easel
        .desk
        .door(&mut server, "wp_fractional_scale_manager_v1", 1);
    let output = shelf.outputs[1];
    let surface = shelf.hand.app.easel.surface();
    let paper = Asks {
        layer: BACKGROUND,
        output,
        size: (0, 0),
        edges: ALL,
        zone: -1,
        typing: 0,
    };
    let role = shelf.role(surface, paper);
    let face = Face { surface, role };
    let scale = shelf.hand.app.easel.desk.wire.id();
    shelf.send(scales, 1, &[scale, surface]);
    shelf.asks(face, paper);
    shelf.hand.app.easel.commit(surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(1000, 600)]);
    let scaled: Vec<u32> = heard
        .iter()
        .filter(|(from, _, _)| *from == scale)
        .map(|(_, _, body)| word(body, 0))
        .collect();
    assert_eq!(scaled, [180]);
    let serial = told(&heard, face)[0].0;
    shelf.send(role, 6, &[serial]);
    shelf.draws(face, 1400, 700);
    let heard = shelf.hand.heard(&mut server);
    let entered: Vec<u32> = heard
        .iter()
        .filter(|(from, opcode, _)| *from == surface && *opcode == 0)
        .map(|(_, _, body)| word(body, 0))
        .collect();
    assert_eq!(entered, [output]);
    assert!(on_screen(&server, one()).is_empty());
    assert_eq!(placed(&server, two()), [(surface, (0, 0), (1400.0, 700.0))]);
    let wide = Asks {
        layer: BACKGROUND,
        size: (2000, 720),
        zone: -1,
        output: shelf.outputs[0],
        ..BAR
    };
    let (other, _) = shelf.shows(&mut server, wide);
    assert_eq!(on_screen(&server, one()), [other.surface]);
    assert_eq!(on_screen(&server, two()), [surface]);
}

pub(super) fn taken_in(
    gpu: &mut Drawing,
    server: &Server,
    on: Spot,
    textures: &mut Textures<GlesTexture>,
) -> Vec<GlesTexture> {
    let onto = Onto::upright(on.size.width as i32, on.size.height as i32);
    let (pictures, elsewhere) = server.shown_beside(on);
    let readied = imported_beside(gpu.renderer(), &pictures, &elsewhere, textures, &onto);
    assert_eq!((readied.left_out, readied.complete), (None, true));
    textures.all().into_iter().cloned().collect()
}

pub(super) fn numbers(textures: &[GlesTexture]) -> BTreeSet<u32> {
    textures.iter().map(GlesTexture::tex_id).collect()
}

#[test]
fn two_screens_that_take_turns_upload_each_ones_panel_once() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panels-in-turns");
    let on = |output| Asks { output, ..BAR };
    let (first, second) = (on(shelf.outputs[0]), on(shelf.outputs[1]));
    let (left, _) = shelf.shows(&mut server, first);
    let (right, _) = shelf.shows(&mut server, second);
    assert_eq!(on_screen(&server, one()), [left.surface]);
    assert_eq!(on_screen(&server, two()), [right.surface]);
    let mut gpu = on_software();
    let mut textures = Textures::default();
    let alone = taken_in(&mut gpu, &server, one(), &mut textures);
    assert_eq!(alone.len(), 1);
    let both = taken_in(&mut gpu, &server, two(), &mut textures);
    assert_eq!(both.len(), 2);
    assert!(numbers(&both).is_superset(&numbers(&alone)));
    for on in [one(), two(), one()] {
        let now = taken_in(&mut gpu, &server, on, &mut textures);
        assert_eq!(numbers(&now), numbers(&both));
    }
    let loaded = |pictures, bytes| Loaded { pictures, bytes };
    assert_eq!(textures.takes_loaded(), loaded(2, (1280 + 1000) * 30 * 4));
    assert!(textures.takes_loading() > Duration::ZERO);
    shelf.draws(left, 1280, 30);
    shelf.hand.heard(&mut server);
    let anew = taken_in(&mut gpu, &server, one(), &mut textures);
    assert_eq!(anew.len(), 2);
    assert_eq!(numbers(&anew).difference(&numbers(&both)).count(), 1);
    assert_eq!(textures.takes_loaded(), loaded(1, 1280 * 30 * 4));
    shelf.send(right.role, 7, &[]);
    shelf.hand.heard(&mut server);
    assert!(on_screen(&server, two()).is_empty());
    let left_alone = taken_in(&mut gpu, &server, one(), &mut textures);
    assert_eq!(left_alone.len(), 1);
    assert!(numbers(&anew).is_superset(&numbers(&left_alone)));
}

#[test]
fn a_screen_lets_go_of_a_picture_that_another_screen_no_longer_shows() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panels-replaced");
    let on = |output| Asks { output, ..BAR };
    let (first, second) = (on(shelf.outputs[0]), on(shelf.outputs[1]));
    let (left, _) = shelf.shows(&mut server, first);
    let (right, _) = shelf.shows(&mut server, second);
    let mut gpu = on_software();
    let mut textures = Textures::default();
    let alone = taken_in(&mut gpu, &server, one(), &mut textures);
    let both = taken_in(&mut gpu, &server, two(), &mut textures);
    assert_eq!(both.len(), 2);
    shelf.draws(right, 1000, 30);
    shelf.hand.heard(&mut server);
    assert_eq!(on_screen(&server, one()), [left.surface]);
    assert_eq!(on_screen(&server, two()), [right.surface]);
    let now = taken_in(&mut gpu, &server, one(), &mut textures);
    assert_eq!(numbers(&now), numbers(&alone));
}

#[test]
fn a_screen_loads_only_what_changed_after_another_screen_drew_first() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panels-changed");
    let on = |output| Asks { output, ..BAR };
    let (first, second) = (on(shelf.outputs[0]), on(shelf.outputs[1]));
    shelf.shows(&mut server, first);
    let (right, _) = shelf.shows(&mut server, second);
    let mut gpu = on_software();
    let mut textures = Textures::default();
    taken_in(&mut gpu, &server, one(), &mut textures);
    let both = taken_in(&mut gpu, &server, two(), &mut textures);
    textures.takes_loaded();
    shelf.send(right.surface, DAMAGE_BUFFER, &[20, 0, 40, 30]);
    shelf.draws(right, 1000, 30);
    shelf.hand.heard(&mut server);
    for on in [one(), two(), one()] {
        let now = taken_in(&mut gpu, &server, on, &mut textures);
        assert_eq!(numbers(&now), numbers(&both));
    }
    let part = Loaded {
        pictures: 1,
        bytes: 40 * 30 * 4,
    };
    assert_eq!(textures.takes_loaded(), part);
}

#[test]
fn a_panel_whose_named_screen_goes_is_told_so_and_one_that_named_none_moves() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panel-goes");
    let bar = Asks {
        output: shelf.outputs[0],
        ..BAR
    };
    let (named, _) = shelf.shows(&mut server, bar);
    let (free, _) = shelf.shows(&mut server, BAR);
    assert_eq!(placed(&server, one())[1].1, (0, 30));
    show(&mut server, &[two()]);
    let heard = shelf.hand.heard(&mut server);
    assert!(closed(&heard, named));
    assert!(!closed(&heard, free));
    assert_eq!(sizes(&heard, named), []);
    assert_eq!(sizes(&heard, free), [(1000, 30)]);
    assert_eq!(server.windows().panels().len(), 1);
    assert_eq!(on_screen(&server, two()), [free.surface]);
    shelf.draws(named, 1280, 30);
    shelf.send(named.role, 0, &[0, 40]);
    shelf.hand.app.easel.commit(named.surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, named), []);
    assert_eq!(on_screen(&server, two()), [free.surface]);
    let gone = shelf.opens(bar);
    let heard = shelf.hand.heard(&mut server);
    assert!(closed(&heard, gone));
    assert_eq!(sizes(&heard, gone), []);
    show(&mut server, &[one(), two()]);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, named), []);
    assert!(on_screen(&server, one()).is_empty());
    shelf.send(named.role, 7, &[]);
    shelf.hand.app.easel.destroy(named.surface);
    shelf.hand.heard(&mut server);
    assert_eq!(server.said(), Vec::<String>::new());
    assert_eq!(server.clients(), 1);
}

#[test]
fn with_no_lit_screen_a_panel_waits_and_is_told_its_size_when_one_comes() {
    let mut server = server();
    show(&mut server, &[]);
    let mut shelf = Shelf::new(&mut server, "panel-dark");
    let face = shelf.opens(BAR);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), []);
    show(&mut server, &[two()]);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(1000, 30)]);
    assert!(!closed(&heard, face));
}

#[test]
fn a_panel_that_does_not_answer_is_told_only_so_many_sizes_and_then_the_newest() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panel-mute");
    let face = shelf.opens(BAR);
    let mut heard = shelf.hand.heard(&mut server);
    for width in 0..20 {
        show(&mut server, &[spot(1, 0, 800 + width, 600)]);
        heard.extend(shelf.hand.heard(&mut server));
    }
    let all = told(&heard, face);
    assert_eq!(all.len(), OWED);
    shelf.send(face.role, 6, &[all[2].0]);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(819, 30)]);
    show(&mut server, &[spot(1, 0, 900, 600)]);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(900, 30)]);
}

#[test]
fn a_panel_that_takes_its_picture_away_is_gone_and_may_come_back() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panel-back");
    let (face, _) = shelf.shows(&mut server, BAR);
    let free = |server: &Server| server.windows().free(PlaceId(1)).unwrap().size.height;
    assert_eq!(free(&server), 690);
    shelf.hand.app.easel.gives(face.surface, 0);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), []);
    assert_eq!(free(&server), 720);
    assert!(on_screen(&server, one()).is_empty());
    shelf.asks(face, BAR);
    shelf.hand.app.easel.commit(face.surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(sizes(&heard, face), [(1280, 30)]);
    let serial = told(&heard, face)[0].0;
    shelf.send(face.role, 6, &[serial]);
    shelf.draws(face, 1280, 30);
    shelf.hand.heard(&mut server);
    assert_eq!(free(&server), 690);
    assert_eq!(on_screen(&server, one()), [face.surface]);
}

#[test]
fn a_panel_made_against_the_protocol_costs_its_app_the_connection_and_nobody_else() {
    type Wrong = fn(&mut Shelf, &mut Server);
    let wrongs: [(&str, u32, Wrong); 4] = [
        ("two roles", ROLE, |shelf, server| {
            let face = shelf.opens(BAR);
            shelf.hand.heard(server);
            shelf.role(face.surface, BAR);
        }),
        ("a window", ROLE, |shelf, server| {
            let win = shelf.hand.app.window();
            shelf.hand.heard(server);
            shelf.role(win.surface, BAR);
        }),
        ("a picture first", CONSTRUCTED, |shelf, _| {
            let surface = shelf.hand.app.easel.surface();
            let picture = shelf.hand.app.picture(10, 10);
            shelf.hand.app.easel.attach(surface, picture);
            shelf.role(surface, BAR);
        }),
        ("a picture before its size", UNREADY, |shelf, server| {
            let face = shelf.opens(BAR);
            shelf.hand.heard(server);
            shelf.draws(face, 1280, 30);
        }),
    ];
    let mut server = both();
    let mut other = Shelf::new(&mut server, "panel-other");
    let (face, _) = other.shows(&mut server, BAR);
    for (at, (what, code, wrong)) in wrongs.into_iter().enumerate() {
        let mut shelf = Shelf::new(&mut server, &format!("panel-wrong-{at}"));
        wrong(&mut shelf, &mut server);
        let heard = shelf.hand.app.easel.desk.wire.read(&mut server);
        let said = error(&heard).unwrap_or_else(|| panic!("{what} was let through"));
        assert_eq!(said.0, code, "{what}: {said:?}");
        super::wire::hears_all(&mut server);
        assert_eq!(server.clients(), 1, "{what}");
        assert_eq!(on_screen(&server, one()), [face.surface], "{what}");
    }
}

#[test]
fn a_panel_with_a_nonsense_size_is_only_told_its_own_nonsense() {
    let mut server = both();
    let mut shelf = Shelf::new(&mut server, "panel-huge");
    let huge = Asks {
        size: (u32::MAX, u32::MAX),
        edges: TOP,
        zone: i32::MAX,
        ..BAR
    };
    let face = shelf.opens(huge);
    for sides in [[i32::MAX; 4], [i32::MIN; 4]] {
        shelf.send(face.role, 3, &sides.map(|side| side as u32));
        shelf.hand.app.easel.commit(face.surface);
    }
    shelf.hand.heard(&mut server);
    shelf.send(face.role, 0, &[0, 30]);
    shelf.send(face.role, 1, &[ACROSS]);
    shelf.hand.app.easel.commit(face.surface);
    shelf.hand.heard(&mut server);
    assert_eq!(server.clients(), 1);
    assert_eq!(
        server.windows().free(PlaceId(1)).unwrap().size,
        one().size,
        "nothing is taken by a panel without a picture"
    );
    assert_eq!(server.said(), Vec::<String>::new());
}

#[test]
fn the_app_that_opens_one_panel_too_many_is_told_why_and_let_go() {
    let mut server = both();
    let mut first = Shelf::new(&mut server, "panel-most");
    for _ in 0..PANELS / 2 {
        first.opens(BAR);
        first.hand.heard(&mut server);
    }
    let mut second = Shelf::new(&mut server, "panel-more");
    for _ in 0..PANELS / 2 {
        second.opens(BAR);
        second.hand.heard(&mut server);
    }
    assert_eq!(server.windows().panels().len(), PANELS);
    second.opens(BAR);
    let heard = second.hand.app.easel.desk.wire.read(&mut server);
    let said = error(&heard).unwrap().1;
    assert!(
        said.contains("256 bars, launchers and other panels"),
        "{said}"
    );
    super::wire::hears_all(&mut server);
    assert_eq!(server.windows().panels().len(), PANELS / 2);
}

#[test]
fn a_click_beside_what_an_overlay_shows_reaches_the_window_under_it() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-behind");
    app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-overlay");
    let whole = Asks {
        layer: OVERLAY,
        size: (0, 0),
        edges: ALL,
        ..LAUNCHER
    };
    let (face, _) = shelf.shows(&mut server, Asks { typing: 0, ..whole });
    server.pointer_to(640.0, 360.0);
    app.heard(&mut server);
    assert_eq!(clicked(&mut app, &mut server), 0);
    assert_eq!(clicked(&mut shelf.hand, &mut server), 2);
    let compositor = shelf.hand.app.easel.desk.compositor;
    let region = shelf.hand.app.easel.desk.wire.id();
    shelf.send(compositor, 1, &[region]);
    shelf.send(region, 1, &[600, 340, 20, 20]);
    shelf.send(face.surface, 5, &[region]);
    shelf.hand.app.easel.commit(face.surface);
    shelf.hand.heard(&mut server);
    let heard = app.heard(&mut server);
    assert_eq!(app.pointer_heard(&heard, ENTER).len(), 1);
    assert_eq!(clicked(&mut app, &mut server), 2);
    server.pointer_to(610.0, 350.0);
    app.heard(&mut server);
    assert_eq!(clicked(&mut app, &mut server), 0);
    assert_eq!(clicked(&mut shelf.hand, &mut server), 2);
}

fn overlay(server: &mut Server, shelf: &mut Shelf) -> Face {
    let whole = Asks {
        layer: OVERLAY,
        size: (0, 0),
        edges: ALL,
        typing: 0,
        ..LAUNCHER
    };
    shelf.shows(server, whole).0
}

fn region(shelf: &mut Shelf, parts: usize) -> u32 {
    let compositor = shelf.hand.app.easel.desk.compositor;
    let region = shelf.hand.app.easel.desk.wire.id();
    shelf.send(compositor, 1, &[region]);
    for _ in 0..parts {
        shelf.send(region, 1, &[0, 0, 1, 1]);
    }
    region
}

#[test]
fn an_overlay_with_more_than_64_parts_listens_everywhere() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-parts-behind");
    app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-parts");
    let face = overlay(&mut server, &mut shelf);
    for (parts, hears) in [(super::regions::PARTS, 0), (super::regions::PARTS + 1, 2)] {
        let region = region(&mut shelf, parts);
        shelf.send(face.surface, 5, &[region]);
        shelf.hand.app.easel.commit(face.surface);
        shelf.hand.heard(&mut server);
        server.pointer_to(640.0, 360.0);
        assert_eq!(clicked(&mut shelf.hand, &mut server), hears);
        assert_eq!(clicked(&mut app, &mut server), 2 - hears);
    }
}

#[test]
fn a_child_of_an_overlay_that_listens_nowhere_hears_its_own_clicks() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-child-behind");
    app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-child");
    let tree = shelf
        .hand
        .app
        .easel
        .desk
        .door(&mut server, "wl_subcompositor", 1);
    let face = overlay(&mut server, &mut shelf);
    let nowhere = region(&mut shelf, 0);
    shelf.send(face.surface, 5, &[nowhere]);
    let child = shelf.hand.app.easel.surface();
    let role = shelf.hand.app.easel.desk.wire.id();
    shelf.send(tree, 1, &[role, child, face.surface]);
    shelf.send(role, 1, &[620, 340]);
    shelf.send(role, 5, &[]);
    shelf.hand.app.easel.commit(face.surface);
    shelf.hand.heard(&mut server);
    let hears = |shelf: &mut Shelf, app: &mut Hand, server: &mut Server, at: f64| {
        server.pointer_to(at, 360.0);
        (clicked(&mut shelf.hand, server), clicked(app, server))
    };
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 640.0), (0, 2));
    let picture = shelf.hand.app.picture(40, 40);
    shelf.hand.app.easel.gives(child, picture);
    shelf.hand.heard(&mut server);
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 640.0), (2, 0));
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 610.0), (0, 2));
    shelf.send(role, 1, &[600, 340]);
    shelf.hand.app.easel.commit(child);
    shelf.hand.app.easel.commit(face.surface);
    shelf.hand.heard(&mut server);
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 610.0), (2, 0));
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 650.0), (0, 2));
    let part = region(&mut shelf, 1);
    shelf.send(child, 5, &[part]);
    shelf.hand.app.easel.commit(child);
    shelf.hand.heard(&mut server);
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 610.0), (0, 2));
    shelf.send(child, 5, &[0]);
    shelf.hand.app.easel.commit(child);
    shelf.hand.heard(&mut server);
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 610.0), (2, 0));
    shelf.send(role, 0, &[]);
    shelf.hand.heard(&mut server);
    assert_eq!(hears(&mut shelf, &mut app, &mut server, 610.0), (0, 2));
}

#[test]
fn a_child_that_sticks_out_of_its_bar_hears_the_clicks_there_too() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-below-bar");
    let mut shelf = Shelf::new(&mut server, "panel-sticks-out");
    let desk = &mut shelf.hand.app.easel.desk;
    let tree = desk.door(&mut server, "wl_subcompositor", 1);
    let (face, _) = shelf.shows(&mut server, BAR);
    app.heard(&mut server);
    app.shows(&mut server, 1000, 600);
    let child = shelf.hand.app.easel.surface();
    let role = shelf.hand.app.easel.desk.wire.id();
    shelf.send(tree, 1, &[role, child, face.surface]);
    shelf.send(role, 1, &[600, 20]);
    let picture = shelf.hand.app.picture(40, 200);
    shelf.hand.app.easel.gives(child, picture);
    shelf.hand.app.easel.commit(face.surface);
    shelf.hand.heard(&mut server);
    for (x, y, hears) in [
        (610.0, 25.0, 2),
        (610.0, 150.0, 2),
        (660.0, 150.0, 0),
        (610.0, 230.0, 0),
    ] {
        server.pointer_to(x, y);
        assert_eq!(clicked(&mut shelf.hand, &mut server), hears, "{x} {y}");
        assert_eq!(clicked(&mut app, &mut server), 2 - hears, "{x} {y}");
    }
}

#[test]
fn a_bar_that_goes_with_its_monitor_takes_no_room_on_the_next_one_there() {
    let mut server = server();
    show(&mut server, &[one()]);
    let mut app = Hand::new(&mut server, "panel-next-monitor");
    let win = app.shows(&mut server, 800, 590);
    app.heard(&mut server);
    let mut shelf = Shelf::new(&mut server, "panel-old-monitor");
    let named = Asks {
        output: shelf.outputs[0],
        ..BAR
    };
    let (bar, _) = shelf.shows(&mut server, named);
    app.heard(&mut server);
    let spot = spot(1, 0, 1000, 600);
    let mut other = lit(spot, 120);
    other.called = String::from("GSM-27GL850-9");
    server.screens_and_outputs(Some(&[spot]), Some(&[other]));
    assert!(closed(&shelf.hand.heard(&mut server), bar));
    let asked = heard_by(&app.heard(&mut server), win).sizes;
    assert!(asked.iter().all(|size| *size == (0, 0)), "{asked:?}");
    let free = server.windows().free(PlaceId(1)).unwrap();
    assert_eq!(free.size.height, 600);
    assert_eq!(server.windows().broken(), None);
}

fn crowded(server: &mut Server) -> (Hand, Win, Shelf) {
    let spot = spot(1, 0, 1000, 600);
    server.screens_and_outputs(Some(&[spot]), Some(&[lit(spot, 120)]));
    let mut app = Hand::new(server, "panel-crowded-app");
    let win = app.shows(server, 800, 500);
    let mut shelf = Shelf::new(server, "panel-crowded");
    let output = shelf.outputs[0];
    shelf.shows(server, Asks { output, ..BAR });
    let greedy = Asks {
        output,
        size: (0, 300),
        edges: 2 | LEFT_EDGE | RIGHT_EDGE,
        zone: 300,
        ..BAR
    };
    shelf.shows(server, greedy);
    app.heard(server);
    let free = server.windows().free(PlaceId(1)).unwrap();
    assert_eq!(free.size.height, 570);
    (app, win, shelf)
}

fn asked_for_no_size(app: &mut Hand, server: &mut Server, win: Win) {
    let asked = heard_by(&app.heard(server), win).sizes;
    assert!(asked.iter().all(|size| *size == (0, 0)), "{asked:?}");
    let free = server.windows().free(PlaceId(1)).unwrap();
    assert_eq!(free.size.height, 600);
}

#[test]
fn panels_that_lose_their_output_together_make_no_window_smaller_on_the_way() {
    let mut server = server();
    let (mut app, win, mut shelf) = crowded(&mut server);
    let mut other = lit(spot(1, 0, 1000, 600), 120);
    other.called = String::from("GSM-27GL850-9");
    server.screens_and_outputs(None, Some(&[other]));
    asked_for_no_size(&mut app, &mut server, win);
    let heard = shelf.hand.heard(&mut server);
    let closed = heard
        .iter()
        .filter(|(_, opcode, body)| *opcode == 1 && body.is_empty());
    assert_eq!(closed.count(), 2);
}

#[test]
fn panels_that_leave_with_their_app_make_no_window_smaller_on_the_way() {
    let mut server = server();
    let (mut app, win, shelf) = crowded(&mut server);
    drop(shelf);
    super::wire::hears_all(&mut server);
    assert_eq!(server.clients(), 1);
    asked_for_no_size(&mut app, &mut server, win);
}

#[test]
fn a_panel_is_told_no_size_of_a_screen_that_is_gone() {
    let mut server = server();
    show(&mut server, &[one()]);
    let mut shelf = Shelf::new(&mut server, "panel-last-screen");
    let named = Asks {
        output: shelf.outputs[0],
        ..BAR
    };
    let (bar, _) = shelf.shows(&mut server, named);
    let whole = Asks {
        size: (0, 0),
        edges: ALL,
        typing: 0,
        ..LAUNCHER
    };
    let (free, _) = shelf.shows(&mut server, whole);
    server.screens_and_outputs(Some(&[]), Some(&[]));
    let heard = shelf.hand.heard(&mut server);
    assert!(closed(&heard, bar) && !closed(&heard, free));
    assert_eq!(sizes(&heard, free), []);
    show(&mut server, &[one()]);
    assert_eq!(sizes(&shelf.hand.heard(&mut server), free), [(1280, 720)]);
}

#[test]
fn a_launcher_closed_by_a_change_of_the_outputs_alone_gives_the_keys_back_at_once() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-output-behind");
    let win = app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-output");
    let asks = Asks {
        output: shelf.outputs[1],
        ..LAUNCHER
    };
    let focus = |server: &Server| server.keyboard_focus().unwrap().id().protocol_id();
    let another = |called: &str| {
        let mut other = lit(two(), 180);
        other.called = String::from(called);
        [lit(one(), 120), other]
    };
    let (face, _) = shelf.shows(&mut server, asks);
    assert_eq!(focus(&server), face.surface);
    server.screens_and_outputs(None, Some(&another("GSM-27GL850-9")));
    assert_eq!(focus(&server), win.surface);
    assert!(closed(&shelf.hand.heard(&mut server), face));
}

#[test]
fn a_locked_session_shows_no_panel_and_gives_it_no_keys() {
    let mut server = both();
    server.offers_lock();
    let mut shelf = Shelf::new(&mut server, "panel-locked");
    let (bar, _) = shelf.shows(&mut server, BAR);
    let (face, _) = shelf.shows(&mut server, LAUNCHER);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    assert_eq!(on_screen(&server, one()), [bar.surface, face.surface]);
    let locker = Locker::new(&mut server, "panel-locker");
    assert!(on_screen(&server, one()).is_empty());
    assert_eq!(typed(&mut shelf.hand, &mut server), 0);
    server.pointer_to(600.0, 10.0);
    assert_eq!(clicked(&mut shelf.hand, &mut server), 0);
    drop(locker);
    super::wire::hears_all(&mut server);
    assert!(on_screen(&server, one()).is_empty());
}

#[test]
fn super_shift_q_closes_no_window_while_a_launcher_has_the_keys() {
    let (shift, logo, q) = (42, 125, 16);
    let press = |server: &mut Server| {
        for code in [logo, shift, q] {
            server.key(code, true);
        }
        for code in [q, shift, logo] {
            server.key(code, false);
        }
    };
    let asked = |heard: &Heard, win: Win| {
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == win.top && *opcode == 1)
            .count()
    };
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-not-closed");
    let win = app.shows(&mut server, 300, 200);
    let mut shelf = Shelf::new(&mut server, "panel-closer");
    let (face, _) = shelf.shows(&mut server, LAUNCHER);
    app.heard(&mut server);
    press(&mut server);
    assert_eq!(asked(&app.heard(&mut server), win), 0);
    shelf.send(face.role, 7, &[]);
    shelf.hand.heard(&mut server);
    press(&mut server);
    assert_eq!(asked(&app.heard(&mut server), win), 1);
}

#[test]
fn windows_placed_anew_after_a_fault_keep_the_panels_and_the_room_they_leave() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-rebuilt");
    app.heard(&mut server);
    let mut shelf = Shelf::new(&mut server, "panel-kept");
    let bar = Asks {
        output: shelf.outputs[1],
        ..BAR
    };
    shelf.shows(&mut server, bar);
    shelf.shows(&mut server, BAR);
    server.pointer_to(1500.0, 300.0);
    let (near, _) = shelf.shows(&mut server, BAR);
    assert!(on_screen(&server, two()).contains(&near.surface));
    app.shows(&mut server, 300, 200);
    let before = (placed(&server, one()), placed(&server, two()));
    let panels = server.windows().panels().to_vec();
    server.rebuilds();
    assert_eq!((placed(&server, one()), placed(&server, two())), before);
    assert_eq!(server.windows().panels(), panels);
    assert_eq!(server.windows().broken(), None);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told_any(&heard), 0);
}

fn told_any(heard: &Heard) -> usize {
    let layer = |(_, opcode, body): &&(u32, u32, Vec<u8>)| *opcode == SIZED && body.len() == 12;
    heard.iter().filter(layer).count()
}

#[test]
fn a_new_window_takes_the_keys_from_a_clicked_panel() {
    let mut server = both();
    let mut app = Hand::new(&mut server, "panel-newer");
    app.heard(&mut server);
    let mut shelf = Shelf::new(&mut server, "panel-older");
    shelf.shows(&mut server, Asks { typing: 2, ..BAR });
    server.pointer_to(600.0, 10.0);
    clicked(&mut shelf.hand, &mut server);
    assert_eq!(typed(&mut shelf.hand, &mut server), 2);
    app.shows(&mut server, 300, 200);
    assert_eq!(typed(&mut app, &mut server), 2);
    assert_eq!(typed(&mut shelf.hand, &mut server), 0);
}

#[test]
fn a_bar_that_holds_the_screens_on_does_so_also_under_a_window_that_covers_it() {
    let mut server = both();
    server.offers_idle();
    let mut app = Hand::new(&mut server, "panel-video");
    app.heard(&mut server);
    let mut shelf = Shelf::new(&mut server, "panel-awake");
    let maker = shelf
        .hand
        .app
        .easel
        .desk
        .door(&mut server, "zwp_idle_inhibit_manager_v1", 1);
    let face = shelf.opens(BAR);
    let inhibitor = shelf.hand.app.easel.desk.wire.id();
    shelf.send(maker, 1, &[inhibitor, face.surface]);
    let heard = shelf.hand.heard(&mut server);
    assert!(!server.holds_screens_on(&[one(), two()]));
    let serial = told(&heard, face)[0].0;
    shelf.send(face.role, 6, &[serial]);
    shelf.draws(face, 2000, 30);
    shelf.hand.heard(&mut server);
    assert!(server.holds_screens_on(&[one()]));
    assert!(!server.holds_screens_on(&[two()]));
    let video = app.shows(&mut server, 1280, 720);
    server.windows_follow(
        |windows| {
            let mut laid = windows.standing();
            for at in laid.at.values_mut() {
                *at = Point { x: 0, y: 0 };
            }
            windows.lay(laid)
        },
        Vec::new(),
    );
    assert_eq!(on_screen(&server, one()), [face.surface, video.surface]);
    assert!(server.holds_screens_on(&[one()]));
    shelf.send(face.role, 7, &[]);
    shelf.hand.heard(&mut server);
    assert!(!server.holds_screens_on(&[one()]));
}

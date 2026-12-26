use std::os::unix::net::UnixStream;
use std::time::Duration;

use bach_model::{PlaceId, Point, Size, Spot, WindowId};

use super::hands::{FOCUSED, Hand};
use super::lifecycle::{said_goodbye_to, server};
use super::outputs::tests::{lit as output, names, surface_told};
use super::toplevels::{ACTIVATED, App, Heard as Told, Win, events, lit, name};
use super::wire::{Wire, bind, error, globals, hears_all, word, words};
use super::*;

const GLOBAL: &str = "bach_wm_v1";

const STOP: u32 = 0;
const DESTROY: u32 = 1;
pub(super) const MANAGE_FINISH: u32 = 2;
pub(super) const MANAGE_DIRTY: u32 = 3;
pub(super) const RENDER_FINISH: u32 = 4;

const UNAVAILABLE: u32 = 0;
const FINISHED: u32 = 1;
pub(super) const MANAGE_START: u32 = 2;
pub(super) const RENDER_START: u32 = 3;
pub(super) const WINDOW: u32 = 4;
pub(super) const OUTPUT: u32 = 5;
pub(super) const SEAT: u32 = 6;

const CLOSE: u32 = 1;
const GET_NODE: u32 = 2;
pub(super) const PROPOSE: u32 = 3;
pub(super) const HIDE: u32 = 4;
pub(super) const SHOW: u32 = 5;
const FULLSCREEN: u32 = 6;
const INFORM_MAXIMIZED: u32 = 8;
const INFORM_UNMAXIMIZED: u32 = 9;
const INFORM_RESIZE_START: u32 = 10;
const INFORM_RESIZE_END: u32 = 11;
const SET_TILED: u32 = 12;

const CLOSED: u32 = 0;
const DIMENSIONS: u32 = 2;
const APP_ID: u32 = 3;
const TITLE: u32 = 4;
const PARENT: u32 = 5;
const FULLSCREEN_REQUESTED: u32 = 8;

const SET_MAXIMIZED: u32 = 9;

pub(super) const SET_POSITION: u32 = 1;
pub(super) const PLACE_TOP: u32 = 2;
const PLACE_BOTTOM: u32 = 3;
const PLACE_ABOVE: u32 = 4;
const PLACE_BELOW: u32 = 5;

pub(super) const REMOVED: u32 = 0;
pub(super) const POSITION: u32 = 1;
const OUTPUT_DIMENSIONS: u32 = 2;

pub(super) const FOCUS: u32 = 1;
pub(super) const CLEAR_FOCUS: u32 = 2;

pub(super) const SEQUENCE: u32 = 0;
pub(super) const LATE: u32 = 1;
const INVALID_DIMENSIONS: u32 = 2;
const INVALID_EDGES: u32 = 4;
const NODE_EXISTS: u32 = 0;

pub(super) type Heard = Vec<(u32, u32, Vec<u8>)>;

pub(super) struct Wm {
    pub(super) wire: Wire,
    pub(super) manager: u32,
}

fn connect(server: &mut Server, manager: bool) -> (Wire, u32, Vec<(u32, String)>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    if manager {
        server.welcome_manager(ours).unwrap();
    } else {
        server.welcome(ours).unwrap();
    }
    connect_on(server, theirs)
}

fn connect_on(server: &mut Server, theirs: UnixStream) -> (Wire, u32, Vec<(u32, String)>) {
    theirs
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let mut wire = Wire {
        socket: theirs,
        next: 2,
    };
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let found = globals(&wire.read(server), registry);
    (wire, registry, found)
}

pub(super) fn ended_after(wire: &mut Wire, server: &mut Server) -> (Vec<u8>, bool) {
    hears_all(server);
    let _ = server.flush();
    wire.ended()
}

impl Wm {
    pub(super) fn binds(server: &mut Server) -> (Wm, Heard) {
        let found = connect(server, true);
        Wm::binds_with(server, found, 1)
    }

    pub(super) fn binds_as(server: &mut Server, version: u32) -> (Wm, Heard) {
        let found = connect(server, true);
        Wm::binds_with(server, found, version)
    }

    pub(super) fn binds_on(server: &mut Server, theirs: UnixStream) -> (Wm, Heard) {
        let found = connect_on(server, theirs);
        Wm::binds_with(server, found, 1)
    }

    fn binds_with(
        server: &mut Server,
        (mut wire, registry, found): (Wire, u32, Vec<(u32, String)>),
        version: u32,
    ) -> (Wm, Heard) {
        let (name, _) = found
            .iter()
            .find(|(_, interface)| interface == GLOBAL)
            .unwrap();
        let manager = wire.id();
        wire.send(registry, 0, &bind(*name, GLOBAL, version, manager));
        let heard = events(&wire.read(server));
        (Wm { wire, manager }, heard)
    }

    pub(super) fn heard(&mut self, server: &mut Server) -> Heard {
        events(&self.wire.read(server))
    }

    pub(super) fn finish(&mut self, server: &mut Server, opcode: u32) -> Heard {
        self.wire.send(self.manager, opcode, &[]);
        self.heard(server)
    }

    pub(super) fn says(&self, heard: &Heard, opcode: u32) -> usize {
        heard
            .iter()
            .filter(|(from, code, _)| *from == self.manager && *code == opcode)
            .count()
    }

    pub(super) fn made(&self, heard: &Heard, opcode: u32) -> Vec<u32> {
        heard
            .iter()
            .filter(|(from, code, _)| *from == self.manager && *code == opcode)
            .map(|(_, _, body)| word(body, 0))
            .collect()
    }

    pub(super) fn node(&mut self, window: u32) -> u32 {
        let node = self.wire.id();
        self.wire.send(window, GET_NODE, &words(&[node]));
        node
    }
}

pub(super) fn of(heard: &Heard, object: u32, opcode: u32) -> Vec<Vec<u8>> {
    heard
        .iter()
        .filter(|(from, code, _)| *from == object && *code == opcode)
        .map(|(_, _, body)| body.clone())
        .collect()
}

pub(super) fn text_of(body: &[u8]) -> Option<String> {
    let length = word(body, 0) as usize;
    if length == 0 {
        return None;
    }
    Some(String::from_utf8(body[4..4 + length - 1].to_vec()).unwrap())
}

fn titled(app: &mut App, win: Win, title: &str) {
    app.easel
        .desk
        .wire
        .send(win.top, 2, &super::wire::text(title));
}

fn redraws(app: &mut App, server: &mut Server, win: Win, (width, height): (u32, u32)) {
    let heard = app.hears(server, win);
    assert_eq!(heard.sizes, [(width, height)]);
    let serial = *heard.serials.last().unwrap();
    app.acks(win, serial);
    app.claims(win, width, height);
    app.easel.commit(win.surface);
}

fn one_window(server: &mut Server) -> (App, Win) {
    server.screens(&lit(1920, 1080));
    let mut app = App::new(server, &name("wm-app"));
    let win = app.shows(server, 640, 480);
    titled(&mut app, win, "notes");
    app.easel.desk.wire.read(server);
    (app, win)
}

fn sizes_told(app: &mut App, server: &mut Server, win: Win) -> Vec<(u32, u32)> {
    app.hears(server, win).sizes
}

#[test]
fn only_the_window_manager_sees_the_global() {
    let mut server = server();
    let (_, _, plain) = connect(&mut server, false);
    assert!(!plain.iter().any(|(_, interface)| interface == GLOBAL));
    let (_, _, manager) = connect(&mut server, true);
    assert!(manager.iter().any(|(_, interface)| interface == GLOBAL));
}

#[test]
fn a_window_manager_that_takes_control_hears_the_seat_the_screens_and_the_open_windows() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (wm, heard) = Wm::binds(&mut server);
    assert!(server.wm.in_control());
    assert_eq!(wm.made(&heard, SEAT).len(), 1);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(outputs.len(), 1);
    let position = &of(&heard, outputs[0], POSITION)[0];
    assert_eq!((word(position, 0), word(position, 4)), (0, 0));
    let size = &of(&heard, outputs[0], OUTPUT_DIMENSIONS)[0];
    assert_eq!((word(size, 0), word(size, 4)), (1920, 1080));
    let windows = wm.made(&heard, WINDOW);
    assert_eq!(windows.len(), 1);
    let title = of(&heard, windows[0], TITLE);
    assert_eq!(text_of(&title[0]).as_deref(), Some("notes"));
    assert_eq!(text_of(&of(&heard, windows[0], APP_ID)[0]), None);
    assert_eq!(word(&of(&heard, windows[0], PARENT)[0], 0), 0);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    let last = heard.last().unwrap();
    assert_eq!((last.0, last.1), (wm.manager, MANAGE_START));
}

#[test]
fn a_full_round_sizes_the_app_then_places_and_stacks_the_window() {
    let mut server = server();
    const POINTER_LEAVE: u32 = 2;
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let seat = wm.made(&heard, SEAT)[0];
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    let heard = wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    redraws(&mut app, &mut server, win, (800, 600));
    let heard = wm.heard(&mut server);
    let told = of(&heard, window, DIMENSIONS);
    assert_eq!(told.len(), 1);
    assert_eq!((word(&told[0], 0), word(&told[0], 4)), (800, 600));
    assert_eq!(wm.says(&heard, RENDER_START), 1);

    let node = wm.node(window);
    wm.wire.send(node, SET_POSITION, &words(&[100, 50]));
    wm.wire.send(node, PLACE_TOP, &[]);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(of(&heard, seat, POINTER_LEAVE).len(), 1);
    let id = server.wm.rounds().stack()[0];
    assert_eq!(
        server.wm.rounds().shown(),
        [(
            id,
            Point { x: 100, y: 50 },
            Size {
                width: 800,
                height: 600
            }
        )]
    );
}

#[test]
fn the_render_round_waits_at_most_two_hundred_milliseconds_for_the_app() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    let heard = wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    server.wm.clock = 200;
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    let told = of(&heard, window, DIMENSIONS);
    assert_eq!((word(&told[0], 0), word(&told[0], 4)), (640, 480));
}

#[test]
fn a_render_wish_in_the_manage_round_drops_the_window_manager_and_safe_mode_keeps_its_size() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(sizes_told(&mut app, &mut server, win), [(800, 600)]);
    server.wm.clock = 200;
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = wm.finish(&mut server, MANAGE_DIRTY);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    wm.wire.send(window, HIDE, &[]);
    let (bytes, ended) = ended_after(&mut wm.wire, &mut server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, SEQUENCE, "{said}");
    assert!(ended);
    assert!(!server.wm.in_control());
    assert!(
        server
            .said()
            .iter()
            .any(|line| line.contains("let its window manager go"))
    );
    assert_eq!(server.farewells(), []);
    assert_eq!(sizes_told(&mut app, &mut server, win), [(800, 600)]);
}

fn node_wish_in_the_manage_round(opcode: u32, other: Option<usize>) {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-node-wish"));
    app.shows(&mut server, 100, 100);
    app.shows(&mut server, 100, 100);
    app.easel.desk.wire.read(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    let nodes: Vec<u32> = windows.iter().map(|window| wm.node(*window)).collect();
    let args = other
        .map(|other| words(&[nodes[other]]))
        .unwrap_or_default();
    wm.wire.send(nodes[0], opcode, &args);
    let (bytes, ended) = ended_after(&mut wm.wire, &mut server);
    let (code, said) = error(&bytes).unwrap();
    assert_eq!(code, SEQUENCE, "{said}");
    assert!(ended);
    assert!(!server.wm.in_control());
}

#[test]
fn a_node_wish_in_the_manage_round_drops_the_window_manager_whatever_the_node() {
    node_wish_in_the_manage_round(PLACE_TOP, None);
    node_wish_in_the_manage_round(PLACE_BOTTOM, None);
    node_wish_in_the_manage_round(PLACE_ABOVE, Some(1));
    node_wish_in_the_manage_round(PLACE_BELOW, Some(1));
    node_wish_in_the_manage_round(PLACE_ABOVE, Some(0));
    node_wish_in_the_manage_round(PLACE_BELOW, Some(0));
}

#[test]
fn a_node_wish_while_the_apps_redraw_drops_the_window_manager() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let node = wm.node(window);
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    let heard = wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    wm.wire.send(node, PLACE_TOP, &[]);
    let (bytes, _) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(error(&bytes).map(|(code, _)| code), Some(SEQUENCE));
    assert!(!server.wm.in_control());
}

#[test]
fn an_apps_wish_made_before_a_window_manager_takes_over_comes_with_its_first_round() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    app.easel.desk.wire.send(win.top, 11, &words(&[0]));
    app.easel.desk.wire.read(&mut server);
    let (wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    assert_eq!(of(&heard, window, FULLSCREEN_REQUESTED).len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

#[test]
fn a_round_not_finished_within_a_second_drops_the_window_manager() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, _) = Wm::binds(&mut server);
    server.dispatch().unwrap();
    assert!(server.wm.in_control());
    server.wm.clock = 1000;
    let bytes = wm.wire.read(&mut server);
    assert_eq!(error(&bytes).map(|(code, _)| code), Some(LATE));
    assert!(!server.wm.in_control());
    drop(wm);
    hears_all(&mut server);
    assert_eq!(server.clients(), 1);
}

#[test]
fn a_size_not_greater_than_zero_drops_the_window_manager() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire
        .send(window, PROPOSE, &words(&[800, (-5i32).cast_unsigned()]));
    let (bytes, _) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(
        error(&bytes).map(|(code, _)| code),
        Some(INVALID_DIMENSIONS)
    );
    assert!(!server.wm.in_control());
}

#[test]
fn a_second_window_manager_is_told_unavailable_and_changes_nothing() {
    let mut server = server();
    let (_first, _) = Wm::binds(&mut server);
    let (mut second, heard) = Wm::binds(&mut server);
    assert_eq!(heard.len(), 1);
    assert_eq!(second.says(&heard, UNAVAILABLE), 1);
    second.wire.send(second.manager, MANAGE_FINISH, &[]);
    assert!(second.heard(&mut server).is_empty());
    assert!(server.wm.in_control());
}

#[test]
fn a_window_manager_that_stops_is_told_finished_and_another_can_take_over() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    let heard = first.finish(&mut server, STOP);
    assert_eq!(first.says(&heard, FINISHED), 1);
    assert!(!server.wm.in_control());
    first.wire.send(first.manager, DESTROY, &[]);
    first.heard(&mut server);
    let (second, heard) = Wm::binds(&mut server);
    assert_eq!(second.made(&heard, WINDOW).len(), 1);
    assert_eq!(second.says(&heard, MANAGE_START), 1);
}

fn by_hand(server: &mut Server) -> Wm {
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.welcome_manager_by_hand(ours).unwrap();
    Wm::binds_on(server, theirs).0
}

#[test]
fn a_window_manager_that_breaks_another_rule_gets_a_line_that_calls_it_the_window_manager() {
    let nonsense = "it sent something that is no valid request";
    let unknown = "it broke a rule of wl_display (error 0)";
    for (object, body, why) in [
        (999, Vec::new(), nonsense),
        (2, bind(999, GLOBAL, 1, 40), unknown),
    ] {
        for binds in [|server: &mut Server| Wm::binds(server).0, by_hand] {
            let mut server = server();
            server.screens(&lit(1920, 1080));
            let mut wm = binds(&mut server);
            wm.wire.send(object, 0, &body);
            ended_after(&mut wm.wire, &mut server);
            assert!(!server.wm.in_control());
            said_goodbye_to(&mut server, "the window manager", why);
            assert_eq!(server.said(), Vec::<String>::new());
        }
    }
}

#[test]
fn a_window_manager_run_by_hand_that_breaks_a_round_is_said_once() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut wm = by_hand(&mut server);
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    ended_after(&mut wm.wire, &mut server);
    assert!(!server.wm.in_control());
    assert_eq!(server.said().len(), 1);
    assert_eq!(server.farewells(), []);
}

#[test]
fn a_window_manager_that_disconnects_leaves_the_session_to_bach() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (wm, _) = Wm::binds(&mut server);
    drop(wm);
    server.dispatch().unwrap();
    assert!(!server.wm.in_control());
    assert_eq!(server.wm.rounds().broken(), None);
}

#[test]
fn a_closed_window_is_told_closed_and_its_object_is_then_ignored() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let node = wm.node(window);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.easel.destroy(win.top);
    app.easel.desk.wire.read(&mut server);
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, window, CLOSED).len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    wm.wire.send(window, PROPOSE, &words(&[0, 0]));
    wm.wire.send(window, CLOSE, &[]);
    wm.wire.send(node, SET_POSITION, &words(&[1, 1]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert!(server.wm.in_control());
}

#[test]
fn nodes_restack_like_rivers_above_and_below() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-stack"));
    let wins: Vec<Win> = (0..3).map(|_| app.shows(&mut server, 100, 100)).collect();
    let _ = wins;
    app.easel.desk.wire.read(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    let nodes: Vec<u32> = windows.iter().map(|window| wm.node(*window)).collect();
    let ids = server.wm.rounds().stack().to_vec();
    let (a, b, c) = (ids[0], ids[1], ids[2]);
    let (na, nb, nc) = (nodes[0], nodes[1], nodes[2]);
    wm.finish(&mut server, MANAGE_FINISH);
    let mut order = |wm: &mut Wm, node: u32, opcode: u32, other: Option<u32>| -> Vec<WindowId> {
        let args = other.map(|other| words(&[other])).unwrap_or_default();
        wm.wire.send(node, opcode, &args);
        wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
        wm.finish(&mut server, RENDER_FINISH);
        let stack = server.wm.rounds().stack().to_vec();
        wm.finish(&mut server, MANAGE_FINISH);
        stack
    };
    assert_eq!(order(&mut wm, na, PLACE_ABOVE, Some(nc)), [b, c, a]);
    assert_eq!(order(&mut wm, na, PLACE_ABOVE, Some(nb)), [b, a, c]);
    assert_eq!(order(&mut wm, nb, PLACE_ABOVE, Some(na)), [a, b, c]);
    assert_eq!(order(&mut wm, nc, PLACE_BELOW, Some(na)), [c, a, b]);
    assert_eq!(order(&mut wm, nc, PLACE_BELOW, Some(nb)), [a, c, b]);
    assert_eq!(order(&mut wm, nb, PLACE_BELOW, Some(nc)), [a, b, c]);
    assert_eq!(order(&mut wm, na, PLACE_TOP, None), [b, c, a]);
    assert_eq!(order(&mut wm, na, PLACE_BOTTOM, None), [a, b, c]);
    assert_eq!(order(&mut wm, nb, PLACE_ABOVE, Some(nb)), [a, b, c]);
}

#[test]
fn the_keyboard_goes_where_the_window_manager_says() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(seat, FOCUS, &words(&[window]));
    wm.finish(&mut server, MANAGE_FINISH);
    let id = server.wm.rounds().stack()[0];
    assert_eq!(server.wm.rounds().keyboard(), Some(id));
    wm.finish(&mut server, RENDER_FINISH);
    wm.wire.send(wm.manager, MANAGE_DIRTY, &[]);
    wm.heard(&mut server);
    wm.wire.send(seat, CLEAR_FOCUS, &[]);
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(server.wm.rounds().keyboard(), None);
}

#[test]
fn a_second_node_for_one_window_is_a_protocol_error() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.node(window);
    wm.node(window);
    let (bytes, ended) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(error(&bytes).map(|(code, _)| code), Some(NODE_EXISTS));
    assert!(ended);
    assert!(!server.wm.in_control());
}

#[test]
fn a_new_title_and_an_apps_wish_for_fullscreen_come_with_the_next_manage_round() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    titled(&mut app, win, "draft");
    app.easel.desk.wire.send(win.top, 11, &words(&[0]));
    app.easel.desk.wire.read(&mut server);
    let heard = wm.heard(&mut server);
    assert_eq!(
        text_of(&of(&heard, window, TITLE)[0]).as_deref(),
        Some("draft")
    );
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(of(&heard, window, FULLSCREEN_REQUESTED).len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);

    wm.wire.send(window, FULLSCREEN, &[]);
    wm.wire.send(window, PROPOSE, &words(&[1920, 1080]));
    wm.finish(&mut server, MANAGE_FINISH);
    let configured = app.easel.desk.wire.read(&mut server);
    let configure = events(&configured)
        .into_iter()
        .find(|(from, code, _)| *from == win.top && *code == 0)
        .unwrap();
    let states = &configure.2[12..];
    assert!(states.chunks(4).any(|state| word(state, 0) == 2));
}

#[test]
fn asking_for_a_round_brings_one_with_nothing_new() {
    let mut server = server();
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = wm.finish(&mut server, MANAGE_DIRTY);
    assert_eq!(heard.len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

#[test]
fn a_screen_that_leaves_is_told_removed() {
    let mut server = server();
    server.screens(&[
        Spot {
            place: PlaceId(1),
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1920,
                height: 1080,
            },
        },
        Spot {
            place: PlaceId(2),
            at: Point { x: 1920, y: 0 },
            size: Size {
                width: 1280,
                height: 1024,
            },
        },
    ]);
    let (mut wm, heard) = Wm::binds(&mut server);
    let outputs = wm.made(&heard, OUTPUT);
    assert_eq!(outputs.len(), 2);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    server.screens(&lit(1920, 1080));
    let heard = wm.heard(&mut server);
    assert_eq!(of(&heard, outputs[1], REMOVED).len(), 1);
    assert!(of(&heard, outputs[0], POSITION).is_empty());
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
}

const MANAGER_STOP: u32 = STOP;
const DIMENSIONS_HINT: u32 = 1;
const MAXIMIZE_REQUESTED: u32 = 6;
const UNMAXIMIZE_REQUESTED: u32 = 7;
const EXIT_FULLSCREEN_REQUESTED: u32 = 9;

impl Wm {
    fn binds_again(&mut self, server: &mut Server) -> Heard {
        let registry = self.wire.id();
        self.wire.send(1, 1, &words(&[registry]));
        let found = globals(&self.wire.read(server), registry);
        let (name, _) = found
            .iter()
            .find(|(_, interface)| interface == GLOBAL)
            .unwrap();
        let manager = self.wire.id();
        self.wire
            .send(registry, 0, &bind(*name, GLOBAL, 1, manager));
        self.manager = manager;
        self.heard(server)
    }
}

#[test]
fn a_node_of_an_earlier_binding_is_ignored_after_the_same_client_binds_again() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let old = wm.made(&heard, WINDOW)[0];
    let old_node = wm.node(old);
    wm.finish(&mut server, MANAGER_STOP);
    let heard = wm.binds_again(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    wm.wire.send(old_node, PLACE_TOP, &[]);
    wm.wire.send(old_node, SET_POSITION, &words(&[5, 5]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert!(server.wm.in_control());
}

#[test]
fn a_second_node_for_a_closed_window_is_ignored() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.node(window);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.easel.destroy(win.top);
    app.easel.desk.wire.read(&mut server);
    wm.heard(&mut server);
    wm.node(window);
    wm.finish(&mut server, MANAGE_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert!(server.wm.in_control());
}

#[test]
fn a_replacement_window_manager_that_wants_the_same_size_gets_it_to_the_app() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut first, heard) = Wm::binds(&mut server);
    let window = first.made(&heard, WINDOW)[0];
    first.wire.send(window, PROPOSE, &words(&[800, 600]));
    first.finish(&mut server, MANAGE_FINISH);
    assert_eq!(sizes_told(&mut app, &mut server, win), [(800, 600)]);
    first.finish(&mut server, MANAGER_STOP);
    assert_eq!(sizes_told(&mut app, &mut server, win), [(0, 0)]);
    let (mut second, heard) = Wm::binds(&mut server);
    let window = second.made(&heard, WINDOW)[0];
    second.wire.send(window, PROPOSE, &words(&[800, 600]));
    let heard = second.finish(&mut server, MANAGE_FINISH);
    assert_eq!(second.says(&heard, RENDER_START), 0);
    let told = app.hears(&mut server, win);
    assert_eq!(told.sizes, [(800, 600)]);
    app.acks(win, *told.serials.last().unwrap());
    app.claims(win, 800, 600);
    app.easel.commit(win.surface);
    let heard = second.heard(&mut server);
    assert_eq!(second.says(&heard, RENDER_START), 1);
}

#[test]
fn only_a_commit_after_the_resize_is_acknowledged_ends_the_redraw_wait() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    let told = app.hears(&mut server, win);
    assert_eq!(told.sizes, [(800, 600)]);
    app.easel.commit(win.surface);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    app.acks(win, *told.serials.last().unwrap());
    app.claims(win, 800, 600);
    app.easel.commit(win.surface);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    let dimensions = of(&heard, window, DIMENSIONS);
    assert_eq!(
        (word(&dimensions[0], 0), word(&dimensions[0], 4)),
        (800, 600)
    );
}

#[test]
fn the_last_of_an_apps_opposite_wishes_is_the_one_told() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    for (first, second) in [(12, 11), (11, 12), (10, 9), (9, 10)] {
        for opcode in [first, second] {
            let args = if opcode == 11 {
                words(&[0])
            } else {
                Vec::new()
            };
            app.easel.desk.wire.send(win.top, opcode, &args);
        }
        app.easel.desk.wire.read(&mut server);
        wm.finish(&mut server, MANAGE_FINISH);
        let heard = wm.finish(&mut server, RENDER_FINISH);
        assert_eq!(wm.says(&heard, MANAGE_START), 1, "{first} {second}");
        let told = |opcode| of(&heard, window, opcode).len();
        let expected = match second {
            11 => (FULLSCREEN_REQUESTED, EXIT_FULLSCREEN_REQUESTED),
            12 => (EXIT_FULLSCREEN_REQUESTED, FULLSCREEN_REQUESTED),
            9 => (MAXIMIZE_REQUESTED, UNMAXIMIZE_REQUESTED),
            _ => (UNMAXIMIZE_REQUESTED, MAXIMIZE_REQUESTED),
        };
        assert_eq!(
            (told(expected.0), told(expected.1)),
            (1, 0),
            "{first} {second} {heard:?}"
        );
    }
}

fn chain_loses_its_middle(unmapped: bool) {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-chain"));
    let a = app.shows(&mut server, 100, 100);
    let b = app.shows(&mut server, 100, 100);
    let c = app.shows(&mut server, 100, 100);
    app.easel.desk.wire.send(b.top, 1, &words(&[a.top]));
    app.easel.desk.wire.send(c.top, 1, &words(&[b.top]));
    app.easel.desk.wire.read(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    let (wa, wc) = (windows[0], windows[2]);
    assert_eq!(word(&of(&heard, wc, PARENT)[0], 0), windows[1]);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    if unmapped {
        app.easel.gives(b.surface, 0);
    } else {
        app.easel.destroy(b.top);
    }
    app.easel.desk.wire.read(&mut server);
    let mut parents = Vec::new();
    let mut heard = wm.heard(&mut server);
    for _ in 0..3 {
        parents.extend(of(&heard, wc, PARENT));
        if wm.says(&heard, MANAGE_START) == 0 {
            break;
        }
        wm.finish(&mut server, MANAGE_FINISH);
        heard = wm.finish(&mut server, RENDER_FINISH);
    }
    assert_eq!(parents.len(), 1, "unmapped {unmapped}");
    assert_eq!(word(&parents[0], 0), wa, "unmapped {unmapped}");
}

#[test]
fn a_window_whose_parent_closes_or_unmaps_is_told_its_new_parent() {
    chain_loses_its_middle(false);
    chain_loses_its_middle(true);
}

#[test]
fn a_stacking_wish_naming_a_window_closed_during_the_render_round_is_ignored() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-closed-node"));
    app.shows(&mut server, 100, 100);
    app.shows(&mut server, 100, 100);
    let c = app.shows(&mut server, 100, 100);
    app.easel.desk.wire.read(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let windows = wm.made(&heard, WINDOW);
    let nodes: Vec<u32> = windows.iter().map(|window| wm.node(*window)).collect();
    let ids = server.wm.rounds().stack().to_vec();
    wm.finish(&mut server, MANAGE_FINISH);
    app.easel.destroy(c.top);
    app.easel.desk.wire.read(&mut server);
    wm.wire.send(nodes[0], PLACE_ABOVE, &words(&[nodes[2]]));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(server.wm.rounds().stack(), [ids[0], ids[1]]);
}

#[test]
fn size_hints_committed_before_the_first_picture_are_told() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-hints"));
    let win = app.window();
    app.easel.desk.wire.send(win.top, 8, &words(&[300, 200]));
    app.easel.commit(win.surface);
    app.easel.desk.wire.read(&mut server);
    let (wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let hint = &of(&heard, window, DIMENSIONS_HINT)[0];
    assert_eq!((word(hint, 0), word(hint, 4)), (300, 200));
}

#[test]
fn a_window_is_told_once_its_app_has_said_what_it_is_and_with_all_it_said() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let dialog = app.window();
    app.easel.desk.wire.read(&mut server);
    assert!(wm.heard(&mut server).is_empty());
    titled(&mut app, dialog, "Open File");
    let wire = &mut app.easel.desk.wire;
    wire.send(dialog.top, 3, &super::wire::text("editor"));
    wire.send(dialog.top, 1, &words(&[win.top]));
    wire.send(dialog.top, 8, &words(&[300, 200]));
    wire.send(dialog.top, 11, &words(&[0]));
    wire.read(&mut server);
    assert!(wm.heard(&mut server).is_empty());
    app.easel.commit(dialog.surface);
    app.easel.desk.wire.read(&mut server);
    let heard = wm.heard(&mut server);
    let told = wm.made(&heard, WINDOW);
    assert_eq!(told.len(), 1);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    let title = &of(&heard, told[0], TITLE)[0];
    assert_eq!(text_of(title).as_deref(), Some("Open File"));
    let app_id = &of(&heard, told[0], APP_ID)[0];
    assert_eq!(text_of(app_id).as_deref(), Some("editor"));
    assert_eq!(word(&of(&heard, told[0], PARENT)[0], 0), window);
    let hint = &of(&heard, told[0], DIMENSIONS_HINT)[0];
    assert_eq!((word(hint, 0), word(hint, 4)), (300, 200));
    assert_eq!(of(&heard, told[0], FULLSCREEN_REQUESTED).len(), 1);
}

#[test]
fn a_window_is_told_with_what_its_app_said_at_the_first_commit_whatever_round_is_open() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    let dialog = app.window();
    titled(&mut app, dialog, "Open File");
    app.easel.desk.wire.send(dialog.top, SET_MAXIMIZED, &[]);
    app.easel.commit(dialog.surface);
    titled(&mut app, dialog, "Loading");
    app.easel.desk.wire.read(&mut server);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    let told = wm.made(&heard, WINDOW);
    assert_eq!(told.len(), 1);
    let titles = |heard: &Heard| -> Vec<Option<String>> {
        let titles = of(heard, told[0], TITLE);
        titles.iter().map(|body| text_of(body)).collect()
    };
    assert_eq!(titles(&heard), [Some("Open File".to_string())]);
    assert_eq!(of(&heard, told[0], MAXIMIZE_REQUESTED).len(), 1);
    let mut heard = wm.finish(&mut server, MANAGE_FINISH);
    heard.extend(wm.finish(&mut server, RENDER_FINISH));
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert_eq!(titles(&heard), [Some("Loading".to_string())]);
    assert!(of(&heard, told[0], MAXIMIZE_REQUESTED).is_empty());
    let mut heard = wm.finish(&mut server, MANAGE_FINISH);
    heard.extend(wm.finish(&mut server, RENDER_FINISH));
    assert_eq!(wm.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_wish_made_after_the_first_commit_comes_in_the_round_after_the_window() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    let later = app.window();
    app.easel.desk.wire.send(later.top, SET_MAXIMIZED, &[]);
    app.easel.commit(later.surface);
    app.easel.desk.wire.send(later.top, 11, &words(&[0]));
    app.easel.desk.wire.read(&mut server);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    let window = wm.made(&heard, WINDOW)[0];
    assert_eq!(of(&heard, window, MAXIMIZE_REQUESTED).len(), 1);
    assert!(of(&heard, window, FULLSCREEN_REQUESTED).is_empty());
    let mut heard = wm.finish(&mut server, MANAGE_FINISH);
    heard.extend(wm.finish(&mut server, RENDER_FINISH));
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    assert!(of(&heard, window, MAXIMIZE_REQUESTED).is_empty());
    assert_eq!(of(&heard, window, FULLSCREEN_REQUESTED).len(), 1);
}

#[test]
fn a_dialog_and_its_parent_that_swap_roles_during_a_round_are_told_as_they_stand() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    let dialog = app.window();
    app.easel.desk.wire.send(dialog.top, 1, &words(&[win.top]));
    app.easel.commit(dialog.surface);
    let told = app.hears(&mut server, dialog);
    app.acks(dialog, told.serials[0]);
    let picture = app.picture(100, 100);
    app.easel.gives(dialog.surface, picture);
    let wire = &mut app.easel.desk.wire;
    wire.send(dialog.top, 1, &words(&[0]));
    wire.send(win.top, 1, &words(&[dialog.top]));
    wire.read(&mut server);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    let told = wm.made(&heard, WINDOW)[0];
    let parents = |from: u32| -> Vec<u32> {
        let parents = of(&heard, from, PARENT);
        parents.iter().map(|body| word(body, 0)).collect()
    };
    assert_eq!(parents(told), [0]);
    assert_eq!(parents(window), [told]);
}

#[test]
fn a_replacement_window_manager_is_told_a_window_as_it_is_then() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let (mut first, _) = Wm::binds(&mut server);
    let later = app.window();
    titled(&mut app, later, "Open File");
    app.easel.desk.wire.send(later.top, SET_MAXIMIZED, &[]);
    app.easel.commit(later.surface);
    titled(&mut app, later, "Loading");
    app.easel.desk.wire.send(later.top, 11, &words(&[0]));
    app.easel.desk.wire.read(&mut server);
    first.finish(&mut server, MANAGER_STOP);
    let (mut second, heard) = Wm::binds(&mut server);
    let told = second.made(&heard, WINDOW);
    assert_eq!(told.len(), 2);
    let title = text_of(&of(&heard, told[1], TITLE)[0]);
    assert_eq!(title.as_deref(), Some("Loading"));
    assert_eq!(of(&heard, told[1], MAXIMIZE_REQUESTED).len(), 1);
    assert_eq!(of(&heard, told[1], FULLSCREEN_REQUESTED).len(), 1);
    let mut heard = second.finish(&mut server, MANAGE_FINISH);
    heard.extend(second.finish(&mut server, RENDER_FINISH));
    assert_eq!(second.says(&heard, MANAGE_START), 0);
}

#[test]
fn a_window_that_goes_before_its_first_commit_is_never_told() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let short = app.window();
    app.easel.desk.wire.send(short.top, 11, &words(&[0]));
    app.easel.desk.wire.read(&mut server);
    app.easel.destroy(short.top);
    app.easel.desk.wire.read(&mut server);
    assert!(wm.heard(&mut server).is_empty());
    assert_eq!(server.wm.rounds().stack().len(), 1);
    app.shows(&mut server, 100, 100);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.made(&heard, WINDOW).len(), 1);
}

#[test]
fn a_window_manager_that_takes_over_hears_only_of_windows_that_were_committed() {
    let mut server = server();
    let (mut app, _win) = one_window(&mut server);
    let begun = app.window();
    app.easel.desk.wire.read(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    assert_eq!(wm.made(&heard, WINDOW).len(), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    app.easel.commit(begun.surface);
    app.easel.desk.wire.read(&mut server);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.made(&heard, WINDOW).len(), 1);
}

#[test]
fn a_window_that_opens_during_a_round_does_not_spoil_a_stacking_order_that_cannot_name_it() {
    let mut server = server();
    let (mut app, _a) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let node = wm.node(window);
    app.shows(&mut server, 100, 100);
    app.easel.desk.wire.read(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.wire.send(node, PLACE_TOP, &[]);
    let heard = wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert!(server.wm.in_control());
    assert_eq!(wm.made(&heard, WINDOW).len(), 1);
    let stack = server.wm.rounds().stack().to_vec();
    assert_eq!(stack.len(), 2);
    assert_eq!(server.wm.rounds().broken(), None);
}

#[test]
fn a_replacement_that_gives_the_old_size_only_in_its_second_round_still_tells_the_app_and_waits() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut first, heard) = Wm::binds(&mut server);
    let window = first.made(&heard, WINDOW)[0];
    first.wire.send(window, PROPOSE, &words(&[800, 600]));
    first.finish(&mut server, MANAGE_FINISH);
    redraws(&mut app, &mut server, win, (800, 600));
    first.finish(&mut server, MANAGER_STOP);
    assert_eq!(sizes_told(&mut app, &mut server, win), [(0, 0)]);
    let (mut second, heard) = Wm::binds(&mut server);
    let window = second.made(&heard, WINDOW)[0];
    let heard = second.finish(&mut server, MANAGE_FINISH);
    assert_eq!(second.says(&heard, RENDER_START), 1);
    assert_eq!(sizes_told(&mut app, &mut server, win), []);
    second.finish(&mut server, RENDER_FINISH);
    second.finish(&mut server, MANAGE_DIRTY);
    second.wire.send(window, PROPOSE, &words(&[800, 600]));
    let heard = second.finish(&mut server, MANAGE_FINISH);
    assert_eq!(second.says(&heard, RENDER_START), 0);
    redraws(&mut app, &mut server, win, (800, 600));
    let heard = second.heard(&mut server);
    assert_eq!(second.says(&heard, RENDER_START), 1);
}

fn window_drawn(server: &Server, id: WindowId) -> Option<(i32, i32, u32, u32)> {
    server
        .windows()
        .drawn()
        .into_iter()
        .find(|drawn| drawn.part == bach_model::Part::Window(id))
        .map(|drawn| (drawn.at.x, drawn.at.y, drawn.size.width, drawn.size.height))
}

fn heard_entered(hand: &mut Hand, server: &mut Server) -> Vec<u32> {
    let heard = hand.heard(server);
    entered(hand, &heard)
}

fn entered(hand: &Hand, heard: &Heard) -> Vec<u32> {
    hand.keyboard_heard(heard, FOCUSED)
        .iter()
        .map(|body| word(body, 4))
        .collect()
}

const BOARD: bach_model::DeviceId = bach_model::DeviceId(2);
const SUPER: u32 = 125;
const TAB: u32 = 15;

pub(super) fn super_tab(server: &mut Server) {
    for (code, down) in [(SUPER, true), (TAB, true), (TAB, false), (SUPER, false)] {
        server.key_from(BOARD, code, down);
    }
}

#[test]
fn a_window_is_drawn_where_the_window_manager_put_it_and_nothing_moves_at_the_takeover() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let id = server.windows().stack()[0].id;
    assert_eq!(window_drawn(&server, id), Some((640, 300, 640, 480)));
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    assert!(server.windows().laid().is_some());
    assert_eq!(window_drawn(&server, id), Some((640, 300, 640, 480)));
    let heard = wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    let node = wm.node(window);
    wm.wire
        .send(node, SET_POSITION, &words(&[1500, (-100i32) as u32]));
    assert_eq!(window_drawn(&server, id), Some((640, 300, 640, 480)));
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(window_drawn(&server, id), Some((1500, -100, 640, 480)));
    assert_eq!(server.windows().broken(), None);
}

#[test]
fn a_window_the_window_manager_hides_is_not_drawn_until_it_shows_it_again() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("wm-hidden"));
    let screen = output(1, "DP-1");
    server.screens_and_outputs(Some(&[screen.spot()]), Some(std::slice::from_ref(&screen)));
    let desk = &mut app.easel.desk;
    let events = desk.wire.read(&mut server);
    let found = names(&events, desk.registry, "wl_output");
    let bound = desk.wire.id();
    desk.wire
        .send(desk.registry, 0, &bind(found[0], "wl_output", 4, bound));
    let win = app.shows(&mut server, 640, 480);
    let events = app.easel.desk.wire.read(&mut server);
    assert_eq!(surface_told(&events, win.surface), [(0, bound)]);
    let id = server.windows().stack()[0].id;
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    wm.wire.send(window, HIDE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(window_drawn(&server, id), None);
    server.flush().unwrap();
    let events = app.easel.desk.wire.take();
    assert_eq!(surface_told(&events, win.surface), [(1, bound)]);
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.wire.send(window, SHOW, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(error(&wm.wire.take()).is_none());
    assert_eq!(window_drawn(&server, id), Some((192, 144, 640, 480)));
    server.flush().unwrap();
    let events = app.easel.desk.wire.take();
    assert_eq!(surface_told(&events, win.surface), [(0, bound)]);
}

#[test]
fn the_keyboard_goes_to_the_window_the_window_manager_chose_once_its_manage_round_ends() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-keys");
    let first = hand.shows(&mut server, 400, 300);
    let second = hand.shows(&mut server, 300, 200);
    hand.heard(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    assert!(heard_entered(&mut hand, &mut server).is_empty());
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(heard_entered(&mut hand, &mut server), [first.surface]);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(heard_entered(&mut hand, &mut server).is_empty());
    super_tab(&mut server);
    assert!(heard_entered(&mut hand, &mut server).is_empty());
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.wire.send(seat, FOCUS, &words(&[windows[1]]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(heard_entered(&mut hand, &mut server), [second.surface]);
    wm.finish(&mut server, RENDER_FINISH);
    assert!(heard_entered(&mut hand, &mut server).is_empty());
}

#[test]
fn when_the_window_manager_goes_windows_stay_where_it_put_them_and_hidden_ones_stay_hidden() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-gone");
    let first = hand.shows(&mut server, 400, 300);
    let _second = hand.shows(&mut server, 300, 200);
    let ids: Vec<WindowId> = server.windows().stack().iter().map(|w| w.id).collect();
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    wm.finish(&mut server, MANAGE_FINISH);
    let node = wm.node(windows[0]);
    wm.wire.send(node, SET_POSITION, &words(&[100, 50]));
    wm.wire.send(windows[1], HIDE, &[]);
    wm.finish(&mut server, RENDER_FINISH);
    super_tab(&mut server);
    assert_eq!(window_drawn(&server, ids[1]), None);
    hand.heard(&mut server);
    let heard = wm.finish(&mut server, STOP);
    assert_eq!(wm.says(&heard, FINISHED), 1);
    assert!(!server.wm.in_control());
    assert_eq!(server.windows().laid(), None);
    assert_eq!(window_drawn(&server, ids[0]), Some((100, 50, 400, 300)));
    assert_eq!(window_drawn(&server, ids[1]), None);
    assert!(heard_entered(&mut hand, &mut server).is_empty());
    assert_eq!(server.windows().keyboard(), Some(ids[0]));
    super_tab(&mut server);
    assert_eq!(window_drawn(&server, ids[1]), None);
    assert!(heard_entered(&mut hand, &mut server).is_empty());
    super_tab(&mut server);
    assert_eq!(window_drawn(&server, ids[1]), Some((810, 440, 300, 200)));
    assert_eq!(server.windows().keyboard(), Some(ids[1]));
    assert!(!heard_entered(&mut hand, &mut server).contains(&first.surface));
    assert_eq!(server.windows().broken(), None);
}

const MAXIMIZED: u32 = 1;
const RESIZING: u32 = 3;
const TILED_LEFT: u32 = 5;
const TILED_TOP: u32 = 7;

fn states_told(app: &mut App, server: &mut Server, win: Win) -> Vec<Vec<u32>> {
    let heard = app.hears(server, win);
    if let Some(serial) = heard.serials.last() {
        app.acks(win, *serial);
    }
    heard
        .states
        .into_iter()
        .map(|mut states| {
            states.sort_unstable();
            states
        })
        .collect()
}

#[test]
fn maximized_resizing_and_tiled_reach_the_app_with_their_manage_round_and_only_when_they_change() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, INFORM_MAXIMIZED, &[]);
    wm.wire.send(window, INFORM_RESIZE_START, &[]);
    wm.wire.send(window, SET_TILED, &words(&[1 | 4]));
    assert_eq!(
        states_told(&mut app, &mut server, win),
        Vec::<Vec<u32>>::new()
    );
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(
        states_told(&mut app, &mut server, win),
        [vec![MAXIMIZED, RESIZING, ACTIVATED, TILED_LEFT, TILED_TOP]]
    );
    app.easel.commit(win.surface);
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.wire.send(window, INFORM_MAXIMIZED, &[]);
    wm.wire.send(window, SET_TILED, &words(&[1 | 4]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(
        states_told(&mut app, &mut server, win),
        Vec::<Vec<u32>>::new()
    );
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.wire.send(window, INFORM_UNMAXIMIZED, &[]);
    wm.wire.send(window, INFORM_RESIZE_END, &[]);
    wm.wire.send(window, SET_TILED, &words(&[0]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(states_told(&mut app, &mut server, win), [vec![ACTIVATED]]);
}

#[test]
fn an_edge_that_does_not_exist_drops_the_window_manager_with_a_protocol_error() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, SET_TILED, &words(&[16]));
    let (bytes, ended) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(error(&bytes).map(|(code, _)| code), Some(INVALID_EDGES));
    assert!(ended);
    assert!(!server.wm.in_control());
}

#[test]
fn a_window_state_wish_in_the_render_round_drops_the_window_manager() {
    let mut server = server();
    let (_app, _win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    wm.wire.send(window, INFORM_MAXIMIZED, &[]);
    let (bytes, ended) = ended_after(&mut wm.wire, &mut server);
    assert_eq!(error(&bytes).map(|(code, _)| code), Some(SEQUENCE));
    assert!(ended);
}

#[test]
fn when_the_window_manager_goes_the_app_is_told_it_is_no_longer_maximized_or_tiled() {
    let mut server = server();
    let (mut app, win) = one_window(&mut server);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.wire.send(window, INFORM_MAXIMIZED, &[]);
    wm.wire.send(window, SET_TILED, &words(&[15]));
    wm.finish(&mut server, MANAGE_FINISH);
    states_told(&mut app, &mut server, win);
    app.easel.commit(win.surface);
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, STOP);
    assert_eq!(states_told(&mut app, &mut server, win), [vec![ACTIVATED]]);
}

#[test]
fn the_window_the_window_manager_gives_the_keys_is_told_it_is_active_once_its_manage_round_ends() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-active"));
    let first = app.shows(&mut server, 400, 300);
    app.takes_the_keys(&mut server, first);
    let second = app.shows(&mut server, 300, 200);
    let heard = app.hears_each(&mut server, &[first, second]);
    assert_eq!(heard[0].states, [Vec::<u32>::new()]);
    assert_eq!(heard[1].states, [vec![ACTIVATED]]);
    app.acks(first, heard[0].serials[0]);
    app.acks(second, heard[1].serials[0]);
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    let heard = app.hears_each(&mut server, &[first, second]);
    assert_eq!(heard, [Told::default(), Told::default()]);
    wm.finish(&mut server, MANAGE_FINISH);
    let heard = app.hears_each(&mut server, &[first, second]);
    assert_eq!(heard[0].states, [vec![ACTIVATED]]);
    assert_eq!(heard[1].states, [Vec::<u32>::new()]);
}

#[test]
fn a_rebuild_while_the_apps_redraw_keeps_the_layout_last_shown() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut hand = Hand::new(&mut server, "wm-rebuild");
    hand.shows(&mut server, 400, 300);
    hand.shows(&mut server, 300, 200);
    let ids: Vec<WindowId> = server.windows().stack().iter().map(|w| w.id).collect();
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    assert_eq!(server.windows().keyboard(), Some(ids[0]));
    for stops in [false, true] {
        wm.finish(&mut server, MANAGE_DIRTY);
        wm.wire.send(seat, FOCUS, &words(&[windows[1]]));
        wm.finish(&mut server, MANAGE_FINISH);
        server.rebuilds();
        assert_eq!(server.windows().keyboard(), Some(ids[1]));
        assert_eq!(server.windows().broken(), None);
        if stops {
            wm.finish(&mut server, STOP);
            assert!(!server.wm.in_control());
            assert_eq!(server.windows().keyboard(), Some(ids[1]));
        } else {
            wm.finish(&mut server, RENDER_FINISH);
            assert_eq!(server.windows().keyboard(), Some(ids[1]));
            wm.finish(&mut server, MANAGE_DIRTY);
            wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
            wm.finish(&mut server, MANAGE_FINISH);
            wm.finish(&mut server, RENDER_FINISH);
            assert_eq!(server.windows().keyboard(), Some(ids[0]));
        }
    }
}

#[test]
fn a_rebuild_under_a_window_manager_tells_no_app_anything_new() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("wm-rebuild-quiet"));
    let first = app.shows(&mut server, 400, 300);
    let second = app.shows(&mut server, 2500, 1200);
    app.hears_each(&mut server, &[first, second]);
    let ids: Vec<WindowId> = server.windows().stack().iter().map(|w| w.id).collect();
    let (mut wm, heard) = Wm::binds(&mut server);
    let seat = wm.made(&heard, SEAT)[0];
    let windows = wm.made(&heard, WINDOW);
    wm.wire.send(seat, FOCUS, &words(&[windows[0]]));
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let heard = app.hears_each(&mut server, &[first, second]);
    assert_eq!(heard[0].states, [vec![ACTIVATED]]);
    assert_eq!(heard[1].states, [Vec::<u32>::new()]);
    server.rebuilds();
    assert_eq!(server.windows().keyboard(), Some(ids[0]));
    let heard = app.hears_each(&mut server, &[first, second]);
    assert_eq!(heard, [Told::default(), Told::default()]);
}

#[test]
fn a_window_opened_under_a_window_manager_is_not_told_its_first_answer_twice() {
    let mut server = server();
    server.screens(&lit(1920, 1080));
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    wm.finish(&mut server, RENDER_FINISH);
    let mut app = App::new(&mut server, &name("wm-first-answer"));
    let win = app.window();
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    app.acks(win, heard.serials[0]);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, MANAGE_START), 1);
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(app.hears(&mut server, win), Told::default());
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, RENDER_FINISH);
    wm.finish(&mut server, MANAGE_DIRTY);
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    assert_eq!(app.hears(&mut server, win).sizes, [(800, 600)]);
}

#[test]
fn a_rebuild_under_a_window_manager_tells_no_app_anything_new_on_a_screen_of_another_size() {
    let mut server = server();
    let big = Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 1920,
            height: 1080,
        },
    };
    let small = Spot {
        place: PlaceId(2),
        at: Point { x: 1920, y: 0 },
        size: Size {
            width: 1280,
            height: 720,
        },
    };
    server.screens(&[big, small]);
    let mut app = App::new(&mut server, &name("wm-rebuild-sizes"));
    let win = app.shows(&mut server, 400, 300);
    app.hears(&mut server, win);
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    wm.finish(&mut server, MANAGE_FINISH);
    let node = wm.node(window);
    wm.wire.send(node, SET_POSITION, &words(&[2000, 50]));
    wm.finish(&mut server, RENDER_FINISH);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.rooms, [(1280, 720)]);
    app.acks(win, heard.serials[0]);
    server.rebuilds();
    assert_eq!(app.hears(&mut server, win), Told::default());
    assert_eq!(server.windows().broken(), None);
}

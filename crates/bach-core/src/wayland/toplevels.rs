use bach_model::{PlaceId, Point, PopupId, Size, Spot, WINDOWS, WindowId};

use super::lifecycle::{Dice, SEEDS, memory, server};
use super::pictures::{Easel, ends_clean};
use super::shell::{ASKS, REACH, waiting};
use super::wire::{Desk, bind, desk, error, hears_all, times_heard_from, word, words};
use super::*;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use std::os::fd::AsFd;

pub(super) struct App {
    pub(super) easel: Easel,
    pub(super) shell: u32,
    room: u32,
    pub(super) big: u32,
}

const BIG: (u32, u32) = (4000, 3000);

#[derive(Clone, Copy)]
pub(super) struct Win {
    pub(super) surface: u32,
    pub(super) xdg: u32,
    pub(super) top: u32,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Heard {
    pub(super) sizes: Vec<(u32, u32)>,
    pub(super) rooms: Vec<(u32, u32)>,
    pub(super) serials: Vec<u32>,
    pub(super) states: Vec<Vec<u32>>,
}

pub(super) const ACTIVATED: u32 = 4;

pub(super) fn events(bytes: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let (mut at, mut all) = (0, Vec::new());
    while at + 8 <= bytes.len() {
        let header = word(bytes, at + 4);
        let size = (header >> 16) as usize;
        if size < 8 || at + size > bytes.len() {
            break;
        }
        all.push((
            word(bytes, at),
            header & 0xffff,
            bytes[at + 8..at + size].to_vec(),
        ));
        at += size;
    }
    all
}

pub(super) fn heard_by(events: &[(u32, u32, Vec<u8>)], win: Win) -> Heard {
    let mut heard = Heard::default();
    for (from, opcode, body) in events {
        let (from, opcode) = (*from, *opcode);
        if from == win.top && opcode == 0 {
            heard.sizes.push((word(body, 0), word(body, 4)));
            let length = word(body, 8) as usize;
            let states = body[12..12 + length].chunks(4);
            heard
                .states
                .push(states.map(|state| word(state, 0)).collect());
        } else if from == win.top && opcode == 2 {
            heard.rooms.push((word(body, 0), word(body, 4)));
        } else if from == win.xdg && opcode == 0 {
            heard.serials.push(word(body, 0));
        }
    }
    heard
}

impl App {
    pub(super) fn new(server: &mut Server, name: &str) -> App {
        let desk = desk(server);
        App::on(desk, name)
    }

    pub(super) fn on(desk: Desk, name: &str) -> App {
        let file = memory(name);
        let mut easel = Easel::on(desk, &file);
        let shell = easel.desk.wire.id();
        let door = bind(easel.desk.names.3, "xdg_wm_base", 5, shell);
        easel.desk.wire.send(easel.desk.registry, 0, &door);
        let room = memfd_create(name, MemfdFlags::CLOEXEC).unwrap();
        let bytes = BIG.0 * BIG.1 * 4;
        ftruncate(&room, u64::from(bytes)).unwrap();
        let pool = easel.desk.wire.id();
        let shm = easel.desk.shm;
        easel
            .desk
            .wire
            .send_file(shm, 0, &words(&[pool, bytes]), room.as_fd());
        let big = easel.desk.wire.id();
        easel
            .desk
            .wire
            .send(pool, 0, &words(&[big, 0, BIG.0, BIG.1, BIG.0 * 4, 0]));
        App {
            easel,
            shell,
            room: pool,
            big,
        }
    }

    pub(super) fn picture(&mut self, width: u32, height: u32) -> u32 {
        let buffer = self.easel.desk.wire.id();
        let room = self.room;
        self.easel
            .desk
            .wire
            .send(room, 0, &words(&[buffer, 0, width, height, width * 4, 0]));
        buffer
    }

    fn adopts(&mut self, child: Win, parent: Option<Win>) {
        let parent = parent.map_or(0, |parent| parent.top);
        self.easel.desk.wire.send(child.top, 1, &words(&[parent]));
    }

    pub(super) fn window(&mut self) -> Win {
        let surface = self.easel.surface();
        let xdg = self.easel.desk.wire.id();
        self.easel
            .desk
            .wire
            .send(self.shell, 2, &words(&[xdg, surface]));
        let top = self.easel.desk.wire.id();
        self.easel.desk.wire.send(xdg, 1, &words(&[top]));
        Win { surface, xdg, top }
    }

    pub(super) fn hears(&mut self, server: &mut Server, win: Win) -> Heard {
        let events = events(&self.easel.desk.wire.read(server));
        heard_by(&events, win)
    }

    pub(super) fn hears_each(&mut self, server: &mut Server, wins: &[Win]) -> Vec<Heard> {
        let events = events(&self.easel.desk.wire.read(server));
        wins.iter().map(|win| heard_by(&events, *win)).collect()
    }

    pub(super) fn takes_the_keys(&mut self, server: &mut Server, win: Win) {
        let heard = self.hears(server, win);
        assert_eq!(heard.states, [vec![ACTIVATED]]);
        self.acks(win, heard.serials[0]);
    }

    pub(super) fn acks(&mut self, win: Win, serial: u32) {
        self.easel.desk.wire.send(win.xdg, 4, &words(&[serial]));
    }

    pub(super) fn claims(&mut self, win: Win, width: u32, height: u32) {
        self.easel
            .desk
            .wire
            .send(win.xdg, 3, &words(&[0, 0, width, height]));
    }

    pub(super) fn shows(&mut self, server: &mut Server, width: u32, height: u32) -> Win {
        let win = self.window();
        self.easel.commit(win.surface);
        let heard = self.hears(server, win);
        self.acks(win, heard.serials[0]);
        self.claims(win, width, height);
        let big = self.big;
        self.easel.gives(win.surface, big);
        win
    }
}

pub(super) fn lit(width: u32, height: u32) -> [Spot; 1] {
    [Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size { width, height },
    }]
}

fn sizes(server: &Server) -> Vec<Option<(u32, u32)>> {
    let stack = server.windows().stack().iter();
    stack
        .map(|window| window.size.map(|size| (size.width, size.height)))
        .collect()
}

pub(super) fn name(what: &str) -> String {
    format!("bach-{what}-{}", std::process::id())
}

#[test]
fn a_new_window_is_told_the_room_and_left_its_size_and_stands_once_it_has_a_picture() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("first-window"));
    let win = app.window();
    assert_eq!(app.hears(&mut server, win), Heard::default());
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    assert_eq!(heard.rooms, [(1280, 720)]);
    assert_eq!(heard.serials.len(), 1);
    assert_eq!(sizes(&server), [None]);
    app.acks(win, heard.serials[0]);
    let buffer = app.easel.buffer();
    app.easel.gives(win.surface, buffer);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(sizes(&server), [Some((1, 1))]);
    app.claims(win, 300, 200);
    app.easel.gives(win.surface, app.big);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(sizes(&server), [Some((300, 200))]);
    ends_clean(app.easel, server);
}

#[test]
fn a_window_answered_before_the_screens_came_is_told_its_room_when_they_come_and_change() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("early-window"));
    let win = app.window();
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.rooms, [(1280, 720)]);
    app.acks(win, heard.serials[0]);
    let buffer = app.easel.buffer();
    app.easel.gives(win.surface, buffer);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    server.screens(&lit(1024, 768));
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    assert_eq!(heard.rooms, [(1024, 768)]);
    assert_eq!(heard.serials.len(), 1);
    app.acks(win, heard.serials[0]);
    server.screens(&lit(1024, 768));
    assert_eq!(app.hears(&mut server, win), Heard::default());
    server.screens(&lit(800, 600));
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.rooms, [(800, 600)]);
    assert_eq!(heard.serials.len(), 1);
    app.acks(win, heard.serials[0]);
    let window = app.window();
    app.easel.commit(window.surface);
    assert_eq!(app.hears(&mut server, window).rooms, [(800, 600)]);
    ends_clean(app.easel, server);
}

#[test]
fn a_picture_before_the_first_answer_is_a_protocol_error_and_bach_goes_on() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("too-early"));
    let win = app.window();
    let buffer = app.easel.buffer();
    app.easel.gives(win.surface, buffer);
    hears_all(&mut server);
    server.flush().unwrap();
    let (said, _) = app.easel.desk.wire.ended();
    assert!(error(&said).is_some());
    let mut other = App::new(&mut server, &name("too-early-other"));
    other.shows(&mut server, 10, 10);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((10, 10))]);
    assert_eq!(server.shell.tops.len(), 1);
}

#[test]
fn a_window_bigger_than_the_screen_is_asked_to_fit_once() {
    let mut server = server();
    server.screens(&lit(100, 80));
    let mut app = App::new(&mut server, &name("too-big"));
    let win = app.window();
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    assert_eq!(heard.rooms, [(100, 80)]);
    app.acks(win, heard.serials[0]);
    app.claims(win, 300, 50);
    app.easel.gives(win.surface, app.big);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(100, 50)]);
    assert_eq!(heard.rooms, []);
    app.acks(win, heard.serials[0]);
    app.easel.commit(win.surface);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    app.claims(win, 100, 50);
    app.easel.commit(win.surface);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(sizes(&server), [Some((100, 50))]);
    ends_clean(app.easel, server);
}

#[test]
fn an_app_that_never_answers_is_owed_one_ask_and_not_a_growing_pile() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("silent"));
    let win = app.shows(&mut server, 900, 700);
    app.takes_the_keys(&mut server, win);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    for step in 0..40 {
        server.screens(&lit(800 - step * 10, 600));
    }
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes.len(), ASKS);
    assert_eq!(heard.rooms.len(), ASKS);
    assert_eq!(heard.sizes[ASKS - 1], (800 - 10 * (ASKS as u32 - 1), 600));
    assert!(server.shell.tops[0].owes);
    app.acks(win, heard.serials[0]);
    let late = app.hears(&mut server, win);
    assert_eq!(late.sizes, [(410, 600)]);
    assert!(!server.shell.tops[0].owes);
    app.acks(win, late.serials[0]);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    ends_clean(app.easel, server);
}

#[test]
fn an_app_that_keeps_asking_to_be_maximized_gets_a_few_answers_until_it_takes_them() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("maximize"));
    let win = app.shows(&mut server, 90, 70);
    for round in 0..200 {
        app.easel.desk.wire.send(win.top, 9, &[]);
        app.easel.desk.wire.send(win.top, 11, &words(&[0]));
        if round % 32 == 31 {
            hears_all(&mut server);
        }
    }
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, vec![(0, 0); ASKS]);
    app.acks(win, heard.serials[ASKS - 1]);
    assert_eq!(app.hears(&mut server, win).sizes, [(0, 0)]);
    assert_eq!(sizes(&server), [Some((90, 70))]);
    ends_clean(app.easel, server);
}

#[test]
fn a_window_whose_picture_is_taken_away_starts_again_from_its_first_answer() {
    let mut server = server();
    server.screens(&lit(100, 80));
    let mut app = App::new(&mut server, &name("unmapped"));
    let win = app.shows(&mut server, 50, 50);
    app.takes_the_keys(&mut server, win);
    app.easel.desk.wire.send(win.top, 8, &words(&[40, 40]));
    app.easel.commit(win.surface);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(
        server.windows().stack()[0].least,
        Size {
            width: 40,
            height: 40
        }
    );
    app.easel.attach(win.surface, 0);
    app.easel.commit(win.surface);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(sizes(&server), [None]);
    assert_eq!(server.windows().drawn(), []);
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    app.acks(win, heard.serials[0]);
    app.claims(win, 60, 60);
    app.easel.gives(win.surface, app.big);
    app.takes_the_keys(&mut server, win);
    assert_eq!(sizes(&server), [Some((60, 60))]);
    assert_eq!(
        server.windows().stack()[0].least,
        Size {
            width: 0,
            height: 0
        }
    );
    ends_clean(app.easel, server);
}

#[test]
fn a_window_follows_its_parent_and_goes_when_its_app_closes_it_or_leaves() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("family"));
    let child = app.shows(&mut server, 100, 100);
    let parent = app.shows(&mut server, 400, 300);
    let other = app.shows(&mut server, 50, 50);
    app.easel
        .desk
        .wire
        .send(child.top, 1, &words(&[parent.top]));
    app.easel.commit(child.surface);
    hears_all(&mut server);
    let ids: Vec<WindowId> = server.shell.tops.iter().map(|top| top.id).collect();
    let stack: Vec<WindowId> = server.windows().stack().iter().map(|w| w.id).collect();
    assert_eq!(stack, [ids[1], ids[0], ids[2]]);
    assert_eq!(server.windows().get(ids[0]).unwrap().parent, Some(ids[1]));
    app.easel.destroy(parent.top);
    app.easel.destroy(parent.xdg);
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 2);
    assert_eq!(server.windows().get(ids[0]).unwrap().parent, None);
    assert_eq!(server.shell.tops.len(), 2);
    app.easel.destroy(other.top);
    app.easel.destroy(other.xdg);
    app.easel.destroy(other.surface);
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 1);
    let mut second = App::new(&mut server, &name("family-second"));
    second.shows(&mut server, 10, 10);
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 2);
    drop(second);
    super::lifecycle::stay(&mut server, 1, "after the second app left");
    assert_eq!(server.windows().len(), 1);
    assert_eq!(server.shell.tops.len(), 1);
    ends_clean(app.easel, server);
}

pub(super) struct Menu {
    pub(super) surface: u32,
    pub(super) xdg: u32,
    pub(super) popup: u32,
}

impl App {
    pub(super) fn positioner(&mut self, size: (u32, u32), anchor: (i32, i32), slide: bool) -> u32 {
        let wire = &mut self.easel.desk.wire;
        let positioner = wire.id();
        wire.send(self.shell, 1, &words(&[positioner]));
        wire.send(positioner, 1, &words(&[size.0, size.1]));
        let (x, y) = (anchor.0.cast_unsigned(), anchor.1.cast_unsigned());
        wire.send(positioner, 2, &words(&[x, y, 10, 10]));
        wire.send(positioner, 3, &words(&[8]));
        wire.send(positioner, 4, &words(&[8]));
        wire.send(positioner, 5, &words(&[u32::from(slide)]));
        positioner
    }

    fn menu(&mut self, above: u32, positioner: u32) -> Menu {
        let menu = self.unsaid_menu(above, positioner);
        self.easel.commit(menu.surface);
        menu
    }

    pub(super) fn unsaid_menu(&mut self, above: u32, positioner: u32) -> Menu {
        let surface = self.easel.surface();
        let xdg = self.easel.desk.wire.id();
        self.easel
            .desk
            .wire
            .send(self.shell, 2, &words(&[xdg, surface]));
        let popup = self.easel.desk.wire.id();
        self.easel
            .desk
            .wire
            .send(xdg, 2, &words(&[popup, above, positioner]));
        Menu {
            surface,
            xdg,
            popup,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Told {
    pub(super) places: Vec<(i32, i32, u32, u32)>,
    pub(super) done: bool,
    pub(super) repositioned: Vec<u32>,
    pub(super) serials: Vec<u32>,
}

pub(super) fn told(heard: &[(u32, u32, Vec<u8>)], menu: &Menu) -> Told {
    let mut told = Told::default();
    for (from, opcode, body) in heard {
        match (*from == menu.popup, *from == menu.xdg, opcode) {
            (true, _, 0) => told.places.push((
                word(body, 0).cast_signed(),
                word(body, 4).cast_signed(),
                word(body, 8),
                word(body, 12),
            )),
            (true, _, 1) => told.done = true,
            (true, _, 2) => told.repositioned.push(word(body, 0)),
            (_, true, 0) => told.serials.push(word(body, 0)),
            _ => {}
        }
    }
    told
}

fn heard(app: &mut App, server: &mut Server) -> Vec<(u32, u32, Vec<u8>)> {
    events(&app.easel.desk.wire.read(server))
}

#[test]
fn a_menu_that_would_hang_over_the_screen_slides_back_when_the_app_allows_it() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menu-slides"));
    let win = app.shows(&mut server, 400, 300);
    heard(&mut app, &mut server);
    let stiff = app.positioner((400, 100), (390, 290), false);
    let stiff = app.menu(win.xdg, stiff);
    let slides = app.positioner((400, 100), (390, 290), true);
    let slides = app.menu(win.xdg, slides);
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &stiff).places, [(400, 300, 400, 100)]);
    assert_eq!(told(&events, &slides).places, [(300, 300, 400, 100)]);
    assert_eq!(told(&events, &stiff).serials.len(), 1);
    assert_eq!(server.windows().popups().len(), 2);
    let drawn = server.windows().drawn();
    let at: Vec<(i32, i32)> = drawn.iter().map(|part| (part.at.x, part.at.y)).collect();
    assert_eq!(at, [(300, 250), (700, 550), (600, 550)]);
    ends_clean(app.easel, server);
}

#[test]
fn a_submenu_is_placed_on_its_menu_and_both_go_when_the_window_loses_its_picture() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("submenu"));
    let win = app.shows(&mut server, 400, 300);
    let first = app.positioner((100, 100), (0, 0), true);
    let menu = app.menu(win.xdg, first);
    let second = app.positioner((50, 50), (90, 0), true);
    let submenu = app.menu(menu.xdg, second);
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &menu).places, [(10, 10, 100, 100)]);
    assert_eq!(told(&events, &submenu).places, [(100, 10, 50, 50)]);
    let drawn = server.windows().drawn();
    let at: Vec<(i32, i32)> = drawn.iter().map(|part| (part.at.x, part.at.y)).collect();
    assert_eq!(at, [(300, 250), (310, 260), (410, 270)]);
    app.easel.attach(win.surface, 0);
    app.easel.commit(win.surface);
    let events = heard(&mut app, &mut server);
    assert!(told(&events, &menu).done);
    assert!(told(&events, &submenu).done);
    assert!(server.shell.pops.is_empty());
    assert_eq!(server.windows().popups(), []);
    ends_clean(app.easel, server);
}

#[test]
fn a_menu_that_the_app_closes_is_forgotten_and_a_window_that_goes_ends_its_menus() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menu-closes"));
    let win = app.shows(&mut server, 400, 300);
    let first = app.positioner((100, 100), (0, 0), true);
    let menu = app.menu(win.xdg, first);
    let second = app.positioner((50, 50), (90, 0), true);
    let submenu = app.menu(menu.xdg, second);
    let third = app.positioner((50, 50), (0, 0), true);
    let other = app.menu(win.xdg, third);
    heard(&mut app, &mut server);
    app.easel.destroy(submenu.popup);
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &menu), Told::default());
    assert_eq!(server.shell.pops.len(), 2);
    assert_eq!(server.windows().popups().len(), 2);
    app.easel.destroy(submenu.xdg);
    app.easel.destroy(submenu.surface);
    app.easel.destroy(other.popup);
    hears_all(&mut server);
    assert_eq!(server.shell.pops.len(), 1);
    assert_eq!(server.windows().popups().len(), 1);
    app.easel.destroy(win.top);
    let events = heard(&mut app, &mut server);
    assert!(told(&events, &menu).done);
    assert!(server.shell.pops.is_empty());
    assert_eq!(server.windows().popups(), []);
    app.easel.destroy(win.xdg);
    app.easel.destroy(other.xdg);
    app.easel.destroy(other.surface);
    app.easel.destroy(menu.popup);
    app.easel.destroy(menu.xdg);
    app.easel.destroy(menu.surface);
    ends_clean(app.easel, server);
}

#[test]
fn a_menu_with_nowhere_to_stand_is_ended_at_once() {
    let mut server = server();
    server.screens(&lit(300, 200));
    let mut app = App::new(&mut server, &name("menu-nowhere"));
    let unseen = app.window();
    app.easel.commit(unseen.surface);
    let first = app.positioner((10, 10), (0, 0), false);
    let on_unseen = app.menu(unseen.xdg, first);
    let second = app.positioner((10, 10), (0, 0), false);
    let orphan = app.unsaid_menu(0, second);
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(error(&raw), None);
    let events = events(&raw);
    assert!(told(&events, &on_unseen).done);
    assert!(!told(&events, &orphan).done);
    assert!(server.shell.pops.is_empty());
    let win = app.shows(&mut server, 50, 50);
    let third = app.positioner((10, 10), (0, 0), false);
    let on_dark = app.menu(win.xdg, third);
    let events = heard(&mut app, &mut server);
    assert!(!told(&events, &on_dark).done);
    server.screens(&[]);
    let events = heard(&mut app, &mut server);
    assert!(told(&events, &on_dark).done);
    let fifth = app.positioner((10, 10), (0, 0), false);
    let in_the_dark = app.menu(win.xdg, fifth);
    let events = heard(&mut app, &mut server);
    assert!(told(&events, &in_the_dark).done);
    assert!(server.shell.pops.is_empty());
    ends_clean(app.easel, server);
}

#[test]
fn a_menu_put_elsewhere_before_its_first_commit_is_told_its_place_with_that_commit() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menu-early-move"));
    let win = app.shows(&mut server, 400, 300);
    heard(&mut app, &mut server);
    let first = app.positioner((100, 100), (0, 0), true);
    let menu = app.unsaid_menu(win.xdg, first);
    let elsewhere = app.positioner((100, 100), (200, 100), true);
    app.easel
        .desk
        .wire
        .send(menu.popup, 2, &words(&[elsewhere, 5]));
    let later = app.positioner((60, 40), (100, 50), true);
    app.easel.desk.wire.send(menu.popup, 2, &words(&[later, 6]));
    assert_eq!(told(&heard(&mut app, &mut server), &menu), Told::default());
    app.easel.commit(menu.surface);
    let told = told(&heard(&mut app, &mut server), &menu);
    assert_eq!(told.repositioned, [6]);
    assert_eq!(told.places, [(110, 60, 60, 40)]);
    assert_eq!(told.serials.len(), 1);
    assert!(!told.done);
    ends_clean(app.easel, server);
}

#[test]
fn a_menu_that_loses_its_picture_is_ended_with_its_submenus_and_told_nothing_more() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menu-unmapped"));
    let win = app.shows(&mut server, 400, 300);
    let first = app.positioner((100, 100), (0, 0), true);
    let menu = app.menu(win.xdg, first);
    let serial = told(&heard(&mut app, &mut server), &menu).serials[0];
    app.easel.desk.wire.send(menu.xdg, 4, &words(&[serial]));
    let buffer = app.easel.buffer();
    app.easel.gives(menu.surface, buffer);
    let second = app.positioner((50, 50), (90, 0), true);
    let submenu = app.menu(menu.xdg, second);
    heard(&mut app, &mut server);
    let elsewhere = app.positioner((100, 100), (200, 100), true);
    for token in 0..ASKS {
        app.easel
            .desk
            .wire
            .send(menu.popup, 2, &words(&[elsewhere, token as u32]));
    }
    assert_eq!(
        told(&heard(&mut app, &mut server), &menu).serials.len(),
        ASKS
    );
    app.easel.attach(menu.surface, 0);
    app.easel.commit(menu.surface);
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(error(&raw), None);
    let events = events(&raw);
    assert!(told(&events, &menu).serials.is_empty());
    assert!(told(&events, &menu).done);
    assert!(told(&events, &submenu).done);
    assert!(server.shell.pops.is_empty());
    assert_eq!(server.windows().popups(), []);
    ends_clean(app.easel, server);
}

#[test]
fn numbers_beyond_reach_cost_an_app_its_connection_and_a_room_beyond_it_ends_a_menu() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let huge = i32::MAX.cast_unsigned();
    let edge = REACH.cast_signed();
    let beyond: [(&str, u32, Vec<u32>); 5] = [
        ("wide", 1, vec![huge, 10]),
        ("past", 1, vec![REACH + 1, 10]),
        (
            "anchored",
            2,
            vec![(i32::MAX - 5).cast_unsigned(), 0, 10, 10],
        ),
        ("offset", 6, vec![0, (-edge - 1).cast_unsigned()]),
        ("parent", 8, vec![huge, 10]),
    ];
    for (what, opcode, numbers) in beyond {
        let mut app = App::new(&mut server, &name(&format!("beyond-{what}")));
        let win = app.shows(&mut server, 400, 300);
        let positioner = app.easel.desk.wire.id();
        app.easel
            .desk
            .wire
            .send(app.shell, 1, &words(&[positioner]));
        app.easel
            .desk
            .wire
            .send(positioner, opcode, &words(&numbers));
        let _ = app.unsaid_menu(win.xdg, positioner);
        hears_all(&mut server);
        server.flush().unwrap();
        let (said, closed) = app.easel.desk.wire.ended();
        assert!(closed, "{what}");
        assert_eq!(error(&said).map(|(code, _)| code), Some(0), "{what}");
        hears_all(&mut server);
        assert!(server.shell.pops.is_empty(), "{what}");
        assert_eq!(server.said(), Vec::<String>::new(), "{what}");
        let gone = server.farewells();
        assert_eq!(gone.len(), 1, "{what}");
        let recorded = format!(
            "a Wayland client (process {}) was disconnected: it broke a rule of xdg_positioner (error 0)",
            std::process::id()
        );
        assert_eq!(gone[0].recorded, recorded, "{what}");
        assert!(
            gone[0].shown.starts_with(&format!("{recorded}: ")),
            "{what}"
        );
        assert!(gone[0].shown.contains("; the process is "), "{what}");
    }
    let mut app = App::new(&mut server, &name("within-reach"));
    let win = app.shows(&mut server, 400, 300);
    heard(&mut app, &mut server);
    let reached = app.positioner((REACH, REACH), (edge - 10, -edge), false);
    let reached = app.menu(win.xdg, reached);
    assert!(!told(&heard(&mut app, &mut server), &reached).done);
    let far = app.positioner((10, 10), (edge - 10, 0), false);
    let far = app.menu(win.xdg, far);
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &far).places, [(edge, 10, 10, 10)]);
    let next = app.positioner((10, 10), (0, 0), false);
    let next = app.menu(far.xdg, next);
    assert!(told(&heard(&mut app, &mut server), &next).done);
    let mut other = App::new(&mut server, &name("beyond-other"));
    other.shows(&mut server, 10, 10);
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 2);
    drop(other);
    ends_clean(app.easel, server);
}

#[test]
fn a_menu_put_elsewhere_is_told_its_new_place_and_one_that_never_answers_is_ended() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menu-moves"));
    let win = app.shows(&mut server, 400, 300);
    let first = app.positioner((100, 100), (0, 0), true);
    let menu = app.menu(win.xdg, first);
    let second = app.positioner((50, 50), (90, 0), true);
    let submenu = app.menu(menu.xdg, second);
    heard(&mut app, &mut server);
    let elsewhere = app.positioner((100, 100), (200, 100), true);
    app.easel
        .desk
        .wire
        .send(menu.popup, 2, &words(&[elsewhere, 77]));
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &menu).repositioned, [77]);
    assert_eq!(told(&events, &menu).places, [(210, 110, 100, 100)]);
    let drawn = server.windows().drawn();
    let at: Vec<(i32, i32)> = drawn.iter().map(|part| (part.at.x, part.at.y)).collect();
    assert_eq!(at, [(300, 250), (510, 360), (610, 370)]);
    for token in 0..20 {
        app.easel
            .desk
            .wire
            .send(menu.popup, 2, &words(&[elsewhere, token]));
    }
    let events = heard(&mut app, &mut server);
    assert_eq!(told(&events, &menu).repositioned.len(), ASKS - 2);
    assert!(told(&events, &menu).done);
    assert!(told(&events, &submenu).done);
    assert!(server.shell.pops.is_empty());
    ends_clean(app.easel, server);
}

#[test]
fn the_window_that_would_be_one_too_many_for_bach_costs_its_app_the_connection() {
    let mut server = server();
    for id in 0..u64::try_from(WINDOWS).unwrap() {
        server.shell.windows.open(WindowId(u64::MAX - id)).unwrap();
    }
    let mut app = App::new(&mut server, &name("full"));
    app.window();
    hears_all(&mut server);
    server.flush().unwrap();
    let (said, closed) = app.easel.desk.wire.ended();
    let (code, why) = error(&said).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(
        why.contains("all apps together already hold 4096 windows"),
        "{why}"
    );
    assert!(server.shell.tops.is_empty());
}

#[test]
fn a_window_whose_surface_goes_first_is_gone_and_what_an_app_gave_back_is_not_counted() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("gave-back"));
    let win = app.shows(&mut server, 30, 30);
    hears_all(&mut server);
    let client = server.shell.tops[0].surface.wl_surface().client().unwrap();
    assert_eq!(server.held.of(&client.id()).shells, 2);
    app.easel.destroy(win.surface);
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 0);
    assert!(server.shell.tops.is_empty());
    app.easel.destroy(win.top);
    app.easel.destroy(win.xdg);
    let most = u32::try_from(server.held.limits().shells).unwrap();
    for round in 0..most + 8 {
        let win = app.window();
        app.easel.destroy(win.top);
        app.easel.destroy(win.xdg);
        app.easel.destroy(win.surface);
        let positioner = app.easel.desk.wire.id();
        app.easel
            .desk
            .wire
            .send(app.shell, 1, &words(&[positioner]));
        app.easel.destroy(positioner);
        if round % 32 == 31 {
            hears_all(&mut server);
        }
    }
    hears_all(&mut server);
    assert_eq!(server.windows().len(), 0);
    ends_clean(app.easel, server);
}

#[test]
fn a_surface_that_has_a_window_gets_no_second_one_until_the_first_is_gone() {
    let mut server = server();
    server.screens(&lit(1280, 720));
    let mut app = App::new(&mut server, &name("window-twice"));
    let win = app.shows(&mut server, 300, 200);
    app.easel.desk.wire.send(win.top, 0, &[]);
    let again = Win {
        top: app.easel.desk.wire.id(),
        ..win
    };
    app.easel.desk.wire.send(win.xdg, 1, &words(&[again.top]));
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, again);
    assert_eq!(server.windows().drawn(), []);
    app.acks(again, heard.serials[0]);
    let big = app.big;
    app.easel.gives(win.surface, big);
    app.hears(&mut server, again);
    assert_eq!(server.windows().drawn().len(), 1);
    let second = app.easel.desk.wire.id();
    app.easel.desk.wire.send(win.xdg, 1, &words(&[second]));
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(error(&raw).map(|(code, _)| code), Some(2));
    hears_all(&mut server);
    assert_eq!(server.clients(), 0);
    assert!(server.shell.tops.is_empty());
}

#[test]
fn a_window_that_goes_gives_its_picture_back_while_its_surface_stays() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("picture-back"));
    let win = app.shows(&mut server, 300, 200);
    let mine = app.picture(40, 20);
    app.easel.gives(win.surface, mine);
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 0);
    app.easel.desk.wire.send(win.top, 0, &[]);
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 1);
    app.easel.desk.wire.send(win.xdg, 0, &[]);
    app.easel.desk.wire.send(win.surface, 0, &[]);
    let raw = app.easel.desk.wire.read(&mut server);
    assert_eq!(times_heard_from(&raw, mine), 0);
    assert_eq!(error(&raw), None);
}

#[test]
fn a_window_is_as_big_as_its_picture_scaled_and_turned_or_the_part_of_it_the_app_names() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("picture-size"));
    let win = app.window();
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    app.acks(win, heard.serials[0]);
    let buffer = app.easel.desk.wire.id();
    let pool = app.easel.pool;
    app.easel
        .desk
        .wire
        .send(pool, 0, &words(&[buffer, 0, 9, 4, 36, 0]));
    app.easel.gives(win.surface, buffer);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((9, 4))]);
    app.easel.desk.wire.send(win.surface, 8, &words(&[2]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((5, 2))]);
    app.easel.desk.wire.send(win.surface, 7, &words(&[1]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((2, 5))]);
    app.claims(win, 70, 60);
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((2, 5))]);
    app.easel
        .desk
        .wire
        .send(win.xdg, 3, &words(&[1, 2, 70, 60]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((1, 3))]);
    app.easel.desk.wire.send(win.xdg, 3, &words(&[5, 0, 1, 1]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((2, 5))]);
    app.easel.gives(win.surface, app.big);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((1, 1))]);
    app.claims(win, 70, 60);
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((70, 60))]);
    ends_clean(app.easel, server);
}

#[test]
fn every_wish_is_answered_once_the_window_had_its_first_answer_and_only_then() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("wishes"));
    let win = app.window();
    app.easel.desk.wire.send(win.top, 9, &[]);
    app.easel.desk.wire.send(win.top, 11, &words(&[0]));
    assert_eq!(app.hears(&mut server, win), Heard::default());
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.serials.len(), 1);
    app.acks(win, heard.serials[0]);
    app.claims(win, 90, 70);
    app.easel.gives(win.surface, app.big);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    for wish in [9, 10, 12] {
        app.easel.desk.wire.send(win.top, wish, &[]);
        assert_eq!(app.hears(&mut server, win).serials.len(), 1, "{wish}");
    }
    app.easel.desk.wire.send(win.top, 11, &words(&[0]));
    assert_eq!(app.hears(&mut server, win).serials.len(), 1);
    ends_clean(app.easel, server);
}

#[test]
fn a_window_shown_again_gets_its_first_answer_however_many_old_ones_wait() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("remap"));
    let win = app.shows(&mut server, 90, 70);
    app.hears(&mut server, win);
    for _ in 0..ASKS {
        app.easel.desk.wire.send(win.top, 9, &[]);
    }
    assert_eq!(app.hears(&mut server, win).serials.len(), ASKS);
    app.easel.attach(win.surface, 0);
    app.easel.commit(win.surface);
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    assert_eq!(heard.sizes, [(0, 0)]);
    let surface = server.shell.tops[0].surface.wl_surface().clone();
    assert_eq!(waiting(&surface), ASKS + 1);
    app.acks(win, heard.serials[0]);
    app.easel.gives(win.surface, app.big);
    assert_eq!(app.hears(&mut server, win), Heard::default());
    assert_eq!(waiting(&surface), 0);
    assert_eq!(sizes(&server), [Some((90, 70))]);
    ends_clean(app.easel, server);
}

#[test]
fn a_child_keeps_the_parent_bach_gave_it_when_its_own_went_away() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("grandparent"));
    let grand = app.shows(&mut server, 300, 300);
    let parent = app.shows(&mut server, 200, 200);
    let child = app.shows(&mut server, 100, 100);
    app.easel
        .desk
        .wire
        .send(parent.top, 1, &words(&[grand.top]));
    app.easel.commit(parent.surface);
    app.easel
        .desk
        .wire
        .send(child.top, 1, &words(&[parent.top]));
    app.easel.commit(child.surface);
    hears_all(&mut server);
    let ids: Vec<WindowId> = server.shell.tops.iter().map(|top| top.id).collect();
    let parent_of = |server: &Server, at: usize| server.windows().get(ids[at]).unwrap().parent;
    assert_eq!(parent_of(&server, 2), Some(ids[1]));
    app.easel.attach(parent.surface, 0);
    app.easel.commit(parent.surface);
    hears_all(&mut server);
    assert_eq!(parent_of(&server, 2), Some(ids[0]));
    app.easel.commit(child.surface);
    hears_all(&mut server);
    assert_eq!(parent_of(&server, 2), Some(ids[0]));
    app.easel.commit(parent.surface);
    let heard = app.hears(&mut server, parent);
    app.acks(parent, heard.serials[0]);
    app.easel.gives(parent.surface, app.big);
    app.easel.commit(child.surface);
    hears_all(&mut server);
    assert_eq!(parent_of(&server, 2), Some(ids[0]));
    app.easel
        .desk
        .wire
        .send(child.top, 1, &words(&[parent.top]));
    app.easel.commit(child.surface);
    hears_all(&mut server);
    assert_eq!(parent_of(&server, 2), Some(ids[1]));
    ends_clean(app.easel, server);
}

fn kept_parent(server: &Server, at: usize) -> Option<usize> {
    let parent = server.shell.tops[at].surface.parent()?;
    let tops = server.shell.tops.iter();
    tops.into_iter()
        .position(|top| *top.surface.wl_surface() == parent)
}

#[test]
fn the_protocol_keeps_the_parents_bach_gives_so_an_app_may_turn_a_family_around() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("turned-family"));
    let parent = app.shows(&mut server, 300, 300);
    let child = app.shows(&mut server, 100, 100);
    app.adopts(child, Some(parent));
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), Some(0));
    app.easel.attach(parent.surface, 0);
    app.easel.commit(parent.surface);
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), None);
    app.easel.commit(parent.surface);
    let heard = app.hears(&mut server, parent);
    app.acks(parent, heard.serials[0]);
    app.easel.gives(parent.surface, app.big);
    app.adopts(parent, Some(child));
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 0), Some(1));
    let ids: Vec<WindowId> = server.shell.tops.iter().map(|top| top.id).collect();
    assert_eq!(server.windows().get(ids[0]).unwrap().parent, Some(ids[1]));
    let unseen = app.window();
    app.adopts(parent, None);
    app.adopts(child, Some(unseen));
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), None);
    app.adopts(unseen, Some(child));
    app.easel.commit(unseen.surface);
    let heard = app.hears(&mut server, unseen);
    assert_eq!(heard.serials.len(), 1);
    assert_eq!(kept_parent(&server, 2), Some(1));
    app.acks(unseen, heard.serials[0]);
    app.easel.gives(unseen.surface, app.big);
    app.easel.destroy(child.top);
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), None);
    app.adopts(parent, Some(unseen));
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), None);
    app.easel.destroy(child.xdg);
    let low = app.shows(&mut server, 50, 50);
    app.adopts(low, Some(parent));
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 0), Some(1));
    assert_eq!(kept_parent(&server, 2), Some(0));
    app.easel.destroy(parent.top);
    hears_all(&mut server);
    assert_eq!(kept_parent(&server, 1), Some(0));
    ends_clean(app.easel, server);
}

#[test]
fn the_part_an_app_names_stays_the_window_once_a_picture_holds_it_whole() {
    let mut server = server();
    let mut app = App::new(&mut server, &name("named-part"));
    let win = app.window();
    app.easel
        .desk
        .wire
        .send(win.xdg, 3, &words(&[10, 0, 300, 80]));
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    app.acks(win, heard.serials[0]);
    let narrow = app.picture(100, 80);
    app.easel.gives(win.surface, narrow);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((90, 80))]);
    let wide = app.picture(400, 80);
    app.easel.gives(win.surface, wide);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((300, 80))]);
    app.easel.desk.wire.send(win.surface, 8, &words(&[2]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((300, 80))]);
    let named = words(&[10, 0, 300, 80]);
    app.easel.desk.wire.send(win.xdg, 3, &named);
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((190, 40))]);
    app.easel.desk.wire.send(win.surface, 8, &words(&[1]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((300, 80))]);
    app.easel
        .desk
        .wire
        .send(win.xdg, 3, &words(&[10, 0, 200, 80]));
    app.easel.commit(win.surface);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((200, 80))]);
    app.easel.gives(win.surface, narrow);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((200, 80))]);
    server.rebuilds();
    assert_eq!(sizes(&server), [Some((200, 80))]);
    app.easel.attach(win.surface, 0);
    app.easel.commit(win.surface);
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    app.acks(win, heard.serials[0]);
    app.easel.gives(win.surface, wide);
    hears_all(&mut server);
    assert_eq!(sizes(&server), [Some((200, 80))]);
    ends_clean(app.easel, server);
}

#[test]
fn windows_built_again_keep_their_sizes_bounds_and_parents() {
    let mut server = server();
    server.screens(&lit(1280, 720));
    let mut app = App::new(&mut server, &name("rebuilt"));
    let parent = app.shows(&mut server, 300, 300);
    let child = app.window();
    app.easel.desk.wire.send(child.top, 8, &words(&[1500, 100]));
    app.easel
        .desk
        .wire
        .send(child.top, 1, &words(&[parent.top]));
    app.easel.commit(child.surface);
    let heard = app.hears(&mut server, child);
    app.acks(child, heard.serials[0]);
    app.claims(child, 2000, 600);
    app.easel.gives(child.surface, app.big);
    let heard = app.hears(&mut server, child);
    assert_eq!(heard.sizes, [(1500, 600)]);
    let positioner = app.positioner((10, 10), (0, 0), false);
    let menu = app.menu(parent.xdg, positioner);
    hears_all(&mut server);
    assert_eq!(server.shell.pops.len(), 1);
    let before: Vec<_> = server.windows().stack().to_vec();
    server.rebuilds();
    let events = events(&app.easel.desk.wire.read(&mut server));
    assert!(told(&events, &menu).done);
    assert!(server.shell.pops.is_empty());
    assert_eq!(server.windows().popups(), []);
    let asked: Vec<(u32, u32)> = events
        .iter()
        .filter(|(from, opcode, _)| *from == child.top && *opcode == 0)
        .map(|(_, _, body)| (word(body, 0), word(body, 4)))
        .collect();
    assert_eq!(asked, [(1500, 600)]);
    assert_eq!(server.windows().stack(), before);
    assert_eq!(server.windows().broken(), None);
    assert_eq!(kept_parent(&server, 1), Some(0));
    let mut orphans = bach_model::Windows::new();
    for top in &server.shell.tops {
        orphans.open(top.id).unwrap();
    }
    server.shell.windows = orphans;
    server.rebuilds();
    assert_eq!(kept_parent(&server, 1), None);
    ends_clean(app.easel, server);
}

#[test]
fn the_menu_that_would_be_one_too_many_for_bach_is_ended() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("menus-full"));
    let win = app.shows(&mut server, 90, 70);
    hears_all(&mut server);
    let id = server.shell.tops[0].id;
    let small = bach_model::Rect {
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 1,
            height: 1,
        },
    };
    for popup in 0..u64::try_from(bach_model::POPUPS).unwrap() {
        let popup = PopupId(u64::MAX - popup);
        server
            .shell
            .windows
            .pop(popup, bach_model::Part::Window(id), small)
            .unwrap();
    }
    let positioner = app.positioner((10, 10), (0, 0), false);
    let menu = app.menu(win.xdg, positioner);
    let events = heard(&mut app, &mut server);
    assert!(told(&events, &menu).done);
    assert!(server.shell.pops.is_empty());
}

struct Open {
    menu: Menu,
    window: u32,
    done: bool,
    serials: Vec<u32>,
}

struct Play {
    win: Win,
    acked: bool,
    mapped: bool,
    claimed: (u32, u32),
    serials: Vec<u32>,
}

fn random_windows(seed: u64) {
    let mut dice = Dice(seed);
    let mut server = server();
    let mut app = App::new(&mut server, &name(&format!("random-windows-{seed:x}")));
    let buffer = app.big;
    let mut plays: Vec<Play> = Vec::new();
    let mut menus: Vec<Open> = Vec::new();
    for step in 0..1000 {
        let context = format!("seed {seed:#x}, step {step}");
        let at = dice.below(6) as usize;
        match (dice.below(16), at < plays.len()) {
            (0 | 1, false) if plays.len() < 6 => {
                let win = app.window();
                app.easel.commit(win.surface);
                plays.push(Play {
                    win,
                    acked: false,
                    mapped: false,
                    claimed: BIG,
                    serials: Vec::new(),
                });
            }
            (0 | 1, true) if plays[at].acked => {
                let play = &mut plays[at];
                app.easel.gives(play.win.surface, buffer);
                play.mapped = true;
            }
            (2, true) => app.easel.commit(plays[at].win.surface),
            (3, true) => {
                let play = &mut plays[at];
                play.claimed = (1 + dice.below(2000), 1 + dice.below(1500));
                let (width, height) = play.claimed;
                app.easel
                    .desk
                    .wire
                    .send(play.win.xdg, 3, &words(&[0, 0, width, height]));
                app.easel.commit(play.win.surface);
            }
            (4, true) => {
                let play = &mut plays[at];
                let least = (dice.below(300), dice.below(300));
                let most = (least.0 + dice.below(900), least.1 + dice.below(900));
                let most = if dice.below(3) == 0 { (0, 0) } else { most };
                app.easel
                    .desk
                    .wire
                    .send(play.win.top, 8, &words(&[least.0, least.1]));
                app.easel
                    .desk
                    .wire
                    .send(play.win.top, 7, &words(&[most.0, most.1]));
                app.easel.commit(play.win.surface);
            }
            (5, true) if plays[at].mapped => {
                let play = &mut plays[at];
                app.easel.attach(play.win.surface, 0);
                app.easel.commit(play.win.surface);
                play.mapped = false;
                play.acked = false;
                app.easel.commit(play.win.surface);
            }
            (6, true) => {
                let win = plays[at].win;
                while let Some(last) = menus.iter().rposition(|open| open.window == win.top) {
                    let open = menus.remove(last);
                    app.easel.destroy(open.menu.popup);
                    app.easel.destroy(open.menu.xdg);
                    app.easel.destroy(open.menu.surface);
                }
                app.easel.destroy(win.top);
                app.easel.destroy(win.xdg);
                app.easel.destroy(win.surface);
                plays.remove(at);
            }
            (7, true) => {
                let play = &mut plays[at];
                app.easel.desk.wire.send(play.win.top, 9, &[]);
                app.easel.desk.wire.send(play.win.top, 11, &words(&[0]));
            }
            (8, _) => {
                let screens = match dice.below(4) {
                    0 => Vec::new(),
                    _ => lit(1 + dice.below(3000), 1 + dice.below(2000)).to_vec(),
                };
                hears_all(&mut server);
                server.screens(&screens);
            }
            (11 | 12, true) if plays[at].mapped => {
                let window = plays[at].win;
                let mine: Vec<&Open> = menus
                    .iter()
                    .filter(|open| open.window == window.top && !open.done)
                    .collect();
                let on = match dice.below(u32::try_from(mine.len()).unwrap() + 1) {
                    0 => window.xdg,
                    pick => mine[pick as usize - 1].menu.xdg,
                };
                let size = (1 + dice.below(900), 1 + dice.below(700));
                let anchor = (
                    dice.below(2500).cast_signed() - 200,
                    dice.below(2000).cast_signed() - 200,
                );
                let positioner = app.positioner(size, anchor, dice.below(2) == 0);
                let menu = app.menu(on, positioner);
                app.easel.destroy(positioner);
                menus.push(Open {
                    menu,
                    window: window.top,
                    done: false,
                    serials: Vec::new(),
                });
            }
            (13, _) if !menus.is_empty() => {
                let last = menus.len() - 1;
                let pick = dice.below(u32::try_from(menus.len()).unwrap()) as usize;
                if dice.below(2) == 0 && !menus[pick].done {
                    let size = (1 + dice.below(900), 1 + dice.below(700));
                    let anchor = (dice.below(800).cast_signed(), dice.below(600).cast_signed());
                    let positioner = app.positioner(size, anchor, true);
                    let popup = menus[pick].menu.popup;
                    app.easel
                        .desk
                        .wire
                        .send(popup, 2, &words(&[positioner, step]));
                    app.easel.destroy(positioner);
                } else {
                    let open = menus.remove(last);
                    app.easel.destroy(open.menu.popup);
                    app.easel.destroy(open.menu.xdg);
                    app.easel.destroy(open.menu.surface);
                }
            }
            (14, _) if !menus.is_empty() => {
                let pick = dice.below(u32::try_from(menus.len()).unwrap()) as usize;
                let open = &mut menus[pick];
                if let Some(serial) = open.serials.pop() {
                    app.easel
                        .desk
                        .wire
                        .send(open.menu.xdg, 4, &words(&[serial]));
                    open.serials.clear();
                }
            }
            (15, true) => {
                let ids: Vec<WindowId> = server.shell.tops.iter().map(|top| top.id).collect();
                let mut next = Some(dice.below(plays.len() as u32 + 1) as usize)
                    .filter(|other| *other < plays.len());
                let wanted = next;
                let mut loops = false;
                while let Some(other) = next {
                    loops |= other == at;
                    let parent = server.windows().get(ids[other]).and_then(|w| w.parent);
                    next = parent.and_then(|parent| ids.iter().position(|id| *id == parent));
                    next = next.filter(|_| !loops);
                }
                if !loops {
                    let parent = wanted.map(|other| plays[other].win);
                    app.adopts(plays[at].win, parent);
                }
            }
            (9 | 10, true) => {
                let play = &mut plays[at];
                if let Some(serial) = play.serials.pop() {
                    app.easel.desk.wire.send(play.win.xdg, 4, &words(&[serial]));
                    play.serials.clear();
                    play.acked = true;
                }
            }
            _ => {}
        }
        let sync = app.easel.desk.wire.id();
        app.easel.desk.wire.send(1, 0, &words(&[sync]));
        let heard = events(&app.easel.desk.wire.read(&mut server));
        for (from, opcode, body) in heard {
            assert!(
                from != 1 || opcode != 0,
                "{context}: a protocol error: {}",
                String::from_utf8_lossy(&body)
            );
            let play = plays.iter_mut().find(|play| play.win.xdg == from);
            if let (Some(play), 0) = (play, opcode) {
                play.serials.push(word(&body, 0));
            }
            for open in &mut menus {
                if from == open.menu.popup && opcode == 1 {
                    open.done = true;
                }
                if from == open.menu.xdg && opcode == 0 {
                    open.serials.push(word(&body, 0));
                }
            }
        }
        let live: Vec<u32> = menus
            .iter()
            .filter(|open| !open.done)
            .map(|open| open.menu.popup)
            .collect();
        assert_eq!(server.shell.pops.len(), live.len(), "{context}");
        let model: Vec<PopupId> = server
            .windows()
            .popups()
            .iter()
            .map(|popup| popup.id)
            .collect();
        let kept: Vec<PopupId> = server.shell.pops.iter().map(|pop| pop.id).collect();
        assert_eq!(model, kept, "{context}");
        for pop in &server.shell.pops {
            assert!(waiting(pop.surface.wl_surface()) <= ASKS, "{context}");
        }
        assert_eq!(server.said(), Vec::<String>::new(), "{context}");
        assert_eq!(server.windows().broken(), None, "{context}");
        assert_eq!(server.shell.tops.len(), plays.len(), "{context}");
        assert_eq!(server.windows().len(), plays.len(), "{context}");
        let ids: Vec<WindowId> = server.shell.tops.iter().map(|top| top.id).collect();
        for (at, (top, play)) in server.shell.tops.iter().zip(&plays).enumerate() {
            assert!(waiting(top.surface.wl_surface()) <= ASKS + 1, "{context}");
            let parent = server.windows().get(top.id).and_then(|w| w.parent);
            let parent = parent.and_then(|parent| ids.iter().position(|id| *id == parent));
            assert_eq!(kept_parent(&server, at), parent, "{context}");
            let window = server.windows().get(top.id).unwrap();
            let size = window.size.map(|size| (size.width, size.height));
            assert_eq!(size, play.mapped.then_some(play.claimed), "{context}");
        }
    }
    ends_clean(app.easel, server);
}

#[test]
fn whatever_an_app_does_with_its_windows_bach_keeps_them_in_order_and_owes_few_answers() {
    for seed in SEEDS {
        random_windows(seed);
    }
}

#[test]
fn the_window_with_the_keys_is_told_it_is_active_and_the_one_that_loses_them_that_it_is_not() {
    let mut server = server();
    server.screens(&lit(1000, 800));
    let mut app = App::new(&mut server, &name("active"));
    let first = app.shows(&mut server, 300, 200);
    app.takes_the_keys(&mut server, first);
    let second = app.shows(&mut server, 200, 100);
    let told = |app: &mut App, server: &mut Server| {
        let heard = app.hears_each(server, &[first, second]);
        for (win, one) in [first, second].into_iter().zip(&heard) {
            if let Some(serial) = one.serials.last() {
                app.acks(win, *serial);
            }
        }
        heard.into_iter().map(|one| one.states).collect::<Vec<_>>()
    };
    let none = Vec::<u32>::new();
    assert_eq!(
        told(&mut app, &mut server),
        [vec![none.clone()], vec![vec![ACTIVATED]]]
    );
    super::managers::super_tab(&mut server);
    assert_eq!(
        told(&mut app, &mut server),
        [vec![vec![ACTIVATED]], vec![none.clone()]]
    );
    super::managers::super_tab(&mut server);
    assert_eq!(
        told(&mut app, &mut server),
        [vec![none], vec![vec![ACTIVATED]]]
    );
    app.easel.desk.wire.send(second.top, 0, &[]);
    assert_eq!(told(&mut app, &mut server), [vec![vec![ACTIVATED]], vec![]]);
    ends_clean(app.easel, server);
}

use std::io::{PipeReader, PipeWriter, Write, pipe};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::fstat;
use smithay::backend::allocator::{Format, Fourcc, Modifier};

use super::held::Tally;
use super::lifecycle::{Dice, SEEDS, memory, open_as, server, settles_at, stay};
use super::managers::{MANAGE_FINISH, PROPOSE, RENDER_START, WINDOW, Wm};
use super::menus::drawn;
use super::outputs::LINGER;
use super::paneled::{BAR, Shelf, one, show};
use super::pictures::ends_clean;
use super::popped::{GET_POPUP, REPOSITION, tooltip};
use super::shell::ASKS;
use super::subsurfaces::{Tree, scale_of};
use super::toplevels::{ACTIVATED, App, Menu, events as words_of, lit, name, told};
use super::wire::{
    answered, bind, desk, error, globals, heard_from, hears_all, times_heard_from, word, words,
};
use super::*;
use dma::MOST_FORMATS;

const LINUX_DMABUF: &str = "zwp_linux_dmabuf_v1";
const ARGB: u32 = Fourcc::Argb8888 as u32;
const XRGB: u32 = Fourcc::Xrgb8888 as u32;
const NV12: u32 = Fourcc::Nv12 as u32;
const NEVER_OFFERED: u32 = Fourcc::P010 as u32;
const TILED: u64 = 0x0100_0000_0000_0001;
const FORMAT: u32 = 0;
const MODIFIER: u32 = 1;
const CREATED: u32 = 0;
const FAILED: u32 = 1;
const DONE: u32 = 0;
const MAIN_DEVICE: u32 = 2;
const TRANCHE_FORMATS: u32 = 5;

fn format(code: Fourcc, modifier: u64) -> Format {
    Format {
        code,
        modifier: Modifier::from(modifier),
    }
}

pub(super) fn offer() -> Offer {
    Offer {
        device: 0x1234,
        formats: vec![
            format(Fourcc::Argb8888, TILED),
            format(Fourcc::Argb8888, 0),
            format(Fourcc::Xrgb8888, 0),
            format(Fourcc::Nv12, 0),
            Format {
                code: Fourcc::Argb8888,
                modifier: Modifier::Invalid,
            },
        ],
    }
}

fn readable() -> Offer {
    Offer {
        device: 0x1234,
        formats: vec![format(Fourcc::Argb8888, 0)],
    }
}

fn in_layouts(count: usize) -> Offer {
    Offer {
        formats: (0..count as u64)
            .map(|layout| format(Fourcc::Argb8888, layout))
            .collect(),
        ..offer()
    }
}

pub(super) fn offering() -> Server {
    let mut server = server();
    server.takes_card_pictures(offer()).unwrap();
    server
}

fn ends_with(server: &mut Server, offer: Offer) {
    server.takes_card_pictures(offer).unwrap();
    server.no_new_card_pictures();
}

fn events(bytes: &[u8], from: u32) -> Vec<(u32, Vec<u8>)> {
    let (mut at, mut found) = (0, Vec::new());
    while at + 8 <= bytes.len() {
        let header = word(bytes, at + 4);
        let size = (header >> 16) as usize;
        if word(bytes, at) == from {
            found.push((header & 0xffff, bytes[at + 8..at + size].to_vec()));
        }
        at += size.max(8);
    }
    found
}

fn offered(server: &mut Server) -> bool {
    offers(server, LINUX_DMABUF)
}

pub(super) fn offers(server: &mut Server, wanted: &str) -> bool {
    let mut app = desk(server);
    let registry = app.wire.id();
    app.wire.send(1, 1, &words(&[registry]));
    globals(&app.wire.read(server), registry)
        .iter()
        .any(|(_, interface)| interface == wanted)
}

pub(super) struct Unready {
    pub(super) file: OwnedFd,
    done: PipeWriter,
    name: String,
}

impl Unready {
    pub(super) fn new() -> Unready {
        let (file, done): (PipeReader, PipeWriter) = pipe().unwrap();
        let name = format!("pipe:[{}]", fstat(&file).unwrap().st_ino);
        Unready {
            file: file.into(),
            done,
            name,
        }
    }

    pub(super) fn finish(&mut self) {
        self.done.write_all(&[1]).unwrap();
    }

    fn held(&self) -> usize {
        open_as(&self.name) - 2
    }
}

pub(super) struct Artist {
    pub(super) tree: Tree,
    door: u32,
}

impl Artist {
    pub(super) fn new(server: &mut Server, file: &OwnedFd) -> Artist {
        let mut tree = Tree::new(server, file);
        let door = tree.app.desk.door(server, LINUX_DMABUF, 5);
        Artist { tree, door }
    }

    pub(super) fn send(&mut self, object: u32, opcode: u32, args: &[u32]) {
        self.tree.app.desk.wire.send(object, opcode, &words(args));
    }

    fn plan(&mut self) -> u32 {
        let plan = self.tree.app.desk.wire.id();
        self.send(self.door, 1, &[plan]);
        plan
    }

    fn plane(&mut self, plan: u32, index: u32, (offset, stride): (u32, u32), file: BorrowedFd<'_>) {
        self.tree
            .app
            .desk
            .wire
            .send_file(plan, 1, &words(&[index, offset, stride, 0, 0]), file);
    }

    pub(super) fn picture(&mut self, file: BorrowedFd<'_>) -> u32 {
        let plan = self.plan();
        self.plane(plan, 0, (0, 4), file);
        let buffer = self.tree.app.desk.wire.id();
        self.send(plan, 3, &[buffer, 1, 1, ARGB, 0]);
        self.send(plan, 0, &[]);
        buffer
    }

    pub(super) fn read(&mut self, server: &mut Server) -> Vec<u8> {
        let heard = self.tree.app.desk.wire.id();
        self.send(1, 0, &[heard]);
        hears_all(server);
        server.answers_card_pictures(|_| true);
        server.tick();
        let events = self.tree.app.desk.wire.read(server);
        assert_eq!(server.said(), Vec::<String>::new());
        assert_eq!(error(&events), None);
        events
    }
}

fn one_picture(app: &mut App, door: u32, file: BorrowedFd<'_>) -> u32 {
    picture_of([1, 1], app, door, file)
}

pub(super) fn picture_of(size: [u32; 2], app: &mut App, door: u32, file: BorrowedFd<'_>) -> u32 {
    let [width, height] = size;
    let wire = &mut app.easel.desk.wire;
    let (plan, picture) = (wire.id(), wire.id());
    wire.send(door, 1, &words(&[plan]));
    wire.send_file(plan, 1, &words(&[0, 0, 4 * width, 0, 0]), file);
    wire.send(plan, 3, &words(&[picture, width, height, ARGB, 0]));
    wire.send(plan, 0, &[]);
    picture
}

pub(super) fn shown(server: &Server, surface: u32) -> Option<u32> {
    let surface = server
        .surfaces
        .iter()
        .find(|known| known.id().protocol_id() == surface)?;
    server
        .shown
        .on(&surface.id())
        .map(|buffer| buffer.id().protocol_id())
}

fn wakes(server: &mut Server) -> bool {
    let watched = server.poll_fd().unwrap();
    let mut ready = [PollFd::new(&watched, PollFlags::IN)];
    poll(&mut ready, Some(&Timespec::default())).unwrap() == 1
}

pub(super) fn all_done(artist: Artist, server: Server) {
    assert!(server.queued.is_empty());
    assert!(server.unfinished.is_empty());
    ends_clean(artist.tree.app, server);
}

pub(super) fn nothing_is_left(server: &mut Server) {
    stay(server, 0, "at the end");
    server.tick();
    assert!(server.held.is_empty());
    assert!(server.shown.is_empty());
    assert!(server.queued.is_empty());
    assert!(server.unfinished.is_empty());
    assert!(server.dma.is_quiet());
    assert!(server.points.is_quiet());
    assert!(server.leaving.is_empty());
    assert_eq!(server.waits.now(), 0);
    assert!(!wakes(server));
}

#[test]
fn apps_are_offered_pictures_of_the_graphics_card_only_while_bach_takes_them_from_new_apps() {
    let mut server = server();
    assert!(!offered(&mut server));
    ends_with(&mut server, readable());
    assert!(!offered(&mut server));
    server.takes_card_pictures(offer()).unwrap();
    assert!(offered(&mut server));
    server.takes_card_pictures(offer()).unwrap();
    assert!(offered(&mut server));
    ends_with(&mut server, readable());
    assert!(!offered(&mut server));
    server.takes_card_pictures(offer()).unwrap();
    assert!(offered(&mut server));
}

#[test]
fn an_offer_of_nothing_or_of_too_much_is_refused_and_apps_hear_nothing_of_it() {
    let file = memory("bach-card-refused");
    let mut server = server();
    let empty = Offer {
        formats: Vec::new(),
        ..offer()
    };
    let over = in_layouts(MOST_FORMATS + 1);
    for refused in [&empty, &over] {
        assert!(server.takes_card_pictures(refused.clone()).is_err());
        assert!(!offered(&mut server));
    }
    server.takes_card_pictures(offer()).unwrap();
    let mut artist = Artist::new(&mut server, &file);
    let listener = artist.tree.app.desk.wire.id();
    artist.send(artist.door, 2, &[listener]);
    artist.read(&mut server);
    for refused in [empty, over] {
        assert!(server.takes_card_pictures(refused).is_err());
        assert!(offered(&mut server));
    }
    server.no_new_card_pictures();
    assert!(!offered(&mut server));
    let told = artist.read(&mut server);
    assert!(!heard_from(&told, listener));
    let picture = artist.picture(file.as_fd());
    let window = artist.tree.app.surface();
    artist.tree.app.gives(window, picture);
    artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(picture));
    all_done(artist, server);
}

#[test]
fn a_card_with_as_many_layouts_as_bach_takes_is_told_in_events_an_app_can_read() {
    let file = memory("bach-card-many");
    let mut server = server();
    server
        .takes_card_pictures(in_layouts(MOST_FORMATS))
        .unwrap();
    let mut artist = Artist::new(&mut server, &file);
    let listener = artist.tree.app.desk.wire.id();
    artist.send(artist.door, 2, &[listener]);
    let mut told = artist.read(&mut server);
    while let more @ [_, ..] = artist.tree.app.desk.wire.take().as_slice() {
        told.extend(more);
    }
    let told = events(&told, listener);
    let mut heard: Vec<u16> = told
        .iter()
        .filter(|(kind, _)| *kind == TRANCHE_FORMATS)
        .flat_map(|(_, said)| {
            assert!(said.len() + 8 <= 4096);
            let wanted = word(said, 0) as usize;
            said[4..4 + wanted]
                .chunks_exact(2)
                .map(|index| u16::from_ne_bytes([index[0], index[1]]))
                .collect::<Vec<u16>>()
        })
        .collect();
    assert_eq!(heard.len(), MOST_FORMATS);
    heard.sort_unstable();
    heard.dedup();
    assert_eq!(heard.len(), MOST_FORMATS);
    let count = |wanted: u32| told.iter().filter(|(kind, _)| *kind == wanted).count();
    assert_eq!([count(MAIN_DEVICE), count(DONE)], [1, 1]);
    let mut older = desk(&mut server);
    let door = older.door(&mut server, LINUX_DMABUF, 3);
    let told = events(&older.wire.read(&mut server), door);
    assert_eq!(told.len(), MOST_FORMATS);
    drop(older);
    all_done(artist, server);
}

#[test]
fn an_app_that_binds_just_after_the_offer_ended_is_still_answered() {
    let file = memory("bach-card-late");
    let mut server = offering();
    let mut app = desk(&mut server);
    let registry = app.wire.id();
    app.wire.send(1, 1, &words(&[registry]));
    let name = globals(&app.wire.read(&mut server), registry)
        .into_iter()
        .find(|(_, interface)| interface == LINUX_DMABUF)
        .unwrap()
        .0;
    ends_with(&mut server, readable());
    let door = app.wire.id();
    app.wire
        .send(registry, 0, &bind(name, LINUX_DMABUF, 5, door));
    assert!(answered(&mut app.wire, &mut server));
    let later = Instant::now() + LINGER;
    let handle = server.handle.clone();
    server.dma.tidy(&handle, later);
    let door = app.wire.id();
    app.wire
        .send(registry, 0, &bind(name, LINUX_DMABUF, 5, door));
    hears_all(&mut server);
    server.flush().unwrap();
    assert!(app.wire.ended().1);
    drop(file);
    nothing_is_left(&mut server);
}

#[test]
fn an_older_app_is_told_the_formats_when_it_binds() {
    let mut server = offering();
    let mut app = desk(&mut server);
    let halves = |modifier: u64| {
        let half = |bits: u64| u32::try_from(bits & 0xffff_ffff).unwrap();
        (half(modifier >> 32), half(modifier))
    };
    let door = app.door(&mut server, LINUX_DMABUF, 3);
    let told = events(&app.wire.read(&mut server), door);
    let wanted: Vec<(u32, Vec<u8>)> = offer()
        .formats
        .iter()
        .map(|format| {
            let (high, low) = halves(format.modifier.into());
            (MODIFIER, words(&[format.code as u32, high, low]))
        })
        .collect();
    assert_eq!(told, wanted);
    let door = app.door(&mut server, LINUX_DMABUF, 1);
    let told = events(&app.wire.read(&mut server), door);
    assert_eq!(
        told,
        [ARGB, XRGB, NV12].map(|code| (FORMAT, words(&[code])))
    );
    let door = app.door(&mut server, LINUX_DMABUF, 5);
    assert_eq!(events(&app.wire.read(&mut server), door), []);
}

#[test]
fn an_app_that_asks_is_told_the_card_and_the_formats_and_again_when_they_change() {
    let file = memory("bach-card-told");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (window, menu) = (artist.tree.app.surface(), artist.tree.app.surface());
    let ids: Vec<u32> = (0..3).map(|_| artist.tree.app.desk.wire.id()).collect();
    artist.send(artist.door, 2, &[ids[0]]);
    artist.send(artist.door, 3, &[ids[1], window]);
    artist.send(artist.door, 3, &[ids[2], menu]);
    let told = artist.read(&mut server);
    let device = |bytes: &[u8], from: u32| {
        events(bytes, from)
            .into_iter()
            .filter(|(kind, _)| *kind == MAIN_DEVICE)
            .map(|(_, said)| u64::from_ne_bytes(said[4..12].try_into().unwrap()))
            .collect::<Vec<u64>>()
    };
    let formats = |bytes: &[u8], from: u32| {
        events(bytes, from)
            .into_iter()
            .filter(|(kind, _)| *kind == TRANCHE_FORMATS)
            .map(|(_, said)| word(&said, 0))
            .collect::<Vec<u32>>()
    };
    for id in &ids {
        assert_eq!(device(&told, *id), [0x1234]);
        assert_eq!(formats(&told, *id), [2 * 5]);
        assert_eq!(events(&told, *id).last().unwrap().0, DONE);
    }
    artist.tree.app.destroy(menu);
    artist.read(&mut server);
    server.takes_card_pictures(offer()).unwrap();
    let told = artist.read(&mut server);
    assert!(ids.iter().all(|id| !heard_from(&told, *id)));
    ends_with(&mut server, readable());
    let told = artist.read(&mut server);
    assert_eq!(formats(&told, ids[0]), [2]);
    assert_eq!(formats(&told, ids[1]), [2]);
    assert!(!heard_from(&told, ids[2]));
    artist.send(ids[1], 0, &[]);
    artist.read(&mut server);
    server.takes_card_pictures(offer()).unwrap();
    let told = artist.read(&mut server);
    assert!(heard_from(&told, ids[0]) && !heard_from(&told, ids[1]));
    assert_eq!(server.dma.listeners(), 2);
    drop(artist);
    nothing_is_left(&mut server);
}

#[test]
fn a_finished_picture_of_the_card_is_shown_at_once_and_free_when_another_comes() {
    let name = format!("bach-card-shown-{}", std::process::id());
    let file = memory(&name);
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let window = artist.tree.app.surface();
    let first = artist.picture(file.as_fd());
    artist.tree.app.gives(window, first);
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(first));
    assert!(!heard_from(&told, first));
    settles_at(&name, (3, 1), "with one picture");
    let plan = artist.plan();
    artist.plane(plan, 0, (0, 64), file.as_fd());
    artist.send(plan, 2, &[16, 16, XRGB, 0]);
    let told = events(&artist.read(&mut server), plan);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].0, CREATED);
    let second = word(&told[0].1, 0);
    artist.tree.app.gives(window, second);
    let told = artist.read(&mut server);
    assert_eq!(times_heard_from(&told, first), 1);
    assert_eq!(shown(&server, window), Some(second));
    let surface = server.surfaces[0].upgrade().unwrap();
    let on = server.shown.on(&surface.id()).unwrap();
    assert_eq!(buffer_dimensions(on), Some((16, 16).into()));
    artist.tree.app.gives(window, 0);
    let told = artist.read(&mut server);
    assert_eq!(times_heard_from(&told, second), 1);
    for object in [first, second, plan] {
        artist.tree.app.destroy(object);
    }
    artist.read(&mut server);
    settles_at(&name, (2, 1), "after both were destroyed");
    all_done(artist, server);
}

const ALREADY_USED: u32 = 0;
const PLANE_IDX: u32 = 1;
const PLANE_SET: u32 = 2;
const INCOMPLETE: u32 = 3;
const INVALID_FORMAT: u32 = 4;
const INVALID_DIMENSIONS: u32 = 5;
const OUT_OF_BOUNDS: u32 = 6;
const INVALID_WL_BUFFER: u32 = 7;

const WRONG: [(&str, u32); 22] = [
    ("a second picture from one description", ALREADY_USED),
    ("a plane for a used description", ALREADY_USED),
    ("a fifth plane", PLANE_IDX),
    ("a plane given twice", PLANE_SET),
    ("no plane", INCOMPLETE),
    ("a second plane and no first", INCOMPLETE),
    ("one plane of a picture that has two", INCOMPLETE),
    ("two planes of a picture that has one", INCOMPLETE),
    ("a format nobody knows", INVALID_FORMAT),
    ("a format that was not offered", INVALID_FORMAT),
    ("planes in two layouts", INVALID_FORMAT),
    ("a layout that was not offered", INVALID_FORMAT),
    ("no width", INVALID_DIMENSIONS),
    ("a height below nothing", INVALID_DIMENSIONS),
    ("more rows than the file has", OUT_OF_BOUNDS),
    ("an offset past the file", OUT_OF_BOUNDS),
    ("a second plane past the file", OUT_OF_BOUNDS),
    ("an offset and a row that overflow", OUT_OF_BOUNDS),
    ("rows too short for the width", OUT_OF_BOUNDS),
    ("rows of nothing", OUT_OF_BOUNDS),
    ("a picture upside down", INVALID_WL_BUFFER),
    ("a picture wider than any screen", INVALID_WL_BUFFER),
];

fn wrong(case: &str, artist: &mut Artist, file: &OwnedFd) {
    let drawing = Unready::new();
    let plan = artist.plan();
    let buffer = artist.tree.app.desk.wire.id();
    let whole = |artist: &mut Artist| artist.plane(plan, 0, (0, 4), file.as_fd());
    let mut asked = [buffer, 1, 1, ARGB, 0];
    match case {
        "a second picture from one description" | "a plane for a used description" => {
            whole(artist);
            artist.send(plan, 3, &asked);
            if case.starts_with("a plane") {
                return whole(artist);
            }
            asked[0] = artist.tree.app.desk.wire.id();
        }
        "a fifth plane" => return artist.plane(plan, 4, (0, 4), file.as_fd()),
        "a plane given twice" => {
            whole(artist);
            return whole(artist);
        }
        "no plane" => {}
        "a second plane and no first" => artist.plane(plan, 1, (0, 4), file.as_fd()),
        "one plane of a picture that has two" => {
            whole(artist);
            asked[3] = NV12;
        }
        "two planes of a picture that has one" => {
            whole(artist);
            artist.plane(plan, 1, (0, 4), file.as_fd());
        }
        "rows too short for the width" => {
            whole(artist);
            asked[1] = 1024;
        }
        "rows of nothing" => artist.plane(plan, 0, (0, 0), file.as_fd()),
        "a format nobody knows" => {
            whole(artist);
            asked[3] = 0x7777_7777;
        }
        "a format that was not offered" => {
            whole(artist);
            asked[3] = NEVER_OFFERED;
        }
        "planes in two layouts" => {
            whole(artist);
            let other = words(&[1, 0, 4, 0, 1]);
            artist
                .tree
                .app
                .desk
                .wire
                .send_file(plan, 1, &other, file.as_fd());
            return;
        }
        "no width" => {
            whole(artist);
            asked[1] = 0;
        }
        "a height below nothing" => {
            whole(artist);
            asked[2] = u32::MAX;
        }
        "more rows than the file has" => {
            artist.plane(plan, 0, (0, 1024), file.as_fd());
            asked[2] = 5;
        }
        "an offset past the file" => artist.plane(plan, 0, (4096, 4), file.as_fd()),
        "a second plane past the file" => {
            whole(artist);
            artist.plane(plan, 1, (4095, 128), file.as_fd());
            asked[3] = NV12;
        }
        "an offset and a row that overflow" => {
            artist.plane(plan, 0, (u32::MAX, u32::MAX), file.as_fd());
        }
        "a picture upside down" => {
            whole(artist);
            asked[4] = 1;
        }
        "a layout that was not offered" => {
            let tiled = words(&[0, 0, 4, 0x0100_0000, 2]);
            artist
                .tree
                .app
                .desk
                .wire
                .send_file(plan, 1, &tiled, file.as_fd());
        }
        "a picture wider than any screen" => {
            artist.plane(plan, 0, (0, 1 << 20), drawing.file.as_fd());
            asked[1] = 65_537;
        }
        other => unreachable!("{other}"),
    }
    artist.send(plan, 3, &asked);
}

#[test]
fn a_wrong_description_costs_only_the_app_that_sent_it() {
    let name = format!("bach-card-wrong-{}", std::process::id());
    let file = memory(&name);
    for (case, wanted) in WRONG {
        let mut server = offering();
        let mut neighbour = Artist::new(&mut server, &file);
        let mut artist = Artist::new(&mut server, &file);
        wrong(case, &mut artist, &file);
        hears_all(&mut server);
        server.flush().unwrap();
        let (told, closed) = artist.tree.app.desk.wire.ended();
        assert!(closed, "{case}");
        assert_eq!(error(&told).map(|(code, _)| code), Some(wanted), "{case}");
        stay(&mut server, 1, case);
        neighbour.read(&mut server);
        drop((artist, neighbour));
        nothing_is_left(&mut server);
        settles_at(&name, (1, 0), case);
    }
}

#[test]
fn an_app_that_asks_first_is_told_that_bach_cannot_use_a_picture() {
    let file = memory("bach-card-failed");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let drawing = Unready::new();
    let newest = artist.door;
    let older = artist.tree.app.desk.door(&mut server, LINUX_DMABUF, 3);
    let cases = [
        (older, [0, 2], 0, 1),
        (newest, [0, 0], 1, 1),
        (newest, [0, 0], 2, 1),
        (newest, [0, 0], 0, 65_537),
    ];
    for (door, [high, low], flags, width) in cases {
        artist.door = door;
        let plan = artist.plan();
        let plane = words(&[0, 0, 1 << 20, high, low]);
        let wire = &mut artist.tree.app.desk.wire;
        wire.send_file(plan, 1, &plane, drawing.file.as_fd());
        artist.send(plan, 2, &[width, 1, ARGB, flags]);
        let told = events(&artist.read(&mut server), plan);
        assert_eq!(told, [(FAILED, Vec::new())], "{low} {flags} {width}");
        artist.tree.app.destroy(plan);
    }
    artist.tree.app.destroy(older);
    artist.door = newest;
    artist.read(&mut server);
    all_done(artist, server);
}

#[test]
fn a_layout_never_offered_is_a_mistake_for_every_plane_in_any_order() {
    let name = "bach-card-modifiers";
    let file = memory(name);
    for order in [[(0, 0), (1, 7)], [(1, 7), (0, 0)], [(0, 7), (1, 0)]] {
        let mut server = offering();
        let mut artist = Artist::new(&mut server, &file);
        artist.door = artist.tree.app.desk.door(&mut server, LINUX_DMABUF, 4);
        let plan = artist.plan();
        for (index, layout) in order {
            let plane = words(&[index, 0, 4, 0, layout]);
            let wire = &mut artist.tree.app.desk.wire;
            wire.send_file(plan, 1, &plane, file.as_fd());
        }
        artist.send(plan, 2, &[1, 1, NV12, 0]);
        hears_all(&mut server);
        server.flush().unwrap();
        let (told, closed) = artist.tree.app.desk.wire.ended();
        assert!(closed, "{order:?}");
        let code = error(&told).map(|(code, _)| code);
        assert_eq!(code, Some(INVALID_FORMAT), "{order:?}");
        drop(artist);
        nothing_is_left(&mut server);
        settles_at(name, (1, 0), "after the app was let go");
    }
}

#[test]
fn a_format_whose_rows_bach_cannot_check_is_not_offered_line_by_line() {
    let odd = Fourcc::P210;
    let mut server = server();
    let only = Offer {
        formats: vec![format(odd, 0)],
        ..offer()
    };
    assert!(server.takes_card_pictures(only).is_err());
    assert!(!offered(&mut server));
    let mixed = Offer {
        formats: vec![
            format(odd, 0),
            format(odd, TILED),
            format(Fourcc::Argb8888, 0),
            format(Fourcc::Argb8888, 0),
        ],
        ..offer()
    };
    server.takes_card_pictures(mixed).unwrap();
    let mut app = desk(&mut server);
    let door = app.door(&mut server, LINUX_DMABUF, 3);
    let told: Vec<(u32, u32)> = events(&app.wire.read(&mut server), door)
        .iter()
        .map(|(_, said)| (word(said, 0), word(said, 8)))
        .collect();
    assert_eq!(told, [(odd as u32, 1), (ARGB, 0)]);
    let file = memory("bach-card-odd");
    for _ in 0..2 {
        let plan = app.wire.id();
        app.wire.send(door, 1, &words(&[plan]));
        for index in 0..2 {
            let plane = words(&[index, 0, 4, 0, 0]);
            app.wire.send_file(plan, 1, &plane, file.as_fd());
        }
        app.wire.send(plan, 2, &words(&[1, 1, odd as u32, 0]));
        let told = events(&app.wire.read(&mut server), plan);
        assert_eq!(told, [(FAILED, Vec::new())]);
    }
}

#[test]
fn a_layout_asked_for_while_the_news_of_its_end_was_on_its_way_is_taken() {
    let file = memory("bach-card-crossing");
    let mut server = server();
    let many = |from: usize| Offer {
        formats: (from..from + MOST_FORMATS)
            .map(|layout| format(Fourcc::Argb8888, layout as u64))
            .collect(),
        ..offer()
    };
    for turn in (0..4).rev() {
        server
            .takes_card_pictures(many(turn * MOST_FORMATS))
            .unwrap();
    }
    let mut artist = Artist::new(&mut server, &file);
    server.takes_card_pictures(many(4 * MOST_FORMATS)).unwrap();
    let window = artist.tree.app.surface();
    let picture = artist.picture(file.as_fd());
    artist.tree.app.gives(window, picture);
    artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(picture));
    all_done(artist, server);
}

#[test]
fn a_layout_offered_earlier_is_still_taken_after_the_offer_changed() {
    let file = memory("bach-card-earlier");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    ends_with(&mut server, readable());
    let plan = artist.plan();
    let tiled = words(&[0, 0, 4, 0x0100_0000, 1]);
    let wire = &mut artist.tree.app.desk.wire;
    wire.send_file(plan, 1, &tiled, file.as_fd());
    let buffer = artist.tree.app.desk.wire.id();
    artist.send(plan, 3, &[buffer, 1, 1, ARGB, 0]);
    artist.read(&mut server);
    artist.tree.app.destroy(plan);
    artist.read(&mut server);
    all_done(artist, server);
}

#[test]
fn a_picture_the_card_still_draws_is_shown_once_it_is_finished_and_nothing_else_waits() {
    let file = memory("bach-card-waits");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut other = Artist::new(&mut server, &file);
    let mut drawing = Unready::new();
    let (window, menu) = (artist.tree.app.surface(), artist.tree.app.surface());
    let before = artist.tree.app.buffer();
    artist.tree.app.gives(window, before);
    let slow = artist.picture(drawing.file.as_fd());
    let frame = artist.tree.frame(window);
    artist.tree.app.gives(window, slow);
    let quick = artist.tree.app.buffer();
    artist.tree.app.gives(menu, quick);
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(before));
    assert_eq!(shown(&server, menu), Some(quick));
    assert!(!heard_from(&told, frame) && !heard_from(&told, before));
    let elsewhere = other.tree.app.surface();
    let picture = other.picture(file.as_fd());
    other.tree.app.gives(elsewhere, picture);
    other.read(&mut server);
    let theirs = server.surfaces.last().unwrap().clone();
    assert!(server.shown.on(&theirs.id()).is_some());
    assert!(!wakes(&mut server));
    drawing.finish();
    assert!(wakes(&mut server));
    let told = artist.read(&mut server);
    assert!(!wakes(&mut server));
    assert_eq!(shown(&server, window), Some(slow));
    assert_eq!(times_heard_from(&told, frame), 1);
    assert_eq!(times_heard_from(&told, before), 1);
    drop(other);
    stay(&mut server, 1, "after the other app left");
    all_done(artist, server);
}

#[test]
fn a_window_whose_first_picture_is_not_finished_is_not_there_yet() {
    let file = memory("bach-card-first");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut drawing = Unready::new();
    let window = artist.tree.app.surface();
    let slow = artist.picture(drawing.file.as_fd());
    artist.tree.app.gives(window, slow);
    artist.read(&mut server);
    assert_eq!(shown(&server, window), None);
    drawing.finish();
    artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(slow));
    all_done(artist, server);
}

#[test]
fn a_surface_whose_first_picture_is_not_finished_cannot_become_a_bar() {
    let file = memory("bach-card-bar");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let shell = artist
        .tree
        .app
        .desk
        .door(&mut server, "zwlr_layer_shell_v1", 5);
    let drawing = Unready::new();
    let surface = artist.tree.app.surface();
    let slow = artist.picture(drawing.file.as_fd());
    artist.tree.app.gives(surface, slow);
    artist.read(&mut server);
    assert_eq!(shown(&server, surface), None);
    let role = artist.tree.app.desk.wire.id();
    let mut args = words(&[role, surface, 0, 2]);
    args.extend(super::wire::text("bar"));
    artist.tree.app.desk.wire.send(shell, 0, &args);
    let heard = artist.tree.app.desk.wire.read(&mut server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(2));
}

#[test]
fn a_popup_that_is_losing_its_picture_is_ended_when_a_bar_takes_it_again() {
    let mut server = offering();
    show(&mut server, &[one()]);
    let mut shelf = Shelf::new(&mut server, "card-popup");
    let (bar, _) = shelf.shows(&mut server, BAR);
    let desk = &mut shelf.hand.app.easel.desk;
    let door = desk.door(&mut server, LINUX_DMABUF, 5);
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    let elsewhere = shelf.hand.app.positioner((100, 100), (200, 20), true);
    for token in 0..ASKS {
        shelf.send(tip.popup, REPOSITION, &[elsewhere, token as u32]);
    }
    let mut drawing = Unready::new();
    let slow = one_picture(&mut shelf.hand.app, door, drawing.file.as_fd());
    let easel = &mut shelf.hand.app.easel;
    easel.gives(tip.surface, slow);
    easel.attach(tip.surface, 0);
    easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told(&heard, &tip).serials.len(), ASKS);
    assert!(!told(&heard, &tip).done);
    assert_eq!(server.waits.now(), 2);
    shelf.send(bar.role, GET_POPUP, &[tip.popup]);
    let mut heard = shelf.hand.heard(&mut server);
    drawing.finish();
    server.tick();
    heard.extend(shelf.hand.heard(&mut server));
    assert_eq!(server.waits.now(), 0);
    assert!(told(&heard, &tip).done);
    assert!(told(&heard, &tip).serials.is_empty());
    assert!(server.windows().popups().is_empty());
    assert!(server.shell.pops.is_empty());
}

#[test]
fn a_picture_that_a_popup_left_unfinished_is_not_shown_by_the_next_one_on_its_surface() {
    let mut server = offering();
    show(&mut server, &[one()]);
    let mut shelf = Shelf::new(&mut server, "card-next-popup");
    let (bar, _) = shelf.shows(&mut server, BAR);
    let desk = &mut shelf.hand.app.easel.desk;
    let door = desk.door(&mut server, LINUX_DMABUF, 5);
    let tip = tooltip(&mut shelf, &mut server, bar, (100, 20));
    server.offers_presentation();
    let desk = &mut shelf.hand.app.easel.desk;
    let clock = desk.door(&mut server, "wp_presentation", 2);
    let feedback = desk.wire.id();
    shelf.send(clock, 1, &[tip.surface, feedback]);
    let mut drawing = Unready::new();
    let slow = one_picture(&mut shelf.hand.app, door, drawing.file.as_fd());
    shelf.hand.app.easel.gives(tip.surface, slow);
    let heard = shelf.hand.heard(&mut server);
    let of_the_picture = |heard: &[(u32, u32, Vec<u8>)]| -> Vec<u32> {
        let own = heard.iter().filter(|(from, _, _)| *from == feedback);
        own.map(|(_, code, _)| *code).collect()
    };
    assert!(of_the_picture(&heard).is_empty());
    shelf.send(tip.popup, 0, &[]);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(of_the_picture(&heard), [2]);
    let positioner = shelf.hand.app.positioner((100, 100), (200, 20), true);
    let popup = shelf.hand.app.easel.desk.wire.id();
    shelf.send(tip.xdg, 2, &[popup, 0, positioner]);
    shelf.send(bar.role, GET_POPUP, &[popup]);
    let next = Menu { popup, ..tip };
    shelf.hand.heard(&mut server);
    assert_eq!(server.waits.now(), 1);
    drawing.finish();
    server.tick();
    let raw = shelf.hand.app.easel.desk.wire.read(&mut server);
    assert_eq!(server.waits.now(), 0);
    assert_eq!(shown(&server, tip.surface), None);
    assert!(told(&words_of(&raw), &next).serials.is_empty());
    assert_eq!(times_heard_from(&raw, slow), 1);
    shelf.hand.app.easel.commit(tip.surface);
    let heard = shelf.hand.heard(&mut server);
    assert_eq!(told(&heard, &next).serials.len(), 1);
    drawn(&mut shelf.hand, &heard, &next);
    shelf.hand.heard(&mut server);
    assert!(shown(&server, tip.surface).is_some());
    assert!(server.queued.is_empty());
}

#[test]
fn later_commits_wait_behind_an_unfinished_picture_and_are_applied_in_order() {
    let file = memory("bach-card-order");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (mut one, mut two) = (Unready::new(), Unready::new());
    let window = artist.tree.app.surface();
    let before = artist.tree.app.buffer();
    artist.tree.app.gives(window, before);
    let (slow, slower) = (
        artist.picture(one.file.as_fd()),
        artist.picture(two.file.as_fd()),
    );
    let mut frames = Vec::new();
    for picture in [slow, slower, before] {
        frames.push(artist.tree.frame(window));
        artist.tree.app.gives(window, picture);
    }
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 3);
    two.finish();
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(before));
    assert!(frames.iter().all(|frame| !heard_from(&told, *frame)));
    one.finish();
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(before));
    let heard: Vec<u32> = super::wire::senders(&told)
        .into_iter()
        .filter(|from| frames.contains(from))
        .collect();
    assert_eq!(heard, frames);
    let freed = [slow, slower, before].map(|picture| times_heard_from(&told, picture));
    assert_eq!(freed, [1, 1, 0]);
    all_done(artist, server);
}

#[test]
fn a_picture_that_still_waits_in_a_later_commit_is_not_free() {
    let file = memory("bach-card-again");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (mut one, mut two) = (Unready::new(), Unready::new());
    let window = artist.tree.app.surface();
    let before = artist.tree.app.buffer();
    artist.tree.app.gives(window, before);
    let (slow, slower) = (
        artist.picture(one.file.as_fd()),
        artist.picture(two.file.as_fd()),
    );
    for picture in [slow, slower, before] {
        artist.tree.app.gives(window, picture);
    }
    artist.read(&mut server);
    one.finish();
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(slow));
    assert!(!heard_from(&told, before));
    two.finish();
    let told = artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(before));
    assert!(!heard_from(&told, before));
    all_done(artist, server);
}

#[test]
fn a_window_and_its_parts_appear_together_once_every_picture_is_finished() {
    let file = memory("bach-card-parts");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (mut one, mut two) = (Unready::new(), Unready::new());
    let window = artist.tree.app.surface();
    let (part, _) = artist.tree.under(window);
    let (alone, role) = artist.tree.under(window);
    artist.tree.alone(role);
    let below = artist.picture(one.file.as_fd());
    let above = artist.picture(two.file.as_fd());
    artist.tree.app.gives(part, below);
    artist.tree.app.gives(window, above);
    let video = artist.tree.app.buffer();
    artist.tree.app.gives(alone, video);
    artist.read(&mut server);
    assert_eq!(shown(&server, alone), Some(video));
    two.finish();
    artist.read(&mut server);
    assert_eq!((shown(&server, part), shown(&server, window)), (None, None));
    one.finish();
    artist.read(&mut server);
    assert_eq!(shown(&server, part), Some(below));
    assert_eq!(shown(&server, window), Some(above));
    all_done(artist, server);
}

#[test]
fn a_part_keeps_the_scale_it_committed_while_its_window_waited() {
    let file = memory("bach-card-scale");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut drawing = Unready::new();
    let window = artist.tree.app.surface();
    let (part, _) = artist.tree.under(window);
    let slow = artist.picture(drawing.file.as_fd());
    artist.send(part, 8, &[2]);
    artist.tree.app.commit(part);
    artist.tree.app.gives(window, slow);
    artist.tree.app.commit(window);
    artist.send(part, 8, &[3]);
    artist.tree.app.commit(window);
    artist.read(&mut server);
    assert_eq!(scale_of(&server, part).0, 1);
    drawing.finish();
    artist.read(&mut server);
    assert_eq!(scale_of(&server, part).0, 2);
    artist.tree.app.commit(part);
    artist.tree.app.commit(window);
    artist.read(&mut server);
    assert_eq!(scale_of(&server, part).0, 3);
    all_done(artist, server);
}

#[test]
fn a_picture_destroyed_while_it_waits_is_still_shown_and_counts_until_bach_lets_go() {
    let file = memory("bach-card-destroyed");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut drawing = Unready::new();
    let window = artist.tree.app.surface();
    let slow = artist.picture(drawing.file.as_fd());
    artist.tree.app.gives(window, slow);
    artist.tree.app.destroy(slow);
    artist.read(&mut server);
    let cards = |server: &Server| {
        let mut apps = Vec::new();
        let backend = server.handle.backend_handle();
        backend.with_all_clients(|client| apps.push(client));
        server.held.of(&apps[0]).cards
    };
    assert_eq!((shown(&server, window), cards(&server)), (None, 1));
    drawing.finish();
    artist.read(&mut server);
    let surface = server.surfaces[0].upgrade().unwrap();
    assert!(server.shown.on(&surface.id()).is_some());
    assert_eq!((drawing.held(), cards(&server)), (1, 1));
    artist.tree.app.gives(window, 0);
    artist.read(&mut server);
    assert_eq!((drawing.held(), cards(&server)), (0, 0));
    drop(surface);
    all_done(artist, server);
}

#[test]
fn a_part_keeps_a_picture_destroyed_between_its_commit_and_that_of_its_window() {
    let file = memory("bach-card-between");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut drawing = Unready::new();
    let window = artist.tree.app.surface();
    let (ready, _) = artist.tree.under(window);
    let (slow, _) = artist.tree.under(window);
    let (late, _) = artist.tree.under(window);
    for (part, file) in [(ready, file.as_fd()), (slow, drawing.file.as_fd())] {
        let picture = artist.picture(file);
        artist.tree.app.gives(part, picture);
        artist.tree.app.destroy(picture);
    }
    let picture = artist.picture(file.as_fd());
    artist.send(late, 1, &[picture, 0, 0]);
    artist.tree.app.destroy(picture);
    artist.tree.app.commit(late);
    artist.read(&mut server);
    let below = artist.tree.app.buffer();
    artist.tree.app.gives(window, below);
    artist.read(&mut server);
    assert_eq!(server.shown.buffers(), 0);
    drawing.finish();
    artist.read(&mut server);
    let shows = |server: &Server, wanted: u32| {
        let mut surfaces = server.surfaces.iter();
        let surface = surfaces.find(|known| known.id().protocol_id() == wanted);
        server.shown.on(&surface.unwrap().id()).is_some()
    };
    let seen = [window, ready, slow, late].map(|surface| shows(&server, surface));
    assert_eq!(seen, [true, true, true, false]);
    all_done(artist, server);
}

#[test]
fn a_picture_that_replaces_one_that_waited_and_is_dead_when_committed_is_not_shown() {
    let file = memory("bach-card-replaced");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let never = Unready::new();
    let window = artist.tree.app.surface();
    let (middle, _) = artist.tree.under(window);
    let (part, role) = artist.tree.under(middle);
    artist.tree.alone(role);
    let first = artist.picture(file.as_fd());
    artist.tree.app.gives(part, first);
    artist.read(&mut server);
    artist.tree.app.destroy(middle);
    artist.read(&mut server);
    assert_eq!(server.joined.len(), 1);
    let second = artist.picture(never.file.as_fd());
    artist.send(part, 1, &[second, 0, 0]);
    artist.tree.app.destroy(second);
    artist.tree.app.commit(part);
    let told = artist.read(&mut server);
    assert_eq!(times_heard_from(&told, first), 1);
    assert!(server.joined.is_empty());
    assert!(server.unfinished.is_empty());
    assert!(server.shown.is_empty());
    all_done(artist, server);
}

#[test]
fn a_part_that_now_shows_by_itself_keeps_its_picture_destroyed_after_its_commit() {
    let file = memory("bach-card-alone");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let mut slow = Unready::new();
    let window = artist.tree.app.surface();
    let (ready, ready_role) = artist.tree.under(window);
    let (late, late_role) = artist.tree.under(window);
    for (part, file) in [(ready, file.as_fd()), (late, slow.file.as_fd())] {
        let picture = artist.picture(file);
        artist.tree.app.gives(part, picture);
        artist.tree.app.destroy(picture);
    }
    artist.read(&mut server);
    assert!(server.shown.is_empty());
    artist.tree.alone(ready_role);
    artist.tree.alone(late_role);
    artist.read(&mut server);
    assert_eq!(server.shown.buffers(), 1);
    assert!(!server.unfinished.is_empty());
    slow.finish();
    artist.read(&mut server);
    assert_eq!(server.shown.buffers(), 2);
    all_done(artist, server);
}

#[test]
fn a_window_waits_no_more_for_the_picture_of_a_part_that_is_gone() {
    let file = memory("bach-card-part-gone");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (never, mut later) = (Unready::new(), Unready::new());
    let window = artist.tree.app.surface();
    let (part, role) = artist.tree.under(window);
    let slow = artist.picture(never.file.as_fd());
    artist.tree.app.gives(part, slow);
    let picture = artist.tree.app.buffer();
    let frame = artist.tree.frame(window);
    artist.tree.app.gives(window, picture);
    let next = artist.picture(later.file.as_fd());
    artist.tree.app.gives(window, next);
    artist.read(&mut server);
    assert_eq!(shown(&server, window), None);
    artist.tree.app.destroy(part);
    let mut told = artist.read(&mut server);
    told.extend(artist.read(&mut server));
    assert_eq!(shown(&server, window), Some(picture));
    assert_eq!(
        [frame, slow].map(|from| times_heard_from(&told, from)),
        [1; 2]
    );
    later.finish();
    artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(next));
    artist.tree.app.destroy(role);
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 0);
    all_done(artist, server);
}

#[test]
fn a_part_that_goes_is_answered_in_the_order_it_asked() {
    let file = memory("bach-card-answers");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let drawing = Unready::new();
    let window = artist.tree.app.surface();
    let (part, _) = artist.tree.under(window);
    let first = artist.tree.frame(part);
    artist.tree.app.commit(part);
    let slow = artist.picture(drawing.file.as_fd());
    artist.tree.app.gives(window, slow);
    let second = artist.tree.frame(part);
    artist.tree.app.commit(part);
    let third = artist.tree.frame(part);
    let mut told = artist.read(&mut server);
    artist.tree.app.destroy(part);
    told.extend(artist.read(&mut server));
    let heard: Vec<u32> = super::wire::senders(&told)
        .into_iter()
        .filter(|from| [first, second, third].contains(from))
        .collect();
    assert_eq!(heard, [first, second, third]);
    drop(artist);
    nothing_is_left(&mut server);
}

#[test]
fn a_window_whose_picture_is_finished_between_two_turns_has_the_keyboard_at_the_next_tick() {
    let file = memory("bach-card-tick");
    let mut server = offering();
    server.screens(&lit(1280, 720));
    let mut app = App::new(&mut server, &name("card-tick"));
    let door = app.easel.desk.door(&mut server, LINUX_DMABUF, 5);
    let mut drawing = Unready::new();
    let win = app.window();
    app.easel.commit(win.surface);
    let heard = app.hears(&mut server, win);
    app.acks(win, heard.serials[0]);
    let slow = one_picture(&mut app, door, drawing.file.as_fd());
    app.easel.gives(win.surface, slow);
    app.hears(&mut server, win);
    assert_eq!(server.windows().keyboard(), None);
    assert!(!server.finishes());
    drawing.finish();
    server.tick();
    assert!(!server.finishes());
    server.flush().unwrap();
    let told = app.easel.desk.wire.take();
    let states = super::toplevels::heard_by(&super::toplevels::events(&told), win).states;
    assert_eq!(states, [vec![ACTIVATED]]);
    drop((app, file));
    nothing_is_left(&mut server);
}

#[test]
fn a_commit_that_waited_since_before_a_resize_does_not_end_the_wait_for_the_new_size() {
    let mut server = offering();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("card-resize"));
    let win = app.shows(&mut server, 640, 480);
    let door = app.easel.desk.door(&mut server, LINUX_DMABUF, 5);
    let mut drawing = Unready::new();
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let slow = one_picture(&mut app, door, drawing.file.as_fd());
    app.easel.gives(win.surface, slow);
    app.hears(&mut server, win);
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    let told = app.hears(&mut server, win);
    assert_eq!(told.sizes, [(800, 600)]);
    app.acks(win, *told.serials.last().unwrap());
    app.hears(&mut server, win);
    drawing.finish();
    let heard = wm.heard(&mut server);
    assert!(server.unfinished.is_empty());
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    app.claims(win, 800, 600);
    app.easel.commit(win.surface);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    let drawn = app.picture(800, 600);
    app.easel.gives(win.surface, drawn);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
}

#[test]
fn a_part_named_while_an_older_picture_waits_counts_with_its_own_commit() {
    let mut server = offering();
    server.screens(&lit(1920, 1080));
    let mut app = App::new(&mut server, &name("card-names"));
    let win = app.shows(&mut server, 640, 480);
    let door = app.easel.desk.door(&mut server, LINUX_DMABUF, 5);
    let mut drawing = Unready::new();
    let (mut wm, heard) = Wm::binds(&mut server);
    let window = wm.made(&heard, WINDOW)[0];
    let slow = picture_of([640, 480], &mut app, door, drawing.file.as_fd());
    app.easel.gives(win.surface, slow);
    app.hears(&mut server, win);
    wm.wire.send(window, PROPOSE, &words(&[800, 600]));
    wm.finish(&mut server, MANAGE_FINISH);
    let told = app.hears(&mut server, win);
    app.acks(win, *told.serials.last().unwrap());
    app.claims(win, 800, 600);
    app.easel.commit(win.surface);
    app.hears(&mut server, win);
    drawing.finish();
    let heard = wm.heard(&mut server);
    assert!(server.unfinished.is_empty());
    assert_eq!(wm.says(&heard, RENDER_START), 0);
    let drawn = app.picture(800, 600);
    app.easel.gives(win.surface, drawn);
    let heard = wm.heard(&mut server);
    assert_eq!(wm.says(&heard, RENDER_START), 1);
    let id = server.shell.tops[0].id;
    let size = server.windows().get(id).unwrap().size;
    assert_eq!(
        size,
        Some(bach_model::Size {
            width: 800,
            height: 600
        })
    );
}

#[test]
fn a_surface_that_goes_while_its_picture_waits_gives_everything_back() {
    let file = memory("bach-card-gone");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let drawing = Unready::new();
    let window = artist.tree.app.surface();
    let slow = artist.picture(drawing.file.as_fd());
    let next = artist.tree.app.buffer();
    let frames = [artist.tree.frame(window), artist.tree.frame(window)];
    artist.tree.app.gives(window, slow);
    artist.tree.app.gives(window, next);
    artist.read(&mut server);
    assert!(!server.unfinished.is_empty());
    artist.tree.app.destroy(window);
    let mut told = artist.read(&mut server);
    told.extend(artist.read(&mut server));
    let heard = [frames[0], frames[1], slow, next].map(|from| times_heard_from(&told, from));
    assert_eq!(heard, [1, 1, 1, 1]);
    assert_eq!(server.waits.now(), 0);
    assert!(server.unfinished.is_empty());
    artist.tree.app.destroy(slow);
    artist.read(&mut server);
    assert_eq!(drawing.held(), 0);
    all_done(artist, server);
}

#[test]
fn an_app_that_leaves_while_its_picture_waits_leaves_nothing() {
    let file = memory("bach-card-left");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let drawing = Unready::new();
    let window = artist.tree.app.surface();
    let (part, _) = artist.tree.under(window);
    for surface in [part, window, window] {
        let slow = artist.picture(drawing.file.as_fd());
        artist.tree.app.gives(surface, slow);
    }
    artist.read(&mut server);
    assert_eq!(drawing.held(), 3);
    drop(artist);
    nothing_is_left(&mut server);
    assert_eq!(drawing.held(), 0);
}

#[test]
fn pictures_shown_after_the_app_destroyed_them_count_for_its_limit() {
    let file = memory("bach-card-many");
    let mut server = server();
    server.held = Held::new(Limits {
        cards: 3,
        ..*server.held.limits()
    });
    server.takes_card_pictures(offer()).unwrap();
    let mut neighbour = Artist::new(&mut server, &file);
    let mut artist = Artist::new(&mut server, &file);
    for _ in 0..3 {
        let window = artist.tree.app.surface();
        let picture = artist.picture(file.as_fd());
        artist.tree.app.gives(window, picture);
        artist.tree.app.destroy(picture);
    }
    artist.read(&mut server);
    artist.picture(file.as_fd());
    hears_all(&mut server);
    server.flush().unwrap();
    let (told, closed) = artist.tree.app.desk.wire.ended();
    let (code, why) = error(&told).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(why.contains("more than 3 pictures drawn by"), "{why}");
    assert_eq!(server.farewells().len(), 1);
    stay(&mut server, 1, "after the greedy app was let go");
    neighbour.read(&mut server);
    drop((artist, neighbour));
    nothing_is_left(&mut server);
}

#[test]
fn a_picture_destroyed_just_before_makes_room_for_the_next() {
    let file = memory("bach-card-room");
    let mut server = server();
    server.held = Held::new(Limits {
        cards: 1,
        ..*server.held.limits()
    });
    server.takes_card_pictures(offer()).unwrap();
    let mut artist = Artist::new(&mut server, &file);
    let plans = [artist.plan(), artist.plan(), artist.plan()];
    for plan in plans {
        artist.plane(plan, 0, (0, 4), file.as_fd());
    }
    artist.read(&mut server);
    for plan in plans {
        let picture = artist.tree.app.desk.wire.id();
        artist.send(plan, 3, &[picture, 1, 1, ARGB, 0]);
        artist.tree.app.destroy(picture);
        artist.tree.app.destroy(plan);
    }
    artist.read(&mut server);
    all_done(artist, server);
}

#[test]
fn a_picture_destroyed_just_before_makes_room_for_a_commit_that_waits() {
    let file = memory("bach-card-queue");
    let mut server = server();
    server.held = Held::new(Limits {
        all_files: 14,
        ..*server.held.limits()
    });
    server.takes_card_pictures(offer()).unwrap();
    let mut artist = Artist::new(&mut server, &file);
    let mut slow = Unready::new();
    let window = artist.tree.app.surface();
    let drawn = artist.picture(slow.file.as_fd());
    artist.read(&mut server);
    let spare = artist.picture(file.as_fd());
    artist.read(&mut server);
    artist.tree.app.gives(window, drawn);
    for _ in 0..4 {
        artist.tree.app.commit(window);
    }
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 5);
    artist.tree.app.destroy(spare);
    for _ in 0..4 {
        artist.tree.app.commit(window);
    }
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 9);
    slow.finish();
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 0);
    all_done(artist, server);
}

#[test]
fn an_app_that_leaves_too_many_commits_behind_an_unfinished_picture_is_told_why() {
    let file = memory("bach-card-commits");
    let mut server = offering();
    server.held = Held::new(Limits {
        commits: 8,
        ..*server.held.limits()
    });
    let mut neighbour = Artist::new(&mut server, &file);
    let mut artist = Artist::new(&mut server, &file);
    let drawing = Unready::new();
    let window = artist.tree.app.surface();
    let slow = artist.picture(drawing.file.as_fd());
    artist.tree.app.gives(window, slow);
    for _ in 0..7 {
        artist.tree.app.commit(window);
    }
    artist.read(&mut server);
    assert_eq!(server.waits.now(), 8);
    artist.tree.app.commit(window);
    hears_all(&mut server);
    server.flush().unwrap();
    let (told, closed) = artist.tree.app.desk.wire.ended();
    let (code, why) = error(&told).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(why.contains("more than 8 of its commits wait"), "{why}");
    assert_eq!(server.farewells().len(), 1);
    stay(&mut server, 1, "after the greedy app was let go");
    neighbour.read(&mut server);
    drop((artist, neighbour));
    nothing_is_left(&mut server);
    assert_eq!(drawing.held(), 0);
}

#[test]
fn an_app_that_asks_for_too_many_frames_behind_an_unfinished_picture_is_told_why() {
    for commits_the_window in [true, false] {
        let file = memory("bach-card-frames");
        let mut server = offering();
        let mut artist = Artist::new(&mut server, &file);
        let drawing = Unready::new();
        let window = artist.tree.app.surface();
        let (part, _) = artist.tree.under(window);
        let slow = artist.picture(drawing.file.as_fd());
        artist.tree.app.gives(window, slow);
        for round in 0..UNCOMMITTED {
            artist.tree.frame(part);
            artist.tree.app.commit(part);
            if commits_the_window || round < UNCOMMITTED / 2 {
                artist.tree.app.commit(window);
            }
        }
        artist.read(&mut server);
        artist.tree.frame(part);
        artist.tree.app.commit(part);
        if commits_the_window {
            artist.tree.app.commit(window);
        }
        hears_all(&mut server);
        server.flush().unwrap();
        let (told, closed) = artist.tree.app.desk.wire.ended();
        let (code, why) = error(&told).unwrap();
        assert!(closed);
        assert_eq!(code, NO_MEMORY);
        assert!(why.contains("more than 64 frames"), "{why}");
        assert_eq!(server.farewells().len(), 1);
        drop(artist);
        nothing_is_left(&mut server);
    }
}

#[test]
fn a_picture_of_two_planes_waits_for_both() {
    let name = "bach-card-planes";
    let file = memory(name);
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let (mut one, mut two) = (Unready::new(), Unready::new());
    let window = artist.tree.app.surface();
    let plan = artist.plan();
    artist.plane(plan, 0, (0, 4), one.file.as_fd());
    artist.plane(plan, 1, (0, 4), two.file.as_fd());
    let slow = artist.tree.app.desk.wire.id();
    artist.send(plan, 3, &[slow, 3, 3, NV12, 0]);
    artist.tree.app.gives(window, slow);
    one.finish();
    artist.read(&mut server);
    assert!(!wakes(&mut server));
    assert_eq!(shown(&server, window), None);
    two.finish();
    artist.read(&mut server);
    assert_eq!(shown(&server, window), Some(slow));
    artist.tree.app.destroy(plan);
    all_done(artist, server);
}

#[test]
fn random_apps_that_draw_with_the_card_get_every_answer_and_leave_nothing() {
    for seed in SEEDS {
        random_artists(seed);
    }
}

fn random_artists(seed: u64) {
    let name = format!("bach-card-random-{}-{seed}", std::process::id());
    let file = memory(&name);
    let mut server = offering();
    let mut dice = Dice(seed);
    let (mut waited, mut finished) = (0, 0);
    for _ in 0..120 {
        let mut artist = Artist::new(&mut server, &file);
        let window = artist.tree.app.surface();
        let mut surfaces = vec![window];
        let mut roles: Vec<(u32, u32)> = Vec::new();
        let mut frames: Vec<(u32, u32)> = Vec::new();
        let mut drawings: Vec<Unready> = Vec::new();
        let mut heard = Vec::new();
        for _ in 0..80 {
            let surface = dice.pick(&surfaces);
            match dice.below(12) {
                0 if surfaces.len() < 6 => {
                    let (part, role) = artist.tree.under(surface);
                    if dice.below(3) == 0 {
                        artist.tree.alone(role);
                    }
                    surfaces.push(part);
                    roles.push((part, role));
                }
                1 if surface != window => {
                    artist.tree.app.destroy(surface);
                    surfaces.retain(|known| *known != surface);
                }
                2 | 3 => {
                    let picture = artist.picture(file.as_fd());
                    artist.tree.app.gives(surface, picture);
                    if dice.below(2) == 0 {
                        artist.tree.app.destroy(picture);
                    }
                }
                4..=6 => {
                    let drawing = Unready::new();
                    let picture = artist.picture(drawing.file.as_fd());
                    artist.tree.app.gives(surface, picture);
                    if dice.below(2) == 0 {
                        artist.tree.app.destroy(picture);
                    }
                    drawings.push(drawing);
                }
                7 | 8 if !drawings.is_empty() => {
                    let at = dice.below(u32::try_from(drawings.len()).unwrap()) as usize;
                    drawings.swap_remove(at).finish();
                    finished += 1;
                }
                9 => frames.push((surface, artist.tree.frame(surface))),
                _ => artist.tree.app.commit(surface),
            }
            heard.extend(artist.read(&mut server));
            waited += server.waits.now();
            assert!(server.leaving.is_empty(), "with seed {seed}");
        }
        if dice.below(2) == 0 {
            for mut drawing in drawings.drain(..) {
                drawing.finish();
            }
            for (_, role) in roles.iter().filter(|(part, _)| !surfaces.contains(part)) {
                artist.tree.app.destroy(*role);
            }
            for surface in surfaces.iter().rev() {
                artist.tree.app.commit(*surface);
            }
            heard.extend(artist.read(&mut server));
            heard.extend(artist.read(&mut server));
            assert_eq!(server.waits.now(), 0, "with seed {seed}");
            assert!(server.queued.is_empty(), "with seed {seed}");
            assert!(server.unfinished.is_empty(), "with seed {seed}");
            for surface in &surfaces {
                artist.tree.app.destroy(*surface);
            }
            heard.extend(artist.read(&mut server));
            heard.extend(artist.read(&mut server));
            for (surface, frame) in &frames {
                assert_eq!(times_heard_from(&heard, *frame), 1, "with seed {seed}");
                let asked: Vec<u32> = frames
                    .iter()
                    .filter(|(of, _)| of == surface)
                    .map(|(_, frame)| *frame)
                    .collect();
                let mut answered = super::wire::senders(&heard);
                answered.retain(|from| asked.contains(from));
                assert_eq!(answered, asked, "with seed {seed}");
            }
        }
        drop(artist);
        nothing_is_left(&mut server);
        assert!(drawings.iter().all(|drawing| drawing.held() == 0));
        settles_at(&name, (1, 0), "after a random app");
    }
    assert!(waited > 3000 && finished > 300, "{waited} {finished}");
}

#[test]
fn an_app_holds_one_description_and_one_picture_for_each_it_made() {
    let file = memory("bach-card-counted");
    let mut server = offering();
    let mut artist = Artist::new(&mut server, &file);
    let plan = artist.plan();
    let picture = artist.picture(file.as_fd());
    let listener = artist.tree.app.desk.wire.id();
    artist.send(artist.door, 2, &[listener]);
    artist.read(&mut server);
    let mut apps = Vec::new();
    let backend = server.handle.backend_handle();
    backend.with_all_clients(|client| apps.push(client));
    let kept = Tally {
        doors: 4,
        pools: 1,
        views: 1,
        cards: 1,
        plans: 1,
        ..Tally::default()
    };
    assert_eq!(server.held.of(&apps[0]), kept);
    for object in [plan, picture, listener, artist.door] {
        artist.tree.app.destroy(object);
    }
    artist.read(&mut server);
    let kept = Tally {
        doors: 3,
        pools: 1,
        ..Tally::default()
    };
    assert_eq!(server.held.of(&apps[0]), kept);
    all_done(artist, server);
}

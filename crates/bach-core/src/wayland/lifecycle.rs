use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use calloop::LoopHandle;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::process::{Resource as Limited, Rlimit, getrlimit, setrlimit};

use super::held::{Kind, Tally};
use super::outputs::tests::lit;
use super::pointed::StandIn;
use super::wire::{
    Desk, Wire, answered, bind, desk, error, heard_from, hears_all, live_surfaces, senders, words,
};
use super::*;

const INVALID_METHOD: u32 = 1;
const READ_AT_ONCE: usize = 4096;
const FILES_AT_ONCE: usize = 28;
const FILES_THAT_WAIT: usize = 1024;

pub(super) fn memory(name: &str) -> OwnedFd {
    let file = memfd_create(name, MemfdFlags::CLOEXEC).unwrap();
    ftruncate(&file, 4096).unwrap();
    file
}

pub(super) fn open_as(name: &str) -> usize {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .filter(|target| target.to_string_lossy().contains(name))
        .count()
}

fn mapped_as(name: &str) -> usize {
    std::fs::read_to_string("/proc/self/maps")
        .unwrap()
        .lines()
        .filter(|line| line.contains(name))
        .count()
}

pub(super) fn settles_at(name: &str, wanted: (usize, usize), when: &str) {
    let until = Instant::now() + Duration::from_secs(5);
    while (open_as(name), mapped_as(name)) != wanted && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!((open_as(name), mapped_as(name)), wanted, "{when}");
}

struct Drawing {
    desk: Desk,
    pool: u32,
    buffer: u32,
    surface: u32,
    region: u32,
}

fn drawing(server: &mut Server, file: &OwnedFd) -> Drawing {
    let mut desk = desk(server);
    let pool = desk.wire.id();
    desk.wire
        .send_file(desk.shm, 0, &words(&[pool, 4096]), file.as_fd());
    let buffer = desk.wire.id();
    desk.wire.send(pool, 0, &words(&[buffer, 0, 1, 1, 4, 0]));
    let surface = desk.wire.id();
    desk.wire.send(desk.compositor, 0, &words(&[surface]));
    let region = desk.wire.id();
    desk.wire.send(desk.compositor, 1, &words(&[region]));
    desk.wire.send(surface, 1, &words(&[buffer, 0, 0]));
    let shown = desk.wire.id();
    desk.wire.send(surface, 3, &words(&[shown]));
    desk.wire.send(surface, 6, &[]);
    desk.wire.send(surface, 1, &words(&[buffer, 0, 0]));
    let asked = desk.wire.id();
    desk.wire.send(surface, 3, &words(&[asked]));
    hears_all(server);
    Drawing {
        desk,
        pool,
        buffer,
        surface,
        region,
    }
}

pub(super) fn server() -> Server {
    let mut server = Server::new().unwrap();
    assert!(server.said().len() <= 1);
    server
}

pub(super) fn stay(server: &mut Server, apps: usize, when: &str) {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        hears_all(server);
        if server.clients() == apps || Instant::now() > until {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(server.clients(), apps, "{when}");
}

pub(super) fn said_goodbye(server: &mut Server, why: &str) {
    let app = format!("a Wayland client (process {})", std::process::id());
    said_goodbye_to(server, &app, why);
}

pub(super) fn said_goodbye_to(server: &mut Server, who: &str, why: &str) {
    let gone = server.farewells();
    assert_eq!(gone.len(), 1, "{gone:?}");
    let gone = &gone[0];
    let left = format!("{who} was disconnected: ");
    assert!(gone.recorded.starts_with(&left), "{gone:?}");
    assert!(gone.recorded.contains(why), "{gone:?}");
}

fn nothing_is_left(server: &mut Server) {
    stay(server, 0, "at the end");
    server.tick();
    server.flush().unwrap();
    assert!(server.held.is_empty());
    assert!(server.shown.is_empty());
    assert!(server.joined.is_empty());
    assert!(server.leaving.is_empty());
    assert_eq!(server.waits.now(), 0);
    assert!(server.waiting.is_empty());
    assert_eq!(live_surfaces(server), 0);
}

#[test]
fn a_thousand_apps_come_and_go_and_nothing_is_left() {
    let name = format!("bach-thousand-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    settles_at(&name, (1, 0), "at the end");
    for batch in 0..25 {
        let mut apps: Vec<Drawing> = (0..40).map(|_| drawing(&mut server, &file)).collect();
        assert_eq!(server.clients(), 40);
        settles_at(&name, (41, 40), &format!("{batch}"));
        let mut staying = Vec::new();
        for (at, mut app) in apps.drain(..).enumerate() {
            match at % 4 {
                0 => {
                    app.desk.wire.send(app.region, 0, &[]);
                    app.desk.wire.send(app.buffer, 0, &[]);
                    app.desk.wire.send(app.pool, 1, &[]);
                    app.desk.wire.send(app.surface, 0, &[]);
                }
                1 => {}
                2 => app.desk.wire.raw(&words(&[app.surface, (24 << 16) | 2, 0])),
                _ => {
                    staying.push(app);
                    continue;
                }
            }
            hears_all(&mut server);
            drop(app);
        }
        stay(&mut server, staying.len(), "after three in four left");
        server.tick();
        settles_at(
            &name,
            (1 + staying.len(), staying.len()),
            &format!("{batch}"),
        );
        drop(staying);
        nothing_is_left(&mut server);
        settles_at(&name, (1, 0), &format!("{batch}"));
    }
    let mut after = desk(&mut server);
    assert!(answered(&mut after.wire, &mut server));
}

fn one_too_many(kind: Kind, most: usize, app: &mut Desk, file: &OwnedFd, server: &mut Server) {
    let mut pool = 0;
    if matches!(kind, Kind::Buffer) {
        pool = app.wire.id();
        app.wire
            .send_file(app.shm, 0, &words(&[pool, 4096]), file.as_fd());
    }
    let (mut subcompositor, mut parent) = (0, 0);
    if matches!(kind, Kind::Subsurface) {
        subcompositor = app.wire.id();
        let door = bind(app.names.2, "wl_subcompositor", 1, subcompositor);
        app.wire.send(app.registry, 0, &door);
        parent = app.wire.id();
        app.wire.send(app.compositor, 0, &words(&[parent]));
    }
    let mut shell = 0;
    if matches!(kind, Kind::Shell) {
        shell = app.wire.id();
        let door = bind(app.names.3, "xdg_wm_base", 1, shell);
        app.wire.send(app.registry, 0, &door);
    }
    let mut viewporter = 0;
    if matches!(kind, Kind::View) {
        viewporter = app.door(server, "wp_viewporter", 1);
    }
    let mut cards = 0;
    if matches!(kind, Kind::Card | Kind::Plan) {
        server.takes_card_pictures(super::dmas::offer()).unwrap();
        cards = app.door(server, "zwp_linux_dmabuf_v1", 5);
    }
    let (mut outputs, mut output) = (0, 0);
    if matches!(kind, Kind::Output) {
        server.outputs(&[lit(1, "DP-1")]);
        outputs = app.door(server, "zxdg_output_manager_v1", 3);
        output = app.door(server, "wl_output", 2);
    }
    let mut timelines = 0;
    if matches!(kind, Kind::Timeline) {
        server.takes_points(Some(Box::new(StandIn::default())));
        timelines = app.door(server, "wp_linux_drm_syncobj_manager_v1", 1);
    }
    for made in 0..=most {
        let id = app.wire.id();
        match kind {
            Kind::Door => {
                let door = bind(app.names.0, "wl_compositor", 4, id);
                app.wire.send(app.registry, 0, &door);
            }
            Kind::Output => app.wire.send(outputs, 1, &words(&[id, output])),
            Kind::Surface => app.wire.send(app.compositor, 0, &words(&[id])),
            Kind::Region => app.wire.send(app.compositor, 1, &words(&[id])),
            Kind::Subsurface => {
                app.wire.send(app.compositor, 0, &words(&[id]));
                let role = app.wire.id();
                app.wire.send(subcompositor, 1, &words(&[role, id, parent]));
                app.wire.send(id, 0, &[]);
            }
            Kind::Pool => app
                .wire
                .send_file(app.shm, 0, &words(&[id, 4096]), file.as_fd()),
            Kind::Buffer => app.wire.send(pool, 0, &words(&[id, 0, 1, 1, 4, 0])),
            Kind::Shell => app.wire.send(shell, 1, &words(&[id])),
            Kind::View => {
                app.wire.send(app.compositor, 0, &words(&[id]));
                let view = app.wire.id();
                app.wire.send(viewporter, 1, &words(&[view, id]));
                app.wire.send(id, 0, &[]);
            }
            Kind::Plan => app.wire.send(cards, 1, &words(&[id])),
            Kind::Card => {
                app.wire.send(cards, 1, &words(&[id]));
                app.wire
                    .send_file(id, 1, &words(&[0, 0, 4, 0, 0]), file.as_fd());
                let picture = app.wire.id();
                let argb = smithay::backend::allocator::Fourcc::Argb8888 as u32;
                app.wire.send(id, 3, &words(&[picture, 1, 1, argb, 0]));
                app.wire.send(id, 0, &[]);
            }
            Kind::Timeline => app
                .wire
                .send_file(timelines, 2, &words(&[id]), file.as_fd()),
            Kind::Device => unreachable!("one keyboard too many is tested in hands.rs"),
        }
        if made % 50 == 49 && made < most {
            hears_all(server);
        }
    }
}

#[test]
fn the_app_that_holds_one_too_many_is_told_why_and_let_go_alone() {
    let name = format!("bach-too-many-{}", std::process::id());
    let file = memory(&name);
    for (kind, word_for_it) in [
        (Kind::Door, "doors"),
        (Kind::Output, "monitors"),
        (Kind::Surface, "surfaces"),
        (Kind::Region, "regions"),
        (Kind::Subsurface, "subsurfaces"),
        (Kind::Pool, "pools"),
        (Kind::Buffer, "buffers"),
        (Kind::Shell, "windows"),
        (Kind::View, "viewports"),
        (Kind::Card, "pictures drawn by the graphics card"),
        (Kind::Plan, "pictures of the graphics card at once"),
        (Kind::Timeline, "timelines"),
    ] {
        let mut server = server();
        let limits = *server.held.limits();
        let most = match kind {
            Kind::Door => limits.doors - 2,
            Kind::Output => limits.outputs - 1,
            Kind::Surface => limits.surfaces,
            Kind::Region => limits.regions,
            Kind::Subsurface => limits.subsurfaces,
            Kind::Pool => limits.pools,
            Kind::Buffer => limits.buffers,
            Kind::Shell => limits.shells,
            Kind::Device => limits.devices,
            Kind::View => limits.views,
            Kind::Card => limits.cards,
            Kind::Plan => limits.plans,
            Kind::Timeline => limits.timelines,
        };
        let mut neighbour = drawing(&mut server, &file);
        let kept = Tally {
            doors: 2,
            outputs: 0,
            surfaces: 1,
            regions: 1,
            subsurfaces: 0,
            pools: 1,
            buffers: 1,
            shells: 0,
            devices: 0,
            views: 0,
            cards: 0,
            plans: 0,
            timelines: 0,
        };
        let mut greedy = desk(&mut server);
        one_too_many(kind, most - 1, &mut greedy, &file, &mut server);
        hears_all(&mut server);
        assert_eq!(server.said(), Vec::<String>::new(), "{kind:?}");
        assert_eq!(server.clients(), 2, "{kind:?}");
        drop(greedy);
        stay(&mut server, 1, "after the app at its limit left");
        let mut greedy = desk(&mut server);
        one_too_many(kind, most, &mut greedy, &file, &mut server);
        hears_all(&mut server);
        server.flush().unwrap();
        let (events, closed) = greedy.wire.ended();
        let (code, why) = error(&events).unwrap();
        assert!(closed, "{kind:?}");
        assert_eq!(code, NO_MEMORY, "{kind:?}");
        assert!(
            why.contains("more than") && why.contains(word_for_it),
            "{why}"
        );
        let gone = server.farewells();
        assert_eq!(gone.len(), 1, "{kind:?}");
        let said = &gone[0].recorded;
        assert!(said.contains(&format!("process {}", std::process::id())));
        assert!(said.contains("was disconnected") && said.contains(word_for_it));
        assert_eq!(server.clients(), 1, "{kind:?}");
        assert!(answered(&mut neighbour.desk.wire, &mut server), "{kind:?}");
        let mut all = Vec::new();
        server
            .handle
            .backend_handle()
            .with_all_clients(|client| all.push(client));
        assert_eq!(server.held.of(&all[0]), kept, "{kind:?}");
        drop(neighbour);
        nothing_is_left(&mut server);
    }
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn all_apps_together_cannot_take_more_surfaces_than_bach_has_room_for() {
    let server = server();
    let limits = *server.held.limits();
    takes_no_more_surfaces_than(limits, server);
}

#[test]
fn the_last_app_takes_what_is_left_of_the_surfaces_of_all() {
    let mut server = server();
    let limits = Limits::with_room_for(3000);
    assert_ne!(limits.all_surfaces % limits.surfaces, 0);
    server.held = Held::new(limits);
    takes_no_more_surfaces_than(limits, server);
}

fn takes_no_more_surfaces_than(limits: Limits, mut server: Server) {
    let mut full = Vec::new();
    let mut left = limits.all_surfaces;
    while left > 0 {
        let mut app = desk(&mut server);
        let takes = left.min(limits.surfaces);
        for made in 0..takes {
            let id = app.wire.id();
            app.wire.send(app.compositor, 0, &words(&[id]));
            if made % 50 == 49 {
                hears_all(&mut server);
            }
        }
        hears_all(&mut server);
        left -= takes;
        full.push(app);
    }
    assert_eq!(server.clients(), full.len());
    assert_eq!(live_surfaces(&mut server), limits.all_surfaces);
    let mut late = desk(&mut server);
    let id = late.wire.id();
    late.wire.send(late.compositor, 0, &words(&[id]));
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = late.wire.ended();
    assert!(closed);
    assert!(error(&events).unwrap().1.contains("all apps together"));
    assert_eq!(server.clients(), full.len());
    for app in &mut full {
        assert!(answered(&mut app.wire, &mut server));
    }
    full.pop();
    stay(&mut server, full.len(), "after one app left");
    let mut next = desk(&mut server);
    let id = next.wire.id();
    next.wire.send(next.compositor, 0, &words(&[id]));
    assert!(answered(&mut next.wire, &mut server));
    drop((full, next));
    nothing_is_left(&mut server);
}

fn broken(case: &str, app: &mut Drawing, file: &OwnedFd) {
    let wire = &mut app.desk.wire;
    match case {
        "an object that does not exist" => wire.send(999, 0, &[]),
        "a request the display does not have" => wire.send(1, 7, &[]),
        "a request the compositor does not have" => wire.send(app.desk.compositor, 9, &[]),
        "a message shorter than its own header" => wire.raw(&words(&[1, 4 << 16])),
        "a size that is no whole number of words" => wire.raw(&words(&[1, 10 << 16, 2, 0])),
        "a message longer than Bach reads at once" => {
            wire.raw(&words(&[app.surface, (0xfffc << 16) | 2]));
            wire.raw(&[0u8; 8192]);
        }
        "a text longer than its message" => {
            wire.send(
                app.desk.registry,
                0,
                &words(&[app.desk.names.0, 4000, 0, 4, 77]),
            );
        }
        "a bind with no name" => {
            let id = wire.id();
            wire.send(app.desk.registry, 0, &words(&[app.desk.names.0, 0, 4, id]));
        }
        "a new object under a number in use" => {
            wire.send(app.desk.compositor, 0, &words(&[app.surface]));
        }
        "a new object under a number far away" => {
            wire.send(app.desk.compositor, 0, &words(&[5000]));
        }
        "a region where a buffer belongs" => {
            wire.send(app.surface, 1, &words(&[app.region, 0, 0]));
        }
        "an object that was destroyed" => {
            wire.send(app.region, 0, &[]);
            wire.send(app.region, 1, &words(&[0, 0, 1, 1]));
        }
        "a pool with no file" => {
            let pool = wire.id();
            wire.send(app.desk.shm, 0, &words(&[pool, 4096]));
        }
        "a pool of no size" => {
            let pool = wire.id();
            wire.send_file(app.desk.shm, 0, &words(&[pool, 0]), file.as_fd());
        }
        "a pool of a size below nothing" => {
            let pool = wire.id();
            wire.send_file(app.desk.shm, 0, &words(&[pool, u32::MAX]), file.as_fd());
        }
        "a pool in a file that cannot be mapped" => {
            let pool = wire.id();
            let null = File::open("/dev/null").unwrap();
            wire.send_file(app.desk.shm, 0, &words(&[pool, 4096]), null.as_fd());
        }
        "a buffer larger than its pool" => {
            let buffer = wire.id();
            wire.send(app.pool, 0, &words(&[buffer, 0, 64, 64, 256, 0]));
        }
        "a buffer with rows of no length" => {
            let buffer = wire.id();
            wire.send(app.pool, 0, &words(&[buffer, 0, 1, 1, 0, 0]));
        }
        "a buffer of a width below nothing" => {
            let buffer = wire.id();
            wire.send(app.pool, 0, &words(&[buffer, 0, u32::MAX, 1, 4, 0]));
        }
        "a buffer whose size overflows" => {
            let buffer = wire.id();
            let huge = u32::try_from(i32::MAX).unwrap();
            wire.send(app.pool, 0, &words(&[buffer, 0, huge / 4, huge, huge, 0]));
        }
        "a buffer in a format nobody knows" => {
            let buffer = wire.id();
            wire.send(app.pool, 0, &words(&[buffer, 0, 1, 1, 4, 0x7777_7777]));
        }
        "a pool made smaller" => wire.send(app.pool, 2, &words(&[16])),
        "a service Bach does not offer" => {
            let id = wire.id();
            wire.send(app.desk.registry, 0, &bind(99, "wl_seat", 1, id));
        }
        "a service in a version Bach does not have" => {
            let id = wire.id();
            let door = bind(app.desk.names.0, "wl_compositor", 99, id);
            wire.send(app.desk.registry, 0, &door);
        }
        "bytes that mean nothing" => {
            wire.raw(&[0xa5u8; 64]);
        }
        other => unreachable!("{other}"),
    }
}

const BROKEN: [&str; 25] = [
    "an object that does not exist",
    "a bind with no name",
    "a request the display does not have",
    "a request the compositor does not have",
    "a message shorter than its own header",
    "a size that is no whole number of words",
    "a message longer than Bach reads at once",
    "a text longer than its message",
    "a new object under a number in use",
    "a new object under a number far away",
    "a region where a buffer belongs",
    "an object that was destroyed",
    "a pool with no file",
    "a pool of no size",
    "a pool of a size below nothing",
    "a pool in a file that cannot be mapped",
    "a buffer larger than its pool",
    "a buffer with rows of no length",
    "a buffer of a width below nothing",
    "a buffer whose size overflows",
    "a buffer in a format nobody knows",
    "a pool made smaller",
    "a service Bach does not offer",
    "a service in a version Bach does not have",
    "bytes that mean nothing",
];

const WAITS_FOR_THE_REST: [&str; 3] = [
    "a size that is no whole number of words",
    "a text longer than its message",
    "a pool with no file",
];

const UNREADABLE: [&str; 5] = [
    "an object that does not exist",
    "a request the display does not have",
    "a request the compositor does not have",
    "a message shorter than its own header",
    "a size that is no whole number of words",
];

#[test]
fn an_app_that_goes_by_itself_gets_no_line_also_when_bach_was_writing_to_it() {
    let mut server = server();
    let app = desk(&mut server);
    drop(app);
    stay(&mut server, 0, "after an app left");
    assert_eq!(server.farewells(), []);
    let mut app = desk(&mut server);
    let asked = app.wire.id();
    app.wire.send(1, 0, &words(&[asked]));
    drop(app);
    stay(&mut server, 0, "after an app asked something and left");
    server.flush().unwrap();
    assert_eq!(server.farewells(), []);
    nothing_is_left(&mut server);
}

#[test]
fn a_broken_request_costs_only_the_app_that_sent_it() {
    let name = format!("bach-broken-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut neighbour = drawing(&mut server, &file);
    for case in BROKEN {
        let mut app = drawing(&mut server, &file);
        assert_eq!(server.clients(), 2, "{case}");
        broken(case, &mut app, &file);
        hears_all(&mut server);
        server.flush().unwrap();
        if WAITS_FOR_THE_REST.contains(&case) {
            assert_eq!(server.clients(), 2, "{case}");
            assert!(answered(&mut neighbour.desk.wire, &mut server), "{case}");
            app.desk.wire.raw(&[0u8; 8192]);
            hears_all(&mut server);
            server.flush().unwrap();
        }
        assert_eq!(server.clients(), 1, "{case}");
        assert!(app.desk.wire.ended().1, "{case}");
        assert!(answered(&mut neighbour.desk.wire, &mut server), "{case}");
        let shown = neighbour.desk.wire.id();
        neighbour
            .desk
            .wire
            .send(neighbour.surface, 3, &words(&[shown]));
        neighbour.desk.wire.send(neighbour.surface, 6, &[]);
        hears_all(&mut server);
        server.tick();
        server.flush().unwrap();
        let events = neighbour.desk.wire.take();
        assert!(heard_from(&events, shown), "{case}");
        settles_at(&name, (2, 1), case);
        let gone = server.farewells();
        assert_eq!(gone.len(), 1, "{case}");
        let unread = "it sent something that is no valid request";
        if UNREADABLE.contains(&case) {
            assert!(gone[0].recorded.ends_with(unread), "{case}: {gone:?}");
        }
    }
    drop(neighbour);
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

fn lost_picture(wire: &mut Wire, shm: u32, file: &OwnedFd, surface: u32, commits: bool) {
    let pool = wire.id();
    wire.send_file(shm, 0, &words(&[pool, 4096]), file.as_fd());
    let buffer = wire.id();
    wire.send(pool, 0, &words(&[buffer, 0, 1, 1, 4, 0]));
    wire.send(surface, 1, &words(&[buffer, 0, 0]));
    if commits {
        wire.send(surface, 6, &[]);
    }
    wire.send(buffer, 0, &[]);
    wire.send(pool, 1, &[]);
}

#[test]
fn files_held_for_what_surfaces_show_and_wait_for_fit_what_the_process_may_open() {
    let name = format!("bach-waits-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let room = 96;
    let limits = Limits::with_room_for(held::RESERVE + room);
    assert_eq!(limits.all_surfaces % limits.surfaces, 0);
    assert!(limits.surfaces > 1);
    server.held = Held::new(limits);
    let mut apps = Vec::new();
    let mut held = 0;
    for _ in 0..limits.all_surfaces / limits.surfaces {
        let mut app = desk(&mut server);
        let subcompositor = app.wire.id();
        let door = bind(app.names.2, "wl_subcompositor", 1, subcompositor);
        app.wire.send(app.registry, 0, &door);
        let window = app.wire.id();
        app.wire.send(app.compositor, 0, &words(&[window]));
        lost_picture(&mut app.wire, app.shm, &file, window, true);
        lost_picture(&mut app.wire, app.shm, &file, window, false);
        held += 2;
        for _ in 1..limits.surfaces {
            let part = app.wire.id();
            app.wire.send(app.compositor, 0, &words(&[part]));
            lost_picture(&mut app.wire, app.shm, &file, part, true);
            let role = app.wire.id();
            app.wire
                .send(subcompositor, 1, &words(&[role, part, window]));
            lost_picture(&mut app.wire, app.shm, &file, part, true);
            lost_picture(&mut app.wire, app.shm, &file, part, false);
            held += held::FILES_OF_A_SURFACE;
            hears_all(&mut server);
        }
        apps.push(app);
    }
    assert_eq!(server.said(), Vec::<String>::new());
    assert_eq!(server.clients(), apps.len());
    assert_eq!(live_surfaces(&mut server), limits.all_surfaces);
    assert_eq!(server.waits.now(), 0);
    settles_at(
        &name,
        (1 + held, held),
        "while every surface shows a destroyed buffer, and every subsurface has another that waits for its parent and a third that waits for a commit",
    );
    assert!(held <= held::FILES_OF_A_SURFACE * limits.all_surfaces);
    let most = held::FILES_OF_A_SURFACE * limits.all_surfaces + limits.all_files;
    assert!(most <= usize::try_from(room).unwrap());
    let mut late = desk(&mut server);
    let surface = late.wire.id();
    late.wire.send(late.compositor, 0, &words(&[surface]));
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = late.wire.ended();
    let (code, why) = error(&events).unwrap();
    assert!(closed);
    assert_eq!(code, NO_MEMORY);
    assert!(why.contains("all apps together already hold"), "{why}");
    assert_eq!(server.clients(), apps.len());
    drop((apps, late));
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn an_app_that_binds_with_no_name_is_told_so_and_let_go_alone() {
    let mut server = server();
    let mut neighbour = desk(&mut server);
    let mut app = desk(&mut server);
    let id = app.wire.id();
    app.wire
        .send(app.registry, 0, &words(&[app.names.0, 0, 4, id]));
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = app.wire.ended();
    let (code, why) = error(&events).unwrap();
    assert!(closed);
    assert_eq!(code, INVALID_METHOD);
    assert!(why.contains("wl_registry") && why.contains("bind"), "{why}");
    assert_eq!(server.clients(), 1);
    assert!(answered(&mut neighbour.wire, &mut server));
    drop((neighbour, app));
    nothing_is_left(&mut server);
}

#[test]
fn an_app_that_floods_bach_is_read_a_part_at_a_time_and_the_others_every_time() {
    use std::io::Write;

    let name = format!("bach-flood-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut neighbour = drawing(&mut server, &file);
    let mut flooder = drawing(&mut server, &file);
    let damage = words(&[flooder.surface, (24 << 16) | 2, 0, 0, 1, 1]).repeat(170);
    flooder.desk.wire.socket.set_nonblocking(true).unwrap();
    let mut waiting = 0;
    while let Ok(written) = flooder.desk.wire.socket.write(&damage) {
        waiting += written;
    }
    flooder.desk.wire.socket.set_nonblocking(false).unwrap();
    assert_eq!(waiting % 24, 0);
    assert!(waiting > 16 * READ_AT_ONCE, "{waiting}");
    let mut turns = 0;
    for turn in 0..8 {
        let asked = neighbour.desk.wire.id();
        neighbour.desk.wire.send(1, 0, &words(&[asked]));
        server.dispatch().unwrap();
        server.flush().unwrap();
        turns += 1;
        let events = neighbour.desk.wire.take();
        assert!(heard_from(&events, asked), "{turn}");
    }
    turns += hears_all(&mut server);
    assert!(
        turns >= waiting / READ_AT_ONCE,
        "{turns} turns for {waiting}"
    );
    assert_eq!(server.clients(), 2);
    assert_eq!(server.said(), Vec::<String>::new());
    assert!(answered(&mut flooder.desk.wire, &mut server));
    assert!(answered(&mut neighbour.desk.wire, &mut server));
    drop((neighbour, flooder));
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn files_that_no_request_takes_wait_in_bach_only_up_to_a_limit() {
    let name = format!("bach-pile-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let may_open = getrlimit(Limited::Nofile).current.unwrap_or(u64::MAX);
    assert!(
        may_open >= 4096,
        "this test lets up to {FILES_THAT_WAIT} files wait in Bach, which needs a process that may open 4096 files, not {may_open}"
    );
    let mut neighbour = drawing(&mut server, &file);
    let mut app = drawing(&mut server, &file);
    settles_at(&name, (3, 2), "before any file was sent along");
    let damage = words(&[app.surface, (24 << 16) | 2, 0, 0, 1, 1]);
    for _ in 0..FILES_THAT_WAIT / FILES_AT_ONCE {
        app.desk
            .wire
            .raw_with_files(&damage, file.as_fd(), FILES_AT_ONCE);
        hears_all(&mut server);
    }
    let rest = FILES_THAT_WAIT % FILES_AT_ONCE;
    assert_ne!(rest, 0);
    app.desk.wire.raw_with_files(&damage, file.as_fd(), rest);
    hears_all(&mut server);
    assert_eq!(server.clients(), 2);
    assert_eq!(open_as(&name), 3 + FILES_THAT_WAIT);
    assert!(answered(&mut app.desk.wire, &mut server));
    app.desk.wire.raw_with_files(&damage, file.as_fd(), 1);
    stay(&mut server, 1, "after one file too many");
    said_goodbye(&mut server, "it sent too many files that no request took");
    assert!(app.desk.wire.ended().1);
    settles_at(&name, (2, 1), "after the app with the files was let go");
    assert!(answered(&mut neighbour.desk.wire, &mut server));
    drop((neighbour, app));
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn an_app_whose_files_did_not_all_arrive_is_let_go() {
    let name = format!("bach-lost-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut neighbour = drawing(&mut server, &file);
    let mut app = drawing(&mut server, &file);
    settles_at(&name, (3, 2), "before any file was sent along");
    let damage = words(&[app.surface, (24 << 16) | 2, 0, 0, 1, 1]);
    app.desk
        .wire
        .raw_with_files(&damage, file.as_fd(), FILES_AT_ONCE);
    hears_all(&mut server);
    assert_eq!(server.clients(), 2);
    assert_eq!(open_as(&name), 3 + FILES_AT_ONCE);
    app.desk
        .wire
        .raw_with_files(&damage, file.as_fd(), 2 * FILES_AT_ONCE);
    stay(
        &mut server,
        1,
        "after more files in one message than arrive",
    );
    said_goodbye(&mut server, "or not all of them arrived");
    assert!(app.desk.wire.ended().1);
    settles_at(
        &name,
        (2, 1),
        "after the app whose files were lost was let go",
    );
    assert!(answered(&mut neighbour.desk.wire, &mut server));
    drop((neighbour, app));
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

pub(super) const SEEDS: [u64; 2] = [0x5eed_1e55_0bac_4001, 0x5eed_1e55_0bac_400c];

pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 >> 32).unwrap()
    }

    pub(super) fn below(&mut self, most: u32) -> u32 {
        self.roll() % most
    }

    pub(super) fn pick(&mut self, from: &[u32]) -> u32 {
        from[self.below(u32::try_from(from.len()).unwrap()) as usize]
    }
}

#[test]
fn random_requests_never_bring_bach_down() {
    for seed in SEEDS {
        random_apps(seed);
    }
}

fn random_apps(seed: u64) {
    let name = format!("bach-random-{}-{seed}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut watcher = drawing(&mut server, &file);
    let mut dice = Dice(seed);
    let mut let_go = 0;
    for _ in 0..400 {
        let mut app = drawing(&mut server, &file);
        let subcompositor = app.desk.wire.id();
        let door = bind(app.desk.names.2, "wl_subcompositor", 1, subcompositor);
        app.desk.wire.send(app.desk.registry, 0, &door);
        let part = app.desk.wire.id();
        app.desk.wire.send(app.desk.compositor, 0, &words(&[part]));
        let role = app.desk.wire.id();
        let join = words(&[role, part, app.surface]);
        app.desk.wire.send(subcompositor, 1, &join);
        for _ in 0..60 {
            let next = app.desk.wire.next;
            let known = [
                subcompositor,
                part,
                role,
                1,
                app.desk.registry,
                app.desk.compositor,
                app.desk.shm,
                app.pool,
                app.buffer,
                app.surface,
                app.region,
                next,
                next + 1,
                0,
            ];
            let values = [
                0,
                1,
                4,
                64,
                4096,
                u32::MAX,
                u32::try_from(i32::MAX).unwrap(),
                app.desk.names.0,
                app.desk.names.1,
                app.desk.names.2,
            ];
            let object = dice.pick(&known);
            let opcode = dice.below(8);
            let mut args = Vec::new();
            for _ in 0..dice.below(7) {
                args.push(match dice.below(3) {
                    0 => dice.pick(&known),
                    1 => dice.pick(&values),
                    _ => dice.roll(),
                });
            }
            if args.contains(&next) {
                app.desk.wire.next += 1;
            }
            let file = (dice.below(4) == 0).then_some(file.as_fd());
            let sent = app.desk.wire.try_raw(&message(object, opcode, &args), file);
            hears_all(&mut server);
            server.flush().unwrap();
            if !sent {
                break;
            }
        }
        if server.clients() == 1 {
            let_go += 1;
        }
        drop(app);
        stay(&mut server, 1, "after a random app");
        server.tick();
        settles_at(&name, (2, 1), "after a random app");
    }
    assert!(let_go > 100, "{let_go} with seed {seed}");
    assert!(answered(&mut watcher.desk.wire, &mut server));
    drop(watcher);
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

fn message(object: u32, opcode: u32, args: &[u32]) -> Vec<u8> {
    let size = u32::try_from(8 + 4 * args.len()).unwrap();
    let mut bytes = words(&[object, (size << 16) | opcode]);
    bytes.extend(words(args));
    bytes
}

#[test]
fn an_app_that_dies_while_drawing_leaves_nothing() {
    let name = format!("bach-dies-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut neighbour = drawing(&mut server, &file);
    server.tick();
    for how in 0..4 {
        let mut app = drawing(&mut server, &file);
        assert_eq!(server.waiting.len(), 1, "{how}");
        settles_at(&name, (3, 2), &format!("{how}"));
        match how {
            0 => {}
            1 => app
                .desk
                .wire
                .raw(&words(&[app.surface, (20 << 16) | 1, app.buffer])),
            2 => {
                app.desk.wire.send(app.buffer, 0, &[]);
                app.desk.wire.send(app.pool, 1, &[]);
            }
            _ => {
                app.desk
                    .wire
                    .socket
                    .shutdown(std::net::Shutdown::Write)
                    .unwrap();
            }
        }
        if how == 3 {
            stay(&mut server, 1, "after the app closed its sending side");
        }
        drop(app);
        stay(&mut server, 1, &format!("{how}"));
        assert_eq!(live_surfaces(&mut server), 1, "{how}");
        settles_at(&name, (2, 1), &format!("{how}"));
        server.tick();
        server.flush().unwrap();
        assert!(server.waiting.is_empty(), "{how}");
        assert!(answered(&mut neighbour.desk.wire, &mut server), "{how}");
    }
    drop(neighbour);
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

#[test]
fn an_app_that_asks_for_too_many_frames_is_told_why() {
    let mut server = server();
    let mut app = desk(&mut server);
    let surface = app.wire.id();
    app.wire.send(app.compositor, 0, &words(&[surface]));
    for _ in 0..=UNCOMMITTED {
        let frame = app.wire.id();
        app.wire.send(surface, 3, &words(&[frame]));
    }
    hears_all(&mut server);
    server.flush().unwrap();
    let (events, closed) = app.wire.ended();
    assert!(closed);
    let (code, why) = error(&events).unwrap();
    assert_eq!(code, NO_MEMORY);
    assert!(why.contains("more than 64 frames"), "{why}");
    assert!(
        server.farewells()[0]
            .recorded
            .contains("more than 64 frames")
    );
    nothing_is_left(&mut server);
}

#[test]
fn frames_are_answered_in_the_order_they_were_asked_for_also_when_too_many_wait() {
    let mut server = server();
    let mut app = desk(&mut server);
    let surface = app.wire.id();
    app.wire.send(app.compositor, 0, &words(&[surface]));
    let mut asked = Vec::new();
    for _ in 0..=WAITING / UNCOMMITTED {
        for _ in 0..UNCOMMITTED {
            let frame = app.wire.id();
            app.wire.send(surface, 3, &words(&[frame]));
            asked.push(frame);
        }
        app.wire.send(surface, 6, &[]);
        hears_all(&mut server);
    }
    assert!(asked.len() > WAITING);
    let early: Vec<u32> = senders(&app.wire.read(&mut server))
        .into_iter()
        .filter(|from| asked.contains(from))
        .collect();
    assert_eq!(early, asked[..WAITING]);
    server.tick();
    let late: Vec<u32> = senders(&app.wire.read(&mut server))
        .into_iter()
        .filter(|from| asked.contains(from))
        .collect();
    assert_eq!(late, asked[WAITING..]);
    assert_eq!(server.said(), Vec::<String>::new());
    drop(app);
    nothing_is_left(&mut server);
}

#[test]
fn frames_asked_of_a_surface_that_goes_are_answered_and_nothing_of_them_stays() {
    let mut server = server();
    let mut app = desk(&mut server);
    for _ in 0..3 {
        let surface = app.wire.id();
        app.wire.send(app.compositor, 0, &words(&[surface]));
        let asked = [app.wire.id(), app.wire.id()];
        for frame in asked {
            app.wire.send(surface, 3, &words(&[frame]));
        }
        app.wire.send(surface, 0, &[]);
        hears_all(&mut server);
        server.tick();
        let answered: Vec<u32> = senders(&app.wire.read(&mut server))
            .into_iter()
            .filter(|from| asked.contains(from))
            .collect();
        assert_eq!(answered, asked);
        app.wire.next = surface;
    }
    assert!(answered(&mut app.wire, &mut server));
    assert_eq!(server.farewells(), []);
    drop(app);
    nothing_is_left(&mut server);
}

#[test]
fn bach_says_only_so_much_about_apps_it_lets_go() {
    let mut server = server();
    let mut apps = Vec::new();
    for _ in 0..SAID + 4 {
        let mut app = Wire::new(&mut server);
        app.send(999, 0, &[]);
        let mut greedy = desk(&mut server);
        let surface = greedy.wire.id();
        greedy.wire.send(greedy.compositor, 0, &words(&[surface]));
        for _ in 0..=UNCOMMITTED {
            let frame = greedy.wire.id();
            greedy.wire.send(surface, 3, &words(&[frame]));
        }
        apps.push((app, greedy));
    }
    hears_all(&mut server);
    assert_eq!(server.clients(), 0);
    assert_eq!(server.farewells().len(), SAID);
    assert!(server.farewells().is_empty());
    nothing_is_left(&mut server);
}

pub(super) struct Looped {
    handle: LoopHandle<'static, Looped>,
    pub(super) server: Option<Server>,
    remarks: Vec<String>,
    notes: Vec<String>,
}

impl Looped {
    pub(super) fn new(handle: LoopHandle<'static, Looped>, server: Server) -> Looped {
        Looped {
            handle,
            server: Some(server),
            remarks: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl Host for Looped {
    fn handle(&self) -> &LoopHandle<'static, Looped> {
        &self.handle
    }

    fn pulse(&self) -> crate::watchdog::Pulse {
        crate::watchdog::Pulse::default()
    }

    fn server(&mut self) -> Option<&mut Server> {
        self.server.as_mut()
    }

    fn remark(&mut self, text: &str) {
        self.remarks.push(text.to_owned());
    }

    fn note(&mut self, text: &str) {
        self.notes.push(text.to_owned());
    }
}

struct Nobody(std::os::unix::net::UnixListener);

impl AsFd for Nobody {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Intake for Nobody {
    fn accept(&self) -> io::Result<Option<UnixStream>> {
        Ok(None)
    }
}

#[test]
fn an_app_let_go_in_a_turn_of_the_loop_is_said_goodbye_after_it() {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener};

    let mut event_loop = calloop::EventLoop::<Looped>::try_new().unwrap();
    let mut server = server();
    let mut app = desk(&mut server);
    let address =
        SocketAddr::from_abstract_name(format!("bach-wayland-said-{}", std::process::id()))
            .unwrap();
    let listener = UnixListener::bind_addr(&address).unwrap();
    listener.set_nonblocking(true).unwrap();
    attach(&event_loop.handle(), &mut server, Nobody(listener)).unwrap();
    let mut looped = Looped::new(event_loop.handle(), server);
    let surface = app.wire.id();
    app.wire.send(app.compositor, 0, &words(&[surface]));
    for _ in 0..=UNCOMMITTED {
        let frame = app.wire.id();
        app.wire.send(surface, 3, &words(&[frame]));
    }
    event_loop
        .dispatch(Some(Duration::from_millis(200)), &mut looped)
        .unwrap();
    let gone = looped.server.as_mut().unwrap().farewells();
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert!(gone[0].recorded.contains("was disconnected"));
    assert!(looped.remarks.is_empty() && looped.notes.is_empty());
}

#[test]
fn the_server_takes_all_the_files_its_process_may_open() {
    let before = getrlimit(Limited::Nofile);
    let lower = Rlimit {
        current: before.maximum.map(|most| most - 1),
        maximum: before.maximum,
    };
    setrlimit(Limited::Nofile, lower).unwrap();
    let _server = Server::new().unwrap();
    let limit = getrlimit(Limited::Nofile);
    assert_eq!(limit.current, limit.maximum);
    assert_eq!(limit.maximum, before.maximum);
}

#[test]
fn an_app_that_gives_back_what_it_made_may_go_on_making() {
    let name = format!("bach-gives-back-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let limits = *server.held.limits();
    let mut app = drawing(&mut server, &file);
    let subcompositor = app.desk.wire.id();
    let door = bind(app.desk.names.2, "wl_subcompositor", 1, subcompositor);
    app.desk.wire.send(app.desk.registry, 0, &door);
    hears_all(&mut server);
    let mut all = Vec::new();
    server
        .handle
        .backend_handle()
        .with_all_clients(|client| all.push(client));
    let before = server.held.of(&all[0]);
    for round in 0..3 * limits.buffers {
        let wire = &mut app.desk.wire;
        let pool = wire.id();
        wire.send_file(app.desk.shm, 0, &words(&[pool, 4096]), file.as_fd());
        let buffer = wire.id();
        wire.send(pool, 0, &words(&[buffer, 0, 1, 1, 4, 0]));
        let surface = wire.id();
        wire.send(app.desk.compositor, 0, &words(&[surface]));
        let region = wire.id();
        wire.send(app.desk.compositor, 1, &words(&[region]));
        let role = wire.id();
        wire.send(subcompositor, 1, &words(&[role, surface, app.surface]));
        wire.send(surface, 1, &words(&[buffer, 0, 0]));
        wire.send(surface, 6, &[]);
        wire.send(role, 0, &[]);
        wire.send(region, 0, &[]);
        wire.send(surface, 0, &[]);
        wire.send(buffer, 0, &[]);
        wire.send(pool, 1, &[]);
        wire.next -= 5;
        hears_all(&mut server);
        server.flush().unwrap();
        if round % 64 == 0 {
            wire.take();
        }
        assert_eq!(server.clients(), 1, "{round}");
        assert_eq!(server.held.of(&all[0]), before, "{round}");
        assert_eq!(server.waits.now(), 0, "{round}");
    }
    assert_eq!(server.said(), Vec::<String>::new());
    assert!(answered(&mut app.desk.wire, &mut server));
    settles_at(&name, (2, 1), "after all the rounds");
    drop(app);
    nothing_is_left(&mut server);
    settles_at(&name, (1, 0), "at the end");
}

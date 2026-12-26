use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};

use super::lifecycle::{memory, server, settles_at};
use super::wire::{Desk, answered, desk, heard_from, hears_all, times_heard_from, words};
use super::*;

pub(super) struct Easel {
    pub(super) desk: Desk,
    pub(super) pool: u32,
}

impl Easel {
    pub(super) fn new(server: &mut Server, file: &OwnedFd) -> Easel {
        Easel::on(desk(server), file)
    }

    pub(super) fn on(mut desk: Desk, file: &OwnedFd) -> Easel {
        let pool = desk.wire.id();
        desk.wire
            .send_file(desk.shm, 0, &words(&[pool, 4096]), file.as_fd());
        Easel { desk, pool }
    }

    pub(super) fn buffer(&mut self) -> u32 {
        let buffer = self.desk.wire.id();
        self.desk
            .wire
            .send(self.pool, 0, &words(&[buffer, 0, 1, 1, 4, 0]));
        buffer
    }

    pub(super) fn surface(&mut self) -> u32 {
        let surface = self.desk.wire.id();
        self.desk
            .wire
            .send(self.desk.compositor, 0, &words(&[surface]));
        surface
    }

    pub(super) fn attach(&mut self, surface: u32, buffer: u32) {
        self.desk.wire.send(surface, 1, &words(&[buffer, 0, 0]));
    }

    pub(super) fn commit(&mut self, surface: u32) {
        self.desk.wire.send(surface, 6, &[]);
    }

    pub(super) fn gives(&mut self, surface: u32, buffer: u32) {
        self.attach(surface, buffer);
        self.commit(surface);
    }

    pub(super) fn destroy(&mut self, object: u32) {
        self.desk.wire.send(object, 0, &[]);
    }

    pub(super) fn freed(&mut self, server: &mut Server, buffers: &[u32]) -> Vec<usize> {
        let events = self.desk.wire.read(server);
        buffers
            .iter()
            .map(|buffer| times_heard_from(&events, *buffer))
            .collect()
    }
}

pub(super) fn ends_clean(mut app: Easel, mut server: Server) {
    assert!(answered(&mut app.desk.wire, &mut server));
    assert_eq!(server.said(), Vec::<String>::new());
    drop(app);
    let until = Instant::now() + Duration::from_secs(5);
    while server.clients() != 0 && Instant::now() < until {
        hears_all(&mut server);
    }
    assert_eq!(server.clients(), 0);
    assert!(server.shown.is_empty());
    assert!(server.held.is_empty());
    assert_eq!(server.waits.now(), 0);
    assert!(server.leaving.is_empty());
    assert!(server.shell.tops.is_empty());
    assert!(server.shell.windows.is_empty());
    assert!(server.shell.windows.panels().is_empty());
}

#[test]
fn a_picture_attached_and_never_committed_is_not_released_when_its_surface_goes() {
    let file = memory("bach-picture-uncommitted");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (shown, other) = (app.buffer(), app.buffer());
    let (window, second, third) = (app.surface(), app.surface(), app.surface());
    app.gives(window, shown);
    app.attach(second, shown);
    app.attach(third, other);
    app.destroy(second);
    app.destroy(third);
    assert_eq!(app.freed(&mut server, &[shown, other]), [0, 0]);
    assert!(!server.shown.is_empty());
    app.gives(window, shown);
    app.attach(window, shown);
    app.destroy(window);
    assert_eq!(app.freed(&mut server, &[shown, other]), [1, 0]);
    ends_clean(app, server);
}

#[test]
fn a_picture_stays_until_the_app_gives_another_and_is_then_free() {
    let file = memory("bach-picture-stays");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (first, second, window) = (app.buffer(), app.buffer(), app.surface());
    app.gives(window, first);
    assert_eq!(app.freed(&mut server, &[first, second]), [0, 0]);
    assert!(!server.shown.is_empty());
    app.gives(window, second);
    assert_eq!(app.freed(&mut server, &[first, second]), [1, 0]);
    app.gives(window, 0);
    assert_eq!(app.freed(&mut server, &[first, second]), [0, 1]);
    assert!(server.shown.is_empty());
    ends_clean(app, server);
}

#[test]
fn a_commit_that_brings_no_picture_keeps_the_one_that_is_shown() {
    let file = memory("bach-picture-kept");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (picture, window) = (app.buffer(), app.surface());
    app.gives(window, picture);
    for _ in 0..3 {
        app.commit(window);
    }
    assert_eq!(app.freed(&mut server, &[picture]), [0]);
    assert!(!server.shown.is_empty());
    ends_clean(app, server);
}

#[test]
fn the_same_picture_given_again_is_free_only_when_another_comes() {
    let file = memory("bach-picture-again");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (first, second, window) = (app.buffer(), app.buffer(), app.surface());
    for _ in 0..3 {
        app.gives(window, first);
    }
    assert_eq!(app.freed(&mut server, &[first, second]), [0, 0]);
    app.gives(window, second);
    assert_eq!(app.freed(&mut server, &[first, second]), [1, 0]);
    ends_clean(app, server);
}

#[test]
fn a_picture_two_surfaces_show_is_free_when_the_last_one_lets_it_go() {
    let file = memory("bach-picture-shared");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (shared, other) = (app.buffer(), app.buffer());
    let (window, panel) = (app.surface(), app.surface());
    app.gives(window, shared);
    app.gives(panel, shared);
    app.gives(window, other);
    assert_eq!(app.freed(&mut server, &[shared, other]), [0, 0]);
    app.gives(panel, 0);
    assert_eq!(app.freed(&mut server, &[shared, other]), [1, 0]);
    ends_clean(app, server);
}

#[test]
fn a_surface_that_goes_frees_its_picture() {
    let file = memory("bach-picture-surface-gone");
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (picture, window) = (app.buffer(), app.surface());
    app.gives(window, picture);
    app.destroy(window);
    assert_eq!(app.freed(&mut server, &[picture]), [1]);
    assert!(server.shown.is_empty());
    ends_clean(app, server);
}

#[test]
fn a_picture_whose_buffer_the_app_destroyed_stays_and_its_file_with_it() {
    let name = format!("bach-picture-destroyed-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (picture, window) = (app.buffer(), app.surface());
    app.gives(window, picture);
    app.destroy(picture);
    app.desk.wire.send(app.pool, 1, &[]);
    assert_eq!(app.freed(&mut server, &[picture]), [0]);
    assert!(!server.shown.is_empty());
    std::thread::sleep(Duration::from_millis(50));
    settles_at(
        &name,
        (2, 1),
        "while the surface shows the destroyed buffer",
    );
    app.gives(window, 0);
    let asked = app.desk.wire.id();
    app.desk.wire.send(1, 0, &words(&[asked]));
    let events = app.desk.wire.read(&mut server);
    assert!(heard_from(&events, asked));
    assert_eq!(times_heard_from(&events, picture), 0);
    assert!(server.shown.is_empty());
    settles_at(&name, (1, 0), "after the surface shows nothing");
    ends_clean(app, server);
}

#[test]
fn a_buffer_destroyed_before_its_commit_leaves_the_surface_with_no_picture() {
    let name = format!("bach-picture-never-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut app = Easel::new(&mut server, &file);
    let (shown, never, window) = (app.buffer(), app.buffer(), app.surface());
    app.gives(window, shown);
    app.attach(window, never);
    app.destroy(never);
    app.commit(window);
    assert_eq!(app.freed(&mut server, &[shown]), [1]);
    assert!(server.shown.is_empty());
    ends_clean(app, server);
}

#[test]
fn an_app_that_leaves_takes_its_pictures_with_it() {
    let name = format!("bach-picture-left-{}", std::process::id());
    let file = memory(&name);
    let mut server = server();
    let mut neighbour = Easel::new(&mut server, &file);
    let (kept, beside) = (neighbour.buffer(), neighbour.surface());
    neighbour.gives(beside, kept);
    let mut app = Easel::new(&mut server, &file);
    for _ in 0..8 {
        let (picture, window) = (app.buffer(), app.surface());
        app.gives(window, picture);
    }
    hears_all(&mut server);
    settles_at(&name, (3, 2), "while both apps show pictures");
    drop(app);
    let until = Instant::now() + Duration::from_secs(5);
    while server.clients() != 1 && Instant::now() < until {
        hears_all(&mut server);
    }
    assert_eq!(server.clients(), 1);
    settles_at(&name, (2, 1), "after one app left");
    assert_eq!(neighbour.freed(&mut server, &[kept]), [0]);
    assert!(!server.shown.is_empty());
    ends_clean(neighbour, server);
}

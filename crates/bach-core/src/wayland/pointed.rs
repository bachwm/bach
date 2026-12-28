use std::cell::RefCell;
use std::collections::HashMap;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::rc::Rc;

use rustix::fs::fstat;

use super::dmas::{Artist, Unready, all_done, nothing_is_left, offering, offers, shown};
use super::held::Tally;
use super::lifecycle::{Dice, SEEDS, memory, settles_at, stay};
use super::outputs::LINGER;
use super::points::{GONE, TRIES};
use super::wire::{answered, bind, desk, error, globals, hears_all, times_heard_from, words};
use super::*;

pub(super) const SYNC: &str = "wp_linux_drm_syncobj_manager_v1";
const GET_SURFACE: u32 = 1;
const IMPORT: u32 = 2;
const ACQUIRE: u32 = 1;
const RELEASE: u32 = 2;

#[derive(Clone, Default)]
pub(super) struct StandIn(Rc<RefCell<Lines>>);

#[derive(Default)]
struct Lines {
    gone: bool,
    strange: bool,
    weak: usize,
    tried: usize,
    reached: HashMap<u64, u64>,
    fenced: Vec<u64>,
    waits: Vec<(u64, u64, OwnedFd)>,
}

impl Lines {
    fn arrives(&mut self, line: u64, point: u64) {
        let reached = self.reached.entry(line).or_default();
        *reached = point.max(*reached);
        for (_, _, told) in self
            .waits
            .extract_if(.., |(of, at, _)| *of == line && *at <= point)
        {
            rustix::io::write(&told, &1u64.to_ne_bytes()).unwrap();
        }
    }
}

fn which(timeline: impl AsFd) -> u64 {
    fstat(timeline).unwrap().st_ino
}

impl StandIn {
    pub(super) fn finishes(&self, timeline: &OwnedFd, point: u64) {
        self.0.borrow_mut().arrives(which(timeline), point);
    }

    fn fails(&self, times: usize) {
        self.0.borrow_mut().weak = times;
    }

    fn works(&self) -> std::io::Result<()> {
        self.here()?;
        let mut lines = self.0.borrow_mut();
        lines.tried += 1;
        if lines.weak > 0 {
            lines.weak -= 1;
            return Err(std::io::ErrorKind::OutOfMemory.into());
        }
        Ok(())
    }
    pub(super) fn reached(&self, timeline: &OwnedFd) -> u64 {
        let lines = self.0.borrow();
        lines
            .reached
            .get(&which(timeline))
            .copied()
            .unwrap_or_default()
    }

    fn goes(&self, gone: bool) {
        self.0.borrow_mut().gone = gone;
    }

    fn here(&self) -> std::io::Result<()> {
        let lines = self.0.borrow();
        match (lines.gone, lines.strange) {
            (true, _) => Err(GONE.into()),
            (_, true) => Err(std::io::ErrorKind::InvalidInput.into()),
            _ => Ok(()),
        }
    }
}

impl Timelines for StandIn {
    fn knows(&self, _timeline: BorrowedFd<'_>) -> bool {
        let asked = self.here();
        !asked.is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidInput)
    }

    fn tells(
        &self,
        timeline: BorrowedFd<'_>,
        point: u64,
        told: BorrowedFd<'_>,
    ) -> std::io::Result<()> {
        self.works()?;
        let mut lines = self.0.borrow_mut();
        let line = which(timeline);
        if lines.reached.get(&line).is_some_and(|at| *at >= point) {
            rustix::io::write(told, &1u64.to_ne_bytes())?;
        } else {
            let told = told.try_clone_to_owned()?;
            lines.waits.push((line, point, told));
        }
        Ok(())
    }

    fn reaches(
        &self,
        timeline: BorrowedFd<'_>,
        point: u64,
        once: Option<BorrowedFd<'_>>,
    ) -> std::io::Result<()> {
        self.works()?;
        let mut lines = self.0.borrow_mut();
        lines.arrives(which(timeline), point);
        lines.fenced.extend(once.map(which));
        Ok(())
    }
}

struct Line {
    file: OwnedFd,
    id: u32,
}

struct Pointed {
    artist: Artist,
    card: StandIn,
    file: OwnedFd,
    door: u32,
    name: String,
}

fn pointed(name: &str) -> (Server, Pointed) {
    let name = format!("bach-point-{name}-{}", std::process::id());
    let mut server = offering();
    let card = StandIn::default();
    server.takes_points(Some(Box::new(card.clone())));
    let app = Pointed::beside(&mut server, card, name);
    (server, app)
}

impl Pointed {
    fn beside(server: &mut Server, card: StandIn, name: String) -> Pointed {
        let file = memory("bach-pointed");
        let mut artist = Artist::new(server, &file);
        let door = artist.tree.app.desk.door(server, SYNC, 1);
        Pointed {
            artist,
            card,
            file,
            door,
            name,
        }
    }

    fn line(&mut self) -> Line {
        let file = memory(&self.name);
        let wire = &mut self.artist.tree.app.desk.wire;
        let id = wire.id();
        wire.send_file(self.door, IMPORT, &words(&[id]), file.as_fd());
        self.card.finishes(&file, 0);
        Line { file, id }
    }

    fn synced(&mut self, surface: u32) -> u32 {
        let synced = self.artist.tree.app.desk.wire.id();
        self.artist.send(self.door, GET_SURFACE, &[synced, surface]);
        synced
    }

    fn window(&mut self) -> (u32, u32) {
        let window = self.artist.tree.app.surface();
        (window, self.synced(window))
    }

    fn ready(&mut self) -> u32 {
        let file = self.file.try_clone().unwrap();
        self.artist.picture(file.as_fd())
    }

    fn points(&mut self, synced: u32, (acquire, at): (&Line, u32), (release, then): (&Line, u32)) {
        self.artist.send(synced, ACQUIRE, &[acquire.id, 0, at]);
        self.artist.send(synced, RELEASE, &[release.id, 0, then]);
    }

    fn gives(
        &mut self,
        (surface, synced): (u32, u32),
        acquire: (&Line, u32),
        release: (&Line, u32),
    ) -> u32 {
        let picture = self.ready();
        self.points(synced, acquire, release);
        self.artist.tree.app.gives(surface, picture);
        picture
    }

    fn turns(&mut self, server: &mut Server) -> Vec<u8> {
        let told = self.artist.read(server);
        server.parts();
        if server.owes_points() {
            server.reaches_points(None);
        }
        server.cards_go();
        told
    }

    fn ends(self, server: Server, lines: impl IntoIterator<Item = Line>) {
        lines.into_iter().for_each(drop);
        let Pointed { artist, card, .. } = self;
        all_done(artist, server);
        settles_at(&self.name, (0, 0), "after the app left");
        drop(card);
    }

    fn thrown_out(mut self, server: &mut Server) -> (u32, String) {
        hears_all(server);
        server.flush().unwrap();
        let (told, closed) = self.artist.tree.app.desk.wire.ended();
        assert!(closed);
        error(&told).unwrap()
    }
}

#[test]
fn points_are_offered_as_long_as_pictures_of_the_card_are() {
    let mut server = offering();
    assert!(!offers(&mut server, SYNC));
    server.takes_points(None);
    assert!(!offers(&mut server, SYNC));
    server.takes_points(Some(Box::new(StandIn::default())));
    assert!(offers(&mut server, SYNC));
    server.takes_points(Some(Box::new(StandIn::default())));
    let mut app = desk(&mut server);
    let registry = app.wire.id();
    app.wire.send(1, 1, &words(&[registry]));
    let seen = globals(&app.wire.read(&mut server), registry);
    let names = seen.iter().filter(|(_, interface)| interface == SYNC);
    let names: Vec<u32> = names.map(|(name, _)| *name).collect();
    assert_eq!(names.len(), 1);
    server.no_new_card_pictures();
    assert!(!offers(&mut server, SYNC));
    let door = app.wire.id();
    app.wire.send(registry, 0, &bind(names[0], SYNC, 1, door));
    assert!(answered(&mut app.wire, &mut server));
    let handle = server.handle.clone();
    server.dma.tidy(&handle, Instant::now() + LINGER);
    server.takes_points(Some(Box::new(StandIn::default())));
    assert!(offers(&mut server, SYNC));
}

#[test]
fn a_picture_waits_for_its_own_point_whatever_its_file_says() {
    let (mut server, mut app) = pointed("own");
    let (window, synced) = app.window();
    let (acquire, release) = (app.line(), app.line());
    let slow = app.gives((window, synced), (&acquire, 2), (&release, 1));
    app.turns(&mut server);
    assert_eq!(shown(&server, window), None);
    app.card.finishes(&acquire.file, 1);
    app.turns(&mut server);
    assert_eq!(shown(&server, window), None);
    app.card.finishes(&acquire.file, 2);
    app.turns(&mut server);
    assert_eq!(shown(&server, window), Some(slow));
    let never = Unready::new();
    let next = app.artist.picture(never.file.as_fd());
    app.points(synced, (&acquire, 2), (&release, 2));
    app.artist.tree.app.gives(window, next);
    app.turns(&mut server);
    assert_eq!(shown(&server, window), Some(next));
    app.ends(server, [acquire, release]);
}

#[test]
fn a_picture_is_given_back_once_the_next_one_is_shown_and_no_earlier() {
    let (mut server, mut app) = pointed("back");
    let window = app.window();
    let (acquire, one, two) = (app.line(), app.line(), app.line());
    app.card.finishes(&acquire.file, 1);
    app.gives(window, (&acquire, 1), (&one, 7));
    app.turns(&mut server);
    app.gives(window, (&acquire, 2), (&two, 9));
    app.turns(&mut server);
    assert_eq!(
        (app.card.reached(&one.file), app.card.reached(&two.file)),
        (0, 0)
    );
    app.card.finishes(&acquire.file, 2);
    let told = app.artist.read(&mut server);
    assert_eq!(app.card.reached(&one.file), 0);
    assert!(server.owes_points());
    assert_eq!(error(&told), None);
    let fence = memory("bach-point-fence");
    server.reaches_points(Some(fence.as_fd()));
    assert!(!server.owes_points());
    assert_eq!(
        (app.card.reached(&one.file), app.card.reached(&two.file)),
        (7, 0)
    );
    assert_eq!(app.card.0.borrow().fenced, [which(&fence)]);
    app.artist.tree.app.gives(window.0, 0);
    app.artist.read(&mut server);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&two.file), 9);
    app.ends(server, [acquire, one, two]);
}

#[test]
fn the_same_picture_given_again_gives_back_only_the_earlier_point() {
    let (mut server, mut app) = pointed("again");
    let (window, synced) = app.window();
    let (acquire, release) = (app.line(), app.line());
    let picture = app.gives((window, synced), (&acquire, 0), (&release, 3));
    app.turns(&mut server);
    app.points(synced, (&acquire, 0), (&release, 4));
    app.artist.tree.app.gives(window, picture);
    let told = app.turns(&mut server);
    assert_eq!(app.card.reached(&release.file), 3);
    assert_eq!(times_heard_from(&told, picture), 0);
    app.artist.tree.app.commit(window);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&release.file), 3);
    assert_eq!(shown(&server, window), Some(picture));
    app.ends(server, [acquire, release]);
}

#[test]
fn a_part_and_its_window_wait_for_the_points_of_both() {
    let (mut server, mut app) = pointed("parts");
    let window = app.window();
    let (part, _) = app.artist.tree.under(window.0);
    let part = (part, app.synced(part));
    let lines: Vec<Line> = (0..5).map(|_| app.line()).collect();
    app.gives(part, (&lines[0], 1), (&lines[2], 1));
    let below = app.gives(part, (&lines[0], 2), (&lines[3], 1));
    app.turns(&mut server);
    assert_eq!(app.card.reached(&lines[2].file), 1);
    let above = app.gives(window, (&lines[1], 1), (&lines[4], 1));
    app.card.finishes(&lines[0].file, 1);
    app.card.finishes(&lines[1].file, 1);
    app.turns(&mut server);
    assert_eq!(
        (shown(&server, part.0), shown(&server, window.0)),
        (None, None)
    );
    app.card.finishes(&lines[0].file, 2);
    app.turns(&mut server);
    assert_eq!(shown(&server, part.0), Some(below));
    assert_eq!(shown(&server, window.0), Some(above));
    assert_eq!(app.card.reached(&lines[3].file), 0);
    app.artist.tree.app.gives(part.0, 0);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&lines[3].file), 0);
    app.artist.tree.app.commit(window.0);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&lines[3].file), 1);
    assert_eq!(app.card.reached(&lines[4].file), 0);
    app.ends(server, lines);
}

#[test]
fn points_set_for_a_part_before_its_window_commits_stay_for_its_own_next_commit() {
    let (mut server, mut app) = pointed("aside");
    let window = app.artist.tree.app.surface();
    let (part, _) = app.artist.tree.under(window);
    let synced = app.synced(part);
    let (acquire, release) = (app.line(), app.line());
    app.artist.send(synced, ACQUIRE, &[acquire.id, 0, 0]);
    app.artist.tree.app.commit(window);
    app.artist.send(synced, RELEASE, &[release.id, 0, 1]);
    let picture = app.ready();
    app.artist.tree.app.gives(part, picture);
    app.artist.tree.app.commit(window);
    app.turns(&mut server);
    assert_eq!(shown(&server, part), Some(picture));
    assert_eq!(app.card.reached(&release.file), 0);
    app.ends(server, [acquire, release]);
}

#[test]
fn a_surface_that_goes_gives_back_every_picture_it_showed_or_would_have_shown() {
    let (mut server, mut app) = pointed("gone");
    let window = app.window();
    let (acquire, never) = (app.line(), app.line());
    let releases: Vec<Line> = (0..4).map(|_| app.line()).collect();
    app.gives(window, (&acquire, 0), (&releases[0], 1));
    app.gives(window, (&never, 1), (&releases[1], 1));
    app.gives(window, (&never, 2), (&releases[2], 1));
    app.points(window.1, (&never, 3), (&releases[3], 1));
    app.turns(&mut server);
    let reached = |app: &Pointed| -> Vec<u64> {
        let lines = releases.iter();
        lines.map(|line| app.card.reached(&line.file)).collect()
    };
    assert_eq!(reached(&app), [0; 4]);
    app.artist.tree.app.destroy(window.0);
    app.artist.read(&mut server);
    app.turns(&mut server);
    assert_eq!(reached(&app), [1, 1, 1, 0]);
    assert!(server.unfinished.is_empty());
    app.artist.tree.app.destroy(window.1);
    app.ends(server, releases.into_iter().chain([acquire, never]));
}

#[test]
fn a_picture_destroyed_before_its_commit_is_given_back_unseen() {
    let (mut server, mut app) = pointed("dead");
    let (window, synced) = app.window();
    let (part, _) = app.artist.tree.under(window);
    let of_part = app.synced(part);
    let (acquire, one, two) = (app.line(), app.line(), app.line());
    for (surface, synced, release) in [(part, of_part, &one), (window, synced, &two)] {
        let picture = app.ready();
        app.points(synced, (&acquire, 0), (release, 1));
        app.artist.send(surface, 1, &[picture, 0, 0]);
        app.artist.tree.app.destroy(picture);
        app.artist.tree.app.commit(surface);
    }
    app.turns(&mut server);
    assert_eq!((shown(&server, part), shown(&server, window)), (None, None));
    assert_eq!(
        (app.card.reached(&one.file), app.card.reached(&two.file)),
        (1, 1)
    );
    app.ends(server, [acquire, one, two]);
}

#[test]
fn points_replaced_or_taken_back_before_the_commit_are_never_reached() {
    let (mut server, mut app) = pointed("replaced");
    let (window, synced) = app.window();
    let (acquire, early, late) = (app.line(), app.line(), app.line());
    app.points(synced, (&acquire, 9), (&early, 1));
    let picture = app.gives((window, synced), (&acquire, 0), (&late, 1));
    app.turns(&mut server);
    assert_eq!(shown(&server, window), Some(picture));
    app.points(synced, (&acquire, 9), (&early, 2));
    app.artist.tree.app.destroy(synced);
    let plain = app.ready();
    app.artist.tree.app.gives(window, plain);
    app.turns(&mut server);
    assert_eq!(shown(&server, window), Some(plain));
    assert_eq!(
        (app.card.reached(&early.file), app.card.reached(&late.file)),
        (0, 1)
    );
    let synced = app.synced(window);
    let last = app.gives((window, synced), (&acquire, 0), (&late, 2));
    app.turns(&mut server);
    assert_eq!(shown(&server, window), Some(last));
    app.synced(window);
    let (code, why) = app.thrown_out(&mut server);
    assert_eq!(code, 0);
    assert!(why.contains("already"), "{why}");
}

#[test]
fn a_timeline_the_app_destroyed_still_tells_and_is_told() {
    let (mut server, mut app) = pointed("destroyed");
    let window = app.window();
    let (acquire, release) = (app.line(), app.line());
    let picture = app.gives(window, (&acquire, 1), (&release, 1));
    app.artist.tree.app.destroy(acquire.id);
    app.artist.tree.app.destroy(release.id);
    app.turns(&mut server);
    let counted = |server: &Server| {
        let mut apps = Vec::new();
        let backend = server.handle.backend_handle();
        backend.with_all_clients(|client| apps.push(client));
        server.held.of(&apps[0]).timelines
    };
    assert_eq!((shown(&server, window.0), counted(&server)), (None, 2));
    app.card.finishes(&acquire.file, 1);
    app.turns(&mut server);
    assert_eq!(
        (shown(&server, window.0), counted(&server)),
        (Some(picture), 1)
    );
    app.artist.tree.app.gives(window.0, 0);
    app.turns(&mut server);
    assert_eq!((app.card.reached(&release.file), counted(&server)), (1, 0));
    app.ends(server, [acquire, release]);
}

#[test]
fn what_waits_and_what_is_owed_while_the_card_is_gone_goes_on_when_one_is_back() {
    let (mut server, mut app) = pointed("card");
    let window = app.window();
    let (acquire, release) = (app.line(), app.line());
    let first = app.gives(window, (&acquire, 0), (&release, 1));
    app.turns(&mut server);
    let second = app.gives(window, (&acquire, 1), (&release, 2));
    app.turns(&mut server);
    app.card.goes(true);
    server.no_new_card_pictures();
    let third = app.gives(window, (&acquire, 9), (&release, 3));
    app.card.finishes(&acquire.file, 1);
    for _ in 0..3 * TRIES {
        app.turns(&mut server);
    }
    assert_eq!(shown(&server, window.0), Some(second));
    assert_eq!(app.card.reached(&release.file), 0);
    assert!(server.owes_points());
    let back = StandIn::default();
    back.finishes(&acquire.file, 1);
    server.meets_card(Some(Box::new(back.clone())));
    assert!(!offers(&mut server, SYNC));
    for _ in 0..3 {
        app.turns(&mut server);
        server.tick();
    }
    assert_eq!(shown(&server, window.0), Some(second));
    assert_eq!(back.reached(&release.file), 1);
    back.finishes(&acquire.file, 9);
    app.turns(&mut server);
    assert_eq!(shown(&server, window.0), Some(third));
    app.turns(&mut server);
    assert_eq!(back.reached(&release.file), 2);
    assert_ne!(first, second);
    app.ends(server, [acquire, release]);
}

#[test]
fn an_app_is_let_go_when_the_new_card_knows_no_points() {
    for owed in [false, true] {
        let (mut server, mut app) = pointed("less");
        let window = app.window();
        let (acquire, release) = (app.line(), app.line());
        app.gives(window, (&acquire, 0), (&release, 1));
        app.turns(&mut server);
        app.card.goes(true);
        if owed {
            app.artist.tree.app.gives(window.0, 0);
        } else {
            app.gives(window, (&acquire, 0), (&release, 2));
        }
        app.turns(&mut server);
        server.meets_card(None);
        server.reaches_points(None);
        let (_, why) = app.thrown_out(&mut server);
        assert!(why.contains("tell"), "{why}");
        nothing_is_left_but_points(&mut server);
    }
}

#[test]
fn an_app_that_has_points_keeps_them_when_new_apps_are_offered_none() {
    let (mut server, mut app) = pointed("kept");
    let window = app.window();
    let (acquire, release) = (app.line(), app.line());
    app.artist.read(&mut server);
    server.no_new_card_pictures();
    let picture = app.gives(window, (&acquire, 1), (&release, 1));
    app.turns(&mut server);
    assert_eq!(shown(&server, window.0), None);
    app.card.finishes(&acquire.file, 1);
    app.turns(&mut server);
    assert_eq!(shown(&server, window.0), Some(picture));
    app.artist.tree.app.gives(window.0, 0);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&release.file), 1);
    app.ends(server, [acquire, release]);
}

#[test]
fn the_latest_of_the_points_given_back_together_is_reached() {
    let (mut server, mut app) = pointed("latest");
    let (first, second) = (app.window(), app.window());
    let (acquire, release) = (app.line(), app.line());
    app.gives(first, (&acquire, 0), (&release, 5));
    app.gives(second, (&acquire, 0), (&release, 3));
    app.turns(&mut server);
    app.artist.tree.app.gives(first.0, 0);
    app.artist.tree.app.gives(second.0, 0);
    app.turns(&mut server);
    assert_eq!(app.card.reached(&release.file), 5);
    app.ends(server, [acquire, release]);
}

type Mistake = fn(&mut Pointed, (u32, u32), &Line, &Line);

#[test]
fn every_mistake_with_points_costs_the_app_its_connection_and_says_why() {
    let mistakes: [(u32, &str, Mistake); 9] = [
        (1, "gone", |app, (window, synced), line, _| {
            app.artist.tree.app.destroy(window);
            app.artist.send(synced, ACQUIRE, &[line.id, 0, 1]);
        }),
        (
            2,
            "only pictures of the graphics card",
            |app, (window, synced), line, other| {
                app.points(synced, (line, 1), (other, 1));
                let buffer = app.artist.tree.app.buffer();
                app.artist.tree.app.gives(window, buffer);
            },
        ),
        (
            3,
            "needs a new picture",
            |app, (window, synced), line, _| {
                app.artist.send(synced, ACQUIRE, &[line.id, 0, 1]);
                app.artist.tree.app.commit(window);
            },
        ),
        (
            3,
            "needs a new picture",
            |app, (window, synced), line, _| {
                app.artist.send(synced, RELEASE, &[line.id, 0, 1]);
                app.artist.tree.app.gives(window, 0);
            },
        ),
        (
            4,
            "nothing tells when the picture is finished",
            |app, (window, synced), line, _| {
                app.artist.send(synced, RELEASE, &[line.id, 0, 1]);
                let picture = app.ready();
                app.artist.tree.app.gives(window, picture);
            },
        ),
        (
            4,
            "nothing tells when the picture is finished",
            |app, (window, _), _, _| {
                let picture = app.ready();
                app.artist.tree.app.gives(window, picture);
            },
        ),
        (
            5,
            "nothing tells when Bach has read",
            |app, (window, synced), line, _| {
                app.artist.send(synced, ACQUIRE, &[line.id, 0, 1]);
                let picture = app.ready();
                app.artist.tree.app.gives(window, picture);
            },
        ),
        (6, "before it is finished", |app, window, line, _| {
            app.gives(window, (line, 2), (line, 2));
        }),
        (0, "already", |app, (window, _), _, _| {
            app.synced(window);
        }),
    ];
    for part in [false, true] {
        for (wanted, reason, mistake) in &mistakes {
            let (mut server, mut app) = pointed("mistake");
            let (line, other) = (app.line(), app.line());
            let surface = if part {
                let window = app.artist.tree.app.surface();
                let (part, _) = app.artist.tree.under(window);
                (part, app.synced(part))
            } else {
                app.window()
            };
            let good = app.gives(surface, (&line, 0), (&other, 1));
            app.artist.tree.app.destroy(good);
            app.turns(&mut server);
            mistake(&mut app, surface, &line, &other);
            let (code, why) = app.thrown_out(&mut server);
            assert_eq!(code, *wanted, "{why}");
            assert!(why.contains(reason), "{why}");
            nothing_is_left_but_points(&mut server);
        }
    }
}

fn nothing_is_left_but_points(server: &mut Server) {
    stay(server, 0, "after the app was let go");
    server.reaches_points(None);
    server.tick();
    nothing_is_left(server);
}

#[test]
fn a_file_that_is_no_timeline_is_refused_as_soon_as_a_card_can_look_at_it() {
    let (mut server, mut app) = pointed("strange");
    app.card.0.borrow_mut().strange = true;
    app.card.goes(true);
    let window = app.window();
    let unseen = app.line();
    app.gives(window, (&unseen, 1), (&unseen, 2));
    app.turns(&mut server);
    assert_eq!(shown(&server, window.0), None);
    let mut late = Pointed::beside(&mut server, app.card.clone(), app.name.clone());
    let mut other = Pointed::beside(&mut server, app.card.clone(), app.name.clone());
    app.card.goes(false);
    server.meets_card(Some(Box::new(app.card.clone())));
    let (_, why) = app.thrown_out(&mut server);
    assert!(why.contains("cannot tell Bach"), "{why}");
    late.line();
    let (code, why) = late.thrown_out(&mut server);
    assert_eq!(code, 1);
    assert!(why.contains("no timeline"), "{why}");
    other.card.goes(true);
    let window = other.window();
    let unseen = other.line();
    other.turns(&mut server);
    other.card.goes(false);
    other.gives(window, (&unseen, 1), (&unseen, 2));
    let (_, why) = other.thrown_out(&mut server);
    assert!(why.contains("cannot tell Bach"), "{why}");
}

#[test]
fn an_app_whose_point_nobody_can_wait_for_is_let_go_and_never_shown_unfinished() {
    let (mut server, mut app) = pointed("untold");
    let window = app.window();
    let (acquire, release) = (app.line(), app.line());
    let mut other = Pointed::beside(&mut server, app.card.clone(), app.name.clone());
    let kept = other.window();
    let line = other.line();
    let picture = other.gives(kept, (&line, 0), (&line, 1));
    other.turns(&mut server);
    let before = server.gifts;
    app.card.fails(1);
    app.gives(window, (&acquire, 1), (&release, 1));
    let (_, why) = app.thrown_out(&mut server);
    assert_eq!(server.gifts, before);
    assert!(why.contains("cannot tell Bach"), "{why}");
    other.turns(&mut server);
    assert_eq!(shown(&server, kept.0), Some(picture));
    assert!(server.unfinished.is_empty());
}

fn owing(name: &str) -> (Server, Pointed, Line) {
    let (mut server, mut app) = pointed(name);
    let window = app.window();
    let line = app.line();
    app.gives(window, (&line, 0), (&line, 1));
    app.turns(&mut server);
    app.artist.tree.app.gives(window.0, 0);
    app.artist.read(&mut server);
    assert!(server.owes_points());
    (server, app, line)
}

#[test]
fn a_point_that_cannot_be_reached_at_first_is_tried_again() {
    let (mut server, mut app, line) = owing("tried");
    app.card.fails(usize::from(TRIES) - 2);
    server.misses_points();
    for _ in 0..TRIES {
        app.turns(&mut server);
    }
    assert_eq!(app.card.reached(&line.file), 1);
    assert!(!server.owes_points());
    app.ends(server, [line]);
}

#[test]
fn an_app_whose_picture_cannot_be_given_back_is_let_go_after_a_few_tries() {
    let (mut server, app, line) = owing("refused");
    app.card.fails(usize::MAX);
    app.card.0.borrow_mut().tried = 0;
    for _ in 0..3 * TRIES {
        server.reaches_points(None);
    }
    assert_eq!(app.card.0.borrow().tried, usize::from(TRIES));
    assert_eq!(app.card.reached(&line.file), 0);
    assert!(!server.owes_points());
    let (_, why) = app.thrown_out(&mut server);
    assert!(why.contains("has read its picture"), "{why}");
}

#[test]
fn an_app_is_let_go_when_the_card_never_says_that_bach_has_read() {
    let (mut server, app, line) = owing("missed");
    for _ in 1..TRIES {
        server.misses_points();
        assert!(server.owes_points());
    }
    server.misses_points();
    assert!(!server.owes_points());
    assert_eq!(app.card.reached(&line.file), 0);
    let (_, why) = app.thrown_out(&mut server);
    assert!(why.contains("has read its picture"), "{why}");
}

#[test]
fn an_app_that_leaves_while_the_card_is_gone_leaves_no_timeline_behind() {
    let (mut server, mut app) = pointed("left");
    let mut other = Pointed::beside(&mut server, app.card.clone(), app.name.clone());
    let (mut lines, mut windows) = (Vec::new(), Vec::new());
    for app in [&mut app, &mut other] {
        let window = app.window();
        let line = app.line();
        app.gives(window, (&line, 0), (&line, 1));
        app.turns(&mut server);
        app.artist.tree.app.destroy(line.id);
        lines.push(line);
        windows.push(window.0);
    }
    app.card.goes(true);
    app.artist.tree.app.gives(windows[0], 0);
    other.artist.tree.app.gives(windows[1], 0);
    app.turns(&mut server);
    other.turns(&mut server);
    assert!(server.owes_points());
    let (gone, card) = (lines.remove(0), app.card.clone());
    drop(app);
    for _ in 0..3 {
        other.turns(&mut server);
    }
    assert!(server.owes_points());
    card.goes(false);
    other.turns(&mut server);
    assert_eq!(
        (card.reached(&gone.file), card.reached(&lines[0].file)),
        (0, 1)
    );
    card.goes(true);
    drop(gone);
    other.ends(server, lines);
}

#[test]
fn a_picture_that_waits_for_another_to_be_given_back_is_shown_then() {
    let (mut server, mut app) = pointed("chained");
    let (first, second) = (app.window(), app.window());
    let line = app.line();
    app.gives(first, (&line, 0), (&line, 1));
    app.turns(&mut server);
    let picture = app.gives(second, (&line, 1), (&line, 2));
    app.turns(&mut server);
    assert_eq!(shown(&server, second.0), None);
    app.artist.tree.app.gives(first.0, 0);
    app.turns(&mut server);
    app.turns(&mut server);
    assert_eq!(shown(&server, second.0), Some(picture));
    app.ends(server, [line]);
}

#[test]
fn an_app_holds_one_timeline_and_one_view_for_each_it_made() {
    let (mut server, mut app) = pointed("counted");
    let (window, synced) = app.window();
    let line = app.line();
    app.turns(&mut server);
    let mut apps = Vec::new();
    let backend = server.handle.backend_handle();
    backend.with_all_clients(|client| apps.push(client));
    let kept = Tally {
        doors: 5,
        surfaces: 1,
        pools: 1,
        views: 1,
        timelines: 1,
        ..Tally::default()
    };
    assert_eq!(server.held.of(&apps[0]), kept);
    for object in [synced, line.id, window, app.door] {
        app.artist.tree.app.destroy(object);
    }
    app.turns(&mut server);
    let kept = Tally {
        doors: 4,
        pools: 1,
        ..Tally::default()
    };
    assert_eq!(server.held.of(&apps[0]), kept);
    app.ends(server, [line]);
}

#[test]
fn random_apps_get_each_picture_back_once_nobody_shows_it_and_leave_nothing() {
    for seed in SEEDS {
        random_points(seed);
    }
}

struct Given {
    surface: u32,
    picture: u32,
    release: Line,
}

fn random_points(seed: u64) {
    let name = format!("bach-point-random-{seed}-{}", std::process::id());
    let mut server = offering();
    let card = StandIn::default();
    server.takes_points(Some(Box::new(card.clone())));
    let mut dice = Dice(seed);
    let (mut back, mut waited) = (0, 0);
    for _ in 0..60 {
        let mut app = Pointed::beside(&mut server, card.clone(), name.clone());
        let mut surfaces = vec![app.window()];
        let window = surfaces[0].0;
        let acquire = app.line();
        let (mut asked, mut done) = (0, 0);
        let mut given: Vec<Given> = Vec::new();
        let mut roles: Vec<(u32, u32)> = Vec::new();
        for _ in 0..80 {
            let of = usize::try_from(dice.below(u32::try_from(surfaces.len()).unwrap())).unwrap();
            let (surface, synced) = surfaces[of];
            match dice.below(12) {
                0 if surfaces.len() < 6 => {
                    let (part, role) = app.artist.tree.under(surface);
                    if dice.below(3) == 0 {
                        app.artist.tree.alone(role);
                    }
                    let synced = app.synced(part);
                    surfaces.push((part, synced));
                    roles.push((part, role));
                }
                1 if surface != window => {
                    app.artist.tree.app.destroy(surface);
                    surfaces.remove(of);
                }
                2..=6 => {
                    asked += dice.below(2);
                    let release = app.line();
                    let picture = app.gives((surface, synced), (&acquire, asked), (&release, 1));
                    if dice.below(3) == 0 {
                        app.artist.tree.app.destroy(release.id);
                    }
                    given.push(Given {
                        surface,
                        picture,
                        release,
                    });
                }
                7 if done < asked => {
                    done += 1;
                    card.finishes(&acquire.file, u64::from(done));
                }
                8 => app.artist.tree.app.gives(surface, 0),
                _ => app.artist.tree.app.commit(surface),
            }
            app.turns(&mut server);
            app.turns(&mut server);
            waited += server.waits.now();
            for one in &given {
                let shows = shown(&server, one.surface) == Some(one.picture);
                let reached = card.reached(&one.release.file) == 1;
                assert!(!(shows && reached), "with seed {seed}");
                back += usize::from(reached);
            }
        }
        if dice.below(2) == 0 {
            card.finishes(&acquire.file, u64::from(asked));
            roles.retain(|(part, _)| surfaces.iter().all(|(surface, _)| surface != part));
            for (_, role) in roles {
                app.artist.tree.app.destroy(role);
            }
            for (surface, _) in surfaces.iter().rev() {
                app.artist.tree.app.gives(*surface, 0);
            }
            app.turns(&mut server);
            app.turns(&mut server);
            assert_eq!(server.waits.now(), 0, "with seed {seed}");
            for (surface, _) in surfaces.iter().rev() {
                app.artist.tree.app.destroy(*surface);
            }
            app.turns(&mut server);
            app.turns(&mut server);
        }
        drop(app);
        nothing_is_left_but_points(&mut server);
        for one in &given {
            assert_eq!(card.reached(&one.release.file), 1, "with seed {seed}");
        }
        drop((given, acquire));
        card.0.borrow_mut().waits.clear();
        settles_at(&name, (0, 0), "after a random app");
    }
    assert!(back > 10_000 && waited > 1000, "{back} {waited}");
}

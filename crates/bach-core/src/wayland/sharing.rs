use std::time::{Duration, Instant};

use smithay::backend::allocator::{Format, Fourcc, Modifier};
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::reexports::wayland_server::Resource;

use super::blurring::{SET_REAL_BLUR, SET_WALLPAPER_BLUR, papered};
use super::capturing::{
    BLACK, COPIES, DAMAGE, DONE, FAILED, HIDE_FROM_CAPTURE, Heard, OVER, PAINT_CURSORS, READY,
    Recorder, SHM_FORMAT, SIZE, STOPPED, TIME, TRANSFORM, WRONG_BUFFER, body, color, frame, heard,
    lit, told,
};
use super::cards::{WINDOW, offering};
use super::drawing::{BLUE, GREEN, Onscreen, RED, Studio, Win, on_software, screen};
use super::lifecycle::server;
use super::locking::Locker;
use super::managers::{RENDER_FINISH, text_of};
use super::outputs::Lit;
use super::rounding::{channels, stage};
use super::wire::{Wire, text, words};
use super::*;
use crate::backend::capture::{SharedByCpu, window_by_the_card, window_by_the_cpu};
use crate::backend::gpu::Waited;
use crate::control::Why;

const LIST: &str = "ext_foreign_toplevel_list_v1";
const WINDOW_SOURCES: &str = "ext_foreign_toplevel_image_capture_source_manager_v1";

const TOPLEVEL: u32 = 0;
const FINISHED: u32 = 1;

const CLOSED: u32 = 0;
const ENTRY_DONE: u32 = 1;
const TITLE: u32 = 2;
const APP_ID: u32 = 3;
const IDENTIFIER: u32 = 4;

const SET_TITLE: u32 = 2;
const SET_APP_ID: u32 = 3;
const SHOW_IN_CAPTURE: u32 = HIDE_FROM_CAPTURE + 1;

struct Sharer {
    list: u32,
    sources: u32,
    copies: u32,
    entries: Vec<u32>,
}

impl Sharer {
    fn new(server: &mut Server, studio: &mut Studio) -> (Sharer, Heard) {
        let sources = studio.desk.door(server, WINDOW_SOURCES, 1);
        let copies = studio.desk.door(server, COPIES, 1);
        let list = studio.desk.door(server, LIST, 1);
        let mut sharer = Sharer {
            list,
            sources,
            copies,
            entries: Vec::new(),
        };
        let first = heard(studio, server);
        sharer.hears(&first);
        (sharer, first)
    }

    fn hears(&mut self, heard: &Heard) {
        let own = heard
            .iter()
            .filter(|(from, code, _)| *from == self.list && *code == TOPLEVEL);
        let made = own.map(|(_, _, body)| super::wire::word(body, 0));
        self.entries.extend(made);
    }

    fn session(&self, wire: &mut Wire, entry: u32, options: u32) -> u32 {
        let source = wire.id();
        wire.send(self.sources, 0, &words(&[source, entry]));
        let session = wire.id();
        wire.send(self.copies, 0, &words(&[session, source, options]));
        wire.send(source, 0, &[]);
        session
    }
}

fn said(heard: &Heard, object: u32, opcode: u32) -> Option<String> {
    let mut own = heard.iter();
    let found = own.find(|(from, code, _)| *from == object && *code == opcode)?;
    text_of(&found.2)
}

fn sharing() -> (Server, Studio) {
    let mut server = server();
    screen(&mut server);
    server.offers_capture();
    server.outputs(&[lit(1, "DP-1", 0)]);
    let studio = Studio::new(&mut server);
    (server, studio)
}

fn shared(width: u32, height: u32, painted: u32) -> (Server, Studio, Win, Sharer) {
    let (mut server, mut studio) = sharing();
    let win = studio.shows(&mut server, width, height, painted);
    studio.settles(&mut server);
    let (sharer, _) = Sharer::new(&mut server, &mut studio);
    (server, studio, win, sharer)
}

fn asks(studio: &mut Studio, session: u32, size: (u32, u32)) -> u32 {
    let buffer = studio.painted(size.0, size.1, GREEN);
    let wire = &mut studio.desk.wire;
    let frame = frame(wire, session);
    wire.send(frame, 1, &words(&[buffer]));
    wire.send(frame, 2, &words(&[0, 0, size.0, size.1]));
    wire.send(frame, 3, &[]);
    frame
}

fn drawn(server: &mut Server) -> usize {
    let mut cpu = PixmanRenderer::new().unwrap();
    let wanted = server.captures_of_windows();
    let count = wanted.len();
    for shared in wanted {
        let id = shared.wanted.id;
        server.capture_begun(id);
        window_by_the_cpu(&mut cpu, &mut SharedByCpu::default(), shared).unwrap();
        server.captured(id, Duration::from_secs(1));
    }
    count
}

fn seen(studio: &mut Studio, server: &mut Server, session: u32, size: (u32, u32)) -> Onscreen {
    let frame = asks(studio, session, size);
    heard(studio, server);
    assert_eq!(drawn(server), 1);
    let heard = heard(studio, server);
    assert_eq!(told(&heard, frame), [TRANSFORM, DAMAGE, TIME, READY]);
    studio.desk.wire.send(frame, 0, &[]);
    studio.holds((size.0.cast_signed(), size.1.cast_signed()))
}

fn names(studio: &mut Studio, win: Win, title: &str, app: &str) {
    let top = win.xdg + 1;
    studio.desk.wire.send(top, SET_TITLE, &text(title));
    studio.desk.wire.send(top, SET_APP_ID, &text(app));
}

#[test]
fn the_list_names_each_window_with_its_title_its_app_and_a_name_of_its_own() {
    let (mut server, mut studio) = sharing();
    for (title, app) in [("Notes", "org.notes"), ("a\nb", "term")] {
        let win = studio.window(&mut server);
        names(&mut studio, win, title, app);
        let picture = studio.painted(20, 10, RED);
        studio.gives(win.surface, picture);
    }
    studio.window(&mut server);
    studio.settles(&mut server);
    let (sharer, heard) = Sharer::new(&mut server, &mut studio);
    let [notes, term] = sharer.entries[..] else {
        panic!("{:?}", sharer.entries);
    };
    for entry in [notes, term] {
        assert_eq!(told(&heard, entry), [IDENTIFIER, TITLE, APP_ID, ENTRY_DONE]);
    }
    let of = |entry, code| said(&heard, entry, code).unwrap();
    let mut listed = [notes, term].map(|entry| (of(entry, TITLE), of(entry, APP_ID)));
    listed.sort();
    let wanted = [("Notes", "org.notes"), ("a b", "term")];
    assert_eq!(listed, wanted.map(|(a, b)| (a.into(), b.into())));
    assert_ne!(of(notes, IDENTIFIER), of(term, IDENTIFIER));
    assert!(of(notes, IDENTIFIER).len() <= 32);
    let (mut other, mut elsewhere, ..) = shared(20, 10, RED);
    let (sharer, heard) = Sharer::new(&mut other, &mut elsewhere);
    let first = said(&heard, sharer.entries[0], IDENTIFIER).unwrap();
    let known = [of(notes, IDENTIFIER), of(term, IDENTIFIER)];
    assert!(known.iter().all(|one| one[..16] != first[..16]));
}

#[test]
fn a_list_counts_until_the_last_window_told_there_is_let_go() {
    let (mut server, mut studio, win, _) = shared(20, 10, RED);
    let doors = server.doors_of_a_lister();
    let mut kept = Vec::new();
    for _ in 0..40 {
        let (sharer, _) = Sharer::new(&mut server, &mut studio);
        let wire = &mut studio.desk.wire;
        wire.send(sharer.sources, 1, &[]);
        wire.send(sharer.copies, 2, &[]);
        wire.send(sharer.list, 0, &[]);
        wire.send(sharer.list, 1, &[]);
        kept.extend(sharer.entries);
    }
    studio.settles(&mut server);
    assert_eq!(server.doors_of_a_lister(), doors + 40);
    studio.desk.wire.send(win.surface, 1, &words(&[0, 0, 0]));
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(server.doors_of_a_lister(), doors + 40);
    for entry in kept.drain(..) {
        studio.desk.wire.send(entry, 0, &[]);
    }
    studio.settles(&mut server);
    assert_eq!(server.doors_of_a_lister(), doors);
}

#[test]
fn a_name_that_is_too_long_is_cut_between_two_letters() {
    let (mut server, mut studio) = sharing();
    let win = studio.window(&mut server);
    names(&mut studio, win, &format!("a{}", "é".repeat(900)), "");
    let picture = studio.painted(20, 10, RED);
    studio.gives(win.surface, picture);
    studio.settles(&mut server);
    let (sharer, heard) = Sharer::new(&mut server, &mut studio);
    let title = said(&heard, sharer.entries[0], TITLE).unwrap();
    assert_eq!(title, format!("a{}", "é".repeat(511)));
}

#[test]
fn a_window_that_opens_changes_its_name_or_closes_is_told_once() {
    let (mut server, mut studio) = sharing();
    let (mut sharer, first) = Sharer::new(&mut server, &mut studio);
    assert!(told(&first, sharer.list).is_empty());
    let win = studio.shows(&mut server, 20, 10, RED);
    let opened = heard(&mut studio, &mut server);
    sharer.hears(&opened);
    let entry = sharer.entries[0];
    let own = said(&opened, entry, IDENTIFIER).unwrap();
    names(&mut studio, win, "Notes", "");
    studio.desk.wire.send(win.surface, 6, &[]);
    let renamed = heard(&mut studio, &mut server);
    assert_eq!(told(&renamed, entry), [TITLE, ENTRY_DONE]);
    assert_eq!(said(&renamed, entry, TITLE).unwrap(), "Notes");
    studio.desk.wire.send(win.surface, 6, &[]);
    assert!(told(&heard(&mut studio, &mut server), entry).is_empty());
    studio.gives(win.surface, 0);
    assert_eq!(told(&heard(&mut studio, &mut server), entry), [CLOSED]);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.answered(&mut server, win.xdg);
    let picture = studio.painted(20, 10, RED);
    studio.gives(win.surface, picture);
    let again = heard(&mut studio, &mut server);
    assert!(told(&again, entry).is_empty());
    sharer.hears(&again);
    let new = said(&again, sharer.entries[1], IDENTIFIER).unwrap();
    assert_ne!(new, own);
}

#[test]
fn a_list_that_was_stopped_hears_of_no_new_window_but_of_the_end_of_an_old_one() {
    let (mut server, mut studio, win, sharer) = shared(20, 10, RED);
    studio.desk.wire.send(sharer.list, 0, &[]);
    let stopped = heard(&mut studio, &mut server);
    assert_eq!(told(&stopped, sharer.list), [FINISHED]);
    studio.shows(&mut server, 20, 10, BLUE);
    studio.desk.wire.send(sharer.list, 0, &[]);
    studio.gives(win.surface, 0);
    let after = heard(&mut studio, &mut server);
    assert!(told(&after, sharer.list).is_empty());
    assert_eq!(told(&after, sharer.entries[0]), [CLOSED]);
}

fn area(x: i32, y: i32, width: u32, height: u32) -> Option<bach_model::Rect> {
    Some(bach_model::Rect {
        at: bach_model::Point { x, y },
        size: bach_model::Size { width, height },
    })
}

#[test]
fn a_window_is_told_where_it_can_be_seen_and_not_when_another_covers_it() {
    let (mut server, mut studio, _, _) = shared(60, 40, RED);
    let seen = |server: &Server| {
        let told = server.windows_told();
        told.iter().map(|window| window.seen).collect::<Vec<_>>()
    };
    assert_eq!(seen(&server), [area(70, 30, 60, 40)]);
    let active = |server: &Server| {
        let told = server.windows_told();
        told.iter().map(|window| window.active).collect::<Vec<_>>()
    };
    assert_eq!(active(&server), [true]);
    let small = studio.shows(&mut server, 20, 10, BLUE);
    studio.settles(&mut server);
    assert_eq!(active(&server), [true, false]);
    let [above, below] = seen(&server)[..] else {
        panic!("not two windows");
    };
    assert_eq!(above.unwrap().size, area(0, 0, 20, 10).unwrap().size);
    assert_eq!(below, area(70, 30, 60, 40));
    let big = studio.painted(200, 100, BLUE);
    studio.gives(small.surface, big);
    studio.settles(&mut server);
    assert_eq!(seen(&server), [area(0, 0, 200, 100), None]);
    let half = studio.painted(100, 100, BLUE);
    studio.gives(small.surface, half);
    studio.settles(&mut server);
    assert_eq!(seen(&server)[1], area(70, 30, 60, 40));
    let first = &server.windows_told()[0];
    let (_, heard) = Sharer::new(&mut server, &mut studio);
    let mut named = heard.iter().filter(|(_, code, _)| *code == IDENTIFIER);
    let same =
        |(_, _, body): &(u32, u32, Vec<u8>)| text_of(body).as_ref() == Some(&first.identifier);
    assert!(named.any(same));
    server.offers_lock();
    let locker = Locker::new(&mut server, "locker");
    assert_eq!(seen(&server), [None, None]);
    assert_eq!(active(&server), [false, false]);
    drop(locker);
}

#[test]
fn a_captured_window_is_drawn_alone_from_its_own_corner() {
    let (mut server, mut studio, win, sharer) = shared(60, 40, RED);
    studio.frames(win, [10, 5, 40, 30]);
    let picture = studio.painted(60, 40, RED);
    studio.stains_last([10, 5, 3, 3], 60, 40, BLUE);
    studio.gives(win.surface, picture);
    studio.shows(&mut server, 200, 100, GREEN);
    studio.settles(&mut server);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let first = heard(&mut studio, &mut server);
    assert_eq!(told(&first, session), [SIZE, SHM_FORMAT, SHM_FORMAT, DONE]);
    assert_eq!(body(&first, session, SIZE), [40, 30]);
    assert!(server.is_captured());
    assert!(server.captured_places().is_empty());
    assert_eq!(server.captured_windows().len(), 1);
    let seen = seen(&mut studio, &mut server, session, (40, 30));
    assert_eq!(color(&seen, 1, 1), channels(BLUE));
    for spot in [(4, 1), (39, 29)] {
        assert_eq!(color(&seen, spot.0, spot.1), channels(RED), "{spot:?}");
    }
    studio.desk.wire.send(session, 1, &[]);
    studio.settles(&mut server);
    assert!(!server.is_captured());
    assert_eq!(server.takes_captured_windows().len(), 1);
    assert!(server.takes_captured_windows().is_empty());
}

#[test]
fn the_card_and_the_cpu_draw_a_captured_window_the_same_way() {
    let (mut server, mut studio, _, sharer) = shared(40, 30, RED);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let frame = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    let mut gpu = on_software();
    let mut wanted = server.captures_of_windows();
    let one = wanted.pop().unwrap();
    let id = one.wanted.id;
    let mut kept = Default::default();
    let at = Duration::from_secs(1);
    let (drawing, read) = window_by_the_card(gpu.renderer(), &mut kept, one, at).unwrap();
    assert!(!read);
    server.capture_begun(id);
    while matches!(drawing.waited(Instant::now()), Waited::Still) {
        std::thread::sleep(Duration::from_millis(1));
    }
    drawing.ends(gpu.renderer()).unwrap();
    server.captured(id, at);
    assert!(told(&heard(&mut studio, &mut server), frame).contains(&READY));
    let seen = studio.holds((40, 30));
    for spot in [(0, 0), (39, 29)] {
        assert_eq!(color(&seen, spot.0, spot.1), channels(RED));
    }
}

#[test]
fn what_a_window_leaves_clear_is_black_and_its_menu_lies_over_it() {
    let (mut server, mut studio, win, sharer) = shared(60, 40, 0);
    let menu = studio.menu(&mut server, win, 20, 10);
    let blue = studio.painted(20, 10, BLUE);
    studio.gives(menu.surface, blue);
    studio.settles(&mut server);
    let stands = server.windows().drawn();
    let offset = (
        stands[1].at.x - stands[0].at.x,
        stands[1].at.y - stands[0].at.y,
    );
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let seen = seen(&mut studio, &mut server, session, (60, 40));
    let over =
        |x, y| (offset.0..offset.0 + 20).contains(&x) && (offset.1..offset.1 + 10).contains(&y);
    for (x, y) in [(0, 0), (59, 39), (offset.0 + 1, offset.1 + 1), (19, 9)] {
        let wanted = if over(x, y) { BLUE } else { BLACK };
        assert_eq!(color(&seen, x, y), channels(wanted), "{x} {y} {offset:?}");
    }
}

#[test]
fn a_captured_window_has_the_scale_of_its_screen() {
    let (mut server, mut studio, _, sharer) = shared(40, 30, RED);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let waits = asks(&mut studio, session, (40, 30));
    let first = heard(&mut studio, &mut server);
    assert_eq!(body(&first, session, SIZE), [40, 30]);
    server.outputs(&[Lit {
        scale: 180,
        ..lit(1, "DP-1", 0)
    }]);
    let scaled = heard(&mut studio, &mut server);
    assert_eq!(body(&scaled, session, SIZE), [60, 45]);
    assert_eq!(drawn(&mut server), 0);
    let late = heard(&mut studio, &mut server);
    assert_eq!(body(&late, waits, FAILED), [WRONG_BUFFER]);
    studio.desk.wire.send(waits, 0, &[]);
    let seen = seen(&mut studio, &mut server, session, (60, 45));
    assert_eq!(color(&seen, 59, 44), channels(RED));
}

#[test]
fn a_window_that_moves_to_a_screen_of_another_scale_tells_its_new_size() {
    let (mut server, mut studio, _, sharer) = shared(40, 30, RED);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let waits = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    let right = bach_model::Spot {
        place: bach_model::PlaceId(2),
        at: bach_model::Point { x: 200, y: 0 },
        size: bach_model::Size {
            width: 200,
            height: 100,
        },
    };
    let sharp = Lit {
        scale: 240,
        ..lit(2, "DP-2", 200)
    };
    server.screens_and_outputs(Some(&[right]), Some(&[sharp]));
    let moved = heard(&mut studio, &mut server);
    assert_eq!(body(&moved, session, SIZE), [80, 60]);
    assert_eq!(drawn(&mut server), 0);
    let late = heard(&mut studio, &mut server);
    assert_eq!(body(&late, waits, FAILED), [WRONG_BUFFER]);
}

#[test]
fn a_window_that_is_resized_while_its_picture_is_drawn_ends_that_picture() {
    let (mut server, mut studio, win, sharer) = shared(40, 30, RED);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let drawing = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    let id = server.captures_of_windows()[0].wanted.id;
    server.capture_begun(id);
    let blue = studio.painted(40, 30, BLUE);
    studio.gives(win.surface, blue);
    assert!(told(&heard(&mut studio, &mut server), drawing).is_empty());
    assert!(server.capture_lives(id));
    let bigger = studio.painted(60, 45, BLUE);
    studio.gives(win.surface, bigger);
    let ended = heard(&mut studio, &mut server);
    assert_eq!(body(&ended, session, SIZE), [60, 45]);
    assert_eq!(body(&ended, drawing, FAILED), [WRONG_BUFFER]);
    assert!(!server.capture_lives(id));
    server.captured(id, Duration::ZERO);
    assert!(told(&heard(&mut studio, &mut server), drawing).is_empty());
}

#[test]
fn a_picture_that_the_card_can_no_longer_draw_fails_though_the_window_stands_still() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    screen(&mut server);
    server.offers_capture();
    server.outputs(&[lit(1, "DP-1", 0)]);
    let mut studio = Studio::new(&mut server);
    let door = studio.desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
    studio.shows(&mut server, 64, 32, RED);
    studio.settles(&mut server);
    let (sharer, _) = Sharer::new(&mut server, &mut studio);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    seen(&mut studio, &mut server, session, (64, 32));
    let linear = Format {
        code: Fourcc::Argb8888,
        modifier: Modifier::Linear,
    };
    server.captures_by_the_card(Some(ByTheCard::both(1, |_| true, &[linear])));
    let (_, buffer) = studio.drew(door, false, WINDOW);
    let wire = &mut studio.desk.wire;
    let waits = frame(wire, session);
    wire.send(waits, 1, &words(&[buffer]));
    wire.send(waits, 3, &[]);
    heard(&mut studio, &mut server);
    assert_eq!(drawn(&mut server), 0);
    assert!(told(&heard(&mut studio, &mut server), waits).is_empty());
    server.captures_by_the_card(None);
    assert_eq!(drawn(&mut server), 0);
    let failed = heard(&mut studio, &mut server);
    assert_eq!(body(&failed, waits, FAILED), [WRONG_BUFFER]);
}

#[test]
fn the_pointer_is_in_the_picture_when_it_is_asked_for_and_over_the_window() {
    let (mut server, mut studio, _, sharer) = shared(60, 40, RED);
    let all = |seen: &Onscreen| {
        let mut spots = (0..40).flat_map(|y| (0..60).map(move |x| (x, y)));
        spots.all(|(x, y)| color(seen, x, y) == channels(RED))
    };
    for (options, plain) in [(0, true), (PAINT_CURSORS, false)] {
        let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], options);
        let seen = seen(&mut studio, &mut server, session, (60, 40));
        assert_eq!(all(&seen), plain);
    }
    studio.shows(&mut server, 200, 100, BLUE);
    studio.settles(&mut server);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], PAINT_CURSORS);
    let seen = seen(&mut studio, &mut server, session, (60, 40));
    assert!(all(&seen));
}

#[test]
fn a_frame_waits_until_the_window_shows_something_else() {
    let (mut server, mut studio, win, sharer) = shared(40, 30, RED);
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    seen(&mut studio, &mut server, session, (40, 30));
    let waits = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    assert_eq!(drawn(&mut server), 0);
    let other = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    seen(&mut studio, &mut server, other, (40, 30));
    let blue = studio.painted(40, 30, BLUE);
    studio.gives(win.surface, blue);
    assert!(told(&heard(&mut studio, &mut server), waits).is_empty());
    assert_eq!(drawn(&mut server), 1);
    assert!(told(&heard(&mut studio, &mut server), waits).contains(&READY));
}

#[test]
fn a_capture_ends_when_its_window_closes_and_no_other_window_takes_its_place() {
    let (mut server, mut studio, win, sharer) = shared(40, 30, RED);
    let entry = sharer.entries[0];
    let session = sharer.session(&mut studio.desk.wire, entry, 0);
    let waits = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    studio.gives(win.surface, 0);
    let ended = heard(&mut studio, &mut server);
    assert_eq!(told(&ended, session), [STOPPED]);
    assert_eq!(body(&ended, waits, FAILED), [OVER]);
    assert!(!server.is_captured());
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.answered(&mut server, win.xdg);
    let blue = studio.painted(40, 30, BLUE);
    studio.gives(win.surface, blue);
    studio.settles(&mut server);
    let late = sharer.session(&mut studio.desk.wire, entry, 0);
    assert_eq!(told(&heard(&mut studio, &mut server), late), [STOPPED]);
    assert_eq!(drawn(&mut server), 0);
}

#[test]
fn a_captured_window_is_black_while_the_session_is_locked() {
    let (mut server, mut studio, _, sharer) = shared(40, 30, RED);
    server.offers_lock();
    let session = sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    let open = seen(&mut studio, &mut server, session, (40, 30));
    assert_eq!(color(&open, 20, 15), channels(RED));
    let locker = Locker::new(&mut server, "locker");
    assert!(server.locked());
    let locked = seen(&mut studio, &mut server, session, (40, 30));
    assert_eq!(color(&locked, 20, 15), channels(BLACK));
    let waits = asks(&mut studio, session, (40, 30));
    heard(&mut studio, &mut server);
    assert_eq!(drawn(&mut server), 0);
    assert!(told(&heard(&mut studio, &mut server), waits).is_empty());
    drop(locker);
}

#[test]
fn a_window_hidden_from_capture_leaves_the_list_and_a_capture_of_it_turns_black() {
    let mut stage = stage(|studio, server| {
        server.offers_capture();
        server.outputs(&[lit(1, "DP-1", 0)]);
        studio.shows(server, 40, 30, RED);
    });
    let window = stage.window;
    let (mut sharer, _) = Sharer::new(&mut stage.server, &mut stage._studio);
    let entry = sharer.entries[0];
    let session = sharer.session(&mut stage._studio.desk.wire, entry, 0);
    let first = seen(&mut stage._studio, &mut stage.server, session, (40, 30));
    assert_eq!(color(&first, 20, 15), channels(RED));
    stage.wm.wire.send(window, HIDE_FROM_CAPTURE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let hidden = heard(&mut stage._studio, &mut stage.server);
    assert_eq!(told(&hidden, entry), [CLOSED]);
    assert!(told(&hidden, session).is_empty());
    let black = seen(&mut stage._studio, &mut stage.server, session, (40, 30));
    assert_eq!(color(&black, 20, 15), channels(BLACK));
    stage.next_round();
    stage.wm.wire.send(window, SHOW_IN_CAPTURE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let shown = heard(&mut stage._studio, &mut stage.server);
    sharer.hears(&shown);
    assert_eq!(sharer.entries.len(), 2);
    let back = seen(&mut stage._studio, &mut stage.server, session, (40, 30));
    assert_eq!(color(&back, 20, 15), channels(RED));
}

#[test]
fn a_captured_window_out_of_sight_goes_on_drawing_at_full_pace() {
    let mut stage = stage(|studio, server| {
        server.offers_capture();
        server.outputs(&[lit(1, "DP-1", 0)]);
        studio.shows(server, 40, 30, RED);
    });
    let (sharer, _) = Sharer::new(&mut stage.server, &mut stage._studio);
    let window = stage.window;
    stage.wm.wire.send(window, super::managers::HIDE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    assert!(stage.server.windows().drawn().is_empty());
    let surface = stage.server.windows().stack()[0].id;
    let surface = stage.server.root(bach_model::Part::Window(surface));
    let surface = surface.unwrap().0.id().protocol_id();
    let signs = |stage: &mut super::rounding::Stage| {
        let sign = stage._studio.desk.wire.id();
        stage._studio.desk.wire.send(surface, 3, &words(&[sign]));
        stage._studio.desk.wire.send(surface, 6, &[]);
        heard(&mut stage._studio, &mut stage.server);
        stage.server.tick_beside_screens(Instant::now());
        !told(&heard(&mut stage._studio, &mut stage.server), sign).is_empty()
    };
    assert!(!signs(&mut stage));
    let session = sharer.session(&mut stage._studio.desk.wire, sharer.entries[0], 0);
    let seen = seen(&mut stage._studio, &mut stage.server, session, (40, 30));
    assert_eq!(color(&seen, 20, 15), channels(RED));
    assert!(signs(&mut stage));
}

#[test]
fn a_captured_window_leaves_the_blur_of_the_screens_as_it_is() {
    let (mut stage, _) = papered(|studio, server| {
        server.offers_capture();
        server.outputs(&[lit(1, "DP-1", 0)]);
        studio.shows(server, 60, 40, 0);
        studio.shows(server, 200, 100, GREEN);
    });
    let glass = stage.window;
    stage.wm.wire.send(glass, SET_WALLPAPER_BLUR, &words(&[4]));
    stage.wm.wire.send(glass, SET_REAL_BLUR, &words(&[1]));
    stage.wm.wire.send(stage.windows[1], HIDE_FROM_CAPTURE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let (sharer, _) = Sharer::new(&mut stage.server, &mut stage._studio);
    let entry = sharer.entries[0];
    sharer.session(&mut stage._studio.desk.wire, entry, 0);
    heard(&mut stage._studio, &mut stage.server);
    assert!(stage.server.blurs_real());
    let recorder = Recorder::new(&mut stage.server, &mut stage._studio);
    recorder.session(&mut stage._studio.desk.wire, 0);
    heard(&mut stage._studio, &mut stage.server);
    assert!(!stage.server.blurs_real());
}

#[test]
fn the_screens_stay_on_while_a_window_is_captured() {
    let (mut server, mut studio, _, sharer) = shared(40, 30, RED);
    let now = Instant::now();
    assert!(!server.idle_check(now, &[]));
    sharer.session(&mut studio.desk.wire, sharer.entries[0], 0);
    heard(&mut studio, &mut server);
    assert!(server.idle_check(now, &[]));
    let by = server.holding(&[]).now;
    let why: Vec<_> = by.iter().map(|who| who.why).collect();
    assert_eq!(why, [Why::CapturesAWindow]);
}

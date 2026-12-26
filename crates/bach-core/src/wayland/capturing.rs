use std::os::fd::AsFd;
use std::time::Duration;

use bach_model::{PlaceId, Point, Turn};
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use smithay::backend::allocator::{Format, Fourcc, Modifier};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Color32F, Frame};
use smithay::reexports::wayland_server::protocol::wl_output;
use smithay::utils::{Physical, Point as Point2, Rectangle, Size};

use super::blurring::{SET_REAL_BLUR, SET_WALLPAPER_BLUR, papered};
use super::cards::{WINDOW, offering};
use super::drawing::{BLUE, Drew, GREEN, Onscreen, RED, Studio, XRGB, YELLOW, on_software, screen};
use super::drawn::{Onto, Textures};
use super::lifecycle::{said_goodbye, server};
use super::managers::RENDER_FINISH;
use super::outputs::Lit;
use super::rounding::{HIGH, WIDE, channels, stage};
use super::toplevels::events;
use super::wire::{Wire, answered, desk, error, globals, word, words};
use super::*;
use crate::backend::capture::{by_the_card, by_the_cpu};
use crate::backend::gpu::{Drawing, Waited};
use crate::control::Why;

const SOURCES: &str = "ext_output_image_capture_source_manager_v1";
pub(super) const COPIES: &str = "ext_image_copy_capture_manager_v1";
const DMABUF: &str = "zwp_linux_dmabuf_v1";
pub(super) const HIDE_FROM_CAPTURE: u32 = 13;
pub(super) const BLACK: u32 = 0xff00_0000;
const TILED: u64 = 0x0100_0000_0000_0001;
pub(super) const PAINT_CURSORS: u32 = 1;

pub(super) const SIZE: u32 = 0;
pub(super) const SHM_FORMAT: u32 = 1;
const DEVICE: u32 = 2;
const CARD_FORMAT: u32 = 3;
pub(super) const DONE: u32 = 4;
pub(super) const STOPPED: u32 = 5;

pub(super) const TRANSFORM: u32 = 0;
pub(super) const DAMAGE: u32 = 1;
pub(super) const TIME: u32 = 2;
pub(super) const READY: u32 = 3;
pub(super) const FAILED: u32 = 4;

pub(super) const UNKNOWN: u32 = 0;
pub(super) const WRONG_BUFFER: u32 = 1;
pub(super) const OVER: u32 = 2;

pub(super) type Heard = Vec<(u32, u32, Vec<u8>)>;

pub(super) fn lit(place: u64, port: &str, x: i32) -> Lit {
    Lit {
        place,
        port: port.to_string(),
        called: format!("monitor {port}"),
        millimetres: (600, 340),
        width: WIDE,
        height: HIGH,
        refresh: 60_000,
        at: Point { x, y: 0 },
        size: bach_model::Size {
            width: WIDE as u32,
            height: HIGH as u32,
        },
        scale: 120,
        turn: Turn::Upright,
        flipped: false,
    }
}

pub(super) fn told(heard: &Heard, object: u32) -> Vec<u32> {
    let own = heard.iter().filter(|(from, _, _)| *from == object);
    own.map(|(_, opcode, _)| *opcode).collect()
}

pub(super) fn body(heard: &Heard, object: u32, opcode: u32) -> Vec<u32> {
    let mut own = heard.iter();
    let found = own.find(|(from, code, _)| *from == object && *code == opcode);
    let (_, _, body) = found.expect("an event");
    (0..body.len() / 4).map(|at| word(body, at * 4)).collect()
}

pub(super) struct Recorder {
    sources: u32,
    copies: u32,
    output: u32,
}

impl Recorder {
    pub(super) fn new(server: &mut Server, studio: &mut Studio) -> Recorder {
        Recorder {
            output: studio.desk.door(server, "wl_output", 4),
            sources: studio.desk.door(server, SOURCES, 1),
            copies: studio.desk.door(server, COPIES, 1),
        }
    }

    fn source(&self, wire: &mut Wire) -> u32 {
        let source = wire.id();
        wire.send(self.sources, 0, &words(&[source, self.output]));
        source
    }

    pub(super) fn session(&self, wire: &mut Wire, options: u32) -> u32 {
        let source = self.source(wire);
        let session = wire.id();
        wire.send(self.copies, 0, &words(&[session, source, options]));
        wire.send(source, 0, &[]);
        session
    }
}

pub(super) fn frame(wire: &mut Wire, session: u32) -> u32 {
    let frame = wire.id();
    wire.send(session, 0, &words(&[frame]));
    frame
}

fn captures(wire: &mut Wire, session: u32, buffer: u32) -> u32 {
    let frame = frame(wire, session);
    wire.send(frame, 1, &words(&[buffer]));
    let whole = [0, 0, WIDE as u32, HIGH as u32];
    wire.send(frame, 2, &words(&whole));
    wire.send(frame, 3, &[]);
    frame
}

pub(super) fn heard(studio: &mut Studio, server: &mut Server) -> Heard {
    events(&studio.desk.wire.read(server))
}

fn recording() -> (Server, Studio, Recorder) {
    let mut server = server();
    screen(&mut server);
    server.offers_capture();
    server.outputs(&[lit(1, "DP-1", 0)]);
    let mut studio = Studio::new(&mut server);
    let recorder = Recorder::new(&mut server, &mut studio);
    (server, studio, recorder)
}

fn whole() -> Size<i32, Physical> {
    Size::from((WIDE, HIGH))
}

fn ready<R>(
    renderer: &mut R,
    server: &mut Server,
    textures: &mut Textures<R::TextureId>,
    onto: Onto,
) -> Vec<Imported<R::TextureId>>
where
    R: super::edged::Edges,
    R::Error: std::fmt::Display,
    R::TextureId: Clone,
{
    let corner = Point { x: 0, y: 0 };
    server.keeps_the_closed(renderer, textures);
    let mut pictures = server.pictures(corner);
    pictures.extend(server.pointer(corner, 1.0));
    let (ready, failed) = imported(renderer, &pictures, textures, &onto);
    assert_eq!(failed, None);
    ready
}

fn painted<R>(
    frame: &mut R::Frame<'_, '_>,
    ready: &[Imported<R::TextureId>],
    onto: Onto,
    pointer: bool,
) -> Result<bool, String>
where
    R: Rounds,
    R::Error: std::fmt::Display,
    R::TextureId: Clone,
{
    let all = [Rectangle::from_size(whole())];
    frame
        .clear(Color32F::new(1.0, 1.0, 0.0, 1.0), &all)
        .map_err(|e| e.to_string())?;
    captured::<R>(frame, ready, onto, pointer)
}

fn drawn_by_the_cpu(server: &mut Server) -> usize {
    drawn_by_the_cpu_onto(server, Onto::upright(WIDE, HIGH))
}

fn drawn_by_the_cpu_onto(server: &mut Server, onto: Onto) -> usize {
    let mut cpu = PixmanRenderer::new().unwrap();
    let ready = ready(&mut cpu, server, &mut Textures::default(), onto);
    let wanted = server.captures_on(PlaceId(1), (WIDE, HIGH));
    let count = wanted.len();
    let mut canvas = None;
    for one in wanted {
        let (id, pointer) = (one.id, one.pointer);
        server.capture_begun(id);
        by_the_cpu(&mut cpu, &mut canvas, one, whole(), |frame| {
            painted::<PixmanRenderer>(frame, &ready, onto, pointer).map(drop)
        })
        .unwrap();
        server.captured(id, Duration::new((7 << 32) + 5, 6));
    }
    count
}

fn drawn_by_the_card(gpu: &mut Drawing, server: &mut Server) -> (usize, bool) {
    let upright = Onto::upright(WIDE, HIGH);
    let mut textures = Textures::default();
    let ready = ready(gpu.renderer(), server, &mut textures, upright);
    let wanted = server.captures_on(PlaceId(1), (WIDE, HIGH));
    let count = wanted.len();
    let mut read = false;
    let mut canvas = None;
    for one in wanted {
        let (id, pointer) = (one.id, one.pointer);
        let onto = (whole(), Duration::from_secs(1));
        let drawing = by_the_card(gpu.renderer(), &mut canvas, one, onto, |frame| {
            read |= painted::<GlesRenderer>(frame, &ready, upright, pointer)?;
            Ok(())
        })
        .unwrap();
        server.capture_begun(id);
        loop {
            match drawing.waited(Instant::now()) {
                Waited::Done => break,
                Waited::Still => std::thread::sleep(Duration::from_millis(1)),
                Waited::TooLong => panic!("the capture was not drawn in time"),
            }
        }
        drawing.ends(gpu.renderer()).unwrap();
        server.captured(id, Duration::from_secs(1));
    }
    (count, read)
}

pub(super) fn seen_by_the_card(studio: &mut Studio, server: &mut Server, session: u32) -> Onscreen {
    let buffer = studio.laid_out(WIDE as u32, HIGH as u32, WIDE as u32 * 4, XRGB, GREEN);
    let wire = &mut studio.desk.wire;
    let frame = captures(wire, session, buffer);
    heard(studio, server);
    let mut gpu = on_software();
    assert_eq!(gpu.plain(), None);
    assert_eq!(drawn_by_the_card(&mut gpu, server).0, 1);
    let heard = heard(studio, server);
    assert_eq!(told(&heard, frame), [TRANSFORM, DAMAGE, TIME, READY]);
    studio.desk.wire.send(frame, 0, &[]);
    studio.holds((WIDE, HIGH))
}

pub(super) fn color(seen: &Onscreen, x: i32, y: i32) -> [i32; 3] {
    channels(seen.at((x, y, 1, 1)))
}

#[test]
fn a_recorder_is_told_the_size_and_the_formats_of_a_screen_at_once() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(told(&heard, session), [SIZE, SHM_FORMAT, SHM_FORMAT, DONE]);
    assert_eq!(body(&heard, session, SIZE), [WIDE as u32, HIGH as u32]);
    assert!(server.is_captured());
    assert_eq!(server.captured_places(), [1].into());
    studio.desk.wire.send(session, 1, &[]);
    studio.settles(&mut server);
    assert!(!server.is_captured());
    assert!(server.captured_places().is_empty());
}

#[test]
fn a_captured_screen_is_in_the_buffer_with_its_size_turn_and_time() {
    let (mut server, mut studio, recorder) = recording();
    studio.shows(&mut server, 60, 40, BLUE);
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    assert!(told(&heard(&mut studio, &mut server), frame).is_empty());
    assert_eq!(drawn_by_the_cpu(&mut server), 1);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(told(&heard, frame), [TRANSFORM, DAMAGE, TIME, READY]);
    assert_eq!(body(&heard, frame, TRANSFORM), [0]);
    let all = [0, 0, WIDE as u32, HIGH as u32];
    assert_eq!(body(&heard, frame, DAMAGE), all);
    assert_eq!(body(&heard, frame, TIME), [7, 5, 6]);
    let seen = studio.holds((WIDE, HIGH));
    assert_eq!(color(&seen, 100, 50), channels(BLUE));
    assert_eq!(color(&seen, 5, 95), channels(YELLOW));
    assert_eq!(drawn_by_the_cpu(&mut server), 0);
}

#[test]
fn a_turned_screen_is_captured_as_the_monitor_gets_it_and_says_its_turn() {
    for (turn, flipped) in [
        (Turn::Right, false),
        (Turn::Left, false),
        (Turn::Right, true),
        (Turn::UpsideDown, true),
    ] {
        let (mut server, mut studio, recorder) = recording();
        let win = studio.window(&mut server);
        let corner = studio.child(win.surface, 0, 0, false);
        let red = studio.painted(8, 6, RED);
        studio.gives(corner, red);
        let blue = studio.painted(40, 20, BLUE);
        studio.gives(win.surface, blue);
        studio.settles(&mut server);
        let turned = Lit {
            turn,
            flipped,
            ..lit(1, "DP-1", 0)
        };
        server.outputs(std::slice::from_ref(&turned));
        let session = recorder.session(&mut studio.desk.wire, 0);
        let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
        let frame = captures(&mut studio.desk.wire, session, buffer);
        let told_first = heard(&mut studio, &mut server);
        assert_eq!(body(&told_first, session, SIZE), [WIDE as u32, HIGH as u32]);
        let spot = server.pictures(Point { x: 0, y: 0 })[0].at;
        let onto = Onto {
            turn,
            flipped,
            ..Onto::upright(WIDE, HIGH)
        };
        drawn_by_the_cpu_onto(&mut server, onto);
        let heard = heard(&mut studio, &mut server);
        let told = turned.transform();
        let wanted: wl_output::Transform = told.into();
        assert_eq!(body(&heard, frame, TRANSFORM), [wanted as u32]);
        assert_ne!(wanted as u32, 0);
        let seen = studio.holds((WIDE, HIGH));
        let desktop: Size<i32, Physical> = told.transform_size(whole());
        for (at, color_there) in [((1, 1), RED), ((12, 1), BLUE), ((1, 18), BLUE)] {
            let at = Point2::from((spot.x + at.0, spot.y + at.1));
            let part = Rectangle::new(at, (1, 1).into());
            let there = told.invert().transform_rect_in(part, &desktop).loc;
            assert_eq!(
                color(&seen, there.x, there.y),
                channels(color_there),
                "{turn:?} {flipped} {at:?}"
            );
        }
    }
}

#[test]
fn the_card_and_the_cpu_capture_the_same_picture() {
    let (mut server, mut studio, recorder) = recording();
    studio.shows(&mut server, 60, 40, RED);
    let session = recorder.session(&mut studio.desk.wire, 0);
    let seen = seen_by_the_card(&mut studio, &mut server, session);
    assert_eq!(color(&seen, 100, 50), channels(RED));
    assert_eq!(color(&seen, 5, 95), channels(YELLOW));
}

#[test]
fn the_pointer_is_captured_only_when_the_recorder_asks_for_it() {
    let (mut server, mut studio, recorder) = recording();
    let spot = server.pointer_spot();
    let (x, y) = (spot.x as i32, spot.y as i32);
    for (options, pointer) in [(0, false), (PAINT_CURSORS, true)] {
        let session = recorder.session(&mut studio.desk.wire, options);
        let seen = seen_by_the_card(&mut studio, &mut server, session);
        let around = (y..y + 24).flat_map(|y| (x..x + 24).map(move |x| (x, y)));
        let mut around = around.filter(|(x, y)| *x < WIDE && *y < HIGH);
        let plain = around.all(|(x, y)| color(&seen, x, y) == channels(YELLOW));
        assert_eq!(plain, !pointer);
    }
}

#[test]
fn a_window_hidden_from_capture_is_black_with_its_menus_and_its_parts() {
    let mut stage = stage(|studio, server| {
        server.offers_capture();
        server.outputs(&[lit(1, "DP-1", 0)]);
        let win = studio.window(server);
        let part = studio.child(win.surface, -10, -10, false);
        let red = studio.painted(20, 20, RED);
        studio.gives(part, red);
        let whole = studio.painted(60, 40, RED);
        studio.gives(win.surface, whole);
        studio.settles(server);
        let menu = studio.menu(server, win, 90, 20);
        let red = studio.painted(90, 20, RED);
        studio.gives(menu.surface, red);
        studio.shows(server, 200, 100, BLUE);
    });
    let hidden = stage.window;
    let recorder = Recorder::new(&mut stage.server, &mut stage._studio);
    let session = recorder.session(&mut stage._studio.desk.wire, 0);
    let node = stage.wm.node(hidden);
    let top = super::managers::PLACE_TOP;
    stage.wm.wire.send(node, top, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let red = |seen: &Onscreen| {
        let all = (0..HIGH).flat_map(|y| (0..WIDE).map(move |x| (x, y)));
        let all: Vec<_> = all.map(|(x, y)| color(seen, x, y)).collect();
        let count = |wanted: u32| all.iter().filter(|one| **one == channels(wanted)).count();
        (count(RED), count(BLACK))
    };
    let seen = seen_by_the_card(&mut stage._studio, &mut stage.server, session);
    let (shown, black) = red(&seen);
    assert!(shown > 60 * 40 + 200, "{shown}");
    assert_eq!(black, 0);
    stage.next_round();
    stage.wm.wire.send(hidden, HIDE_FROM_CAPTURE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    assert!(stage.server.shows_unseen());
    let seen = seen_by_the_card(&mut stage._studio, &mut stage.server, session);
    assert_eq!(red(&seen), (0, shown));
}

#[test]
fn a_blur_over_a_hidden_window_shows_nothing_of_it_while_a_screen_is_captured() {
    let (mut stage, _) = papered(|studio, server| {
        server.offers_capture();
        server.outputs(&[lit(1, "DP-1", 0)]);
        studio.shows(server, 60, 40, 0);
        studio.shows(server, 200, 100, GREEN);
    });
    let (glass, hidden) = (stage.window, stage.windows[1]);
    stage.wm.wire.send(glass, SET_WALLPAPER_BLUR, &words(&[4]));
    stage.wm.wire.send(glass, SET_REAL_BLUR, &words(&[1]));
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let recorder = Recorder::new(&mut stage.server, &mut stage._studio);
    let session = recorder.session(&mut stage._studio.desk.wire, 0);
    heard(&mut stage._studio, &mut stage.server);
    let seen = seen_by_the_card(&mut stage._studio, &mut stage.server, session);
    assert!(color(&seen, 80, 50)[1] > 200);
    stage.next_round();
    stage.wm.wire.send(hidden, HIDE_FROM_CAPTURE, &[]);
    stage.wm.finish(&mut stage.server, RENDER_FINISH);
    let seen = seen_by_the_card(&mut stage._studio, &mut stage.server, session);
    for y in 0..HIGH {
        for x in 0..WIDE {
            assert!(color(&seen, x, y)[1] < 10, "{x} {y}");
        }
    }
    assert!(color(&seen, 80, 50)[0] > 200);
}

#[test]
fn a_buffer_that_does_not_fit_the_screen_fails_the_capture() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let small = studio.painted(WIDE as u32 - 1, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, small);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(told(&heard, frame), [FAILED]);
    assert_eq!(body(&heard, frame, FAILED), [WRONG_BUFFER]);
    assert_eq!(drawn_by_the_cpu(&mut server), 0);
}

#[test]
fn a_new_mode_is_told_and_a_capture_that_waits_for_the_old_one_fails() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    assert!(server.captures_on(PlaceId(1), (100, 50)).is_empty());
    server.outputs(&[Lit {
        width: 100,
        height: 50,
        ..lit(1, "DP-1", 0)
    }]);
    assert!(server.captures_on(PlaceId(1), (100, 50)).is_empty());
    let heard = heard(&mut studio, &mut server);
    assert_eq!(told(&heard, session), [SIZE, SHM_FORMAT, SHM_FORMAT, DONE]);
    assert_eq!(body(&heard, session, SIZE), [100, 50]);
    assert_eq!(body(&heard, frame, FAILED), [WRONG_BUFFER]);
}

#[test]
fn a_capture_ends_with_its_monitor_and_never_goes_on_with_another_in_its_place() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let waits = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    server.outputs(&[lit(1, "DP-2", 0)]);
    let ended = heard(&mut studio, &mut server);
    assert_eq!(told(&ended, session), [STOPPED]);
    assert_eq!(body(&ended, waits, FAILED), [OVER]);
    assert!(server.captures_on(PlaceId(1), (WIDE, HIGH)).is_empty());
    assert!(!server.is_captured());
    server.outputs(&[lit(1, "DP-1", 0)]);
    assert!(told(&heard(&mut studio, &mut server), session).is_empty());
    studio.desk.wire.send(waits, 0, &[]);
    let late = captures(&mut studio.desk.wire, session, buffer);
    let heard_late = heard(&mut studio, &mut server);
    assert_eq!(body(&heard_late, late, FAILED), [OVER]);
    let next = recorder.session(&mut studio.desk.wire, 0);
    assert_eq!(told(&heard(&mut studio, &mut server), next), [STOPPED]);
}

#[test]
fn a_monitor_that_goes_while_its_capture_is_drawn_ends_it_once() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    let id = server.captures_on(PlaceId(1), (WIDE, HIGH))[0].id;
    server.capture_begun(id);
    assert!(server.captures_on(PlaceId(1), (WIDE, HIGH)).is_empty());
    server.outputs(&[]);
    server.captured(id, Duration::ZERO);
    server.capture_failed(id);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(told(&heard, frame), [FAILED]);
    assert_eq!(body(&heard, frame, FAILED), [OVER]);
}

#[test]
fn a_capture_whose_drawing_was_lost_is_drawn_again() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    let id = server.captures_on(PlaceId(1), (WIDE, HIGH))[0].id;
    server.capture_begun(id);
    server.captures_drawn_only(|one| one == id);
    assert!(server.captures_on(PlaceId(1), (WIDE, HIGH)).is_empty());
    server.captures_drawn_only(|_| false);
    assert_eq!(drawn_by_the_cpu(&mut server), 1);
    assert!(told(&heard(&mut studio, &mut server), frame).contains(&READY));
    server.capture_failed(id);
    assert!(told(&heard(&mut studio, &mut server), frame).is_empty());
}

#[test]
fn a_capture_that_failed_says_so_and_a_frame_that_went_is_forgotten() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    let id = server.captures_on(PlaceId(1), (WIDE, HIGH))[0].id;
    server.capture_begun(id);
    server.capture_failed(id);
    let failed = heard(&mut studio, &mut server);
    assert_eq!(body(&failed, frame, FAILED), [UNKNOWN]);
    studio.desk.wire.send(frame, 0, &[]);
    let gone = captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    studio.desk.wire.send(gone, 0, &[]);
    studio.desk.wire.send(session, 1, &[]);
    studio.settles(&mut server);
    assert!(server.captures_on(PlaceId(1), (WIDE, HIGH)).is_empty());
    assert!(!server.is_captured());
}

#[test]
fn a_session_that_goes_leaves_its_frame_to_be_captured() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    studio.desk.wire.send(session, 1, &[]);
    heard(&mut studio, &mut server);
    assert!(server.is_captured());
    assert_eq!(server.captured_places(), [1].into());
    assert_eq!(drawn_by_the_cpu(&mut server), 1);
    assert!(told(&heard(&mut studio, &mut server), frame).contains(&READY));
    assert!(!server.is_captured());
    assert!(server.captured_places().is_empty());
}

#[test]
fn what_the_card_drew_is_written_only_while_its_capture_still_waits_for_it() {
    let drawn = |ends: &dyn Fn(&mut Server, &mut Studio, u32, u32)| {
        let (mut server, mut studio, recorder) = recording();
        let session = recorder.session(&mut studio.desk.wire, 0);
        let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
        let frame = captures(&mut studio.desk.wire, session, buffer);
        heard(&mut studio, &mut server);
        let id = server.captures_on(PlaceId(1), (WIDE, HIGH))[0].id;
        assert!(!server.capture_lives(id));
        server.capture_begun(id);
        assert!(server.capture_lives(id));
        ends(&mut server, &mut studio, frame, buffer);
        heard(&mut studio, &mut server);
        server.capture_lives(id)
    };
    assert!(drawn(&|_, _, _, _| {}));
    assert!(!drawn(&|server, _, _, _| server.outputs(&[])));
    assert!(!drawn(&|_, studio, frame, _| studio.desk.wire.send(
        frame,
        0,
        &[]
    )));
    assert!(!drawn(&|_, studio, _, buffer| studio.desk.wire.send(
        buffer,
        0,
        &[]
    )));
}

#[test]
fn a_buffer_destroyed_before_the_screen_is_drawn_fails_the_capture() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    studio.desk.wire.send(buffer, 0, &[]);
    heard(&mut studio, &mut server);
    assert_eq!(drawn_by_the_cpu(&mut server), 0);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(body(&heard, frame, FAILED), [WRONG_BUFFER]);
}

#[test]
fn no_more_than_four_captures_are_drawn_with_one_frame_and_the_oldest_go_first() {
    let (mut server, mut studio, recorder) = recording();
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frames: Vec<u32> = (0..6)
        .map(|_| {
            let session = recorder.session(&mut studio.desk.wire, 0);
            captures(&mut studio.desk.wire, session, buffer)
        })
        .collect();
    heard(&mut studio, &mut server);
    let drawn = |server: &mut Server, studio: &mut Studio| {
        drawn_by_the_cpu(server);
        let heard = heard(studio, server);
        let ready = |frame: &&u32| told(&heard, **frame).contains(&READY);
        frames.iter().filter(ready).copied().collect::<Vec<_>>()
    };
    assert_eq!(drawn(&mut server, &mut studio), frames[..4]);
    assert_eq!(drawn(&mut server, &mut studio), frames[4..]);
}

#[test]
fn a_recorder_is_told_the_pictures_the_card_draws_and_reads_and_when_that_ends() {
    let (mut server, mut studio, recorder) = recording();
    let format = |code, modifier: u64| Format {
        code,
        modifier: Modifier::from(modifier),
    };
    let read = [
        format(Fourcc::Xrgb8888, TILED),
        format(Fourcc::Xrgb8888, 0),
        format(Fourcc::Argb8888, 0),
        format(Fourcc::Nv12, 0),
    ];
    let drawn = |one: &Format| *one != format(Fourcc::Argb8888, 0);
    server.captures_by_the_card(Some(ByTheCard::both(0x1234, drawn, &read)));
    let session = recorder.session(&mut studio.desk.wire, 0);
    let first = heard(&mut studio, &mut server);
    assert_eq!(
        told(&first, session),
        [SIZE, SHM_FORMAT, SHM_FORMAT, DEVICE, CARD_FORMAT, DONE]
    );
    assert_eq!(body(&first, session, DEVICE), [8, 0x1234, 0]);
    let xrgb = Fourcc::Xrgb8888 as u32;
    let halves = [TILED as u32, (TILED >> 32) as u32];
    assert_eq!(
        body(&first, session, CARD_FORMAT),
        [xrgb, 16, halves[0], halves[1], 0, 0]
    );
    server.captures_by_the_card(None);
    let after = heard(&mut studio, &mut server);
    assert_eq!(told(&after, session), [SIZE, SHM_FORMAT, SHM_FORMAT, DONE]);
}

#[test]
fn a_picture_of_the_card_is_taken_only_while_the_card_draws_its_format() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    server.offers_capture();
    server.outputs(&[lit(1, "DP-1", 0)]);
    let mut studio = Studio::new(&mut server);
    let door = studio.desk.door(&mut server, DMABUF, 5);
    let recorder = Recorder::new(&mut server, &mut studio);
    let session = recorder.session(&mut studio.desk.wire, 0);
    let screen = Drew {
        width: WIDE as u32,
        height: HIGH as u32,
        stride: WIDE as u32 * 4,
        ..WINDOW
    };
    let (_, buffer) = studio.drew(door, false, screen);
    let refused = captures(&mut studio.desk.wire, session, buffer);
    let first = heard(&mut studio, &mut server);
    assert_eq!(body(&first, refused, FAILED), [WRONG_BUFFER]);
    let linear = Format {
        code: Fourcc::Argb8888,
        modifier: Modifier::Linear,
    };
    server.captures_by_the_card(Some(ByTheCard::both(1, |_| true, &[linear])));
    studio.desk.wire.send(refused, 0, &[]);
    let taken = captures(&mut studio.desk.wire, session, buffer);
    assert!(told(&heard(&mut studio, &mut server), taken).is_empty());
    let wanted = server.captures_on(PlaceId(1), (WIDE, HIGH));
    assert!(matches!(wanted[0].room, Room::Card(_)));
}

fn broken(asks: impl FnOnce(&mut Studio, &Recorder)) -> Option<u32> {
    let (mut server, mut studio, recorder) = recording();
    asks(&mut studio, &recorder);
    let _ = super::wire::hears_all(&mut server);
    let _ = server.flush();
    let (said, _) = studio.desk.wire.ended();
    error(&said).map(|(code, _)| code)
}

#[test]
fn a_recorder_that_breaks_the_protocol_is_told_which_rule() {
    let no_such_option = broken(|studio, recorder| {
        recorder.session(&mut studio.desk.wire, 2);
    });
    assert_eq!(no_such_option, Some(1));
    let second_frame = broken(|studio, recorder| {
        let session = recorder.session(&mut studio.desk.wire, 0);
        frame(&mut studio.desk.wire, session);
        frame(&mut studio.desk.wire, session);
    });
    assert_eq!(second_frame, Some(1));
    let no_buffer = broken(|studio, recorder| {
        let session = recorder.session(&mut studio.desk.wire, 0);
        let frame = frame(&mut studio.desk.wire, session);
        studio.desk.wire.send(frame, 3, &[]);
    });
    assert_eq!(no_buffer, Some(1));
    let nowhere = broken(|studio, recorder| {
        let session = recorder.session(&mut studio.desk.wire, 0);
        let frame = frame(&mut studio.desk.wire, session);
        studio.desk.wire.send(frame, 2, &words(&[0, 0, 0, 5]));
    });
    assert_eq!(nowhere, Some(2));
    let twice = broken(|studio, recorder| {
        let session = recorder.session(&mut studio.desk.wire, 0);
        let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
        let frame = captures(&mut studio.desk.wire, session, buffer);
        studio.desk.wire.send(frame, 3, &[]);
    });
    assert_eq!(twice, Some(3));
}

#[test]
fn a_capture_of_the_pointer_alone_ends_at_once_and_can_be_asked_for_once() {
    let (mut server, mut studio, recorder) = recording();
    let seat = studio.desk.door(&mut server, "wl_seat", 7);
    let wire = &mut studio.desk.wire;
    let pointer = wire.id();
    wire.send(seat, 0, &words(&[pointer]));
    let source = recorder.source(wire);
    let cursor = wire.id();
    wire.send(recorder.copies, 1, &words(&[cursor, source, pointer]));
    let session = wire.id();
    wire.send(cursor, 1, &words(&[session]));
    assert_eq!(told(&heard(&mut studio, &mut server), session), [STOPPED]);
    assert!(!server.is_captured());
    let again = studio.desk.wire.id();
    studio.desk.wire.send(cursor, 1, &words(&[again]));
    super::wire::hears_all(&mut server);
    let _ = server.flush();
    let (said, _) = studio.desk.wire.ended();
    assert_eq!(error(&said).map(|(code, _)| code), Some(1));
}

#[test]
fn the_screens_stay_on_while_one_is_captured() {
    let (mut server, mut studio, recorder) = recording();
    let now = Instant::now();
    assert!(!server.idle_check(now, &[]));
    let session = recorder.session(&mut studio.desk.wire, 0);
    heard(&mut studio, &mut server);
    assert!(server.idle_check(now, &[]));
    let by = server.holding(&[]).now;
    let by: Vec<_> = by.iter().map(|who| (who.process, who.why)).collect();
    let ours = i32::try_from(std::process::id()).unwrap();
    assert_eq!(by, [(Some(ours), Why::CapturesAScreen)]);
    studio.desk.wire.send(session, 1, &[]);
    heard(&mut studio, &mut server);
    server.idle_check(now, &[]);
    assert!(!server.idle_check(now, &[]));
    assert!(server.holding(&[]).now.is_empty());
}

#[test]
fn a_recorder_that_leaves_takes_its_captures_with_it() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    captures(&mut studio.desk.wire, session, buffer);
    heard(&mut studio, &mut server);
    assert!(server.is_captured());
    drop(studio);
    let until = Instant::now() + Duration::from_secs(5);
    while server.clients() != 0 && Instant::now() < until {
        super::wire::hears_all(&mut server);
    }
    assert!(!server.is_captured());
    assert!(server.captures_on(PlaceId(1), (WIDE, HIGH)).is_empty());
    assert!(server.held.is_empty());
}

#[test]
fn a_recorder_may_hold_only_so_many_captures() {
    let (mut server, mut studio, recorder) = recording();
    for _ in 0..=super::held::DEVICES {
        recorder.session(&mut studio.desk.wire, 0);
    }
    super::wire::hears_all(&mut server);
    said_goodbye(&mut server, "it holds more than 32");
    let mut other = desk(&mut server);
    assert!(answered(&mut other.wire, &mut server));
}

#[test]
fn nobody_can_capture_until_the_screens_are_real() {
    let mut server = server();
    let mut wire = Wire::new(&mut server);
    let registry = wire.id();
    wire.send(1, 1, &words(&[registry]));
    let found = globals(&wire.read(&mut server), registry);
    let captures = |(_, name): &(u32, String)| name == SOURCES || name == COPIES;
    assert!(!found.iter().any(captures));
}

#[test]
fn a_capture_knows_that_it_reads_a_picture_an_app_drew_with_the_card() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    screen(&mut server);
    server.offers_capture();
    server.outputs(&[lit(1, "DP-1", 0)]);
    let mut studio = Studio::new(&mut server);
    let door = studio.desk.door(&mut server, "zwp_linux_dmabuf_v1", 5);
    let recorder = Recorder::new(&mut server, &mut studio);
    let session = recorder.session(&mut studio.desk.wire, 0);
    let win = studio.window(&mut server);
    for of_the_card in [true, false] {
        let shown = if of_the_card {
            studio.drew(door, false, WINDOW).1
        } else {
            studio.painted(64, 32, BLUE)
        };
        studio.gives(win.surface, shown);
        studio.settles(&mut server);
        let into = studio.painted(WIDE as u32, HIGH as u32, GREEN);
        let frame = captures(&mut studio.desk.wire, session, into);
        heard(&mut studio, &mut server);
        assert_eq!(drawn_by_the_card(&mut gpu, &mut server), (1, of_the_card));
        studio.desk.wire.send(frame, 0, &[]);
    }
}

#[test]
fn a_capture_that_starts_and_ends_between_two_looks_is_still_told() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let buffer = studio.painted(WIDE as u32, HIGH as u32, GREEN);
    let frame = captures(&mut studio.desk.wire, session, buffer);
    studio.desk.wire.send(session, 1, &[]);
    heard(&mut studio, &mut server);
    assert_eq!(drawn_by_the_cpu(&mut server), 1);
    studio.desk.wire.send(frame, 0, &[]);
    heard(&mut studio, &mut server);
    assert!(!server.is_captured());
    assert_eq!(server.takes_captured(), [1].into());
    assert!(server.takes_captured().is_empty());
}

#[test]
fn a_frame_keeps_no_memory_of_a_buffer_and_a_pool_that_the_recorder_destroyed() {
    let (mut server, mut studio, recorder) = recording();
    let session = recorder.session(&mut studio.desk.wire, 0);
    let frame = frame(&mut studio.desk.wire, session);
    let file = memfd_create("kept-by-a-frame", MemfdFlags::CLOEXEC).unwrap();
    let bytes = (WIDE * HIGH * 4) as u32;
    ftruncate(&file, u64::from(bytes)).unwrap();
    let is_mapped = || {
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        maps.contains("kept-by-a-frame")
    };
    let shm = studio.desk.door(&mut server, "wl_shm", 1);
    let wire = &mut studio.desk.wire;
    let (pool, buffer) = (wire.id(), wire.id());
    wire.send_file(shm, 0, &words(&[pool, bytes]), file.as_fd());
    let shape = [buffer, 0, WIDE as u32, HIGH as u32, WIDE as u32 * 4, XRGB];
    wire.send(pool, 0, &words(&shape));
    studio.desk.wire.send(frame, 1, &words(&[buffer]));
    heard(&mut studio, &mut server);
    assert!(is_mapped());
    studio.desk.wire.send(buffer, 0, &[]);
    studio.desk.wire.send(pool, 1, &[]);
    heard(&mut studio, &mut server);
    let until = Instant::now() + Duration::from_secs(10);
    while is_mapped() {
        assert!(Instant::now() < until, "the frame keeps the memory");
        std::thread::sleep(Duration::from_millis(5));
    }
    studio.desk.wire.send(frame, 3, &[]);
    let heard = heard(&mut studio, &mut server);
    assert_eq!(body(&heard, frame, FAILED), [WRONG_BUFFER]);
}

#[test]
fn a_recorder_is_told_more_layouts_than_one_message_holds() {
    let (mut server, mut studio, recorder) = recording();
    let read: Vec<Format> = (0..1_100)
        .map(|layout| Format {
            code: Fourcc::Xrgb8888,
            modifier: Modifier::from(TILED + layout),
        })
        .collect();
    server.captures_by_the_card(Some(ByTheCard::both(1, |_| true, &read)));
    let session = recorder.session(&mut studio.desk.wire, 0);
    let heard = heard(&mut studio, &mut server);
    let own = heard
        .iter()
        .filter(|(from, code, _)| *from == session && *code == CARD_FORMAT);
    let layouts: Vec<u8> = own
        .flat_map(|(_, _, body)| body.get(8..).unwrap().to_vec())
        .collect();
    let wanted: Vec<u8> = read
        .iter()
        .flat_map(|format| u64::from(format.modifier).to_ne_bytes())
        .collect();
    assert_eq!(layouts, wanted);
    assert_eq!(told(&heard, session).last(), Some(&DONE));
}

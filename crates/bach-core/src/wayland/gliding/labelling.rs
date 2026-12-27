use std::os::fd::AsFd;

use rustix::fs::{MemfdFlags, memfd_create};
use rustix::io::pwrite;
use smithay::backend::renderer::pixman::PixmanRenderer;

use super::super::asking::bar;
use super::super::capturing::{BLACK, HIDE_FROM_CAPTURE, Recorder, lit, seen_by_the_card};
use super::super::wire::{bind, globals, word};
use super::sliding::{Passes, SLIDE, passes};
use super::zooming::{
    BARE, CARDS, CLOSES, HOLD_OVERVIEW, LET_GO_OF_OVERVIEW, OPENS, SET_BACKDROP, told,
};
use super::*;

const GET_LABEL: u32 = 18;
const SET_OUTPUT: u32 = 3;
pub(in crate::wayland) const LABEL_WINDOW: u32 = 27;
const MARK_WINDOW: u32 = LABEL_WINDOW + 1;
const LIGHT_WINDOW: u32 = MARK_WINDOW + 1;
pub(in crate::wayland) const SET_CARD_LOOK: u32 = 8;
pub(in crate::wayland) const LABEL_CARD: u32 = 9;
const DESTROY: u32 = 0;
const INVALID_WORKSPACE: u32 = 8;
const INVALID_LABEL: u32 = 17;
const WHITE: u32 = 0xffff_ffff;
const BRASS: u32 = 0xffb0_9010;
const BLACKENED: u32 = 0xff00_0000;
const ROOM: u32 = 4096;

pub(in crate::wayland) struct Brush {
    registry: u32,
    found: Vec<(u32, String)>,
    compositor: u32,
    pool: u32,
}

impl Brush {
    pub(in crate::wayland) fn new(wm: &mut Wm, server: &mut Server) -> Brush {
        let wire = &mut wm.wire;
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let found = globals(&wire.read(server), registry);
        let mut brush = Brush {
            registry,
            found,
            compositor: 0,
            pool: 0,
        };
        brush.compositor = brush.door(wm, "wl_compositor");
        let shm = brush.door(wm, "wl_shm");
        let file = memfd_create("labels", MemfdFlags::CLOEXEC).unwrap();
        let whites: Vec<u8> = WHITE.to_le_bytes().repeat(ROOM as usize / 4);
        pwrite(&file, &whites, 0).unwrap();
        let wire = &mut wm.wire;
        brush.pool = wire.id();
        wire.send_file(shm, 0, &words(&[brush.pool, ROOM]), file.as_fd());
        brush
    }

    fn door(&self, wm: &mut Wm, wanted: &str) -> u32 {
        let mut found = self.found.iter();
        let (name, _) = found.find(|(_, interface)| interface == wanted).unwrap();
        let wire = &mut wm.wire;
        let door = wire.id();
        wire.send(self.registry, 0, &bind(*name, wanted, 1, door));
        door
    }

    fn surface(&self, wm: &mut Wm) -> u32 {
        let wire = &mut wm.wire;
        let surface = wire.id();
        wire.send(self.compositor, 0, &words(&[surface]));
        surface
    }

    fn paints(&self, wm: &mut Wm, surface: u32, wide: u32, high: u32) {
        let wire = &mut wm.wire;
        let buffer = wire.id();
        wire.send(self.pool, 0, &words(&[buffer, 0, wide, high, wide * 4, 0]));
        wire.send(surface, 1, &words(&[buffer, 0, 0]));
        wire.send(surface, 6, &[]);
    }

    pub(in crate::wayland) fn label(&self, wm: &mut Wm) -> [u32; 2] {
        let surface = self.surface(wm);
        self.paints(wm, surface, 8, 4);
        [wm.makes_label(surface), surface]
    }
}

impl Wm {
    fn makes_label(&mut self, surface: u32) -> u32 {
        let label = self.wire.id();
        let asked = words(&[label, surface]);
        self.wire.send(self.manager, GET_LABEL, &asked);
        label
    }
}

impl Passes {
    fn labels_card(&mut self, at: usize, [label, x, y]: [i32; 3]) {
        let space = self.spaces[at];
        let wire = &mut self.desk.wm.wire;
        wire.send(space, LABEL_CARD, &told([label, x, y]));
    }

    fn labels_window(&mut self, at: usize, [label, x, y]: [i32; 3]) {
        let window = self.windows[at];
        let wire = &mut self.desk.wm.wire;
        wire.send(window, LABEL_WINDOW, &told([label, x, y]));
    }

    fn marks(&mut self, at: usize, [x, y, wide, high]: [i32; 4], color: u32) {
        let window = self.windows[at];
        let asked = told([x, y, wide, high, color.cast_signed()]);
        self.desk.wm.wire.send(window, MARK_WINDOW, &asked);
    }

    fn lights(&mut self, at: usize, line: i32, [x, y, wide, high]: [i32; 4]) {
        let window = self.windows[at];
        let asked = told([line, x, y, wide, high, BRASS.cast_signed()]);
        self.desk.wm.wire.send(window, LIGHT_WINDOW, &asked);
    }

    fn looks(&mut self, at: usize, corners: u32, frame: u32, color: u32) {
        let space = self.spaces[at];
        let wire = &mut self.desk.wm.wire;
        wire.send(space, SET_CARD_LOOK, &words(&[corners, frame, color]));
    }
}

#[test]
fn labels_keep_their_own_size_beside_a_card_and_on_a_window() {
    let mut one = passes(SLIDE);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let ([number, _], [icon, painted]) =
        (brush.label(&mut one.desk.wm), brush.label(&mut one.desk.wm));
    let [number, icon] = [number, icon].map(u32::cast_signed);
    one.wishes(|one| {
        one.labels_card(0, [number, 3, -7]);
        one.labels_window(1, [icon, 2, -3]);
    });
    assert_eq!(holds(&one.after(0, 1), WHITE), None);
    one.opens_wide();
    let seen = one.after(0, 2);
    assert_eq!(holds(&seen, RED), Some((55, 30, 20, 10)));
    let whites = |x: i32, y: i32| seen.at((x, y, 1, 1)) == WHITE;
    for (x, y, wide, high) in [(53, 18, 8, 4), (177, 42, 8, 4)] {
        assert!(whites(x, y) && whites(x + wide - 1, y + high - 1), "{x}");
        for (x, y) in [(x - 1, y), (x, y - 1), (x + wide, y), (x, y + high)] {
            assert!(!whites(x, y), "{x} {y}");
        }
    }
    brush.paints(&mut one.desk.wm, painted, 2, 2);
    hears_all(&mut one.desk.server);
    let seen = one.after(0, 2);
    assert_eq!(seen.at((178, 43, 1, 1)), WHITE);
    assert_ne!(seen.at((180, 43, 1, 1)), WHITE);
    one.wishes(|one| {
        one.labels_card(0, [0; 3]);
        one.desk.wm.wire.send(icon.cast_unsigned(), DESTROY, &[]);
    });
    assert_eq!(holds(&one.after(0, 2), WHITE), None);
}

#[test]
fn the_labels_the_frame_and_the_corners_come_and_go_with_the_overview() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    wallpaper(&mut desk.studio, &mut desk.server, [GREEN, GREEN]);
    one.desk.passes(0);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let [number, _] = brush.label(&mut one.desk.wm).map(u32::cast_signed);
    one.wishes(|one| {
        one.labels_card(0, [number, 0, 60]);
        one.looks(0, 8, 2, BRASS);
        let wm = &mut one.desk.wm;
        wm.wire.send(wm.manager, SET_BACKDROP, &told([0, 100]));
        one.lays([[50, 25, 100], [50, 200, 100]]);
        one.asks(LET_GO_OF_OVERVIEW, OPENS);
    });
    one.after(0, 3);
    let seen = one.after(80, 3);
    let spots = (0..HIGH).flat_map(|y| (0..WIDE).map(move |x| (x, y)));
    let bright = spots.map(|(x, y)| channels(seen.at((x, y, 1, 1)))[2]).max();
    let bright = bright.unwrap();
    assert!((0x18..0xf0).contains(&bright), "{bright:x}");
    let seen = one.after(2000, 3);
    assert_eq!(holds(&seen, WHITE), Some((50, 85, 8, 4)));
    assert_eq!(holds(&seen, BRASS), Some((48, 23, 104, 54)));
    for (x, y) in [(48, 23), (50, 25), (149, 74)] {
        let seen = seen.at((x, y, 1, 1));
        assert!(seen != GREEN && seen != BRASS, "{x} {y}");
    }
    assert_eq!(seen.at((60, 60, 1, 1)), GREEN);
    one.wishes(|one| one.asks(LET_GO_OF_OVERVIEW, CLOSES));
    one.after(0, 3);
    let seen = one.after(2000, 3);
    assert_eq!(holds(&seen, WHITE), None);
    assert_eq!(holds(&seen, BRASS), None);
}

#[test]
fn the_frame_of_a_card_lies_over_the_windows_and_under_the_bars() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    wallpaper(&mut desk.studio, &mut desk.server, [BLACKENED; 2]);
    let surface = bar(&mut desk.studio, &mut desk.server);
    let picture = desk.studio.painted(WIDE as u32, 20, GREEN);
    desk.studio.gives(surface, picture);
    desk.studio.settles(&mut desk.server);
    one.desk.passes(0);
    one.wishes(|one| {
        one.looks(0, 0, 4, BRASS);
        one.lays([[52, 18, 100], [50, 200, 100]]);
        one.asks(LET_GO_OF_OVERVIEW, OPENS);
    });
    one.opens_a_round();
    one.shows_at(0, 85);
    one.desk.passes(0);
    let seen = one.after(2000, 4);
    assert_eq!(seen.at((60, 17, 1, 1)), GREEN);
    assert_eq!(seen.at((50, 30, 1, 1)), BRASS);
    assert_eq!(holds(&seen, RED), Some((57, 61, 20, 7)));
    assert_eq!(seen.at((60, 68, 1, 1)), BRASS);
    assert_eq!(seen.at((60, 71, 1, 1)), BRASS);
    assert_ne!(seen.at((60, 72, 1, 1)), BRASS);
}

#[test]
fn a_card_that_stays_square_has_a_square_frame() {
    let mut cpu = PixmanRenderer::new().unwrap();
    for papered in [false, true] {
        let mut one = passes(SLIDE);
        let desk = &mut one.desk;
        if papered {
            wallpaper(&mut desk.studio, &mut desk.server, [GREEN; 2]);
            desk.passes(0);
        }
        one.wishes(|one| one.looks(0, 16, 2, BRASS));
        one.opens_wide();
        let server = &mut one.desk.server;
        let onto = Onto::upright(WIDE, HIGH);
        let mut seen = vec![onto_drawing::<
            _,
            smithay::reexports::pixman::Image<'static, 'static>,
        >(
            &mut cpu, server, onto, if papered { 4 } else { 2 }
        )];
        if !papered {
            seen.push(one.after(0, 2));
        }
        for seen in seen {
            assert_eq!(holds(&seen, BRASS), Some((48, 23, 104, 54)));
            for (x, y) in [(48, 23), (151, 23), (49, 24), (48, 76), (151, 76)] {
                assert_eq!(seen.at((x, y, 1, 1)), BRASS, "{x} {y}");
            }
            let inside = channels(if papered { GREEN } else { BARE });
            assert!(close_to(seen.at((50, 25, 1, 1)), inside));
        }
    }
}

#[test]
fn a_label_on_a_window_that_is_hidden_from_capture_is_black_in_captures() {
    let mut one = passes(SLIDE);
    let desk = &mut one.desk;
    desk.server.offers_capture();
    desk.server.outputs(&[lit(1, "DP-1", 0)]);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let [icon, _] = brush.label(&mut one.desk.wm).map(u32::cast_signed);
    one.wishes(|one| {
        one.labels_window(0, [icon, 2, -5]);
        let hidden = one.windows[0];
        one.desk.wm.wire.send(hidden, HIDE_FROM_CAPTURE, &[]);
    });
    one.opens_wide();
    assert_eq!(holds(&one.after(0, 2), WHITE), Some((57, 35, 8, 4)));
    let Desk { server, studio, .. } = &mut one.desk;
    let recorder = Recorder::new(server, studio);
    let session = recorder.session(&mut studio.desk.wire, 0);
    let captured = seen_by_the_card(studio, server, session);
    assert_eq!(holds(&captured, WHITE), None);
    assert_eq!(holds(&captured, RED), None);
    assert_eq!(captured.at((58, 36, 1, 1)), BLACK);
}

#[test]
fn a_label_is_told_the_scale_of_the_screen_it_is_seen_on() {
    let mut one = passes(SLIDE);
    let mut screen = lit(1, "DP-1", 0);
    screen.scale = 180;
    one.desk.server.outputs(&[screen]);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let scales = brush.door(&mut one.desk.wm, "wp_fractional_scale_manager_v1");
    let [icon, surface] = brush.label(&mut one.desk.wm);
    let wire = &mut one.desk.wm.wire;
    let scale = wire.id();
    wire.send(scales, 1, &words(&[scale, surface]));
    let heard = wire.read(&mut one.desk.server);
    assert_eq!(scaled(&heard, scale), [180]);
    screen_grows(&mut one);
    one.opens_a_round();
    one.labels_window(1, [icon.cast_signed(), 0, 0]);
    let Desk { wm, server, .. } = &mut one.desk;
    wm.wire.send(wm.manager, RENDER_FINISH, &[]);
    let heard = wm.wire.read(server);
    assert_eq!(scaled(&heard, scale), [240]);
}

fn scaled(heard: &[u8], scale: u32) -> Vec<u32> {
    let told = heard.windows(12);
    told.filter(|at| word(at, 0) == scale && word(at, 4) == 12 << 16)
        .map(|at| word(at, 8))
        .collect()
}

#[test]
fn a_label_on_two_screens_is_told_the_larger_scale_once() {
    for larger in [0, 1] {
        let mut one = passes(SLIDE);
        let mut both = [lit(1, "DP-1", 0), lit(2, "DP-2", WIDE)];
        both[larger].scale = 240;
        let desk = &mut one.desk;
        desk.server.screens(&both.clone().map(|lit| lit.spot()));
        desk.server.outputs(&both);
        let mut heard = Vec::new();
        for done in [MANAGE_FINISH, RENDER_FINISH, MANAGE_FINISH, RENDER_FINISH] {
            heard.extend(desk.wm.finish(&mut desk.server, done));
        }
        let right = desk.wm.made(&heard, OUTPUT)[0];
        let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
        let scales = brush.door(&mut one.desk.wm, "wp_fractional_scale_manager_v1");
        let [icon, surface] = brush.label(&mut one.desk.wm);
        let wire = &mut one.desk.wm.wire;
        let scale = wire.id();
        wire.send(scales, 1, &words(&[scale, surface]));
        let first = scaled(&wire.read(&mut one.desk.server), scale);
        one.opens_a_round();
        let space = one.spaces[1];
        let wire = &mut one.desk.wm.wire;
        wire.send(space, SET_OUTPUT, &words(&[right]));
        for at in 0..2 {
            one.labels_window(at, [icon.cast_signed(), 0, 0]);
        }
        let Desk { wm, server, .. } = &mut one.desk;
        wm.wire.send(wm.manager, RENDER_FINISH, &[]);
        let heard = wm.wire.read(server);
        let told = [first, scaled(&heard, scale)].concat();
        let wanted: &[u32] = [&[240][..], &[120, 240]][larger];
        assert_eq!(told, wanted);
        one.opens_a_round();
        let Desk { wm, server, .. } = &mut one.desk;
        wm.wire.send(wm.manager, RENDER_FINISH, &[]);
        let heard = wm.wire.read(server);
        assert!(scaled(&heard, scale).is_empty(), "{larger}");
    }
}

#[test]
fn a_label_inside_a_card_lies_over_its_background() {
    for papered in [false, true] {
        let mut one = passes(SLIDE);
        let desk = &mut one.desk;
        if papered {
            wallpaper(&mut desk.studio, &mut desk.server, [GREEN, GREEN]);
            one.desk.passes(0);
        }
        let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
        let [number, _] = brush.label(&mut one.desk.wm).map(u32::cast_signed);
        one.wishes(|one| one.labels_card(0, [number, 60, 30]));
        one.opens_wide();
        let seen = one.after(0, if papered { 4 } else { 2 });
        assert_eq!(holds(&seen, WHITE), Some((110, 55, 8, 4)));
    }
}

#[test]
fn a_label_fades_with_the_hand_also_when_the_processor_draws() {
    let mut one = passes(SLIDE);
    one.desk.server.moves(false);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let [icon, _] = brush.label(&mut one.desk.wm).map(u32::cast_signed);
    let mut cpu = PixmanRenderer::new().unwrap();
    let onto = Onto::upright(WIDE, HIGH);
    let mut greenest = |by: i32, drawn: usize| {
        one.wishes(|one| {
            one.lays(CARDS);
            one.labels_window(0, [icon, 2, 1]);
            one.asks(HOLD_OVERVIEW, [by]);
        });
        let server = &mut one.desk.server;
        server.moves(false);
        let seen = onto_drawing::<_, smithay::reexports::pixman::Image<'static, 'static>>(
            &mut cpu, server, onto, drawn,
        );
        let spots = (0..HIGH).flat_map(|y| (0..WIDE).map(move |x| (x, y)));
        let green = spots.map(|(x, y)| channels(seen.at((x, y, 1, 1)))[1]);
        green.max().unwrap()
    };
    assert!(greenest(0, 1) < 0x20);
    assert!((0x70..0xa0).contains(&greenest(500, 1)));
    assert_eq!(greenest(1000, 2), 0xff);
}

fn screen_grows(one: &mut Passes) {
    let mut screen = lit(1, "DP-1", 0);
    screen.scale = 240;
    one.desk.server.outputs(&[screen]);
    one.desk.wm.heard(&mut one.desk.server);
}

#[test]
fn a_label_or_a_look_of_a_card_out_of_its_bounds_ends_the_window_manager() {
    for (corners, frame) in [(65, 0), (0, 33)] {
        let mut one = passes(SLIDE);
        let ended = one.end_of(|one| one.looks(0, corners, frame, 0));
        assert_eq!(ended, Some(INVALID_WORKSPACE));
    }
    passes(SLIDE).wishes(|one| one.looks(0, 64, 32, u32::MAX));
    let mut one = passes(SLIDE);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let [label, surface] = brush.label(&mut one.desk.wm);
    one.desk.wm.wire.send(label, DESTROY, &[]);
    one.desk.wm.makes_label(surface);
    hears_all(&mut one.desk.server);
    assert!(error(&one.desk.wm.wire.take()).is_none());
    let ended = one.end_of(|one| {
        one.desk.wm.makes_label(surface);
    });
    assert_eq!(ended, Some(INVALID_LABEL));
    let mut one = passes(SLIDE);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let makes = |one: &mut Passes| {
        let surface = brush.surface(&mut one.desk.wm);
        one.desk.wm.makes_label(surface);
        surface
    };
    let first = makes(&mut one);
    for _ in 1..256 {
        makes(&mut one);
        hears_all(&mut one.desk.server);
    }
    one.desk.wm.wire.send(first, DESTROY, &[]);
    hears_all(&mut one.desk.server);
    assert!(error(&one.desk.wm.wire.take()).is_none());
    let ended = one.end_of(|one| {
        makes(one);
    });
    assert_eq!(ended, Some(INVALID_LABEL));
}

#[test]
fn nothing_of_the_labels_is_left_when_the_window_manager_goes() {
    let mut one = passes(SLIDE);
    let brush = Brush::new(&mut one.desk.wm, &mut one.desk.server);
    let [icon, _] = brush.label(&mut one.desk.wm).map(u32::cast_signed);
    one.wishes(|one| {
        one.labels_window(0, [icon, 2, -5]);
        one.looks(0, 0, 4, BRASS);
    });
    one.opens_wide();
    assert_eq!(one.desk.server.labels_on().len(), 1);
    let Desk { wm, server, .. } = &mut one.desk;
    wm.wire.socket.shutdown(std::net::Shutdown::Both).unwrap();
    hears_all(server);
    assert!(server.labels_on().is_empty());
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, WHITE), None);
    assert_eq!(holds(&seen, BRASS), None);
}

#[test]
fn a_mark_is_seen_right_behind_its_window_and_only_in_the_overview() {
    let mut one = passes(SLIDE);
    one.wishes(|one| one.marks(1, [100, 40, 60, 40], BRASS));
    assert_eq!(holds(&one.after(0, 1), BRASS), None);
    one.opens_wide();
    let mut cpu = PixmanRenderer::new().unwrap();
    let onto = Onto::upright(WIDE, HIGH);
    let server = &mut one.desk.server;
    let plain = onto_drawing::<_, smithay::reexports::pixman::Image<'static, 'static>>(
        &mut cpu, server, onto, 2,
    );
    for seen in [plain, one.after(0, 2)] {
        assert_eq!(holds(&seen, BLUE), Some((175, 35, 15, 10)));
        for (x, y) in [(173, 40), (180, 32), (180, 47)] {
            assert_eq!(seen.at((x, y, 1, 1)), BRASS, "{x} {y}");
        }
        for (x, y) in [(171, 40), (193, 40), (180, 31), (180, 48)] {
            let seen = seen.at((x, y, 1, 1));
            assert!(close_to(seen, channels(BARE)), "{x} {y}");
        }
    }
    one.wishes(|one| one.marks(1, [20, 20, 40, 40], BRASS));
    let seen = one.after(0, 2);
    assert_eq!(seen.at((160, 28, 1, 1)), BRASS);
    assert!(close_to(seen.at((160, 25, 1, 1)), channels(BARE)));
    let [half, bare] = [BRASS, BARE].map(channels);
    let half = std::array::from_fn(|at| (half[at] + bare[at]) / 2);
    assert!(close_to(seen.at((160, 35, 1, 1)), half));
    assert_ne!(seen.at((152, 27, 1, 1)), BRASS);
    one.wishes(|one| one.marks(1, [20, 20, 0, 40], BRASS));
    assert_eq!(holds(&one.after(0, 2), BRASS), None);
    one.wishes(|one| {
        one.marks(1, [20, 20, 40, 40], BRASS);
        one.asks(LET_GO_OF_OVERVIEW, CLOSES);
    });
    one.after(0, 2);
    assert_eq!(holds(&one.after(2000, 1), BRASS), None);
}

#[test]
fn a_light_is_seen_over_its_window_in_the_picture_of_its_round_and_not_in_the_overview() {
    let mut one = passes(SLIDE);
    one.wishes(|one| {
        one.lights(0, 0, [5, 15, 3, 20]);
        one.lights(1, 0, [60, 5, 3, 5]);
        one.lights(0, 2, [90, 5, 3, 5]);
    });
    let mut cpu = PixmanRenderer::new().unwrap();
    let onto = Onto::upright(WIDE, HIGH);
    let server = &mut one.desk.server;
    let plain = onto_drawing::<_, smithay::reexports::pixman::Image<'static, 'static>>(
        &mut cpu, server, onto, 1,
    );
    for seen in [plain, one.after(0, 1)] {
        assert_eq!(holds(&seen, BRASS), Some((5, 15, 3, 20)));
    }
    one.wishes(|one| one.lights(0, 0, [12, 12, 3, 5]));
    assert_eq!(holds(&one.after(0, 1), BRASS), Some((12, 12, 3, 5)));
    one.wishes(|one| one.lights(0, 1, [12, 12, 20, 3]));
    let seen = one.after(0, 1);
    assert_eq!(holds(&seen, BRASS), Some((12, 12, 20, 5)));
    assert_ne!(seen.at((20, 16, 1, 1)), BRASS);
    one.wishes(|one| one.lights(0, 0, [12, 12, 0, 5]));
    assert_eq!(holds(&one.after(0, 1), BRASS), Some((12, 12, 20, 3)));
    one.opens_wide();
    assert_eq!(holds(&one.after(0, 2), BRASS), None);
}

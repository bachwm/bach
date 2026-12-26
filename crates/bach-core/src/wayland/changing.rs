use std::collections::BTreeSet;

use bach_model::Point;
use smithay::backend::renderer::gles::GlesTexture;

use super::drawing::{
    ARGB, BLUE, GREEN, RED, Seen, Studio, Win, XRGB, YELLOW, by_the_cpu, by_the_gpu, on_software,
    screen,
};
use super::drawn::Textures;
use super::lifecycle::server;
use super::paneled::numbers;
use super::wire::words;
use super::*;
use crate::backend::gpu::{self, Drawing};
use crate::smooth::Loaded;

const ATTACH: u32 = 1;
const DAMAGE: u32 = 2;
const COMMIT: u32 = 6;
const TURN: u32 = 7;
const SCALE: u32 = 8;
const DAMAGE_BUFFER: u32 = 9;
const SET_SOURCE: u32 = 1;
const SET_DESTINATION: u32 = 2;
const SET_SYNC: u32 = 4;
const SET_DESYNC: u32 = 5;

const LEFT: u32 = 80;
const TOP: u32 = 40;
const ALL: u64 = 40 * 20 * 4;

struct Room {
    server: Server,
    studio: Studio,
    gpu: Drawing,
    kept: Textures<GlesTexture>,
    win: Win,
}

impl Room {
    fn new() -> Room {
        Room::with(|_, _| ())
    }

    fn with(before: impl FnOnce(&mut Studio, u32)) -> Room {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        before(&mut studio, win.surface);
        let red = studio.painted(40, 20, RED);
        studio.gives(win.surface, red);
        studio.settles(&mut server);
        let mut room = Room {
            server,
            studio,
            gpu: on_software(),
            kept: Textures::default(),
            win,
        };
        room.draws();
        room.kept.takes_loaded();
        room
    }

    fn sends(&mut self, request: u32, body: &[u32]) {
        let surface = self.win.surface;
        self.studio.desk.wire.send(surface, request, &words(body));
    }

    fn gives(&mut self, picture: u32, damage: &[(u32, [u32; 4])]) {
        self.sends(ATTACH, &[picture, 0, 0]);
        self.changes(damage);
    }

    fn changes(&mut self, damage: &[(u32, [u32; 4])]) {
        for (request, area) in damage {
            self.sends(*request, area);
        }
        self.sends(COMMIT, &[]);
        self.studio.settles(&mut self.server);
    }

    fn draws(&mut self) -> Seen {
        by_the_gpu(&mut self.gpu, &mut self.server, &mut self.kept)
    }

    fn view(&mut self, surface: u32) -> u32 {
        let door = self.studio.desk.door(&mut self.server, "wp_viewporter", 1);
        let view = self.studio.desk.wire.id();
        let asks = words(&[view, surface]);
        self.studio.desk.wire.send(door, 1, &asks);
        view
    }

    fn shows_as(&mut self, view: u32, (wide, high): (u32, u32)) {
        let size = words(&[wide, high]);
        self.studio.desk.wire.send(view, SET_DESTINATION, &size);
    }

    fn loads(&mut self) -> (u64, u64) {
        let Loaded { pictures, bytes } = self.kept.takes_loaded();
        (pictures, bytes)
    }

    fn textures(&self) -> BTreeSet<u32> {
        let all: Vec<GlesTexture> = self.kept.all().into_iter().cloned().collect();
        numbers(&all)
    }
}

fn colours(seen: &Seen, color: u32) -> Option<[u32; 4]> {
    let all = (0..100).flat_map(|y| (0..200).map(move |x| (x, y)));
    let mut found = all.filter(|(x, y)| seen.at(*x, *y) == color).peekable();
    let (x, y) = *found.peek()?;
    let mut area = [x, y, x, y];
    let mut count = 0;
    for (x, y) in found {
        count += 1;
        area = [
            area[0].min(x),
            area[1].min(y),
            area[2].max(x),
            area[3].max(y),
        ];
    }
    let [left, top, right, bottom] = area;
    let (wide, high) = (right - left + 1, bottom - top + 1);
    assert_eq!(count, wide * high, "not a rectangle");
    Some([left.wrapping_sub(LEFT), top.wrapping_sub(TOP), wide, high])
}

#[test]
fn only_the_part_that_an_app_names_is_loaded_into_the_texture_that_is_there() {
    let mut room = Room::new();
    let before = room.textures();
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE_BUFFER, [10, 5, 8, 4])]);
    let seen = room.draws();
    assert_eq!(colours(&seen, GREEN), Some([10, 5, 8, 4]));
    assert_eq!(seen.at(LEFT, TOP), RED);
    assert_eq!(seen.at(LEFT + 39, TOP + 19), RED);
    assert_eq!(room.loads(), (1, 8 * 4 * 4));
    assert_eq!(room.textures(), before);
    room.draws();
    assert_eq!(room.loads(), (0, 0));
}

#[test]
fn a_part_that_hangs_over_the_edge_of_the_picture_is_cut_there() {
    let mut room = Room::new();
    let green = room.studio.painted(40, 20, GREEN);
    let far = i32::MAX.cast_unsigned();
    let before = (-10i32).cast_unsigned();
    room.gives(green, &[(DAMAGE_BUFFER, [30, before, far, 15])]);
    assert_eq!(colours(&room.draws(), GREEN), Some([30, 0, 10, 5]));
    assert_eq!(room.loads(), (1, 10 * 5 * 4));
}

#[test]
fn an_app_that_names_no_part_or_only_ones_outside_or_all_has_its_picture_loaded_whole() {
    let far = i32::MAX.cast_unsigned();
    let left = (-1i32).cast_unsigned();
    let mut many = [(DAMAGE_BUFFER, [0, left, 1, 1]); 17];
    for (y, (_, area)) in (0..16).zip(&mut many) {
        *area = [left, y, 1, 1];
    }
    let all: [&[(u32, [u32; 4])]; 6] = [
        &many,
        &[],
        &[(DAMAGE_BUFFER, [40, 0, 5, 5])],
        &[(DAMAGE_BUFFER, [0, 0, far, far])],
        &[(DAMAGE, [0, 0, far, far])],
        &[
            (DAMAGE_BUFFER, [0, 0, 25, 20]),
            (DAMAGE_BUFFER, [15, 0, 25, 20]),
        ],
    ];
    for damage in all {
        let mut room = Room::new();
        let before = room.textures();
        let green = room.studio.painted(40, 20, GREEN);
        room.gives(green, damage);
        assert_eq!(colours(&room.draws(), GREEN), Some([0, 0, 40, 20]));
        assert_eq!(room.loads(), (1, ALL), "{damage:?}");
        assert!(room.textures().is_disjoint(&before), "{damage:?}");
    }
}

#[test]
fn a_picture_of_another_size_or_kind_is_loaded_whole() {
    let mut room = Room::new();
    let small = room.studio.painted(20, 10, GREEN);
    room.gives(small, &[(DAMAGE_BUFFER, [0, 0, 5, 5])]);
    room.draws();
    assert_eq!(room.loads(), (1, 20 * 10 * 4));
    let back = room.studio.painted(40, 20, BLUE);
    room.gives(back, &[(DAMAGE_BUFFER, [0, 0, 5, 5])]);
    room.draws();
    assert_eq!(room.loads(), (1, ALL));
    let plain = room.studio.laid_out(40, 20, 160, XRGB, 0x00ff_00ff);
    room.gives(plain, &[(DAMAGE_BUFFER, [0, 0, 5, 5])]);
    assert_eq!(
        colours(&room.draws(), 0xffff_00ff),
        Some([0, 0, 40, 20]),
        "a picture without transparency"
    );
    assert_eq!(room.loads(), (1, ALL));
    let unseen = room.studio.painted(20, 10, GREEN);
    room.gives(unseen, &[(DAMAGE_BUFFER, [0, 0, 5, 5])]);
    let again = room.studio.laid_out(40, 20, 160, XRGB, 0x0000_ffff);
    room.gives(again, &[(DAMAGE_BUFFER, [0, 0, 5, 5])]);
    room.draws();
    assert_eq!(room.loads(), (1, ALL));
}

#[test]
fn rows_with_room_between_them_are_loaded_from_their_own_places() {
    let mut room = Room::new();
    let wide = room.studio.laid_out(40, 20, 200, 0, GREEN);
    room.studio.stains_last([45, 0, 5, 20], 50, 20, YELLOW);
    room.studio.stains_last([12, 6, 1, 1], 50, 20, BLUE);
    room.gives(wide, &[(DAMAGE_BUFFER, [10, 5, 8, 4])]);
    let seen = room.draws();
    assert_eq!(room.loads(), (1, 8 * 4 * 4));
    assert_eq!(colours(&seen, BLUE), Some([12, 6, 1, 1]));
    assert_eq!(colours(&seen, YELLOW), None);
    assert_eq!(seen.at(LEFT + 10, TOP + 5), GREEN);
    assert_eq!(seen.at(LEFT + 17, TOP + 8), GREEN);
}

#[test]
fn a_part_named_on_the_surface_counts_in_pixels_of_the_picture() {
    let mut room = Room::with(|studio, surface| {
        studio.desk.wire.send(surface, SCALE, &words(&[2]));
    });
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE, [5, 2, 4, 3])]);
    room.draws();
    assert_eq!(room.loads(), (1, 8 * 6 * 4));
    let blue = room.studio.painted(40, 20, BLUE);
    room.sends(DAMAGE, &[5, 2, 4, 3]);
    room.sends(SCALE, &[1]);
    room.gives(blue, &[]);
    assert_eq!(colours(&room.draws(), BLUE), Some([10 + 5, 5 + 2, 4, 3]));
    assert_eq!(room.loads(), (1, 4 * 3 * 4));
}

#[test]
fn a_part_named_on_a_turned_or_cropped_surface_means_the_whole_picture() {
    let mut room = Room::with(|studio, surface| {
        studio.desk.wire.send(surface, TURN, &words(&[1]));
    });
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE, [0, 0, 4, 4])]);
    room.draws();
    assert_eq!(room.loads(), (1, ALL));
    let blue = room.studio.painted(40, 20, BLUE);
    room.gives(blue, &[(DAMAGE_BUFFER, [0, 0, 4, 4])]);
    room.draws();
    assert_eq!(room.loads(), (1, 4 * 4 * 4));
    let mut room = Room::new();
    let view = room.view(room.win.surface);
    let crop = [0, 0, 40 << 8, 10 << 8];
    room.studio.desk.wire.send(view, SET_SOURCE, &words(&crop));
    room.shows_as(view, (40, 20));
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE, [0, 0, 4, 4])]);
    room.draws();
    assert_eq!(room.loads(), (1, ALL));
}

#[test]
fn a_part_named_on_a_stretched_surface_counts_with_one_unit_around_it() {
    let mut room = Room::new();
    let view = room.view(room.win.surface);
    room.shows_as(view, (80, 40));
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE, [20, 10, 8, 8])]);
    let seen = room.draws();
    assert_eq!(room.loads(), (1, 6 * 6 * 4));
    assert_eq!(seen.at(LEFT + 24, TOP + 14), GREEN);
    assert_eq!(seen.at(LEFT + 40, TOP + 14), RED);
    room.shows_as(view, (20, 10));
    let blue = room.studio.painted(40, 20, BLUE);
    room.gives(blue, &[(DAMAGE, [5, 5, 1, 1])]);
    room.draws();
    assert_eq!(room.loads(), (1, 6 * 6 * 4));
}

#[test]
fn what_changed_in_pictures_that_were_never_drawn_is_loaded_with_the_next_one() {
    let mut room = Room::new();
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE_BUFFER, [0, 0, 10, 20])]);
    room.gives(green, &[(DAMAGE_BUFFER, [20, 0, 5, 20])]);
    let seen = room.draws();
    assert_eq!(room.loads(), (1, 15 * 20 * 4));
    assert_eq!(seen.at(LEFT + 9, TOP), GREEN);
    assert_eq!(seen.at(LEFT + 10, TOP), RED);
    assert_eq!(seen.at(LEFT + 19, TOP), RED);
    assert_eq!(seen.at(LEFT + 24, TOP + 19), GREEN);
    assert_eq!(seen.at(LEFT + 25, TOP), RED);
}

#[test]
fn a_part_named_without_a_picture_counts_for_the_next_picture() {
    let mut room = Room::new();
    room.changes(&[(DAMAGE_BUFFER, [0, 0, 10, 20])]);
    room.draws();
    assert_eq!(room.loads(), (0, 0));
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE_BUFFER, [10, 0, 5, 20])]);
    assert_eq!(colours(&room.draws(), GREEN), Some([0, 0, 15, 20]));
    assert_eq!(room.loads(), (1, 15 * 20 * 4));
}

#[test]
fn a_part_that_waits_for_its_window_brings_what_all_its_waiting_pictures_changed() {
    let mut room = Room::new();
    let top = room.win.surface;
    let below = room.studio.child(top, 5, 5, false);
    let red = room.studio.painted(16, 8, RED);
    room.studio.gives(below, red);
    room.sends(COMMIT, &[]);
    room.studio.settles(&mut room.server);
    room.draws();
    assert_eq!(room.loads(), (1, 16 * 8 * 4));
    let green = room.studio.painted(16, 8, GREEN);
    let send = |room: &mut Room, request, body: &[u32]| {
        room.studio.desk.wire.send(below, request, &words(body));
    };
    for part in [[0, 0, 2, 8], [6, 0, 2, 8]] {
        send(&mut room, DAMAGE, &part);
        room.studio.gives(below, green);
    }
    send(&mut room, SCALE, &[2]);
    send(&mut room, DAMAGE, &[5, 0, 1, 4]);
    room.studio.settles(&mut room.server);
    room.draws();
    assert_eq!(room.loads(), (0, 0));
    room.sends(COMMIT, &[]);
    room.studio.settles(&mut room.server);
    let seen = room.draws();
    assert_eq!(room.loads(), (1, 4 * 8 * 4));
    assert_eq!(seen.at(LEFT + 5, TOP + 5), GREEN);
    assert_eq!(seen.at(LEFT + 7, TOP + 5), RED);
    assert_eq!(seen.at(LEFT + 12, TOP + 12), GREEN);
    room.studio.gives(below, green);
    room.sends(COMMIT, &[]);
    room.studio.settles(&mut room.server);
    let seen = room.draws();
    assert_eq!(room.loads(), (1, 2 * 8 * 4));
    assert_eq!(seen.at(LEFT + 5 + 5, TOP + 5), GREEN);
    assert_eq!(seen.at(LEFT + 5 + 6, TOP + 5), RED);
}

#[test]
fn a_part_named_after_the_last_waiting_picture_counts_for_the_one_after_it() {
    for release in [COMMIT, SET_DESYNC] {
        let mut room = Room::new();
        let top = room.win.surface;
        let below = room.studio.child(top, 5, 5, false);
        let red = room.studio.painted(16, 8, RED);
        room.studio.gives(below, red);
        room.sends(COMMIT, &[]);
        room.studio.settles(&mut room.server);
        room.draws();
        room.loads();
        let send = |room: &mut Room, request, body: &[u32]| {
            room.studio.desk.wire.send(below, request, &words(body));
        };
        let releases = |room: &mut Room| {
            if release == SET_DESYNC {
                room.studio.desk.wire.send(below + 1, SET_DESYNC, &[]);
                room.studio.desk.wire.send(below + 1, SET_SYNC, &[]);
            } else {
                room.sends(COMMIT, &[]);
            }
            room.studio.settles(&mut room.server);
        };
        let green = room.studio.painted(16, 8, GREEN);
        send(&mut room, DAMAGE_BUFFER, &[0, 0, 1, 8]);
        room.studio.gives(below, green);
        send(&mut room, DAMAGE_BUFFER, &[1, 0, 1, 8]);
        send(&mut room, COMMIT, &[]);
        releases(&mut room);
        let seen = room.draws();
        assert_eq!(room.loads(), (1, 8 * 4), "{release}");
        assert_eq!(colours(&seen, GREEN), Some([5, 5, 1, 8]));
        send(&mut room, DAMAGE_BUFFER, &[2, 0, 1, 8]);
        room.studio.gives(below, green);
        releases(&mut room);
        let seen = room.draws();
        assert_eq!(room.loads(), (1, 2 * 8 * 4), "{release}");
        assert_eq!(colours(&seen, GREEN), Some([5, 5, 3, 8]));
    }
}

#[test]
fn a_picture_that_is_new_everywhere_counts_also_when_a_newer_one_took_its_place_unseen() {
    let far: &[u32; 4] = &[16, 0, 4, 4];
    let near: &[u32; 4] = &[0, 0, 2, 2];
    for release in [None, Some(COMMIT), Some(SET_DESYNC)] {
        for (size, format, damage) in [
            (Some((16, 8)), ARGB, None),
            (Some((16, 8)), ARGB, Some(far)),
            (Some((16, 8)), XRGB, Some(near)),
            (Some((8, 16)), ARGB, Some(near)),
            (None, ARGB, None),
        ] {
            let mut room = Room::new();
            let top = room.win.surface;
            let below = room.studio.child(top, 5, 5, false);
            let send = |room: &mut Room, request, body: &[u32]| {
                room.studio.desk.wire.send(below, request, &words(body));
            };
            let red = room.studio.painted(16, 8, RED);
            room.studio.gives(below, red);
            room.sends(COMMIT, &[]);
            room.studio.settles(&mut room.server);
            room.draws();
            room.loads();
            let between = size.map_or(0, |(wide, high)| {
                room.studio.laid_out(wide, high, wide * 4, format, GREEN)
            });
            if let Some(area) = damage {
                send(&mut room, DAMAGE_BUFFER, area);
            }
            room.studio.gives(below, between);
            if release.is_none() {
                room.sends(COMMIT, &[]);
            }
            let last = room.studio.painted(16, 8, GREEN);
            room.studio.stains_last([3, 2, 1, 1], 16, 8, BLUE);
            send(&mut room, DAMAGE_BUFFER, &[3, 2, 1, 1]);
            room.studio.gives(below, last);
            if release == Some(SET_DESYNC) {
                room.studio.desk.wire.send(below + 1, SET_DESYNC, &[]);
            } else {
                room.sends(COMMIT, &[]);
            }
            room.studio.settles(&mut room.server);
            let seen = room.draws();
            let case = format!("{release:?} {size:?} {format} {damage:?}");
            assert_eq!(room.loads(), (1, 16 * 8 * 4), "{case}");
            assert_eq!(colours(&seen, BLUE), Some([8, 7, 1, 1]), "{case}");
            assert_eq!(seen.at(LEFT + 5, TOP + 5), GREEN, "{case}");
            assert_eq!(seen.at(LEFT + 20, TOP + 12), GREEN, "{case}");
        }
    }
}

#[test]
fn a_part_that_the_graphics_card_refuses_has_the_picture_loaded_whole() {
    let mut room = Room::new();
    let before = room.textures();
    for texture in room.kept.all() {
        gpu::loses_its_room(room.gpu.renderer(), texture);
    }
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE_BUFFER, [10, 5, 8, 4])]);
    assert_eq!(colours(&room.draws(), GREEN), Some([0, 0, 40, 20]));
    assert_eq!(room.loads(), (1, ALL));
    assert!(room.textures().is_disjoint(&before));
}

#[test]
fn after_more_unseen_pictures_than_bach_remembers_the_next_is_loaded_whole() {
    for (unseen, whole) in [(7, false), (8, true), (30, true)] {
        let mut room = Room::new();
        let green = room.studio.painted(40, 20, GREEN);
        for _ in 0..unseen {
            room.gives(green, &[(DAMAGE_BUFFER, [0, 0, 1, 1])]);
        }
        room.draws();
        let bytes = if whole { ALL } else { 4 };
        assert_eq!(room.loads(), (1, bytes), "{unseen} unseen pictures");
    }
}

#[test]
fn the_cpu_reads_the_picture_where_it_lies_whatever_the_app_names() {
    let mut room = Room::new();
    let green = room.studio.painted(40, 20, GREEN);
    room.gives(green, &[(DAMAGE_BUFFER, [10, 5, 8, 4])]);
    assert_eq!(
        colours(&by_the_cpu(&mut room.server), GREEN),
        Some([0, 0, 40, 20])
    );
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % u64::from(sides)) as u32
    }

    fn part(&mut self, (wide, high): (u32, u32)) -> [u32; 4] {
        let (x, y) = (self.roll(wide), self.roll(high));
        [x, y, 1 + self.roll(wide - x), 1 + self.roll(high - y)]
    }
}

struct Painter {
    surface: u32,
    size: (u32, u32),
    shown: (u32, u32),
    holds: Vec<u32>,
    pictures: Vec<(u32, u32)>,
    next: usize,
    waiting: usize,
}

impl Painter {
    fn new(studio: &mut Studio, surface: u32, size: (u32, u32)) -> Painter {
        let pictures = (0..6).map(|_| studio.placed(size.0, size.1)).collect();
        Painter {
            surface,
            size,
            shown: size,
            holds: vec![RED; (size.0 * size.1) as usize],
            pictures,
            next: 0,
            waiting: 0,
        }
    }

    fn paints(&mut self, studio: &mut Studio, dice: &mut Dice) {
        if dice.roll(10) == 0 {
            self.holds.fill(0xff00_0000 | dice.roll(1 << 24));
            if dice.roll(2) == 0 {
                let (wide, high) = self.size;
                let outside = words(&[wide, high, 1, 1]);
                studio.desk.wire.send(self.surface, DAMAGE_BUFFER, &outside);
            }
        } else {
            for _ in 0..dice.roll(4) {
                self.stains(studio, dice);
                if dice.roll(4) == 0 {
                    studio.desk.wire.send(self.surface, COMMIT, &[]);
                }
            }
        }
        let (picture, offset) = self.pictures[self.next];
        self.next = (self.next + 1) % self.pictures.len();
        self.waiting += 1;
        let wire = &mut studio.desk.wire;
        wire.send(self.surface, ATTACH, &words(&[picture, 0, 0]));
        wire.send(self.surface, COMMIT, &[]);
        studio.writes(offset, &self.holds);
        if dice.roll(4) == 0 {
            self.stains(studio, dice);
            studio.desk.wire.send(self.surface, COMMIT, &[]);
        }
    }

    fn stains(&mut self, studio: &mut Studio, dice: &mut Dice) {
        let area = dice.part(self.size);
        let color = 0xff00_0000 | dice.roll(1 << 24);
        let [x, y, across, down] = area;
        for row in y..y + down {
            for at in x..x + across {
                self.holds[(row * self.size.0 + at) as usize] = color;
            }
        }
        let wire = &mut studio.desk.wire;
        if dice.roll(2) == 0 {
            wire.send(self.surface, DAMAGE_BUFFER, &words(&area));
            return;
        }
        let ((wide, high), (across_all, down_all)) = (self.size, self.shown);
        let (left, top) = (x * across_all / wide, y * down_all / high);
        let right = ((x + across) * across_all).div_ceil(wide);
        let bottom = ((y + down) * down_all).div_ceil(high);
        let named = [left, top, right - left, bottom - top];
        wire.send(self.surface, DAMAGE, &words(&named));
    }
}

#[test]
fn a_picture_loaded_in_parts_looks_like_one_loaded_whole() {
    let shown = [(40, 20), (27, 14), (73, 31), (40, 20)];
    for (seed, shown) in (0x5eed_0bac_4001u64..).zip(shown) {
        let mut dice = Dice(seed);
        let mut room = Room::new();
        let top = room.win.surface;
        let below = room.studio.child(top, 5, 5, false);
        let mut window = Painter::new(&mut room.studio, top, (40, 20));
        if seed & 1 == 0 || shown != window.size {
            let view = room.view(top);
            room.shows_as(view, shown);
            window.shown = shown;
        }
        let mut part = Painter::new(&mut room.studio, below, (16, 8));
        let (mut parts, mut whole) = (0, 0);
        for step in 0..150 {
            for _ in 0..dice.roll(4) {
                if dice.roll(2) == 0 {
                    window.paints(&mut room.studio, &mut dice);
                    part.waiting = 0;
                } else if part.waiting < 4 {
                    part.paints(&mut room.studio, &mut dice);
                }
                if dice.roll(8) == 0 {
                    let wire = &mut room.studio.desk.wire;
                    wire.send(below + 1, SET_DESYNC, &[]);
                    wire.send(below + 1, SET_SYNC, &[]);
                    part.waiting = 0;
                }
            }
            room.studio.settles(&mut room.server);
            let seen = room.draws();
            let mut fresh = Textures::default();
            let same = by_the_gpu(&mut room.gpu, &mut room.server, &mut fresh);
            assert!(seen == same, "seed {seed:#x}, step {step}");
            parts += room.loads().1;
            whole += fresh.takes_loaded().bytes;
        }
        assert!(parts < whole / 2, "{parts} of {whole} bytes loaded");
        assert_eq!(room.server.pictures(Point { x: 0, y: 0 }).len(), 2);
    }
}

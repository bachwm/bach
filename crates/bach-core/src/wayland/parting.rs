use std::collections::{BTreeSet, HashSet};

use bach_model::{Point, Turn};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, ExportMem, Frame, Offscreen, Renderer};
use smithay::reexports::pixman::Image;
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use super::blurring::{SET_REAL_BLUR, SET_WALLPAPER_BLUR, papered};
use super::drawing::{ARGB, BLUE, GREEN, RED, Studio, YELLOW, on_software, screen};
use super::drawn::Textures;
use super::edged::Edges;
use super::gliding::labelling::{Brush, LABEL_CARD, LABEL_WINDOW, SET_CARD_LOOK};
use super::lifecycle::server;
use super::managers::{HIDE, MANAGE_DIRTY, MANAGE_FINISH, PLACE_TOP, RENDER_FINISH, SET_POSITION};
use super::rounding::{HIGH, Stage, WIDE};
use super::sharp::{part, sized, view};
use super::wire::words;
use super::*;
use crate::backend::{Ground, Shown, composed};

const ATTACH: u32 = 1;
const COMMIT: u32 = 6;
const TURNS: u32 = 7;
const SCALES: u32 = 8;
const DAMAGE_BUFFER: u32 = 9;
const MOVES_CHILD: u32 = 1;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const SET_SHADOW: u32 = 19;
const SET_OPACITY: u32 = 21;
const GET_WORKSPACE: u32 = 5;
const SET_BACKDROP: u32 = 17;
const SET_WORKSPACE: u32 = 15;
const SET_OUTPUT: u32 = 3;
const SET_STATE: u32 = 4;
const SET_CARD: u32 = 6;
const LET_GO_OF_OVERVIEW: u32 = 7;
const CORNER: Point = Point { x: 0, y: 0 };
const NEAR: u8 = 3;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % u64::from(sides)).unwrap()
    }

    fn color(&mut self) -> u32 {
        let all = [RED, GREEN, BLUE, YELLOW, 0x8000_8000, 0];
        all[self.roll(all.len() as u32) as usize]
    }
}

struct Slot<B> {
    image: B,
    holds: Option<Gist>,
    drawn: usize,
}

struct Screen<'a, R: Renderer, B> {
    renderer: &'a mut R,
    slots: Vec<Slot<B>>,
    order: Dice,
    ages: BTreeSet<usize>,
    kept: Textures<R::TextureId>,
    others: Textures<R::TextureId>,
    whole: B,
    onto: Onto,
    parts: usize,
    wholes: usize,
    pixels: u64,
    lacking: usize,
}

impl<'a, R, B> Screen<'a, R, B>
where
    R: Edges + Rounds + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    fn new(renderer: &'a mut R, onto: Onto) -> Screen<'a, R, B> {
        let room = Size::<i32, Buffer>::from((onto.width, onto.height));
        let mut image = || renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
        let slots = (0..3).map(|_| Slot {
            image: image(),
            holds: None,
            drawn: 0,
        });
        let slots = slots.collect();
        let whole = image();
        Screen {
            renderer,
            slots,
            order: Dice(0x5eed_0411_0000_0b0f),
            ages: BTreeSet::new(),
            kept: Textures::default(),
            others: Textures::default(),
            whole,
            onto,
            parts: 0,
            wholes: 0,
            pixels: 0,
            lacking: 0,
        }
    }

    fn draws(&mut self, server: &mut Server, what: &str) {
        let mut pictures = server.pictures(CORNER);
        pictures.extend(server.pointer(CORNER, self.onto.scale));
        let gist = Gist::of(&pictures, &self.onto);
        let before = self.parts + self.wholes;
        let at = if before < self.slots.len() {
            before
        } else {
            self.order.roll(self.slots.len() as u32) as usize
        };
        let slot = &mut self.slots[at];
        let held = slot.holds.take();
        self.ages.extend(held.as_ref().map(|_| before - slot.drawn));
        slot.drawn = before;
        let only = held.and_then(|held| gist.changed_since(&held, &self.onto));
        let onto = Onto { only, ..self.onto };
        let (renderer, kept) = (&mut *self.renderer, &mut self.kept);
        let part = on_a(renderer, &mut slot.image, &pictures, kept, onto);
        slot.holds = part.complete.then_some(gist);
        match part.only {
            Some(only) => {
                self.parts += 1;
                self.pixels += (only.size.w * only.size.h) as u64;
            }
            None => self.wholes += 1,
        }
        let (image, others) = (&mut self.whole, &mut self.others);
        let whole = on_a(renderer, image, &pictures, others, self.onto);
        assert_eq!(part.told, whole.told, "{what}: {only:?}");
        assert_eq!(part.left_out, whole.left_out, "{what}");
        self.lacking += usize::from(part.left_out.is_some());
        assert!(part.complete == whole.complete || part.only.is_none());
        let (part, whole) = (part.seen, whole.seen);
        let wide = self.onto.width as usize;
        let differs = |(one, other): (&u8, &u8)| one.abs_diff(*other) > NEAR;
        if let Some(at) = part.iter().zip(&whole).position(differs) {
            let (x, y) = (at / 4 % wide, at / 4 / wide);
            let seen = |all: &[u8]| all[at / 4 * 4..at / 4 * 4 + 4].to_vec();
            panic!(
                "{what}: {x},{y} is {:?} and not {:?} with only {only:?} drawn",
                seen(&part),
                seen(&whole)
            );
        }
    }
}

struct Painted {
    seen: Vec<u8>,
    told: (usize, HashSet<ObjectId>),
    only: Option<Rectangle<i32, Physical>>,
    complete: bool,
    left_out: Option<String>,
}

fn on_a<R, B>(
    renderer: &mut R,
    image: &mut B,
    pictures: &[Picture],
    kept: &mut Textures<R::TextureId>,
    onto: Onto,
) -> Painted
where
    R: Edges + Rounds + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let size = Size::<i32, Physical>::from((onto.width, onto.height));
    let room = Size::<i32, Buffer>::from((onto.width, onto.height));
    let readied = imported_beside(renderer, pictures, &Elsewhere::default(), kept, &onto);
    let Readied { ready, only, .. } = readied;
    let onto = Onto { only, ..onto };
    let mut target = renderer.bind(image).unwrap();
    let shown = Shown {
        ground: Ground::Black,
        ..Shown::default()
    };
    let mut frame = renderer
        .render(&mut target, size, Transform::Normal)
        .unwrap();
    let placed = Some((ready.as_slice(), onto));
    let (told, _) = composed::<R>(&mut frame, (1, shown, size), placed).unwrap();
    assert_eq!(told.refused, None);
    let _ = frame.finish().unwrap();
    let all = Rectangle::from_size(room);
    let mapping = renderer
        .copy_framebuffer(&target, all, Fourcc::Abgr8888)
        .unwrap();
    let seen = renderer.map_texture(&mapping).unwrap().to_vec();
    Painted {
        seen,
        told: (told.pictures, told.shown.into_iter().collect()),
        only,
        complete: readied.complete,
        left_out: readied.left_out,
    }
}

struct Face {
    surface: u32,
    wide: u32,
    high: u32,
    pixels: Vec<u32>,
    buffers: Vec<(u32, u32)>,
    next: usize,
}

impl Face {
    fn new(studio: &mut Studio, surface: u32, (wide, high): (u32, u32), color: u32) -> Face {
        let buffers = (0..3).map(|_| studio.placed(wide, high)).collect();
        let mut face = Face {
            surface,
            wide,
            high,
            pixels: vec![color; (wide * high) as usize],
            buffers,
            next: 0,
        };
        face.gives(studio, [0, 0, wide, high]);
        face
    }

    fn gives(&mut self, studio: &mut Studio, damage: [u32; 4]) {
        let (buffer, offset) = self.buffers[self.next];
        self.next = (self.next + 1) % self.buffers.len();
        studio.writes(offset, &self.pixels);
        let wire = &mut studio.desk.wire;
        wire.send(self.surface, ATTACH, &words(&[buffer, 0, 0]));
        wire.send(self.surface, DAMAGE_BUFFER, &words(&damage));
        wire.send(self.surface, COMMIT, &[]);
    }

    fn changes(&mut self, studio: &mut Studio, dice: &mut Dice) {
        let (x, y) = (dice.roll(self.wide), dice.roll(self.high));
        let wide = 1 + dice.roll((self.wide - x).min(12));
        let high = 1 + dice.roll((self.high - y).min(8));
        let color = dice.color();
        for row in y..y + high {
            for column in x..x + wide {
                self.pixels[(row * self.wide + column) as usize] = color;
            }
        }
        self.gives(studio, [x, y, wide, high]);
    }
}

struct Apps {
    faces: Vec<Face>,
    children: Vec<(u32, u32)>,
    parents: Vec<u32>,
}

impl Apps {
    fn open(studio: &mut Studio, server: &mut Server, how_many: u32, color: u32) -> Apps {
        let mut apps = Apps {
            faces: Vec::new(),
            children: Vec::new(),
            parents: Vec::new(),
        };
        for at in 0..how_many {
            let win = studio.window(server);
            let child = studio.surface();
            studio.joins((child, win.surface), 30, 10, false);
            apps.children.push((child + 1, win.surface));
            apps.parents.push(win.surface);
            let own = Face::new(studio, child, (24, 16), YELLOW);
            let size = (60 + 20 * at, 40 + 10 * at);
            let face = Face::new(studio, win.surface, size, color);
            apps.faces.extend([own, face]);
            studio.settles(server);
        }
        apps
    }

    fn does_something(
        &mut self,
        (studio, server): (&mut Studio, &mut Server),
        dice: &mut Dice,
    ) -> String {
        let at = dice.roll(self.faces.len() as u32) as usize;
        let said = match dice.roll(12) {
            0 => {
                let (x, y) = (dice.roll(200), dice.roll(100));
                server.pointer_to(f64::from(x), f64::from(y));
                format!("the pointer goes to {x},{y}")
            }
            1 => {
                let (role, parent) = self.children[dice.roll(self.children.len() as u32) as usize];
                let (x, y) = (dice.roll(40), dice.roll(30));
                let wire = &mut studio.desk.wire;
                wire.send(role, MOVES_CHILD, &words(&[x, y]));
                wire.send(parent, COMMIT, &[]);
                format!("a child goes to {x},{y}")
            }
            2 => {
                let face = &mut self.faces[at];
                let turn = dice.roll(8);
                let wire = &mut studio.desk.wire;
                wire.send(face.surface, TURNS, &words(&[turn]));
                face.gives(studio, [0, 0, 1, 1]);
                format!("surface {} is turned by {turn}", self.faces[at].surface)
            }
            3 => {
                let face = &mut self.faces[at];
                let scale = 1 + dice.roll(2);
                let wire = &mut studio.desk.wire;
                wire.send(face.surface, SCALES, &words(&[scale]));
                face.gives(studio, [0, 0, 1, 1]);
                format!("surface {} is scaled by {scale}", self.faces[at].surface)
            }
            _ => {
                self.faces[at].changes(studio, dice);
                format!("surface {} changes", self.faces[at].surface)
            }
        };
        for parent in &self.parents {
            studio.desk.wire.send(*parent, COMMIT, &[]);
        }
        studio.settles(server);
        said
    }
}

fn turned(turn: Turn, flipped: bool, scale: f64) -> Onto {
    let side = |length: i32| (f64::from(length) * scale).round() as i32;
    let (wide, high) = (side(WIDE), side(HIGH));
    let (width, height) = match turn {
        Turn::Upright | Turn::UpsideDown => (wide, high),
        Turn::Right | Turn::Left => (high, wide),
    };
    Onto {
        turn,
        flipped,
        scale,
        ..Onto::upright(width, height)
    }
}

fn a_part_is_as_good_as_all<R, B>(renderer: &mut R, seed: u64)
where
    R: Edges + Rounds + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let ontos = [
        turned(Turn::Upright, false, 1.0),
        turned(Turn::Upright, false, 1.5),
        turned(Turn::Right, false, 1.0),
        turned(Turn::Left, true, 1.25),
        turned(Turn::UpsideDown, true, 2.0),
    ];
    for (at, onto) in (0..).zip(ontos) {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let mut dice = Dice(seed + at);
        let mut apps = Apps::open(&mut studio, &mut server, 2, RED);
        let mut screen = Screen::<R, B>::new(renderer, onto);
        for step in 0..120 {
            let said = apps.does_something((&mut studio, &mut server), &mut dice);

            screen.draws(&mut server, &format!("{onto:?}, step {step}, {said}"));
        }
        let whole = u64::from((onto.width * onto.height).unsigned_abs());
        assert_eq!((screen.wholes, screen.lacking), (3, 0));
        assert!((1..=3).all(|age| screen.ages.contains(&age)));
        assert!(screen.pixels < whole * screen.parts as u64 / 3);
    }
}

#[test]
fn a_screen_the_cpu_draws_in_parts_looks_as_one_it_draws_whole() {
    let renderer = &mut PixmanRenderer::new().unwrap();
    a_part_is_as_good_as_all::<_, Image<'static, 'static>>(renderer, 0x5eed_0411_0000_0001);
}

#[test]
fn a_screen_the_card_draws_in_parts_looks_as_one_it_draws_whole() {
    let mut gpu = on_software();
    a_part_is_as_good_as_all::<_, GlesTexture>(gpu.renderer(), 0x5eed_0411_0000_0002);
}

struct Looks {
    stage: Stage,
    nodes: Vec<u32>,
}

impl Looks {
    fn of(windows: u32) -> (Looks, Apps, [u32; 2]) {
        let mut apps = None;
        let (mut stage, faces) = papered(|studio, server| {
            apps = Some(Apps::open(studio, server, windows, 0x8080_0000));
        });
        let mut nodes = vec![stage.node.unwrap()];
        let others = stage.windows[1..].iter();
        nodes.extend(others.map(|window| stage.wm.node(*window)));
        (Looks { stage, nodes }, apps.unwrap(), faces)
    }

    fn shows_an_overview(&mut self) {
        let stage = &mut self.stage;
        let (manager, output) = (stage.wm.manager, stage.output);
        let brush = Brush::new(&mut stage.wm, &mut stage.server);
        let [label, _] = brush.label(&mut stage.wm);
        let wire = &mut stage.wm.wire;
        wire.send(manager, SET_BACKDROP, &words(&[3, 40]));
        let cards = [(10, 20, 100), (100, 60, 80)];
        for (at, (x, y, wide)) in cards.into_iter().enumerate() {
            let space = wire.id();
            wire.send(manager, GET_WORKSPACE, &words(&[space]));
            wire.send(space, SET_OUTPUT, &words(&[output]));
            wire.send(space, SET_STATE, &words(&[u32::from(at == 0)]));
            wire.send(space, SET_CARD, &words(&[x, y, wide]));
            wire.send(stage.windows[at], SET_WORKSPACE, &words(&[space]));
            wire.send(space, SET_CARD_LOOK, &words(&[8, 2, 0xa0b0_9010]));
            wire.send(space, LABEL_CARD, &words(&[label, 3, 5]));
            wire.send(stage.windows[at], LABEL_WINDOW, &words(&[label, 2, 1]));
        }
        wire.send(stage.windows[1], HIDE, &[]);
        self.asks(&[(output, LET_GO_OF_OVERVIEW, &[1, 0, 200, 0])]);
        let place = self.stage.server.windows().lit()[0].place;
        assert!(self.stage.server.motions.is_zoomed(place));
    }

    fn dresses(&mut self, dice: &mut Dice) -> String {
        let at = dice.roll(self.nodes.len() as u32) as usize;
        let (window, node) = (self.stage.windows[at], self.nodes[at]);
        let (request, asked) = match dice.roll(8) {
            0 => (SET_CORNERS, vec![dice.roll(2) * 10]),
            1 => {
                let share = 60 + dice.roll(5) * 10;
                (SET_OPACITY, vec![share, share])
            }
            2 => (SET_WALLPAPER_BLUR, vec![dice.roll(4) * 2]),
            3 => (SET_REAL_BLUR, vec![u32::from(dice.roll(3) > 0)]),
            4 => (SET_BORDER, vec![dice.roll(4), GREEN, YELLOW]),
            5 => (SET_SHADOW, vec![dice.roll(2) * 6, 0x8000_00ff, 2, 3]),
            6 => (PLACE_TOP, vec![]),
            _ => (SET_POSITION, vec![dice.roll(120), dice.roll(50)]),
        };
        let whose = if request == SET_POSITION || request == PLACE_TOP {
            node
        } else {
            window
        };
        self.asks(&[(whose, request, &asked)]);
        format!("window {at} hears {request} {asked:?}")
    }

    fn asks(&mut self, all: &[(u32, u32, &[u32])]) {
        let stage = &mut self.stage;
        for (whose, request, asked) in all {
            stage.wm.wire.send(*whose, *request, &words(asked));
        }
        stage.wm.wire.send(stage.wm.manager, RENDER_FINISH, &[]);
        let heard = stage.wm.finish(&mut stage.server, MANAGE_DIRTY);
        assert!(!heard.iter().any(|(from, code, _)| (*from, *code) == (1, 0)));
        stage.wm.finish(&mut stage.server, MANAGE_FINISH);
    }
}

type Kept = Textures<GlesTexture>;

fn every_look_in_parts(
    gpu: &mut GlesRenderer,
    seed: u64,
    onto: Onto,
    (windows, room): (u32, impl Fn() -> Kept),
    zoomed: bool,
) -> (usize, usize) {
    let (mut looks, mut apps, [behind, half]) = Looks::of(windows);
    if zoomed {
        looks.shows_an_overview();
    }
    let mut wallpaper = Face::new(&mut looks.stage._studio, half, (100, 100), BLUE);
    let mut dice = Dice(seed);
    let mut screen = Screen::<_, GlesTexture>::new(gpu, onto);
    (screen.kept, screen.others) = (room(), room());
    for step in 0..120 {
        let does = dice.roll(20);
        let said = if does < 4 {
            looks.dresses(&mut dice)
        } else {
            let Stage {
                server, _studio, ..
            } = &mut looks.stage;
            if does == 4 {
                wallpaper.changes(_studio, &mut dice);
                _studio.desk.wire.send(behind, COMMIT, &[]);
            }
            apps.does_something((_studio, server), &mut dice)
        };
        let what = format!("{onto:?}, step {step}, {said}");
        screen.draws(&mut looks.stage.server, &what);
    }
    assert_eq!(screen.lacking, 0);
    (screen.parts, screen.wholes)
}

#[test]
fn windows_with_every_look_are_drawn_in_parts_as_they_are_drawn_whole() {
    let mut gpu = on_software();
    assert_eq!(gpu.plain(), None);
    let ontos = [
        Onto::upright(WIDE, HIGH),
        turned(Turn::Right, false, 1.5),
        turned(Turn::Left, true, 1.0),
    ];
    for (seed, onto) in (0x5eed_0411_0000_0003..).zip(ontos.into_iter().cycle().take(6)) {
        for zoomed in [false, true] {
            let room = (2, Kept::default);
            let drawn = every_look_in_parts(gpu.renderer(), seed, onto, room, zoomed);
            assert!(drawn.0 > 60, "{drawn:?} {zoomed}");
        }
    }
}

struct Look<'a> {
    request: u32,
    asked: [&'a [u32]; 2],
    none: &'a [u32],
    room: fn(u64) -> Kept,
}

fn takes_the_room_of_another(gpu: &mut GlesRenderer, look: &Look<'_>, room: u64) -> bool {
    let (mut looks, _apps, _) = Looks::of(3);
    let (windows, nodes) = (looks.stage.windows.clone(), looks.nodes.clone());
    let all = [
        (nodes[2], SET_POSITION, &[50, 0][..]),
        (nodes[0], SET_POSITION, &[0, 10]),
        (nodes[1], SET_POSITION, &[120, 20]),
        (nodes[0], PLACE_TOP, &[]),
        (nodes[1], PLACE_TOP, &[]),
    ];
    looks.asks(&all);
    if look.request == SET_REAL_BLUR {
        looks.asks(&[0, 1].map(|at| (windows[at], SET_WALLPAPER_BLUR, &[2][..])));
    }
    let mut screen = Screen::<_, GlesTexture>::new(gpu, Onto::upright(WIDE, HIGH));
    (screen.kept, screen.others) = ((look.room)(room), (look.room)(room));
    looks.asks(&[0, 1].map(|at| (windows[at], look.request, look.asked[at])));
    let mut parts = Vec::new();
    for at in [0, 1] {
        for asked in [look.none, look.asked[at]] {
            for step in 0..8 {
                let server = &mut looks.stage.server;
                server.pointer_to(f64::from(step), 90.0);
                screen.draws(server, &format!("room {room}, {at} has {asked:?}, {step}"));
            }
            parts.push(screen.parts);
            looks.asks(&[(windows[at], look.request, asked)]);
        }
    }
    parts[0] == 0 && screen.parts > 0
}

#[test]
fn a_look_that_gets_the_room_of_another_is_drawn_though_nothing_else_changed_there() {
    let mut gpu = on_software();
    let looks = [
        Look {
            request: SET_OPACITY,
            asked: [&[50, 50]; 2],
            none: &[100, 100],
            room: |room| Kept::cramped(room, u64::MAX, 8),
        },
        Look {
            request: SET_REAL_BLUR,
            asked: [&[1]; 2],
            none: &[0],
            room: |room| Kept::cramped(u64::MAX, room, 8),
        },
        Look {
            request: SET_WALLPAPER_BLUR,
            asked: [&[2], &[4]],
            none: &[0],
            room: |_| Kept::cramped(u64::MAX, u64::MAX, 1),
        },
    ];
    for look in looks {
        let rooms = (500..7000).step_by(500);
        let short = rooms.filter(|room| takes_the_room_of_another(gpu.renderer(), &look, *room));
        assert!(short.count() > 0, "{}", look.request);
    }
}

#[test]
fn a_look_there_is_no_room_for_never_differs_between_a_part_and_the_whole() {
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    let plenty = u64::MAX;
    let rooms = [(5000, plenty, 8), (plenty, 1500, 8), (5000, 1500, 1)];
    for (seed, (corners, real, blurs)) in (0x5eed_0411_0000_0100..).zip(rooms) {
        let room = || Kept::cramped(corners, real, blurs);
        let (parts, wholes) = every_look_in_parts(gpu.renderer(), seed, onto, (2, room), false);
        assert!(parts > 20, "{seed:x}: {parts} {wholes}");
    }
}

#[test]
fn a_part_of_a_turned_picture_is_drawn_anew_where_it_is_seen() {
    for turn in 0..8 {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        let mut face = Face::new(&mut studio, win.surface, (60, 40), RED);
        studio.desk.wire.send(win.surface, TURNS, &words(&[turn]));
        face.gives(&mut studio, [0, 0, 60, 40]);
        studio.settles(&mut server);
        let renderer = &mut PixmanRenderer::new().unwrap();
        let onto = Onto::upright(WIDE, HIGH);
        let mut screen = Screen::<_, Image<'static, 'static>>::new(renderer, onto);
        for _ in 0..3 {
            screen.draws(&mut server, "first");
        }
        for y in 5..9 {
            for x in 10..13 {
                face.pixels[y * 60 + x] = BLUE;
            }
        }
        face.gives(&mut studio, [10, 5, 3, 4]);
        studio.settles(&mut server);
        screen.draws(&mut server, &format!("turned by {turn}"));
        assert!(
            screen.parts == 1 && screen.pixels < 200,
            "{}",
            screen.pixels
        );
    }
}

#[test]
fn a_window_whose_next_picture_cannot_be_read_goes_wholly_also_when_a_part_changed() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 20, 10, RED);
    studio.settles(&mut server);
    let renderer = &mut PixmanRenderer::new().unwrap();
    let onto = Onto::upright(WIDE, HIGH);
    let mut screen = Screen::<_, Image<'static, 'static>>::new(renderer, onto);
    for at in 0..4 {
        screen.draws(&mut server, &format!("good, {at}"));
    }
    assert_eq!((screen.parts, screen.wholes, screen.lacking), (1, 3, 0));
    let padded = studio.laid_out(20, 10, 82, ARGB, RED);
    let one = words(&[5, 5, 1, 1]);
    studio.desk.wire.send(win.surface, DAMAGE_BUFFER, &one);
    studio.gives(win.surface, padded);
    studio.settles(&mut server);
    for at in 0..8 {
        screen.draws(&mut server, &format!("refused, {at}"));
    }
    assert_eq!((screen.parts, screen.wholes, screen.lacking), (1, 11, 1));
}

#[test]
fn a_change_far_outside_the_shown_part_of_a_picture_draws_nothing() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let look = view(&mut studio.desk, &mut server, win.surface);
    part(&mut studio.desk, look, [0.0, 0.0, 1.0 / 256.0, 1.0]);
    sized(&mut studio.desk, look, 3840, 40);
    let onto = Onto::upright(4000, 100);
    let mut before = None;
    for (damage, wanted) in [
        ([0, 0, 4096, 1], None),
        ([3000, 0, 8, 1], Some(false)),
        ([4095, 0, 1, 1], Some(false)),
        ([0, 0, 1, 1], Some(true)),
        ([0, 0, 4096, 1], Some(true)),
    ] {
        let buffer = studio.painted(4096, 1, RED);
        let wire = &mut studio.desk.wire;
        wire.send(win.surface, DAMAGE_BUFFER, &words(&damage));
        studio.gives(win.surface, buffer);
        studio.settles(&mut server);
        let gist = Gist::of(&server.pictures(CORNER), &onto);
        let since = |earlier: Gist| gist.changed_since(&earlier, &onto).unwrap();
        let only = before.map(since);
        assert_eq!(only.map(|only| !only.is_empty()), wanted, "{damage:?}");
        before = Some(gist);
    }
}

#[test]
fn a_picture_that_is_refused_takes_only_its_own_window_from_what_is_shown() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let huge = studio.shows(&mut server, 20, 20, RED);
    let look = view(&mut studio.desk, &mut server, huge.surface);
    sized(&mut studio.desk, look, i32::MAX, i32::MAX);
    studio.desk.wire.send(huge.surface, COMMIT, &[]);
    let small = studio.shows(&mut server, 20, 20, GREEN);
    studio.settles(&mut server);
    let pictures = server.pictures(CORNER);
    let whose = |picture: &Picture| picture.surface().unwrap().id();
    let [below, above] = [0, 1].map(|at| whose(&pictures[at]));
    assert_eq!(
        (below.protocol_id(), above.protocol_id()),
        (huge.surface, small.surface)
    );
    let renderer = &mut PixmanRenderer::new().unwrap();
    let whole = Onto::upright(WIDE, HIGH);
    let (ready, _) = imported(renderer, &pictures, &mut Textures::default(), &whole);
    let sides = Size::<i32, Buffer>::from((WIDE, HIGH));
    let mut image: Image<'static, 'static> =
        renderer.create_buffer(Fourcc::Abgr8888, sides).unwrap();
    let mut target = renderer.bind(&mut image).unwrap();
    let shown = Shown {
        ground: Ground::Black,
        ..Shown::default()
    };
    let size = Size::<i32, Physical>::from((WIDE, HIGH));
    for only in [None, Some(Rectangle::from_size((8, 8).into()))] {
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .unwrap();
        let placed = Some((ready.as_slice(), Onto { only, ..whole }));
        let (told, _) = composed::<PixmanRenderer>(&mut frame, (1, shown, size), placed).unwrap();
        let _ = frame.finish().unwrap();
        assert!(told.refused.is_some());
        assert_eq!(
            (told.pictures, told.shown),
            (1, vec![above.clone()]),
            "{only:?}"
        );
    }
}

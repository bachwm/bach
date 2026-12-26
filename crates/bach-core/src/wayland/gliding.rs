use bach_model::{PlaceId, Point, Size, Spot};
use smithay::backend::renderer::gles::GlesTexture;

use super::blurring::{SET_REAL_BLUR, SET_WALLPAPER_BLUR, wallpaper};
use super::drawing::{
    BLUE, GREEN, Onscreen, RED, Studio, Win, on_software, onto_drawing, onto_keeping, screen,
};
use super::drawn::{Onto, Textures};
use super::lifecycle::server;
use super::managers::{
    CLEAR_FOCUS, FOCUS, MANAGE_DIRTY, MANAGE_FINISH, MANAGE_START, OUTPUT, PROPOSE, RENDER_FINISH,
    RENDER_START, SEAT, SET_POSITION, WINDOW, Wm, of,
};
use super::rounding::{channels, missing_without_each};
use super::sharp::{refused_by_the_cpu, sized, view};
use super::wire::{error, hears_all, words};
use super::wm::VERSION;
use super::*;

mod closing;
pub(super) mod labelling;
mod resizing;
mod sliding;
mod staying;
mod zooming;

const STOP: u32 = 0;
const OP_START_POINTER: u32 = 7;
const OP_END: u32 = 8;
const POINTER_ENTER: u32 = 1;
const POINTER_MOVED: u32 = 6;
const SPRING: u32 = 11;
const CURVE: u32 = 12;
const NOT: u32 = 13;
const OPEN_STYLE: u32 = 14;
const CLOSE_STYLE: u32 = 15;
const OPEN: u32 = 1;
const FADE: u32 = 2;
const BORDER_COLOR: u32 = 3;
const SET_OPACITY: u32 = 21;
const HALF: u32 = 0x80;
const SET_BORDER: u32 = 16;
const SET_CORNERS: u32 = 17;
const INVALID_ANIMATION: u32 = 16;
const MOVE: u32 = 0;
const WIDE: i32 = 200;
const HIGH: i32 = 100;
const EVEN: [u32; 6] = [MOVE, 100, 0, 0, 1000, 1000];

struct Desk {
    server: Server,
    studio: Studio,
    win: Win,
    wm: Wm,
    window: u32,
    node: u32,
    seat: u32,
    output: u32,
    opened: u32,
    opened_node: u32,
    drawn: usize,
}

fn desk() -> Desk {
    let mut server = server();
    screen(&mut server);
    desk_on(server)
}

fn desk_on(mut server: Server) -> Desk {
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 40, 20, RED);
    studio.settles(&mut server);
    let (mut wm, heard) = Wm::binds_as(&mut server, VERSION);
    let window = wm.made(&heard, WINDOW)[0];
    let seat = wm.made(&heard, SEAT)[0];
    let output = wm.made(&heard, OUTPUT)[0];
    let node = wm.node(window);
    wm.finish(&mut server, MANAGE_FINISH);
    let mut desk = Desk {
        server,
        studio,
        win,
        wm,
        window,
        node,
        seat,
        output,
        opened: 0,
        opened_node: 0,
        drawn: 1,
    };
    desk.wm.wire.send(desk.wm.manager, CURVE, &words(&EVEN));
    desk.places(10, 10);
    desk.server.moves(true);
    desk
}

impl Desk {
    fn places(&mut self, x: u32, y: u32) {
        self.wm.wire.send(self.node, SET_POSITION, &words(&[x, y]));
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
    }

    fn moves_to(&mut self, x: u32, y: u32) {
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        self.places(x, y);
    }

    fn has_a_border(&mut self) {
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        let border = words(&[3, GREEN, GREEN]);
        self.wm.wire.send(self.window, SET_BORDER, &border);
        self.places(10, 10);
    }

    fn answers(&mut self, width: u32, height: u32) {
        self.asks(width, height);
        self.acks();
        self.draws(width, height);
    }

    fn asks(&mut self, width: u32, height: u32) {
        let asked = words(&[width, height]);
        self.wm.wire.send(self.window, PROPOSE, &asked);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
    }

    fn acks(&mut self) {
        self.studio.answered(&mut self.server, self.win.xdg);
    }

    fn takes_the_size_first(&mut self, width: u32, height: u32) {
        self.acks();
        self.studio.frames(self.win, [0, 0, width, height]);
        self.studio.desk.wire.send(self.win.surface, 6, &[]);
        self.studio.settles(&mut self.server);
    }

    fn may_show(&mut self) -> bool {
        let heard = self.wm.heard(&mut self.server);
        self.wm.says(&heard, RENDER_START) == 1
    }

    fn asks_in_vain(&mut self, width: u32, height: u32) {
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.asks(width, height);
        self.server.wm.clock += 200;
        self.server.tick();
        let heard = self.wm.heard(&mut self.server);
        assert_eq!(self.wm.says(&heard, RENDER_START), 1);
        self.places(10, 10);
        self.passes(0);
    }

    fn draws(&mut self, width: u32, height: u32) {
        let picture = self.studio.painted(width, height, RED);
        self.studio.gives(self.win.surface, picture);
        self.studio.settles(&mut self.server);
    }

    fn opens_a_menu(&mut self, width: u32, height: u32) -> u32 {
        let menu = self.studio.menu(&mut self.server, self.win, width, height);
        let picture = self.studio.painted(width, height, GREEN);
        self.studio.gives(menu.surface, picture);
        self.studio.settles(&mut self.server);
        menu.surface
    }

    fn after(&mut self, ms: u64) -> Onscreen {
        self.passes(ms);
        self.seen()
    }

    fn passes(&mut self, ms: u64) {
        self.server.wm.clock += ms;
        self.server.moves(true);
    }

    fn seen(&mut self) -> Onscreen {
        let mut gpu = on_software();
        let onto = Onto::upright(WIDE, HIGH);
        onto_drawing::<_, GlesTexture>(gpu.renderer(), &mut self.server, onto, self.drawn)
    }
}

fn holds(seen: &Onscreen, color: u32) -> Option<(i32, i32, i32, i32)> {
    let spots: Vec<(i32, i32)> = (0..HIGH)
        .flat_map(|y| (0..WIDE).map(move |x| (x, y)))
        .filter(|(x, y)| seen.at((*x, *y, 1, 1)) == color)
        .collect();
    let left = spots.iter().map(|(x, _)| *x).min()?;
    let right = spots.iter().map(|(x, _)| *x).max()?;
    let top = spots.iter().map(|(_, y)| *y).min()?;
    let bottom = spots.iter().map(|(_, y)| *y).max()?;
    Some((left, top, right - left + 1, bottom - top + 1))
}

fn red(seen: &Onscreen) -> (i32, i32, i32, i32) {
    holds(seen, RED).expect("a red window")
}

#[test]
fn a_window_glides_to_its_new_place_while_it_already_stands_there() {
    let mut desk = desk();
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    desk.moves_to(110, 60);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    let stands = desk.server.windows().drawn()[0].at;
    assert_eq!(stands, Point { x: 110, y: 60 });
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
    assert_eq!(red(&desk.after(40)), (100, 55, 40, 20));
    assert_eq!(red(&desk.after(10)), (110, 60, 40, 20));
}

#[test]
fn a_pointer_that_rests_where_a_window_glides_to_has_not_moved() {
    let mut desk = desk();
    desk.server.pointer_to(120.0, 70.0);
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let node = desk.node;
    desk.wm.wire.send(node, SET_POSITION, &words(&[110, 60]));
    let heard = desk.wm.finish(&mut desk.server, RENDER_FINISH);
    assert_eq!(of(&heard, desk.seat, POINTER_ENTER).len(), 1);
    assert!(of(&heard, desk.seat, POINTER_MOVED).is_empty());
    for _ in 0..2 {
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        desk.wm.finish(&mut desk.server, RENDER_FINISH);
    }
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
    assert!(desk.wm.heard(&mut desk.server).is_empty());
    desk.server.pointer_to(121.0, 70.0);
    let heard = desk.wm.heard(&mut desk.server);
    assert!(of(&heard, desk.seat, POINTER_ENTER).is_empty());
    assert_eq!(of(&heard, desk.seat, POINTER_MOVED).len(), 1);
    assert_eq!(red(&desk.seen()), (60, 35, 40, 20));
}

#[test]
fn its_border_glides_with_a_window_and_keeps_its_width() {
    let mut desk = desk();
    desk.has_a_border();
    desk.moves_to(110, 60);
    desk.after(0);
    let seen = desk.after(50);
    assert_eq!(red(&seen), (60, 35, 40, 20));
    assert_eq!(holds(&seen, GREEN), Some((57, 32, 46, 26)));
}

#[test]
fn a_resized_window_grows_from_its_old_size_once_its_round_is_shown() {
    let mut desk = desk();
    desk.has_a_border();
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(80, 40);
    assert_eq!(red(&desk.after(20)), (10, 10, 40, 20));
    assert_eq!(red(&desk.after(20)), (10, 10, 40, 20));
    let heard = desk.wm.heard(&mut desk.server);
    assert_eq!(desk.wm.says(&heard, RENDER_START), 1);
    desk.places(10, 10);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    let seen = desk.after(50);
    assert_eq!(red(&seen), (10, 10, 60, 30));
    assert_eq!(holds(&seen, GREEN), Some((7, 7, 66, 36)));
    assert_eq!(red(&desk.after(50)), (10, 10, 80, 40));
}

#[test]
fn an_app_that_answers_every_round_late_still_glides() {
    let mut desk = desk();
    desk.after(0);
    desk.asks_in_vain(80, 40);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    desk.acks();
    desk.draws(40, 20);
    desk.asks_in_vain(120, 60);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    desk.acks();
    desk.draws(120, 60);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    assert_eq!(red(&desk.after(50)), (10, 10, 80, 40));
}

#[test]
fn an_app_that_owes_eight_answers_still_glides_to_the_first_size_it_was_asked() {
    let mut desk = desk();
    desk.after(0);
    desk.asks_in_vain(60, 30);
    desk.acks();
    desk.draws(40, 20);
    for more in 0..9 {
        desk.asks_in_vain(80 + more, 40);
    }
    let sent = desk.studio.serials(&mut desk.server, desk.win.xdg);
    assert_eq!(sent.len(), 8);
    let owes = |desk: &Desk| desk.server.shell.tops.iter().any(|top| top.owes);
    assert!(owes(&desk));
    let first = words(&sent[..1]);
    desk.studio.desk.wire.send(desk.win.xdg, 4, &first);
    desk.draws(80, 40);
    assert!(!owes(&desk));
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    assert_eq!(red(&desk.after(50)), (10, 10, 60, 30));
}

#[test]
fn an_app_that_takes_a_size_before_it_draws_it_fills_that_size_and_glides_there() {
    let mut desk = desk();
    desk.after(0);
    for (from, to, half, fits) in [
        ((40, 20), (80, 40), (60, 30), false),
        ((80, 40), (40, 20), (60, 30), true),
        ((40, 20), (20, 40), (30, 30), false),
    ] {
        desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
        desk.asks(to.0, to.1);
        desk.takes_the_size_first(to.0, to.1);
        assert_eq!(desk.may_show(), fits);
        desk.draws(to.0, to.1);
        assert_eq!(desk.may_show(), !fits);
        desk.places(10, 10);
        assert_eq!(red(&desk.after(0)), (10, 10, from.0, from.1));
        assert_eq!(red(&desk.after(50)), (10, 10, half.0, half.1));
        assert_eq!(red(&desk.after(50)), (10, 10, to.0 as i32, to.1 as i32));
        let id = desk.server.shell.tops[0].id;
        let window = desk.server.windows().get(id).unwrap();
        assert_eq!(
            window.size,
            Some(Size {
                width: to.0,
                height: to.1
            })
        );
    }
}

#[test]
fn an_app_that_takes_an_older_size_before_it_draws_it_glides_there() {
    let mut desk = desk();
    desk.after(0);
    desk.asks_in_vain(80, 40);
    desk.asks_in_vain(40, 20);
    desk.takes_the_size_first(80, 40);
    desk.after(0);
    desk.draws(80, 40);
    assert_eq!(red(&desk.after(0)), (10, 10, 40, 20));
    assert_eq!(red(&desk.after(50)), (10, 10, 60, 30));
    assert_eq!(red(&desk.after(50)), (10, 10, 80, 40));
}

#[test]
fn an_app_that_already_has_the_size_it_is_asked_needs_no_new_picture() {
    let mut desk = desk();
    desk.after(0);
    desk.asks_in_vain(80, 40);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.asks(40, 20);
    let sent = desk.studio.serials(&mut desk.server, desk.win.xdg);
    let last = words(&sent[sent.len() - 1..]);
    desk.studio.desk.wire.send(desk.win.xdg, 4, &last);
    desk.studio.desk.wire.send(desk.win.surface, 6, &[]);
    desk.studio.settles(&mut desk.server);
    assert!(desk.may_show());
}

#[test]
fn an_app_that_keeps_its_size_and_then_takes_its_own_jumps() {
    let mut desk = desk();
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.asks(80, 40);
    desk.acks();
    desk.draws(40, 20);
    desk.draws(60, 30);
    desk.places(10, 10);
    assert_eq!(red(&desk.after(0)), (10, 10, 60, 30));
    assert_eq!(red(&desk.after(50)), (10, 10, 60, 30));
}

#[test]
fn a_moving_window_whose_picture_is_refused_is_no_motion() {
    for (wide, moves) in [(32_000, false), (32, true)] {
        let mut desk = desk();
        let own = view(&mut desk.studio.desk, &mut desk.server, desk.win.surface);
        sized(&mut desk.studio.desk, own, 40, 20);
        desk.draws(wide, 1);
        desk.studio.shows(&mut desk.server, 20, 10, GREEN);
        desk.studio.settles(&mut desk.server);
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        let heard = desk.wm.finish(&mut desk.server, RENDER_FINISH);
        let still = desk.wm.made(&heard, WINDOW)[0];
        let still = desk.wm.node(still);
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        desk.wm.wire.send(still, SET_POSITION, &words(&[10, 80]));
        desk.places(10, 10);
        desk.passes(0);
        desk.moves_to(110, 60);
        desk.passes(50);
        let onto = Onto::upright(WIDE, HIGH);
        let drawn = refused_by_the_cpu(&mut desk.server, onto);
        assert_eq!((drawn.refused.is_none(), drawn.motion), (moves, moves));
        assert!(drawn.pictures > 0);
    }
}

#[test]
fn a_menu_of_a_window_that_grows_in_place_is_no_motion_where_only_it_is_seen() {
    let mut desk = desk();
    desk.moves_to(60, 10);
    desk.opens_a_menu(100, 10);
    desk.passes(500);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(80, 40);
    desk.places(60, 10);
    desk.passes(50);
    let mut moves = |wide, pictures| {
        let drawn = refused_by_the_cpu(&mut desk.server, Onto::upright(wide, HIGH));
        assert_eq!((drawn.refused, drawn.pictures), (None, pictures));
        drawn.motion
    };
    assert!(moves(WIDE, 2));
    assert!(!moves(50, 1));
    desk.passes(100);
    desk.moves_to(70, 10);
    desk.passes(50);
    desk.opens_a_menu(100, 10);
    let drawn = refused_by_the_cpu(&mut desk.server, Onto::upright(50, HIGH));
    assert_eq!((drawn.motion, drawn.pictures), (true, 1));
}

#[test]
fn a_window_keeps_its_corners_until_the_round_that_fills_the_screen_is_shown() {
    let mut desk = desk();
    let round = words(&[8]);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.wm.wire.send(desk.window, SET_CORNERS, &round);
    desk.places(0, 0);
    desk.passes(500);
    let whole = (WIDE.cast_unsigned(), HIGH.cast_unsigned());
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(whole.0, whole.1);
    let held = desk.after(0);
    assert_eq!(held.at((20, 10, 1, 1)), RED);
    assert_ne!(held.at((0, 0, 1, 1)), RED);
    desk.places(0, 0);
    assert_eq!(red(&desk.after(0)), (0, 0, WIDE, HIGH));
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(40, 20);
    assert_eq!(desk.after(0).at((0, 0, 1, 1)), RED);
    desk.places(0, 0);
    assert_ne!(desk.after(0).at((0, 0, 1, 1)), RED);
}

#[test]
fn a_menu_opened_on_the_way_goes_along_with_its_window_and_keeps_its_size() {
    let mut desk = desk();
    desk.after(0);
    desk.moves_to(110, 60);
    desk.after(50);
    desk.opens_a_menu(30, 10);
    desk.drawn = 2;
    let on_the_way = holds(&desk.after(0), GREEN).unwrap();
    let arrived = holds(&desk.after(50), GREEN).unwrap();
    assert_eq!((arrived.2, arrived.3), (30, 10));
    let (x, y) = (arrived.0 - 50, arrived.1 - 25);
    assert_eq!(on_the_way, (x, y, 30, 10));
}

#[test]
fn a_window_jumps_when_nothing_may_move() {
    let jumped = (110, 60, 40, 20);
    let mut told_not = desk();
    told_not.wm.finish(&mut told_not.server, MANAGE_DIRTY);
    told_not.wm.finish(&mut told_not.server, MANAGE_FINISH);
    let manager = told_not.wm.manager;
    told_not.wm.wire.send(manager, NOT, &words(&[MOVE]));
    told_not.places(110, 60);
    assert_eq!(red(&told_not.after(0)), jumped);

    let mut by_the_cpu = desk();
    by_the_cpu.after(0);
    by_the_cpu.moves_to(110, 60);
    by_the_cpu.after(0);
    by_the_cpu.server.moves(false);
    assert_eq!(red(&by_the_cpu.seen()), jumped);
}

#[test]
fn parts_that_touch_still_touch_while_their_window_grows() {
    let mut desk = desk();
    let surface = desk.win.surface;
    for (x, color) in [(1, GREEN), (14, BLUE), (27, GREEN)] {
        let part = desk.studio.child(surface, x, 0, false);
        let picture = desk.studio.painted(13, 20, color);
        desk.studio.gives(part, picture);
    }
    let whole = desk.studio.painted(40, 20, RED);
    desk.studio.gives(surface, whole);
    desk.studio.settles(&mut desk.server);
    desk.drawn = 4;
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(80, 40);
    desk.places(10, 10);
    desk.after(0);
    for _ in 0..19 {
        let seen = desk.after(5);
        let (left, _, wide, _) = holds(&seen, BLUE).unwrap();
        for x in [left - 1, left + wide] {
            assert_eq!(seen.at((x, 12, 1, 1)), GREEN, "{left} {wide} {x}");
        }
    }
}

#[test]
fn a_frame_that_failed_ends_the_motion_and_a_later_one_still_moves() {
    let mut desk = desk();
    desk.after(0);
    desk.moves_to(110, 60);
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
    assert!(desk.server.moving());
    desk.server.arrive();
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
    assert!(!desk.server.moving());
    desk.moves_to(10, 10);
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
}

#[test]
fn a_window_that_follows_the_pointer_jumps() {
    let mut desk = desk();
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, OP_START_POINTER, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(110, 60);
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(80, 40);
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
    desk.places(100, 50);
    assert_eq!(red(&desk.after(0)), (100, 50, 80, 40));
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.answers(40, 20);
    desk.places(110, 60);
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, OP_END, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
}

#[test]
fn the_round_that_tells_a_change_of_the_screens_moves_nothing_slowly() {
    let mut desk = desk();
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    desk.after(0);
    desk.server.screens(&[Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: 190,
            height: 95,
        },
    }]);
    let heard = desk.wm.heard(&mut desk.server);
    assert_eq!(desk.wm.says(&heard, MANAGE_START), 1);
    desk.after(0);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(110, 60);
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
    desk.moves_to(10, 10);
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
}

fn close_to(seen: u32, wanted: [i32; 3]) -> bool {
    let seen = channels(seen).into_iter().zip(wanted);
    seen.into_iter().all(|(one, other)| (one - other).abs() < 4)
}

impl Desk {
    fn opens(&mut self, style: [u32; 2], color: u32) -> u32 {
        let manager = self.wm.manager;
        let line = words(&[OPEN, 100, 0, 0, 1000, 1000]);
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        self.wm.wire.send(manager, CURVE, &line);
        self.wm.wire.send(manager, OPEN_STYLE, &words(&style));
        self.places(10, 10);
        self.after(0);
        let win = self.studio.window(&mut self.server);
        self.studio.settles(&mut self.server);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        let heard = self.wm.finish(&mut self.server, RENDER_FINISH);
        let window = self.wm.made(&heard, WINDOW)[0];
        let node = self.wm.node(window);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        self.wm
            .wire
            .send(window, SET_BORDER, &words(&[2, GREEN, GREEN]));
        self.wm.wire.send(node, SET_POSITION, &words(&[100, 40]));
        self.wm.finish(&mut self.server, RENDER_FINISH);
        assert!(error(&self.wm.wire.take()).is_none());
        self.after(500);
        let picture = self.studio.painted(60, 40, color);
        self.studio.gives(win.surface, picture);
        self.studio.settles(&mut self.server);
        self.opened = win.surface;
        self.opened_node = node;
        self.drawn = 2;
        window
    }
}

#[test]
fn a_new_window_grows_from_its_middle_and_turns_solid_with_its_border() {
    let mut desk = desk();
    desk.opens([1, 50], BLUE);
    let start = desk.after(0);
    assert!(close_to(start.at((130, 60, 1, 1)), [0, 0, 0]));
    let half = desk.after(50);
    let blue = |x, y| close_to(half.at((x, y, 1, 1)), [0, 0, 0x80]);
    let green = |x, y| close_to(half.at((x, y, 1, 1)), [0, 0x80, 0]);
    assert!(blue(108, 60) && blue(151, 60) && blue(130, 45) && blue(130, 74));
    assert!(green(106, 60) && green(153, 60) && green(130, 43));
    assert_eq!(half.at((104, 60, 1, 1)), half.at((190, 90, 1, 1)));
    let end = desk.after(50);
    assert_eq!(holds(&end, BLUE), Some((100, 40, 60, 40)));
    assert_eq!(end.at((99, 60, 1, 1)), GREEN);
}

#[test]
fn a_new_window_that_only_fades_stands_at_its_place_from_the_start() {
    let mut desk = desk();
    desk.opens([0, 0], BLUE);
    desk.after(0);
    let half = desk.after(50);
    for (x, y) in [(100, 40), (159, 79)] {
        assert!(close_to(half.at((x, y, 1, 1)), [0, 0, 0x80]), "{x} {y}");
    }
    assert!(close_to(half.at((99, 40, 1, 1)), [0, 0x80, 0]));
}

impl Desk {
    fn opens_over_red_and_green(&mut self, corners: u32, opacity: u32, real: u32) {
        let window = self.opens([0, 0], BLUE);
        wallpaper(&mut self.studio, &mut self.server, [GREEN, GREEN]);
        self.drawn = 4;
        self.wm.finish(&mut self.server, MANAGE_DIRTY);
        self.wm.finish(&mut self.server, MANAGE_FINISH);
        let manager = self.wm.manager;
        self.wm.wire.send(manager, NOT, &words(&[MOVE]));
        for (request, asked) in [
            (SET_CORNERS, vec![corners]),
            (SET_OPACITY, vec![opacity, opacity]),
            (SET_WALLPAPER_BLUR, vec![8]),
            (SET_REAL_BLUR, vec![real]),
        ] {
            self.wm.wire.send(window, request, &words(&asked));
        }
        self.places(110, 50);
    }
}

#[test]
fn a_window_of_two_parts_opens_over_its_blur_with_room_for_one_joined_picture() {
    let mut desk = desk();
    desk.opens_over_red_and_green(0, 100, 0);
    let child = desk.studio.child(desk.opened, 0, 0, false);
    let part = desk.studio.painted(60, 40, BLUE);
    desk.studio.gives(child, part);
    let clear = desk.studio.painted(60, 40, 0);
    desk.studio.gives(desk.opened, clear);
    desk.studio.settles(&mut desk.server);
    desk.passes(0);
    desk.passes(50);
    let mut gpu = on_software();
    let onto = Onto::upright(WIDE, HIGH);
    let mut kept = Textures::<GlesTexture>::with_room_for_corners(60 * 40);
    let half = onto_keeping::<_, GlesTexture>(gpu.renderer(), &mut desk.server, onto, 5, &mut kept);
    let seen = half.at((130, 60, 1, 1));
    assert!(close_to(seen, [0x80, 0, 0x80]), "{seen:x}");
}

#[test]
fn each_part_of_a_see_through_window_that_opens_over_its_blur_is_shown_with_it() {
    let mut desk = desk();
    desk.opens_over_red_and_green(0, 80, 0);
    let part = desk.studio.child(desk.opened, 52, 32, false);
    let red = desk.studio.painted(8, 8, RED);
    desk.studio.gives(part, red);
    let blue = desk.studio.painted(60, 40, BLUE);
    desk.studio.gives(desk.opened, blue);
    desk.studio.settles(&mut desk.server);
    desk.passes(0);
    desk.passes(50);
    let own = [desk.opened, part];
    let missing = missing_without_each(&desk.server, &own);
    let missing: Vec<&[u32]> = missing
        .iter()
        .map(|(_, missing)| missing.as_slice())
        .collect();
    assert_eq!(missing, [own]);
}

#[test]
fn a_window_that_opens_turns_solid_together_with_the_blur_behind_it() {
    for corners in [0, 8] {
        for real in [0, 1] {
            for (opacity, wanted) in [(100, [0x80, 0, 0x80]), (50, [0x80, 0x40, 0x40])] {
                let mut desk = desk();
                desk.opens_over_red_and_green(corners, opacity, real);
                desk.after(0);
                let half = desk.after(50);
                if real == 0 || opacity == 100 {
                    let seen = half.at((130, 60, 1, 1));
                    assert!(close_to(seen, wanted), "{corners} {opacity} {seen:x}");
                }
                let [red, _, blue] = channels(half.at((130, 60, 1, 1)));
                assert!(red >= 0x7c && (blue - wanted[2]).abs() < 4);
                desk.after(50);
            }
        }
    }
}

#[test]
fn a_window_and_its_border_change_slowly_with_the_keyboard() {
    let mut desk = desk();
    desk.has_a_border();
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, CLEAR_FOCUS, &[]);
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    let manager = desk.wm.manager;
    for kind in [FADE, BORDER_COLOR] {
        let line = words(&[kind, 100, 0, 0, 1000, 1000]);
        desk.wm.wire.send(manager, CURVE, &line);
    }
    let border = words(&[3, BLUE, GREEN]);
    desk.wm.wire.send(desk.window, SET_BORDER, &border);
    desk.wm
        .wire
        .send(desk.window, SET_OPACITY, &words(&[100, 0]));
    desk.places(10, 10);
    desk.after(0);
    desk.after(500);
    desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
    desk.wm.wire.send(desk.seat, FOCUS, &words(&[desk.window]));
    desk.wm.finish(&mut desk.server, MANAGE_FINISH);
    desk.places(10, 10);
    let start = desk.after(0);
    assert!(close_to(start.at((8, 20, 1, 1)), [0, 0xff, 0]));
    let half = desk.after(50);
    let [_, green, blue] = channels(half.at((8, 20, 1, 1)));
    let near = |one: i32| (one - HALF as i32).abs() < 4;
    assert!(near(green) && near(blue), "{green} {blue}");
    assert!(near(channels(half.at((30, 20, 1, 1)))[0]));
    let end = desk.after(50);
    assert_eq!(end.at((8, 20, 1, 1)), BLUE);
    assert_eq!(red(&end), (10, 10, 40, 20));
}

#[test]
fn motion_ends_where_the_window_stands_when_the_window_manager_goes() {
    let mut desk = desk();
    desk.after(0);
    desk.moves_to(110, 60);
    assert_eq!(red(&desk.after(50)), (60, 35, 40, 20));
    let manager = desk.wm.manager;
    desk.wm.wire.send(manager, STOP, &[]);
    hears_all(&mut desk.server);
    assert_eq!(red(&desk.after(0)), (110, 60, 40, 20));
}

#[test]
fn an_animation_out_of_its_bounds_lets_the_window_manager_go() {
    let minus = |by: i32| by.cast_unsigned();
    for (request, asked) in [
        (SPRING, vec![6, 300, 10]),
        (OPEN_STYLE, vec![2, 0]),
        (OPEN_STYLE, vec![0, 101]),
        (OPEN_STYLE, vec![1, 101]),
        (SPRING, vec![MOVE, 0, 10]),
        (SPRING, vec![MOVE, 2001, 10]),
        (SPRING, vec![MOVE, 300, 51]),
        (CURVE, vec![6, 300, 0, 0, 0, 0]),
        (CURVE, vec![MOVE, 0, 0, 0, 0, 0]),
        (CURVE, vec![MOVE, 300, minus(-1), 0, 0, 0]),
        (CURVE, vec![MOVE, 300, 0, 0, 1001, 0]),
        (CURVE, vec![MOVE, 300, 0, minus(-1001), 0, 0]),
        (CURVE, vec![MOVE, 300, 0, 0, 0, 2001]),
        (NOT, vec![6]),
        (CLOSE_STYLE, vec![2, 0]),
        (CLOSE_STYLE, vec![0, 101]),
        (CLOSE_STYLE, vec![1, 101]),
    ] {
        let mut desk = desk();
        desk.wm.finish(&mut desk.server, MANAGE_DIRTY);
        desk.wm.finish(&mut desk.server, MANAGE_FINISH);
        let manager = desk.wm.manager;
        desk.wm.wire.send(manager, request, &words(&asked));
        hears_all(&mut desk.server);
        let _ = desk.server.flush();
        let told = error(&desk.wm.wire.ended().0).map(|(code, _)| code);
        assert_eq!(told, Some(INVALID_ANIMATION), "{request} {asked:?}");
    }
}

use bach_model::{PlaceId, Point, Size, Spot};
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::Resource;

use super::asking::SET_APPS_BLUR;
use super::covering::{composed_of, covers, painted};
use super::drawing::{RED, on_software};
use super::drawn::Picture;
use super::hands::Hand;
use super::locking::{self, LOCKED, Locker, locking, locking_two};
use super::managers::{MANAGE_FINISH, RENDER_FINISH, Wm};
use super::outputs::Lit;
use super::paneled::{ALL, Asks, OVERLAY, Shelf};
use super::sharp::{sized, view};
use super::toplevels::events;
use super::wire::{error, hears_all, word, words};
use super::*;

const NOTHING: u32 = 0;
const HALF_GREEN: u32 = 0x8000_8000;
const GREEN: u32 = 0xff00_ff00;
const BLACK: [u8; 3] = [0, 0, 0];
const WRONG_SIZE: u32 = 2;
const SET_APPS_REAL_BLUR: u32 = 10;
const EFFECTS: &str = "ext_background_effect_manager_v1";

const DESKTOP: Asks = Asks {
    layer: OVERLAY,
    output: 0,
    size: (0, 0),
    edges: ALL,
    zone: -1,
    typing: 0,
};

fn dots(sides: Size) -> usize {
    (sides.width * sides.height) as usize
}

struct Desktop {
    shelf: Shelf,
    sheets: Vec<(u32, u32)>,
}

impl Desktop {
    fn all_red(server: &mut Server, spots: &[Spot]) -> Desktop {
        let mut shelf = Shelf::new(server, "unseen-desktop");
        let mut sheets = Vec::new();
        for output in shelf.outputs.clone() {
            let (face, _) = shelf.shows(server, Asks { output, ..DESKTOP });
            let look = view(&mut shelf.hand.app.easel.desk, server, face.surface);
            sheets.push((face.surface, look));
        }
        let mut desktop = Desktop { shelf, sheets };
        desktop.covers(server, spots);
        for spot in spots {
            assert_eq!(reds(server, *spot), [dots(spot.size); 2]);
        }
        desktop
    }

    fn covers(&mut self, server: &mut Server, spots: &[Spot]) {
        assert_eq!(self.sheets.len(), spots.len());
        for ((surface, look), spot) in self.sheets.iter().zip(spots) {
            let easel = &mut self.shelf.hand.app.easel;
            let (wide, high) = sides(spot.size);
            sized(&mut easel.desk, *look, wide, high);
            let red = painted(&mut easel.desk, RED);
            easel.gives(*surface, red);
        }
        self.shelf.hand.heard(server);
        for spot in spots {
            lies_beneath(server, *spot);
        }
    }
}

fn sides(size: Size) -> (i32, i32) {
    (size.width.cast_signed(), size.height.cast_signed())
}

fn lies_beneath(server: &Server, on: Spot) {
    let (pictures, _) = server.pictures_beside(on.at);
    let mut cpu = PixmanRenderer::new().unwrap();
    let composed =
        composed_of::<_, Image<'static, 'static>>(&mut cpu, &pictures, sides(on.size), (0, None));
    let red = composed.seen.colors().filter(|dot| *dot == [255, 0, 0]);
    assert_eq!(red.count(), dots(on.size), "the desktop is not red there");
}

fn frames(server: &mut Server, on: Spot) -> [Vec<[u8; 3]>; 2] {
    let sides = sides(on.size);
    let (pictures, _) = server.shown_beside(on);
    let mut cpu = PixmanRenderer::new().unwrap();
    let mut gpu = on_software();
    let by_the_cpu =
        composed_of::<_, Image<'static, 'static>>(&mut cpu, &pictures, sides, (0, None));
    let by_the_gpu = composed_of::<_, GlesTexture>(gpu.renderer(), &pictures, sides, (0, None));
    [by_the_cpu, by_the_gpu].map(|composed| {
        assert_eq!(composed.drawn.refused, None);
        composed.seen.colors().collect()
    })
}

fn reds(server: &mut Server, on: Spot) -> [usize; 2] {
    frames(server, on).map(|frame| frame.iter().filter(|dot| dot[0] > 0).count())
}

fn is_black(server: &mut Server, on: Spot, when: &str) {
    assert!(server.locked(), "{when}");
    for frame in frames(server, on) {
        let lit = frame.iter().filter(|dot| **dot != BLACK).count();
        assert_eq!((lit, frame.len()), (0, dots(on.size)), "{when}");
    }
}

fn is_green_in_the_corner(server: &mut Server, on: Spot, corner: Size, when: &str) {
    assert!(server.locked(), "{when}");
    let wide = on.size.width as usize;
    for frame in frames(server, on) {
        for (at, dot) in frame.into_iter().enumerate() {
            let (x, y) = ((at % wide) as u32, (at / wide) as u32);
            let wanted = if x < corner.width && y < corner.height {
                [0, 255, 0]
            } else {
                BLACK
            };
            assert_eq!(dot, wanted, "{when}: {x},{y}");
        }
    }
}

fn lit_at(place: u64, at: Point, size: Size) -> (Spot, Lit) {
    let spot = Spot {
        place: PlaceId(place),
        at,
        size,
    };
    let lit = Lit {
        place,
        port: format!("DP-{place}"),
        called: format!("DEL-U2720Q-{place}"),
        width: size.width.cast_signed(),
        height: size.height.cast_signed(),
        at,
        size,
        ..locking::lit()
    };
    (spot, lit)
}

fn stand(server: &mut Server, screens: &[(Spot, Lit)]) {
    let (spots, lit): (Vec<Spot>, Vec<Lit>) = screens.iter().cloned().unzip();
    server.screens_and_outputs(Some(&spots), Some(&lit));
    server.dispatch().unwrap();
}

#[test]
fn a_lock_surface_that_is_late_see_through_or_gone_leaves_black_and_never_the_desktop() {
    let mut server = locking();
    let here = locking::spot();
    let _desktop = Desktop::all_red(&mut server, &[here]);
    assert!(server.locks());
    is_black(&mut server, here, "Bach locked by itself");
    let mut locker = Locker::new(&mut server, "unseen-late");
    is_black(&mut server, here, "a lock program asked for the lock");
    server.lock_shown();
    assert_eq!(locker.told(&mut server), [LOCKED]);
    is_black(&mut server, here, "it has the lock and no surface");
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    is_black(&mut server, here, "its surface has no size yet");
    let easel = &mut locker.hand.app.easel;
    let look = view(&mut easel.desk, &mut server, surface);
    easel.desk.wire.send(face, 1, &words(&[serials[0]]));
    hears_all(&mut server);
    is_black(&mut server, here, "its surface took a size");
    sized(&mut easel.desk, look, 1280, 720);
    let clear = painted(&mut easel.desk, NOTHING);
    easel.gives(surface, clear);
    hears_all(&mut server);
    assert_eq!(server.shown_on(here).len(), 1);
    is_black(&mut server, here, "its picture is clear");
    let half = painted(&mut easel.desk, HALF_GREEN);
    easel.gives(surface, half);
    hears_all(&mut server);
    for frame in frames(&mut server, here) {
        assert!(
            frame
                .iter()
                .all(|dot| dot[0] == 0 && (127..=129).contains(&dot[1]) && dot[2] == 0)
        );
    }
    let green = painted(&mut easel.desk, GREEN);
    easel.gives(surface, green);
    hears_all(&mut server);
    is_green_in_the_corner(&mut server, here, here.size, "its picture is whole");
    drop(locker);
    hears_all(&mut server);
    is_black(&mut server, here, "the lock program is gone");
}

#[test]
fn a_lock_surface_of_the_old_size_leaves_black_around_itself_while_its_screen_changes() {
    let mut server = locking();
    let first = locking::spot();
    let mut desktop = Desktop::all_red(&mut server, &[first]);
    let mut locker = Locker::new(&mut server, "unseen-old-size");
    server.lock_shown();
    covers(&mut locker, &mut server, GREEN);
    let corner = first.at;
    for (wide, high) in [(1920, 1080), (800, 600), (720, 1280)] {
        let grown = lit_at(
            1,
            corner,
            Size {
                width: wide,
                height: high,
            },
        );
        stand(&mut server, std::slice::from_ref(&grown));
        desktop.covers(&mut server, &[grown.0]);
        let when = format!("the screen has {wide} by {high}");
        is_green_in_the_corner(&mut server, grown.0, first.size, &when);
    }
}

#[test]
fn a_lock_surface_never_reaches_a_screen_beside_its_own_where_nothing_of_the_desktop_shows() {
    let (mut server, right, _) = locking_two();
    let first = locking::spot();
    let mut desktop = Desktop::all_red(&mut server, &[first, right]);
    let mut locker = Locker::new(&mut server, "unseen-beside");
    server.lock_shown();
    covers(&mut locker, &mut server, GREEN);
    is_green_in_the_corner(&mut server, first, first.size, "it covers its own screen");
    is_black(&mut server, right, "the other screen has no lock surface");
    let small = Size {
        width: 640,
        height: 720,
    };
    let narrow = lit_at(1, first.at, small);
    let beside = Point { x: 640, y: 0 };
    let moved = lit_at(2, beside, right.size);
    stand(&mut server, &[narrow.clone(), moved.clone()]);
    desktop.covers(&mut server, &[narrow.0, moved.0]);
    is_green_in_the_corner(&mut server, narrow.0, small, "its own screen got smaller");
    is_black(
        &mut server,
        moved.0,
        "the other screen lies where it reached",
    );
}

#[test]
fn a_lock_surface_that_took_a_new_size_and_shows_another_costs_the_program_and_not_the_lock() {
    let mut server = locking();
    let first = locking::spot();
    let mut desktop = Desktop::all_red(&mut server, &[first]);
    let mut locker = Locker::new(&mut server, "unseen-wrong-size");
    server.lock_shown();
    locker.told(&mut server);
    let output = locker.output;
    let (face, surface, serials) = locker.face(&mut server, output);
    let easel = &mut locker.hand.app.easel;
    let look = view(&mut easel.desk, &mut server, surface);
    sized(&mut easel.desk, look, 1280, 720);
    easel.desk.wire.send(face, 1, &words(&[serials[0]]));
    let green = painted(&mut easel.desk, GREEN);
    easel.gives(surface, green);
    locker.hand.heard(&mut server);
    let size = Size {
        width: 1920,
        height: 1080,
    };
    let grown = lit_at(1, first.at, size);
    stand(&mut server, std::slice::from_ref(&grown));
    desktop.covers(&mut server, &[grown.0]);
    let heard = locker.hand.heard(&mut server);
    let told = heard
        .iter()
        .find(|(from, opcode, _)| *from == face && *opcode == 0);
    let serial = word(&told.unwrap().2, 0);
    let easel = &mut locker.hand.app.easel;
    easel.desk.wire.send(face, 1, &words(&[serial]));
    let again = painted(&mut easel.desk, GREEN);
    easel.gives(surface, again);
    hears_all(&mut server);
    let _ = server.flush();
    let (heard, closed) = easel.desk.wire.ended();
    assert!(closed);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(WRONG_SIZE));
    hears_all(&mut server);
    is_black(&mut server, grown.0, "the lock program was let go");
}

#[test]
fn a_lock_surface_that_asks_for_a_blur_of_what_lies_behind_it_gets_black() {
    let mut server = locking();
    let here = locking::spot();
    let (mut wm, _) = Wm::binds(&mut server);
    wm.finish(&mut server, MANAGE_FINISH);
    server.can_blur(true);
    for (asks, value) in [(SET_APPS_BLUR, 8), (SET_APPS_REAL_BLUR, 1)] {
        wm.wire.send(wm.manager, asks, &words(&[value]));
    }
    wm.finish(&mut server, RENDER_FINISH);
    let mut desktop = Desktop::all_red(&mut server, &[here]);
    let blurs = |hand: &mut Hand, server: &mut Server, surface: u32| {
        let desk = &mut hand.app.easel.desk;
        let door = desk.door(server, EFFECTS, 1);
        let told = events(&desk.wire.read(server));
        assert!(
            told.iter()
                .any(|(from, _, body)| *from == door && word(body, 0) == 1)
        );
        let [effect, region] = [desk.wire.id(), desk.wire.id()];
        desk.wire.send(door, 1, &words(&[effect, surface]));
        desk.wire.send(desk.compositor, 1, &words(&[region]));
        desk.wire.send(region, 1, &words(&[0, 0, 1280, 720]));
        desk.wire.send(effect, 1, &words(&[region]));
        desk.wire.send(surface, 6, &[]);
        hears_all(server);
    };
    let backdrops = |server: &Server| {
        let (pictures, _) = server.shown_beside(here);
        pictures.iter().filter(|one| one.is_a_backdrop()).count()
    };
    let (glass, _) = desktop.shelf.shows(&mut server, DESKTOP);
    blurs(&mut desktop.shelf.hand, &mut server, glass.surface);
    assert_eq!(backdrops(&server), 1);
    let mut locker = Locker::new(&mut server, "unseen-blur");
    server.lock_shown();
    covers(&mut locker, &mut server, NOTHING);
    let faces: Vec<u32> = server
        .faces_shown_on(here)
        .map(|surface| surface.id().protocol_id())
        .collect();
    blurs(&mut locker.hand, &mut server, faces[0]);
    let (pictures, _) = server.shown_beside(here);
    assert_eq!(pictures.iter().filter_map(Picture::surface).count(), 1);
    assert_eq!(backdrops(&server), 0);
    is_black(&mut server, here, "its clear surface asks for a blur");
}

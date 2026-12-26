use bach_model::Point;
use smithay::backend::allocator::{Format, Fourcc, Modifier};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Frame, ImportMem, Offscreen, Renderer};
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use super::blurring::{LEFT, SET_REAL_BLUR, SET_WALLPAPER_BLUR, TOP, papered};
use super::drawing::{BLUE, Drew, GREEN, RED, Studio, YELLOW, by_the_gpu, on_software, screen};
use super::drawn::{Drawn, Picture, reads};
use super::edged::Edges;
use super::lifecycle::{server, stay};
use super::managers::{MANAGE_FINISH, RENDER_FINISH, SET_POSITION, Wm};
use super::rounding::Stage;
use super::wire::{heard_from, times_heard_from, words};
use super::*;
use crate::backend::gpu::Drawing;
use crate::backend::{Ground, Shown, composed};
use crate::smooth::Loaded;

const LINUX_DMABUF: &str = "zwp_linux_dmabuf_v1";
const SET_OPACITY: u32 = 21;

pub(super) const WINDOW: Drew = Drew {
    width: 64,
    height: 32,
    stride: 256,
    format: Fourcc::Argb8888,
    color: RED,
};

pub(super) fn offering(gpu: &Drawing) -> Server {
    let mut server = server();
    screen(&mut server);
    server
        .takes_card_pictures(Offer {
            device: 0x1234,
            formats: gpu.readable(),
        })
        .unwrap();
    server
}

fn studio(server: &mut Server) -> (Studio, u32) {
    let mut studio = Studio::new(server);
    let door = studio.desk.door(server, LINUX_DMABUF, 5);
    (studio, door)
}

#[test]
fn the_graphics_card_says_which_pictures_it_reads() {
    let gpu = on_software();
    let wanted = [Fourcc::Argb8888, Fourcc::Xrgb8888].map(|code| Format {
        code,
        modifier: Modifier::Linear,
    });
    let readable = gpu.readable();
    assert!(wanted.iter().all(|format| readable.contains(format)));
    let mut server = server();
    server
        .takes_card_pictures(Offer {
            device: 1,
            formats: readable,
        })
        .unwrap();
}

#[test]
fn a_picture_an_app_drew_with_the_card_is_drawn_by_the_gpu_and_the_next_one_after_it() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    let win = studio.window(&mut server);
    let (_, first) = studio.drew(door, false, WINDOW);
    studio.gives(win.surface, first);
    studio.settles(&mut server);
    assert!(server.pictures(Point { x: 0, y: 0 })[0].card().is_some());
    let seen = by_the_gpu(&mut gpu, &mut server, &mut kept);
    assert_eq!([seen.at(68, 34), seen.at(131, 65)], [RED; 2]);
    assert_eq!([seen.at(67, 34), seen.at(132, 65)], [0xff00_0000; 2]);
    let (_, second) = studio.drew(
        door,
        false,
        Drew {
            color: BLUE,
            ..WINDOW
        },
    );
    studio.gives(win.surface, second);
    studio.settles(&mut server);
    let seen = by_the_gpu(&mut gpu, &mut server, &mut kept);
    assert_eq!([seen.at(68, 34), seen.at(131, 65)], [BLUE; 2]);
    assert_eq!(kept.takes_loaded(), Loaded::default());
    assert_eq!(kept.takes_loading(), Duration::ZERO);
    let copied = studio.painted(64, 32, GREEN);
    studio.gives(win.surface, copied);
    studio.settles(&mut server);
    assert!(!server.pictures(Point { x: 0, y: 0 })[0].card().is_some());
    let seen = by_the_gpu(&mut gpu, &mut server, &mut kept);
    assert_eq!([seen.at(68, 34), seen.at(131, 65)], [GREEN; 2]);
    assert_eq!(
        kept.takes_loaded(),
        Loaded {
            pictures: 1,
            bytes: 64 * 32 * 4
        }
    );
    assert!(kept.takes_loading() > Duration::ZERO);
}

#[test]
fn a_picture_of_the_card_without_transparency_covers_what_is_below_it() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    let win = studio.window(&mut server);
    let part = studio.child(win.surface, 0, 0, false);
    let half = Drew {
        width: 32,
        color: YELLOW & 0x00ff_ffff,
        ..WINDOW
    };
    let clear = Drew { color: 0, ..half };
    let opaque = Drew {
        format: Fourcc::Xrgb8888,
        ..half
    };
    for (drew, wanted) in [(clear, RED), (opaque, YELLOW)] {
        let (_, below) = studio.drew(door, false, WINDOW);
        let (_, above) = studio.drew(door, false, drew);
        studio.gives(part, above);
        studio.gives(win.surface, below);
        studio.settles(&mut server);
        let seen = by_the_gpu(&mut gpu, &mut server, &mut kept);
        assert_eq!([seen.at(70, 40), seen.at(120, 40)], [wanted, RED]);
    }
}

#[test]
fn the_cpu_leaves_a_picture_of_the_card_out_and_draws_the_rest() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    let (mut studio, door) = studio(&mut server);
    let win = studio.window(&mut server);
    let part = studio.child(win.surface, 0, 0, false);
    let (_, above) = studio.drew(
        door,
        false,
        Drew {
            width: 32,
            ..WINDOW
        },
    );
    studio.gives(part, above);
    let below = studio.painted(64, 32, GREEN);
    studio.gives(win.surface, below);
    studio.settles(&mut server);
    let (cpu, mut textures) = (&mut PixmanRenderer::new().unwrap(), Textures::default());
    let pictures = server.pictures(Point { x: 0, y: 0 });
    let onto = Onto::upright(200, 100);
    let elsewhere = Elsewhere::default();
    let mut takes = |pictures| imported_beside(cpu, pictures, &elsewhere, &mut textures, &onto);
    let first = takes(&pictures);
    assert_eq!((pictures.len(), first.ready.len()), (2, 1));
    assert!(
        first
            .left_out
            .unwrap()
            .contains("only the graphics card can read")
    );
    let again = takes(&pictures);
    assert_eq!((again.ready.len(), again.left_out), (1, None));
    assert!(!first.complete && !again.complete);
    assert!(takes(&pictures[..1]).complete);
}

#[test]
fn an_app_that_asks_is_answered_once_the_card_has_tried_the_picture() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let (mut studio, door) = studio(&mut server);
    let (good, _) = studio.drew(door, true, WINDOW);
    let (bad, _) = studio.drew(door, true, WINDOW);
    let told = studio.desk.wire.read(&mut server);
    assert!(!heard_from(&told, good) && !heard_from(&told, bad));
    let mut turn = 0;
    server.answers_card_pictures(|picture| {
        turn += 1;
        reads(gpu.renderer(), picture) && turn == 1
    });
    let told = studio.desk.wire.read(&mut server);
    let answers: Vec<(u32, u32)> = answers(&told);
    assert_eq!(answers, [(good, 0), (bad, 1)]);
    server.answers_card_pictures(|_| panic!("nothing is asked any more"));
    let told = studio.desk.wire.read(&mut server);
    assert_eq!(
        times_heard_from(&told, good) + times_heard_from(&told, bad),
        0
    );
}

fn answers(bytes: &[u8]) -> Vec<(u32, u32)> {
    let (mut at, mut all) = (0, Vec::new());
    while at + 8 <= bytes.len() {
        let header = super::wire::word(bytes, at + 4);
        all.push((super::wire::word(bytes, at), header & 0xffff));
        at += (header >> 16) as usize;
    }
    all
}

#[test]
fn an_app_that_goes_before_the_answer_leaves_nothing() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    let (mut gone, door) = studio(&mut server);
    let (dropped, _) = gone.drew(door, true, WINDOW);
    gone.desk.wire.send(dropped, 0, &[]);
    let told = gone.desk.wire.read(&mut server);
    assert!(!heard_from(&told, dropped));
    server.answers_card_pictures(|_| true);
    server.tick();
    let told = gone.desk.wire.read(&mut server);
    assert!(!heard_from(&told, dropped));
    assert_eq!(server.dma.waiting(), 0);
    let (_, _) = gone.drew(door, true, WINDOW);
    gone.desk.wire.read(&mut server);
    assert_eq!(server.dma.waiting(), 1);
    drop(gone);
    stay(&mut server, 0, "after the app went");
    server.answers_card_pictures(|_| true);
    server.tick();
    assert!(server.held.is_empty());
    assert!(server.dma.is_quiet());
}

fn reads_an_app(
    gpu: &mut Drawing,
    server: &mut Server,
    textures: &mut Textures<GlesTexture>,
    onto: Onto,
) -> (bool, Option<String>) {
    let (drawn, refused) = drawn_with(gpu, server, textures, onto);
    (drawn.read_an_app, refused)
}

pub(super) fn drawn_with(
    gpu: &mut Drawing,
    server: &mut Server,
    textures: &mut Textures<GlesTexture>,
    onto: Onto,
) -> (Drawn, Option<String>) {
    server.keeps_the_closed(gpu.renderer(), textures);
    let pictures = server.pictures(Point { x: 0, y: 0 });
    drawn_from(gpu, &pictures, textures, onto)
}

fn drawn_from(
    gpu: &mut Drawing,
    pictures: &[Picture],
    textures: &mut Textures<GlesTexture>,
    onto: Onto,
) -> (Drawn, Option<String>) {
    let renderer: &mut GlesRenderer = gpu.renderer();
    let elsewhere = Elsewhere::default();
    let readied = imported_beside(renderer, pictures, &elsewhere, textures, &onto);
    let onto = Onto {
        only: readied.only,
        ..onto
    };
    let mut target: GlesTexture = renderer
        .create_buffer(
            Fourcc::Abgr8888,
            Size::<i32, Buffer>::from((onto.width, onto.height)),
        )
        .unwrap();
    let mut target = renderer.bind(&mut target).unwrap();
    let mut frame = renderer
        .render(
            &mut target,
            Size::<i32, Physical>::from((onto.width, onto.height)),
            Transform::Normal,
        )
        .unwrap();
    let shown = Shown {
        ground: Ground::Black,
        ..Shown::default()
    };
    let size = Size::from((onto.width, onto.height));
    let placed = Some((readied.ready.as_slice(), onto));
    let (mut drawn, _) = composed::<GlesRenderer>(&mut frame, (1, shown, size), placed).unwrap();
    let _ = frame.finish().unwrap();
    drawn.read_an_app |= textures.read_an_app();
    (drawn, readied.left_out)
}

#[test]
fn a_frame_reads_an_app_only_when_a_picture_of_the_card_is_seen_in_it() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    let win = studio.window(&mut server);
    let (_, buffer) = studio.drew(door, false, WINDOW);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let seen = Onto::upright(200, 100);
    let beside = Onto::upright(60, 30);
    assert_eq!(
        reads_an_app(&mut gpu, &mut server, &mut kept, beside),
        (false, None)
    );
    assert_eq!(
        reads_an_app(&mut gpu, &mut server, &mut kept, seen),
        (true, None)
    );
    let shared = studio.painted(64, 32, GREEN);
    studio.gives(win.surface, shared);
    studio.settles(&mut server);
    assert_eq!(
        reads_an_app(&mut gpu, &mut server, &mut kept, seen),
        (false, None)
    );
}

#[test]
fn a_part_the_card_drew_beside_a_joined_corner_is_not_read() {
    for (at, wanted) in [((300, 0), false), ((70, 0), false), ((0, 0), true)] {
        let mut gpu = on_software();
        let mut server = offering(&gpu);
        let mut kept = Textures::default();
        let (mut studio, door) = studio(&mut server);
        let win = studio.window(&mut server);
        let near = studio.child(win.surface, 2, 2, false);
        let far = studio.child(win.surface, at.0, at.1, false);
        let small = Drew {
            width: 8,
            height: 8,
            ..WINDOW
        };
        let (_, drew) = studio.drew(door, false, small);
        studio.gives(far, drew);
        let blue = studio.painted(20, 20, BLUE);
        studio.gives(near, blue);
        let green = studio.painted(64, 32, GREEN);
        studio.gives(win.surface, green);
        studio.settles(&mut server);
        let (mut wm, heard) = Wm::binds(&mut server);
        let window = wm.made(&heard, managers::WINDOW)[0];
        wm.finish(&mut server, MANAGE_FINISH);
        wm.wire.send(window, 17, &words(&[10]));
        wm.finish(&mut server, RENDER_FINISH);
        assert_eq!(
            reads_an_app(&mut gpu, &mut server, &mut kept, Onto::upright(200, 100)),
            (wanted, None),
            "{at:?}"
        );
        assert_eq!(kept.corners().len(), 4);
        let mut none = Textures::without_corners();
        let (drawn, refused) =
            drawn_with(&mut gpu, &mut server, &mut none, Onto::upright(200, 100));
        assert_eq!(
            (drawn.read_an_app, drawn.pictures, refused),
            (wanted, if wanted { 3 } else { 2 }, None),
            "{at:?}"
        );
        assert!(none.corners().is_empty());
    }
}

#[test]
fn a_picture_the_card_refuses_is_not_read() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    let (mut studio, door) = studio(&mut server);
    let win = studio.window(&mut server);
    let (_, buffer) = studio.drew(door, false, WINDOW);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let pictures = server.pictures(Point { x: 0, y: 0 });
    let onto = Onto::upright(200, 100);
    let mut cpu = PixmanRenderer::new().unwrap();
    let (ready, refused) = imported(&mut cpu, &pictures, &mut Textures::default(), &onto);
    assert!(refused.is_some());
    let mut image = cpu
        .create_buffer(Fourcc::Argb8888, Size::<i32, Buffer>::from((200, 100)))
        .unwrap();
    let mut target = cpu.bind(&mut image).unwrap();
    let mut frame = cpu
        .render(
            &mut target,
            Size::<i32, Physical>::from((200, 100)),
            Transform::Normal,
        )
        .unwrap();
    let drawn = shows::<PixmanRenderer>(&mut frame, &ready, onto).unwrap();
    assert!(!drawn.read_an_app);
}

fn enlarged(studio: &mut Studio, server: &mut Server, door: u32) -> u32 {
    let viewporter = studio.desk.door(server, "wp_viewporter", 1);
    let win = studio.window(server);
    let view = studio.desk.wire.id();
    let part = [0, 0, 16 * 256, 8 * 256];
    studio
        .desk
        .wire
        .send(viewporter, 1, &words(&[view, win.surface]));
    studio.desk.wire.send(view, 1, &words(&part));
    studio.desk.wire.send(view, 2, &words(&[64, 32]));
    let (_, buffer) = studio.drew(door, false, WINDOW);
    studio.gives(win.surface, buffer);
    studio.settles(server);
    win.surface
}

#[test]
fn an_enlarged_part_is_read_once_when_its_copy_is_made() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    enlarged(&mut studio, &mut server, door);
    let onto = Onto::upright(200, 100);
    let mut frames = Vec::new();
    for _ in 0..3 {
        let (read, refused) = reads_an_app(&mut gpu, &mut server, &mut kept, onto);
        assert_eq!(refused, None);
        frames.push(read);
    }
    assert_eq!(frames, [true, false, false]);
}

#[test]
fn a_copy_made_for_a_frame_in_which_nothing_is_drawn_still_counts_as_read() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    let surface = enlarged(&mut studio, &mut server, door);
    let whole = Onto::upright(200, 100);
    let before = server.pictures(Point { x: 0, y: 0 });
    let (drawn, _) = drawn_from(&mut gpu, &before, &mut kept, whole);
    assert!(drawn.read_an_app);
    let (_, buffer) = studio.drew(door, false, WINDOW);
    let out_of_sight = words(&[40, 20, 8, 8]);
    studio.desk.wire.send(surface, 9, &out_of_sight);
    studio.gives(surface, buffer);
    studio.settles(&mut server);
    let pictures = server.pictures(Point { x: 0, y: 0 });
    let gist = |pictures| Gist::of(pictures, &whole);
    let only = gist(&pictures).changed_since(&gist(&before), &whole);
    assert_eq!(only, Some(Rectangle::default()));
    for read in [true, false] {
        let onto = Onto { only, ..whole };
        let (drawn, refused) = drawn_from(&mut gpu, &pictures, &mut kept, onto);
        assert_eq!(
            (drawn.read_an_app, drawn.pictures, refused),
            (read, 1, None)
        );
    }
}

fn on_a_stage(gpu: &Drawing, dress: impl FnOnce(&mut Studio, &mut Server, u32)) -> Stage {
    let (stage, _) = papered(|studio, server| {
        let formats = gpu.readable();
        let device = 0x1234;
        server
            .takes_card_pictures(Offer { device, formats })
            .unwrap();
        let door = studio.desk.door(server, LINUX_DMABUF, 5);
        dress(studio, server, door);
    });
    stage
}

fn a_small_part(x: i32, y: i32) -> Onto {
    Onto {
        only: Some(Rectangle::new((x, y).into(), (8, 8).into())),
        ..Onto::upright(200, 100)
    }
}

#[test]
fn a_part_is_drawn_whole_when_its_window_cannot_be_joined_after_all() {
    let mut gpu = on_software();
    let mut stage = on_a_stage(&gpu, |studio, server, door| {
        let win = studio.shows(server, 60, 40, GREEN);
        let child = studio.child(win.surface, 10, 10, false);
        let blue = studio.painted(20, 20, BLUE);
        studio.gives(child, blue);
        studio.desk.wire.send(win.surface, 6, &[]);
        enlarged(studio, server, door);
    });
    let (window, server) = (stage.window, &mut stage.server);
    stage.wm.wire.send(window, SET_OPACITY, &words(&[50, 50]));
    stage.wm.finish(server, RENDER_FINISH);
    let pictures = server.pictures(Point { x: 0, y: 0 });
    let onto = a_small_part(LEFT + 15, TOP + 15);
    let corner = Size::<i32, Physical>::from((8, 8));
    for (breaks, only) in [(false, onto.only), (true, None)] {
        let mut kept = Textures::default();
        let mut stranger = on_software();
        let mut made = || {
            let room = Size::<i32, Buffer>::from((corner.w, corner.h));
            let made = stranger.renderer().create_buffer(Fourcc::Abgr8888, room);
            made.unwrap()
        };
        let mut others: Vec<GlesTexture> = (0..400).map(|_| made()).collect();
        if breaks {
            kept.keeps_a_corner(others.pop().unwrap(), corner);
        }
        let elsewhere = Elsewhere::default();
        let readied = imported_beside(gpu.renderer(), &pictures, &elsewhere, &mut kept, &onto);
        assert!(readied.complete && readied.left_out.is_none());
        assert_eq!(readied.only, only);
        assert!(readied.ready.iter().any(Imported::was_read));
        assert_eq!(kept.edged(), 1);
    }
}

#[test]
fn a_blur_in_a_part_reads_what_lies_beside_that_part() {
    let mut gpu = on_software();
    let mut stage = on_a_stage(&gpu, |studio, server, door| {
        studio.shows(server, 60, 40, 0);
        let win = studio.window(server);
        let (_, buffer) = studio.drew(door, false, WINDOW);
        studio.gives(win.surface, buffer);
    });
    let window = stage.window;
    let beside = stage.wm.node(stage.windows[1]);
    let place = words(&[LEFT + 50, TOP].map(i32::cast_unsigned));
    stage.wm.wire.send(beside, SET_POSITION, &place);
    stage.wm.wire.send(window, SET_WALLPAPER_BLUR, &words(&[8]));
    let onto = a_small_part(LEFT + 40, TOP + 20);
    for real in [0, 1] {
        stage.wm.wire.send(window, SET_REAL_BLUR, &words(&[real]));
        stage.wm.finish(&mut stage.server, RENDER_FINISH);
        stage.next_round();
        let pictures = stage.server.pictures(Point { x: 0, y: 0 });
        let mut kept = Textures::default();
        let (drawn, refused) = drawn_from(&mut gpu, &pictures, &mut kept, onto);
        assert_eq!((drawn.real_blurs, refused), (real == 1, None));
        assert_eq!(drawn.read_an_app, real == 1);
    }
}

#[test]
fn an_enlarged_part_beside_the_screen_is_not_copied() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    enlarged(&mut studio, &mut server, door);
    let beside = Onto::upright(60, 30);
    let (read, refused) = reads_an_app(&mut gpu, &mut server, &mut kept, beside);
    assert_eq!((read, refused, kept.edged()), (false, None, 0));
    let (read, _) = reads_an_app(&mut gpu, &mut server, &mut kept, Onto::upright(200, 100));
    assert_eq!((read, kept.edged()), (true, 1));
}

#[test]
fn an_enlarged_part_of_a_workspace_out_of_sight_is_not_copied() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    enlarged(&mut studio, &mut server, door);
    let mut frames = Vec::new();
    for y in [110.0, 0.0, 0.0] {
        let mut pictures = server.pictures(Point { x: 0, y: 0 });
        for picture in &mut pictures {
            picture.is_cut_to(Rectangle::new((0.0, y).into(), (200.0, 100.0).into()));
        }
        let onto = Onto::upright(200, 100);
        let (drawn, refused) = drawn_from(&mut gpu, &pictures, &mut kept, onto);
        assert_eq!(refused, None);
        frames.push((drawn.read_an_app, drawn.pictures, kept.edged()));
    }
    assert_eq!(frames, [(false, 0, 0), (true, 1, 1), (false, 1, 1)]);
}

#[test]
fn a_copy_that_fails_before_it_reads_says_so() {
    let mut gpu = on_software();
    let renderer = gpu.renderer();
    let texture = renderer
        .import_memory(&[0; 64], Fourcc::Argb8888, Size::from((4, 4)), false)
        .unwrap();
    let part = |side: i32| Rectangle::from_size(Size::<i32, Buffer>::from((side, side)));
    let mut read = false;
    assert!(renderer.edged(&texture, part(5), &mut read).is_err());
    assert!(!read);
    assert!(renderer.edged(&texture, part(4), &mut read).is_ok());
    assert!(read);
}

#[test]
fn pictures_tried_and_thrown_away_while_nothing_is_drawn_leave_no_texture() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    for _ in 0..3 {
        let (plan, _) = studio.drew(door, true, WINDOW);
        studio.desk.wire.read(&mut server);
        let mut name = 0;
        server.answers_card_pictures(|picture| {
            name = gpu.renderer().taken_over(picture).unwrap().tex_id();
            true
        });
        assert!(gpu.has_texture(name));
        let told = studio.desk.wire.read(&mut server);
        assert_eq!(answers(&told), [(plan, 0)]);
        let made = super::wire::word(&told, 8);
        server.tries_card_pictures(Some((gpu.renderer(), &mut kept)));
        assert!(gpu.has_texture(name), "the app still has the picture");
        studio.desk.wire.send(made, 0, &[]);
        studio.desk.wire.read(&mut server);
        server.tries_card_pictures(Some((gpu.renderer(), &mut kept)));
        assert!(!gpu.has_texture(name));
    }
}

#[test]
fn a_picture_drawn_before_a_pause_is_given_back_when_its_app_goes_during_it() {
    let mut gpu = on_software();
    let mut server = offering(&gpu);
    let mut kept = Textures::default();
    let (mut studio, door) = studio(&mut server);
    let mut other = Studio::new(&mut server);
    other.shows(&mut server, 20, 10, GREEN);
    enlarged(&mut studio, &mut server, door);
    other.settles(&mut server);
    let _ = by_the_gpu(&mut gpu, &mut server, &mut kept);
    let names = |kept: &Textures<GlesTexture>| -> Vec<u32> {
        kept.all().iter().map(|texture| texture.tex_id()).collect()
    };
    let before = names(&kept);
    assert_eq!((kept.len(), before.len()), (2, 3));
    server.tries_card_pictures(Some((gpu.renderer(), &mut kept)));
    assert_eq!(names(&kept).len(), 3);
    drop(studio);
    stay(&mut server, 1, "after the app went");
    server.tries_card_pictures(Some((gpu.renderer(), &mut kept)));
    let after = names(&kept);
    assert_eq!((kept.len(), after.len()), (1, 1));
    let alive: Vec<u32> = before
        .into_iter()
        .filter(|name| gpu.has_texture(*name))
        .collect();
    assert_eq!(alive, after);
}

#[test]
fn without_the_card_every_question_is_refused() {
    let gpu = on_software();
    let mut server = offering(&gpu);
    let (mut studio, door) = studio(&mut server);
    let (plan, _) = studio.drew(door, true, WINDOW);
    studio.desk.wire.read(&mut server);
    server.tries_card_pictures(None::<(&mut GlesRenderer, &mut Textures<GlesTexture>)>);
    let told = studio.desk.wire.read(&mut server);
    assert_eq!(answers(&told), [(plan, 1)]);
}

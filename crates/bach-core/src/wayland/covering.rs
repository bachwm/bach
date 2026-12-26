use std::os::fd::AsFd;

use rustix::fs::{MemfdFlags, memfd_create};
use rustix::io::pwrite;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, ExportMem, Frame, Offscreen};
use smithay::reexports::pixman::Image;
use smithay::utils::{Buffer, Physical, Rectangle, Size as Sides, Transform};

use super::drawing::{ARGB, Onscreen, Studio, on_software};
use super::edged::Edges;
use super::locking::{Locker, locking, spot};
use super::rounding::channels;
use super::sharp::{sized, view};
use super::wire::{Desk, words};
use super::*;
use crate::backend::{Ground, Shown, composed};
use crate::padlock::{Help, Mark, Reached, Take};

const WIDE: i32 = 1280;
const HIGH: i32 = 720;
const BODY: (i32, i32, i32, i32) = (620, 374, 1, 1);
const ARROW: (i32, i32, i32, i32) = (642, 376, 1, 1);
const HALF_GREEN: u32 = 0x8000_8000;

const BLACK: [i32; 3] = [0, 0, 0];
const WHITE: [i32; 3] = [255, 255, 255];
const PADLOCK: [i32; 3] = [204, 214, 245];

fn screen() -> Server {
    let mut server = locking();
    server.pointer_to(640.0, 370.0);
    server
}

pub(super) fn painted(desk: &mut Desk, color: u32) -> u32 {
    let file = memfd_create("covering", MemfdFlags::CLOEXEC).unwrap();
    let pixels = color.to_le_bytes().repeat(16);
    assert_eq!(pwrite(&file, &pixels, 0).unwrap(), pixels.len());
    let (pool, shm) = (desk.wire.id(), desk.shm);
    desk.wire
        .send_file(shm, 0, &words(&[pool, 64]), file.as_fd());
    let buffer = desk.wire.id();
    desk.wire
        .send(pool, 0, &words(&[buffer, 0, 4, 4, 16, ARGB]));
    buffer
}

pub(super) fn covers(locker: &mut Locker, server: &mut Server, color: u32) {
    let output = locker.output;
    let (face, surface, serials) = locker.face(server, output);
    let easel = &mut locker.hand.app.easel;
    let look = view(&mut easel.desk, server, surface);
    sized(&mut easel.desk, look, WIDE, HIGH);
    easel.desk.wire.send(face, 1, &words(&[serials[0]]));
    let picture = painted(&mut easel.desk, color);
    easel.gives(surface, picture);
    locker.hand.heard(server);
}

pub(super) struct Composed {
    pub(super) drawn: Drawn,
    mark: Mark,
    pub(super) seen: Onscreen,
}

impl Composed {
    fn is(&self, pictures: usize, mark: Mark, body: [i32; 3]) {
        assert_eq!((self.drawn.pictures, self.mark), (pictures, mark));
        for (seen, wanted) in channels(self.seen.at(BODY)).into_iter().zip(body) {
            assert!(seen.abs_diff(wanted) <= 1, "{seen} and not {wanted}");
        }
        assert_eq!(channels(self.seen.at(ARROW)), WHITE);
    }
}

fn composed_by<R, B>(renderer: &mut R, server: &mut Server, said: (u8, Option<Help>)) -> Composed
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let (mut pictures, _) = server.shown_beside(spot());
    pictures.extend(server.pointer(spot().at, 1.0));
    composed_of(renderer, &pictures, (WIDE, HIGH), said)
}

pub(super) fn composed_of<R, B>(
    renderer: &mut R,
    pictures: &[Picture],
    (wide, high): (i32, i32),
    (padlock, help): (u8, Option<Help>),
) -> Composed
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let onto = Onto::upright(wide, high);
    let (ready, refused) = imported(renderer, pictures, &mut Textures::default(), &onto);
    assert_eq!((ready.len(), refused), (pictures.len(), None));
    let size = Sides::<i32, Physical>::from((wide, high));
    let room = Sides::<i32, Buffer>::from((wide, high));
    let mut image: B = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let mut target = renderer.bind(&mut image).unwrap();
    let mut frame = renderer
        .render(&mut target, size, Transform::Normal)
        .unwrap();
    let shown = Shown {
        ground: Ground::Black,
        padlock,
        help,
        ..Shown::default()
    };
    let (drawn, mark) = composed::<R>(&mut frame, (1, shown, size), Some((&ready, onto))).unwrap();
    let _ = frame.finish().unwrap();
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(room), Fourcc::Abgr8888)
        .unwrap();
    let pixels = renderer.map_texture(&mapping).unwrap().to_vec();
    Composed {
        drawn,
        mark,
        seen: Onscreen::of(pixels, wide),
    }
}

fn by_the_cpu(server: &mut Server, padlock: u8) -> Composed {
    let mut cpu = PixmanRenderer::new().unwrap();
    composed_by::<_, Image<'static, 'static>>(&mut cpu, server, (padlock, None))
}

fn by_both(server: &mut Server, padlock: u8) -> [Composed; 2] {
    let mut gpu = on_software();
    [
        by_the_cpu(server, padlock),
        composed_by::<_, GlesTexture>(gpu.renderer(), server, (padlock, None)),
    ]
}

#[test]
fn a_locked_screen_with_nothing_to_show_has_the_padlock_under_the_pointer() {
    let mut server = screen();
    let mut studio = Studio::new(&mut server);
    studio.shows(&mut server, 1280, 100, HALF_GREEN);
    studio.settles(&mut server);
    assert!(server.locks());
    for composed in by_both(&mut server, 0) {
        composed.is(0, Mark::None, BLACK);
    }
    for composed in by_both(&mut server, 255) {
        composed.is(0, Mark::Padlock, PADLOCK);
    }
}

#[test]
fn both_renderers_write_the_same_lines_and_only_where_no_lock_program_draws() {
    let mut server = screen();
    let mut locker = Locker::new(&mut server, "covering-helped");
    server.lock_shown();
    let help = Help {
        take: Take::Another,
        reached: Reached::OnAConsole,
    };
    let said = (255, Some(help));
    let composed = |server: &mut Server| {
        let mut cpu = PixmanRenderer::new().unwrap();
        let mut gpu = on_software();
        [
            composed_by::<_, Image<'static, 'static>>(&mut cpu, server, said),
            composed_by::<_, GlesTexture>(gpu.renderer(), server, said),
        ]
    };
    let both = composed(&mut server);
    for composed in &both {
        composed.is(0, Mark::WithHelp, PADLOCK);
    }
    let [cpu, gpu] = both;
    let mut lit = 0;
    for y in HIGH / 2 + 60..HIGH {
        for x in 0..WIDE {
            let seen = [&cpu, &gpu].map(|composed| channels(composed.seen.at((x, y, 1, 1))));
            let apart = seen[0].iter().zip(seen[1]).map(|(a, b)| a.abs_diff(b));
            assert!(apart.max().unwrap() <= 1, "{x},{y}: {seen:?}");
            lit += i32::from(seen[0] != BLACK);
        }
    }
    assert!((3_000..40_000).contains(&lit), "{lit}");
    covers(&mut locker, &mut server, HALF_GREEN);
    for composed in composed(&mut server) {
        composed.is(1, Mark::None, [0, 128, 0]);
    }
}

#[test]
fn the_padlock_never_shines_through_a_see_through_picture_of_a_lock_program() {
    let mut server = screen();
    let mut locker = Locker::new(&mut server, "covering-locker");
    server.lock_shown();
    for composed in by_both(&mut server, 255) {
        composed.is(0, Mark::Padlock, PADLOCK);
    }
    covers(&mut locker, &mut server, HALF_GREEN);
    for composed in by_both(&mut server, 255) {
        assert_eq!(composed.drawn.refused, None);
        composed.is(1, Mark::None, [0, 128, 0]);
    }
}

#[test]
fn a_frame_whose_picture_is_refused_has_the_padlock_and_the_first_one_drawn_has_none() {
    let mut server = screen();
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 100, 100, HALF_GREEN);
    let look = view(&mut studio.desk, &mut server, win.surface);
    for (sides, pictures, mark, body) in [
        ((i32::MAX, i32::MAX), 0, Mark::Padlock, PADLOCK),
        ((WIDE, HIGH), 1, Mark::None, [0, 128, 0]),
    ] {
        sized(&mut studio.desk, look, sides.0, sides.1);
        studio.desk.wire.send(win.surface, 6, &[]);
        studio.settles(&mut server);
        let composed = by_the_cpu(&mut server, 255);
        assert_eq!(composed.drawn.refused.is_some(), pictures == 0);
        composed.is(pictures, mark, body);
    }
}

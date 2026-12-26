use std::os::fd::{AsFd, OwnedFd};

use bach_model::{PlaceId, Point, Size, Spot, Turn};
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use rustix::io::pwrite;
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::GlesTexture;
use smithay::backend::renderer::pixman::PixmanRenderer;
use smithay::backend::renderer::{Bind, Color32F, ExportMem, Frame, Offscreen};
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::protocol::wl_output::Transform as Turned;
use smithay::utils::{Rectangle, Transform};

use super::edged::Edges;
use super::lifecycle::server;
use super::wire::{Desk, bind, desk, word, words};
use super::*;
use crate::backend::gpu::Drawing;
pub(super) use crate::backend::gpu::on_software_with;
use crate::backend::{Ground, Shown, composed};
use crate::counter;
use crate::padlock::Mark;

const ROOM: u32 = 512 * 1024;
const WIDE: u32 = 200;
const HIGH: u32 = 100;

pub(super) const ARGB: u32 = 0;
pub(super) const XRGB: u32 = 1;

pub(super) const RED: u32 = 0xffff_0000;
pub(super) const GREEN: u32 = 0xff00_ff00;
pub(super) const BLUE: u32 = 0xff00_00ff;
pub(super) const YELLOW: u32 = 0xffff_ff00;

pub(super) struct Studio {
    pub(super) desk: Desk,
    shell: u32,
    tree: u32,
    pool: u32,
    file: OwnedFd,
    used: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Drew {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: u32,
    pub(super) format: Fourcc,
    pub(super) color: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Win {
    pub(super) surface: u32,
    pub(super) xdg: u32,
}

pub(super) type Events = Vec<(u32, u32, Vec<u8>)>;

pub(super) fn events(bytes: &[u8]) -> Events {
    let (mut at, mut all) = (0, Vec::new());
    while at + 8 <= bytes.len() {
        let header = word(bytes, at + 4);
        let size = (header >> 16) as usize;
        if size < 8 || at + size > bytes.len() {
            break;
        }
        all.push((
            word(bytes, at),
            header & 0xffff,
            bytes[at + 8..at + size].to_vec(),
        ));
        at += size;
    }
    all
}

impl Studio {
    pub(super) fn new(server: &mut Server) -> Studio {
        let mut desk = desk(server);
        let shell = desk.wire.id();
        let door = bind(desk.names.3, "xdg_wm_base", 5, shell);
        desk.wire.send(desk.registry, 0, &door);
        let tree = desk.wire.id();
        let door = bind(desk.names.2, "wl_subcompositor", 1, tree);
        desk.wire.send(desk.registry, 0, &door);
        let file = memfd_create("drawing", MemfdFlags::CLOEXEC).unwrap();
        ftruncate(&file, u64::from(ROOM)).unwrap();
        let pool = desk.wire.id();
        let shm = desk.shm;
        desk.wire
            .send_file(shm, 0, &words(&[pool, ROOM]), file.as_fd());
        Studio {
            desk,
            shell,
            tree,
            pool,
            file,
            used: 0,
        }
    }

    pub(super) fn painted(&mut self, width: u32, height: u32, color: u32) -> u32 {
        self.laid_out(width, height, width * 4, ARGB, color)
    }

    pub(super) fn laid_out(
        &mut self,
        width: u32,
        height: u32,
        stride: u32,
        format: u32,
        color: u32,
    ) -> u32 {
        let offset = self.used;
        self.used += stride * height;
        assert!(self.used <= ROOM);
        self.paints(offset, stride / 4, height, color);
        let buffer = self.desk.wire.id();
        self.desk.wire.send(
            self.pool,
            0,
            &words(&[buffer, offset, width, height, stride, format]),
        );
        buffer
    }

    pub(super) fn drew(&mut self, door: u32, asks: bool, drawn: Drew) -> (u32, u32) {
        let Drew {
            width,
            height,
            stride,
            format,
            color,
        } = drawn;
        let offset = self.used;
        self.used += stride * height;
        assert!(self.used <= ROOM);
        self.paints(offset, stride / 4, height, color);
        let plan = self.desk.wire.id();
        self.desk.wire.send(door, 1, &words(&[plan]));
        let plane = words(&[0, offset, stride, 0, 0]);
        self.desk.wire.send_file(plan, 1, &plane, self.file.as_fd());
        if asks {
            let asked = words(&[width, height, format as u32, 0]);
            self.desk.wire.send(plan, 2, &asked);
            return (plan, 0);
        }
        let buffer = self.desk.wire.id();
        let made = words(&[buffer, width, height, format as u32, 0]);
        self.desk.wire.send(plan, 3, &made);
        self.desk.wire.send(plan, 0, &[]);
        (plan, buffer)
    }

    fn paints(&self, offset: u32, width: u32, height: u32, color: u32) {
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|_| color.to_le_bytes())
            .collect();
        pwrite(&self.file, &pixels, u64::from(offset)).unwrap();
    }

    pub(super) fn stains_last(&self, area: [u32; 4], row: u32, rows: u32, color: u32) {
        let [x, y, width, height] = area;
        let begins = self.used - row * rows * 4;
        for line in y..y + height {
            self.paints(begins + (line * row + x) * 4, width, 1, color);
        }
    }

    pub(super) fn placed(&mut self, width: u32, height: u32) -> (u32, u32) {
        let buffer = self.painted(width, height, 0);
        (buffer, self.used - width * height * 4)
    }

    pub(super) fn writes(&self, offset: u32, pixels: &[u32]) {
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|pixel| pixel.to_le_bytes())
            .collect();
        pwrite(&self.file, &bytes, u64::from(offset)).unwrap();
    }

    pub(super) fn holds(&self, (width, height): (i32, i32)) -> Onscreen {
        let bytes = (width * height * 4).cast_unsigned();
        let mut pixels = vec![0; bytes as usize];
        rustix::io::pread(&self.file, &mut pixels, u64::from(self.used - bytes)).unwrap();
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Onscreen::of(pixels, width)
    }

    pub(super) fn paints_over_all(&self, color: u32) {
        self.paints(0, self.used / 4, 1, color);
    }

    fn destroy(&mut self, object: u32) {
        self.desk.wire.send(object, 0, &[]);
    }

    pub(super) fn surface(&mut self) -> u32 {
        let surface = self.desk.wire.id();
        self.desk
            .wire
            .send(self.desk.compositor, 0, &words(&[surface]));
        surface
    }

    pub(super) fn gives(&mut self, surface: u32, buffer: u32) {
        self.desk.wire.send(surface, 1, &words(&[buffer, 0, 0]));
        self.desk.wire.send(surface, 6, &[]);
    }

    pub(super) fn answered(&mut self, server: &mut Server, xdg: u32) {
        let serials = self.serials(server, xdg);
        let serial = serials.first().expect("a first answer");
        self.desk.wire.send(xdg, 4, &words(&[*serial]));
    }

    pub(super) fn serials(&mut self, server: &mut Server, xdg: u32) -> Vec<u32> {
        events(&self.desk.wire.read(server))
            .into_iter()
            .filter(|(from, opcode, _)| *from == xdg && *opcode == 0)
            .map(|(_, _, body)| word(&body, 0))
            .collect()
    }

    pub(super) fn window(&mut self, server: &mut Server) -> Win {
        let surface = self.surface();
        let xdg = self.desk.wire.id();
        self.desk.wire.send(self.shell, 2, &words(&[xdg, surface]));
        let top = self.desk.wire.id();
        self.desk.wire.send(xdg, 1, &words(&[top]));
        self.desk.wire.send(surface, 6, &[]);
        self.answered(server, xdg);
        Win { surface, xdg }
    }

    pub(super) fn shows(
        &mut self,
        server: &mut Server,
        width: u32,
        height: u32,
        color: u32,
    ) -> Win {
        let win = self.window(server);
        let buffer = self.painted(width, height, color);
        self.gives(win.surface, buffer);
        win
    }

    pub(super) fn child(&mut self, parent: u32, x: i32, y: i32, below: bool) -> u32 {
        let surface = self.surface();
        self.joins((surface, parent), x, y, below);
        surface
    }

    pub(super) fn joins(&mut self, (surface, parent): (u32, u32), x: i32, y: i32, below: bool) {
        let role = self.desk.wire.id();
        self.desk
            .wire
            .send(self.tree, 1, &words(&[role, surface, parent]));
        self.desk
            .wire
            .send(role, 1, &words(&[x.cast_unsigned(), y.cast_unsigned()]));
        if below {
            self.desk.wire.send(role, 3, &words(&[parent]));
        }
    }

    pub(super) fn menu(
        &mut self,
        server: &mut Server,
        parent: Win,
        width: u32,
        height: u32,
    ) -> Win {
        let positioner = self.desk.wire.id();
        self.desk.wire.send(self.shell, 1, &words(&[positioner]));
        self.desk.wire.send(positioner, 1, &words(&[width, height]));
        self.desk.wire.send(positioner, 2, &words(&[0, 0, 20, 10]));
        let surface = self.surface();
        let xdg = self.desk.wire.id();
        self.desk.wire.send(self.shell, 2, &words(&[xdg, surface]));
        let popup = self.desk.wire.id();
        self.desk
            .wire
            .send(xdg, 2, &words(&[popup, parent.xdg, positioner]));
        self.desk.wire.send(surface, 6, &[]);
        self.answered(server, xdg);
        Win { surface, xdg }
    }

    pub(super) fn frames(&mut self, win: Win, frame: [u32; 4]) {
        self.desk.wire.send(win.xdg, 3, &words(&frame));
    }

    pub(super) fn asks_another_size(&mut self, menu: Win, width: u32, height: u32) {
        let positioner = self.desk.wire.id();
        self.desk.wire.send(self.shell, 1, &words(&[positioner]));
        self.desk.wire.send(positioner, 1, &words(&[width, height]));
        self.desk.wire.send(positioner, 2, &words(&[0, 0, 20, 10]));
        let popup = menu.xdg + 1;
        self.desk.wire.send(popup, 2, &words(&[positioner, 1]));
    }

    pub(super) fn settles(&mut self, server: &mut Server) {
        assert!(super::wire::answered(&mut self.desk.wire, server));
        assert_eq!(server.said(), Vec::<String>::new());
    }
}

pub(super) fn screen(server: &mut Server) {
    server.screens(&[Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: WIDE,
            height: HIGH,
        },
    }]);
}

#[derive(PartialEq)]
pub(super) struct Seen(Vec<u8>);

impl Seen {
    pub(super) fn at(&self, x: u32, y: u32) -> u32 {
        let at = ((y * WIDE + x) * 4) as usize;
        let [red, green, blue, alpha] = self.0[at..at + 4].try_into().unwrap();
        u32::from_be_bytes([alpha, red, green, blue])
    }
}

fn drawn<R, B>(renderer: &mut R, server: &mut Server, textures: &mut Textures<R::TextureId>) -> Seen
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    pictured(renderer, &server.pictures(Point { x: 0, y: 0 }), textures)
}

fn pictured<R, B>(
    renderer: &mut R,
    pictures: &[Picture],
    textures: &mut Textures<R::TextureId>,
) -> Seen
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let size =
        smithay::utils::Size::<i32, smithay::utils::Physical>::from((WIDE as i32, HIGH as i32));
    let room =
        smithay::utils::Size::<i32, smithay::utils::Buffer>::from((WIDE as i32, HIGH as i32));
    let mut texture: B = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let onto = Onto::upright(WIDE as i32, HIGH as i32);
    let (imported, failed) = imported(renderer, pictures, textures, &onto);
    assert_eq!(failed, None);
    let mut target = renderer.bind(&mut texture).unwrap();
    {
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .unwrap();
        frame
            .clear(Color32F::BLACK, &[Rectangle::from_size(size)])
            .unwrap();
        shows::<R>(&mut frame, &imported, onto).unwrap();
        let _ = frame.finish().unwrap();
    }
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(room), Fourcc::Abgr8888)
        .unwrap();
    Seen(renderer.map_texture(&mapping).unwrap().to_vec())
}

pub(super) fn by_the_cpu(server: &mut Server) -> Seen {
    drawn::<_, Image<'static, 'static>>(
        &mut PixmanRenderer::new().unwrap(),
        server,
        &mut Textures::default(),
    )
}

#[test]
fn a_window_is_drawn_where_the_rules_stand_it() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    studio.shows(&mut server, 20, 10, RED);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(90, 45), RED);
    assert_eq!(seen.at(109, 54), RED);
    assert_eq!(seen.at(89, 45) & 0x00ff_ffff, 0);
    assert_eq!(seen.at(110, 54) & 0x00ff_ffff, 0);
    assert_eq!(seen.at(90, 44) & 0x00ff_ffff, 0);
}

fn dark(seen: &Seen, x: u32, y: u32) -> bool {
    seen.at(x, y) & 0x00ff_ffff == 0
}

#[test]
fn a_window_s_frame_stands_where_the_rules_say_and_its_shadow_around_it() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    studio.desk.wire.send(win.xdg, 3, &words(&[5, 5, 20, 10]));
    let buffer = studio.painted(30, 20, RED);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(85, 40), RED);
    assert_eq!(seen.at(114, 59), RED);
    assert!(dark(&seen, 84, 40));
    assert!(dark(&seen, 115, 59));
    assert!(dark(&seen, 85, 39));
    assert!(dark(&seen, 114, 60));
}

#[test]
fn a_picture_of_scale_two_is_drawn_at_half_its_size() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    studio.desk.wire.send(win.surface, 8, &words(&[2]));
    let buffer = studio.painted(40, 20, RED);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(90, 45), RED);
    assert_eq!(seen.at(109, 54), RED);
    assert!(dark(&seen, 110, 54));
    assert!(dark(&seen, 109, 55));
}

#[test]
fn subsurfaces_are_drawn_at_their_offset_above_or_below_their_parent() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let above = studio.child(win.surface, 2, 3, false);
    let green = studio.painted(4, 4, GREEN);
    studio.gives(above, green);
    let below = studio.child(win.surface, 18, -2, true);
    let blue = studio.painted(4, 4, BLUE);
    studio.gives(below, blue);
    let inner = studio.child(above, 1, 1, false);
    let yellow = studio.painted(1, 1, YELLOW);
    studio.gives(inner, yellow);
    studio.desk.wire.send(above, 6, &[]);
    let red = studio.painted(20, 10, RED);
    studio.gives(win.surface, red);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(93, 49), YELLOW);
    assert_eq!(seen.at(94, 49), GREEN);
    assert_eq!(seen.at(92, 48), GREEN);
    assert_eq!(seen.at(95, 51), GREEN);
    assert_eq!(seen.at(96, 51), RED);
    assert_eq!(seen.at(108, 45), RED);
    assert_eq!(seen.at(108, 44), BLUE);
    assert_eq!(seen.at(111, 46), BLUE);
    assert!(dark(&seen, 112, 46));
}

#[test]
fn a_subsurface_whose_parent_shows_nothing_is_not_drawn() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 20, 10, RED);
    let middle = studio.child(win.surface, 0, 0, false);
    let inner = studio.child(middle, 2, 2, false);
    let green = studio.painted(4, 4, GREEN);
    studio.gives(inner, green);
    studio.desk.wire.send(middle, 6, &[]);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(92, 47), RED);
}

#[test]
fn a_window_opened_later_is_drawn_above_and_a_menu_above_its_window() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    studio.shows(&mut server, 20, 10, RED);
    let later = studio.shows(&mut server, 20, 10, BLUE);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(90, 45), BLUE);
    assert_eq!(seen.at(109, 54), BLUE);
    let menu = studio.menu(&mut server, later, 6, 4);
    studio.desk.wire.send(menu.xdg, 3, &words(&[1, 2, 6, 4]));
    let yellow = studio.painted(8, 8, YELLOW);
    studio.gives(menu.surface, yellow);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(96, 46), YELLOW);
    assert_eq!(seen.at(103, 53), YELLOW);
    assert_eq!(seen.at(95, 46), BLUE);
    assert_eq!(seen.at(104, 53), BLUE);
    assert_eq!(seen.at(96, 45), BLUE);
    assert_eq!(seen.at(103, 54), BLUE);
}

#[test]
fn a_screen_away_from_the_corner_of_the_desktop_draws_from_its_own_corner() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    studio.shows(&mut server, 20, 10, RED);
    studio.settles(&mut server);
    let pictures = server.pictures(Point { x: 80, y: 40 });
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].at, (10, 5).into());
}

pub(super) fn on_software() -> Drawing {
    on_software_with(super::rounds_corners)
}

pub(super) fn by_the_gpu(
    gpu: &mut Drawing,
    server: &mut Server,
    textures: &mut Textures<GlesTexture>,
) -> Seen {
    pictured_by_the_gpu(gpu, &server.pictures(Point { x: 0, y: 0 }), textures)
}

pub(super) fn pictured_by_the_gpu(
    gpu: &mut Drawing,
    pictures: &[Picture],
    textures: &mut Textures<GlesTexture>,
) -> Seen {
    pictured::<_, GlesTexture>(gpu.renderer(), pictures, textures)
}

#[test]
fn a_picture_painted_anew_into_the_same_buffer_is_drawn_anew_by_the_gpu() {
    let mut server = server();
    screen(&mut server);
    let mut gpu = on_software();
    let mut kept = Textures::default();
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let buffer = studio.painted(20, 10, RED);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    assert_eq!(by_the_gpu(&mut gpu, &mut server, &mut kept).at(95, 50), RED);
    assert_eq!(by_the_gpu(&mut gpu, &mut server, &mut kept).at(95, 50), RED);
    studio.paints(0, 20, 10, GREEN);
    assert_eq!(by_the_gpu(&mut gpu, &mut server, &mut kept).at(95, 50), RED);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    assert_eq!(
        by_the_gpu(&mut gpu, &mut server, &mut kept).at(95, 50),
        GREEN
    );
    let other = studio.painted(20, 10, BLUE);
    studio.gives(win.surface, other);
    studio.settles(&mut server);
    assert_eq!(
        by_the_gpu(&mut gpu, &mut server, &mut kept).at(95, 50),
        BLUE
    );
}

#[test]
fn a_picture_keeps_its_number_until_the_app_gives_another() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 20, 10, RED);
    studio.settles(&mut server);
    let given = |server: &Server| -> Vec<u64> {
        server
            .pictures(Point { x: 0, y: 0 })
            .iter()
            .map(|picture| picture.given)
            .collect()
    };
    let first = given(&server);
    assert_eq!(first.len(), 1);
    assert_eq!(given(&server), first);
    assert_eq!(server.pictures(Point { x: 80, y: 40 }).len(), 1);
    assert_eq!(given(&server), first);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(given(&server), first);
    let other = studio.painted(20, 10, BLUE);
    studio.gives(win.surface, other);
    studio.settles(&mut server);
    let second = given(&server);
    assert_eq!(second.len(), 1);
    assert_ne!(second, first);
    let again = studio.painted(20, 10, RED);
    studio.gives(win.surface, again);
    studio.desk.wire.send(win.surface, 1, &words(&[0, 0, 0]));
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert!(server.given.is_empty());
    assert!(given(&server).is_empty());
}

#[test]
fn a_picture_given_while_another_renderer_drew_is_drawn_anew_by_each() {
    let mut server = server();
    screen(&mut server);
    let mut first = PixmanRenderer::new().unwrap();
    let mut second = PixmanRenderer::new().unwrap();
    let (mut kept_first, mut kept_second) = (Textures::default(), Textures::default());
    let mut studio = Studio::new(&mut server);
    let win = studio.shows(&mut server, 20, 10, RED);
    studio.settles(&mut server);
    fn by(
        renderer: &mut PixmanRenderer,
        server: &mut Server,
        kept: &mut Textures<smithay::backend::renderer::pixman::PixmanTexture>,
    ) -> Seen {
        drawn::<_, Image<'static, 'static>>(renderer, server, kept)
    }
    assert_eq!(
        by(&mut first, &mut server, &mut kept_first).at(100, 50),
        RED
    );
    assert_eq!(
        by(&mut second, &mut server, &mut kept_second).at(100, 50),
        RED
    );
    let blue = studio.painted(20, 10, BLUE);
    studio.gives(win.surface, blue);
    studio.settles(&mut server);
    assert_eq!(
        by(&mut second, &mut server, &mut kept_second).at(100, 50),
        BLUE
    );
    assert_eq!(
        by(&mut first, &mut server, &mut kept_first).at(100, 50),
        BLUE
    );
}

#[test]
fn a_turned_picture_is_drawn_turned_back() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    studio.desk.wire.send(win.surface, 7, &words(&[1]));
    let buffer = studio.painted(10, 20, RED);
    studio.paints(10 * 10 * 4, 10, 10, BLUE);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let seen = by_the_cpu(&mut server);
    assert_eq!(seen.at(91, 50), BLUE);
    assert_eq!(seen.at(108, 50), RED);
    assert!(dark(&seen, 110, 50));
    assert!(dark(&seen, 100, 55));
}

#[test]
fn textures_are_kept_only_for_pictures_still_drawn() {
    let mut server = server();
    screen(&mut server);
    let mut renderer = PixmanRenderer::new().unwrap();
    let mut kept = Textures::default();
    let mut studio = Studio::new(&mut server);
    let first = studio.shows(&mut server, 20, 10, RED);
    let second = studio.shows(&mut server, 30, 10, BLUE);
    let child = studio.child(second.surface, 0, 0, false);
    let green = studio.painted(2, 2, GREEN);
    studio.gives(child, green);
    studio.desk.wire.send(second.surface, 6, &[]);
    studio.settles(&mut server);
    let _ = drawn::<_, Image<'static, 'static>>(&mut renderer, &mut server, &mut kept);
    assert_eq!(kept.len(), 3);
    studio.desk.wire.send(first.surface, 1, &words(&[0, 0, 0]));
    studio.desk.wire.send(first.surface, 6, &[]);
    studio.settles(&mut server);
    let seen = drawn::<_, Image<'static, 'static>>(&mut renderer, &mut server, &mut kept);
    assert_eq!(kept.len(), 2);
    assert_eq!(seen.at(85, 45), GREEN);
    assert_eq!(seen.at(87, 45), BLUE);
    assert!(dark(&seen, 87, 44));
    studio.destroy(child);
    studio.desk.wire.send(second.surface, 6, &[]);
    studio.settles(&mut server);
    let _ = drawn::<_, Image<'static, 'static>>(&mut renderer, &mut server, &mut kept);
    assert_eq!(kept.len(), 1);
}

#[test]
fn a_part_that_turns_from_opaque_to_see_through_at_the_same_size_shows_what_lies_below() {
    let mut server = server();
    screen(&mut server);
    let mut gpu = on_software();
    let mut kept = Textures::default();
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let part = studio.child(win.surface, 0, 0, false);
    let opaque = studio.laid_out(4, 4, 16, XRGB, BLUE);
    studio.gives(part, opaque);
    let red = studio.painted(20, 10, RED);
    studio.gives(win.surface, red);
    studio.settles(&mut server);
    assert_eq!(
        by_the_gpu(&mut gpu, &mut server, &mut kept).at(91, 46),
        BLUE
    );
    let clear = studio.laid_out(4, 4, 16, ARGB, 0);
    studio.gives(part, clear);
    studio.desk.wire.send(win.surface, 6, &[]);
    studio.settles(&mut server);
    assert_eq!(by_the_gpu(&mut gpu, &mut server, &mut kept).at(91, 46), RED);
}

#[test]
fn a_picture_whose_rows_are_not_whole_pixels_apart_is_left_out_and_tried_once() {
    let mut server = server();
    screen(&mut server);
    let mut renderer = PixmanRenderer::new().unwrap();
    let mut kept = Textures::default();
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let padded = studio.laid_out(20, 10, 82, ARGB, RED);
    studio.gives(win.surface, padded);
    studio.settles(&mut server);
    let tried = |renderer: &mut PixmanRenderer, server: &mut Server, kept: &mut Textures<_>| {
        let pictures = server.pictures(Point { x: 0, y: 0 });
        let (ready, failed) = imported(renderer, &pictures, kept, &Onto::upright(200, 100));
        (pictures.len(), ready.len(), failed)
    };
    assert_eq!(
        tried(&mut renderer, &mut server, &mut kept),
        (
            1,
            0,
            Some(
                "an app gave a picture whose rows are not a whole number of pixels (4 bytes) apart"
                    .to_string()
            )
        )
    );
    assert_eq!(tried(&mut renderer, &mut server, &mut kept), (1, 0, None));
    assert_eq!(kept.len(), 1);
    let even = studio.painted(20, 10, BLUE);
    studio.gives(win.surface, even);
    studio.settles(&mut server);
    assert_eq!(tried(&mut renderer, &mut server, &mut kept), (1, 1, None));
}

#[test]
fn a_canvas_draws_the_windows_and_tells_the_first_picture_it_cannot_draw_once() {
    let mut server = server();
    screen(&mut server);
    let mut canvas = Canvas::new(WIDE, HIGH).unwrap();
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let picture = studio.painted(20, 10, RED);
    studio.gives(win.surface, picture);
    studio.settles(&mut server);
    assert_eq!(canvas.draw(&mut server, Point { x: 0, y: 0 }), Ok(None));
    let padded = studio.laid_out(20, 10, 82, ARGB, RED);
    studio.gives(win.surface, padded);
    studio.settles(&mut server);
    assert_eq!(
        canvas.draw(&mut server, Point { x: 0, y: 0 }),
        Ok(Some(
            "an app gave a picture whose rows are not a whole number of pixels (4 bytes) apart"
                .to_string()
        ))
    );
    let padded = studio.laid_out(20, 10, 82, ARGB, BLUE);
    studio.gives(win.surface, padded);
    studio.settles(&mut server);
    assert_eq!(canvas.draw(&mut server, Point { x: 0, y: 0 }), Ok(None));
    assert!(Canvas::new(u32::MAX, 1).is_err());
}

impl Studio {
    pub(super) fn quartered(&mut self, width: u32, height: u32) -> u32 {
        self.drawn_with(width, height, |x, y| {
            match (x < width / 2, y < height / 2) {
                (true, true) => RED,
                (false, true) => GREEN,
                (true, false) => BLUE,
                (false, false) => YELLOW,
            }
        })
    }

    pub(super) fn drawn_with(
        &mut self,
        width: u32,
        height: u32,
        color: impl Fn(u32, u32) -> u32,
    ) -> u32 {
        let offset = self.used;
        self.used += width * height * 4;
        assert!(self.used <= ROOM);
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| color(x, y).to_le_bytes())
            .collect();
        pwrite(&self.file, &pixels, u64::from(offset)).unwrap();
        let buffer = self.desk.wire.id();
        self.desk.wire.send(
            self.pool,
            0,
            &words(&[buffer, offset, width, height, width * 4, ARGB]),
        );
        buffer
    }
}

pub(super) struct Onscreen {
    pixels: Vec<u8>,
    width: i32,
}

impl Onscreen {
    pub(super) fn of(pixels: Vec<u8>, width: i32) -> Onscreen {
        Onscreen { pixels, width }
    }

    pub(super) fn colors(&self) -> impl Iterator<Item = [u8; 3]> {
        self.pixels
            .chunks_exact(4)
            .map(|dot| [dot[0], dot[1], dot[2]])
    }

    pub(super) fn at(&self, (x, y, _, _): counter::Rect) -> u32 {
        let at = usize::try_from((y * self.width + x) * 4).unwrap();
        let [red, green, blue, alpha] = self.pixels[at..at + 4].try_into().unwrap();
        u32::from_be_bytes([alpha, red, green, blue])
    }
}

pub(super) fn onto(server: &mut Server, onto: Onto) -> Onscreen {
    onto_by::<_, Image<'static, 'static>>(&mut PixmanRenderer::new().unwrap(), server, onto)
}

pub(super) fn onto_counting(server: &mut Server, onto: Onto, drawn: usize) -> Onscreen {
    onto_drawing::<_, Image<'static, 'static>>(
        &mut PixmanRenderer::new().unwrap(),
        server,
        onto,
        drawn,
    )
}

pub(super) fn onto_by<R, B>(renderer: &mut R, server: &mut Server, onto: Onto) -> Onscreen
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    onto_drawing(renderer, server, onto, 1)
}

pub(super) fn onto_drawing<R, B>(
    renderer: &mut R,
    server: &mut Server,
    onto: Onto,
    drawn: usize,
) -> Onscreen
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    onto_keeping::<R, B>(renderer, server, onto, drawn, &mut Textures::default())
}

pub(super) fn onto_keeping<R, B>(
    renderer: &mut R,
    server: &mut Server,
    onto: Onto,
    drawn: usize,
    kept: &mut Textures<R::TextureId>,
) -> Onscreen
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let (seen, told) = onto_counted(renderer, server, onto, kept);
    assert_eq!(told.pictures, drawn);
    seen
}

pub(super) fn onto_counted<R, B>(
    renderer: &mut R,
    server: &mut Server,
    onto: Onto,
    kept: &mut Textures<R::TextureId>,
) -> (Onscreen, super::drawn::Drawn)
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    onto_screen_at(Point { x: 0, y: 0 }, renderer, server, onto, kept)
}

pub(super) fn onto_screen_at<R, B>(
    corner: Point,
    renderer: &mut R,
    server: &mut Server,
    onto: Onto,
    kept: &mut Textures<R::TextureId>,
) -> (Onscreen, super::drawn::Drawn)
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    server.keeps_the_closed(renderer, kept);
    server.keeps_the_resized(renderer, kept);
    let shown = server.pictures_beside(corner);
    pictures_onto(renderer, &shown, onto, kept)
}

pub(super) fn pictures_onto<R, B>(
    renderer: &mut R,
    (pictures, elsewhere): &(Vec<Picture>, Elsewhere),
    onto: Onto,
    kept: &mut Textures<R::TextureId>,
) -> (Onscreen, super::drawn::Drawn)
where
    R: Edges + Offscreen<B> + Bind<B> + ExportMem,
    R::Error: std::fmt::Display + std::fmt::Debug,
    R::TextureId: Clone,
{
    let size =
        smithay::utils::Size::<i32, smithay::utils::Physical>::from((onto.width, onto.height));
    let room = smithay::utils::Size::<i32, smithay::utils::Buffer>::from((onto.width, onto.height));
    let mut image: B = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
    let readied = imported_beside(renderer, pictures, elsewhere, kept, &onto);
    assert_eq!(readied.left_out, None);
    let mut target = renderer.bind(&mut image).unwrap();
    let shown = {
        let mut frame = renderer
            .render(&mut target, size, Transform::Normal)
            .unwrap();
        let shown = Shown {
            ground: Ground::Black,
            ..Shown::default()
        };
        let (told, padlock) =
            composed::<R>(&mut frame, (1, shown, size), Some((&readied.ready, onto))).unwrap();
        assert_eq!((told.refused.as_ref(), padlock), (None, Mark::None));
        let _ = frame.finish().unwrap();
        told
    };
    let mapping = renderer
        .copy_framebuffer(&target, Rectangle::from_size(room), Fourcc::Abgr8888)
        .unwrap();
    let seen = Onscreen {
        pixels: renderer.map_texture(&mapping).unwrap().to_vec(),
        width: onto.width,
    };
    (seen, shown)
}

#[test]
fn a_window_on_a_turned_or_flipped_screen_is_drawn_as_the_screen_number_is() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let buffer = studio.quartered(20, 10);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let (wide, high) = (WIDE as i32, HIGH as i32);
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let (width, height) = match turn {
                Turn::Upright | Turn::UpsideDown => (wide, high),
                Turn::Right | Turn::Left => (high, wide),
            };
            let seen = onto(
                &mut server,
                Onto {
                    width,
                    height,
                    scale: 1.0,
                    turn,
                    flipped,
                    within: None,
                    only: None,
                },
            );
            let on_the_screen = |x: i32, y: i32| {
                let x = if flipped { wide - x - 1 } else { x };
                counter::onto_the_screen((x, y, 1, 1), turn, width, height)
            };
            let what = format!("{turn:?}, flipped {flipped}");
            assert_eq!(seen.at(on_the_screen(92, 46)), RED, "{what}");
            assert_eq!(seen.at(on_the_screen(107, 46)), GREEN, "{what}");
            assert_eq!(seen.at(on_the_screen(92, 53)), BLUE, "{what}");
            assert_eq!(seen.at(on_the_screen(107, 53)), YELLOW, "{what}");
            assert_eq!(seen.at(on_the_screen(89, 46)) & 0x00ff_ffff, 0, "{what}");
            assert_eq!(seen.at(on_the_screen(92, 44)) & 0x00ff_ffff, 0, "{what}");
        }
    }
}

#[test]
fn a_window_on_a_scaled_screen_is_drawn_bigger_by_the_scale() {
    let mut server = server();
    server.screens(&[Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: Size {
            width: WIDE / 2,
            height: HIGH / 2,
        },
    }]);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let buffer = studio.quartered(20, 10);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let seen = onto(
        &mut server,
        Onto {
            width: WIDE as i32,
            height: HIGH as i32,
            scale: 2.0,
            turn: Turn::Upright,
            flipped: false,
            within: None,
            only: None,
        },
    );
    let point = |x, y| (x, y, 1, 1);
    assert_eq!(seen.at(point(81, 41)), RED);
    assert_eq!(seen.at(point(118, 41)), GREEN);
    assert_eq!(seen.at(point(81, 58)), BLUE);
    assert_eq!(seen.at(point(118, 58)), YELLOW);
    assert_eq!(seen.at(point(79, 41)) & 0x00ff_ffff, 0);
    assert_eq!(seen.at(point(120, 58)) & 0x00ff_ffff, 0);
    assert_eq!(seen.at(point(118, 60)) & 0x00ff_ffff, 0);
}

#[test]
fn a_subsurface_far_off_the_screen_is_left_out_on_a_scaled_turned_screen() {
    for far in [-1_200_000_000, 1_200_000_000] {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        let away = studio.child(win.surface, far, far, false);
        let green = studio.painted(4, 4, GREEN);
        studio.gives(away, green);
        let red = studio.painted(20, 10, RED);
        studio.gives(win.surface, red);
        studio.settles(&mut server);
        for turn in [Turn::Right, Turn::Left, Turn::UpsideDown] {
            for flipped in [false, true] {
                let seen = onto(
                    &mut server,
                    Onto {
                        width: WIDE as i32 * 2,
                        height: WIDE as i32 * 2,
                        scale: 2.0,
                        turn,
                        flipped,
                        within: None,
                        only: None,
                    },
                );
                assert!(seen.pixels.iter().any(|byte| *byte != 0));
            }
        }
    }
}

#[test]
fn a_mirror_draws_the_windows_of_the_screen_it_copies_inside_the_copied_picture() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let buffer = studio.quartered(20, 10);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let within = counter::within(
        Turn::Upright,
        WIDE as i32,
        WIDE as i32,
        Some(bach_model::Size {
            width: WIDE,
            height: HIGH,
        }),
    );
    assert_eq!(within, (0, 50, 200, 100));
    let seen = onto(
        &mut server,
        Onto {
            width: WIDE as i32,
            height: WIDE as i32,
            scale: 1.0,
            turn: Turn::Upright,
            flipped: false,
            within: Some(within),
            only: None,
        },
    );
    let point = |x, y| (x, y, 1, 1);
    assert_eq!(seen.at(point(92, 96)), RED);
    assert_eq!(seen.at(point(107, 96)), GREEN);
    assert_eq!(seen.at(point(92, 103)), BLUE);
    assert_eq!(seen.at(point(107, 103)), YELLOW);
    assert_eq!(seen.at(point(92, 93)) & 0x00ff_ffff, 0);
    assert_eq!(seen.at(point(92, 46)) & 0x00ff_ffff, 0);
}

#[test]
fn a_mirror_shows_nothing_of_what_starts_below_the_screen_it_copies() {
    let mut server = server();
    let spot = Size {
        width: 40,
        height: 58,
    };
    server.screens(&[Spot {
        place: PlaceId(1),
        at: Point { x: 0, y: 0 },
        size: spot,
    }]);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let red = studio.painted(10, 10, RED);
    studio.gives(win.surface, red);
    studio.settles(&mut server);
    let at = server.pictures(Point { x: 0, y: 0 });
    let top = at.first().unwrap().at.y;
    let ending = studio.child(win.surface, 0, 58 - top - 4, false);
    let green = studio.painted(4, 4, GREEN);
    studio.gives(ending, green);
    let below = studio.child(win.surface, 6, 58 - top, false);
    let blue = studio.painted(4, 4, BLUE);
    studio.gives(below, blue);
    studio.gives(win.surface, red);
    studio.settles(&mut server);
    let onto = Onto::copying(100, 60, Turn::Upright, false, spot, spot).unwrap();
    assert_eq!(onto.within, Some((29, 0, 41, 59)));
    let seen = onto_counting(&mut server, onto, 2);
    let seen = &seen;
    let row = |y: i32| (0..100).map(move |x| seen.at((x, y, 1, 1)) & 0x00ff_ffff);
    assert!(row(58).any(|pixel| pixel == GREEN & 0x00ff_ffff));
    assert!(row(59).all(|pixel| pixel == 0));
    assert!((0..60).all(|y| row(y).all(|pixel| pixel != BLUE & 0x00ff_ffff)));
}

#[test]
fn a_window_reaching_past_the_copied_picture_is_cut_at_its_edge() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    let buffer = studio.quartered(20, 10);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    for (turn, flipped) in [
        (Turn::Upright, false),
        (Turn::Right, false),
        (Turn::Upright, true),
    ] {
        let (width, height) = (WIDE as i32, WIDE as i32);
        let seen = onto(
            &mut server,
            Onto {
                width,
                height,
                scale: 1.0,
                turn,
                flipped,
                within: Some((0, 50, 100, 100)),
                only: None,
            },
        );
        let on_the_screen = |x: i32, y: i32| {
            let x = if flipped { 100 - x - 1 } else { x };
            counter::onto_the_screen((x, y, 1, 1), turn, width, height)
        };
        let what = format!("{turn:?}, flipped {flipped}");
        assert_eq!(seen.at(on_the_screen(92, 96)), RED, "{what}");
        assert_eq!(seen.at(on_the_screen(99, 103)), BLUE, "{what}");
        assert_eq!(seen.at(on_the_screen(102, 96)) & 0x00ff_ffff, 0, "{what}");
        assert_eq!(seen.at(on_the_screen(108, 103)) & 0x00ff_ffff, 0, "{what}");
    }
}

#[test]
fn a_turned_or_flipped_picture_on_a_turned_or_flipped_screen_looks_as_on_an_upright_one() {
    let (wide, high) = (WIDE as i32, HIGH as i32);
    for given in 0..=7 {
        let mut server = server();
        screen(&mut server);
        let mut studio = Studio::new(&mut server);
        let win = studio.window(&mut server);
        studio.desk.wire.send(win.surface, 7, &words(&[given]));
        let buffer = studio.quartered(12, 20);
        studio.gives(win.surface, buffer);
        studio.settles(&mut server);
        let upright = onto(&mut server, Onto::upright(wide, high));
        for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
            for flipped in [false, true] {
                let (width, height) = match turn {
                    Turn::Upright | Turn::UpsideDown => (wide, high),
                    Turn::Right | Turn::Left => (high, wide),
                };
                let seen = onto(
                    &mut server,
                    Onto {
                        width,
                        height,
                        scale: 1.0,
                        turn,
                        flipped,
                        within: None,
                        only: None,
                    },
                );
                for y in 35..65 {
                    for x in 80..120 {
                        let mirrored = if flipped { wide - x - 1 } else { x };
                        let there =
                            counter::onto_the_screen((mirrored, y, 1, 1), turn, width, height);
                        assert_eq!(
                            seen.at(there),
                            upright.at((x, y, 1, 1)),
                            "picture turned {given}, screen {turn:?}, flipped {flipped}, at {x},{y}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_picture_turned_as_its_output_tells_is_drawn_onto_the_screen_as_it_is() {
    let (wide, high) = (WIDE as i32, HIGH as i32);
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            let mut server = server();
            screen(&mut server);
            let mut studio = Studio::new(&mut server);
            let win = studio.window(&mut server);
            let told = Turned::from(outputs::told_turn(turn, flipped));
            studio
                .desk
                .wire
                .send(win.surface, 7, &words(&[u32::from(told)]));
            let buffer = studio.quartered(12, 20);
            studio.gives(win.surface, buffer);
            studio.settles(&mut server);
            let (width, height) = match turn {
                Turn::Upright | Turn::UpsideDown => (wide, high),
                Turn::Right | Turn::Left => (high, wide),
            };
            let seen = onto(
                &mut server,
                Onto {
                    width,
                    height,
                    scale: 1.0,
                    turn,
                    flipped,
                    within: None,
                    only: None,
                },
            );
            let painted: Vec<(i32, i32)> = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .filter(|&(x, y)| [RED, GREEN, BLUE, YELLOW].contains(&seen.at((x, y, 1, 1))))
                .collect();
            let left = painted.iter().map(|at| at.0).min().unwrap();
            let right = painted.iter().map(|at| at.0).max().unwrap();
            let top = painted.iter().map(|at| at.1).min().unwrap();
            let bottom = painted.iter().map(|at| at.1).max().unwrap();
            let case = format!("screen {turn:?}, flipped {flipped}");
            assert_eq!((right - left + 1, bottom - top + 1), (12, 20), "{case}");
            assert_eq!(seen.at((left, top, 1, 1)), RED, "{case}");
            assert_eq!(seen.at((right, top, 1, 1)), GREEN, "{case}");
            assert_eq!(seen.at((left, bottom, 1, 1)), BLUE, "{case}");
            assert_eq!(seen.at((right, bottom, 1, 1)), YELLOW, "{case}");
        }
    }
}

#[test]
fn the_gpu_draws_a_turned_picture_on_a_turned_flipped_screen_as_the_cpu_does() {
    let mut server = server();
    screen(&mut server);
    let mut studio = Studio::new(&mut server);
    let win = studio.window(&mut server);
    studio.desk.wire.send(win.surface, 7, &words(&[5]));
    let buffer = studio.quartered(12, 20);
    studio.gives(win.surface, buffer);
    studio.settles(&mut server);
    let mut gpu = on_software();
    let mirror = Some((40, 0, 153, 150));
    for (turn, within) in [
        (Turn::Right, None),
        (Turn::UpsideDown, None),
        (Turn::UpsideDown, mirror),
    ] {
        let (width, height) = match (turn, within) {
            (Turn::Right, _) => (HIGH as i32, WIDE as i32),
            (_, Some(_)) => (WIDE as i32, 150),
            _ => (WIDE as i32, HIGH as i32),
        };
        let screen = Onto {
            width,
            height,
            scale: 1.5,
            turn,
            flipped: true,
            within,
            only: None,
        };
        let by_the_cpu = onto(&mut server, screen);
        let by_the_gpu = onto_by::<_, GlesTexture>(gpu.renderer(), &mut server, screen);
        assert!(by_the_cpu.pixels.iter().any(|byte| *byte != 0));
        let pure = |pixel: &[u8]| {
            pixel
                .iter()
                .take(3)
                .all(|channel| *channel == 0 || *channel == 255)
        };
        let both: Vec<(&[u8], &[u8])> = by_the_cpu
            .pixels
            .chunks(4)
            .zip(by_the_gpu.pixels.chunks(4))
            .filter(|(cpu, gpu)| {
                pure(cpu) && pure(gpu) && (cpu[..3] != [0, 0, 0] || gpu[..3] != [0, 0, 0])
            })
            .collect();
        if let Some(area) = within {
            let (left, top, wide, high) = counter::onto_the_screen(area, turn, width, height);
            let outside = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y, 1, 1)))
                .filter(|&(x, y, _, _)| x < left || x >= left + wide || y < top || y >= top + high);
            assert!(
                outside
                    .clone()
                    .all(|point| by_the_gpu.at(point) & 0x00ff_ffff == 0),
                "the GPU drew past the copied picture"
            );
            assert!(
                outside
                    .clone()
                    .all(|point| by_the_cpu.at(point) & 0x00ff_ffff == 0)
            );
        }
        let enough = if within.is_some() { 150 } else { 300 };
        assert!(
            both.len() > enough,
            "{turn:?}, {within:?}: {} pixels compared",
            both.len()
        );
        assert!(
            both.iter().all(|(cpu, gpu)| cpu == gpu),
            "{turn:?}, {within:?}"
        );
    }
}

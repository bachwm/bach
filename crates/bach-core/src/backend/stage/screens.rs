use std::time::Instant;

use bach_model::{Spot, Turn};
use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTarget, GlesTexture};
use smithay::backend::renderer::{Bind, Color32F, Frame, Offscreen, Renderer, Texture};
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use super::plan::{self, SCREENS, Stand};
use crate::backend::{Ground, Shown, composed};
use crate::flip::{Cover, Leaving, Sight, lock_seen};
use crate::padlock;
use crate::says;
use crate::wayland::{self, Lit, Server, Textures};

const FLOOR: Color32F = Color32F::new(0.16, 0.16, 0.18, 1.0);

type Seen<'a> = (&'a GlesTexture, Rectangle<i32, Physical>);

#[derive(Default)]
struct Screen {
    plugged: bool,
    sight: Sight,
    sheets: Vec<GlesTexture>,
}

#[derive(Default)]
pub struct Screens {
    all: [Screen; SCREENS],
    stands: Vec<Stand>,
    textures: Textures<GlesTexture>,
    mouse: Option<(f64, f64)>,
    frames: u64,
    unshown: bool,
    pub are_dark: bool,
}

impl Screens {
    pub fn plugs(&mut self, screen: usize) {
        if let Some(screen) = self.all.get_mut(screen) {
            *screen = Screen {
                plugged: !screen.plugged,
                ..Screen::default()
            };
        }
    }

    pub fn fit(&mut self, window: (i32, i32), factor: f64, server: &mut Server) {
        let plugged = self.all.each_ref().map(|screen| screen.plugged);
        self.stands = plan::stands(plugged, window, factor);
        let lit: Vec<Lit> = self.stands.iter().map(|stand| stand.lit.clone()).collect();
        let spots: Vec<Spot> = self.stands.iter().map(Stand::spot).collect();
        server.screens_and_outputs(Some(&spots), Some(&lit));
        self.aims(server);
    }

    pub fn points(&mut self, at: (f64, f64), server: &mut Server) {
        self.mouse = Some(at);
        self.aims(server);
    }

    fn aims(&self, server: &mut Server) {
        if let Some((x, y)) = self.on_the_desktop() {
            server.pointer_to(x, y);
        }
    }

    fn on_the_desktop(&self) -> Option<(f64, f64)> {
        let (x, y) = self.mouse?;
        plan::on_a_screen(&self.stands, x, y)
    }

    pub fn is_pointed_at(&self) -> bool {
        self.on_the_desktop().is_some()
    }

    pub fn are_all_out(&self) -> bool {
        self.stands.is_empty()
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn draw(
        &mut self,
        renderer: &mut GlesRenderer,
        server: &mut Server,
    ) -> Result<Option<u64>, String> {
        let lock = server.lock_now();
        for stand in &self.stands {
            let Some(screen) = self.all.get_mut(stand.screen) else {
                continue;
            };
            let refused = screen.draws(
                (renderer, &mut self.textures),
                server,
                stand,
                (self.frames, lock, self.are_dark),
            )?;
            if let Some(refused) = refused
                && !std::mem::replace(&mut self.unshown, true)
            {
                says::line(&format!("{refused}; such pictures are left out"));
            }
        }
        Ok(lock)
    }

    pub fn lay(
        &self,
        renderer: &mut GlesRenderer,
        target: &mut GlesTarget<'_>,
        onto: (Size<i32, Physical>, Transform),
    ) -> Result<(), String> {
        let sheets = self.stands.iter().filter_map(|stand| {
            let sheet = self.all.get(stand.screen)?.sheets.last()?;
            Some((sheet, stand.seen))
        });
        lays(renderer, target, onto, sheets)
    }

    pub fn were_shown(&mut self, server: &mut Server, lock: Option<u64>, now: Instant) {
        self.frames = self.frames.wrapping_add(1);
        for stand in &self.stands {
            if let Some(screen) = self.all.get_mut(stand.screen) {
                screen.sight.submitted();
                screen.sight.completed(now);
            }
            server.drew(stand.spot());
        }
        let plugged = self.all.iter().filter(|screen| screen.plugged);
        let sights = plugged.map(|screen| screen.sight);
        if lock.is_some_and(|lock| lock_seen(lock, true, true, &Leaving::default(), sights))
            && server.lock_waits()
        {
            server.lock_shown();
        }
    }
}

impl Screen {
    fn draws(
        &mut self,
        (renderer, textures): (&mut GlesRenderer, &mut Textures<GlesTexture>),
        server: &mut Server,
        stand: &Stand,
        (frames, lock, is_dark): (u64, Option<u64>, bool),
    ) -> Result<Option<String>, String> {
        let spot = stand.spot();
        let size = Size::<i32, Physical>::from((stand.lit.width, stand.lit.height));
        let sizes = plan::halves((size.w, size.h), (stand.seen.size.w, stand.seen.size.h));
        let have: Vec<(i32, i32)> = self.sheets.iter().map(sides).collect();
        if have != sizes {
            self.sheets = sheets(renderer, &sizes)?;
        }
        let Some(onto) = server.onto(spot, (size.w, size.h), Turn::Upright, false) else {
            return Ok(None);
        };
        let (mut pictures, elsewhere) = server.shown_beside(spot);
        pictures.extend(server.pointer(spot.at, onto.scale));
        let made = wayland::imported_beside(renderer, &pictures, &elsewhere, textures, &onto);
        let bare = lock.and_then(|lock| self.sight.bare_for(lock, Instant::now()));
        let shown = Shown {
            place: Some(spot.place.0),
            ground: match lock {
                Some(_) => Ground::Black,
                None => Ground::Numbered,
            },
            padlock: padlock::strength(bare.filter(|_| !is_dark)),
            ..Shown::default()
        };
        let mut sheets = self.sheets.iter_mut();
        let whole = sheets.next().ok_or("there is nothing to draw on")?;
        let (drawn, mark) = {
            let mut target = renderer.bind(whole).map_err(failed)?;
            let mut frame = renderer
                .render(&mut target, size, Transform::Normal)
                .map_err(failed)?;
            let windows = Some((made.ready.as_slice(), onto));
            let drawn = composed::<GlesRenderer>(&mut frame, (frames, shown, size), windows)?;
            let _sync = frame.finish().map_err(failed)?;
            drawn
        };
        let mut larger: &GlesTexture = whole;
        for half in sheets {
            let size = Size::from(sides(half));
            let mut target = renderer.bind(half).map_err(failed)?;
            let all = [(larger, Rectangle::from_size(size))];
            lays(renderer, &mut target, (size, Transform::Normal), all)?;
            drop(target);
            larger = half;
        }
        self.sight.drawn(Cover::of(lock, drawn.pictures, mark));
        Ok(made.left_out.or(drawn.refused))
    }
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("cannot draw a screen of the stage: {error}")
}

fn sides(sheet: &GlesTexture) -> (i32, i32) {
    let size = sheet.size();
    (size.w, size.h)
}

fn sheets(renderer: &mut GlesRenderer, sizes: &[(i32, i32)]) -> Result<Vec<GlesTexture>, String> {
    let made = sizes.iter().map(|size| {
        let size = Size::<i32, Buffer>::from(*size);
        renderer
            .create_buffer(Fourcc::Abgr8888, size)
            .map_err(failed)
    });
    made.collect()
}

fn lays<'a>(
    renderer: &mut GlesRenderer,
    target: &mut GlesTarget<'_>,
    (size, facing): (Size<i32, Physical>, Transform),
    seen: impl IntoIterator<Item = Seen<'a>>,
) -> Result<(), String> {
    let mut frame = renderer.render(target, size, facing).map_err(failed)?;
    frame
        .clear(FLOOR, &[Rectangle::from_size(size)])
        .map_err(failed)?;
    for (sheet, place) in seen {
        let whole = Rectangle::from_size(place.size);
        Frame::render_texture_from_to(
            &mut frame,
            sheet,
            Rectangle::from_size(sheet.size()).to_f64(),
            place,
            &[whole],
            &[whole],
            Transform::Normal,
            1.0,
        )
        .map_err(failed)?;
    }
    let _sync = frame.finish().map_err(failed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use smithay::backend::renderer::ExportMem;

    use super::*;
    use crate::backend::gpu::{Drawing, on_software_with};

    const WINDOW: (i32, i32) = (640, 400);
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const FLOOR_SEEN: [u8; 4] = [41, 41, 46, 255];

    struct Stage {
        gpu: Drawing,
        server: Server,
        screens: Screens,
    }

    impl Stage {
        fn with(plugged: &[usize]) -> Stage {
            let mut stage = Stage {
                gpu: on_software_with(|_| Ok(())),
                server: Server::new().unwrap(),
                screens: Screens::default(),
            };
            for screen in plugged {
                stage.screens.plugs(*screen);
            }
            stage.screens.fit(WINDOW, 1.0, &mut stage.server);
            stage
        }

        fn draws(&mut self) -> Option<u64> {
            let renderer = self.gpu.renderer();
            self.screens.draw(renderer, &mut self.server).unwrap()
        }

        fn window(&mut self) -> Vec<[u8; 4]> {
            let lock = self.draws();
            let renderer = self.gpu.renderer();
            let room = Size::<i32, Buffer>::from(WINDOW);
            let mut picture: GlesTexture = renderer.create_buffer(Fourcc::Abgr8888, room).unwrap();
            let mut target = renderer.bind(&mut picture).unwrap();
            let onto = (Size::from(WINDOW), Transform::Normal);
            self.screens.lay(renderer, &mut target, onto).unwrap();
            let all = Rectangle::from_size(room);
            let mapping = renderer
                .copy_framebuffer(&target, all, Fourcc::Abgr8888)
                .unwrap();
            let bytes = renderer.map_texture(&mapping).unwrap().to_vec();
            self.screens
                .were_shown(&mut self.server, lock, Instant::now());
            bytes
                .chunks_exact(4)
                .map(|pixel| pixel.try_into().unwrap())
                .collect()
        }

        fn is_on(at: usize, area: Rectangle<i32, Physical>) -> bool {
            let at = i32::try_from(at).unwrap();
            area.contains((at % WINDOW.0, at / WINDOW.0))
        }
    }

    #[test]
    fn each_screen_is_drawn_where_it_stands_and_is_black_but_for_the_pointer_once_locked() {
        for plugged in [&[0][..], &[1], &[0, 1], &[0, 2], &[0, 1, 2]] {
            let mut stage = Stage::with(plugged);
            let first = &stage.screens.stands[0];
            let (corner, spot) = (first.seen.loc, first.spot());
            let arrow = Rectangle::new(corner, (32, 32).into());
            let seen: Vec<_> = stage
                .screens
                .stands
                .iter()
                .map(|stand| stand.seen)
                .collect();
            stage
                .server
                .pointer_to(f64::from(spot.at.x), f64::from(spot.at.y));
            let open = stage.window();
            stage.server.locks();
            let locked = stage.window();
            let mut arrow_is_seen = false;
            for (at, (open, locked)) in open.into_iter().zip(locked).enumerate() {
                let on_a_screen = seen.iter().any(|seen| Stage::is_on(at, *seen));
                assert_eq!(open != FLOOR_SEEN, on_a_screen, "{plugged:?} {at}");
                match (on_a_screen, locked == BLACK) {
                    (false, _) => assert_eq!(locked, FLOOR_SEEN, "{plugged:?} {at}"),
                    (true, true) => {}
                    (true, false) => {
                        assert!(Stage::is_on(at, arrow), "{plugged:?} {at} {locked:?}");
                        arrow_is_seen = true;
                    }
                }
            }
            assert!(arrow_is_seen, "{plugged:?}");
            assert!(stage.server.lock_is_shown(), "{plugged:?}");
        }
    }

    #[test]
    fn the_lock_is_shown_once_every_screen_that_is_plugged_in_has_shown_it() {
        let mut stage = Stage::with(&[0, 2]);
        stage.window();
        stage.server.locks();
        assert!(stage.server.lock_waits());
        let before = stage.draws();
        assert!(stage.server.lock_waits());
        stage.screens.plugs(1);
        stage
            .screens
            .were_shown(&mut stage.server, before, Instant::now());
        assert!(stage.server.lock_waits());
        stage.screens.fit(WINDOW, 1.0, &mut stage.server);
        stage.window();
        assert!(stage.server.lock_is_shown());
        assert_eq!(stage.screens.frames(), 3);
    }

    #[test]
    fn the_mouse_counts_where_it_is_seen_on_a_screen_also_when_the_screens_move_under_it() {
        let mut stage = Stage::with(&[0, 2]);
        assert!(!stage.screens.is_pointed_at());
        let [first, second] = [0, 1].map(|at| stage.screens.stands[at].clone());
        let middle = |stand: &Stand| {
            let (at, size) = (stand.seen.loc.to_f64(), stand.seen.size.to_f64());
            (at.x + size.w / 2.0, at.y + size.h / 2.0)
        };
        let gap = f64::from(first.seen.loc.x + first.seen.size.w + 1);
        for (at, on) in [
            (middle(&first), Some(&first)),
            ((gap, middle(&first).1), None),
            (middle(&second), Some(&second)),
            ((0.0, 0.0), None),
        ] {
            stage.screens.points(at, &mut stage.server);
            assert_eq!(stage.screens.is_pointed_at(), on.is_some(), "{at:?}");
            if let Some(stand) = on {
                assert_eq!(stage.server.pointer_on(), Some(stand.spot().place));
            }
        }
        stage.screens.points(middle(&second), &mut stage.server);
        stage.screens.plugs(2);
        stage.screens.fit(WINDOW, 1.0, &mut stage.server);
        assert!(stage.screens.is_pointed_at());
        let pointer = stage.server.pointer_at();
        let whole = |at: f64| (at * bach_model::UNIT as f64).round() as i64;
        let (x, y) = middle(&second);
        assert_eq!((pointer.x, pointer.y), (whole(x), whole(y)));
        stage.screens.plugs(0);
        stage.screens.fit(WINDOW, 1.0, &mut stage.server);
        assert!(!stage.screens.is_pointed_at());
    }

    #[test]
    fn a_stage_without_a_screen_is_only_its_floor() {
        let mut stage = Stage::with(&[]);
        assert!(stage.screens.are_all_out());
        stage.server.locks();
        let window = stage.window();
        assert!(window.iter().all(|pixel| *pixel == FLOOR_SEEN));
    }
}

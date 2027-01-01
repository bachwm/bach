use std::collections::BTreeMap;
use std::rc::Rc;

use bach_kit::window::{ONE, Sheets, in_dots};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::ExtSessionLockSurfaceV1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::ExtSessionLockV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use crate::look::{Backdrop, Faces, Painter, Picture, Scene, Spot, Texts};
use crate::program::Program;

const RELEASED_SINCE: u32 = 3;

pub struct Offers {
    pub compositor: WlCompositor,
    pub shm: WlShm,
    pub viewporter: Option<WpViewporter>,
    pub fractions: Option<WpFractionalScaleManagerV1>,
}

pub struct Screens {
    offers: Offers,
    faces: Rc<Faces>,
    texts: Rc<Texts>,
    backdrop: Rc<Backdrop>,
    lit: BTreeMap<u32, Screen>,
    under_the_pointer: Option<u32>,
}

struct Screen {
    output: WlOutput,
    surface: WlSurface,
    lock_surface: ExtSessionLockSurfaceV1,
    fitted: Option<(WpViewport, WpFractionalScaleV1)>,
    size: Option<(u32, u32)>,
    scale: u32,
    drawn: Option<Drawn>,
}

struct Drawn {
    size: (u32, u32),
    scale: u32,
    painter: Painter,
    shown: Option<Picture>,
    sheets: Sheets<Picture>,
}

impl Screens {
    pub fn new(offers: Offers, faces: Rc<Faces>, texts: Rc<Texts>, backdrop: Rc<Backdrop>) -> Self {
        Self {
            offers,
            faces,
            texts,
            backdrop,
            lit: BTreeMap::new(),
            under_the_pointer: None,
        }
    }

    pub fn comes(
        &mut self,
        name: u32,
        output: WlOutput,
        lock: &ExtSessionLockV1,
        handle: &QueueHandle<Program>,
    ) {
        let surface = self.offers.compositor.create_surface(handle, ());
        let lock_surface = lock.get_lock_surface(&surface, &output, handle, name);
        let offers = self.offers.viewporter.as_ref();
        let fitted = offers
            .zip(self.offers.fractions.as_ref())
            .map(|(viewporter, fractions)| {
                let viewport = viewporter.get_viewport(&surface, handle, ());
                (
                    viewport,
                    fractions.get_fractional_scale(&surface, handle, name),
                )
            });
        self.lit.insert(
            name,
            Screen {
                output,
                surface,
                lock_surface,
                fitted,
                size: None,
                scale: ONE,
                drawn: None,
            },
        );
    }

    pub fn goes(&mut self, name: u32) {
        let Some(screen) = self.lit.remove(&name) else {
            return;
        };
        if self.under_the_pointer == Some(name) {
            self.under_the_pointer = None;
        }
        if let Some((viewport, fraction)) = screen.fitted {
            viewport.destroy();
            fraction.destroy();
        }
        screen.lock_surface.destroy();
        screen.surface.destroy();
        drop(screen.drawn);
        if screen.output.version() >= RELEASED_SINCE {
            screen.output.release();
        }
    }

    pub fn is_sized(&mut self, name: u32, width: u32, height: u32) {
        if let Some(screen) = self.lit.get_mut(&name) {
            screen.size = Some((width, height));
        }
    }

    pub fn is_scaled(&mut self, name: u32, scale: u32) {
        if let Some(screen) = self.lit.get_mut(&name)
            && scale > 0
        {
            screen.scale = scale;
        }
    }

    pub fn has_the_pointer(&mut self, surface: &WlSurface) {
        let screen = self
            .lit
            .iter()
            .find(|(_, screen)| screen.surface == *surface);
        self.under_the_pointer = screen.map(|(name, _)| *name);
    }

    pub fn has_a_backdrop(&mut self, backdrop: Backdrop) {
        self.backdrop = Rc::new(backdrop);
        for drawn in self.lit.values_mut().filter_map(|it| it.drawn.as_mut()) {
            drawn.painter.has_a_backdrop(Rc::clone(&self.backdrop));
        }
    }

    pub fn spot(&self, (x, y): (f64, f64)) -> Option<Spot> {
        let screen = self.lit.get(&self.under_the_pointer?)?;
        let drawn = screen.drawn.as_ref()?;
        let scale = f64::from(drawn.scale) / f64::from(ONE);
        let shown = drawn.shown.as_ref()?;
        shown.spot((x * scale) as f32, (y * scale) as f32)
    }

    pub fn is_free_again(&mut self, buffer: &WlBuffer) {
        let drawn = self
            .lit
            .values_mut()
            .filter_map(|screen| screen.drawn.as_mut());
        drawn.for_each(|drawn| drawn.sheets.is_free_again(buffer));
    }

    pub fn shows(&mut self, scene: &Scene, handle: &QueueHandle<Program>) -> Result<(), String> {
        let with_field = self
            .under_the_pointer
            .or_else(|| self.lit.keys().next().copied());
        let others = Scene {
            field: None,
            login: None,
            ..scene.clone()
        };
        for (name, screen) in &mut self.lit {
            let scene = if with_field == Some(*name) {
                scene
            } else {
                &others
            };
            let paints = |size, scale: u32| {
                let scale = scale as f32 / ONE as f32;
                Painter::new(
                    self.faces.clone(),
                    self.texts.clone(),
                    self.backdrop.clone(),
                    size,
                    scale,
                )
            };
            screen.shows(scene, paints, &self.offers.shm, handle)?;
        }
        Ok(())
    }
}

impl Screen {
    fn shows(
        &mut self,
        scene: &Scene,
        paints: impl Fn((u32, u32), u32) -> Painter,
        shm: &WlShm,
        handle: &QueueHandle<Program>,
    ) -> Result<(), String> {
        let Some((width, height)) = self.size else {
            return Ok(());
        };
        let scale = if self.fitted.is_some() {
            self.scale
        } else {
            ONE
        };
        let Some(size) = in_dots(width, scale).zip(in_dots(height, scale)) else {
            return Ok(());
        };
        let stands = |drawn: &mut Drawn| (drawn.size, drawn.scale) == (size, scale);
        let before = self.drawn.take_if(|drawn| !stands(drawn));
        let drawn = self.drawn.get_or_insert_with(|| Drawn {
            size,
            scale,
            painter: paints(size, scale),
            shown: None,
            sheets: Sheets::default(),
        });
        let picture = drawn.painter.picture_after(drawn.shown.as_ref(), scene);
        let changed = picture.changed_since(drawn.shown.as_ref());
        if changed.is_empty() {
            drawn.shown = Some(picture);
            return Ok(());
        }
        let Some(sheet) = drawn.sheets.free(size, Format::Xrgb8888, shm, handle)? else {
            return Ok(());
        };
        for part in picture.changed_since(sheet.holds.as_ref()) {
            sheet.writes(part, &picture.dots(part))?;
        }
        let fits = self.fitted.as_ref();
        let fits = fits.map(|(viewport, _)| (viewport, (width, height)));
        sheet.goes_to(&self.surface, changed, fits, picture.clone());
        self.surface.commit();
        drop(before);
        drawn.shown = Some(picture);
        Ok(())
    }
}

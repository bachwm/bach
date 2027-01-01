use bach_kit::window::{Dots, Sheets};
use tiny_skia::Pixmap;
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1;

use crate::program::Program;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Curtain,
    Front,
}

pub struct Pane {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    pub size: Option<(u32, u32)>,
    sheets: Sheets<()>,
    pub is_painted: bool,
}

impl Pane {
    pub fn new(surface: WlSurface, layer: ZwlrLayerSurfaceV1, viewport: WpViewport) -> Self {
        Self {
            surface,
            layer,
            viewport,
            size: None,
            sheets: Sheets::default(),
            is_painted: false,
        }
    }

    pub fn is_of(&mut self, serial: u32, size: (u32, u32)) {
        self.layer.ack_configure(serial);
        self.size = Some(size);
        self.is_painted = false;
    }

    pub fn wants(&mut self, (width, height): (u32, u32)) {
        self.is_painted = false;
        if self.size != Some((width, height)) {
            self.size = None;
            self.layer.set_size(width, height);
            self.surface.commit();
        }
    }

    pub fn is_free_again(&mut self, buffer: &WlBuffer) {
        self.sheets.is_free_again(buffer);
    }

    pub fn shows(
        &mut self,
        picture: &Pixmap,
        shm: &WlShm,
        handle: &QueueHandle<Program>,
    ) -> Result<(), String> {
        let Some(size) = self.size else {
            return Ok(());
        };
        let whole = Dots::whole((picture.width(), picture.height()));
        let sides = (whole.width, whole.height);
        let sheet = self.sheets.free(sides, Format::Argb8888, shm, handle)?;
        let Some(sheet) = sheet else {
            return Ok(());
        };
        let dots = picture.data().as_chunks::<4>().0.iter();
        let bytes: Vec<u8> = dots
            .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
            .collect();
        sheet.writes(whole, &bytes)?;
        sheet.goes_to(&self.surface, [whole], Some((&self.viewport, size)), ());
        self.surface.commit();
        self.is_painted = true;
        Ok(())
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.layer.destroy();
        self.viewport.destroy();
        self.surface.destroy();
    }
}

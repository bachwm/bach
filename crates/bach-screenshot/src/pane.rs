use std::rc::Rc;

use bach_kit::window::{DOT, Dots, Sheets, signed};
use bach_locale::Texts;
use tiny_skia::Pixmap;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1;

use crate::card::{Card, Does, Stay};
use crate::draw::{AROUND, Look, Stamp};
use crate::program::Program;
use crate::veil::{Shows, Veil};

const ROWS_AT_ONCE: usize = 64;
const PILL_OFF: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Curtain(usize),
    Board,
    Card,
}

pub enum Answer {
    Size(u32, (u32, u32)),
    Frame,
}

pub trait Answered {
    fn hears(&mut self, answer: Answer);
}

pub struct Pane<T> {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    size: Option<(u32, u32)>,
    waits_for_a_frame: bool,
    sheets: Sheets<T>,
    shown: Option<T>,
}

pub struct Curtain {
    pub pane: Pane<Shows>,
    pub screen: usize,
    pub veil: Veil,
    pub pill: Option<Rc<Pixmap>>,
    pub unit: f32,
}

pub struct Shown {
    pub pane: Pane<()>,
    pub card: Card,
    pub stay: Stay,
    pub held: Option<Does>,
}

impl<T> Pane<T> {
    pub fn new(surface: WlSurface, layer: ZwlrLayerSurfaceV1, viewport: WpViewport) -> Self {
        Self {
            surface,
            layer,
            viewport,
            size: None,
            waits_for_a_frame: false,
            sheets: Sheets::default(),
            shown: None,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.size.is_some() && !self.waits_for_a_frame
    }

    pub fn is_out_of_date(&mut self) {
        self.shown = None;
    }

    pub fn is_free_again(&mut self, buffer: &WlBuffer) {
        self.sheets.is_free_again(buffer);
    }

    fn is_sent(&mut self, now: T, handle: &QueueHandle<Program>) {
        if let Some(place) = self.surface.data::<Place>() {
            self.surface.frame(handle, *place);
        }
        self.surface.commit();
        self.waits_for_a_frame = true;
        self.shown = Some(now);
    }
}

impl<T> Answered for Pane<T> {
    fn hears(&mut self, answer: Answer) {
        self.waits_for_a_frame = false;
        if let Answer::Size(serial, size) = answer {
            self.layer.ack_configure(serial);
            self.size = Some(size);
            self.shown = None;
        }
    }
}

impl<T> Drop for Pane<T> {
    fn drop(&mut self) {
        self.layer.destroy();
        self.viewport.destroy();
        self.surface.destroy();
    }
}

impl Curtain {
    pub fn hung(&self) -> Option<Stamp> {
        let (width, height) = self.veil.size();
        let bottom = (PILL_OFF - AROUND) * self.unit;
        self.pill.as_ref().map(|pill| Stamp {
            picture: Rc::clone(pill),
            x: (signed(width) - signed(pill.width())) / 2,
            y: signed(height) - signed(pill.height()) - bottom.round() as i32,
        })
    }

    pub fn with_its_pill(&self, here: bool) -> Shows {
        Shows {
            stamps: self.hung().filter(|_| here).into_iter().collect(),
            ..Shows::default()
        }
    }

    pub fn shows(
        &mut self,
        wanted: Shows,
        shm: &WlShm,
        handle: &QueueHandle<Program>,
    ) -> Result<(), String> {
        let (pane, veil) = (&mut self.pane, &self.veil);
        let changed = veil.changed(pane.shown.as_ref(), &wanted);
        let Some((changed, size)) = changed.zip(pane.size) else {
            return Ok(());
        };
        let format = if veil.is_clear() {
            Format::Argb8888
        } else {
            Format::Xrgb8888
        };
        let Some(sheet) = pane.sheets.free(veil.size(), format, shm, handle)? else {
            return Ok(());
        };
        if let Some(behind) = veil.changed(sheet.holds.as_ref(), &wanted) {
            let end = behind.y + behind.height;
            for from in (behind.y..end).step_by(ROWS_AT_ONCE) {
                let rows = from..end.min(from + ROWS_AT_ONCE as u32);
                let part = Dots {
                    y: from,
                    ..veil.whole()
                };
                sheet.writes(part, &veil.rows(&wanted, rows))?;
            }
        }
        let fits = Some((&pane.viewport, size));
        sheet.goes_to(&pane.surface, [changed], fits, wanted.clone());
        pane.is_sent(wanted, handle);
        Ok(())
    }
}

impl Shown {
    pub fn shows(
        &mut self,
        look: &Look,
        texts: &Texts,
        shm: &WlShm,
        handle: &QueueHandle<Program>,
    ) -> Result<(), String> {
        let pane = &mut self.pane;
        let Some(size) = pane.size.filter(|_| pane.shown.is_none()) else {
            return Ok(());
        };
        let Some(pixmap) = self.card.paint(look, texts) else {
            return Ok(());
        };
        let whole = Dots::whole((pixmap.width(), pixmap.height()));
        let sheets = &mut pane.sheets;
        let sheet = sheets.free((whole.width, whole.height), Format::Argb8888, shm, handle)?;
        let Some(sheet) = sheet else {
            return Ok(());
        };
        let dots = pixmap.data().as_chunks::<DOT>().0.iter();
        let bytes: Vec<u8> = dots
            .flat_map(|&[red, green, blue, alpha]| [blue, green, red, alpha])
            .collect();
        sheet.writes(whole, &bytes)?;
        sheet.goes_to(&pane.surface, [whole], Some((&pane.viewport, size)), ());
        pane.is_sent((), handle);
        Ok(())
    }
}

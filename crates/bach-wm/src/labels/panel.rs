use std::sync::Arc;

use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::painter::{Life, Sheet, Wanted};
use super::{ONE, Tag};
use crate::shell::Shell;

pub type Fits = Option<(WpViewport, WpFractionalScaleV1)>;

pub struct Stands {
    pub size: (u32, u32),
    pub anchor: Anchor,
    pub margins: (i32, i32),
    pub keyboard: KeyboardInteractivity,
}

pub struct Panel {
    panel: ZwlrLayerSurfaceV1,
    surface: WlSurface,
    fitted: Fits,
    scale: u32,
    pub drawable: bool,
    life: Arc<Life>,
}

impl Panel {
    pub fn opens(
        name: &str,
        stands: &Stands,
        (shell, compositor): (&ZwlrLayerShellV1, &WlCompositor),
        scale: Option<u32>,
        handle: &QueueHandle<Shell>,
        fits: impl FnOnce(&WlSurface) -> Fits,
    ) -> Panel {
        let surface = compositor.create_surface(handle, ());
        let fitted = fits(&surface);
        let layer = Layer::Overlay;
        let panel = shell.get_layer_surface(&surface, None, layer, name.to_string(), handle, ());
        let (width, height) = stands.size;
        let (side, end) = stands.margins;
        panel.set_size(width, height);
        panel.set_anchor(stands.anchor);
        panel.set_margin(end, side, end, side);
        panel.set_keyboard_interactivity(stands.keyboard);
        let nowhere = compositor.create_region(handle, ());
        surface.set_input_region(Some(&nowhere));
        nowhere.destroy();
        surface.commit();
        Panel {
            panel,
            surface,
            scale: scale.filter(|_| fitted.is_some()).unwrap_or(ONE),
            fitted,
            drawable: false,
            life: Arc::default(),
        }
    }

    pub fn is(&self, proxy: &ZwlrLayerSurfaceV1) -> bool {
        self.panel == *proxy
    }

    pub fn goes(self) {
        self.life.ends(|| {
            self.panel.destroy();
            if let Some((viewport, fraction)) = self.fitted {
                viewport.destroy();
                fraction.destroy();
            }
            self.surface.destroy();
        });
    }

    pub fn scaled(&mut self, scale: u32) -> bool {
        let changed = self.scale != scale;
        self.scale = scale;
        changed && self.drawable
    }

    pub fn wanted(&self, tag: Tag) -> Option<Wanted> {
        self.drawable.then(|| Wanted {
            sheet: Sheet {
                life: Arc::clone(&self.life),
                surface: self.surface.clone(),
                viewport: self.fitted.as_ref().map(|(viewport, _)| viewport.clone()),
            },
            tag,
            scale: self.scale,
        })
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let labels = &mut shell.labels;
        let of_the_field = labels.field.is_on(proxy).is_some();
        let panel = match of_the_field {
            true => labels.field.is_on(proxy),
            false => labels.toaster.is_on(proxy),
        };
        let Some(panel) = panel else {
            return;
        };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                proxy.ack_configure(serial);
                panel.drawable = true;
                labels.paints();
            }
            zwlr_layer_surface_v1::Event::Closed if of_the_field => labels.field.closed(),
            zwlr_layer_surface_v1::Event::Closed => labels.toaster.goes(),
            _ => {}
        }
    }
}

delegate_noop!(Shell: ignore ZwlrLayerShellV1);
delegate_noop!(Shell: ignore WlRegion);

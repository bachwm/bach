use std::time::{Duration, Instant};

use bach_wm_model::{News, ToastPlace};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::Tag;
use super::drawing::TOAST_SIZE;
use super::painter::Wanted;
use super::panel::{Fits, Panel, Stands};
use crate::shell::Shell;

const NAMESPACE: &str = "bach-wm-layout";
const MARGINS: (i32, i32) = (24, 24);

#[derive(Default)]
pub struct Toaster {
    says: Option<Says>,
}

struct Says {
    panel: Panel,
    news: News,
    until: Instant,
}

impl Toaster {
    pub fn until(&self) -> Option<Instant> {
        self.says.as_ref().map(|says| says.until)
    }

    pub fn says(
        &mut self,
        news: News,
        offers: (&ZwlrLayerShellV1, &WlCompositor),
        scale: Option<u32>,
        handle: &QueueHandle<Shell>,
        fits: impl FnOnce(&WlSurface) -> Fits,
    ) -> bool {
        let toast = news.toast;
        let until = Instant::now() + Duration::from_millis(toast.ms.into());
        let same = |says: &&mut Says| (says.news.toast, says.news.on) == (toast, news.on);
        if let Some(says) = self.says.as_mut().filter(same) {
            (says.news, says.until) = (news, until);
            return says.panel.drawable;
        }
        self.goes();
        let stands = Stands {
            size: TOAST_SIZE,
            anchor: match toast.at {
                ToastPlace::BottomLeft => Anchor::Bottom | Anchor::Left,
                ToastPlace::Bottom => Anchor::Bottom,
                ToastPlace::BottomRight => Anchor::Bottom | Anchor::Right,
                ToastPlace::Center => Anchor::empty(),
            },
            margins: MARGINS,
            keyboard: KeyboardInteractivity::None,
        };
        self.says = Some(Says {
            panel: Panel::opens(NAMESPACE, &stands, offers, scale, handle, fits),
            news,
            until,
        });
        false
    }

    pub fn goes(&mut self) {
        if let Some(says) = self.says.take() {
            says.panel.goes();
        }
    }

    pub fn scaled(&mut self, scale: u32) -> bool {
        let says = self.says.as_mut();
        says.is_some_and(|says| says.panel.scaled(scale))
    }

    pub fn wanted(&self) -> Option<Wanted> {
        let says = self.says.as_ref()?;
        says.panel
            .wanted(Tag::Toast(says.news.toast, says.news.layout))
    }

    pub fn is_on(&mut self, proxy: &ZwlrLayerSurfaceV1) -> Option<&mut Panel> {
        let panel = self.says.as_mut().map(|says| &mut says.panel);
        panel.filter(|panel| panel.is(proxy))
    }
}

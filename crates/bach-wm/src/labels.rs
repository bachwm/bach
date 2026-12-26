mod drawing;
pub mod field;
mod painter;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::Arc;

use bach_signs::icons::Places;
use bach_theme::{BUILT_IN, Colours};
use bach_wm_model::WindowId;
use bach_wm_model::finding::Finding;
use bach_wm_model::tags::{CardTag, Tags, WindowTag};
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use crate::protocol::bach_wm_label_v1::BachWmLabelV1;
use crate::protocol::bach_wm_v1::BachWmV1;
use crate::shell::Shell;
use field::{Field, Text};
use painter::{Life, Painter, Sheet, Wanted};

pub const ONE: u32 = 120;
const LABELS: usize = 128;
const SHARE_OF_CARDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum On {
    Card(u32),
    Window(WindowId),
    Field,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag {
    Card(CardTag),
    Window(WindowTag),
    Field(Text),
}

impl Tag {
    fn on(&self) -> On {
        match self {
            Tag::Card(tag) => On::Card(tag.number),
            Tag::Window(tag) => On::Window(tag.window),
            Tag::Field(_) => On::Field,
        }
    }
}

fn chosen(tags: Tags, most: usize) -> Vec<Tag> {
    let Tags { mut cards, windows } = tags;
    let share = most / SHARE_OF_CARDS;
    cards.sort_by_key(|card| !card.here);
    cards.truncate(share.max(most.saturating_sub(windows.len())));
    let left = most.saturating_sub(cards.len());
    let windows = windows.into_iter().take(left).map(Tag::Window);
    cards.into_iter().map(Tag::Card).chain(windows).collect()
}

struct Label {
    label: BachWmLabelV1,
    surface: WlSurface,
    fitted: Option<(WpViewport, WpFractionalScaleV1)>,
    scale: u32,
    tag: Tag,
    life: Arc<Life>,
}

#[derive(Default)]
pub struct Labels {
    pub compositor: Option<WlCompositor>,
    pub shm: Option<WlShm>,
    pub viewporter: Option<WpViewporter>,
    pub fractions: Option<WpFractionalScaleManagerV1>,
    pub field: Field,
    icons: Places,
    painter: Option<Painter>,
    labels: BTreeMap<On, Label>,
    scale: Option<u32>,
    seen: bool,
    most: usize,
    colours: Option<Colours>,
}

impl Labels {
    pub fn with(icons: Places) -> Labels {
        Labels {
            icons,
            ..Labels::default()
        }
    }

    pub fn begins(&mut self, connection: &Connection, handle: &QueueHandle<Shell>) {
        if let Some(shm) = self.shm.clone() {
            let icons = self.icons.clone();
            self.painter = Painter::starts(icons, shm, connection.clone(), handle.clone());
        }
    }

    pub fn goes(&mut self, on: On) {
        if let Some(label) = self.labels.remove(&on) {
            label.goes();
        }
    }

    pub fn has_room_for(&mut self, labels: u32) {
        self.most = usize::try_from(labels).unwrap_or(LABELS).min(LABELS);
    }

    pub fn wears(&mut self, colours: Colours) {
        if self.colours.replace(colours) != Some(colours) {
            self.paints();
        }
    }

    pub fn rest(&mut self) {
        self.seen = false;
    }

    pub fn follow(
        &mut self,
        tags: Tags,
        manager: &BachWmV1,
        handle: &QueueHandle<Shell>,
    ) -> Vec<(On, BachWmLabelV1)> {
        let Some(compositor) = self.compositor.clone().filter(|_| self.painter.is_some()) else {
            return Vec::new();
        };
        let tags = chosen(tags, self.most);
        let gone = |on: &On| !tags.iter().any(|tag| tag.on() == *on);
        let gone: Vec<On> = self.labels.keys().filter(|on| gone(on)).copied().collect();
        for on in gone {
            self.goes(on);
        }
        let mut new = Vec::new();
        let mut changed = !std::mem::replace(&mut self.seen, true);
        for tag in tags {
            let on = tag.on();
            if let Some(label) = self.labels.get_mut(&on) {
                changed |= label.tag != tag;
                label.tag = tag;
                continue;
            }
            let label = self.made(&compositor, manager, handle, tag);
            new.push((on, label.label.clone()));
            self.labels.insert(on, label);
            changed = true;
        }
        if changed {
            self.paints();
        }
        new
    }

    pub fn follow_the_search(&mut self, finding: Option<Finding>, handle: &QueueHandle<Shell>) {
        let Some(compositor) = self.compositor.clone().filter(|_| self.painter.is_some()) else {
            return;
        };
        let offers = self.viewporter.as_ref().zip(self.fractions.as_ref());
        let field = &mut self.field;
        let changed = field.follow(finding, &compositor, self.scale, handle, |surface| {
            fits(offers, surface, On::Field, handle)
        });
        if changed {
            self.paints();
        }
    }

    pub fn programs(&self) -> BTreeMap<WindowId, String> {
        let painter = self.painter.as_ref();
        painter.map(Painter::programs).unwrap_or_default()
    }

    fn made(
        &self,
        compositor: &WlCompositor,
        manager: &BachWmV1,
        handle: &QueueHandle<Shell>,
        tag: Tag,
    ) -> Label {
        let surface = compositor.create_surface(handle, ());
        let offers = self.viewporter.as_ref().zip(self.fractions.as_ref());
        let fitted = fits(offers, &surface, tag.on(), handle);
        Label {
            label: manager.get_label(&surface, handle, ()),
            scale: self.scale.filter(|_| fitted.is_some()).unwrap_or(ONE),
            surface,
            fitted,
            tag,
            life: Arc::default(),
        }
    }

    fn scaled(&mut self, on: On, scale: u32) {
        self.scale = Some(scale);
        if on == On::Field {
            if self.field.scaled(scale) {
                self.paints();
            }
            return;
        }
        let label = self.labels.get_mut(&on);
        if let Some(label) = label.filter(|label| label.scale != scale) {
            label.scale = scale;
            self.paints();
        }
    }

    fn paints(&self) {
        let Some(painter) = &self.painter else {
            return;
        };
        let wanted = self.labels.values().map(|label| Wanted {
            sheet: Sheet {
                life: Arc::clone(&label.life),
                surface: label.surface.clone(),
                viewport: label.fitted.as_ref().map(|(viewport, _)| viewport.clone()),
            },
            tag: label.tag.clone(),
            scale: label.scale,
        });
        painter.paints(
            self.colours.unwrap_or(BUILT_IN.dark),
            self.field.wanted().into_iter().chain(wanted).collect(),
        );
    }
}

fn fits(
    offers: Option<(&WpViewporter, &WpFractionalScaleManagerV1)>,
    surface: &WlSurface,
    on: On,
    handle: &QueueHandle<Shell>,
) -> field::Fits {
    let (viewporter, fractions) = offers?;
    let viewport = viewporter.get_viewport(surface, handle, ());
    let fraction = fractions.get_fractional_scale(surface, handle, on);
    Some((viewport, fraction))
}

impl Label {
    fn goes(self) {
        self.life.ends(|| {
            self.label.destroy();
            if let Some((viewport, fraction)) = self.fitted {
                viewport.destroy();
                fraction.destroy();
            }
            self.surface.destroy();
        });
    }
}

pub fn stands_at(on: On) -> (i32, i32) {
    match on {
        On::Card(_) => drawing::CARD_AT,
        On::Window(_) => drawing::WINDOW_AT,
        On::Field => drawing::FIELD_AT,
    }
}

impl Dispatch<WpFractionalScaleV1, On> for Shell {
    fn event(
        shell: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        on: &On,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && scale > 0
        {
            shell.labels.scaled(*on, scale);
        }
    }
}

impl Dispatch<WlBuffer, ()> for Shell {
    fn event(
        _: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
        }
    }
}

delegate_noop!(Shell: ignore WlCompositor);
delegate_noop!(Shell: ignore WlShm);
delegate_noop!(Shell: ignore WlShmPool);
delegate_noop!(Shell: ignore WlSurface);
delegate_noop!(Shell: ignore WpViewporter);
delegate_noop!(Shell: ignore WpViewport);
delegate_noop!(Shell: ignore WpFractionalScaleManagerV1);
delegate_noop!(Shell: ignore BachWmLabelV1);

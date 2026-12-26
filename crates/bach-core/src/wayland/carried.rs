use bach_model::{Carried, Released};
use smithay::backend::input::{ButtonState, InputTime};
use smithay::input::dnd::{DnDGrab, DndGrabHandler};
use smithay::input::pointer::{Focus, GrabStartData};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_data_device::{self, WlDataDevice};
use smithay::reexports::wayland_server::protocol::wl_data_source::WlDataSource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER, Serial};
use smithay::wayland::compositor::{SurfaceAttributes, give_role, with_states};
use smithay::wayland::selection::data_device::DND_ICON_ROLE;

use super::Server;
use super::drawn::Picture;
use super::handed::{Goods, Over, Told, cancelled};

type At = Point<f64, Logical>;

#[derive(Clone, PartialEq)]
enum From {
    Source(WlDataSource),
    App(WlSurface),
}

pub(super) struct Icon {
    surface: WlSurface,
    at: Point<i32, Logical>,
}

#[derive(Default)]
pub(super) struct Load {
    from: Option<From>,
    icon: Option<Icon>,
    pub(super) over: Option<Over>,
    pub(super) told: Told,
}

pub(super) struct Start {
    pub(super) source: Option<WlDataSource>,
    pub(super) origin: WlSurface,
    pub(super) icon: Option<WlSurface>,
    pub(super) serial: Serial,
}

impl Server {
    pub(super) fn starts_to_carry(&mut self, device: &WlDataDevice, start: Start) {
        let Start {
            source,
            origin,
            icon,
            serial,
        } = start;
        if let Some(icon) = &icon
            && give_role(icon, DND_ICON_ROLE).is_err()
        {
            device.post_error(
                wl_data_device::Error::Role,
                "the picture to carry already has another role",
            );
            return;
        }
        if let Some(source) = &source
            && !self.drags_for_the_first_time(source)
        {
            device.post_error(
                wl_data_device::Error::UsedSource,
                "the data was already carried once",
            );
            return;
        }
        self.follow_windows();
        let may = !self.locked() && self.holds(serial, &origin);
        if !may || !self.hands.input.carry(&self.shell.windows) {
            if let Some(source) = source {
                cancelled(&source);
            }
            return;
        }
        let from = source.map_or_else(|| From::App(origin.clone()), From::Source);
        self.load = Load {
            from: Some(from),
            icon: icon.map(|surface| Icon {
                surface,
                at: Point::default(),
            }),
            ..Load::default()
        };
        self.takes_the_pointer_from_every_app(origin);
    }

    fn takes_the_pointer_from_every_app(&mut self, origin: WlSurface) {
        self.hands.aimed = None;
        let location = self.pointer_spot();
        let start = GrabStartData {
            focus: None,
            button: 0,
            location,
        };
        let seat = self.hands.seat.clone();
        let empty = DnDGrab::new_pointer(&self.handle, start, origin, seat);
        let pointer = self.hands.pointer.clone();
        pointer.set_grab(self, empty, SERIAL_COUNTER.next_serial(), Focus::Clear);
        self.motion(None, location);
        self.lets_go_of_the_pointer();
    }

    pub(super) fn carried_source(&self) -> Option<WlDataSource> {
        match &self.load.from {
            Some(From::Source(source)) => Some(source.clone()),
            _ => None,
        }
    }

    pub(super) fn carried_to(&mut self, target: Option<(WlSurface, At)>, at: At) {
        let what = match &self.load.from {
            None => return,
            Some(From::Source(source)) => Goods::Kinds(source.clone()),
            Some(From::App(_)) => Goods::Own,
        };
        let target = target.filter(|(surface, _)| match &self.load.from {
            Some(From::App(origin)) => surface.id().same_client_as(&origin.id()),
            _ => true,
        });
        let over = self.load.over.as_ref().map(|over| &over.surface);
        if over != target.as_ref().map(|(surface, _)| surface)
            && let Some(over) = self.load.over.take()
        {
            over.leaves();
            if let Goods::Kinds(source) = &what {
                self.tells_the_kind(source, None);
                self.tells_the_action(source, None);
            }
        }
        let Some((surface, corner)) = target else {
            return;
        };
        let spot = at - corner;
        if let Some(over) = &self.load.over {
            over.moves(InputTime::now().millis(), spot);
            return;
        }
        let serial = SERIAL_COUNTER.next_serial().into();
        self.load.over = self.hands_over(surface, spot, serial, &what);
        if let Goods::Kinds(source) = &what {
            self.copied_without_a_word(source);
        }
    }

    pub(super) fn lets_go(&mut self, released: Released) {
        for button in released.buttons {
            self.pass(button, ButtonState::Released);
        }
        let Some(how) = released.carried else {
            return;
        };
        self.hands.aimed = None;
        let Load { from, over, .. } = &mut self.load;
        let (from, over) = (from.take(), over.take());
        match (how, from) {
            (Carried::Dropped, Some(From::Source(source))) => self.falls_on(&source, over),
            (Carried::Dropped, _) => {
                if let Some(over) = over {
                    over.falls_inside_its_own_app();
                }
            }
            (Carried::Cancelled, from) => {
                if let Some(over) = over {
                    over.leaves();
                }
                if let Some(From::Source(source)) = from {
                    cancelled(&source);
                }
            }
        }
        self.load = Load::default();
    }

    pub(super) fn carries_no_more(&mut self) {
        let released = self.hands.input.carries_no_more(&self.shell.windows);
        self.lets_go(released);
    }

    pub(super) fn source_gone(&mut self, source: &WlDataSource) {
        if self.load.from == Some(From::Source(source.clone())) {
            self.carries_no_more();
        }
    }

    pub(super) fn origin_gone(&mut self, surface: &WlSurface) {
        if self.load.from == Some(From::App(surface.clone())) {
            self.carries_no_more();
        }
    }

    pub(super) fn icon_moves(&mut self, surface: &WlSurface) {
        let delta = with_states(surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceAttributes>();
            cached.current().buffer_delta.take()
        });
        let icon = self.load.icon.as_mut();
        if let (Some(delta), Some(icon)) = (delta, icon.filter(|icon| icon.surface == *surface)) {
            icon.at = Point::from((
                icon.at.x.saturating_add(delta.x),
                icon.at.y.saturating_add(delta.y),
            ));
        }
    }

    pub(super) fn carried_surface(&self) -> Option<&WlSurface> {
        self.load.icon.as_ref().map(|icon| &icon.surface)
    }

    pub(super) fn carried_icon(&mut self, spot: At) -> Vec<Picture> {
        let icon = self.load.icon.as_ref();
        let Some(Icon { surface, at }) = icon.filter(|icon| icon.surface.is_alive()) else {
            return Vec::new();
        };
        let (surface, exact) = (surface.clone(), spot + at.to_f64());
        self.tell_pointer_scale(&surface);
        self.nudged_tree(&surface, exact)
    }
}

impl DndGrabHandler for Server {}

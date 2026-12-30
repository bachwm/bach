use bach_model::{DeviceId, PlaceId, under_the_pen};
use smithay::backend::input::{
    ButtonState, InputBackend, TabletToolCapabilities, TabletToolDescriptor, TabletToolEvent,
    TabletToolType,
};
use smithay::input::pointer::CursorImageStatus;
use smithay::input::tablet::tool::{
    AxisFrame, ButtonEvent, DownEvent, MotionEvent, ProximityInEvent, ProximityOutEvent,
    TabletToolHandle, UpEvent,
};
use smithay::input::tablet::{Tablet, TabletDescriptor, TabletSeatHandler, TabletSeatTrait};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{SERIAL_COUNTER, Serial};

use super::Server;
use super::seat::Spot;
use super::wm::Held;

pub const TIP: u32 = 0x110;
const BUTTONS: [(u32, u32); 2] = [(0x14b, 0x111), (0x14c, 0x112)];
const TOOLS: usize = 16;
const RESTS: f64 = 0.02;

type Aimed = (WlSurface, Spot);

#[derive(Clone, Debug)]
pub struct Stroke {
    pub tool: TabletToolDescriptor,
    pub at: (f64, f64),
    pub axes: AxisFrame,
    pub touches: bool,
}

pub(super) type Board = (Tablet, Option<(f64, f64)>);

pub(super) struct Pen {
    device: DeviceId,
    tool: TabletToolHandle<Server>,
    tablet: Tablet,
    screen: Option<PlaceId>,
    at: (f64, f64),
    axes: AxisFrame,
    leads: bool,
    fresh: bool,
    on: Option<Aimed>,
}

impl Stroke {
    pub fn of<B: InputBackend>(event: &impl TabletToolEvent<B>) -> Option<Stroke> {
        let tool = event.tool();
        let draws = matches!(
            tool.tool_type,
            TabletToolType::Pen
                | TabletToolType::Eraser
                | TabletToolType::Brush
                | TabletToolType::Pencil
                | TabletToolType::Airbrush
        );
        let has = |axis| tool.capabilities.contains(axis);
        let axes = AxisFrame {
            pressure: has(TabletToolCapabilities::PRESSURE).then(|| event.pressure()),
            distance: has(TabletToolCapabilities::DISTANCE).then(|| event.distance()),
            tilt: has(TabletToolCapabilities::TILT).then(|| event.tilt()),
            rotation: has(TabletToolCapabilities::ROTATION).then(|| event.rotation()),
            slider: has(TabletToolCapabilities::SLIDER).then(|| event.slider_position()),
            wheel: None,
        };
        let at = (event.x_transformed(1), event.y_transformed(1));
        draws.then_some(Stroke {
            tool,
            at,
            axes,
            touches: false,
        })
    }

    pub(super) fn merge(&mut self, next: &Stroke) -> bool {
        let same = self.tool == next.tool;
        if same {
            let touches = self.touches || next.touches;
            *self = Stroke {
                touches,
                ..next.clone()
            };
        }
        same
    }
}

impl Server {
    pub fn tablet_added(
        &mut self,
        device: DeviceId,
        about: &TabletDescriptor,
        sides: Option<(f64, f64)>,
    ) {
        let seat = self.hands.seat.tablet_seat();
        let tablet = seat.add_wp_tablet(&self.handle, about);
        self.hands.tablets.insert(device, (tablet, sides));
    }

    pub fn pen_moved(&mut self, device: DeviceId, stroke: Stroke) {
        self.wm_used();
        self.hold(Held::Pen(device, Some(stroke)));
    }

    pub fn pen_pressed(&mut self, device: DeviceId, stroke: Stroke, button: u32, down: bool) {
        let mut pairs = BUTTONS.iter();
        let mouse = pairs.find(|(pen, _)| *pen == button);
        let button = mouse.map_or(button, |(_, mouse)| *mouse);
        if down {
            let touches = Stroke {
                touches: true,
                ..stroke
            };
            self.pen_moved(device, touches);
            self.button(device, button, true);
        } else {
            self.button(device, button, false);
            self.pen_moved(device, stroke);
        }
    }

    pub fn pen_left(&mut self, device: DeviceId) {
        self.hold(Held::Pen(device, None));
    }

    pub(super) fn pen_now(&mut self, device: DeviceId, stroke: Option<Stroke>) {
        let Some(stroke) = stroke else {
            self.pen_goes(Some(device));
            self.aim();
            return;
        };
        let known = |pen: &Pen| pen.device == device && *pen.tool.descriptor() == stroke.tool;
        if !self.hands.pen.as_ref().is_some_and(known) {
            self.pen_goes(None);
            self.pen_comes(device, &stroke);
        }
        let (near, pressed) = (self.pointer_on(), self.buttons_held());
        let windows = &self.shell.windows;
        let sides = self.hands.tablets.get(&device).and_then(|board| board.1);
        let Some(pen) = &mut self.hands.pen else {
            return;
        };
        let apart = (stroke.at.0 - pen.at.0).hypot(stroke.at.1 - pen.at.1);
        if !pen.leads && !stroke.touches && apart < RESTS {
            return;
        }
        let lit = |place: PlaceId| windows.lit().iter().find(|spot| spot.place == place);
        let kept = pen.screen.filter(|_| pressed).and_then(lit);
        let Some(screen) = kept.or_else(|| windows.active_screen(near).and_then(lit)) else {
            return;
        };
        let target = under_the_pen(screen, sides, stroke.at);
        pen.screen = Some(screen.place);
        pen.at = stroke.at;
        pen.axes = stroke.axes;
        pen.leads = true;
        pen.fresh = true;
        self.pointer_goes(target);
        self.aim();
    }

    fn pen_comes(&mut self, device: DeviceId, stroke: &Stroke) {
        let Some((tablet, _)) = self.hands.tablets.get(&device).cloned() else {
            return;
        };
        let seat = self.hands.seat.tablet_seat();
        let tool = seat.get_tool(&stroke.tool).unwrap_or_else(|| {
            if seat.count_tools() >= TOOLS {
                seat.clear_tools();
            }
            let handle = self.handle.clone();
            seat.add_wp_tool(self, &handle, &stroke.tool)
        });
        self.hands.pen = Some(Pen {
            device,
            tool,
            tablet,
            screen: None,
            at: stroke.at,
            axes: AxisFrame::default(),
            leads: true,
            fresh: true,
            on: None,
        });
    }

    pub(super) fn pen_goes(&mut self, device: Option<DeviceId>) {
        let pen = self.hands.pen.as_ref();
        if pen.is_some_and(|pen| device.is_none_or(|device| device == pen.device)) {
            self.pen_leaves();
            self.hands.pen = None;
        }
    }

    pub(super) fn tablets_go(&mut self, device: Option<DeviceId>) {
        self.pen_goes(device);
        let seat = self.hands.seat.tablet_seat();
        self.hands.tablets.retain(|held, (tablet, _)| {
            let stays = device.is_some_and(|device| device != *held);
            if !stays {
                seat.remove_tablet(tablet.descriptor());
            }
            stays
        });
    }

    pub(super) fn pen_on(&self) -> Option<&WlSurface> {
        let (surface, _) = self.hands.pen.as_ref()?.on.as_ref()?;
        Some(surface)
    }

    pub(super) fn pen_presses(&self) -> bool {
        let input = &self.hands.input;
        self.pen_on().is_some() && !input.pressing().is_empty() && !input.is_carrying()
    }

    pub(super) fn pen_news(&mut self) -> bool {
        let pen = self.hands.pen.as_mut();
        pen.is_some_and(|pen| std::mem::take(&mut pen.fresh))
    }

    pub(super) fn heard_beside_the_pen(&mut self, device: Option<DeviceId>) -> bool {
        let presses = self.pen_presses();
        let pen = self.hands.pen.as_mut();
        let Some(pen) = pen.filter(|pen| Some(pen.device) != device) else {
            return true;
        };
        if pen.leads && !presses {
            pen.leads = false;
            pen.fresh = true;
        }
        !presses
    }

    fn pen_speaks_to(&self, surface: &WlSurface) -> bool {
        let Some(pen) = self.hands.pen.as_ref().filter(|pen| pen.leads) else {
            return false;
        };
        let free = self.hands.input.pressing().is_empty() && !self.locked();
        let client = surface.client().filter(|_| free);
        client.is_some_and(|client| pen.tool.client_tools(&client).next().is_some())
    }

    pub(super) fn pen_over(&mut self, target: Option<Aimed>, location: Spot) -> Option<Aimed> {
        let on = self.hands.pen.as_ref().and_then(|pen| pen.on.clone());
        let here = |(surface, _): &Aimed| on.as_ref().is_some_and(|(on, _)| on == surface);
        let next = if self.pen_presses() {
            target.clone().filter(here).or(on.clone())
        } else {
            let speaks = |(surface, _): &Aimed| self.pen_speaks_to(surface);
            target.clone().filter(speaks)
        };
        let stays = next.as_ref().is_some_and(here);
        if !stays {
            self.pen_leaves();
        }
        let (Some(pen), Some(next)) = (&mut self.hands.pen, next) else {
            return target;
        };
        pen.on = Some(next.clone());
        let (tool, tablet, axes) = (pen.tool.clone(), pen.tablet.clone(), pen.axes.clone());
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.input_time());
        if stays {
            let event = MotionEvent {
                location,
                serial,
                time,
            };
            tool.axis(self, axes);
            tool.motion(self, Some(next), &event);
        } else {
            let event = ProximityInEvent {
                location,
                axis: Some(axes),
                serial,
                time,
            };
            tool.proximity_in(self, Some(next), tablet, &event);
        }
        tool.frame(self, time);
        None
    }

    fn pen_leaves(&mut self) {
        let Some(pen) = self.hands.pen.as_mut().filter(|pen| pen.on.is_some()) else {
            return;
        };
        pen.on = None;
        let tool = pen.tool.clone();
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.input_time());
        tool.proximity_out(self, &ProximityOutEvent { serial, time });
        tool.frame(self, time);
        self.cursor.told(CursorImageStatus::default_named());
    }

    pub(super) fn pen_passes(&mut self, button: u32, state: ButtonState, serial: Serial) -> bool {
        let Some(pen) = self.hands.pen.as_ref().filter(|pen| pen.on.is_some()) else {
            return false;
        };
        let tool = pen.tool.clone();
        let time = self.input_time();
        match (button, state) {
            (TIP, ButtonState::Pressed) => tool.down(self, &DownEvent { serial, time }),
            (TIP, ButtonState::Released) => tool.up(self, &UpEvent { serial, time }),
            _ => {
                let mut pairs = BUTTONS.iter();
                let pen = pairs.find(|(_, mouse)| *mouse == button);
                let event = ButtonEvent {
                    serial,
                    button: pen.map_or(button, |(pen, _)| *pen),
                    state,
                    time,
                };
                tool.button(self, &event);
            }
        }
        tool.frame(self, time);
        true
    }
}

impl TabletSeatHandler for Server {
    type ToolFocus = WlSurface;

    fn tablet_tool_image(&mut self, _: &TabletToolDescriptor, image: CursorImageStatus) {
        self.cursor.told(image);
    }
}

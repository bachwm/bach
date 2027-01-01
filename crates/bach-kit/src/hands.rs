use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::{Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;

pub const LEFT_BUTTON: u32 = 0x110;
pub const RIGHT_BUTTON: u32 = 0x111;
const RELEASED_SINCE: u32 = 3;

pub struct Hands<T> {
    keyboard: Option<WlKeyboard>,
    pointer: Option<(WlPointer, Option<WpCursorShapeDeviceV1>)>,
    entered: u32,
    pub over: Option<T>,
    pub at: (f64, f64),
    shown: Option<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    Comes,
    Moves,
    Leaves,
    Presses(u32, u32),
    LetsGo(u32),
}

impl<T> Default for Hands<T> {
    fn default() -> Self {
        Self {
            keyboard: None,
            pointer: None,
            entered: 0,
            over: None,
            at: (0.0, 0.0),
            shown: None,
        }
    }
}

impl<T: Copy + Send + Sync + 'static> Hands<T> {
    pub fn hears_the_seat<P>(
        &mut self,
        seat: &WlSeat,
        event: wl_seat::Event,
        shapes: Option<&WpCursorShapeManagerV1>,
        handle: &QueueHandle<P>,
    ) where
        P: Dispatch<WlKeyboard, ()>
            + Dispatch<WlPointer, ()>
            + Dispatch<WpCursorShapeDeviceV1, ()>
            + 'static,
    {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        let releases = seat.version() >= RELEASED_SINCE;
        if !has.contains(Capability::Keyboard) {
            if let Some(keyboard) = self.keyboard.take().filter(|_| releases) {
                keyboard.release();
            }
        } else if self.keyboard.is_none() {
            self.keyboard = Some(seat.get_keyboard(handle, ()));
        }
        if !has.contains(Capability::Pointer) {
            self.over = None;
            if let Some((pointer, shape)) = self.pointer.take() {
                if let Some(shape) = shape {
                    shape.destroy();
                }
                if releases {
                    pointer.release();
                }
            }
        } else if self.pointer.is_none() {
            let pointer = seat.get_pointer(handle, ());
            let shape = shapes.map(|shapes| shapes.get_pointer(&pointer, handle, ()));
            self.pointer = Some((pointer, shape));
        }
    }

    pub fn hears_the_pointer(&mut self, event: wl_pointer::Event) -> Option<Mouse> {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                self.over = surface.data::<T>().copied();
                self.entered = serial;
                self.at = (surface_x, surface_y);
                self.shown = None;
                Some(Mouse::Comes)
            }
            wl_pointer::Event::Leave { .. } => {
                self.over = None;
                Some(Mouse::Leaves)
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                self.at = (surface_x, surface_y);
                Some(Mouse::Moves)
            }
            wl_pointer::Event::Button {
                time,
                button,
                state: WEnum::Value(state),
                ..
            } => Some(match state {
                ButtonState::Pressed => Mouse::Presses(button, time),
                _ => Mouse::LetsGo(button),
            }),
            _ => None,
        }
    }

    pub fn have_a_keyboard(&self) -> bool {
        self.keyboard.is_some()
    }

    pub fn have_a_mouse(&self) -> bool {
        self.pointer.is_some()
    }

    pub fn lets_all_go(&mut self) {
        self.over = None;
    }

    pub fn hides(&mut self) {
        if let Some((pointer, _)) = &self.pointer {
            pointer.set_cursor(self.entered, None, 0, 0);
            self.shown = None;
        }
    }

    pub fn points(&mut self, wanted: Shape) {
        let shape = self.pointer.as_ref().and_then(|(_, shape)| shape.as_ref());
        if let Some(shape) = shape.filter(|_| self.over.is_some() && self.shown != Some(wanted)) {
            shape.set_shape(self.entered, wanted);
            self.shown = Some(wanted);
        }
    }
}

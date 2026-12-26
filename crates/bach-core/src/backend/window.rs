use std::time::Duration;

use bach_model::DeviceId;
use calloop::LoopHandle;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use smithay::backend::input::{
    AbsolutePositionEvent, ButtonState, InputEvent, KeyState, KeyboardKeyEvent, PointerButtonEvent,
};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitEventLoop, WinitGraphicsBackend, WinitInput};
use smithay::reexports::winit::dpi::LogicalSize;
use smithay::reexports::winit::window::WindowAttributes;
use smithay::utils::Size;

use crate::wayland;

const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const MOUSE: DeviceId = DeviceId(0);
const OPENS_AT: (f64, f64) = (1280.0, 800.0);

pub type Window = WinitGraphicsBackend<GlesRenderer>;

pub trait Windowed: wayland::Host {
    fn window(&self) -> &Window;
    fn stops(&self);
    fn resized(&mut self);
    fn draws(&mut self);
    fn key(&mut self, code: u32, pressed: bool);
    fn points(&mut self, x: f64, y: f64);
    fn is_pointed_at(&self) -> bool;
}

pub fn stop_signals() -> Result<Signals, String> {
    Signals::new(&[Signal::SIGINT, Signal::SIGTERM])
        .map_err(|e| format!("cannot watch for stop signals: {e}"))
}

pub fn stops_on<S: Windowed>(
    handle: &LoopHandle<'static, S>,
    signals: Signals,
) -> Result<(), String> {
    handle
        .insert_source(signals, |_, _, state| state.stops())
        .map(drop)
        .map_err(|e| format!("cannot watch for stop signals: {e}"))
}

pub fn opens(title: &str) -> Result<(Window, WinitEventLoop), String> {
    let (wide, high) = OPENS_AT;
    let attributes = WindowAttributes::default()
        .with_surface_size(LogicalSize::new(wide, high))
        .with_title(title);
    winit::init_from_attributes(attributes)
        .map_err(|e| format!("cannot open the nested window: {e}"))
}

pub fn follows<S: Windowed>(
    handle: &LoopHandle<'static, S>,
    events: WinitEventLoop,
) -> Result<(), String> {
    handle
        .insert_source(events, |event, _, state| match event {
            WinitEvent::Redraw => state.draws(),
            WinitEvent::Resized { .. } => state.resized(),
            WinitEvent::CloseRequested => state.stops(),
            WinitEvent::Input(event) => input(state, event),
            WinitEvent::Focus(false) => {
                if let Some(server) = state.server() {
                    server.unfocused();
                }
            }
            _ => {}
        })
        .map_err(|e| format!("cannot watch the nested window: {e}"))?;
    handle
        .insert_source(Timer::from_duration(FRAME_INTERVAL), |_, _, state| {
            state.window().window().request_redraw();
            TimeoutAction::ToDuration(FRAME_INTERVAL)
        })
        .map(drop)
        .map_err(|e| format!("cannot pace the redraws: {e}"))
}

fn input<S: Windowed>(state: &mut S, event: InputEvent<WinitInput>) {
    match event {
        InputEvent::Keyboard { event } => {
            let code = event.key_code().raw().saturating_sub(8);
            state.key(code, event.state() == KeyState::Pressed);
        }
        InputEvent::PointerMotionAbsolute { event } => {
            let size = state.window().window_size();
            let at = event.position_transformed(Size::from((size.w, size.h)));
            state.points(at.x, at.y);
        }
        InputEvent::PointerButton { event } => {
            let down = event.state() == ButtonState::Pressed;
            let heard = !down || state.is_pointed_at();
            if let Some(server) = state.server().filter(|_| heard) {
                server.button(MOUSE, event.button_code(), down);
            }
        }
        InputEvent::PointerAxis { event } => {
            let heard = state.is_pointed_at();
            if let Some(server) = state.server().filter(|_| heard) {
                server.scroll(wayland::scrolled(&event));
            }
        }
        _ => {}
    }
}

use bach_model::{PlaceId, Point, Size as Room, Spot};
use calloop::{EventLoop, LoopHandle, LoopSignal};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Frame, Renderer};
use smithay::reexports::wayland_server::ListeningSocket;
use smithay::utils::{Physical, Rectangle, Size, Transform};

use crate::backend::paint;
use crate::backend::window::{self, Window, Windowed};
use crate::says;
use crate::watchdog::Pulse;
use crate::wayland::{self, Server, Textures};

const WINDOW: PlaceId = PlaceId(1);

struct State {
    handle: LoopHandle<'static, State>,
    signal: LoopSignal,
    window: Window,
    server: Option<Server>,
    textures: Textures<GlesTexture>,
    pulse: Pulse,
    frames: u64,
    unshown: bool,
    failure: Option<String>,
}

impl wayland::Host for State {
    fn handle(&self) -> &LoopHandle<'static, State> {
        &self.handle
    }

    fn pulse(&self) -> Pulse {
        self.pulse.clone()
    }

    fn server(&mut self) -> Option<&mut Server> {
        self.server.as_mut()
    }

    fn remark(&mut self, text: &str) {
        says::line(text);
    }

    fn note(&mut self, text: &str) {
        says::line(text);
    }
}

impl Windowed for State {
    fn window(&self) -> &Window {
        &self.window
    }

    fn stops(&self) {
        self.signal.stop();
    }

    fn resized(&mut self) {
        let size = self.window.window_size();
        if let Some(server) = self.server.as_mut() {
            server.screens(&[spot(size)]);
        }
    }

    fn draws(&mut self) {
        let drawn = draw(
            &mut self.window,
            self.server.as_mut(),
            &mut self.textures,
            self.frames,
            &mut self.unshown,
        );
        match drawn {
            Ok(()) => {
                self.frames = self.frames.wrapping_add(1);
                if let Some(server) = self.server.as_mut() {
                    server.tick();
                }
            }
            Err(error) => {
                self.failure = Some(error);
                self.signal.stop();
            }
        }
    }

    fn key(&mut self, code: u32, pressed: bool) {
        if let Some(server) = self.server.as_mut() {
            server.key(code, pressed);
        }
    }

    fn points(&mut self, x: f64, y: f64) {
        if let Some(server) = self.server.as_mut() {
            server.pointer_to(x, y);
        }
    }

    fn is_pointed_at(&self) -> bool {
        true
    }
}

pub fn run() -> Result<u64, String> {
    let mut event_loop: EventLoop<State> =
        EventLoop::try_new().map_err(|e| format!("cannot create the event loop: {e}"))?;
    let handle = event_loop.handle();
    window::stops_on(&handle, window::stop_signals()?)?;
    let (mut window, events) = window::opens("Bach")?;
    if let Err(why) = wayland::rounds_corners(window.renderer()) {
        says::line(&why);
    }
    let mut state = State {
        handle: handle.clone(),
        signal: event_loop.get_signal(),
        window,
        server: serve(&handle),
        textures: Textures::default(),
        pulse: Pulse::default(),
        frames: 0,
        unshown: false,
        failure: None,
    };
    if state.server.is_some() {
        state.window.window().set_cursor_visible(false);
    }
    state.resized();
    window::follows(&handle, events)?;
    event_loop
        .run(None, &mut state, |state| state.flush())
        .map_err(|e| format!("the event loop failed: {e}"))?;
    match state.failure {
        Some(error) => Err(error),
        None => Ok(state.frames),
    }
}

fn serve(handle: &LoopHandle<'static, State>) -> Option<Server> {
    let started = (|| {
        let mut server = Server::new()?;
        let listener = ListeningSocket::bind_auto("wayland", 1..33)
            .map_err(|e| format!("cannot open a Wayland socket: {e}"))?;
        let name = listener
            .socket_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        wayland::attach(handle, &mut server, listener)?;
        Ok::<_, String>((server, name))
    })();
    match started {
        Ok((server, name)) => {
            says::line(&format!(
                "Wayland clients can connect to {name}, and their windows show here"
            ));
            Some(server)
        }
        Err(error) => {
            says::line(&format!("{error}; going on without Wayland clients"));
            None
        }
    }
}

impl State {
    fn flush(&mut self) {
        let Some(server) = self.server.as_mut() else {
            return;
        };
        if let Err(error) = server.flush() {
            says::line(&error);
        }
        for app in server.farewells() {
            says::line(&app.shown);
        }
    }
}

fn spot(size: Size<i32, Physical>) -> Spot {
    let length = |length: i32| u32::try_from(length).unwrap_or(0);
    Spot {
        place: WINDOW,
        at: Point { x: 0, y: 0 },
        size: Room {
            width: length(size.w),
            height: length(size.h),
        },
    }
}

fn draw(
    window: &mut Window,
    server: Option<&mut Server>,
    textures: &mut Textures<GlesTexture>,
    frames: u64,
    unshown: &mut bool,
) -> Result<(), String> {
    let size = window.window_size();
    let whole = Rectangle::from_size(size);
    let pictures = server.map(|server| {
        let corner = Point { x: 0, y: 0 };
        let mut pictures = server.pictures(corner);
        pictures.extend(server.pointer(corner, 1.0));
        pictures
    });
    {
        let (renderer, mut framebuffer) = window
            .bind()
            .map_err(|e| format!("cannot bind the window: {e}"))?;
        let onto = wayland::Onto::upright(size.w, size.h);
        let pictures = pictures.as_deref().unwrap_or(&[]);
        let (imported, failed) = wayland::imported(renderer, pictures, textures, &onto);
        let mut frame = renderer
            .render(&mut framebuffer, size, Transform::Flipped180)
            .map_err(|e| format!("cannot start a frame: {e}"))?;
        paint(&mut frame, frames, crate::backend::Shown::default(), size)?;
        let drawn = wayland::shows::<GlesRenderer>(&mut frame, &imported, onto)?;
        if let Some(failed) = failed.or(drawn.refused)
            && !*unshown
        {
            *unshown = true;
            says::line(&format!("{failed}; such pictures are left out"));
        }
        let _sync = frame
            .finish()
            .map_err(|e| format!("cannot finish the frame: {e}"))?;
    }
    window
        .submit(Some(&[whole]))
        .map_err(|e| format!("cannot show the frame: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nested_window_is_one_screen_at_the_corner_of_the_desktop() {
        assert_eq!(
            spot(Size::from((800, 600))),
            Spot {
                place: WINDOW,
                at: Point { x: 0, y: 0 },
                size: Room {
                    width: 800,
                    height: 600
                },
            }
        );
        assert_eq!(
            spot(Size::from((0, 0))).size,
            Room {
                width: 0,
                height: 0
            }
        );
    }
}

use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_registry::{self, WlRegistry},
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

use crate::client::{connected, picture, say};

const WALLPAPER: &str = "wayland-scene: a wallpaper ";
pub const WINDOW: &str = "wayland-scene: a window ";
const LEFT: u32 = 0xffff_ffff;
const RIGHT: u32 = 0xff00_0000;
const GREEN: u32 = 0x8000_8000;
const OWN_SIZE: (u32, u32) = (400, 300);

#[derive(Default)]
struct Scene {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    layers: Option<ZwlrLayerShellV1>,
    shell: Option<XdgWmBase>,
    wallpaper: Told,
    window: Told,
    closed: bool,
}

#[derive(Default)]
struct Told {
    size: Option<(u32, u32)>,
    configured: bool,
    shown: Option<((u32, u32), WlBuffer)>,
}

impl Told {
    fn shows(
        &mut self,
        surface: &WlSurface,
        shm: &WlShm,
        handle: &QueueHandle<Scene>,
        colour: impl Fn(u32, u32) -> u32,
    ) -> Result<Option<(u32, u32)>, String> {
        let Some(size) = self.size.filter(|_| std::mem::take(&mut self.configured)) else {
            return Ok(None);
        };
        if self.shown.as_ref().is_some_and(|(shown, _)| *shown == size) {
            surface.commit();
            return Ok(None);
        }
        let (width, height) = size;
        let row: Vec<u8> = (0..width)
            .flat_map(|x| colour(x, width).to_le_bytes())
            .collect();
        let pixels = row.repeat(height as usize);
        let (picture, _) = picture(shm, size, Format::Argb8888, &pixels, handle)?;
        surface.attach(Some(&picture), 0, 0);
        surface.damage(0, 0, i32::MAX, i32::MAX);
        surface.commit();
        if let Some((_, old)) = self.shown.replace((size, picture)) {
            old.destroy();
        }
        Ok(Some(size))
    }
}

pub fn run() -> Result<(), String> {
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut scene = Scene::default();
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut scene)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    let (Some(compositor), Some(shm), Some(layers), Some(shell)) = (
        &scene.compositor,
        scene.shm.clone(),
        &scene.layers,
        &scene.shell,
    ) else {
        return Err(
            "the compositor offers no wl_compositor, wl_shm, zwlr_layer_shell_v1 or xdg_wm_base"
                .to_string(),
        );
    };
    let behind = compositor.create_surface(&handle, ());
    let role = layers.get_layer_surface(
        &behind,
        None,
        Layer::Background,
        "wallpaper".to_string(),
        &handle,
        (),
    );
    role.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
    role.set_exclusive_zone(-1);
    behind.commit();
    let front = compositor.create_surface(&handle, ());
    let window = shell.get_xdg_surface(&front, &handle, ());
    let top = window.get_toplevel(&handle, ());
    top.set_app_id("wayland-scene".to_string());
    front.commit();
    loop {
        queue
            .blocking_dispatch(&mut scene)
            .map_err(|e| format!("lost the compositor: {e}"))?;
        if scene.closed {
            return Ok(());
        }
        let halves = |x: u32, wide: u32| if x < wide / 2 { LEFT } else { RIGHT };
        if let Some((width, height)) = scene.wallpaper.shows(&behind, &shm, &handle, halves)? {
            say(&format!("{WALLPAPER}{width}x{height}"));
        }
        if let Some((width, height)) = scene.window.shows(&front, &shm, &handle, |_, _| GREEN)? {
            say(&format!("{WINDOW}{width}x{height}"));
        }
    }
}

impl Dispatch<WlRegistry, ()> for Scene {
    fn event(
        scene: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_compositor" => {
                scene.compositor = Some(registry.bind(name, version.min(4), handle, ()));
            }
            "wl_shm" => scene.shm = Some(registry.bind(name, 1, handle, ())),
            "zwlr_layer_shell_v1" => scene.layers = Some(registry.bind(name, 1, handle, ())),
            "xdg_wm_base" => scene.shell = Some(registry.bind(name, 1, handle, ())),
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Scene {
    fn event(
        scene: &mut Self,
        role: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                role.ack_configure(serial);
                scene.wallpaper.size = Some((width, height));
                scene.wallpaper.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => scene.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<XdgWmBase, ()> for Scene {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Scene {
    fn event(
        scene: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            scene.window.size = scene.window.size.or(Some(OWN_SIZE));
            scene.window.configured = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Scene {
    fn event(
        scene: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                let told = |length: i32| u32::try_from(length).ok().filter(|length| *length > 0);
                if let (Some(width), Some(height)) = (told(width), told(height)) {
                    scene.window.size = Some((width, height));
                }
            }
            xdg_toplevel::Event::Close => scene.closed = true,
            _ => {}
        }
    }
}

delegate_noop!(Scene: ignore WlBuffer);
delegate_noop!(Scene: ignore WlCompositor);
delegate_noop!(Scene: ignore WlShm);
delegate_noop!(Scene: ignore WlShmPool);
delegate_noop!(Scene: ignore WlSurface);
delegate_noop!(Scene: ignore ZwlrLayerShellV1);

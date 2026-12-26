use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self, Capability, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, ZwlrLayerSurfaceV1},
};

use crate::client::{connected, picture, say};

pub const STANDS: &str = "wayland-bar: stands ";
pub const CAN_BLUR: &str = "wayland-bar: the compositor blurs what apps ask for";
pub const CANNOT_BLUR: &str = "wayland-bar: the compositor blurs nothing for apps";
const USAGE: &str = "usage: cargo xtask wayland-bar HEIGHT [--blurred] (1 to 1000)";
const BLURRED: &str = "--blurred";
const HIGHEST: u32 = 1_000;

#[derive(Default)]
struct Bar {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    shell: Option<ZwlrLayerShellV1>,
    effects: Option<ExtBackgroundEffectManagerV1>,
    told: Option<(u32, u32)>,
    closed: bool,
    blurred: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wished {
    height: u32,
    blurred: bool,
}

fn wished(words: &[String]) -> Result<Wished, String> {
    let (height, blurred) = match words {
        [height] => (height, false),
        [height, flag] if flag == BLURRED => (height, true),
        _ => return Err(USAGE.to_string()),
    };
    match height.parse() {
        Ok(height @ 1..=HIGHEST) => Ok(Wished { height, blurred }),
        _ => Err(USAGE.to_string()),
    }
}

pub fn run(words: &[String]) -> Result<(), String> {
    let Wished { height, blurred } = wished(words)?;
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut bar = Bar {
        blurred,
        ..Bar::default()
    };
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut bar)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    let (Some(compositor), Some(shm), Some(shell)) = (&bar.compositor, &bar.shm, &bar.shell) else {
        return Err(
            "the compositor offers no wl_compositor, wl_shm or zwlr_layer_shell_v1".to_string(),
        );
    };
    let shm = shm.clone();
    let surface = compositor.create_surface(&handle, ());
    let role = shell.get_layer_surface(
        &surface,
        None,
        Layer::Top,
        "wayland-bar".to_string(),
        &handle,
        (),
    );
    role.set_size(0, height);
    role.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
    role.set_exclusive_zone(i32::try_from(height).map_err(|_| USAGE.to_string())?);
    let _effect = if blurred {
        let effects = bar
            .effects
            .as_ref()
            .ok_or("the compositor offers no ext_background_effect_manager_v1")?;
        let effect = effects.get_background_effect(&surface, &handle, ());
        let whole = compositor.create_region(&handle, ());
        whole.add(0, 0, i32::MAX, i32::MAX);
        effect.set_blur_region(Some(&whole));
        whole.destroy();
        Some(effect)
    } else {
        None
    };
    surface.commit();
    let mut shown: Option<((u32, u32), WlBuffer)> = None;
    loop {
        queue
            .blocking_dispatch(&mut bar)
            .map_err(|e| format!("lost the compositor: {e}"))?;
        if bar.closed {
            return Err("the compositor closed the bar".to_string());
        }
        let Some(told) = bar.told else { continue };
        if shown.as_ref().is_some_and(|(size, _)| *size == told) {
            continue;
        }
        let format = if blurred {
            Format::Argb8888
        } else {
            Format::Xrgb8888
        };
        let (picture, _) = picture(&shm, told, format, &[], &handle)?;
        surface.attach(Some(&picture), 0, 0);
        surface.damage(0, 0, i32::MAX, i32::MAX);
        surface.commit();
        if let Some((_, old)) = shown.replace((told, picture)) {
            old.destroy();
        }
        say(&format!("{STANDS}{}x{}", told.0, told.1));
    }
}

impl Dispatch<WlRegistry, ()> for Bar {
    fn event(
        bar: &mut Self,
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
                bar.compositor = Some(registry.bind(name, version.min(4), handle, ()));
            }
            "wl_shm" => bar.shm = Some(registry.bind(name, 1, handle, ())),
            "zwlr_layer_shell_v1" => bar.shell = Some(registry.bind(name, 1, handle, ())),
            "ext_background_effect_manager_v1" if bar.blurred => {
                bar.effects = Some(registry.bind(name, 1, handle, ()));
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Bar {
    fn event(
        _: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_background_effect_manager_v1::Event::Capabilities { flags } = event {
            let blurs = flags
                .into_result()
                .is_ok_and(|flags| flags.contains(Capability::Blur));
            say(if blurs { CAN_BLUR } else { CANNOT_BLUR });
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Bar {
    fn event(
        bar: &mut Self,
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
                bar.told = Some((width, height));
            }
            zwlr_layer_surface_v1::Event::Closed => bar.closed = true,
            _ => {}
        }
    }
}

delegate_noop!(Bar: ignore ExtBackgroundEffectSurfaceV1);
delegate_noop!(Bar: ignore WlBuffer);
delegate_noop!(Bar: ignore WlCompositor);
delegate_noop!(Bar: ignore WlRegion);
delegate_noop!(Bar: ignore WlShm);
delegate_noop!(Bar: ignore WlShmPool);
delegate_noop!(Bar: ignore WlSurface);
delegate_noop!(Bar: ignore ZwlrLayerShellV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_height_is_one_number_from_1_to_1000_and_a_blur_may_be_asked_for() {
        let words = |words: &[&str]| words.iter().map(ToString::to_string).collect::<Vec<_>>();
        for (given, height, blurred) in [
            (&["24"][..], 24, false),
            (&["1000"][..], 1000, false),
            (&["24", "--blurred"][..], 24, true),
        ] {
            assert_eq!(wished(&words(given)), Ok(Wished { height, blurred }));
        }
        for wrong in [
            &[][..],
            &["0"][..],
            &["1001"][..],
            &["-4"][..],
            &["wide"][..],
            &["24", "24"][..],
            &["--blurred"][..],
            &["--blurred", "24"][..],
            &["24", "--blurred", "--blurred"][..],
        ] {
            assert_eq!(wished(&words(wrong)), Err(USAGE.to_string()), "{wrong:?}");
        }
    }
}

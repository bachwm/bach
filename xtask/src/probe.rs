use std::collections::BTreeMap;
use std::io::BufRead;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_callback::WlCallback,
    wl_compositor::WlCompositor,
    wl_output::{self, WlOutput},
    wl_registry::WlRegistry,
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, event_created_child};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, Flags, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

use crate::client::{connected, picture, say};

pub const FRAMES: &str = "wayland-probe: frames ";
pub const LOST: &str = "wayland-probe: lost the compositor after ";
pub const REACHED: &str = "wayland-probe: checkpoint ";
pub const ASK: &str = "checkpoint ";
pub const WINDOW: &str = "wayland-probe: a window, room ";
pub const SIZED: &str = "wayland-probe: a window, size ";
pub const OUTPUTS: &str = "wayland-probe: outputs ";
pub const NO_OUTPUT: &str = "none";
const EVERY: Duration = Duration::from_millis(100);
const SIDE: i32 = 1;
const XRGB: u32 = u32::from_le_bytes(*b"XR24");
const PIXEL: [u8; 4] = [0xc0, 0x80, 0x40, 0xff];

#[derive(Default)]
struct Probe {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    shell: Option<XdgWmBase>,
    room: Option<(i32, i32)>,
    size: Option<(i32, i32)>,
    outputs: BTreeMap<u32, Output>,
    outputs_said: Option<String>,
    answered: bool,
    frames: u64,
    waiting: bool,
    marks: Checkpoints,
    card: Option<ZwpLinuxDmabufV1>,
    made: Option<Option<WlBuffer>>,
}

#[derive(Clone, Default)]
struct Output {
    bound: Option<WlOutput>,
    name: Option<String>,
    mode: Option<(i32, i32)>,
    done: bool,
}

impl Probe {
    fn tell_outputs(&mut self) {
        let told = outputs_line(
            self.outputs
                .values()
                .filter(|output| output.done)
                .map(|output| {
                    let (width, height) = output.mode.unwrap_or_default();
                    let name = output.name.clone().unwrap_or_default();
                    format!("{name} {width}x{height}")
                }),
        );
        if self.outputs_said.as_ref() != Some(&told) {
            say(&format!("{OUTPUTS}{told}"));
            self.outputs_said = Some(told);
        }
    }
}

pub fn outputs_line(outputs: impl Iterator<Item = String>) -> String {
    let mut all: Vec<String> = outputs.collect();
    all.sort();
    if all.is_empty() {
        String::from(NO_OUTPUT)
    } else {
        all.join(", ")
    }
}

#[derive(Default)]
pub struct Checkpoints {
    asked: Option<(u64, u64)>,
}

impl Checkpoints {
    pub fn ask(&mut self, checkpoint: u64, next_request: u64) {
        self.asked = Some((checkpoint, next_request));
    }

    pub fn done(&mut self, request: u64) -> Option<u64> {
        match self.asked {
            Some((checkpoint, first)) if request >= first => {
                self.asked = None;
                Some(checkpoint)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub width: i32,
    pub height: i32,
    pub stride: u32,
}

pub fn card(words: &[String]) -> Result<Option<Card>, String> {
    let wrong = || String::from("usage: cargo xtask wayland-probe [--card WIDTH HEIGHT STRIDE]");
    match words {
        [] => Ok(None),
        [flag, width, height, stride] if flag == "--card" => Ok(Some(Card {
            width: width.parse().map_err(|_| wrong())?,
            height: height.parse().map_err(|_| wrong())?,
            stride: stride.parse().map_err(|_| wrong())?,
        })),
        _ => Err(wrong()),
    }
}

pub fn run(words: &[String]) -> Result<(), String> {
    let card = card(words)?;
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut probe = Probe::default();
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut probe)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    queue
        .roundtrip(&mut probe)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    probe.tell_outputs();
    let compositor = probe
        .compositor
        .clone()
        .ok_or("the compositor offers no wl_compositor")?;
    let shm = probe.shm.clone().ok_or("the compositor offers no wl_shm")?;
    let shell = probe
        .shell
        .clone()
        .ok_or("the compositor offers no xdg_wm_base")?;
    let buffer = match card {
        Some(card) => from_the_card(card, &mut probe, &mut queue)?,
        None => picture(&shm, (1, 1), wl_shm::Format::Argb8888, &PIXEL, &handle)?.0,
    };
    let (width, height) = card.map_or((SIDE, SIDE), |card| (card.width, card.height));
    let surface = compositor.create_surface(&handle, ());
    let window = shell.get_xdg_surface(&surface, &handle, ());
    let _top = window.get_toplevel(&handle, ());
    surface.commit();
    while !probe.answered {
        if let Err(error) = queue.blocking_dispatch(&mut probe) {
            say(&format!("{LOST}0 frames: {error}"));
            return Err(format!(
                "lost the compositor before its window was answered: {error}"
            ));
        }
        probe.tell_outputs();
    }
    let mut room = probe.room.unwrap_or_default();
    say(&format!("{WINDOW}{}x{}", room.0, room.1));
    let mut size = None;
    let asked = match card {
        Some(_) => Arc::default(),
        None => listen(),
    };
    let mut seen = 0;
    let mut requests: u64 = 0;
    let mut told = Instant::now();
    say(&format!("{FRAMES}0"));
    loop {
        let now = asked.load(Ordering::Acquire);
        if now > seen {
            seen = now;
            probe.marks.ask(now, requests);
        }
        if !probe.waiting {
            surface.attach(Some(&buffer), 0, 0);
            surface.damage(0, 0, width, height);
            surface.frame(&handle, requests);
            surface.commit();
            requests += 1;
            probe.waiting = true;
        }
        if let Err(error) = queue.blocking_dispatch(&mut probe) {
            say(&format!("{LOST}{} frames: {error}", probe.frames));
            return Err(format!("lost the compositor: {error}"));
        }
        probe.tell_outputs();
        if let Some(now) = probe.room
            && now != room
        {
            room = now;
            say(&format!("{WINDOW}{}x{}", room.0, room.1));
        }
        if probe.size != size
            && let Some((width, height)) = probe.size
        {
            size = probe.size;
            say(&format!("{SIZED}{width}x{height}"));
        }
        if told.elapsed() >= EVERY {
            told = Instant::now();
            say(&format!("{FRAMES}{}", probe.frames));
        }
    }
}

fn from_the_card(
    card: Card,
    probe: &mut Probe,
    queue: &mut EventQueue<Probe>,
) -> Result<WlBuffer, String> {
    let door = probe
        .card
        .clone()
        .ok_or("the compositor takes no pictures of the graphics card")?;
    let plan = door.create_params(&queue.handle(), ());
    plan.add(std::io::stdin().as_fd(), 0, 0, card.stride, 0, 0);
    plan.create(card.width, card.height, XRGB, Flags::empty());
    while probe.made.is_none() {
        queue
            .blocking_dispatch(probe)
            .map_err(|e| format!("lost the compositor before it answered a picture: {e}"))?;
    }
    probe
        .made
        .take()
        .flatten()
        .ok_or_else(|| String::from("the compositor cannot use a picture of the graphics card"))
}

pub fn frames(line: &str) -> Option<u64> {
    line.strip_prefix(FRAMES)?.trim().parse().ok()
}

pub fn reached(line: &str) -> Option<u64> {
    line.strip_prefix(REACHED)?.trim().parse().ok()
}

pub fn outputs(line: &str) -> Option<String> {
    Some(line.strip_prefix(OUTPUTS)?.trim().to_string())
}

pub fn window(line: &str) -> Option<(u32, u32)> {
    measured(line.strip_prefix(WINDOW)?)
}

pub fn sized(line: &str) -> Option<(u32, u32)> {
    measured(line.strip_prefix(SIZED)?)
}

fn measured(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.trim().split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

fn listen() -> Arc<AtomicU64> {
    let asked = Arc::new(AtomicU64::new(0));
    let told = Arc::clone(&asked);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(checkpoint) = line
                .strip_prefix(ASK)
                .and_then(|number| number.trim().parse().ok())
            {
                told.fetch_max(checkpoint, Ordering::AcqRel);
            }
        }
    });
    asked
}

impl Dispatch<ZwpLinuxBufferParamsV1, ()> for Probe {
    fn event(
        probe: &mut Self,
        _: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_linux_buffer_params_v1::Event::Created { buffer } => {
                probe.made = Some(Some(buffer));
            }
            zwp_linux_buffer_params_v1::Event::Failed => probe.made = Some(None),
            _ => {}
        }
    }

    event_created_child!(Probe, ZwpLinuxBufferParamsV1, [
        zwp_linux_buffer_params_v1::EVT_CREATED_OPCODE => (WlBuffer, ()),
    ]);
}

impl Dispatch<WlRegistry, ()> for Probe {
    fn event(
        probe: &mut Self,
        registry: &WlRegistry,
        event: wayland_client::protocol::wl_registry::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    probe.compositor = Some(registry.bind(name, version.min(4), handle, ()));
                }
                "wl_shm" => probe.shm = Some(registry.bind(name, 1, handle, ())),
                "zwp_linux_dmabuf_v1" => {
                    probe.card = Some(registry.bind(name, version.min(3), handle, ()));
                }
                "xdg_wm_base" => {
                    probe.shell = Some(registry.bind(name, version.min(5), handle, ()));
                }
                "wl_output" if version >= 4 => {
                    let bound: WlOutput = registry.bind(name, 4, handle, name);
                    probe.outputs.insert(
                        name,
                        Output {
                            bound: Some(bound),
                            ..Output::default()
                        },
                    );
                }
                _ => {}
            }
        } else if let wayland_client::protocol::wl_registry::Event::GlobalRemove { name } = event
            && let Some(bound) = probe.outputs.remove(&name).and_then(|output| output.bound)
        {
            bound.release();
        }
    }
}

impl Dispatch<WlOutput, u32> for Probe {
    fn event(
        probe: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = probe.outputs.get_mut(name) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => output.name = Some(name),
            wl_output::Event::Mode {
                flags: wayland_client::WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => output.mode = Some((width, height)),
            wl_output::Event::Done => output.done = true,
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, u64> for Probe {
    fn event(
        probe: &mut Self,
        _: &WlCallback,
        event: wayland_client::protocol::wl_callback::Event,
        request: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_callback::Event::Done { .. } = event {
            probe.frames += 1;
            probe.waiting = false;
            if let Some(checkpoint) = probe.marks.done(*request) {
                say(&format!("{REACHED}{checkpoint}"));
            }
        }
    }
}

impl Dispatch<XdgWmBase, ()> for Probe {
    fn event(
        _: &mut Self,
        shell: &XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            shell.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Probe {
    fn event(
        probe: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            probe.answered = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Probe {
    fn event(
        probe: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::ConfigureBounds { width, height } => {
                probe.room = Some((width, height));
            }
            xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                probe.size = Some((width, height));
            }
            _ => {}
        }
    }
}

macro_rules! ignore {
    ($($interface:ty),*) => {
        $(
            impl Dispatch<$interface, ()> for Probe {
                fn event(
                    _: &mut Self,
                    _: &$interface,
                    _: <$interface as wayland_client::Proxy>::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                }
            }
        )*
    };
}

ignore!(
    WlCompositor,
    WlShm,
    WlShmPool,
    WlBuffer,
    WlSurface,
    ZwpLinuxDmabufV1
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_count_is_read_from_the_probe_s_lines() {
        assert_eq!(frames("wayland-probe: frames 42"), Some(42));
        assert_eq!(frames("wayland-probe: frames 0\n"), Some(0));
        assert_eq!(
            frames("wayland-probe: lost the compositor after 3 frames"),
            None
        );
        assert_eq!(frames("bach: frames 9"), None);
        assert_eq!(reached("wayland-probe: checkpoint 7"), Some(7));
        assert_eq!(reached("wayland-probe: frames 7"), None);
        assert_eq!(
            window("wayland-probe: a window, room 1280x720"),
            Some((1280, 720))
        );
        assert_eq!(window("wayland-probe: a window, room 1280"), None);
        assert_eq!(
            sized("wayland-probe: a window, size 512x768"),
            Some((512, 768))
        );
        assert_eq!(window("wayland-probe: a window, size 512x768"), None);
        assert_eq!(sized("wayland-probe: a window, room 512x768"), None);
        assert_eq!(
            outputs("wayland-probe: outputs DP-1 1024x768, DP-2 800x600"),
            Some(String::from("DP-1 1024x768, DP-2 800x600"))
        );
        assert_eq!(outputs("wayland-probe: frames 7"), None);
        assert_eq!(window("wayland-probe: frames 7"), None);
    }

    #[test]
    fn the_outputs_are_said_in_order_and_none_when_there_are_none() {
        assert_eq!(outputs_line(std::iter::empty()), NO_OUTPUT);
        assert_eq!(
            outputs_line(
                ["Virtual-2 800x600", "Virtual-1 1024x768"]
                    .into_iter()
                    .map(String::from)
            ),
            "Virtual-1 1024x768, Virtual-2 800x600"
        );
    }

    #[test]
    fn a_picture_of_the_card_is_asked_for_with_its_size_and_stride() {
        let words = |line: &str| -> Vec<String> { line.split(' ').map(String::from).collect() };
        assert_eq!(card(&[]), Ok(None));
        assert_eq!(
            card(&words("--card 64 32 256")),
            Ok(Some(Card {
                width: 64,
                height: 32,
                stride: 256
            }))
        );
        assert!(card(&words("--card 64 32")).is_err());
        assert!(card(&words("--card 64 32 wide")).is_err());
        assert!(card(&words("--shared 64 32 256")).is_err());
    }

    #[test]
    fn a_callback_asked_for_before_the_checkpoint_does_not_reach_it() {
        let mut marks = Checkpoints::default();
        marks.ask(1, 6);
        assert_eq!(marks.done(5), None);
        assert_eq!(marks.done(6), Some(1));
        assert_eq!(marks.done(7), None);
    }

    #[test]
    fn a_later_checkpoint_replaces_one_not_yet_reached() {
        let mut marks = Checkpoints::default();
        marks.ask(1, 3);
        marks.ask(2, 9);
        assert_eq!(marks.done(4), None);
        assert_eq!(marks.done(9), Some(2));
    }
}

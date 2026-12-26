use std::io::{Read, Seek, SeekFrom};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_output::{self, WlOutput},
    wl_registry::{self, WlRegistry},
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, Flags, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::client::{BYTES, connected, picture, say};
use crate::probe::Card;

pub const RECORDS: &str = "wayland-capture: records ";
pub const PICTURES: &str = "wayland-capture: pictures ";
pub const STOPPED: &str = "wayland-capture: stopped";
const USAGE: &str =
    "usage: cargo xtask wayland-capture [--window] [--pictures N] [--card WIDTH HEIGHT STRIDE]";
const XRGB: u32 = u32::from_le_bytes(*b"XR24");
const EVERY: Duration = Duration::from_millis(100);
const FEW_WITHIN: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub window: bool,
    pub pictures: Option<u64>,
    pub card: Option<Card>,
}

pub fn asked(words: &[String]) -> Result<Asked, String> {
    let wrong = || USAGE.to_string();
    let mut asked = Asked::default();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut number = || {
            let word = words.next().ok_or_else(wrong)?;
            word.parse::<u32>().map_err(|_| wrong())
        };
        match word.as_str() {
            "--window" => asked.window = true,
            "--pictures" => asked.pictures = Some(u64::from(number()?)),
            "--card" => {
                let (width, height, stride) = (number()?, number()?, number()?);
                asked.card = Some(Card {
                    width: i32::try_from(width).map_err(|_| wrong())?,
                    height: i32::try_from(height).map_err(|_| wrong())?,
                    stride,
                });
            }
            _ => return Err(wrong()),
        }
    }
    Ok(asked)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub pictures: u64,
    pub lit: Option<usize>,
    pub ever_lit: u64,
}

pub fn pictures(line: &str) -> Option<Seen> {
    let (pictures, lit) = line.strip_prefix(PICTURES)?.split_once(", lit pixels ")?;
    let (lit, ever_lit) = lit.split_once(", not black so far ")?;
    Some(Seen {
        pictures: pictures.parse().ok()?,
        lit: match lit.trim() {
            "unread" => None,
            lit => Some(lit.parse().ok()?),
        },
        ever_lit: ever_lit.trim().parse().ok()?,
    })
}

pub fn lit_pixels(pixels: &[u8]) -> usize {
    let lit = |pixel: &&[u8]| pixel.iter().take(3).any(|part| *part != 0);
    pixels.chunks_exact(BYTES as usize).filter(lit).count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Ready,
    Failed(Option<FailureReason>),
}

#[derive(Default)]
struct Recorder {
    outputs: Vec<(WlOutput, String)>,
    shm: Option<WlShm>,
    sources: Option<ExtOutputImageCaptureSourceManagerV1>,
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    lists: Option<u32>,
    listed: bool,
    window_sources: Option<ExtForeignToplevelImageCaptureSourceManagerV1>,
    manager: Option<ExtImageCopyCaptureManagerV1>,
    pictures: Option<ZwpLinuxDmabufV1>,
    made: Option<Option<WlBuffer>>,
    size: Option<(u32, u32)>,
    told: bool,
    stopped: bool,
    ended: Option<End>,
}

impl Recorder {
    fn screen(&self, handle: &QueueHandle<Recorder>) -> Option<(ExtImageCaptureSourceV1, String)> {
        let (output, name) = self.outputs.first()?;
        let sources = self.sources.as_ref()?;
        Some((sources.create_source(output, handle, ()), name.clone()))
    }

    fn window(&self, handle: &QueueHandle<Recorder>) -> Option<(ExtImageCaptureSourceV1, String)> {
        let (window, name) = self.windows.first()?;
        let sources = self.window_sources.as_ref()?;
        Some((sources.create_source(window, handle, ()), name.clone()))
    }
}

type Queue = EventQueue<Recorder>;

fn waits(queue: &mut Queue, recorder: &mut Recorder) -> Result<(), String> {
    queue
        .blocking_dispatch(recorder)
        .map(drop)
        .map_err(|e| format!("lost the compositor: {e}"))
}

pub fn run(words: &[String]) -> Result<(), String> {
    let asked = asked(words)?;
    if asked.pictures.is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(FEW_WITHIN);
            say("wayland-capture: the pictures did not come in time");
            std::process::exit(1);
        });
    }
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut recorder = Recorder::default();
    let registry = connection.display().get_registry(&handle, ());
    let mut turns = |recorder: &mut Recorder| {
        for _ in 0..2 {
            queue
                .roundtrip(recorder)
                .map_err(|e| format!("the compositor did not answer: {e}"))?;
        }
        Ok::<(), String>(())
    };
    turns(&mut recorder)?;
    let lists = recorder.lists.filter(|_| asked.window);
    let list: Option<ExtForeignToplevelListV1> =
        lists.map(|name| registry.bind(name, 1, &handle, ()));
    turns(&mut recorder)?;
    recorder.outputs.sort_by(|one, other| one.1.cmp(&other.1));
    let named = if asked.window {
        recorder.window(&handle)
    } else {
        recorder.screen(&handle)
    };
    let (Some((source, name)), Some(shm), Some(manager)) =
        (named, recorder.shm.clone(), recorder.manager.clone())
    else {
        return Err(format!(
            "the compositor shows no {}, or lets no app capture one with ext-image-copy-capture",
            if asked.window { "window" } else { "output" }
        ));
    };
    if let Some(list) = list {
        list.stop();
        while !recorder.listed {
            queue
                .blocking_dispatch(&mut recorder)
                .map_err(|e| format!("the compositor did not end its list: {e}"))?;
        }
        list.destroy();
    }
    for (window, _) in recorder.windows.drain(..) {
        window.destroy();
    }
    let options = if asked.window {
        Options::empty()
    } else {
        Options::PaintCursors
    };
    let session = manager.create_session(&source, options, &handle, ());
    let mut taken = 0;
    let mut ever_lit = 0;
    let mut was_black = false;
    let mut unsaid = None::<String>;
    let mut said = None::<Instant>;
    let mut records = None;
    loop {
        while !recorder.told && !recorder.stopped {
            waits(&mut queue, &mut recorder)?;
        }
        if recorder.stopped {
            if let Some(line) = unsaid {
                say(&line);
            }
            say(STOPPED);
            return Ok(());
        }
        recorder.told = false;
        let size = recorder.size.ok_or("the compositor told no size")?;
        if records != Some(size) {
            say(&format!("{RECORDS}{name} {}x{}", size.0, size.1));
            records = Some(size);
        }
        let (buffer, mut file) = match asked.card {
            Some(card) => (from_the_card(card, &mut recorder, &mut queue)?, None),
            None => {
                let (buffer, file) = picture(&shm, size, Format::Xrgb8888, &[], &handle)?;
                (buffer, Some(file))
            }
        };
        while !recorder.told && !recorder.stopped {
            let frame = session.create_frame(&handle, ());
            frame.attach_buffer(&buffer);
            frame.damage_buffer(0, 0, i32::MAX, i32::MAX);
            frame.capture();
            while recorder.ended.is_none() {
                waits(&mut queue, &mut recorder)?;
            }
            frame.destroy();
            match recorder.ended.take() {
                Some(End::Ready) => taken += 1,
                Some(End::Failed(Some(FailureReason::Stopped))) => break,
                Some(End::Failed(Some(FailureReason::BufferConstraints)))
                    if asked.card.is_none() =>
                {
                    break;
                }
                failed => return Err(format!("a capture failed: {failed:?}")),
            }
            let lit = match file.as_mut() {
                Some(file) => Some(lit_pixels(&whole(file)?)),
                None => None,
            };
            ever_lit += u64::from(lit.is_some_and(|lit| lit > 0));
            let turned = std::mem::replace(&mut was_black, lit == Some(0)) != was_black;
            let last = asked.pictures.is_some_and(|wanted| taken >= wanted);
            let lit = lit.map_or("unread".to_string(), |lit| lit.to_string());
            let line = format!("{PICTURES}{taken}, lit pixels {lit}, not black so far {ever_lit}");
            if last || turned || said.is_none_or(|said| said.elapsed() >= EVERY) {
                said = Some(Instant::now());
                say(&line);
                unsaid = None;
            } else {
                unsaid = Some(line);
            }
            if last {
                return Ok(());
            }
        }
        buffer.destroy();
    }
}

fn whole(file: &mut std::fs::File) -> Result<Vec<u8>, String> {
    let mut pixels = Vec::new();
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.read_to_end(&mut pixels))
        .map_err(|e| format!("cannot read the captured picture: {e}"))?;
    Ok(pixels)
}

fn from_the_card(
    card: Card,
    recorder: &mut Recorder,
    queue: &mut Queue,
) -> Result<WlBuffer, String> {
    let door = recorder
        .pictures
        .clone()
        .ok_or("the compositor takes no pictures of the graphics card")?;
    let plan = door.create_params(&queue.handle(), ());
    plan.add(std::io::stdin().as_fd(), 0, 0, card.stride, 0, 0);
    plan.create(card.width, card.height, XRGB, Flags::empty());
    while recorder.made.is_none() {
        waits(queue, recorder)?;
    }
    recorder
        .made
        .take()
        .flatten()
        .ok_or_else(|| "the compositor cannot use a picture of the graphics card".to_string())
}

impl Dispatch<WlRegistry, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _connection: &Connection,
        handle: &QueueHandle<Recorder>,
    ) {
        let wl_registry::Event::Global {
            name, interface, ..
        } = event
        else {
            return;
        };
        match interface.as_str() {
            "wl_output" => {
                let output = registry.bind(name, 4, handle, ());
                state.outputs.push((output, String::new()));
            }
            "wl_shm" => state.shm = Some(registry.bind(name, 1, handle, ())),
            "zwp_linux_dmabuf_v1" => state.pictures = Some(registry.bind(name, 3, handle, ())),
            "ext_output_image_capture_source_manager_v1" => {
                state.sources = Some(registry.bind(name, 1, handle, ()));
            }
            "ext_foreign_toplevel_list_v1" => {
                state.lists = Some(name);
            }
            "ext_foreign_toplevel_image_capture_source_manager_v1" => {
                state.window_sources = Some(registry.bind(name, 1, handle, ()));
            }
            "ext_image_copy_capture_manager_v1" => {
                state.manager = Some(registry.bind(name, 1, handle, ()));
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        output: &WlOutput,
        event: wl_output::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some((_, known)) = state.outputs.iter_mut().find(|(one, _)| one == output)
        {
            *known = name;
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        _list: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        match event {
            ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } => {
                state.windows.push((toplevel, String::new()));
            }
            ext_foreign_toplevel_list_v1::Event::Finished => state.listed = true,
            _ => {}
        }
    }

    wayland_client::event_created_child!(Recorder, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        window: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        match event {
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                let mut windows = state.windows.iter_mut();
                if let Some((_, known)) = windows.find(|(one, _)| one == window) {
                    *known = format!("window {identifier}");
                }
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                state.windows.retain(|(one, _)| one != window);
                window.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        _session: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                state.size = Some((width, height));
            }
            ext_image_copy_capture_session_v1::Event::Done => state.told = true,
            ext_image_copy_capture_session_v1::Event::Stopped => state.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        _frame: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => state.ended = Some(End::Ready),
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                state.ended = Some(End::Failed(match reason {
                    WEnum::Value(reason) => Some(reason),
                    WEnum::Unknown(_) => None,
                }));
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, ()> for Recorder {
    fn event(
        state: &mut Recorder,
        _plan: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        _data: &(),
        _connection: &Connection,
        _handle: &QueueHandle<Recorder>,
    ) {
        state.made = Some(match event {
            zwp_linux_buffer_params_v1::Event::Created { buffer } => Some(buffer),
            _ => None,
        });
    }

    wayland_client::event_created_child!(Recorder, ZwpLinuxBufferParamsV1, [
        zwp_linux_buffer_params_v1::EVT_CREATED_OPCODE => (WlBuffer, ()),
    ]);
}

delegate_noop!(Recorder: ignore WlShm);
delegate_noop!(Recorder: WlShmPool);
delegate_noop!(Recorder: ignore WlBuffer);
delegate_noop!(Recorder: ignore ZwpLinuxDmabufV1);
delegate_noop!(Recorder: ExtImageCaptureSourceV1);
delegate_noop!(Recorder: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Recorder: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Recorder: ExtImageCopyCaptureManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn a_recorder_is_told_how_many_pictures_and_where_to() {
        assert_eq!(asked(&[]), Ok(Asked::default()));
        let card = Card {
            width: 1024,
            height: 768,
            stride: 4096,
        };
        assert_eq!(
            asked(&words("--pictures 3 --card 1024 768 4096")),
            Ok(Asked {
                pictures: Some(3),
                card: Some(card),
                window: false,
            })
        );
        let window = Asked {
            window: true,
            ..Asked::default()
        };
        assert_eq!(asked(&words("--window")), Ok(window));
        for wrong in ["--pictures", "--pictures x", "--card 1 2", "fast"] {
            assert_eq!(asked(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
    }

    #[test]
    fn what_a_recorder_says_of_its_pictures_is_read() {
        let seen = |pictures, lit, ever_lit| {
            Some(Seen {
                pictures,
                lit,
                ever_lit,
            })
        };
        assert_eq!(
            pictures(&format!("{PICTURES}7, lit pixels 12, not black so far 5")),
            seen(7, Some(12), 5)
        );
        assert_eq!(
            pictures(&format!(
                "{PICTURES}7, lit pixels unread, not black so far 0"
            )),
            seen(7, None, 0)
        );
        assert_eq!(pictures(&format!("{PICTURES}7")), None);
        assert_eq!(pictures(&format!("{PICTURES}7, lit pixels 12")), None);
        assert_eq!(pictures(STOPPED), None);
    }

    #[test]
    fn a_pixel_counts_as_lit_by_its_colour_and_not_by_what_fills_its_fourth_byte() {
        assert_eq!(lit_pixels(&[0, 0, 0, 255, 0, 0, 0, 0, 0, 1, 0, 0]), 1);
    }
}

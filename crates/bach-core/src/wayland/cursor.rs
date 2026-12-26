use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bach_model::Point;
use smithay::input::pointer::{CursorIcon, CursorImageAttributes, CursorImageStatus};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::compositor::{SurfaceAttributes, with_states};
use xcursor::parser::{Image, parse_xcursor};

use super::Server;
use super::drawn::{Onto, Picture};
use super::theme::{self, Theme};

type At = smithay::utils::Point<f64, Logical>;

pub(super) const SIZE: u32 = 24;
const SIZES: RangeInclusive<u32> = 8..=128;
pub(super) const WIDEST: i32 = 256;
const LARGEST: u32 = 512;
const FILE_CAP: u64 = 4 << 20;
const KEPT: usize = 32;
const FRAMES: usize = 64;
const DRAWN_AT: u32 = 24;
const IMAGES: u64 = 1024;
const IMAGE: u64 = 0xfffd_0002;
const ART: [&str; 20] = [
    "X           ",
    "XX          ",
    "X.X         ",
    "X..X        ",
    "X...X       ",
    "X....X      ",
    "X.....X     ",
    "X......X    ",
    "X.......X   ",
    "X........X  ",
    "X.........X ",
    "X..........X",
    "X......XXXXX",
    "X...X..X    ",
    "X..XX..X    ",
    "X.X  X..X   ",
    "XX   X..X   ",
    "X     X..X  ",
    "      X..X  ",
    "       XX   ",
];

#[derive(Debug)]
pub struct Arrow {
    pub(super) id: u64,
    pub(super) width: i32,
    pub(super) height: i32,
    hot: (u32, u32),
    nominal: u32,
    pub(super) pixels: Vec<u8>,
}

impl Arrow {
    fn placed(&self, at: At, size: u32) -> Rectangle<f64, Logical> {
        let share = f64::from(size) / f64::from(self.nominal.max(1));
        Rectangle::new(
            (
                at.x - f64::from(self.hot.0) * share,
                at.y - f64::from(self.hot.1) * share,
            )
                .into(),
            (
                f64::from(self.width) * share,
                f64::from(self.height) * share,
            )
                .into(),
        )
    }
}

#[derive(Debug, PartialEq)]
enum Shows {
    Ours(CursorIcon),
    App(WlSurface),
    Hidden,
}

type Load = Box<dyn FnMut(CursorIcon, u32) -> Option<Vec<(Arrow, u32)>> + Send>;
type Answer = ((CursorIcon, u32), Option<Vec<(Arrow, u32)>>);

struct Loader {
    asks: SyncSender<(CursorIcon, u32)>,
    answers: Receiver<Answer>,
    asked: HashSet<(CursorIcon, u32)>,
}

impl Loader {
    fn start(mut load: Load) -> Option<Loader> {
        let (asks, asked) = sync_channel::<(CursorIcon, u32)>(KEPT);
        let (answer, answers) = sync_channel::<Answer>(KEPT);
        std::thread::Builder::new()
            .name(String::from("bach-cursor"))
            .spawn(move || {
                while let Ok((icon, target)) = asked.recv() {
                    let made = load(icon, target);
                    if answer.send(((icon, target), made)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Loader {
            asks,
            answers,
            asked: HashSet::new(),
        })
    }
}

fn from_theme(name: String) -> Load {
    let mut theme: Option<Theme> = None;
    Box::new(move |icon, target| {
        let theme = theme.get_or_insert_with(|| Theme::load(&name, &theme::from_environment()));
        themed(theme, icon, target).or_else(|| themed(theme, CursorIcon::Default, target))
    })
}

fn themed(theme: &Theme, icon: CursorIcon, target: u32) -> Option<Vec<(Arrow, u32)>> {
    std::iter::once(icon.name())
        .chain(icon.alt_names().iter().copied())
        .find_map(|name| theme.find(name).and_then(|path| from_file(&path, target)))
}

pub(super) struct Cursor {
    shows: Shows,
    theme: Option<Load>,
    loader: Option<Loader>,
    size: u32,
    kept: HashMap<(CursorIcon, u32), Frames>,
    plain: HashMap<u32, Frames>,
    made: u64,
    turns: Option<Turns>,
}

type Frames = Arc<[(Arc<Arrow>, u32)]>;
type Lasts = Option<Duration>;

struct Turns {
    at: Instant,
    spot: At,
    frames: Frames,
}

impl Cursor {
    pub(super) fn new(theme: Option<String>, size: Option<String>) -> Cursor {
        Cursor::loading(theme.map(from_theme), size)
    }

    fn loading(theme: Option<Load>, size: Option<String>) -> Cursor {
        Cursor {
            shows: Shows::Ours(CursorIcon::Default),
            theme,
            loader: None,
            size: size
                .and_then(|size| size.trim().parse().ok())
                .filter(|size| SIZES.contains(size))
                .unwrap_or(SIZE),
            kept: HashMap::new(),
            plain: HashMap::new(),
            made: 0,
            turns: None,
        }
    }

    pub(super) fn from_settings() -> Cursor {
        if cfg!(test) {
            return Cursor::new(None, None);
        }
        let theme = std::env::var("XCURSOR_THEME")
            .ok()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| String::from("default"));
        Cursor::new(Some(theme), std::env::var("XCURSOR_SIZE").ok())
    }

    #[cfg(test)]
    pub(super) fn shape(&self) -> Option<CursorIcon> {
        match self.shows {
            Shows::Ours(icon) => Some(icon),
            Shows::App(_) | Shows::Hidden => None,
        }
    }

    pub(super) fn told(&mut self, image: CursorImageStatus) {
        self.shows = match image {
            CursorImageStatus::Hidden => Shows::Hidden,
            CursorImageStatus::Named(icon) => Shows::Ours(icon),
            CursorImageStatus::Surface(surface) => Shows::App(surface),
        };
    }

    fn frames(&mut self, icon: CursorIcon, scale: f64) -> Frames {
        let target = (f64::from(self.size) * scale)
            .round()
            .clamp(1.0, f64::from(LARGEST)) as u32;
        self.heard();
        if let Some(frames) = self.kept.get(&(icon, target)) {
            return frames.clone();
        }
        self.ask(icon, target);
        self.plain(target)
    }

    fn heard(&mut self) {
        let Some(loader) = &mut self.loader else {
            return;
        };
        let mut answers = Vec::new();
        while answers.len() < KEPT
            && let Ok(answer) = loader.answers.try_recv()
        {
            loader.asked.remove(&answer.0);
            answers.push(answer);
        }
        for (key, made) in answers {
            let frames = match made {
                Some(made) => self.numbered(made),
                None => self.plain(key.1),
            };
            if self.kept.len() >= KEPT {
                self.kept.clear();
            }
            self.kept.insert(key, frames);
        }
    }

    fn ask(&mut self, icon: CursorIcon, target: u32) {
        if self.loader.is_none() {
            let Some(theme) = self.theme.take() else {
                return;
            };
            self.loader = Loader::start(theme);
        }
        let Some(loader) = &mut self.loader else {
            return;
        };
        let key = (icon, target);
        if loader.asked.contains(&key) || loader.asked.len() >= KEPT {
            return;
        }
        if loader.asks.try_send(key).is_ok() {
            loader.asked.insert(key);
        }
    }

    fn plain(&mut self, target: u32) -> Frames {
        if let Some(frames) = self.plain.get(&target) {
            return frames.clone();
        }
        if self.plain.len() >= KEPT {
            self.plain.clear();
        }
        let frames = self.numbered(vec![(built_in(target), 0)]);
        self.plain.insert(target, frames.clone());
        frames
    }

    fn numbered(&mut self, made: Vec<(Arrow, u32)>) -> Frames {
        made.into_iter()
            .map(|(arrow, delay)| {
                let id = self.made;
                self.made = self.made.wrapping_add(1);
                (Arc::new(Arrow { id, ..arrow }), delay)
            })
            .collect()
    }
}

fn frame_at(frames: &[(Arc<Arrow>, u32)], ms: u128) -> Option<(Arc<Arrow>, Lasts)> {
    let (first, _) = frames.first()?;
    if frames.len() == 1 || frames.iter().any(|(_, delay)| *delay == 0) {
        return Some((first.clone(), None));
    }
    let whole: u128 = frames.iter().map(|(_, delay)| u128::from(*delay)).sum();
    let mut left = ms % whole.max(1);
    for (arrow, delay) in frames {
        let delay = u128::from(*delay);
        if left < delay {
            let lasts = u64::try_from(delay - left).ok().map(Duration::from_millis);
            return Some((arrow.clone(), lasts));
        }
        left -= delay;
    }
    Some((first.clone(), None))
}

fn from_file(path: &Path, target: u32) -> Option<Vec<(Arrow, u32)>> {
    let mut content = Vec::new();
    File::open(path)
        .ok()?
        .take(FILE_CAP + 1)
        .read_to_end(&mut content)
        .ok()?;
    if content.len() as u64 > FILE_CAP {
        return None;
    }
    if !sound(&content) {
        return None;
    }
    let images = parse_xcursor(&content)?;
    let frames: Vec<(Arrow, u32)> = chosen(&images, target)
        .into_iter()
        .take(FRAMES)
        .filter_map(|image| {
            let arrow = Arrow {
                id: 0,
                width: i32::try_from(image.width).ok()?,
                height: i32::try_from(image.height).ok()?,
                hot: (image.xhot, image.yhot),
                nominal: if image.size == 0 {
                    image.height
                } else {
                    image.size
                },
                pixels: image.pixels_rgba.clone(),
            };
            Some((arrow, image.delay))
        })
        .collect();
    (!frames.is_empty()).then_some(frames)
}

fn sound(content: &[u8]) -> bool {
    let word = |at: u64| -> Option<u64> {
        let at = usize::try_from(at).ok()?;
        let bytes: [u8; 4] = content.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(u64::from(u32::from_le_bytes(bytes)))
    };
    if content.get(..4) != Some(&b"Xcur"[..]) {
        return false;
    }
    let (Some(header), Some(entries)) = (word(4), word(12)) else {
        return false;
    };
    let length = content.len() as u64;
    if header + entries * 12 > length {
        return false;
    }
    let mut images = 0;
    let mut pixels: u64 = 0;
    for entry in 0..entries {
        let at = header + entry * 12;
        if word(at) != Some(IMAGE) {
            continue;
        }
        let Some(position) = word(at + 8) else {
            return false;
        };
        let (Some(width), Some(height)) = (word(position + 16), word(position + 20)) else {
            return false;
        };
        let bytes = width.saturating_mul(height).saturating_mul(4);
        images += 1;
        pixels = pixels.saturating_add(bytes);
        if images > IMAGES || pixels > length || position.saturating_add(36 + bytes) > length {
            return false;
        }
    }
    true
}

fn chosen(images: &[Image], target: u32) -> Vec<&Image> {
    let usable = |image: &&Image| {
        image.width <= LARGEST
            && image.height <= LARGEST
            && image.pixels_rgba.len() as u64
                == u64::from(image.width) * u64::from(image.height) * 4
    };
    let size = images
        .iter()
        .filter(usable)
        .map(|image| image.size)
        .min_by_key(|size| (size.abs_diff(target), std::cmp::Reverse(*size)));
    images
        .iter()
        .filter(usable)
        .filter(|image| Some(image.size) == size)
        .collect()
}

fn built_in(target: u32) -> Arrow {
    let times = (f64::from(target) / f64::from(DRAWN_AT))
        .round()
        .clamp(1.0, 8.0) as usize;
    let wide = ART.iter().map(|row| row.len()).max().unwrap_or(0);
    let mut pixels = Vec::with_capacity(wide * times * ART.len() * times * 4);
    for row in ART {
        let line: Vec<u8> = row
            .chars()
            .chain(std::iter::repeat(' '))
            .take(wide)
            .flat_map(|cell| {
                let pixel: [u8; 4] = match cell {
                    'X' => [0, 0, 0, 255],
                    '.' => [255, 255, 255, 255],
                    _ => [0, 0, 0, 0],
                };
                std::iter::repeat_n(pixel, times).flatten()
            })
            .collect();
        for _ in 0..times {
            pixels.extend_from_slice(&line);
        }
    }
    let side = |cells: usize| i32::try_from(cells * times).unwrap_or(0);
    Arrow {
        id: 0,
        width: side(wide),
        height: side(ART.len()),
        hot: (0, 0),
        nominal: DRAWN_AT * u32::try_from(times).unwrap_or(1),
        pixels,
    }
}

pub(super) fn offset(surface: &WlSurface) {
    with_states(surface, |states| {
        let delta = states
            .cached_state
            .get::<SurfaceAttributes>()
            .current()
            .buffer_delta
            .take();
        let Some(delta) = delta else {
            return;
        };
        if let Some(Ok(mut attributes)) = states
            .data_map
            .get::<Mutex<CursorImageAttributes>>()
            .map(Mutex::lock)
        {
            attributes.hotspot -= delta;
        }
    });
}

impl Server {
    pub fn pointer(&mut self, corner: Point, scale: f64) -> Vec<Picture> {
        let spot = self.pointer_spot() - At::from((f64::from(corner.x), f64::from(corner.y)));
        let mut pictures = self.carried_icon(spot);
        let hidden = self.shows_unseen();
        pictures.iter_mut().for_each(if hidden {
            Picture::is_never_captured
        } else {
            Picture::is_the_pointer
        });
        pictures.extend(self.pointer_alone(corner, scale));
        pictures
    }

    fn pointer_alone(&mut self, corner: Point, scale: f64) -> Vec<Picture> {
        let spot = self.pointer_spot() - At::from((f64::from(corner.x), f64::from(corner.y)));
        self.cursor.turns = None;
        let icon = match &self.cursor.shows {
            Shows::Hidden => return Vec::new(),
            Shows::Ours(icon) => *icon,
            Shows::App(surface) => match self.hotspot(surface) {
                Some(hot) => {
                    let surface = surface.clone();
                    self.tell_pointer_scale(&surface);
                    let mut shown = self.nudged_tree(&surface, spot - hot.to_f64());
                    if fits(&shown) {
                        shown.iter_mut().for_each(Picture::is_the_pointer);
                        return shown;
                    }
                    CursorIcon::Default
                }
                None => CursorIcon::Default,
            },
        };
        let since = self.started.elapsed();
        let frames = self.cursor.frames(icon, scale);
        if let Some((arrow, lasts)) = frame_at(&frames, since.as_millis()) {
            let whole = since - Duration::from_nanos(u64::from(since.subsec_nanos() % 1_000_000));
            let at = lasts.and_then(|lasts| self.started.checked_add(whole + lasts));
            self.cursor.turns = at.map(|at| Turns { at, spot, frames });
            let exact = arrow.placed(spot, self.cursor.size);
            return vec![Picture::arrow(arrow, exact)];
        }
        Vec::new()
    }

    pub(super) fn pointer_captured(&mut self, corner: Point, scale: f64) -> Vec<Picture> {
        let turns = self.cursor.turns.take();
        let pictures = self.pointer_alone(corner, scale);
        self.cursor.turns = turns;
        pictures
    }

    pub fn pointer_turns_on(&self, onto: &Onto) -> Option<Instant> {
        let Turns { at, spot, frames } = self.cursor.turns.as_ref()?;
        let area = |arrow: &Arrow| arrow.placed(*spot, self.cursor.size);
        let mut areas = frames.iter().map(|(arrow, _)| area(arrow));
        areas.any(|area| onto.shows(area)).then_some(*at)
    }

    pub(super) fn pointer_surfaces(&self) -> impl Iterator<Item = &WlSurface> {
        let cursor = match &self.cursor.shows {
            Shows::App(surface) => Some(surface),
            Shows::Hidden | Shows::Ours(_) => None,
        };
        let cursor = cursor.filter(|surface| {
            self.hotspot(surface).is_some() && fits(&self.nudged_tree(surface, At::default()))
        });
        cursor.into_iter().chain(self.carried_surface())
    }

    pub(super) fn nudged_tree(&self, surface: &WlSurface, exact: At) -> Vec<Picture> {
        let mut pictures = Vec::new();
        let origin = exact.to_i32_floor();
        self.tree(surface, origin, false, &mut pictures);
        for picture in &mut pictures {
            picture.nudged(exact - origin.to_f64());
        }
        pictures
    }

    fn hotspot(&self, surface: &WlSurface) -> Option<smithay::utils::Point<i32, Logical>> {
        if !surface.is_alive() {
            return None;
        }
        Some(with_states(surface, |states| {
            states
                .data_map
                .get::<Mutex<CursorImageAttributes>>()
                .and_then(|attributes| attributes.lock().ok().map(|held| held.hotspot))
                .unwrap_or_default()
        }))
    }
}

fn fits(pictures: &[Picture]) -> bool {
    let mut whole: Option<Rectangle<f64, Logical>> = None;
    for picture in pictures {
        let bounds = picture.bounds();
        whole = Some(whole.map_or(bounds, |whole| whole.merge(bounds)));
    }
    whole.is_none_or(|whole| whole.size.w <= f64::from(WIDEST) && whole.size.h <= f64::from(WIDEST))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wayland::Gist;

    impl Cursor {
        fn arrow(&mut self, icon: CursorIcon, scale: f64, ms: u128) -> Option<Arc<Arrow>> {
            frame_at(&self.frames(icon, scale), ms).map(|(arrow, _)| arrow)
        }
    }

    fn image(size: u32, side: u32, delay: u32) -> Image {
        Image {
            size,
            width: side,
            height: side,
            xhot: 1,
            yhot: 2,
            delay,
            pixels_rgba: vec![0; (side * side * 4) as usize],
            pixels_argb: vec![0; (side * side * 4) as usize],
        }
    }

    #[test]
    fn the_size_nearest_the_screen_s_is_taken_and_its_first_frame() {
        let images = [
            image(24, 24, 10),
            image(24, 24, 20),
            image(48, 48, 10),
            image(32, 32, 10),
        ];
        let at = |target| {
            chosen(&images, target)
                .iter()
                .map(|image| (image.size, image.delay))
                .collect::<Vec<_>>()
        };
        assert_eq!(at(24), [(24, 10), (24, 20)]);
        assert_eq!(at(36), [(32, 10)]);
        assert_eq!(at(40), [(48, 10)]);
        assert_eq!(at(28), [(32, 10)]);
        assert_eq!(at(200), [(48, 10)]);
        let broken = [Image {
            pixels_rgba: vec![0; 3],
            ..image(24, 24, 0)
        }];
        assert!(chosen(&broken, 24).is_empty());
        assert!(chosen(&[image(600, 600, 0)], 24).is_empty());
    }

    #[test]
    fn the_built_in_arrow_grows_with_the_screen_and_keeps_its_size_on_the_desktop() {
        let small = built_in(24);
        let large = built_in(48);
        assert_eq!((small.width, small.height), (12, 20));
        assert_eq!((large.width, large.height), (24, 40));
        assert_eq!(small.pixels.len(), 12 * 20 * 4);
        assert_eq!(large.pixels.len(), 24 * 40 * 4);
        assert_eq!(small.pixels.get(..4), Some(&[0, 0, 0, 255][..]));
        let inside = (3 * 12 + 1) * 4;
        assert_eq!(
            small.pixels.get(inside..inside + 4),
            Some(&[255, 255, 255, 255][..])
        );
        let on = |arrow: &Arrow| arrow.placed(At::from((100.0, 50.0)), 24);
        assert_eq!(on(&small), on(&large));
        assert_eq!(
            on(&small),
            Rectangle::new((100.0, 50.0).into(), (12.0, 20.0).into())
        );
    }

    #[test]
    fn a_themed_arrow_stands_on_its_hotspot_at_the_size_asked_for() {
        let arrow = Arrow {
            id: 0,
            width: 48,
            height: 48,
            hot: (8, 4),
            nominal: 48,
            pixels: Vec::new(),
        };
        assert_eq!(
            arrow.placed(At::from((100.0, 100.0)), 24),
            Rectangle::new((96.0, 98.0).into(), (24.0, 24.0).into())
        );
    }

    #[test]
    fn the_size_of_the_settings_is_used_only_when_it_is_a_sensible_one() {
        let size = |given: Option<&str>| Cursor::new(None, given.map(String::from)).size;
        assert_eq!(size(None), SIZE);
        assert_eq!(size(Some("32")), 32);
        assert_eq!(size(Some(" 48 ")), 48);
        assert_eq!(size(Some("4")), SIZE);
        assert_eq!(size(Some("4096")), SIZE);
        assert_eq!(size(Some("big")), SIZE);
    }

    #[test]
    fn arrows_are_made_once_for_each_shape_and_size_and_their_number_is_bounded() {
        let mut cursor = Cursor::new(None, None);
        let first = cursor.arrow(CursorIcon::Default, 1.0, 0).unwrap();
        let again = cursor.arrow(CursorIcon::Default, 1.0, 5000).unwrap();
        assert_eq!(first.id, again.id);
        let doubled = cursor.arrow(CursorIcon::Default, 2.0, 0).unwrap();
        assert_ne!(first.id, doubled.id);
        assert_eq!(doubled.width, 24);
        let waiting = cursor.arrow(CursorIcon::Wait, 1.0, 0).unwrap();
        assert_eq!(waiting.id, first.id);
        for step in 0..100 {
            cursor.arrow(CursorIcon::Default, 1.0 + f64::from(step) / 10.0, 0);
            assert!(cursor.plain.len() <= KEPT);
        }
    }

    #[test]
    fn a_file_too_big_or_not_a_cursor_gives_no_arrow() {
        let folder = std::env::temp_dir().join(format!("bach-cursor-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let garbage = folder.join("garbage");
        std::fs::write(&garbage, b"not a cursor").unwrap();
        assert!(from_file(&garbage, 24).is_none());
        let huge = folder.join("huge");
        let file = File::create(&huge).unwrap();
        file.set_len(FILE_CAP + 1).unwrap();
        assert!(from_file(&huge, 24).is_none());
        assert!(from_file(&folder.join("missing"), 24).is_none());
        let real = folder.join("real");
        std::fs::write(&real, one_pixel_cursor()).unwrap();
        let frames = from_file(&real, 24).unwrap();
        assert_eq!(frames.len(), 1);
        let (arrow, delay) = &frames[0];
        assert_eq!(*delay, 0);
        assert_eq!(
            (
                arrow.id,
                arrow.width,
                arrow.height,
                arrow.hot,
                arrow.nominal
            ),
            (0, 1, 1, (0, 0), 24)
        );
        assert_eq!(arrow.pixels, vec![1, 2, 3, 4]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn an_animated_cursor_shows_each_frame_for_its_delay_and_one_with_no_delay_stands_still() {
        let frame = |id| {
            Arc::new(Arrow {
                id,
                width: 1,
                height: 1,
                hot: (0, 0),
                nominal: 24,
                pixels: vec![0; 4],
            })
        };
        let frames = [(frame(1), 100), (frame(2), 50), (frame(3), 50)];
        let at = |ms| frame_at(&frames, ms).map(|(arrow, _)| arrow.id);
        assert_eq!(at(0), Some(1));
        assert_eq!(at(99), Some(1));
        assert_eq!(at(100), Some(2));
        assert_eq!(at(149), Some(2));
        assert_eq!(at(150), Some(3));
        assert_eq!(at(200), Some(1));
        assert_eq!(at(u128::MAX), at(u128::MAX % 200));
        let still = [(frame(4), 100), (frame(5), 0)];
        let (arrow, lasts) = frame_at(&still, 150).unwrap();
        assert_eq!((arrow.id, lasts), (4, None));
        assert_eq!(frame_at(&frames[..1], 150).unwrap().1, None);
        assert!(frame_at(&[], 0).is_none());
        for (ms, lasts) in [(0, 100), (99, 1), (100, 50), (149, 1), (199, 1), (200, 100)] {
            let told = frame_at(&frames, ms).unwrap().1;
            assert_eq!(told, Some(Duration::from_millis(lasts)), "{ms}");
        }
    }

    #[test]
    fn a_file_whose_pictures_would_take_more_room_than_the_file_is_refused_before_it_is_read() {
        assert!(sound(&one_pixel_cursor()));
        let side: u32 = 16;
        let entries: u32 = 64;
        let header: u32 = 16;
        let image = header + entries * 12;
        let mut words: Vec<u32> = vec![u32::from_le_bytes(*b"Xcur"), header, 0x1_0000, entries];
        for _ in 0..entries {
            words.extend([0xfffd_0002, 24, image]);
        }
        words.extend([36, 0xfffd_0002, 24, 1, side, side, 0, 0, 0]);
        let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend(vec![7; (side * side * 4) as usize]);
        assert!(parse_xcursor(&bytes).is_some_and(|images| images.len() == 64));
        assert!(!sound(&bytes));
        let once = {
            let mut once = bytes.clone();
            once[12..16].copy_from_slice(&1u32.to_le_bytes());
            once
        };
        assert!(sound(&once));
        let mut cut = one_pixel_cursor();
        cut.pop();
        assert!(!sound(&cut));
        let mut wide = one_pixel_cursor();
        wide[44..48].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!sound(&wide));
        assert!(!sound(b"Xcur"));
        assert!(!sound(b"nope and more bytes here"));
    }

    #[test]
    fn a_screen_that_any_picture_of_an_animated_arrow_reaches_knows_when_the_next_is_due() {
        const LASTS: Duration = Duration::from_millis(20);
        let side = |target| i32::try_from(target).unwrap() + 1;
        let load: Load = Box::new(move |_, target| {
            let arrow = |width| Arrow {
                id: 0,
                width,
                height: side(target),
                hot: (0, 0),
                nominal: target,
                pixels: vec![0; (width * side(target) * 4) as usize],
            };
            let wide = |index| side(target) * (1 + index % 2);
            Some((0..64).map(|index| (arrow(wide(index)), 20)).collect())
        });
        let mut server = super::super::lifecycle::server();
        super::super::drawing::screen(&mut server);
        server.cursor = Cursor::loading(Some(load), None);
        server.pointer_to(20.0, 20.0);
        let onto = Onto::upright(200, 100);
        let looks = |server: &mut Server, corner: Point| {
            let pictures = server.pointer(corner, 1.0);
            let turns = server.pointer_turns_on(&onto);
            (Gist::of(&pictures, &onto), turns, Instant::now())
        };
        let here = Point { x: 0, y: 0 };
        let start = Instant::now();
        while looks(&mut server, here).1.is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..5 {
            let (before, turns, now) = looks(&mut server, here);
            let turns = turns.unwrap();
            assert!(turns <= now + LASTS);
            let (still, _, now) = looks(&mut server, here);
            assert!(still == before || now >= turns);
            std::thread::sleep(turns.saturating_duration_since(Instant::now()));
            assert!(looks(&mut server, here).0 != before);
        }
        let (beside, further) = (Point { x: 50, y: 0 }, Point { x: 80, y: 0 });
        let (mut narrow, mut wide) = (false, false);
        while !(narrow && wide) {
            assert!(start.elapsed() < Duration::from_secs(20));
            let (seen, turns, _) = looks(&mut server, beside);
            assert!(turns.is_some());
            let empty = seen == Gist::of(&[], &onto);
            narrow |= empty;
            wide |= !empty;
            std::thread::sleep(Duration::from_millis(5));
        }
        let turns = looks(&mut server, here).1;
        assert!(!server.pointer_captured(further, 1.0).is_empty());
        assert_eq!(server.pointer_turns_on(&onto), turns);
        assert_eq!(looks(&mut server, further).1, None);
        server.cursor.shows = Shows::Hidden;
        assert_eq!(looks(&mut server, here).1, None);
        server.cursor = Cursor::new(None, None);
        assert_eq!(looks(&mut server, here).1, None);
    }

    #[test]
    fn a_theme_that_is_slow_to_read_holds_nothing_up_and_its_arrow_comes_when_it_is_read() {
        let (open, wait) = std::sync::mpsc::channel::<()>();
        let mut asked = 0;
        let load: Load = Box::new(move |_, target| {
            asked += 1;
            if asked == 1 {
                wait.recv().ok()?;
            }
            let side = i32::try_from(target).ok()? + 1;
            Some(vec![(
                Arrow {
                    id: 0,
                    width: side,
                    height: side,
                    hot: (0, 0),
                    nominal: target,
                    pixels: vec![0; (side * side * 4) as usize],
                },
                0,
            )])
        });
        let mut cursor = Cursor::loading(Some(load), None);
        let plain = cursor.arrow(CursorIcon::Default, 1.0, 0).unwrap();
        assert_eq!(plain.width, 12);
        assert_eq!(
            cursor.arrow(CursorIcon::Default, 1.0, 0).unwrap().id,
            plain.id
        );
        open.send(()).unwrap();
        let start = Instant::now();
        let themed = loop {
            let arrow = cursor.arrow(CursorIcon::Default, 1.0, 0).unwrap();
            if arrow.width != 12 || start.elapsed() > Duration::from_secs(5) {
                break arrow;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(themed.width, 25);
        assert_ne!(themed.id, plain.id);
        assert_eq!(
            cursor.arrow(CursorIcon::Default, 1.0, 9).unwrap().id,
            themed.id
        );
    }

    #[test]
    fn themed_arrows_are_kept_for_at_most_32_shapes_and_sizes_and_one_forgotten_is_asked_again() {
        let asked = Arc::new(Mutex::new(HashMap::<u32, usize>::new()));
        let counted = asked.clone();
        let load: Load = Box::new(move |_, target| {
            *counted.lock().ok()?.entry(target).or_default() += 1;
            let side = i32::try_from(target).ok()? + 1;
            Some(vec![(
                Arrow {
                    id: 0,
                    width: side,
                    height: side,
                    hot: (0, 0),
                    nominal: target,
                    pixels: Vec::new(),
                },
                0,
            )])
        });
        let mut cursor = Cursor::loading(Some(load), None);
        let themed = |cursor: &mut Cursor, scale: f64| {
            let start = Instant::now();
            loop {
                let arrow = cursor.arrow(CursorIcon::Default, scale, 0).unwrap();
                if arrow.width != 12 && arrow.width != 24 {
                    return arrow;
                }
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let scales: Vec<f64> = (0..=KEPT).map(|step| 1.0 + step as f64 / 24.0).collect();
        for scale in &scales {
            themed(&mut cursor, *scale);
            assert!(cursor.kept.len() <= KEPT);
        }
        assert_eq!(cursor.kept.len(), 1);
        let first = themed(&mut cursor, scales[0]);
        assert_eq!(first.width, 25);
        assert_eq!(asked.lock().unwrap().get(&24), Some(&2));
        assert_eq!(asked.lock().unwrap().get(&48), Some(&1));
    }

    fn one_pixel_cursor() -> Vec<u8> {
        let words: [u32; 13] = [
            u32::from_le_bytes(*b"Xcur"),
            16,
            0x1_0000,
            1,
            0xfffd_0002,
            24,
            28,
            36,
            0xfffd_0002,
            24,
            1,
            1,
            1,
        ];
        let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        for word in [0u32, 0, 0] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend([1, 2, 3, 4]);
        bytes
    }
}

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::renderer::gles::{GlesFrame, GlesMapping, GlesRenderer, GlesTexture};
use smithay::backend::renderer::pixman::{PixmanFrame, PixmanRenderer, PixmanTexture};
use smithay::backend::renderer::sync::SyncPoint;
use smithay::backend::renderer::{
    Bind, Color32F, ExportMem, Frame as _, Offscreen, Renderer, Texture,
};
use smithay::reexports::pixman::Image;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::{Resource, Weak};
use smithay::utils::{Buffer, Physical, Rectangle, Size, Transform};

use crate::backend::gpu::{self, Unpainted, Waited};
use crate::wayland::{self, Room, Shared, Wanted, filled};

const NOT_ON_THE_CARD: &str = "the screen is drawn by the CPU, which does not draw on the card";

const PICOSECONDS_AT_A_MILLIHERTZ: u64 = 1_000_000_000_000_000;
const REFRESHES_KNOWN_FOR: Duration = Duration::from_secs(1);

pub const TOLD_AFTERWARDS: Duration = Duration::from_secs(1);

pub type Pixels = Image<'static, 'static>;
pub type CpuCanvas = Option<(Size<i32, Physical>, Pixels)>;
pub type SharedByCpu = (wayland::Textures<PixmanTexture>, CpuCanvas);
pub type SharedByCard = (wayland::Textures<GlesTexture>, Option<GlesTexture>);

pub struct Drawing {
    pub id: u64,
    pub at: Duration,
    done: SyncPoint,
    since: Instant,
    onto: Onto,
}

enum Onto {
    Card(#[allow(dead_code)] Dmabuf),
    Memory(Weak<WlBuffer>, GlesMapping),
}

#[derive(Clone, Copy)]
struct Heard {
    at: Instant,
    id: Option<u64>,
}

#[derive(Default)]
pub struct Told {
    last: BTreeMap<u64, Heard>,
    places: BTreeSet<u64>,
    ids: BTreeMap<u64, u64>,
}

impl Told {
    pub fn numbers(&self) -> &BTreeMap<u64, u64> {
        &self.ids
    }

    pub fn numbered(&mut self, ids: BTreeMap<u64, u64>) {
        self.ids = ids;
    }

    pub fn hears(&mut self, captured: BTreeSet<u64>, now: Instant) -> Option<&BTreeSet<u64>> {
        self.last.retain(|_, last| {
            now.checked_duration_since(last.at)
                .is_none_or(|since| since < TOLD_AFTERWARDS)
        });
        self.last.extend(captured.into_iter().map(|place| {
            let id = self.ids.get(&place).copied();
            (place, Heard { at: now, id })
        }));
        if self.last.keys().eq(&self.places) {
            return None;
        }
        self.places = self.last.keys().copied().collect();
        Some(&self.places)
    }

    pub fn ends_at(&self, now: Instant) -> Option<Instant> {
        let over = self.last.values().map(|last| last.at);
        let over = over.filter(|last| *last < now);
        over.min().map(|last| last + TOLD_AFTERWARDS)
    }

    pub fn count(&self) -> usize {
        self.places.len()
    }

    pub fn says(&self, place: u64) -> bool {
        self.places.contains(&place)
    }

    pub fn says_of(&self, id: u64) -> bool {
        self.last.values().any(|last| last.id == Some(id))
    }
}

pub fn next_refresh(last: Option<Duration>, millihertz: i32, now: Duration) -> Duration {
    let every = u64::try_from(millihertz)
        .ok()
        .and_then(|rate| PICOSECONDS_AT_A_MILLIHERTZ.checked_div(rate))
        .map(|nanos| Duration::from_nanos(nanos / 1_000));
    let since = last.and_then(|last| now.checked_sub(last));
    let (Some(every), Some(since)) = (every.filter(|every| !every.is_zero()), since) else {
        return now;
    };
    if since > REFRESHES_KNOWN_FOR {
        return now;
    }
    let into = since.as_nanos() % every.as_nanos();
    let into = u64::try_from(into).map_or(every, Duration::from_nanos);
    now + every.saturating_sub(into)
}

fn told(unpainted: Unpainted) -> String {
    match unpainted {
        Unpainted::Failed(why) => why,
        Unpainted::NoFence => gpu::NO_SYNC.to_string(),
    }
}

fn as_buffer(size: Size<i32, Physical>) -> Size<i32, Buffer> {
    Size::from((size.w, size.h))
}

pub fn by_the_card(
    renderer: &mut GlesRenderer,
    canvas: &mut Option<GlesTexture>,
    wanted: Wanted,
    (size, at): (Size<i32, Physical>, Duration),
    paint: impl FnOnce(&mut GlesFrame<'_, '_>) -> Result<(), String>,
) -> Result<Drawing, String> {
    let whole = as_buffer(size);
    let (done, onto) = match wanted.room {
        Room::Card(mut picture) => {
            let done =
                gpu::painted(renderer, &mut picture, size, paint, gpu::fence).map_err(told)?;
            (done, Onto::Card(picture))
        }
        Room::Memory(buffer) => {
            let kept = canvas.take().filter(|kept| kept.size() == whole);
            let mut texture = match kept {
                Some(kept) => kept,
                None => renderer
                    .create_buffer(Fourcc::Abgr8888, whole)
                    .map_err(|e| format!("cannot make a picture to capture onto: {e}"))?,
            };
            gpu::painted_ahead(renderer, &mut texture, size, paint)?;
            let copy = gpu::copy_asked(renderer, &mut texture, whole, Fourcc::Argb8888)?;
            let done = gpu::asked_until(renderer, gpu::fence).map_err(told)?;
            *canvas = Some(texture);
            (done, Onto::Memory(buffer.downgrade(), copy))
        }
    };
    Ok(Drawing {
        id: wanted.id,
        at,
        done,
        since: Instant::now(),
        onto,
    })
}

impl Drawing {
    pub fn done(&self) -> &SyncPoint {
        &self.done
    }

    pub fn waited(&self, now: Instant) -> Waited {
        gpu::waited(&self.done, self.since, now, gpu::PATIENCE_WITH_APPS)
    }

    pub fn ends(self, renderer: &mut GlesRenderer) -> Result<(), String> {
        let Onto::Memory(buffer, copy) = self.onto else {
            return Ok(());
        };
        let buffer = buffer
            .upgrade()
            .map_err(|_| "the app's buffer is gone".to_string())?;
        let pixels = renderer
            .map_texture(&copy)
            .map_err(|e| format!("cannot read a captured picture: {e}"))?;
        filled(&buffer, pixels)
    }
}

pub fn by_the_cpu(
    renderer: &mut PixmanRenderer,
    canvas: &mut CpuCanvas,
    wanted: Wanted,
    size: Size<i32, Physical>,
    paint: impl FnOnce(&mut PixmanFrame<'_, '_>) -> Result<(), String>,
) -> Result<(), String> {
    let Room::Memory(buffer) = wanted.room else {
        return Err(NOT_ON_THE_CARD.to_string());
    };
    let whole = as_buffer(size);
    let kept = canvas.take().filter(|(kept, _)| *kept == size);
    let mut image = match kept {
        Some((_, image)) => image,
        None => renderer
            .create_buffer(Fourcc::Argb8888, whole)
            .map_err(|e| format!("cannot make a picture to capture onto: {e}"))?,
    };
    let mut target = renderer
        .bind(&mut image)
        .map_err(|e| format!("cannot draw a captured picture: {e}"))?;
    let mut frame = renderer
        .render(&mut target, size, Transform::Normal)
        .map_err(|e| format!("cannot start a captured picture: {e}"))?;
    paint(&mut frame)?;
    let _done = frame
        .finish()
        .map_err(|e| format!("cannot finish a captured picture: {e}"))?;
    let copy = renderer
        .copy_framebuffer(&target, Rectangle::from_size(whole), Fourcc::Argb8888)
        .map_err(|e| format!("cannot copy a captured picture: {e}"))?;
    drop(target);
    let pixels = renderer
        .map_texture(&copy)
        .map_err(|e| format!("cannot read a captured picture: {e}"))?;
    filled(&buffer, pixels)?;
    *canvas = Some((size, image));
    Ok(())
}

fn window<R>(
    frame: &mut R::Frame<'_, '_>,
    ready: &[wayland::Imported<R::TextureId>],
    onto: wayland::Onto,
) -> Result<bool, String>
where
    R: wayland::Rounds,
    R::Error: std::fmt::Display,
    R::TextureId: Clone,
{
    let whole = Rectangle::from_size((onto.width, onto.height).into());
    frame
        .clear(Color32F::BLACK, &[whole])
        .map_err(|e| format!("cannot clear a captured picture: {e}"))?;
    wayland::captured::<R>(frame, ready, onto, true)
}

pub fn window_by_the_card(
    renderer: &mut GlesRenderer,
    (textures, canvas): &mut SharedByCard,
    shared: Shared,
    at: Duration,
) -> Result<(Drawing, bool), String> {
    let onto = shared.onto;
    let (ready, _) = wayland::imported(renderer, &shared.pictures, textures, &onto);
    let mut read = textures.read_an_app();
    let size = Size::from((onto.width, onto.height));
    let drawing = by_the_card(renderer, canvas, shared.wanted, (size, at), |frame| {
        read |= window::<GlesRenderer>(frame, &ready, onto)?;
        Ok(())
    })?;
    Ok((drawing, read))
}

pub fn window_by_the_cpu(
    renderer: &mut PixmanRenderer,
    (textures, canvas): &mut SharedByCpu,
    shared: Shared,
) -> Result<(), String> {
    let onto = shared.onto;
    let (ready, _) = wayland::imported(renderer, &shared.pictures, textures, &onto);
    let size = Size::from((onto.width, onto.height));
    by_the_cpu(renderer, canvas, shared.wanted, size, |frame| {
        window::<PixmanRenderer>(frame, &ready, onto).map(drop)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_of_a_moment_is_told_once_and_captures_close_together_as_one() {
        let start = Instant::now();
        let ms = |ms| start + Duration::from_millis(ms);
        let mut told = Told::default();
        assert_eq!(told.hears([].into(), start), None);
        assert_eq!(told.ends_at(start), None);
        assert_eq!(told.hears([2].into(), start), Some(&[2].into()));
        assert_eq!(told.ends_at(start), None);
        for step in 1..60 {
            let captured = if step % 2 == 0 { [2].into() } else { [].into() };
            assert_eq!(told.hears(captured, ms(step * 16)), None);
            assert!(told.says(2) && !told.says(1));
        }
        let ends = told.ends_at(ms(1_000)).unwrap();
        assert_eq!(ends, ms(58 * 16) + TOLD_AFTERWARDS);
        assert_eq!(told.hears([1].into(), ms(1_500)), Some(&[1, 2].into()));
        assert_eq!(told.ends_at(ms(1_500)), Some(ends));
        assert_eq!(told.hears([1].into(), ends), Some(&[1].into()));
        assert_eq!(told.hears([].into(), ms(9_000)), Some(&[].into()));
        assert_eq!(told.ends_at(ms(9_000)), None);
    }

    #[test]
    fn a_monitor_that_takes_the_place_of_a_captured_one_is_not_said_to_be_captured() {
        let start = Instant::now();
        let ms = |ms| start + Duration::from_millis(ms);
        let mut told = Told::default();
        told.numbered([(2, 5)].into());
        told.hears([2].into(), start);
        assert!(told.says_of(5) && !told.says_of(6));
        told.hears([2].into(), ms(16));
        assert!(
            told.says_of(5) && !told.says_of(6),
            "its output is still there"
        );
        told.numbered([(2, 6)].into());
        told.hears([].into(), ms(32));
        assert!(told.says(2) && told.says_of(5) && !told.says_of(6));
        told.hears([2].into(), ms(48));
        assert!(told.says(2) && !told.says_of(5) && told.says_of(6));
        told.hears([].into(), ms(48) + TOLD_AFTERWARDS);
        assert!(!told.says(2) && !told.says_of(6));
    }

    #[test]
    fn a_captured_picture_is_dated_at_the_next_refresh_of_its_screen() {
        let ms = Duration::from_millis;
        let last = Some(ms(5_000));
        assert_eq!(next_refresh(last, 50_000, ms(5_001)), ms(5_020));
        assert_eq!(next_refresh(last, 50_000, ms(5_019)), ms(5_020));
        assert_eq!(next_refresh(last, 50_000, ms(5_047)), ms(5_060));
        assert_eq!(next_refresh(last, 50_000, ms(5_020)), ms(5_040));
    }

    #[test]
    fn a_captured_picture_is_dated_now_when_no_refresh_is_known() {
        let ms = Duration::from_millis;
        for (last, rate, now) in [
            (None, 60_000, ms(5_000)),
            (Some(ms(5_000)), 0, ms(5_001)),
            (Some(ms(5_000)), -1, ms(5_001)),
            (Some(ms(5_000)), i32::MAX, ms(5_001)),
            (Some(ms(5_000)), 60_000, ms(4_000)),
            (Some(ms(5_000)), 60_000, ms(9_000)),
        ] {
            let at = next_refresh(last, rate, now);
            assert!(at >= now && at <= now + Duration::from_micros(1), "{at:?}");
        }
    }
}

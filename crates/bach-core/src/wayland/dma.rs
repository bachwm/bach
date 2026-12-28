use std::collections::{HashMap, HashSet, VecDeque};
use std::os::fd::OwnedFd;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use rustix::fs::{AtFlags, StatxFlags, statx};
use smithay::backend::allocator::dmabuf::{Dmabuf, DmabufFlags, MAX_PLANES, WeakDmabuf};
use smithay::backend::allocator::format::get_bpp;
use smithay::backend::allocator::{Format, Fourcc, Modifier};
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_buffer_params_v1::{
    self, Error, Flags, ZwpLinuxBufferParamsV1,
};
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::{
    self, TrancheFlags, ZwpLinuxDmabufFeedbackV1,
};
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_v1::{
    self, ZwpLinuxDmabufV1,
};
use smithay::reexports::wayland_server::backend::{ClientId, GlobalId};
use smithay::reexports::wayland_server::protocol::wl_buffer::{self, WlBuffer};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
};
use smithay::wayland::Dispatch2;
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder};

use super::Server;
use super::drawn::{Textures, reads};
use super::edged::Edges;
use super::held::Kind;
use super::outputs::{LINGER, LINGERING};

pub const VERSION: u32 = 5;
pub const LONGEST_SIDE: i32 = 65_536;
pub const MOST_FORMATS: usize = 4_096;
pub const MOST_KNOWN: usize = 4 * MOST_FORMATS;
const MOST_IN_ONE_EVENT: usize = 2_000;
const TRANCHES: std::ops::RangeInclusive<u32> = 3..=VERSION;
const ONLY_OFFERED_SINCE: u32 = 4;
const ONE_LAYOUT_SINCE: u32 = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub device: u64,
    pub formats: Vec<Format>,
}

impl Offer {
    fn readable(mut self) -> Offer {
        let mut apart = HashSet::new();
        self.formats.retain(|format| {
            let can_be_checked =
                format.modifier != Modifier::Linear || layers(format.code).is_some();
            can_be_checked && apart.insert(*format)
        });
        self
    }
}

#[derive(Default)]
struct Known {
    formats: HashMap<Fourcc, HashSet<Modifier>>,
    pairs: usize,
    last: Vec<Format>,
}

impl Known {
    fn offered(&mut self, formats: &[Format]) -> Result<(), String> {
        let apart: HashSet<&Format> = formats.iter().collect();
        if apart.is_empty() {
            return Err("a graphics card reads no pictures of apps".to_string());
        }
        if apart.len() > MOST_FORMATS {
            return Err(format!(
                "a graphics card reads more than {MOST_FORMATS} formats and layouts of pictures"
            ));
        }
        let new = apart.iter().filter(|format| !self.has(format)).count();
        if self.pairs + new > MOST_KNOWN {
            let last = std::mem::take(&mut self.last);
            *self = Known::default();
            self.adds(&last);
        }
        self.adds(formats);
        self.last = formats.to_vec();
        Ok(())
    }

    fn adds(&mut self, formats: &[Format]) {
        for format in formats {
            let layouts = self.formats.entry(format.code).or_default();
            self.pairs += usize::from(layouts.insert(format.modifier));
        }
    }

    fn has(&self, format: &Format) -> bool {
        self.formats
            .get(&format.code)
            .is_some_and(|layouts| layouts.contains(&format.modifier))
    }
}

#[derive(Default)]
pub(super) struct Dma {
    offer: Option<Offer>,
    told: Option<DmabufFeedback>,
    known: Known,
    global: Option<GlobalId>,
    retired: VecDeque<(GlobalId, Instant)>,
    listeners: Vec<Weak<ZwpLinuxDmabufFeedbackV1>>,
    leaving: Vec<(ClientId, WeakDmabuf)>,
    asked: Vec<Asked>,
    went: bool,
}

struct Asked {
    app: Client,
    plan: Weak<ZwpLinuxBufferParamsV1>,
    picture: Dmabuf,
}

impl Dma {
    pub(super) fn tidy(&mut self, handle: &DisplayHandle, now: Instant) {
        while let Some((global, since)) = self.retired.front() {
            let due = now.saturating_duration_since(*since) >= LINGER;
            if !due && self.retired.len() <= LINGERING {
                break;
            }
            handle.remove_global::<Server>(global.clone());
            self.retired.pop_front();
        }
    }

    pub(super) fn retires(&mut self, handle: &DisplayHandle, global: GlobalId) {
        handle.disable_global::<Server>(global.clone());
        self.retired.push_back((global, Instant::now()));
    }

    #[cfg(test)]
    pub(super) fn listeners(&self) -> usize {
        self.listeners.len()
    }

    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.asked.len()
    }

    #[cfg(test)]
    pub(super) fn is_quiet(&self) -> bool {
        self.listeners.is_empty() && self.leaving.is_empty() && self.asked.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Plan(Mutex<Described>);

#[derive(Debug, Default)]
struct Described {
    used: bool,
    planes: [Option<Plane>; MAX_PLANES],
}

#[derive(Debug)]
struct Plane {
    file: OwnedFd,
    offset: u32,
    stride: u32,
    modifier: Modifier,
}

#[derive(Debug)]
enum Wrong {
    Unusable(&'static str),
    Broken(Error, String),
}

pub struct Listener {
    surface: Option<Weak<WlSurface>>,
}

impl Listener {
    fn listens(&self) -> bool {
        self.surface.as_ref().is_none_or(Weak::is_alive)
    }
}

impl Plan {
    fn described(&self) -> MutexGuard<'_, Described> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn used() -> Wrong {
    Wrong::Broken(
        Error::AlreadyUsed,
        "this description was already used to make a buffer".into(),
    )
}

impl Described {
    fn add(&mut self, index: u32, plane: Plane, one_layout: bool) -> Result<(), Wrong> {
        if self.used {
            return Err(used());
        }
        let first = self.planes.iter().flatten().next();
        let other = first.is_some_and(|first| first.modifier != plane.modifier);
        let slot = usize::try_from(index)
            .ok()
            .and_then(|index| self.planes.get_mut(index))
            .ok_or_else(|| Wrong::Broken(Error::PlaneIdx, format!("there is no plane {index}")))?;
        if slot.is_some() {
            return Err(Wrong::Broken(
                Error::PlaneSet,
                format!("plane {index} is already set"),
            ));
        }
        if other && one_layout {
            return Err(Wrong::Broken(
                Error::InvalidFormat,
                "the planes have different modifiers".into(),
            ));
        }
        *slot = Some(plane);
        Ok(())
    }

    fn whole(
        &mut self,
        (width, height): (i32, i32),
        code: u32,
        flags: WEnum<Flags>,
        (known, version): (&Known, u32),
    ) -> Result<Dmabuf, Wrong> {
        if self.used {
            return Err(used());
        }
        self.used = true;
        let slots = std::mem::take(&mut self.planes);
        let count = slots.iter().flatten().count();
        if count == 0 || slots.iter().skip(count).any(Option::is_some) {
            return Err(Wrong::Broken(
                Error::Incomplete,
                "planes are missing".into(),
            ));
        }
        if width < 1 || height < 1 {
            return Err(Wrong::Broken(
                Error::InvalidDimensions,
                format!("a picture cannot be {width} by {height}"),
            ));
        }
        let format = Fourcc::try_from(code)
            .ok()
            .filter(|format| known.formats.contains_key(format))
            .ok_or_else(|| {
                Wrong::Broken(
                    Error::InvalidFormat,
                    format!("the format {code:#x} was not offered"),
                )
            })?;
        let modifier = slots
            .iter()
            .flatten()
            .next()
            .map_or(Modifier::Invalid, |plane| plane.modifier);
        let mixed = slots
            .iter()
            .flatten()
            .any(|plane| plane.modifier != modifier);
        let offered = slots.iter().flatten().all(|plane| {
            known.has(&Format {
                code: format,
                modifier: plane.modifier,
            })
        });
        if !offered && version >= ONLY_OFFERED_SINCE {
            return Err(Wrong::Broken(
                Error::InvalidFormat,
                format!("the format {format} was not offered in this layout"),
            ));
        }
        if !offered {
            return Err(Wrong::Unusable("this layout of a picture was not offered"));
        }
        let layers = layers(format);
        let whole = match modifier {
            Modifier::Linear if !mixed => layers.is_some_and(|layers| layers.len() == count),
            _ => layers.is_none_or(|layers| layers.len() <= count),
        };
        if !whole {
            return Err(Wrong::Broken(
                Error::Incomplete,
                format!("a picture in the format {format} does not have {count} planes"),
            ));
        }
        for (index, plane) in slots.iter().flatten().enumerate() {
            let layer = layers
                .filter(|_| plane.modifier == Modifier::Linear)
                .and_then(|layers| layers.get(index));
            match layer {
                Some(layer) => holds(index, plane, *layer, (width, height))?,
                None => reaches(index, plane, height)?,
            }
        }
        if width > LONGEST_SIDE || height > LONGEST_SIDE {
            return Err(Wrong::Unusable("the picture is too big"));
        }
        if flags != WEnum::Value(Flags::empty()) {
            return Err(Wrong::Unusable(
                "Bach takes no flipped and no interlaced pictures",
            ));
        }
        if mixed {
            return Err(Wrong::Unusable("the planes have different layouts"));
        }
        let mut picture = Dmabuf::builder((width, height), format, modifier, DmabufFlags::empty());
        for plane in slots.into_iter().flatten() {
            picture.add_plane(plane.file, plane.offset, plane.stride);
        }
        picture.build().ok_or(Wrong::Unusable("planes are missing"))
    }
}

type Layer = (u64, u32, u32);

fn layers(format: Fourcc) -> Option<&'static [Layer]> {
    Some(match format {
        Fourcc::Nv12 | Fourcc::Nv21 => &[(1, 1, 1), (2, 2, 2)],
        Fourcc::Nv16 | Fourcc::Nv61 => &[(1, 1, 1), (2, 2, 1)],
        Fourcc::Nv24 | Fourcc::Nv42 => &[(1, 1, 1), (2, 1, 1)],
        Fourcc::P010 | Fourcc::P012 | Fourcc::P016 => &[(2, 1, 1), (4, 2, 2)],
        Fourcc::Yuv420 | Fourcc::Yvu420 => &[(1, 1, 1), (1, 2, 2), (1, 2, 2)],
        Fourcc::Yuv422 | Fourcc::Yvu422 => &[(1, 1, 1), (1, 2, 1), (1, 2, 1)],
        Fourcc::Yuv444 | Fourcc::Yvu444 => &[(1, 1, 1), (1, 1, 1), (1, 1, 1)],
        Fourcc::Yuyv | Fourcc::Yvyu | Fourcc::Uyvy | Fourcc::Vyuy => &[(4, 2, 1)],
        _ => match get_bpp(format)? {
            8 => &[(1, 1, 1)],
            16 => &[(2, 1, 1)],
            24 => &[(3, 1, 1)],
            32 => &[(4, 1, 1)],
            64 => &[(8, 1, 1)],
            _ => return None,
        },
    })
}

fn holds(
    index: usize,
    plane: &Plane,
    (bytes, across, down): Layer,
    (width, height): (i32, i32),
) -> Result<(), Wrong> {
    let row = u64::from(width.unsigned_abs().div_ceil(across)) * bytes;
    let rows = u64::from(height.unsigned_abs().div_ceil(down));
    if u64::from(plane.stride) < row {
        return Err(outside(index, "has rows too short for the picture"));
    }
    ends_at(
        index,
        plane,
        u64::from(plane.stride) * rows.saturating_sub(1) + row,
    )
}

fn reaches(index: usize, plane: &Plane, height: i32) -> Result<(), Wrong> {
    let rows = if index == 0 {
        u64::from(height.unsigned_abs())
    } else {
        1
    };
    ends_at(index, plane, u64::from(plane.stride) * rows)
}

fn ends_at(index: usize, plane: &Plane, bytes: u64) -> Result<(), Wrong> {
    let most = u64::from(i32::MAX.unsigned_abs());
    if u64::from(plane.offset) + bytes > file_size(&plane.file).unwrap_or(most).min(most) {
        return Err(outside(index, "ends outside its file"));
    }
    Ok(())
}

fn outside(index: usize, why: &str) -> Wrong {
    Wrong::Broken(Error::OutOfBounds, format!("plane {index} {why}"))
}

fn file_size(file: &OwnedFd) -> Option<u64> {
    let about = statx(
        file,
        c"",
        AtFlags::EMPTY_PATH | AtFlags::STATX_DONT_SYNC,
        StatxFlags::SIZE,
    )
    .ok()?;
    (about.stx_size > 0).then_some(about.stx_size)
}

fn halves(modifier: Modifier) -> (u32, u32) {
    let all = u64::from(modifier);
    let half = |bits: u64| u32::try_from(bits & u64::from(u32::MAX)).unwrap_or(0);
    (half(all >> 32), half(all))
}

fn feedback(offer: &Offer) -> Result<DmabufFeedback, String> {
    offer
        .formats
        .chunks(MOST_IN_ONE_EVENT)
        .fold(
            DmabufFeedbackBuilder::new(offer.device, offer.formats.iter().copied()),
            |builder, part| {
                builder.add_preference_tranche(
                    offer.device,
                    TrancheFlags::Sampling,
                    part.iter().copied(),
                    TRANCHES,
                )
            },
        )
        .build()
        .map_err(|e| format!("cannot tell apps which pictures Bach takes: {e}"))
}

fn lists(door: &ZwpLinuxDmabufV1, formats: &[Format]) {
    let mut plain = HashSet::new();
    for format in formats {
        if door.version() >= zwp_linux_dmabuf_v1::EVT_MODIFIER_SINCE {
            let (high, low) = halves(format.modifier);
            door.modifier(format.code as u32, high, low);
        } else if matches!(format.modifier, Modifier::Invalid | Modifier::Linear)
            && plain.insert(format.code)
        {
            door.format(format.code as u32);
        }
    }
}

impl Server {
    pub fn takes_card_pictures(&mut self, offer: Offer) -> Result<(), String> {
        let offer = offer.readable();
        if self.dma.offer.as_ref() != Some(&offer) {
            let told = feedback(&offer)?;
            self.dma.known.offered(&offer.formats)?;
            for listener in &self.dma.listeners {
                if let Ok(listener) = listener.upgrade()
                    && listener.data::<Listener>().is_some_and(Listener::listens)
                {
                    told.send(&listener);
                }
            }
            self.dma.told = Some(told);
            self.dma.offer = Some(offer);
        }
        if self.dma.global.is_none() {
            self.dma.global = Some(
                self.handle
                    .create_global::<Server, ZwpLinuxDmabufV1, ()>(VERSION, ()),
            );
        }
        self.dma.tidy(&self.handle, Instant::now());
        Ok(())
    }

    pub fn no_new_card_pictures(&mut self) {
        if let Some(global) = self.dma.global.take() {
            self.dma.retires(&self.handle, global);
        }
        self.takes_points(None);
        self.dma.tidy(&self.handle, Instant::now());
    }

    pub fn tries_card_pictures<R: Edges>(
        &mut self,
        drawing: Option<(&mut R, &mut Textures<R::TextureId>)>,
    ) where
        R::TextureId: Clone,
    {
        let Some((renderer, textures)) = drawing else {
            self.parts();
            self.answers_card_pictures(|_| false);
            return;
        };
        if !self.parted.is_empty() {
            self.glide(false);
            self.keeps_the_closed(renderer, textures);
        }
        self.keeps_the_resized(renderer, textures);
        self.parts();
        self.answers_card_pictures(|picture| reads(renderer, picture));
        self.cards_go();
        if std::mem::take(&mut self.dma.went) {
            let lit = !self.shell.windows.lit().is_empty();
            let motions = &self.motions;
            textures.forget_gone(|id| lit && motions.keeps(id));
            let _ = renderer.cleanup_texture_cache();
        }
    }

    pub(super) fn answers_card_pictures(&mut self, mut usable: impl FnMut(&Dmabuf) -> bool) {
        for asked in std::mem::take(&mut self.dma.asked) {
            let Asked { app, plan, picture } = asked;
            let left = picture.weak();
            let made = plan.upgrade().is_ok_and(|plan| {
                let buffer = usable(&picture)
                    .then(|| app.create_resource::<WlBuffer, _, Server>(&self.handle, 1, picture))
                    .and_then(Result::ok);
                match &buffer {
                    Some(buffer) => plan.created(buffer),
                    None => plan.failed(),
                }
                buffer.is_some()
            });
            if !made {
                self.dma.leaving.push((app.id(), left));
            }
        }
    }

    pub(super) fn cards_go(&mut self) {
        let held = &mut self.held;
        let before = self.dma.leaving.len();
        self.dma.leaving.retain(|(app, picture)| {
            let gone = picture.is_gone();
            if gone {
                held.gone(app, Kind::Card);
            }
            !gone
        });
        self.dma.went |= self.dma.leaving.len() < before;
        for app in self.points.gone() {
            held.gone(&app, Kind::Timeline);
        }
    }

    fn listens(
        &mut self,
        client: &Client,
        id: New<ZwpLinuxDmabufFeedbackV1>,
        surface: Option<&WlSurface>,
        data_init: &mut DataInit<'_, Server>,
    ) {
        let listener = data_init.init(
            id,
            Listener {
                surface: surface.map(Resource::downgrade),
            },
        );
        if let Some(told) = &self.dma.told {
            told.send(&listener);
        }
        self.dma.listeners.push(listener.downgrade());
        self.made(client, Kind::View);
    }
}

impl GlobalDispatch<ZwpLinuxDmabufV1, ()> for Server {
    fn bind(
        state: &mut Server,
        _dhandle: &DisplayHandle,
        client: &Client,
        resource: New<ZwpLinuxDmabufV1>,
        _data: &(),
        data_init: &mut DataInit<'_, Server>,
    ) {
        let door = data_init.init(resource, ());
        if door.version() < zwp_linux_dmabuf_v1::REQ_GET_DEFAULT_FEEDBACK_SINCE
            && let Some(offer) = &state.dma.offer
        {
            lists(&door, &offer.formats);
        }
        state.made(client, Kind::Door);
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        _resource: &ZwpLinuxDmabufV1,
        request: zwp_linux_dmabuf_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            zwp_linux_dmabuf_v1::Request::CreateParams { params_id } => {
                data_init.init(params_id, Plan::default());
                state.made(client, Kind::Plan);
            }
            zwp_linux_dmabuf_v1::Request::GetDefaultFeedback { id } => {
                state.listens(client, id, None, data_init);
            }
            zwp_linux_dmabuf_v1::Request::GetSurfaceFeedback { id, surface } => {
                state.listens(client, id, Some(&surface), data_init);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Server, client: ClientId, _resource: &ZwpLinuxDmabufV1, _data: &()) {
        state.held.gone(&client, Kind::Door);
    }
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, Listener> for Server {
    fn request(
        _state: &mut Server,
        _client: &Client,
        _resource: &ZwpLinuxDmabufFeedbackV1,
        _request: zwp_linux_dmabuf_feedback_v1::Request,
        _data: &Listener,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Server>,
    ) {
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        resource: &ZwpLinuxDmabufFeedbackV1,
        _data: &Listener,
    ) {
        state.dma.listeners.retain(|listener| listener != resource);
        state.held.gone(&client, Kind::View);
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, Plan> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &ZwpLinuxBufferParamsV1,
        request: zwp_linux_buffer_params_v1::Request,
        data: &Plan,
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        match request {
            zwp_linux_buffer_params_v1::Request::Add {
                fd,
                plane_idx,
                offset,
                stride,
                modifier_hi,
                modifier_lo,
            } => {
                let plane = Plane {
                    file: fd,
                    offset,
                    stride,
                    modifier: Modifier::from(
                        (u64::from(modifier_hi) << 32) | u64::from(modifier_lo),
                    ),
                };
                let one_layout = resource.version() >= ONE_LAYOUT_SINCE;
                let added = data.described().add(plane_idx, plane, one_layout);
                if let Err(Wrong::Broken(error, why)) = added {
                    resource.post_error(error, why);
                }
            }
            zwp_linux_buffer_params_v1::Request::Create {
                width,
                height,
                format,
                flags,
            } => {
                let whole = data.described().whole(
                    (width, height),
                    format,
                    flags,
                    (&state.dma.known, resource.version()),
                );
                match whole {
                    Ok(picture) => {
                        state.dma.asked.push(Asked {
                            app: client.clone(),
                            plan: resource.downgrade(),
                            picture,
                        });
                        state.made(client, Kind::Card);
                    }
                    Err(Wrong::Unusable(_)) => resource.failed(),
                    Err(Wrong::Broken(error, why)) => resource.post_error(error, why),
                }
            }
            zwp_linux_buffer_params_v1::Request::CreateImmed {
                buffer_id,
                width,
                height,
                format,
                flags,
            } => {
                let whole = data.described().whole(
                    (width, height),
                    format,
                    flags,
                    (&state.dma.known, resource.version()),
                );
                match whole {
                    Ok(picture) => {
                        data_init.init(buffer_id, picture);
                        state.made(client, Kind::Card);
                    }
                    Err(Wrong::Unusable(why)) => {
                        resource.post_error(Error::InvalidWlBuffer, why);
                    }
                    Err(Wrong::Broken(error, why)) => resource.post_error(error, why),
                }
            }
            _ => {}
        }
    }

    fn destroyed(
        state: &mut Server,
        client: ClientId,
        _resource: &ZwpLinuxBufferParamsV1,
        _data: &Plan,
    ) {
        state.held.gone(&client, Kind::Plan);
    }
}

impl Dispatch<WlBuffer, Dmabuf> for Server {
    fn request(
        state: &mut Server,
        client: &Client,
        resource: &WlBuffer,
        request: wl_buffer::Request,
        data: &Dmabuf,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Server>,
    ) {
        Dispatch2::<WlBuffer, Server>::request(
            data, state, client, resource, request, dhandle, data_init,
        );
    }

    fn destroyed(state: &mut Server, client: ClientId, resource: &WlBuffer, data: &Dmabuf) {
        Dispatch2::<WlBuffer, Server>::destroyed(data, state, client.clone(), resource);
        state.dma.leaving.push((client, data.weak()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layouts(from: u64, to: u64) -> Vec<Format> {
        (from..to)
            .map(|layout| Format {
                code: Fourcc::Argb8888,
                modifier: Modifier::from(layout),
            })
            .collect()
    }

    #[test]
    fn formats_offered_earlier_are_known_until_there_are_too_many_and_the_last_ones_always() {
        let most = u64::try_from(MOST_FORMATS).unwrap();
        let mut known = Known::default();
        let has = |known: &Known, layout: u64| known.has(&layouts(layout, layout + 1)[0]);
        for turn in 0..4 {
            known
                .offered(&layouts(turn * most, (turn + 1) * most))
                .unwrap();
        }
        assert_eq!(known.pairs, MOST_KNOWN);
        known.offered(&layouts(3 * most, 4 * most)).unwrap();
        assert!(has(&known, 0) && has(&known, 4 * most - 1));
        known.offered(&layouts(3 * most + 1, 4 * most + 1)).unwrap();
        assert_eq!(known.pairs, MOST_FORMATS + 1);
        assert!(!has(&known, 0) && !has(&known, 3 * most - 1));
        assert!(has(&known, 3 * most) && has(&known, 4 * most));
    }

    #[test]
    fn a_card_with_too_many_formats_is_refused_and_what_was_known_stays() {
        let most = u64::try_from(MOST_FORMATS).unwrap();
        let mut known = Known::default();
        known.offered(&layouts(0, 2)).unwrap();
        assert!(known.offered(&layouts(0, most + 1)).is_err());
        assert_eq!(known.pairs, 2);
        let twice = [layouts(0, most), layouts(0, most)].concat();
        known.offered(&twice).unwrap();
        assert_eq!(known.pairs, MOST_FORMATS);
    }
}

use smithay::reexports::wayland_server::protocol::wl_output::Transform as Turned;
use smithay::utils::{Buffer, Logical, Rectangle, Size, Transform};
use smithay::wayland::compositor::{SurfaceAttributes, SurfaceData};
use smithay::wayland::viewporter::{ViewportCachedState, ensure_viewport_valid};

pub(super) struct Fitted {
    pub(super) size: Size<i32, Logical>,
    pub(super) part: Option<Rectangle<f64, Buffer>>,
    pub(super) turn: Transform,
}

pub(super) fn fitted(states: &SurfaceData, buffer: Size<i32, Buffer>) -> Fitted {
    let (whole, scale, turn) = whole(states, buffer);
    let exact = exact(buffer, scale, turn);
    let view = *states.cached_state.get::<ViewportCachedState>().current();
    let part = view.src.and_then(|part| {
        part.to_buffer(f64::from(scale), turn.invert(), &exact)
            .intersection(Rectangle::from_size(buffer.to_f64()))
            .filter(|part| part.size.w > 0.0 && part.size.h > 0.0)
    });
    let size = view.size().unwrap_or(whole);
    Fitted {
        size: Size::from((size.w.max(1), size.h.max(1))),
        part,
        turn,
    }
}

pub(super) fn checks(states: &SurfaceData, buffer: Size<i32, Buffer>) {
    let view = *states.cached_state.get::<ViewportCachedState>().current();
    let Some(part) = view.src else {
        return;
    };
    let (_, scale, turn) = whole(states, buffer);
    let exact = exact(buffer, scale, turn);
    if !Rectangle::from_size(exact).contains_rect(part) {
        ensure_viewport_valid(states, exact.to_i32_floor());
    }
}

pub(super) fn names_its_size(states: &SurfaceData) -> bool {
    let mut cached = states.cached_state.get::<ViewportCachedState>();
    let view = cached.pending();
    let whole =
        |part: &Rectangle<f64, Logical>| part.size.w.fract() == 0.0 && part.size.h.fract() == 0.0;
    if view.dst.is_some() || !view.src.as_ref().is_some_and(whole) {
        return false;
    }
    view.dst = view.size();
    true
}

pub(super) fn forgets_its_size(states: &SurfaceData) {
    let mut cached = states.cached_state.get::<ViewportCachedState>();
    cached.pending().dst = None;
}

fn exact(buffer: Size<i32, Buffer>, scale: i32, turn: Transform) -> Size<f64, Logical> {
    buffer.to_f64().to_logical(f64::from(scale), turn)
}

fn whole(states: &SurfaceData, buffer: Size<i32, Buffer>) -> (Size<i32, Logical>, i32, Transform) {
    let mut cached = states.cached_state.get::<SurfaceAttributes>();
    let current = cached.current();
    let scale = current.buffer_scale.max(1);
    let turn = turned(current.buffer_transform);
    let seen = buffer.to_logical(1, turn);
    let scaled = |length: i32| (length.saturating_add(scale - 1) / scale).max(1);
    ((scaled(seen.w), scaled(seen.h)).into(), scale, turn)
}

fn turned(turn: Turned) -> Transform {
    match turn {
        Turned::_90 => Transform::_90,
        Turned::_180 => Transform::_180,
        Turned::_270 => Transform::_270,
        Turned::Flipped => Transform::Flipped,
        Turned::Flipped90 => Transform::Flipped90,
        Turned::Flipped180 => Transform::Flipped180,
        Turned::Flipped270 => Transform::Flipped270,
        _ => Transform::Normal,
    }
}

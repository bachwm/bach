#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int, c_uchar, c_uint, c_ulong, c_void};
use std::io::{self, Write};
use std::ptr;

use libloading::os::unix::Library;

use crate::glide::{Glide, Slide};
use crate::map::{Map, Room, SMALLEST, TALLEST, WIDEST};
use crate::paint::{self, Colours, Own, Palette, Written};
use crate::row::{Hit, Row};
use crate::shape::Shape;
use crate::told::Area;
use crate::watch::{self, Eyes, News, Watch};
use bach_signs::icons::Places;
use bach_signs::{Ink, Signs};

const BUTTON_PRESS_MASK: c_int = 1 << 8;
const LEFT_BUTTON: c_uint = 1;
const LOWEST: c_int = 20;
const ARGB32: c_int = 0;
const LOOKS_FOR: i64 = 2_000_000;
const WIDEST_KEY: &str = "max-width";
const SHOWS_KEY: &str = "shows";
const ICONS_KEY: &str = "icons";
const WORKSPACES: &str = "workspaces";
const OVER: c_int = 2;
const OUT: c_int = 9;

type Pointer = *mut c_void;
type Tick = unsafe extern "C" fn(Pointer, Pointer, Pointer) -> c_int;

#[repr(C)]
#[derive(Default)]
struct Rectangle {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
}

#[repr(C)]
#[derive(Default)]
struct Rgba {
    red: f64,
    green: f64,
    blue: f64,
    alpha: f64,
}

impl Rgba {
    fn shares(self) -> [f32; 4] {
        [self.red, self.green, self.blue, self.alpha].map(|share| share.clamp(0.0, 1.0) as f32)
    }
}

macro_rules! toolkit {
    ($($name:ident: fn($($argument:ty),*) $(-> $answer:ty)?;)*) => {
        struct Toolkit {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $answer)?,)*
        }

        impl Toolkit {
            fn found() -> Option<Toolkit> {
                let here = Library::this();
                Some(Toolkit {
                    $($name: *unsafe {
                        here.get::<unsafe extern "C" fn($($argument),*) $(-> $answer)?>(
                            stringify!($name).as_bytes(),
                        )
                    }
                    .ok()?,)*
                })
            }
        }
    };
}

toolkit! {
    gtk_drawing_area_new: fn() -> Pointer;
    gtk_container_add: fn(Pointer, Pointer);
    gtk_widget_add_events: fn(Pointer, c_int);
    gtk_widget_set_size_request: fn(Pointer, c_int, c_int);
    gtk_widget_get_allocated_width: fn(Pointer) -> c_int;
    gtk_widget_get_allocated_height: fn(Pointer) -> c_int;
    gtk_widget_get_scale_factor: fn(Pointer) -> c_int;
    gtk_widget_get_window: fn(Pointer) -> Pointer;
    gtk_widget_get_display: fn(Pointer) -> Pointer;
    gtk_widget_get_style_context: fn(Pointer) -> Pointer;
    gtk_style_context_get_state: fn(Pointer) -> c_uint;
    gtk_style_context_get_color: fn(Pointer, c_uint, *mut Rgba);
    gtk_style_context_lookup_color: fn(Pointer, *const c_char, *mut Rgba) -> c_int;
    gtk_widget_create_pango_layout: fn(Pointer, *const c_char) -> Pointer;
    pango_layout_get_pixel_size: fn(Pointer, *mut c_int, *mut c_int);
    pango_cairo_show_layout: fn(Pointer, Pointer);
    gtk_widget_queue_draw: fn(Pointer);
    gtk_widget_show: fn(Pointer);
    gtk_widget_destroy: fn(Pointer);
    gtk_widget_add_tick_callback: fn(Pointer, Tick, Pointer, Pointer) -> c_uint;
    gdk_frame_clock_get_frame_time: fn(Pointer) -> i64;
    gdk_display_get_monitor_at_window: fn(Pointer, Pointer) -> Pointer;
    gdk_monitor_get_geometry: fn(Pointer, *mut Rectangle);
    gdk_event_get_button: fn(Pointer, *mut c_uint) -> c_int;
    gdk_event_get_coords: fn(Pointer, *mut f64, *mut f64) -> c_int;
    g_object_ref_sink: fn(Pointer) -> Pointer;
    g_object_unref: fn(Pointer);
    g_signal_connect_data: fn(Pointer, *const c_char, Pointer, Pointer, Pointer, c_int) -> c_ulong;
    cairo_image_surface_create: fn(c_int, c_int, c_int) -> Pointer;
    cairo_image_surface_get_data: fn(Pointer) -> *mut c_uchar;
    cairo_image_surface_get_stride: fn(Pointer) -> c_int;
    cairo_surface_mark_dirty: fn(Pointer);
    cairo_surface_set_device_scale: fn(Pointer, f64, f64);
    cairo_surface_destroy: fn(Pointer);
    cairo_set_source_surface: fn(Pointer, Pointer, f64, f64);
    cairo_paint: fn(Pointer);
    cairo_create: fn(Pointer) -> Pointer;
    cairo_destroy: fn(Pointer);
    cairo_move_to: fn(Pointer, f64, f64);
    cairo_save: fn(Pointer);
    cairo_rectangle: fn(Pointer, f64, f64, f64, f64);
    cairo_clip: fn(Pointer);
    cairo_restore: fn(Pointer);
    cairo_translate: fn(Pointer, f64, f64);
    cairo_scale: fn(Pointer, f64, f64);
    cairo_set_operator: fn(Pointer, c_int);
    cairo_set_source_rgba: fn(Pointer, f64, f64, f64, f64);
}

#[repr(C)]
pub struct InitInfo {
    module: Pointer,
    version: *const c_char,
    get_root_widget: unsafe extern "C" fn(Pointer) -> Pointer,
    queue_update: unsafe extern "C" fn(Pointer),
}

#[repr(C)]
pub struct ConfigEntry {
    key: *const c_char,
    value: *const c_char,
}

impl Seen {
    fn moves(&self) -> bool {
        self.glide.moves() || self.slide.moves()
    }

    fn width(&self) -> f64 {
        self.glide.width().max(self.slide.width())
    }
}

struct Module(Pointer, unsafe extern "C" fn(Pointer));

unsafe impl Send for Module {}

impl Module {
    fn updates(&self) {
        unsafe { (self.1)(self.0) };
    }
}

#[derive(Default)]
struct Seen {
    news: News,
    glide: Glide,
    slide: Slide,
    corner: Option<(f64, f64)>,
    tall: f64,
}

#[derive(Debug, PartialEq)]
enum Shows {
    Map { widest: f64 },
    Workspaces(Signs, Shape),
}

struct Plug {
    toolkit: Toolkit,
    area: Pointer,
    shows: Shows,
    watch: Option<Watch>,
    seen: RefCell<Seen>,
    width: Cell<c_int>,
    ticks: Cell<bool>,
    last: Cell<Option<i64>>,
    looks: Cell<i64>,
}

#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static wbcffi_version: usize = 1;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wbcffi_init(
    info: *const InitInfo,
    entries: *const ConfigEntry,
    count: usize,
) -> Pointer {
    let Some(toolkit) = Toolkit::found() else {
        return ptr::null_mut();
    };
    let Some(info) = (unsafe { info.as_ref() }) else {
        return ptr::null_mut();
    };
    let shows = unsafe { shows(entries, count) };
    let area = unsafe {
        let area = (toolkit.g_object_ref_sink)((toolkit.gtk_drawing_area_new)());
        (toolkit.gtk_widget_add_events)(area, BUTTON_PRESS_MASK);
        area
    };
    let mut plug = Box::new(Plug {
        toolkit,
        area,
        shows,
        watch: None,
        seen: RefCell::default(),
        width: Cell::new(0),
        ticks: Cell::new(false),
        last: Cell::new(None),
        looks: Cell::new(0),
    });
    let module = Module(info.module, info.queue_update);
    let eyes = match &plug.shows {
        Shows::Map { .. } => None,
        Shows::Workspaces(signs, _) => Some(Eyes::new(signs.clone(), Places::of_this_session())),
    };
    plug.watch = Watch::starts(eyes, move || module.updates());
    let plug = Box::into_raw(plug);
    unsafe {
        let toolkit = &(*plug).toolkit;
        let connect = |signal: &CStr, answers: Pointer| {
            (toolkit.g_signal_connect_data)(
                area,
                signal.as_ptr(),
                answers,
                plug.cast(),
                ptr::null_mut(),
                0,
            )
        };
        connect(c"draw", draws as *const () as Pointer);
        connect(c"button-press-event", pressed as *const () as Pointer);
        (toolkit.gtk_container_add)((info.get_root_widget)(info.module), area);
        (toolkit.gtk_widget_show)(area);
    }
    plug.cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wbcffi_deinit(plug: Pointer) {
    if plug.is_null() {
        return;
    }
    let mut plug = unsafe { Box::from_raw(plug.cast::<Plug>()) };
    plug.watch = None;
    unsafe {
        (plug.toolkit.gtk_widget_destroy)(plug.area);
        (plug.toolkit.g_object_unref)(plug.area);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wbcffi_update(plug: Pointer) {
    if let Some(plug) = unsafe { plug.cast::<Plug>().as_ref() } {
        plug.hears();
    }
}

unsafe extern "C" fn draws(_: Pointer, cairo: Pointer, plug: Pointer) -> c_int {
    if let Some(plug) = unsafe { plug.cast::<Plug>().as_ref() } {
        plug.draws(cairo);
    }
    0
}

unsafe extern "C" fn pressed(_: Pointer, event: Pointer, plug: Pointer) -> c_int {
    let plug = unsafe { plug.cast::<Plug>().as_ref() };
    plug.is_some_and(|plug| plug.pressed(event)).into()
}

unsafe extern "C" fn ticked(_: Pointer, clock: Pointer, plug: Pointer) -> c_int {
    let plug = unsafe { plug.cast::<Plug>().as_ref() };
    plug.is_some_and(|plug| plug.ticked(clock)).into()
}

unsafe fn shows(entries: *const ConfigEntry, count: usize) -> Shows {
    let entries = if entries.is_null() {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(entries, count) }
    };
    let value = |key: &str| {
        let named = entries.iter().find(|entry| {
            !entry.key.is_null()
                && unsafe { CStr::from_ptr(entry.key) }.to_bytes() == key.as_bytes()
        })?;
        if named.value.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(named.value) }.to_str().ok()
    };
    if value(SHOWS_KEY).is_some_and(|shows| shows.trim() == WORKSPACES) {
        let (shape, troubles) = Shape::read(value);
        for trouble in troubles {
            let _ = writeln!(io::stderr(), "bach-map: {trouble}");
        }
        let signs = value(ICONS_KEY).map(Signs::read).unwrap_or_default();
        return Shows::Workspaces(signs, shape);
    }
    let widest = value(WIDEST_KEY).and_then(|value| value.trim().parse::<u16>().ok());
    Shows::Map {
        widest: widest.map_or(WIDEST, |width| f64::from(width).max(TALLEST)),
    }
}

fn stands(news: &News) -> Vec<Area> {
    let monitors = news.told.iter().flat_map(|told| &told.monitors);
    monitors.map(|monitor| monitor.area).collect()
}

impl Plug {
    fn hears(&self) {
        let news = self.watch.as_ref().map(Watch::news).unwrap_or_default();
        {
            let mut seen = self.seen.borrow_mut();
            if stands(&news) != stands(&seen.news) {
                self.looks.set(LOOKS_FOR);
            }
            seen.news = news;
        }
        self.aims();
    }

    fn aims(&self) {
        let corner = self.corner();
        let height =
            f64::from(unsafe { (self.toolkit.gtk_widget_get_allocated_height)(self.area) });
        let width = {
            let mut seen = self.seen.borrow_mut();
            seen.corner = corner.or(seen.corner);
            seen.tall = if height < SMALLEST { TALLEST } else { height };
            let stands = seen.corner.zip(seen.news.told.as_ref());
            let tall = seen.tall;
            match &self.shows {
                Shows::Map { widest } => {
                    let map = stands.and_then(|(corner, told)| {
                        let widest = *widest;
                        Map::of(
                            told,
                            Room {
                                corner,
                                widest,
                                tall,
                            },
                        )
                    });
                    if seen.glide.aim() != map.as_ref() {
                        seen.glide.aims(map);
                    }
                    seen.glide.width()
                }
                Shows::Workspaces(_, shape) => {
                    let row = stands.and_then(|(corner, told)| {
                        Row::of(told, *shape, (corner, tall), |text| self.wide(text))
                    });
                    if seen.slide.aim() != row.as_ref() {
                        seen.slide.aims(row);
                    }
                    seen.slide.width()
                }
            }
        };
        self.asks_for(width);
        unsafe { (self.toolkit.gtk_widget_queue_draw)(self.area) };
        self.keeps_ticking();
    }

    fn asks_for(&self, width: f64) {
        let width = width.ceil() as c_int;
        if self.width.replace(width) != width {
            unsafe { (self.toolkit.gtk_widget_set_size_request)(self.area, width, self.lowest()) };
        }
    }

    fn lowest(&self) -> c_int {
        match &self.shows {
            Shows::Workspaces(_, shape) => shape.height.map_or(LOWEST, |tall| tall.ceil() as c_int),
            Shows::Map { .. } => LOWEST,
        }
    }

    fn keeps_ticking(&self) {
        let moves = self.seen.borrow().moves() || self.looks.get() > 0;
        if moves && !self.ticks.replace(true) {
            self.last.set(None);
            let plug = ptr::from_ref(self).cast_mut().cast();
            unsafe {
                (self.toolkit.gtk_widget_add_tick_callback)(
                    self.area,
                    ticked,
                    plug,
                    ptr::null_mut(),
                )
            };
        }
    }

    fn ticked(&self, clock: Pointer) -> bool {
        let now = unsafe { (self.toolkit.gdk_frame_clock_get_frame_time)(clock) };
        let passed = self.last.replace(Some(now)).map_or(0, |last| now - last);
        if self.looks.get() > 0 {
            self.looks.set(self.looks.get().saturating_sub(passed));
            if self.corner() != self.seen.borrow().corner {
                self.aims();
            }
        }
        let (moves, width) = {
            let mut seen = self.seen.borrow_mut();
            let moved = seen.moves();
            seen.glide.passes(passed as f64 / 1e6);
            seen.slide.passes(passed as f64 / 1e6);
            if moved {
                unsafe { (self.toolkit.gtk_widget_queue_draw)(self.area) };
            }
            (seen.moves(), seen.width())
        };
        self.asks_for(width);
        let goes_on = moves || self.looks.get() > 0;
        self.ticks.set(goes_on);
        goes_on
    }

    fn corner(&self) -> Option<(f64, f64)> {
        unsafe {
            let window = (self.toolkit.gtk_widget_get_window)(self.area);
            if window.is_null() {
                return None;
            }
            let display = (self.toolkit.gtk_widget_get_display)(self.area);
            let monitor = (self.toolkit.gdk_display_get_monitor_at_window)(display, window);
            if monitor.is_null() {
                return None;
            }
            let mut stands = Rectangle::default();
            (self.toolkit.gdk_monitor_get_geometry)(monitor, &raw mut stands);
            Some((f64::from(stands.x), f64::from(stands.y)))
        }
    }

    fn room(&self) -> (c_int, c_int) {
        unsafe {
            (
                (self.toolkit.gtk_widget_get_allocated_width)(self.area),
                (self.toolkit.gtk_widget_get_allocated_height)(self.area),
            )
        }
    }

    fn text(&self) -> [f32; 4] {
        let mut text = Rgba::default();
        unsafe {
            let style = (self.toolkit.gtk_widget_get_style_context)(self.area);
            let state = (self.toolkit.gtk_style_context_get_state)(style);
            (self.toolkit.gtk_style_context_get_color)(style, state, &raw mut text);
        }
        text.shares()
    }

    fn own(&self) -> Own {
        let named = |name: &CStr| {
            let mut colour = Rgba::default();
            let known = unsafe {
                let style = (self.toolkit.gtk_widget_get_style_context)(self.area);
                (self.toolkit.gtk_style_context_lookup_color)(style, name.as_ptr(), &raw mut colour)
            };
            (known != 0).then(|| colour.shares())
        };
        Own {
            workspace: named(c"bach_workspace"),
            active: named(c"bach_active_workspace"),
            active_text: named(c"bach_active_text"),
            active_icon: named(c"bach_active_icon"),
            text: named(c"bach_workspace_text"),
            edge: named(c"bach_edge"),
            window: named(c"bach_window"),
            icon: named(c"bach_icon"),
            focused: named(c"bach_focused"),
            focused_icon: named(c"bach_focused_icon"),
            urgent: named(c"bach_urgent"),
            view: named(c"bach_view"),
        }
    }

    fn written<Answer>(
        &self,
        text: &str,
        asks: impl FnOnce(Pointer, f64, f64) -> Answer,
    ) -> Option<Answer> {
        let text = CString::new(text).ok()?;
        let (mut width, mut height) = (0, 0);
        unsafe {
            let layout = (self.toolkit.gtk_widget_create_pango_layout)(self.area, text.as_ptr());
            if layout.is_null() {
                return None;
            }
            (self.toolkit.pango_layout_get_pixel_size)(layout, &raw mut width, &raw mut height);
            let answer = asks(layout, f64::from(width), f64::from(height));
            (self.toolkit.g_object_unref)(layout);
            Some(answer)
        }
    }

    fn wide(&self, text: &str) -> f64 {
        self.written(text, |_, width, _| width).unwrap_or(0.0)
    }

    fn writes(&self, surface: Pointer, written: &[Written]) {
        unsafe {
            let cairo = (self.toolkit.cairo_create)(surface);
            for one in written {
                let (ink, over) = match one.ink {
                    Ink::Of(ink) => (ink, OVER),
                    Ink::CutOut => ([0.0, 0.0, 0.0, 1.0], OUT),
                };
                let [red, green, blue, alpha] = ink.map(f64::from);
                (self.toolkit.cairo_set_operator)(cairo, over);
                (self.toolkit.cairo_set_source_rgba)(cairo, red, green, blue, alpha);
                self.written(&one.text, |layout, width, height| {
                    let ((x, y), fits) = one.stands((width, height));
                    if fits > 0.0 {
                        (self.toolkit.cairo_save)(cairo);
                        if let Some(room) = one.room {
                            (self.toolkit.cairo_rectangle)(
                                cairo,
                                room.x,
                                room.y,
                                room.width,
                                room.height,
                            );
                            (self.toolkit.cairo_clip)(cairo);
                        }
                        (self.toolkit.cairo_translate)(cairo, x, y);
                        (self.toolkit.cairo_scale)(cairo, fits, fits);
                        (self.toolkit.cairo_move_to)(cairo, 0.0, 0.0);
                        (self.toolkit.pango_cairo_show_layout)(cairo, layout);
                        (self.toolkit.cairo_restore)(cairo);
                    }
                });
            }
            (self.toolkit.cairo_destroy)(cairo);
        }
    }

    fn draws(&self, cairo: Pointer) {
        let (width, height) = self.room();
        let tall = f64::from(height);
        if tall >= SMALLEST && tall.to_bits() != self.seen.borrow().tall.to_bits() {
            self.aims();
        }
        let scale = unsafe { (self.toolkit.gtk_widget_get_scale_factor)(self.area) }.unsigned_abs();
        let picture = {
            let seen = self.seen.borrow();
            let colours = Colours {
                text: self.text(),
                focus: watch::focus(&seen.news),
            };
            let room = (width.unsigned_abs(), height.unsigned_abs());
            match &self.shows {
                Shows::Map { .. } => paint::picture(seen.glide.seen(), room, scale, colours)
                    .map(|picture| (picture, Vec::new())),
                Shows::Workspaces(..) => seen.slide.seen().and_then(|row| {
                    let own = self.own();
                    paint::labels(row, room, scale, &Palette { colours, own })
                }),
            }
        };
        if let Some((picture, written)) = picture {
            self.brings(cairo, (&picture, &written), scale);
        }
    }

    fn brings(
        &self,
        cairo: Pointer,
        (picture, written): (&paint::Picture, &[Written]),
        scale: u32,
    ) {
        let sides = c_int::try_from(picture.width).ok();
        let Some((width, height)) = sides.zip(c_int::try_from(picture.height).ok()) else {
            return;
        };
        unsafe {
            let surface = (self.toolkit.cairo_image_surface_create)(ARGB32, width, height);
            let to = (self.toolkit.cairo_image_surface_get_data)(surface);
            let stride = (self.toolkit.cairo_image_surface_get_stride)(surface);
            if let Ok(stride) = usize::try_from(stride)
                && !to.is_null()
            {
                let rows = picture.blue_first.chunks_exact(picture.width as usize * 4);
                for (index, row) in rows.enumerate() {
                    let room = row.len().min(stride);
                    ptr::copy_nonoverlapping(row.as_ptr(), to.add(index * stride), room);
                }
                (self.toolkit.cairo_surface_mark_dirty)(surface);
                let scale = f64::from(scale);
                (self.toolkit.cairo_surface_set_device_scale)(surface, scale, scale);
                self.writes(surface, written);
                (self.toolkit.cairo_set_source_surface)(cairo, surface, 0.0, 0.0);
                (self.toolkit.cairo_paint)(cairo);
            }
            (self.toolkit.cairo_surface_destroy)(surface);
        }
    }

    fn pressed(&self, event: Pointer) -> bool {
        let (mut button, mut x, mut y) = (0, 0.0, 0.0);
        let told = unsafe {
            (self.toolkit.gdk_event_get_button)(event, &raw mut button) != 0
                && (self.toolkit.gdk_event_get_coords)(event, &raw mut x, &raw mut y) != 0
        };
        if !told || button != LEFT_BUTTON {
            return false;
        }
        let (width, height) = self.room();
        let room = (f64::from(width), f64::from(height));
        let hit = {
            let seen = self.seen.borrow();
            match &self.shows {
                Shows::Map { .. } => seen.glide.at((x, y), room).map(Hit::Window),
                Shows::Workspaces(..) => seen.slide.seen().and_then(|row| row.at((x, y), room.1)),
            }
        };
        if let Some((hit, watch)) = hit.zip(self.watch.as_ref()) {
            watch.goes_to(hit);
        }
        hit.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn none(_: Pointer) -> Pointer {
        ptr::null_mut()
    }

    unsafe extern "C" fn nothing(_: Pointer) {}

    #[test]
    fn a_program_without_gtk_gets_no_map() {
        let info = InitInfo {
            module: ptr::null_mut(),
            version: c"0".as_ptr(),
            get_root_widget: none,
            queue_update: nothing,
        };
        let plug = unsafe { wbcffi_init(&raw const info, ptr::null(), 0) };
        assert!(plug.is_null());
        unsafe {
            wbcffi_update(plug);
            wbcffi_deinit(plug);
        }
    }

    fn shown(entries: &[(&CStr, &CStr)]) -> Shows {
        let entries: Vec<ConfigEntry> = entries
            .iter()
            .map(|(key, value)| ConfigEntry {
                key: key.as_ptr(),
                value: value.as_ptr(),
            })
            .collect();
        unsafe { shows(entries.as_ptr(), entries.len()) }
    }

    #[test]
    fn the_widest_map_comes_from_the_settings_of_the_bar() {
        let of = |key: &CStr, value: &CStr| shown(&[(key, value)]);
        let wide = |widest: f64| Shows::Map { widest };
        assert_eq!(of(c"max-width", c"300\n"), wide(300.0));
        assert_eq!(of(c"max-width", c"1"), wide(TALLEST));
        assert_eq!(of(c"max-width", c"wide"), wide(WIDEST));
        assert_eq!(of(c"height", c"300"), wide(WIDEST));
        assert_eq!(of(c"shows", c"map"), wide(WIDEST));
        assert_eq!(unsafe { shows(ptr::null(), 0) }, wide(WIDEST));
    }

    #[test]
    fn the_settings_of_the_bar_ask_for_the_workspaces_and_give_icons() {
        let plain = shown(&[(c"shows", c"workspaces\n")]);
        assert_eq!(plain, Shows::Workspaces(Signs::default(), Shape::default()));
        let icons = c"{\"kitty\" : \"K\"}\n";
        let own = shown(&[(c"icons", icons), (c"shows", c"workspaces")]);
        let signs = Signs::read(icons.to_str().unwrap());
        assert_ne!(signs, Signs::default());
        assert_eq!(own, Shows::Workspaces(signs, Shape::default()));
        let square = shown(&[
            (c"radius", c"0"),
            (c"edge", c"x"),
            (c"shows", c"workspaces"),
        ]);
        let shape = Shape {
            radius: 0.0,
            ..Shape::default()
        };
        assert_eq!(square, Shows::Workspaces(Signs::default(), shape));
    }
}

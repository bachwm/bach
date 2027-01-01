use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use bach_kit::look::Faces;
use bach_kit::window::{Dots, ONE, Sheets, in_dots, listens, lost, signed};
use bach_theme::{Followed, LOOKS_EVERY, Part};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::WlKeyboard;
use wayland_client::protocol::wl_pointer::WlPointer;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, EventQueue, QueueHandle};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase;

use crate::bach::{Bach, NOT_THERE, News};
use crate::keys::Keys;
use crate::page::{Does, Page, Spot, Tab, Worn};
use crate::painter::Painter;
use crate::plan::{Fitted, Plan, plan};
use crate::power::Keeper;
use crate::sheets::{Behind, fall_behind, filled};
use crate::tablet;
use crate::wheel::Wheel;
use crate::words::Speech;

const SOCKET: &str = "BACH_SOCKET";

pub fn run() -> Result<(), String> {
    let wayland = Connection::connect_to_env()
        .map_err(|error| format!("there is no session to open a window in: {error}"))?;
    let socket = env::var_os(SOCKET).filter(|path| !path.is_empty());
    serves(&wayland, socket.map(PathBuf::from), |name| {
        env::var_os(name)
    })
}

pub fn serves(
    wayland: &Connection,
    socket: Option<PathBuf>,
    named: impl Fn(&str) -> Option<OsString>,
) -> Result<(), String> {
    let mut theme = Followed::named(&named);
    theme.looks(says);
    let keeper = Keeper::named(&named, Instant::now());
    let tablet = tablet::Keeper::named(&named);
    let speech = Speech::named(named);
    let (mut queue, mut program) = begins(wayland, socket, speech, theme, keeper, tablet)?;
    let handle = queue.handle();
    loop {
        queue.dispatch_pending(&mut program).map_err(lost)?;
        if program.closed || program.page.is_done {
            return Ok(());
        }
        program.goes_on(Instant::now());
        program.shows(&handle)?;
        let bach = program.bach.iter().flat_map(Bach::lines);
        listens(wayland, &queue, bach, program.wakes_at(Instant::now()))?;
    }
}

fn says(line: &str) {
    let _ = writeln!(io::stderr(), "bach-settings: {line}");
}

fn worn(theme: &Followed) -> Worn {
    Worn {
        themes: theme.offers(),
        name: theme.name().to_owned(),
        mode: theme.mode(),
    }
}

fn begins(
    wayland: &Connection,
    socket: Option<PathBuf>,
    speech: Speech,
    theme: Followed,
    keeper: Keeper,
    tablet: tablet::Keeper,
) -> Result<(EventQueue<Program>, Program), String> {
    let (globals, queue) = registry_queue_init(wayland).map_err(lost)?;
    let handle = queue.handle();
    let missing = |error| format!("the session does not offer all that a window needs: {error}");
    let compositor: WlCompositor = globals.bind(&handle, 4..=5, ()).map_err(missing)?;
    let shell: XdgWmBase = globals.bind(&handle, 1..=6, ()).map_err(missing)?;
    let faces = Faces::built_in().ok_or("the built-in font cannot be read")?;
    let surface = compositor.create_surface(&handle, ());
    let window = shell.get_xdg_surface(&surface, &handle, ());
    let toplevel = window.get_toplevel(&handle, ());
    toplevel.set_title(speech.text("settings"));
    toplevel.set_app_id("bach-settings".to_owned());
    let viewporter: Option<WpViewporter> = globals.bind(&handle, 1..=1, ()).ok();
    let fractions: Option<WpFractionalScaleManagerV1> = globals.bind(&handle, 1..=1, ()).ok();
    let viewport = viewporter.zip(fractions).map(|(viewporter, fractions)| {
        fractions.get_fractional_scale(&surface, &handle, ());
        viewporter.get_viewport(&surface, &handle, ())
    });
    let _: WlSeat = globals.bind(&handle, 1..=9, ()).map_err(missing)?;
    let now = Instant::now();
    let mut page = Page::with(Rc::new(speech));
    page.worn = worn(&theme);
    if socket.is_none() {
        page.is_lost(NOT_THERE);
    }
    let mut program = Program {
        shm: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        shapes: globals.bind(&handle, 1..=1, ()).ok(),
        closed: false,
        window: Window {
            surface,
            toplevel,
            viewport,
            room: None,
            told: None,
            asked: (0, 0),
            configured: false,
            answers: false,
            scale: ONE,
            waits_for_a_frame: false,
            unseen: None,
        },
        keyboard: None,
        keys: Keys::default(),
        typing: false,
        pointer: None,
        bach: socket.map(|path| Bach::at(path, now)),
        page,
        plan: Plan::default(),
        fitted: Fitted::new(crate::plan::WIDE),
        painter: Painter::new(Rc::new(faces), theme.colours_of(Part::Settings)),
        theme,
        keeper,
        tablet,
        looks_at: now + LOOKS_EVERY,
        sheets: Sheets::default(),
        now,
    };
    program.window.asks_for_its_size();
    program.window.surface.commit();
    Ok((queue, program))
}

pub struct Program {
    pub(crate) shapes: Option<WpCursorShapeManagerV1>,
    pub(crate) closed: bool,
    pub(crate) window: Window,
    pub(crate) keyboard: Option<WlKeyboard>,
    pub(crate) keys: Keys,
    pub(crate) pointer: Option<Pointer>,
    pub(crate) sheets: Sheets<Behind>,
    shm: WlShm,
    bach: Option<Bach>,
    page: Page,
    typing: bool,
    plan: Plan,
    fitted: Fitted,
    painter: Painter,
    theme: Followed,
    keeper: Keeper,
    tablet: tablet::Keeper,
    looks_at: Instant,
    now: Instant,
}

pub struct Window {
    pub surface: WlSurface,
    pub toplevel: XdgToplevel,
    viewport: Option<WpViewport>,
    pub room: Option<(u32, u32)>,
    pub told: Option<(u32, u32)>,
    asked: (u32, u32),
    pub configured: bool,
    pub answers: bool,
    pub scale: u32,
    pub waits_for_a_frame: bool,
    unseen: Option<Dots>,
}

pub struct Pointer {
    pub pointer: WlPointer,
    pub shape: Option<WpCursorShapeDeviceV1>,
    pub entered: Option<u32>,
    pub shown: Option<Shape>,
    pub at: (f64, f64),
    pub wheel: Wheel,
}

impl Window {
    fn size(&self) -> (u32, u32) {
        self.told.unwrap_or_else(|| Fitted::largest(self.room))
    }

    pub fn asks_for_its_size(&mut self) {
        let size = Fitted::largest(self.room);
        if self.asked != size {
            self.asked = size;
            let (width, height) = (signed(size.0), signed(size.1));
            self.toplevel.set_min_size(width, height);
            self.toplevel.set_max_size(width, height);
        }
    }
}

impl Program {
    fn goes_on(&mut self, now: Instant) {
        self.now = now;
        let on_power = self.page.tab == Tab::Power;
        if let Some(works) = self.keeper.hears(on_power, now) {
            self.page.power.works = works;
        }
        if now >= self.looks_at {
            self.looks_at = now + LOOKS_EVERY;
            if on_power {
                self.keeper.looks(&mut self.page.power);
            }
            if self.page.tab == Tab::Tablet {
                self.tablet.looks(&mut self.page.hand);
                if let Some(why) = self.tablet.failed() {
                    says(&why);
                    self.page.saved = None;
                    self.page.trouble = Some(why);
                }
            }
            if self.theme.looks(says) || self.page.tab == Tab::Colours {
                self.painter.wears(self.theme.colours_of(Part::Settings));
                self.page.worn = worn(&self.theme);
            }
        }
        let news = self.bach.as_mut().map(|bach| bach.goes_on(now));
        for news in news.into_iter().flatten() {
            match news {
                News::State(state) => self.page.hears(state, now),
                News::Lost(why) => self.page.is_lost(why),
                News::Answered(refused) => self.page.is_answered(refused, now),
            }
        }
        let typing = self.page.is_typing();
        if self.typing != typing {
            self.typing = typing;
            self.keys.stop();
        }
        while let Some(key) = self.keys.repeated(now) {
            self.does_a_key(key, now);
        }
    }

    fn wakes_at(&self, now: Instant) -> Option<Instant> {
        let bach = self.bach.as_ref().and_then(Bach::wakes_at);
        let page = self.page.wakes_in(now).map(|after| now + after);
        let power = self.keeper.wakes_at(self.page.tab == Tab::Power, now);
        [bach, page, power, self.keys.wakes_at(), Some(self.looks_at)]
            .into_iter()
            .flatten()
            .min()
    }

    fn lays_out(&mut self) {
        let (width, height) = self.window.size();
        self.fitted = Fitted::new((width as f32, height as f32));
        self.plan = plan(
            &self.page,
            self.painter.faces(),
            self.fitted.board,
            self.now,
        );
    }

    fn shows(&mut self, handle: &QueueHandle<Self>) -> Result<(), String> {
        if !self.window.configured {
            return Ok(());
        }
        self.lays_out();
        self.points();
        if self.window.waits_for_a_frame {
            return Ok(());
        }
        let (width, height) = self.window.size();
        let scale = if self.window.viewport.is_some() {
            self.window.scale
        } else {
            ONE
        };
        let Some(size) = in_dots(width, scale).zip(in_dots(height, scale)) else {
            return Err(format!("a window of {width} by {height} is too large"));
        };
        let scale = scale as f32 / ONE as f32;
        let changed = self
            .painter
            .paint(self.plan.clone(), self.fitted, size, scale);
        if let Some(changed) = changed {
            fall_behind(&mut self.sheets, size, changed);
            let unseen = self.window.unseen.map(|unseen| unseen.with(changed));
            self.window.unseen = Some(unseen.unwrap_or(changed));
        }
        let (Some(unseen), Some(pixmap)) = (self.window.unseen, self.painter.pixmap()) else {
            if self.window.answers {
                self.window.surface.commit();
                self.window.answers = false;
            }
            return Ok(());
        };
        let Some(sheet) = filled(&mut self.sheets, pixmap, &self.shm, handle)? else {
            return Ok(());
        };
        let surface = &self.window.surface;
        let fits = self.window.viewport.as_ref();
        let fits = fits.map(|viewport| (viewport, (width, height)));
        sheet.goes_to(surface, [unseen], fits, None);
        surface.frame(handle, ());
        surface.commit();
        self.window.waits_for_a_frame = true;
        self.window.unseen = None;
        self.window.answers = false;
        Ok(())
    }

    fn asks(&mut self, does: Option<Does>, now: Instant) {
        if let Some((name, mode)) = self.page.picked.take() {
            let saved = self.theme.picks(&name, mode);
            self.is_saved("theme.kdl", saved);
        }
        if let Some((setting, value)) = self.page.sets.take() {
            let power = &mut self.page.power;
            let saved = self.keeper.sets(power, setting, value, now);
            self.is_saved(setting.file, saved);
        }
        if let Some(left_handed) = self.page.turns.take() {
            let saved = self.tablet.turns(left_handed);
            self.is_saved(tablet::FILE, saved);
        }
        if std::mem::take(&mut self.page.selects) {
            self.tablet.selects();
        }
        self.looks_at = now;
        let (Some(does), Some(bach)) = (does, &mut self.bach) else {
            return;
        };
        if let Err(why) = bach.asks(&does, now) {
            self.page.is_answered(Some(why), now);
        }
    }

    fn is_saved(&mut self, file: &'static str, saved: Result<(), String>) {
        if let Err(why) = &saved {
            says(why);
        }
        self.page.saved = Some(saved.map(|()| file));
    }

    pub(crate) fn is_hit(&mut self, code: u32, now: Instant) {
        let typing = self.page.is_typing();
        if let Some(key) = self.keys.pressed(code, now, typing) {
            self.does_a_key(key, now);
        }
    }

    fn does_a_key(&mut self, key: crate::page::Key, now: Instant) {
        self.lays_out();
        let does = self.page.key(key, &self.plan.order(), now);
        self.asks(does, now);
    }

    pub(crate) fn has_a_pointer_at(&mut self, at: (f64, f64)) {
        let on_the_board = self.fitted.on_the_board(at);
        let at = (f64::from(on_the_board.0), f64::from(on_the_board.1));
        if let Some(pointer) = &mut self.pointer {
            pointer.at = at;
        }
        self.page.drags(at);
    }

    pub(crate) fn presses(&mut self) {
        self.lays_out();
        let Some(pointer) = &mut self.pointer else {
            return;
        };
        let at = (pointer.at.0 as f32, pointer.at.1 as f32);
        let spot = self.plan.at(at);
        if self.page.trial().is_none() && self.page.dialog.is_none() {
            self.page.focus = None;
        }
        match spot {
            Some(Spot::Screen(id)) => {
                self.page.press(Spot::Screen(id), self.now);
                self.page.grabs(id, pointer.at, self.now);
            }
            None if self.page.open.is_some() => {
                let sheet = self.plan.sheet;
                if !sheet.is_some_and(|sheet| sheet.holds(at)) {
                    self.page.shuts();
                }
            }
            Some(spot) => self.page.holds(spot),
            None => {}
        }
    }

    pub(crate) fn lets_go(&mut self) {
        let now = Instant::now();
        self.lays_out();
        let Some(pointer) = &self.pointer else {
            return;
        };
        let at = (pointer.at.0 as f32, pointer.at.1 as f32);
        let does = if self.page.drag.is_some() {
            self.page.drops(f64::from(self.plan.unit), now)
        } else {
            self.page.lets_go(self.plan.at(at), now)
        };
        self.asks(does, now);
    }

    pub(crate) fn rolls(&mut self) {
        let Some(pointer) = &mut self.pointer else {
            return;
        };
        let rows = pointer.wheel.rows();
        if rows != 0 {
            self.page.scrolls(rows);
        }
    }

    fn points(&mut self) {
        let Some(pointer) = &mut self.pointer else {
            self.page.under = None;
            return;
        };
        let at = (pointer.at.0 as f32, pointer.at.1 as f32);
        let under = pointer.entered.and_then(|_| self.plan.at(at));
        if self.page.under != under {
            self.page.under = under;
            self.lays_out();
        }
        let Some(pointer) = &mut self.pointer else {
            return;
        };
        let wanted = match (&self.page.drag, under) {
            (Some(drag), _) if drag.moving => Shape::Grabbing,
            (_, Some(Spot::Screen(_))) if self.plan.sheet.is_none() => Shape::Grab,
            (_, Some(_)) => Shape::Pointer,
            _ => Shape::Default,
        };
        if let (Some(entered), Some(shape)) = (pointer.entered, &pointer.shape)
            && pointer.shown != Some(wanted)
        {
            shape.set_shape(entered, wanted);
            pointer.shown = Some(wanted);
        }
    }

    pub(crate) fn leaves(&mut self) {
        if let Some(pointer) = &mut self.pointer {
            pointer.entered = None;
            pointer.wheel.stops();
        }
        self.page.held = None;
        self.page.drag = None;
    }
}

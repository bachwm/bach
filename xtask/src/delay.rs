use std::collections::VecDeque;
use std::fmt::Write;
use std::io::ErrorKind;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::time::{ClockId, clock_gettime};
use wayland_client::backend::WaylandError;
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_surface::{self, WlSurface},
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::presentation_time::client::{
    wp_presentation::{self, WpPresentation},
    wp_presentation_feedback::{self, WpPresentationFeedback},
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

use crate::client::say;
use crate::mover::{DAMAGES_PIXELS_SINCE, Moves, OWN_SIZE, Picture, SQUARE, painted};

pub const READY: &str = "wayland-delay: move the mouse over the window and press keys, and keep the whole window in view on one screen";
const SAME_CLOCK: &str = "This is right only when the compositor tells the time of keys and of the mouse by the kernel's clock CLOCK_MONOTONIC.";
const USAGE: &str = "usage: cargo xtask wayland-delay [--seconds N]";
const USUALLY: u64 = 20;
const LONGEST: u64 = 600;
const MOST: usize = 1 << 21;
const UNANSWERED: usize = 64;
const STARTS_WITHIN: Duration = Duration::from_secs(10);
const CANNOT_BE_LATER: Duration = Duration::from_secs(10);
const MONOTONIC: u32 = 1;

fn asked(words: &[String]) -> Result<Duration, String> {
    let told = match words {
        [] => Some(USUALLY),
        [flag, told] if flag == "--seconds" => told.parse().ok(),
        _ => None,
    };
    told.filter(|told| (1..=LONGEST).contains(told))
        .map(Duration::from_secs)
        .ok_or_else(|| USAGE.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Key,
    Click,
    Movement,
}

const KINDS: [(Kind, &str); 3] = [
    (Kind::Key, "keys"),
    (Kind::Click, "clicks"),
    (Kind::Movement, "movements of the mouse"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Felt {
    kind: Kind,
    at: Duration,
    heard: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Presented(Duration),
    Spread,
    Discarded,
}

#[derive(Debug)]
struct Turn {
    number: u64,
    side: Side,
    screen: Option<u64>,
    felt: Vec<Felt>,
    fate: Option<Fate>,
}

#[derive(Debug, Default)]
struct Screens {
    on: Vec<u32>,
    changes: u64,
}

impl Screens {
    fn enters(&mut self, output: u32) {
        if !self.on.contains(&output) {
            self.on.push(output);
            self.changes = self.changes.wrapping_add(1);
        }
    }

    fn leaves(&mut self, output: u32) {
        let before = self.on.len();
        self.on.retain(|on| *on != output);
        if self.on.len() != before {
            self.changes = self.changes.wrapping_add(1);
        }
    }

    fn alone(&self) -> Option<u64> {
        (self.on.len() == 1).then_some(self.changes)
    }
}

#[derive(Debug, Default)]
struct Delays {
    owed: Vec<Felt>,
    sent: VecDeque<Turn>,
    side: Option<Side>,
    screens: Screens,
    shown: Vec<(Felt, Duration)>,
    kept: usize,
    wrong: usize,
    spread: usize,
    over: Option<String>,
}

impl Delays {
    fn felt(&mut self, felt: Felt) {
        let since = felt.heard.checked_sub(felt.at);
        if since.is_none_or(|since| since > CANNOT_BE_LATER) {
            self.wrong = self.wrong.saturating_add(1);
        } else if self.kept < MOST {
            self.kept += 1;
            self.owed.push(felt);
        } else {
            self.over = Some(format!("it felt more than {MOST} times and gave up"));
        }
    }

    fn next_side(&self) -> Side {
        let mut coming = self.sent.iter().rev();
        let last = coming.find(|turn| turn.fate != Some(Fate::Discarded));
        let last = last.map(|turn| turn.side).or(self.side);
        last.map_or(Side::Left, Side::other)
    }

    fn drawn(&mut self, number: u64, side: Side) {
        self.sent.push_back(Turn {
            number,
            side,
            screen: self.screens.alone(),
            felt: std::mem::take(&mut self.owed),
            fate: None,
        });
        if self.sent.len() > UNANSWERED {
            self.over = Some(format!(
                "the compositor never said what became of a picture, {UNANSWERED} pictures later"
            ));
        }
    }

    fn hears(&mut self, number: u64, fate: Fate) {
        let screen = self.screens.alone();
        let mut sent = self.sent.iter_mut();
        if let Some(turn) = sent.find(|turn| turn.number == number) {
            let one_screen = screen.is_some() && turn.screen == screen;
            turn.fate.get_or_insert(match fate {
                Fate::Presented(_) if !one_screen => Fate::Spread,
                fate => fate,
            });
        }
        while let Some(turn) = self.sent.pop_front_if(|turn| turn.fate.is_some()) {
            match (turn.fate, self.side) {
                (Some(Fate::Presented(at)), Some(side)) if side != turn.side => {
                    self.side = Some(turn.side);
                    self.saw(turn.felt, at);
                }
                (Some(Fate::Presented(_)), None) => {
                    self.side = Some(turn.side);
                    self.spread = self.spread.saturating_add(turn.felt.len());
                }
                (Some(Fate::Spread), _) => {
                    self.side = None;
                    self.spread = self.spread.saturating_add(turn.felt.len());
                }
                _ => {
                    let next = self.sent.front_mut().map(|turn| &mut turn.felt);
                    next.unwrap_or(&mut self.owed).splice(0..0, turn.felt);
                }
            }
        }
    }

    fn needs_a_start(&self) -> bool {
        self.side.is_none() && self.sent.is_empty() && self.screens.on.len() < 2
    }

    fn saw(&mut self, felt: Vec<Felt>, at: Duration) {
        for felt in felt {
            if at < felt.heard {
                self.wrong = self.wrong.saturating_add(1);
            } else {
                self.shown.push((felt, at));
            }
        }
    }

    fn within_bounds(&self) -> Result<(), String> {
        self.over.clone().map_or(Ok(()), Err)
    }

    fn told(&self, refresh: Option<Duration>) -> Result<String, String> {
        self.within_bounds()?;
        let mut out = String::new();
        if let Some(refresh) = refresh {
            let _ = writeln!(
                out,
                "The screen shows a new picture every {}.\n",
                millis(refresh)
            );
        }
        let _ = writeln!(
            out,
            "{:<34}{:>9}{:>20}{:>10}",
            "", "usual", "95 of 100 within", "slowest"
        );
        for (kind, name) in KINDS {
            let own = || self.shown.iter().filter(move |(felt, _)| felt.kind == kind);
            let count = own().count();
            let _ = writeln!(out, "{count} {name}");
            let heard = own().map(|(felt, _)| felt.heard.saturating_sub(felt.at));
            let shown = own().map(|(felt, shown)| shown.saturating_sub(felt.at));
            for (what, all) in [
                ("the app heard after", heard.collect::<Vec<Duration>>()),
                ("on the screen after", shown.collect()),
            ] {
                if let Some([usual, most, slowest]) = summed(all) {
                    let _ = writeln!(out, "  {what:<32}{usual:>9}{most:>20}{slowest:>10}");
                }
            }
        }
        let unsettled = self.sent.iter().map(|turn| turn.felt.len()).sum();
        for (count, why) in [
            (self.owed.len(), "had no picture yet at the end."),
            (
                unsettled,
                "are not known: at the end the compositor had not said what became of their picture or of one before it.",
            ),
            (
                self.spread,
                "were left out: the window was not on one screen alone, or had just come to one.",
            ),
            (
                self.wrong,
                "were left out: the compositor told a time for them that cannot be right.",
            ),
        ] {
            if count > 0 {
                let _ = writeln!(out, "{count} more {why}");
            }
        }
        let _ = writeln!(out, "\n{SAME_CLOCK}");
        Ok(out)
    }
}

fn summed(mut all: Vec<Duration>) -> Option<[String; 3]> {
    all.sort_unstable();
    let at = |hundredths: usize| {
        let rank = all.len().saturating_mul(hundredths).div_ceil(100);
        all.get(rank.checked_sub(1)?).copied()
    };
    Some([millis(at(50)?), millis(at(95)?), millis(at(100)?)])
}

fn millis(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1000.0)
}

fn when(now: Duration, told: u32) -> Duration {
    let low = (now.as_millis() & u128::from(u32::MAX)) as u32;
    let since = low.wrapping_sub(told).cast_signed();
    let by = Duration::from_millis(u64::from(since.unsigned_abs()));
    let whole = Duration::from_millis(u64::try_from(now.as_millis()).unwrap_or(u64::MAX));
    if since < 0 {
        whole.saturating_add(by)
    } else {
        whole.saturating_sub(by)
    }
}

fn now() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);
    Duration::new(
        now.tv_sec.unsigned_abs(),
        u32::try_from(now.tv_nsec).unwrap_or(0),
    )
}

#[derive(Default)]
struct App {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    shell: Option<XdgWmBase>,
    seat: Option<WlSeat>,
    presentation: Option<WpPresentation>,
    clock: Option<u32>,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    told: Option<(u32, u32)>,
    size: Option<(u32, u32)>,
    configured: bool,
    pictures: Vec<Picture>,
    outputs: Vec<(u32, WlOutput)>,
    turn: u64,
    fresh: bool,
    asks: bool,
    delays: Delays,
    refresh: Option<Duration>,
    answers: u32,
    closed: bool,
}

pub fn run(words: &[String]) -> Result<(), String> {
    let lasts = asked(words)?;
    let connection =
        Connection::connect_to_env().map_err(|e| format!("cannot reach a compositor: {e}"))?;
    say(&measured(&connection, lasts, STARTS_WITHIN)?);
    Ok(())
}

fn measured(
    connection: &Connection,
    lasts: Duration,
    starts_within: Duration,
) -> Result<String, String> {
    let mut until = now().saturating_add(starts_within);
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut app = App::default();
    connection.display().get_registry(&handle, ());
    for answers in 1..=2 {
        connection.display().sync(&handle, Answers);
        while app.answers < answers {
            hears(connection, &mut queue, &mut app, until)?;
            if now() >= until {
                return Err(format!(
                    "the compositor did not answer within {} seconds",
                    starts_within.as_secs()
                ));
            }
        }
    }
    let (Some(compositor), Some(shm), Some(shell), Some(_)) =
        (&app.compositor, app.shm.clone(), &app.shell, &app.seat)
    else {
        return Err(
            "the compositor offers no wl_compositor, wl_shm, xdg_wm_base or wl_seat".to_string(),
        );
    };
    let Some(presentation) = app.presentation.clone() else {
        return Err(
            "the compositor offers no wp_presentation, so it does not say when a picture reached the screen; Bach offers it only on real screens"
                .to_string(),
        );
    };
    if app.clock != Some(MONOTONIC) {
        return Err(format!(
            "the compositor tells time by clock {:?}, and the kernel tells the time of a key by clock {MONOTONIC}",
            app.clock
        ));
    }
    let surface = compositor.create_surface(&handle, ());
    let window = shell.get_xdg_surface(&surface, &handle, ());
    let top = window.get_toplevel(&handle, ());
    top.set_app_id("wayland-delay".to_string());
    top.set_title("wayland-delay".to_string());
    surface.commit();
    let mut started = false;
    while !app.closed && now() < until {
        hears(connection, &mut queue, &mut app, until)?;
        app.draws(&surface, &shm, &presentation, &handle)?;
        app.delays.within_bounds()?;
        if app.delays.side.is_some() && !std::mem::replace(&mut started, true) {
            say(&format!("{READY}, for {} seconds", lasts.as_secs()));
            until = now().saturating_add(lasts);
        }
    }
    if app.closed {
        return Err("the window was closed too early".to_string());
    }
    if !started {
        return Err(format!(
            "the compositor did not say within {} seconds that a picture was on the screen, with the window on one screen alone",
            starts_within.as_secs()
        ));
    }
    app.delays.told(app.refresh)
}

fn hears(
    connection: &Connection,
    queue: &mut EventQueue<App>,
    app: &mut App,
    until: Duration,
) -> Result<(), String> {
    let lost = |error: String| format!("lost the compositor: {error}");
    let heard = queue.dispatch_pending(app);
    if heard.map_err(|e| lost(e.to_string()))? > 0 {
        return Ok(());
    }
    let mut waits_for = PollFlags::IN;
    match connection.flush() {
        Ok(()) => {}
        Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {
            waits_for |= PollFlags::OUT;
        }
        Err(error) => return Err(lost(error.to_string())),
    }
    let Some(guard) = queue.prepare_read() else {
        return Ok(());
    };
    let left = until.saturating_sub(now());
    let left = Timespec::try_from(left).map_err(|e| lost(e.to_string()))?;
    let mut polled = [PollFd::from_borrowed_fd(guard.connection_fd(), waits_for)];
    match poll(&mut polled, Some(&left)) {
        Ok(_) | Err(Errno::INTR) => {}
        Err(error) => return Err(lost(error.to_string())),
    }
    let [polled] = polled;
    if !polled.revents().difference(PollFlags::OUT).is_empty() {
        match guard.read() {
            Ok(_) => {}
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(lost(error.to_string())),
        }
    }
    Ok(())
}

impl App {
    fn felt(&mut self, kind: Kind, told: u32) {
        let heard = now();
        let at = when(heard, told);
        self.delays.felt(Felt { kind, at, heard });
    }

    fn wants_to_draw(&self) -> bool {
        let starts = self.turn > 0 && self.delays.needs_a_start();
        self.fresh || (!self.asks && (starts || !self.delays.owed.is_empty()))
    }

    fn draws(
        &mut self,
        surface: &WlSurface,
        shm: &WlShm,
        presentation: &WpPresentation,
        handle: &QueueHandle<App>,
    ) -> Result<(), String> {
        if std::mem::take(&mut self.configured) {
            let size = self.told.unwrap_or(OWN_SIZE);
            if self.size == Some(size) {
                surface.commit();
            } else {
                for old in self.pictures.drain(..) {
                    old.buffer.destroy();
                }
                self.pictures = painted(shm, size, Moves::Part, handle)?;
                self.size = Some(size);
                self.fresh = true;
            }
        }
        if !self.wants_to_draw() {
            return Ok(());
        }
        let side = self.delays.next_side();
        let right = side == Side::Right;
        let pictures = self.pictures.iter_mut().enumerate();
        let mut free = pictures.filter(|(index, one)| one.free && (index % 2 == 1) == right);
        let Some((_, picture)) = free.next() else {
            return Ok(());
        };
        picture.free = false;
        surface.attach(Some(&picture.buffer), 0, 0);
        if std::mem::take(&mut self.fresh) {
            surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        } else {
            let side = i32::try_from(SQUARE).unwrap_or(i32::MAX);
            surface.damage_buffer(0, 0, side.saturating_mul(2), side);
        }
        if !std::mem::replace(&mut self.asks, true) {
            surface.frame(handle, ());
        }
        self.turn = self.turn.wrapping_add(1);
        presentation.feedback(surface, handle, self.turn);
        self.delays.drawn(self.turn, side);
        surface.commit();
        Ok(())
    }
}

impl Dispatch<WlRegistry, ()> for App {
    fn event(
        app: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let (name, interface, version) = match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => (name, interface, version),
            wl_registry::Event::GlobalRemove { name } => {
                for (_, gone) in app.outputs.extract_if(.., |(own, _)| *own == name) {
                    app.delays.screens.leaves(gone.id().protocol_id());
                    if gone.version() >= wl_output::REQ_RELEASE_SINCE {
                        gone.release();
                    }
                }
                return;
            }
            _ => return,
        };
        match interface.as_str() {
            "wl_compositor" if version >= DAMAGES_PIXELS_SINCE => {
                app.compositor = Some(registry.bind(name, DAMAGES_PIXELS_SINCE, handle, ()));
            }
            "wl_shm" => app.shm = Some(registry.bind(name, 1, handle, ())),
            "xdg_wm_base" => app.shell = Some(registry.bind(name, 1, handle, ())),
            "wl_seat" if app.seat.is_none() => {
                app.seat = Some(registry.bind(name, 1, handle, ()));
            }
            "wl_output" => {
                let version = version.min(wl_output::REQ_RELEASE_SINCE);
                app.outputs
                    .push((name, registry.bind(name, version, handle, ())));
            }
            "wp_presentation" => app.presentation = Some(registry.bind(name, 1, handle, ())),
            _ => {}
        }
    }
}

impl Dispatch<WpPresentation, ()> for App {
    fn event(
        app: &mut Self,
        _: &WpPresentation,
        event: wp_presentation::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation::Event::ClockId { clk_id } = event {
            app.clock = Some(clk_id);
        }
    }
}

impl Dispatch<WpPresentationFeedback, u64> for App {
    fn event(
        app: &mut Self,
        _: &WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        turn: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wp_presentation_feedback::Event::Presented {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
                refresh,
                ..
            } => {
                let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
                let at = Duration::new(seconds, tv_nsec.min(999_999_999));
                app.delays.hears(*turn, Fate::Presented(at));
                app.refresh = (refresh > 0).then(|| Duration::from_nanos(refresh.into()));
            }
            wp_presentation_feedback::Event::Discarded => {
                app.delays.hears(*turn, Fate::Discarded);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_surface::Event::Enter { output } => {
                app.delays.screens.enters(output.id().protocol_id());
            }
            wl_surface::Event::Leave { output } => {
                app.delays.screens.leaves(output.id().protocol_id());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            if has.contains(wl_seat::Capability::Keyboard) && app.keyboard.is_none() {
                app.keyboard = Some(seat.get_keyboard(handle, ()));
            }
            if has.contains(wl_seat::Capability::Pointer) && app.pointer.is_none() {
                app.pointer = Some(seat.get_pointer(handle, ()));
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            time,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            app.felt(Kind::Key, time);
        }
    }
}

impl Dispatch<WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Motion { time, .. } => app.felt(Kind::Movement, time),
            wl_pointer::Event::Button {
                time,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => app.felt(Kind::Click, time),
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            app.asks = false;
        }
    }
}

struct Answers;

impl Dispatch<WlCallback, Answers> for App {
    fn event(
        app: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        _: &Answers,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        app.answers = app.answers.saturating_add(1);
    }
}

impl Dispatch<WlBuffer, ()> for App {
    fn event(
        app: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for picture in &mut app.pictures {
                picture.free |= picture.buffer == *buffer;
            }
        }
    }
}

impl Dispatch<XdgWmBase, ()> for App {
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

impl Dispatch<XdgSurface, ()> for App {
    fn event(
        app: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            app.configured = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for App {
    fn event(
        app: &mut Self,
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
                    app.told = Some((width, height));
                }
            }
            xdg_toplevel::Event::Close => app.closed = true,
            _ => {}
        }
    }
}

delegate_noop!(App: ignore WlCompositor);
delegate_noop!(App: ignore WlShm);
delegate_noop!(App: ignore WlShmPool);
delegate_noop!(App: ignore WlOutput);

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;

    use super::*;

    fn ms(count: u64) -> Duration {
        Duration::from_millis(count)
    }

    fn key(at: u64) -> Felt {
        Felt {
            kind: Kind::Key,
            at: ms(at),
            heard: ms(at + 1),
        }
    }

    fn shown(delays: &Delays) -> Vec<(u64, u64)> {
        let told = |(felt, at): &(Felt, Duration)| (felt.at.as_millis(), at.as_millis());
        let told = delays.shown.iter().map(told);
        told.map(|(felt, at)| (felt as u64, at as u64)).collect()
    }

    #[test]
    fn the_words_say_for_how_long() {
        let words =
            |told: &str| -> Vec<String> { told.split_whitespace().map(String::from).collect() };
        assert_eq!(asked(&words("")), Ok(Duration::from_secs(20)));
        assert_eq!(asked(&words("--seconds 5")), Ok(Duration::from_secs(5)));
        for wrong in [
            "5",
            "--seconds",
            "--seconds 0",
            "--seconds 601",
            "--seconds 5 5",
        ] {
            assert_eq!(asked(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
    }

    fn on_one_screen() -> Delays {
        let mut delays = Delays {
            side: Some(Side::Right),
            ..Delays::default()
        };
        delays.screens.enters(1);
        delays
    }

    impl Delays {
        fn draws(&mut self, number: u64) -> Side {
            let side = self.next_side();
            self.drawn(number, side);
            side
        }

        fn presented(&mut self, number: u64, at: u64) {
            self.hears(number, Fate::Presented(ms(at)));
        }

        fn discarded(&mut self, number: u64) {
            self.hears(number, Fate::Discarded);
        }
    }

    #[test]
    fn a_key_is_on_the_screen_with_the_first_picture_that_was_drawn_after_it() {
        let mut delays = on_one_screen();
        delays.draws(1);
        delays.felt(key(10));
        delays.felt(key(12));
        delays.presented(1, 16);
        assert_eq!(shown(&delays), []);
        delays.draws(2);
        delays.felt(key(20));
        delays.presented(2, 32);
        assert_eq!(shown(&delays), [(10, 32), (12, 32)]);
        assert_eq!(delays.owed, [key(20)]);
    }

    #[test]
    fn a_picture_that_was_never_shown_hands_its_keys_to_the_next() {
        let mut delays = on_one_screen();
        delays.felt(key(1));
        delays.draws(1);
        delays.felt(key(2));
        delays.draws(2);
        delays.discarded(1);
        delays.discarded(1);
        delays.felt(key(3));
        delays.discarded(2);
        assert_eq!(delays.owed, [key(1), key(2), key(3)]);
        for turn in 3..=5 {
            delays.draws(turn);
        }
        delays.presented(5, 50);
        delays.discarded(4);
        assert_eq!(shown(&delays), []);
        delays.discarded(3);
        assert_eq!(shown(&delays), [(1, 50), (2, 50), (3, 50)]);
        assert!(delays.sent.is_empty() && delays.owed.is_empty());
    }

    #[test]
    fn each_key_counts_with_its_own_picture_in_whatever_order_the_answers_come() {
        let mut delays = on_one_screen();
        for turn in 1..=3 {
            delays.felt(key(turn));
            delays.draws(turn);
        }
        delays.presented(2, 30);
        delays.presented(3, 25);
        delays.presented(1, 20);
        assert_eq!(shown(&delays), [(1, 20), (2, 30), (3, 25)]);
        assert!(delays.sent.is_empty());
    }

    #[test]
    fn a_click_whose_picture_was_never_shown_changes_the_screen_with_the_next_one() {
        let mut delays = on_one_screen();
        let first = delays.draws(1);
        delays.presented(1, 16);
        delays.felt(key(20));
        let second = delays.draws(2);
        assert_ne!(first, second);
        delays.discarded(2);
        assert_eq!(delays.draws(3), second);
        delays.presented(3, 48);
        assert_eq!(shown(&delays), [(20, 48)]);
        assert_eq!(delays.next_side(), first);
    }

    #[test]
    fn a_picture_that_changes_nothing_on_the_screen_answers_no_key() {
        let mut delays = on_one_screen();
        let first = delays.draws(1);
        delays.presented(1, 16);
        delays.felt(key(20));
        delays.draws(2);
        delays.felt(key(21));
        assert_eq!(delays.draws(3), first);
        delays.discarded(2);
        delays.presented(3, 48);
        assert_eq!(shown(&delays), []);
        assert_eq!(delays.owed, [key(20), key(21)]);
        assert_ne!(delays.draws(4), first);
        delays.presented(4, 64);
        assert_eq!(shown(&delays), [(20, 64), (21, 64)]);
    }

    #[test]
    fn a_window_that_is_not_on_one_screen_alone_is_not_timed() {
        let mut delays = Delays::default();
        let mut turn = 0;
        let mut answers = |delays: &mut Delays, before: &dyn Fn(&mut Screens)| {
            turn += 1;
            delays.felt(key(turn * 100));
            delays.draws(turn);
            before(&mut delays.screens);
            delays.presented(turn, turn * 100 + 20);
            delays.needs_a_start()
        };
        let nothing = |_: &mut Screens| {};
        assert!(answers(&mut delays, &|screens| screens.enters(1)));
        assert!(!answers(&mut delays, &nothing));
        assert!(!answers(&mut delays, &nothing));
        assert!(!answers(&mut delays, &|screens| screens.enters(2)));
        assert!(!answers(&mut delays, &nothing));
        assert!(answers(&mut delays, &|screens| screens.leaves(1)));
        assert!(!answers(&mut delays, &nothing));
        assert!(!answers(&mut delays, &nothing));
        assert!(answers(&mut delays, &|screens| {
            screens.enters(1);
            screens.leaves(2);
        }));
        assert_eq!(shown(&delays), [(300, 320), (800, 820)]);
        let told = delays.told(None).unwrap();
        assert!(told.contains("\n7 more were left out: "), "{told}");
    }

    #[test]
    fn a_window_that_comes_back_to_one_screen_is_drawn_once_before_a_key_counts_again() {
        let mut delays = on_one_screen();
        assert_eq!(delays.draws(1), Side::Left);
        delays.presented(1, 16);
        delays.screens.enters(2);
        assert_eq!(delays.draws(2), Side::Right);
        delays.presented(2, 32);
        delays.screens.leaves(2);
        assert!(delays.needs_a_start());
        delays.draws(3);
        delays.felt(key(40));
        delays.presented(3, 48);
        assert_eq!(shown(&delays), []);
        delays.draws(4);
        delays.presented(4, 64);
        assert_eq!(shown(&delays), [(40, 64)]);
    }

    #[test]
    fn what_waits_behind_a_picture_without_an_answer_is_told_apart_from_what_was_not_drawn() {
        let mut delays = on_one_screen();
        for turn in 1..=3 {
            delays.felt(key(turn));
            delays.draws(turn);
        }
        delays.presented(2, 30);
        delays.presented(3, 40);
        delays.felt(key(50));
        let told = delays.told(None).unwrap();
        assert!(told.contains("\n0 keys\n"), "{told}");
        assert!(told.contains("\n1 more had no picture yet at the end.\n"));
        assert!(told.contains("\n3 more are not known: "), "{told}");
    }

    #[test]
    fn a_compositor_that_stops_answering_ends_the_measurement_in_time() {
        let (silent, ours) = UnixStream::pair().unwrap();
        let connection = Connection::from_socket(ours).unwrap();
        let started = now();
        let said = measured(&connection, ms(1), ms(50));
        assert!(said.unwrap_err().contains("did not answer within"));
        let mut queue = connection.new_event_queue();
        let mut app = App::default();
        let until = now() + ms(50);
        while now() < until {
            hears(&connection, &mut queue, &mut app, until).unwrap();
        }
        assert!(now() - started >= ms(100));
        drop(silent);
        let gone = hears(&connection, &mut queue, &mut app, now() + ms(60_000));
        assert!(gone.unwrap_err().contains("lost the compositor"));
    }

    #[test]
    fn the_time_of_an_event_is_found_beside_now_also_when_its_number_starts_over() {
        assert_eq!(when(ms(5_000), 4_990), ms(4_990));
        assert_eq!(when(ms(5_000), 5_003), ms(5_003));
        let over = 1 << 32;
        assert_eq!(when(ms(over + 5), u32::MAX), ms(over - 1));
        assert_eq!(when(ms(over - 1), 1), ms(over + 1));
        assert_eq!(when(ms(3 * over + 7), 7), ms(3 * over + 7));
        assert_eq!(
            when(ms(5_000) + Duration::from_micros(900), 4_999),
            ms(4_999)
        );
    }

    #[test]
    fn the_answer_tells_the_usual_and_the_slowest_of_each_kind() {
        let mut delays = on_one_screen();
        for at in 0..100 {
            delays.felt(key(at * 100));
            delays.draws(at + 1);
            delays.presented(at + 1, at * 100 + 10 + at);
        }
        delays.felt(key(20_000));
        let told = delays.told(Some(Duration::from_micros(16_667))).unwrap();
        let lines: Vec<String> = told
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<&str>>().join(" "))
            .collect();
        assert_eq!(
            lines,
            [
                "The screen shows a new picture every 16.7 ms.",
                "",
                "usual 95 of 100 within slowest",
                "100 keys",
                "the app heard after 1.0 ms 1.0 ms 1.0 ms",
                "on the screen after 59.0 ms 104.0 ms 109.0 ms",
                "0 clicks",
                "0 movements of the mouse",
                "1 more had no picture yet at the end.",
                "",
                SAME_CLOCK,
            ]
        );
    }

    #[test]
    fn as_many_as_it_says_were_that_fast_also_among_a_few() {
        let told = |all: &[u64]| summed(all.iter().map(|at| ms(*at)).collect());
        let words = |all: [&str; 3]| Some(all.map(String::from));
        assert_eq!(
            told(&[50, 2, 1, 4, 3]),
            words(["3.0 ms", "50.0 ms", "50.0 ms"])
        );
        assert_eq!(told(&[2, 1]), words(["1.0 ms", "2.0 ms", "2.0 ms"]));
        assert_eq!(told(&[7]), words(["7.0 ms"; 3]));
        assert_eq!(told(&[]), None);
        let twenty: Vec<u64> = (1..=20).collect();
        assert_eq!(told(&twenty), words(["10.0 ms", "19.0 ms", "20.0 ms"]));
    }

    #[test]
    fn a_time_that_cannot_be_right_is_left_out_and_said() {
        let mut delays = on_one_screen();
        let by_another_clock = Felt {
            heard: ms(9),
            ..key(10)
        };
        let long_ago = Felt {
            heard: ms(20_000),
            ..key(10)
        };
        delays.felt(by_another_clock);
        delays.felt(long_ago);
        delays.felt(key(10));
        delays.draws(1);
        delays.presented(1, 10);
        delays.felt(key(20));
        delays.draws(2);
        delays.presented(2, 40);
        assert_eq!(shown(&delays), [(20, 40)]);
        let told = delays.told(None).unwrap();
        assert!(told.contains("\n1 keys\n"), "{told}");
        assert!(told.contains("3 more were left out"), "{told}");
    }

    #[test]
    fn what_waits_for_an_answer_is_counted_and_has_an_end() {
        let mut delays = on_one_screen();
        let most = u64::try_from(UNANSWERED).unwrap();
        for turn in 1..=most {
            delays.felt(key(turn));
            delays.draws(turn);
        }
        assert_eq!(delays.within_bounds(), Ok(()));
        delays.draws(most + 1);
        assert!(delays.within_bounds().unwrap_err().contains("never said"));
        let mut delays = Delays {
            kept: MOST - 1,
            ..on_one_screen()
        };
        delays.felt(key(1));
        delays.draws(1);
        assert_eq!(delays.within_bounds(), Ok(()));
        delays.felt(key(2));
        assert!(delays.told(None).unwrap_err().contains("gave up"));
    }

    #[test]
    fn a_first_picture_that_was_never_shown_is_drawn_again_once_the_compositor_asks() {
        for asked_first in [true, false] {
            let mut app = App {
                asks: true,
                turn: 1,
                ..App::default()
            };
            app.delays.screens.enters(1);
            app.delays.draws(1);
            assert!(!app.wants_to_draw());
            if asked_first {
                app.asks = false;
                assert!(!app.wants_to_draw());
                app.delays.discarded(1);
            } else {
                app.delays.discarded(1);
                assert!(!app.wants_to_draw());
                app.asks = false;
            }
            assert!(app.wants_to_draw(), "{asked_first}");
            app.asks = true;
            app.turn = 2;
            app.delays.draws(2);
            app.delays.presented(2, 50);
            app.asks = false;
            assert!(!app.wants_to_draw());
        }
    }
}

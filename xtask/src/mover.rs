use std::io::BufRead;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wayland_client::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::WlCompositor,
    wl_registry::{self, WlRegistry},
    wl_seat::WlSeat,
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};
use wayland_protocols::wp::presentation_time::client::{
    wp_presentation::WpPresentation,
    wp_presentation_feedback::{self, WpPresentationFeedback},
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

use crate::client::{connected, picture, say};

const USAGE: &str = "usage: cargo xtask wayland-mover --still [--asked | --awake | --idle] | --part|--whole [--seconds N | --told]";
pub const APP_ID: &str = "wayland-mover";
const START: &str = "start";
const STOP: &str = "stop";
pub const ASK: &str = "ask";
pub const SEEN: &str = "seen";
pub const NOT_SEEN: &str = "not seen";
pub const UNUSED: &str = "nobody uses the machine";
pub const IN_USE: &str = "the machine is in use again";
const UNUSED_AFTER_MS: u32 = 5_000;
pub(crate) const OWN_SIZE: (u32, u32) = (800, 600);
pub(crate) const SQUARE: u32 = 64;
const PICTURES: usize = 4;
const BEHIND: u32 = 0xff20_2830;
const AHEAD: u32 = 0xffe0_a040;
const NEARLY_BEHIND: u32 = 0xff24_2c34;
pub(crate) const DAMAGES_PIXELS_SINCE: u32 = 4;
const MOST: usize = 1 << 22;
const HEARD_AT_MOST: usize = 2;
const LONGEST: u64 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    Nothing,
    Part,
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasts {
    UntilClosed,
    For(Duration),
    AsTold,
    WhileAsked,
    AwakeUntilClosed,
    TellsOfUse,
}

pub fn asked(words: &[String]) -> Result<(Moves, Lasts), String> {
    let wrong = || String::from(USAGE);
    let mut words = words.iter().map(String::as_str);
    let moves = match words.next() {
        Some("--still") => Moves::Nothing,
        Some("--part") => Moves::Part,
        Some("--whole") => Moves::Whole,
        _ => return Err(wrong()),
    };
    let lasts = match (words.next(), words.next(), words.next()) {
        (None, None, None) => Lasts::UntilClosed,
        (Some("--asked"), None, None) if moves == Moves::Nothing => Lasts::WhileAsked,
        (Some("--awake"), None, None) if moves == Moves::Nothing => Lasts::AwakeUntilClosed,
        (Some("--idle"), None, None) if moves == Moves::Nothing => Lasts::TellsOfUse,
        (Some("--told"), None, None) if moves != Moves::Nothing => Lasts::AsTold,
        (Some("--seconds"), Some(told), None) if moves != Moves::Nothing => {
            let told = told
                .parse()
                .ok()
                .filter(|told| (1..=LONGEST).contains(told));
            Lasts::For(Duration::from_secs(told.ok_or_else(wrong)?))
        }
        _ => return Err(wrong()),
    };
    Ok((moves, lasts))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Start(Instant),
    Stop(Instant),
    Ask,
}

fn told_by(lines: impl BufRead, heard: &SyncSender<Heard>) {
    let mut started = false;
    for line in lines.lines().map_while(Result::ok) {
        match line.trim() {
            START if !started => {
                started = true;
                let _ = heard.send(Heard::Start(Instant::now()));
            }
            STOP => break,
            _ => {}
        }
    }
    let _ = heard.send(Heard::Stop(Instant::now()));
}

fn listens(lasts: Lasts, connection: &Connection, handle: &QueueHandle<Mover>) -> Receiver<Heard> {
    let (heard, hears) = sync_channel(HEARD_AT_MOST);
    let (connection, handle) = (connection.clone(), handle.clone());
    spawn(move || {
        match lasts {
            Lasts::UntilClosed | Lasts::AwakeUntilClosed | Lasts::TellsOfUse => return,
            Lasts::For(time) => {
                let _ = heard.send(Heard::Start(Instant::now()));
                sleep(time);
                let _ = heard.send(Heard::Stop(Instant::now()));
            }
            Lasts::AsTold => told_by(std::io::stdin().lock(), &heard),
            Lasts::WhileAsked => {
                let lines = std::io::stdin().lock().lines().map_while(Result::ok);
                for _ in lines.filter(|line| line.trim() == ASK) {
                    let _ = heard.send(Heard::Ask);
                    wakes(&connection, &handle);
                }
                return;
            }
        }
        wakes(&connection, &handle);
    });
    hears
}

fn wakes(connection: &Connection, handle: &QueueHandle<Mover>) {
    connection.display().sync(handle, Wakes);
    let _ = connection.flush();
}

pub struct Paces {
    at: Vec<Instant>,
    most: usize,
    cut_short: bool,
}

impl Default for Paces {
    fn default() -> Paces {
        Paces {
            at: Vec::new(),
            most: MOST,
            cut_short: false,
        }
    }
}

impl Paces {
    pub fn asked(&mut self, now: Instant) {
        if self.at.len() < self.most {
            self.at.push(now);
        } else {
            self.cut_short = true;
        }
    }

    fn begins(&mut self, begun: Instant) {
        self.at.retain(|at| *at >= begun);
    }

    pub fn told(&self, begun: Instant, ended: Instant) -> Result<Value, String> {
        if self.cut_short {
            return Err(format!(
                "it was asked to draw more than {} times and could not note them all",
                self.most
            ));
        }
        let within: Vec<Instant> = (self.at.iter().copied())
            .filter(|at| (begun..=ended).contains(at))
            .collect();
        let after = |(from, to): (Instant, Instant)| to.saturating_duration_since(from);
        let mut waits: Vec<Duration> = within
            .iter()
            .copied()
            .zip(within.iter().copied().skip(1))
            .map(after)
            .collect();
        waits.sort_unstable();
        let usual = (waits.len().checked_sub(1))
            .and_then(|last| waits.get(last / 2))
            .copied();
        let first = within.first().copied().unwrap_or(ended);
        let last = within.last().copied().unwrap_or(begun);
        waits.extend([after((begun, first)), after((last, ended))]);
        waits.sort_unstable();
        let late = usual.map(|usual| waits.iter().filter(|wait| **wait * 2 > usual * 3).count());
        let millis = |wait: Duration| (wait.as_secs_f64() * 100_000.0).round() / 100.0;
        Ok(json!({
            "seconds": after((begun, ended)).as_secs_f64(),
            "asked": within.len(),
            "usual_wait_ms": usual.map(millis),
            "longest_wait_ms": waits.last().copied().map(millis),
            "late_waits": late,
        }))
    }
}

pub(crate) struct Picture {
    pub(crate) buffer: WlBuffer,
    pub(crate) free: bool,
}

struct Mover {
    moves: Moves,
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    shell: Option<XdgWmBase>,
    presentation: Option<WpPresentation>,
    keeps_awake: Option<ZwpIdleInhibitManagerV1>,
    tells_of_use: Option<ExtIdleNotifierV1>,
    seat: Option<WlSeat>,
    told: Option<(u32, u32)>,
    size: Option<(u32, u32)>,
    configured: bool,
    pictures: Vec<Picture>,
    turn: usize,
    due: bool,
    asks: bool,
    waits: bool,
    paces: Paces,
    without_a_picture: u64,
    closed: bool,
}

pub fn run(words: &[String]) -> Result<(), String> {
    let (moves, lasts) = asked(words)?;
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut mover = Mover {
        moves,
        compositor: None,
        shm: None,
        shell: None,
        presentation: None,
        keeps_awake: None,
        tells_of_use: None,
        seat: None,
        told: None,
        size: None,
        configured: false,
        pictures: Vec::new(),
        turn: 0,
        due: false,
        asks: false,
        waits: false,
        paces: Paces::default(),
        without_a_picture: 0,
        closed: false,
    };
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut mover)
        .map_err(|e| format!("the compositor did not answer: {e}"))?;
    let (Some(compositor), Some(shm), Some(shell)) =
        (&mover.compositor, mover.shm.clone(), &mover.shell)
    else {
        return Err("the compositor offers no wl_compositor, wl_shm or xdg_wm_base".to_string());
    };
    if compositor.version() < DAMAGES_PIXELS_SINCE {
        return Err(format!(
            "the compositor offers only version {} of wl_compositor, and this app needs {DAMAGES_PIXELS_SINCE}",
            compositor.version()
        ));
    }
    let surface = compositor.create_surface(&handle, ());
    let window = shell.get_xdg_surface(&surface, &handle, ());
    let top = window.get_toplevel(&handle, ());
    top.set_app_id(APP_ID.to_string());
    top.set_title(APP_ID.to_string());
    if lasts == Lasts::AwakeUntilClosed {
        let keeps_awake = mover.keeps_awake.as_ref();
        let keeps_awake =
            keeps_awake.ok_or("the compositor offers no zwp_idle_inhibit_manager_v1")?;
        keeps_awake.create_inhibitor(&surface, &handle, ());
    }
    if lasts == Lasts::TellsOfUse {
        let (Some(tells), Some(seat)) = (&mover.tells_of_use, &mover.seat) else {
            return Err("the compositor offers no ext_idle_notifier_v1 or wl_seat".to_string());
        };
        tells.get_idle_notification(UNUSED_AFTER_MS, seat, &handle, ());
    } else {
        surface.commit();
    }
    let hears = listens(lasts, &connection, &handle);
    let (mut begun, mut ended) = (None, None);
    while ended.is_none() && !mover.closed {
        queue
            .blocking_dispatch(&mut mover)
            .map_err(|e| format!("lost the compositor: {e}"))?;
        mover.draws(&surface, &shm, &handle)?;
        if mover.turn == 0 && lasts == Lasts::WhileAsked {
            continue;
        }
        for heard in hears.try_iter() {
            match heard {
                Heard::Start(at) => {
                    mover.paces.begins(at);
                    begun = Some(at);
                }
                Heard::Stop(at) => ended = Some(at),
                Heard::Ask => {
                    let presentation = mover.presentation.as_ref();
                    let presentation =
                        presentation.ok_or("the compositor offers no wp_presentation")?;
                    presentation.feedback(&surface, &handle, ());
                    surface.commit();
                }
            }
        }
    }
    let (Some(begun), Some(ended)) = (begun, ended) else {
        return match lasts {
            Lasts::UntilClosed
            | Lasts::WhileAsked
            | Lasts::AwakeUntilClosed
            | Lasts::TellsOfUse => Ok(()),
            _ if mover.closed => Err("the window was closed too early".to_string()),
            _ => Err(format!("it was told to stop before it was told {START:?}")),
        };
    };
    let mut told = mover.paces.told(begun, ended)?;
    if let Some(told) = told.as_object_mut() {
        let (width, height) = mover.size.unwrap_or_default();
        told.insert("size".to_string(), json!(format!("{width}x{height}")));
        told.insert(
            "without_a_free_picture".to_string(),
            json!(mover.without_a_picture),
        );
    }
    say(&told.to_string());
    Ok(())
}

impl Mover {
    fn draws(
        &mut self,
        surface: &WlSurface,
        shm: &WlShm,
        handle: &QueueHandle<Mover>,
    ) -> Result<(), String> {
        if std::mem::take(&mut self.configured) {
            let size = self.told.unwrap_or(OWN_SIZE);
            if self.size != Some(size) {
                for old in self.pictures.drain(..) {
                    old.buffer.destroy();
                }
                self.pictures = painted(shm, size, self.moves, handle)?;
                self.size = Some(size);
                self.due = true;
            } else {
                surface.commit();
            }
        }
        if !self.due {
            return Ok(());
        }
        let turn = self.turn;
        let picture = self
            .pictures
            .iter_mut()
            .enumerate()
            .find(|(index, picture)| picture.free && index % 2 == turn % 2);
        let Some((_, picture)) = picture else {
            self.without_a_picture = self
                .without_a_picture
                .saturating_add(u64::from(!self.waits));
            self.waits = true;
            return Ok(());
        };
        picture.free = false;
        self.waits = false;
        self.due = false;
        surface.attach(Some(&picture.buffer), 0, 0);
        if self.moves == Moves::Part && turn > 0 {
            let side = i32::try_from(SQUARE).unwrap_or(i32::MAX);
            surface.damage_buffer(0, 0, side.saturating_mul(2), side);
        } else {
            surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        }
        if self.moves != Moves::Nothing && !self.asks {
            surface.frame(handle, ());
            self.asks = true;
        }
        surface.commit();
        self.turn = turn.wrapping_add(1);
        Ok(())
    }
}

pub(crate) fn painted<D>(
    shm: &WlShm,
    (width, height): (u32, u32),
    moves: Moves,
    handle: &QueueHandle<D>,
) -> Result<Vec<Picture>, String>
where
    D: Dispatch<WlBuffer, ()> + Dispatch<WlShmPool, ()> + 'static,
{
    let mut pictures = Vec::new();
    for index in 0..PICTURES {
        let odd = index % 2 == 1;
        let row = |y: u32| -> Vec<u8> {
            let colour = |x: u32| match moves {
                Moves::Nothing => BEHIND,
                Moves::Whole if odd => NEARLY_BEHIND,
                Moves::Whole => BEHIND,
                Moves::Part if y < SQUARE && x / SQUARE == u32::from(odd) => AHEAD,
                Moves::Part => BEHIND,
            };
            (0..width).flat_map(|x| colour(x).to_le_bytes()).collect()
        };
        let mut pixels = row(0).repeat(SQUARE.min(height) as usize);
        pixels.extend(row(SQUARE).repeat(height.saturating_sub(SQUARE) as usize));
        let (buffer, _) = picture(shm, (width, height), Format::Xrgb8888, &pixels, handle)?;
        pictures.push(Picture { buffer, free: true });
    }
    Ok(pictures)
}

impl Dispatch<WlRegistry, ()> for Mover {
    fn event(
        mover: &mut Self,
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
                mover.compositor =
                    Some(registry.bind(name, version.min(DAMAGES_PIXELS_SINCE), handle, ()));
            }
            "wl_shm" => mover.shm = Some(registry.bind(name, 1, handle, ())),
            "xdg_wm_base" => mover.shell = Some(registry.bind(name, 1, handle, ())),
            "wp_presentation" => {
                mover.presentation = Some(registry.bind(name, 1, handle, ()));
            }
            "zwp_idle_inhibit_manager_v1" => {
                mover.keeps_awake = Some(registry.bind(name, 1, handle, ()));
            }
            "ext_idle_notifier_v1" => {
                mover.tells_of_use = Some(registry.bind(name, 1, handle, ()));
            }
            "wl_seat" => mover.seat = Some(registry.bind(name, 1, handle, ())),
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for Mover {
    fn event(
        mover: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            mover.paces.asked(Instant::now());
            mover.asks = false;
            mover.due = true;
        }
    }
}

struct Wakes;

impl Dispatch<WlCallback, Wakes> for Mover {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        _: wl_callback::Event,
        _: &Wakes,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlBuffer, ()> for Mover {
    fn event(
        mover: &mut Self,
        buffer: &WlBuffer,
        event: wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for picture in &mut mover.pictures {
                picture.free |= picture.buffer == *buffer;
            }
        }
    }
}

impl Dispatch<XdgWmBase, ()> for Mover {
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

impl Dispatch<XdgSurface, ()> for Mover {
    fn event(
        mover: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            mover.configured = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Mover {
    fn event(
        mover: &mut Self,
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
                    mover.told = Some((width, height));
                }
            }
            xdg_toplevel::Event::Close => mover.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WpPresentationFeedback, ()> for Mover {
    fn event(
        _: &mut Self,
        _: &WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wp_presentation_feedback::Event::Presented { .. } => say(SEEN),
            wp_presentation_feedback::Event::Discarded => say(NOT_SEEN),
            _ => {}
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for Mover {
    fn event(
        _: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => say(UNUSED),
            ext_idle_notification_v1::Event::Resumed => say(IN_USE),
            _ => {}
        }
    }
}

delegate_noop!(Mover: ignore ExtIdleNotifierV1);
delegate_noop!(Mover: ignore WlSeat);
delegate_noop!(Mover: ignore WpPresentation);
delegate_noop!(Mover: ignore ZwpIdleInhibitManagerV1);
delegate_noop!(Mover: ignore ZwpIdleInhibitorV1);
delegate_noop!(Mover: ignore WlCompositor);
delegate_noop!(Mover: ignore WlShm);
delegate_noop!(Mover: ignore WlShmPool);
delegate_noop!(Mover: ignore WlSurface);

#[cfg(test)]
mod tests {
    use super::*;

    fn words(told: &str) -> Vec<String> {
        told.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn the_words_say_what_moves_and_for_how_long() {
        let minute = Lasts::For(Duration::from_secs(60));
        for (told, wanted) in [
            ("--still", (Moves::Nothing, Lasts::UntilClosed)),
            ("--still --asked", (Moves::Nothing, Lasts::WhileAsked)),
            ("--still --awake", (Moves::Nothing, Lasts::AwakeUntilClosed)),
            ("--still --idle", (Moves::Nothing, Lasts::TellsOfUse)),
            ("--whole", (Moves::Whole, Lasts::UntilClosed)),
            ("--part --seconds 60", (Moves::Part, minute)),
            ("--part --told", (Moves::Part, Lasts::AsTold)),
        ] {
            assert_eq!(asked(&words(told)), Ok(wanted));
        }
        for wrong in [
            "",
            "--part 60",
            "--whole --seconds",
            "--whole --seconds 0",
            "--whole --seconds 3601",
            "--still --seconds 9",
            "--still --told",
            "--still --asked 9",
            "--still --awake 9",
            "--part --asked",
            "--part --awake",
            "--part --told 9",
        ] {
            assert_eq!(asked(&words(wrong)), Err(USAGE.to_string()), "{wrong}");
        }
    }

    #[test]
    fn what_it_is_told_begins_and_ends_what_counts() {
        let heard = |lines: &str| -> Vec<&str> {
            let (heard, hears) = sync_channel(HEARD_AT_MOST);
            told_by(lines.as_bytes(), &heard);
            let named = |heard| match heard {
                Heard::Start(_) => START,
                Heard::Stop(_) => STOP,
                Heard::Ask => ASK,
            };
            hears.try_iter().map(named).collect()
        };
        assert_eq!(heard("start\nstop\nstart\n"), [START, STOP]);
        assert_eq!(heard("what\nstart\n"), [START, STOP]);
        assert_eq!(heard(&"start\n".repeat(1000)), [START, STOP]);
        assert_eq!(heard(""), [STOP]);
    }

    fn paced(waits: &[u64]) -> (Paces, Instant, Instant) {
        let begun = Instant::now() + Duration::from_secs(1);
        let mut now = begun;
        let mut paces = Paces::default();
        for wait in waits {
            paces.asked(now);
            now += Duration::from_millis(*wait);
        }
        (paces, begun, now)
    }

    #[test]
    fn late_waits_are_counted_beside_the_usual_one() {
        let mut waits = [10; 100];
        (waits[50], waits[70]) = (20, 40);
        let (paces, begun, ended) = paced(&waits);
        let told = paces.told(begun, ended).unwrap();
        assert_eq!(told["seconds"], 1.04);
        assert_eq!(told["asked"], 100);
        assert_eq!(told["usual_wait_ms"], 10.0);
        assert_eq!(told["longest_wait_ms"], 40.0);
        assert_eq!(told["late_waits"], 2);
    }

    #[test]
    fn only_what_happened_between_start_and_stop_counts() {
        let (paces, begun, ended) = paced(&[500, 10, 10, 10, 10, 700, 10]);
        let after = |ms| begun + Duration::from_millis(ms);
        let told = paces.told(after(495), after(545)).unwrap();
        assert_eq!(told["asked"], 5);
        assert_eq!(told["longest_wait_ms"], 10.0);
        assert_eq!(told["late_waits"], 0);
        let stalled = paces
            .told(after(495), ended - Duration::from_millis(20))
            .unwrap();
        assert_eq!(stalled["asked"], 5);
        assert_eq!(stalled["longest_wait_ms"], 690.0);
        assert_eq!(stalled["late_waits"], 1);
    }

    #[test]
    fn an_app_that_was_asked_never_once_or_twice_says_so() {
        for (times, usual) in [(0, Value::Null), (1, Value::Null), (2, json!(10.0))] {
            let (paces, begun, _) = paced(&vec![10; times]);
            let told = paces
                .told(begun, begun + Duration::from_millis(50))
                .unwrap();
            assert_eq!(told["asked"], times);
            assert_eq!(told["usual_wait_ms"], usual);
            let longest = [50.0, 50.0, 40.0][times];
            assert_eq!(told["longest_wait_ms"], longest);
        }
    }

    #[test]
    fn more_requests_than_it_can_note_are_no_long_wait_but_a_failure() {
        let begun = Instant::now();
        let mut paces = Paces {
            most: 3,
            ..Paces::default()
        };
        paces.asked(begun);
        let begun = begun + Duration::from_secs(1);
        paces.begins(begun);
        let ask = |paces: &mut Paces, at| paces.asked(begun + Duration::from_millis(at));
        for at in [0, 10, 20] {
            ask(&mut paces, at);
        }
        let ended = begun + Duration::from_millis(30);
        assert_eq!(paces.told(begun, ended).unwrap()["asked"], 3);
        ask(&mut paces, 30);
        assert!(paces.told(begun, ended).is_err());
    }
}

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use wayland_client::backend::WaylandError;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

use crate::client::{connected, say};
use protocol::bach_wm_node_v1::BachWmNodeV1;
use protocol::bach_wm_output_v1::{self, BachWmOutputV1};
use protocol::bach_wm_seat_v1::BachWmSeatV1;
use protocol::bach_wm_v1::{self, BachWmV1};
use protocol::bach_wm_window_v1::{self, BachWmWindowV1};

#[allow(
    dead_code,
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    unused_imports,
    unused_variables,
    missing_docs,
    clippy::all,
    clippy::pedantic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
pub mod protocol {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../crates/bach-core/protocol/bach-wm-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("../crates/bach-core/protocol/bach-wm-v1.xml");

    const _READ_AGAIN_WHEN_CHANGED: &[u8] =
        include_bytes!("../../crates/bach-core/protocol/bach-wm-v1.xml");
}

pub const SAYS: &str = "wayland-wm: ";
pub const ROUND: &str = "wayland-wm: round ";
pub const TOLD: &str = "wayland-wm: told ";
pub const FINISHED: &str = "wayland-wm: finished";
pub const DURING: &str = "wayland-wm: told during round ";
pub const SCREEN: &str = "wayland-wm: screen ";
const READ_EVERY: Duration = Duration::from_millis(10);
const GLOBAL: &str = "bach_wm_v1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub hold: Option<Duration>,
    pub break_after: Option<u64>,
    pub quiet: bool,
    pub busy: bool,
    pub report: Option<PathBuf>,
}

impl Flags {
    pub fn read(words: &[String]) -> Result<Flags, String> {
        let mut flags = Flags::default();
        let mut words = words.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "--hold" => {
                    let ms = number(words.next(), "--hold")?;
                    flags.hold = Some(Duration::from_millis(ms));
                }
                "--break-after" => flags.break_after = Some(number(words.next(), "--break-after")?),
                "--quiet" => flags.quiet = true,
                "--busy" => flags.busy = true,
                "--report" => {
                    let path = words.next().ok_or("--report needs a file")?;
                    flags.report = Some(PathBuf::from(path));
                }
                other => return Err(format!("wayland-wm does not know {other}")),
            }
        }
        Ok(flags)
    }
}

fn number(word: Option<&String>, flag: &str) -> Result<u64, String> {
    word.and_then(|word| word.parse().ok())
        .ok_or_else(|| format!("{flag} needs a whole number"))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn side_by_side(screen: Spot, windows: usize) -> Vec<Spot> {
    let count = i32::try_from(windows).unwrap_or(i32::MAX).max(1);
    let width = (screen.width / count).max(1);
    (0..windows)
        .map(|at| {
            let at = i32::try_from(at).unwrap_or(i32::MAX);
            Spot {
                x: screen.x.saturating_add(width.saturating_mul(at)),
                y: screen.y,
                width,
                height: screen.height.max(1),
            }
        })
        .collect()
}

pub fn first_screen(screens: &[Spot]) -> Spot {
    screens
        .iter()
        .copied()
        .min_by_key(|screen| (screen.y, screen.x))
        .unwrap_or(Spot {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        })
}

pub fn round_line(number: u64, kind: &str, windows: usize, outputs: usize) -> String {
    format!("{ROUND}{number} {kind} windows {windows} outputs {outputs}")
}

pub fn told_line(windows: &[(i32, i32)], screens: &[Spot]) -> String {
    let windows: Vec<String> = windows
        .iter()
        .map(|(width, height)| format!("{width}x{height}"))
        .collect();
    let screens: Vec<String> = screens
        .iter()
        .map(|screen| {
            format!(
                "{}x{}+{}+{}",
                screen.width, screen.height, screen.x, screen.y
            )
        })
        .collect();
    format!(
        "{TOLD}windows [{}] outputs [{}]",
        windows.join(" "),
        screens.join(" ")
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub number: u64,
    pub kind: String,
    pub windows: usize,
    pub outputs: usize,
}

pub fn round(line: &str) -> Option<Round> {
    let mut words = line.strip_prefix(ROUND)?.split_whitespace();
    let number = words.next()?.parse().ok()?;
    let kind = words.next()?.to_string();
    let windows = words
        .next()
        .filter(|word| *word == "windows")
        .and(words.next())?
        .parse()
        .ok()?;
    let outputs = words
        .next()
        .filter(|word| *word == "outputs")
        .and(words.next())?
        .parse()
        .ok()?;
    words.next().is_none().then_some(Round {
        number,
        kind,
        windows,
        outputs,
    })
}

pub fn screen_line(identity: &str, what: &str) -> String {
    format!("{SCREEN}{identity} {what}")
}

pub fn identified(before: &str) -> &'static str {
    if before.is_empty() { "new" } else { "renamed" }
}

pub fn screen(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix(SCREEN)?.rsplit_once(' ')
}

pub fn told(line: &str) -> Option<(Vec<String>, Vec<String>)> {
    let rest = line.strip_prefix(TOLD)?.strip_prefix("windows [")?;
    let (windows, rest) = rest.split_once("] outputs [")?;
    let outputs = rest.strip_suffix(']')?;
    let words = |text: &str| text.split_whitespace().map(ToString::to_string).collect();
    Some((words(windows), words(outputs)))
}

struct Window {
    proxy: BachWmWindowV1,
    node: BachWmNodeV1,
    size: (i32, i32),
    asked: Option<(i32, i32)>,
}

struct Output {
    proxy: BachWmOutputV1,
    spot: Spot,
    identity: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Due {
    Manage,
    Render,
}

#[derive(Default)]
struct Wm {
    manager: Option<BachWmV1>,
    windows: Vec<Window>,
    opened: Vec<BachWmWindowV1>,
    outputs: Vec<Output>,
    seat: Option<BachWmSeatV1>,
    focused: Option<BachWmWindowV1>,
    due: Option<Due>,
    open: bool,
    current: u64,
    lines: Vec<String>,
    rounds: u64,
    finished: bool,
    unavailable: bool,
}

impl Wm {
    fn heard(&mut self, what: &str) {
        if self.open {
            self.lines.push(format!("{DURING}{}: {what}", self.current));
        }
    }

    fn screen_is(&mut self, proxy: &BachWmOutputV1, what: &str) {
        if let Some(output) = self
            .outputs
            .iter()
            .find(|output| output.proxy == *proxy && !output.identity.is_empty())
        {
            self.lines.push(screen_line(&output.identity, what));
        }
    }

    fn screens(&self) -> Vec<Spot> {
        self.outputs.iter().map(|output| output.spot).collect()
    }

    fn manage(&mut self, flags: &Flags) {
        let screen = first_screen(&self.screens());
        let broken = flags
            .break_after
            .is_some_and(|after| self.rounds >= after.saturating_mul(2));
        if broken {
            for window in &self.windows {
                window.proxy.propose_dimensions(screen.width, screen.height);
            }
            if let Some(window) = self.windows.first() {
                window.proxy.propose_dimensions(0, 0);
            }
        } else {
            let layout = side_by_side(screen, self.windows.len());
            for (window, spot) in self.windows.iter_mut().zip(&layout) {
                let wanted = (spot.width, spot.height);
                if window.asked != Some(wanted) {
                    window.proxy.propose_dimensions(spot.width, spot.height);
                    window.asked = Some(wanted);
                }
            }
        }
        let newest = self.windows.last().map(|window| window.proxy.clone());
        if let Some(seat) = &self.seat
            && newest != self.focused
        {
            match &newest {
                Some(window) => seat.focus_window(window),
                None => seat.clear_focus(),
            }
            self.focused = newest;
        }
        if let Some(manager) = &self.manager {
            if broken && self.windows.is_empty() {
                self.open = false;
                manager.render_finish();
            } else {
                manager.manage_finish();
            }
        }
    }

    fn render(&mut self, flags: &Flags) {
        let layout = side_by_side(first_screen(&self.screens()), self.windows.len());
        for (window, spot) in self.windows.iter().zip(&layout) {
            window.node.set_position(spot.x, spot.y);
            window.node.place_top();
        }
        self.open = false;
        if let Some(manager) = &self.manager {
            manager.render_finish();
            if flags.busy {
                manager.manage_dirty();
            }
        }
    }
}

pub fn run(words: &[String]) -> Result<(), String> {
    let flags = Flags::read(words)?;
    let connection = connected()?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut wm = Wm::default();
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut wm)
        .map_err(|e| format!("Bach did not answer: {e}"))?;
    if wm.manager.is_none() {
        return Err(format!("Bach offers no {GLOBAL} to this program"));
    }
    let mut told = false;
    loop {
        if let Err(error) = queue.blocking_dispatch(&mut wm) {
            say(&format!(
                "{SAYS}lost Bach after {} rounds: {error}",
                wm.rounds
            ));
            return Err(format!("lost Bach: {error}"));
        }
        if wm.unavailable {
            return Err("Bach has another window manager".to_string());
        }
        if wm.finished {
            say(FINISHED);
            return Ok(());
        }
        let Some(due) = wm.due.take() else {
            continue;
        };
        wm.rounds = wm.rounds.saturating_add(1);
        let kind = match due {
            Due::Manage => "manage",
            Due::Render => "render",
        };
        if !told && due == Due::Render {
            told = true;
            let sizes: Vec<(i32, i32)> = wm.windows.iter().map(|window| window.size).collect();
            let line = told_line(&sizes, &wm.screens());
            say(&line);
            if let Some(path) = &flags.report {
                report(path, &line)?;
            }
        }
        if !flags.quiet {
            say(&round_line(
                wm.rounds,
                kind,
                wm.windows.len(),
                wm.outputs.len(),
            ));
        }
        if let Some(round) = flags.report.as_ref().filter(|_| !flags.quiet) {
            report(
                round,
                &round_line(wm.rounds, kind, wm.windows.len(), wm.outputs.len()),
            )?;
        }
        if let Some(hold) = flags.hold {
            held(&mut queue, &mut wm, hold)?;
        }
        match due {
            Due::Manage => wm.manage(&flags),
            Due::Render => wm.render(&flags),
        }
        if let Err(error) = connection.flush() {
            say(&format!(
                "{SAYS}lost Bach after {} rounds: {error}",
                wm.rounds
            ));
            return Err(format!("lost Bach: {error}"));
        }
        for line in std::mem::take(&mut wm.lines) {
            say(&line);
            if let Some(path) = &flags.report {
                report(path, &line)?;
            }
        }
    }
}

fn held(queue: &mut EventQueue<Wm>, wm: &mut Wm, hold: Duration) -> Result<(), String> {
    let until = Instant::now() + hold;
    let rounds = wm.rounds;
    let lost = |error: String| {
        say(&format!("{SAYS}lost Bach after {rounds} rounds: {error}"));
        format!("lost Bach: {error}")
    };
    loop {
        if let Some(guard) = queue.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => return Err(lost(error.to_string())),
            }
        }
        if let Err(error) = queue.dispatch_pending(wm) {
            return Err(lost(error.to_string()));
        }
        if Instant::now() >= until {
            return Ok(());
        }
        std::thread::sleep(READ_EVERY);
    }
}

fn report(path: &Path, line: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    writeln!(file, "{line}").map_err(|e| format!("cannot write to {}: {e}", path.display()))
}

impl Dispatch<WlRegistry, ()> for Wm {
    fn event(
        wm: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = event
            && interface == GLOBAL
            && wm.manager.is_none()
        {
            wm.manager = Some(registry.bind::<BachWmV1, (), Self>(name, 1, handle, ()));
        }
    }
}

impl Dispatch<BachWmV1, ()> for Wm {
    fn event(
        wm: &mut Self,
        _: &BachWmV1,
        event: bach_wm_v1::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        match event {
            bach_wm_v1::Event::Unavailable => wm.unavailable = true,
            bach_wm_v1::Event::Finished => wm.finished = true,
            bach_wm_v1::Event::ManageStart => {
                for proxy in std::mem::take(&mut wm.opened) {
                    let node = proxy.get_node(handle, ());
                    wm.windows.push(Window {
                        proxy,
                        node,
                        size: (0, 0),
                        asked: None,
                    });
                }
                wm.due = Some(Due::Manage);
                wm.open = true;
                wm.current = wm.rounds.saturating_add(1);
            }
            bach_wm_v1::Event::RenderStart => {
                wm.due = Some(Due::Render);
                wm.current = wm.rounds.saturating_add(1);
            }
            bach_wm_v1::Event::Window { id } => {
                wm.heard("a window");
                wm.opened.push(id);
            }
            bach_wm_v1::Event::Output { id } => {
                wm.heard("an output");
                wm.outputs.push(Output {
                    proxy: id,
                    spot: Spot::default(),
                    identity: String::new(),
                });
            }
            bach_wm_v1::Event::Seat { id } => wm.seat = Some(id),
            bach_wm_v1::Event::Note { .. }
            | bach_wm_v1::Event::NoteEnd
            | bach_wm_v1::Event::LabelRoom { .. }
            | bach_wm_v1::Event::MainOutput { .. } => {}
        }
    }

    wayland_client::event_created_child!(Wm, BachWmV1, [
        bach_wm_v1::EVT_WINDOW_OPCODE => (BachWmWindowV1, ()),
        bach_wm_v1::EVT_OUTPUT_OPCODE => (BachWmOutputV1, ()),
        bach_wm_v1::EVT_SEAT_OPCODE => (BachWmSeatV1, ()),
    ]);
}

impl Dispatch<BachWmWindowV1, ()> for Wm {
    fn event(
        wm: &mut Self,
        proxy: &BachWmWindowV1,
        event: bach_wm_window_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            bach_wm_window_v1::Event::Closed => {
                wm.heard("a window closed");
                wm.opened.retain(|opened| opened != proxy);
                if let Some(at) = wm.windows.iter().position(|window| window.proxy == *proxy) {
                    let window = wm.windows.remove(at);
                    window.node.destroy();
                    window.proxy.destroy();
                } else {
                    proxy.destroy();
                }
                if wm.focused.as_ref() == Some(proxy) {
                    wm.focused = None;
                }
            }
            bach_wm_window_v1::Event::Dimensions { width, height } => {
                if let Some(window) = wm.windows.iter_mut().find(|window| window.proxy == *proxy) {
                    window.size = (width, height);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<BachWmOutputV1, ()> for Wm {
    fn event(
        wm: &mut Self,
        proxy: &BachWmOutputV1,
        event: bach_wm_output_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            bach_wm_output_v1::Event::Removed => {
                wm.heard("an output removed");
                wm.screen_is(proxy, "removed");
                wm.outputs.retain(|output| output.proxy != *proxy);
                proxy.destroy();
            }
            bach_wm_output_v1::Event::Position { x, y } => {
                wm.heard("an output's position");
                if let Some(output) = wm.outputs.iter_mut().find(|output| output.proxy == *proxy) {
                    output.spot.x = x;
                    output.spot.y = y;
                }
            }
            bach_wm_output_v1::Event::Dimensions { width, height } => {
                wm.heard("an output's size");
                if let Some(output) = wm.outputs.iter_mut().find(|output| output.proxy == *proxy) {
                    output.spot.width = width;
                    output.spot.height = height;
                }
            }
            bach_wm_output_v1::Event::Identity { name } => {
                wm.heard("an output's identity");
                let mut said = identified("");
                if let Some(output) = wm.outputs.iter_mut().find(|output| output.proxy == *proxy) {
                    said = identified(&output.identity);
                    output.identity = name;
                }
                wm.screen_is(proxy, said);
            }
            bach_wm_output_v1::Event::GivenName { .. } => {
                wm.heard("an output's given name");
            }
            bach_wm_output_v1::Event::Held => {
                wm.heard("an output held");
                wm.screen_is(proxy, "held");
            }
            bach_wm_output_v1::Event::Lit => {
                wm.heard("an output lit again");
                wm.screen_is(proxy, "lit");
            }
            bach_wm_output_v1::Event::FreeArea { .. } => {
                wm.heard("an output's free area");
            }
            bach_wm_output_v1::Event::WorkspaceRequested { .. } => {
                wm.heard("a workspace asked for on an output");
            }
        }
    }
}

impl Dispatch<BachWmSeatV1, ()> for Wm {
    fn event(
        _: &mut Self,
        _: &BachWmSeatV1,
        _: <BachWmSeatV1 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<BachWmNodeV1, ()> for Wm {
    fn event(
        _: &mut Self,
        _: &BachWmNodeV1,
        _: <BachWmNodeV1 as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests;

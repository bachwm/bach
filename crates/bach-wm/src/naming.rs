use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bach_wm_model::MAX_WORKSPACE;
use bach_wm_model::names::NAME_MOST;
use bach_wm_model::state::State;

use crate::talk::{self, Answer, Answered, MAX_ANSWER};
use crate::watch::{Heard, Watching};

pub const NAMES: &str = "names";
pub const NAMING: &str = "naming\n";
pub const MAX_NAMES: usize = 32 * 1024;
pub const REACHED_WITHIN: Duration = Duration::from_secs(5);
const TRIES_EVERY: Duration = Duration::from_millis(100);

pub fn asks_to_name(words: &[String]) -> bool {
    matches!(words, [word] if word == NAMES)
}

type Given = BTreeMap<u32, String>;
type Wake = dyn Fn() + Send + Sync;

#[derive(Default)]
struct Now {
    taken: bool,
    fresh: bool,
    names: Given,
}

struct Shared {
    now: Mutex<Now>,
    wake: Box<Wake>,
}

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn give(&self, names: Given, taken: bool) {
        let mut now = self.now();
        now.taken = taken;
        let changed = now.names != names;
        now.fresh |= changed;
        now.names = names;
        drop(now);
        if changed {
            (self.wake)();
        }
    }
}

pub struct Names {
    shared: Arc<Shared>,
}

impl Names {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Names {
        Names {
            shared: Arc::new(Shared {
                now: Mutex::default(),
                wake: Box::new(wake),
            }),
        }
    }

    pub fn news(&self) -> Option<Given> {
        let mut now = self.shared.now();
        std::mem::take(&mut now.fresh).then(|| now.names.clone())
    }

    pub fn naming(&self, watch: impl FnOnce() -> Answered<Watching>) -> Answered<Naming> {
        let mut now = self.shared.now();
        if now.taken {
            return Err("another program names the workspaces already".to_string());
        }
        let watching = watch()?;
        now.taken = true;
        drop(now);
        Ok(Naming {
            shared: Arc::clone(&self.shared),
            watching,
        })
    }
}

pub struct Naming {
    shared: Arc<Shared>,
    watching: Watching,
}

impl Drop for Naming {
    fn drop(&mut self) {
        self.shared.give(Given::new(), false);
    }
}

impl Naming {
    pub fn tells(&self, stream: &UnixStream) {
        let mut said = Vec::new();
        let hears = |part: &[u8]| {
            said.extend_from_slice(part);
            if said.len() > MAX_NAMES {
                return Heard::Nonsense;
            }
            if !(said == b"\n" || said.ends_with(b"\n\n")) {
                return Heard::Part;
            }
            match names_in(&std::mem::take(&mut said)) {
                Some(names) => {
                    self.shared.give(names, true);
                    Heard::Whole
                }
                None => Heard::Nonsense,
            }
        };
        self.watching.talks(stream, NAMING, written, hears);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tenant {
    pub focused: bool,
    pub fullscreen: bool,
    pub app_id: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub number: u32,
    pub focused: bool,
    pub windows: Vec<Tenant>,
}

fn marks(marks: &[(bool, &str)]) -> String {
    let on = marks.iter().filter(|(on, _)| *on);
    on.map(|(_, word)| format!(" {word}")).collect()
}

const ESCAPED: [(char, char); 4] = [('\\', '\\'), ('\n', 'n'), ('\r', 'r'), ('\t', 't')];

fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for letter in text.chars() {
        match ESCAPED.iter().find(|(of, _)| *of == letter) {
            Some((_, by)) => written.extend(['\\', *by]),
            None => written.push(letter),
        }
    }
    written
}

fn unescaped(written: &str) -> Option<String> {
    let mut text = String::with_capacity(written.len());
    let mut letters = written.chars();
    while let Some(letter) = letters.next() {
        text.push(match letter {
            '\\' => {
                let by = letters.next()?;
                ESCAPED.iter().find(|(_, one)| *one == by)?.0
            }
            letter => letter,
        });
    }
    Some(text)
}

fn written(state: &State) -> Answer {
    let mut text = String::new();
    for workspace in &state.workspaces {
        let marks_of_it = marks(&[(workspace.focused, "focused")]);
        let _ = writeln!(text, "workspace {}{marks_of_it}", workspace.number);
        let here = state
            .windows
            .iter()
            .filter(|window| window.workspace == Some(workspace.number) && window.behind.is_none());
        for window in here {
            let marks = marks(&[
                (window.focused, "focused"),
                (window.fullscreen || window.fake_fullscreen, "fullscreen"),
            ]);
            let (app_id, title) = (escaped(&window.app_id), escaped(&window.title));
            let _ = writeln!(text, "window{marks}\t{app_id}\t{title}");
        }
    }
    text.push('\n');
    if text.len() > MAX_ANSWER {
        return Err(format!("the windows take more than {MAX_ANSWER} bytes"));
    }
    Ok(text)
}

fn rooms_in(text: &str) -> Option<Vec<Room>> {
    let mut rooms: Vec<Room> = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let mut parts = line.splitn(3, '\t');
        let mut words = parts.next()?.split(' ');
        match words.next()? {
            "workspace" => rooms.push(Room {
                number: words.next()?.parse().ok()?,
                focused: words.any(|word| word == "focused"),
                windows: Vec::new(),
            }),
            "window" => {
                let marks: Vec<&str> = words.collect();
                rooms.last_mut()?.windows.push(Tenant {
                    focused: marks.contains(&"focused"),
                    fullscreen: marks.contains(&"fullscreen"),
                    app_id: unescaped(parts.next()?)?,
                    title: unescaped(parts.next()?)?,
                });
            }
            _ => return None,
        }
    }
    Some(rooms)
}

fn names_in(bytes: &[u8]) -> Option<Given> {
    let text = std::str::from_utf8(bytes).ok()?;
    let lines = text.lines().filter(|line| !line.is_empty());
    lines
        .map(|line| {
            let (number, name) = line.strip_prefix("name ")?.split_once(' ')?;
            let number: u32 = number.parse().ok()?;
            let fits = (1..=MAX_WORKSPACE).contains(&number) && name.len() <= NAME_MOST;
            fits.then(|| (number, name.to_string()))
        })
        .collect()
}

fn names_written(names: &Given) -> String {
    let lines = names.iter().filter_map(|(number, name)| {
        let name = bach_wm_model::names::cleaned(name)?;
        Some(format!("name {number} {name}\n"))
    });
    lines.chain(["\n".to_string()]).collect()
}

fn reached(
    wait: Duration,
    reaches: impl Fn() -> Result<UnixStream, String> + Send + 'static,
) -> Result<UnixStream, String> {
    let until = Instant::now() + wait;
    let (tells, told) = sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            loop {
                let reached = reaches();
                let done = reached.is_ok();
                if tells.send(reached).is_err() || done {
                    return;
                }
                std::thread::sleep(TRIES_EVERY);
            }
        })
        .map_err(|error| format!("cannot start a thread to reach bach-wm: {error}"))?;
    let mut why = talk::too_late(wait);
    loop {
        match told.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Err(error)) => why = error,
            Ok(reached) => return reached,
            Err(_) => return Err(why),
        }
    }
}

pub fn name_all(
    path: &Path,
    began: impl FnOnce(),
    mut name: impl FnMut(Vec<Room>) -> Given,
) -> Result<(), String> {
    let odd = || "bach-wm did not answer as it should".to_string();
    let away = |error: std::io::Error| match error.kind() {
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => "bach-wm ended".to_string(),
        _ => format!("bach-wm went away: {error}"),
    };
    let at = path.to_path_buf();
    let mut stream = reached(REACHED_WITHIN, move || talk::reaches(&at))?;
    let request = talk::request(&[NAMES.to_string()])?;
    let _ = stream.write_all(&request);
    let mut said = BufReader::new(stream);
    let most = u64::try_from(MAX_ANSWER).unwrap_or(u64::MAX);
    let mut began = Some(began);
    loop {
        let mut text = String::new();
        let mut line_starts = 0;
        loop {
            let left = most.saturating_sub(u64::try_from(text.len()).unwrap_or(u64::MAX));
            let count = said
                .by_ref()
                .take(left)
                .read_line(&mut text)
                .map_err(away)?;
            if count == 0 {
                return Err(if text.is_empty() {
                    "bach-wm ended".to_string()
                } else {
                    odd()
                });
            }
            let line = text.get(line_starts..).unwrap_or_default();
            if let Some(length) = line
                .strip_prefix(talk::REFUSED)
                .filter(|_| line_starts == 0)
            {
                let length: u64 = length.trim().parse().map_err(|_| odd())?;
                let mut why = String::new();
                let mut rest = said.by_ref().take(length.min(most));
                rest.read_to_string(&mut why).map_err(away)?;
                return Err(why);
            }
            if line_starts == 0 && line == NAMING && began.is_some() {
                if let Some(began) = began.take() {
                    began();
                }
                text.clear();
                continue;
            }
            if line == "\n" {
                break;
            }
            line_starts = text.len();
        }
        let rooms = rooms_in(&text)
            .filter(|_| began.is_none())
            .ok_or_else(odd)?;
        let names = names_written(&name(rooms));
        said.get_mut().write_all(names.as_bytes()).map_err(away)?;
    }
}

#[cfg(test)]
mod tests;

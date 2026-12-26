use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bach_wm_model::state::State;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

use crate::say;
use crate::talk::{self, Answer, MAX_ANSWER};
use crate::tell::{self, JSON, Question};

pub const WATCH: &str = "watch";
pub const MAX_WATCHERS: usize = 16;
pub const LINE_EVERY: Duration = Duration::from_millis(50);
const WATCHING: &str = "watching\n";
const NOT_AS_IT_SHOULD: &str = "bach-wm did not answer as it should";
const WATCHED: [Question; 4] = [
    Question::Windows,
    Question::Workspaces,
    Question::Monitors,
    Question::Mode,
];

pub fn asks_to_watch(words: &[String]) -> bool {
    words.iter().find(|word| *word != JSON).map(String::as_str) == Some(WATCH)
}

pub fn topics(words: &[String]) -> Result<Vec<Question>, String> {
    let named: Vec<Question> = words
        .iter()
        .filter(|word| *word != JSON)
        .skip(1)
        .map(|word| tell::named(word).filter(|topic| WATCHED.contains(topic)))
        .collect::<Option<_>>()
        .ok_or("`watch` takes any of `windows`, `workspaces`, `monitors` and `mode`, or nothing for all four")?;
    Ok(WATCHED
        .into_iter()
        .filter(|topic| named.is_empty() || named.contains(topic))
        .collect())
}

#[derive(Default)]
struct Now {
    state: Arc<State>,
    turn: u64,
    watchers: usize,
    over: bool,
}

#[derive(Default)]
struct Shared {
    now: Mutex<Now>,
    changed: Condvar,
}

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn post(&self, mut now: MutexGuard<'_, Now>, state: State) {
        if now.watchers > 0 && *now.state != state {
            now.state = Arc::new(state);
            now.turn = now.turn.wrapping_add(1);
            self.changed.notify_all();
        }
    }
}

#[derive(Default)]
pub struct Board {
    shared: Arc<Shared>,
}

impl Board {
    pub fn post(&self, state: impl FnOnce() -> State) {
        let watchers = self.shared.now().watchers;
        if watchers > 0 {
            let state = state();
            self.shared.post(self.shared.now(), state);
        }
    }

    pub fn watch(&self, topics: Vec<Question>, state: State) -> Result<Watching, String> {
        let mut now = self.shared.now();
        if now.watchers >= MAX_WATCHERS {
            return Err(format!(
                "{MAX_WATCHERS} others are watching bach-wm already"
            ));
        }
        now.watchers = now.watchers.saturating_add(1);
        self.shared.post(now, state);
        Ok(Watching {
            shared: Arc::clone(&self.shared),
            topics,
            ready: AtomicBool::new(true),
            gone: AtomicBool::new(false),
        })
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        self.shared.now().over = true;
        self.shared.changed.notify_all();
    }
}

pub(crate) enum Heard {
    Part,
    Whole,
    Nonsense,
}

pub struct Watching {
    shared: Arc<Shared>,
    topics: Vec<Question>,
    ready: AtomicBool,
    gone: AtomicBool,
}

impl Drop for Watching {
    fn drop(&mut self) {
        let mut now = self.shared.now();
        now.watchers = now.watchers.saturating_sub(1);
        if now.watchers == 0 {
            now.state = Arc::default();
        }
    }
}

impl Watching {
    fn next(&self, seen: Option<u64>) -> Option<(u64, Arc<State>)> {
        let mut now = self.shared.now();
        loop {
            if now.over || self.gone.load(Ordering::Acquire) {
                return None;
            }
            if self.ready.load(Ordering::Acquire) && seen != Some(now.turn) {
                return Some((now.turn, Arc::clone(&now.state)));
            }
            now = self
                .shared
                .changed
                .wait(now)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn is(&self, what: &AtomicBool) {
        let now = self.shared.now();
        what.store(true, Ordering::Release);
        self.shared.changed.notify_all();
        drop(now);
    }

    fn listens(&self, mut stream: &UnixStream, mut hears: impl FnMut(&[u8]) -> Heard) {
        let mut part = [0_u8; 256];
        loop {
            match stream.read(&mut part) {
                Ok(0) => break,
                Ok(count) => match hears(part.get(..count).unwrap_or_default()) {
                    Heard::Part => {}
                    Heard::Whole => self.is(&self.ready),
                    Heard::Nonsense => break,
                },
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        self.is(&self.gone);
    }

    fn writes(
        &self,
        mut stream: &UnixStream,
        begins: &str,
        written: impl Fn(&State) -> Answer,
    ) -> std::io::Result<()> {
        stream.write_all(begins.as_bytes())?;
        let mut seen = None;
        let mut last = String::new();
        while let Some((turn, state)) = self.next(seen) {
            seen = Some(turn);
            let line = match written(&state) {
                Ok(line) => line,
                Err(why) => {
                    talk::reply(stream, &Err(why));
                    return Ok(());
                }
            };
            drop(state);
            if line == last {
                continue;
            }
            self.ready.store(false, Ordering::Release);
            stream.write_all(line.as_bytes())?;
            last = line;
            std::thread::sleep(LINE_EVERY);
        }
        Ok(())
    }

    pub fn tells(&self, stream: &UnixStream) {
        let written = |state: &State| tell::watched(state, &self.topics);
        self.talks(stream, WATCHING, written, |_| Heard::Whole);
    }

    pub(crate) fn talks(
        &self,
        stream: &UnixStream,
        begins: &str,
        written: impl Fn(&State) -> Answer,
        hears: impl FnMut(&[u8]) -> Heard + Send,
    ) {
        let ready = stream
            .set_read_timeout(None)
            .and_then(|()| stream.set_write_timeout(None));
        if ready.is_err() {
            return;
        }
        std::thread::scope(|scope| {
            let looks = std::thread::Builder::new()
                .name("bach-wm-watched".to_string())
                .spawn_scoped(scope, || self.listens(stream, hears));
            match looks {
                Ok(_) => {
                    let _ = self.writes(stream, begins, written);
                }
                Err(error) => say(&format!("cannot answer one who watches: {error}")),
            }
            let _ = stream.shutdown(Shutdown::Both);
        });
    }
}

pub fn unless_the_reader_went(error: std::io::Error) -> Result<(), String> {
    match error.kind() {
        ErrorKind::BrokenPipe => Ok(()),
        _ => Err(format!("the answer cannot be written: {error}")),
    }
}

const ENDED: &str = "bach-wm ended";

fn away(error: std::io::Error) -> String {
    match error.kind() {
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => ENDED.to_string(),
        _ => format!("bach-wm went away: {error}"),
    }
}

struct Told<O> {
    said: BufReader<UnixStream>,
    out: O,
    wait: Duration,
    until: Option<Instant>,
}

impl<O: Write + AsFd> Told<O> {
    fn left(&self) -> Result<Option<Duration>, String> {
        let left = self
            .until
            .map(|until| until.saturating_duration_since(Instant::now()));
        match left {
            Some(Duration::ZERO) => Err(talk::too_late(self.wait)),
            left => Ok(left),
        }
    }

    fn is_there(&self) -> Result<bool, String> {
        let went = PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL;
        loop {
            let most = self.left()?.and_then(|left| Timespec::try_from(left).ok());
            let mut both = [
                PollFd::new(&self.out, PollFlags::empty()),
                PollFd::new(self.said.get_ref(), PollFlags::IN),
            ];
            match poll(&mut both, most.as_ref()) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(error) => return Err(format!("cannot wait for bach-wm: {error}")),
            }
            let [reader, bach_wm] = &both;
            if reader.revents().intersects(went) {
                return Ok(false);
            }
            self.left()?;
            if !bach_wm.revents().is_empty() {
                return Ok(true);
            }
        }
    }

    fn part(&mut self) -> Result<Option<&[u8]>, String> {
        if self.said.buffer().is_empty() && !self.is_there()? {
            return Ok(None);
        }
        let part = self.said.fill_buf().map_err(away)?;
        if part.is_empty() {
            return Err(ENDED.to_string());
        }
        self.until.get_or_insert_with(|| Instant::now() + self.wait);
        Ok(Some(part))
    }

    fn line(&mut self, most: usize) -> Result<Option<Vec<u8>>, String> {
        let mut line = Vec::new();
        while !line.ends_with(b"\n") {
            let Some(part) = self.part()? else {
                return Ok(None);
            };
            let end = part.iter().position(|byte| *byte == b'\n');
            let taken = end.map_or(part.len(), |at| at.saturating_add(1));
            line.extend(part.iter().take(taken));
            self.said.consume(taken);
            if line.len() > most {
                return Err(NOT_AS_IT_SHOULD.to_string());
            }
        }
        Ok(Some(line))
    }

    fn shows(&mut self, line: &[u8]) -> std::io::Result<()> {
        self.out.write_all(line)?;
        self.out.flush()
    }

    fn wants_more(&mut self) -> Result<(), String> {
        self.until = None;
        self.said.get_mut().write_all(b"\n").map_err(away)
    }

    fn refused(&mut self, head: &[u8]) -> Result<(), String> {
        let length = std::str::from_utf8(head).ok();
        let length: usize = length
            .and_then(|head| head.strip_prefix(talk::REFUSED)?.trim().parse().ok())
            .filter(|length| *length <= MAX_ANSWER)
            .ok_or(NOT_AS_IT_SHOULD)?;
        let mut why = Vec::new();
        while why.len() < length {
            let Some(part) = self.part()? else {
                return Ok(());
            };
            let taken = part.len().min(length.saturating_sub(why.len()));
            why.extend(part.iter().take(taken));
            self.said.consume(taken);
        }
        let why = String::from_utf8(why).map_err(|_| NOT_AS_IT_SHOULD)?;
        Err(talk::advised(why, self.said.get_ref()))
    }
}

pub fn watch(
    wait: Duration,
    path: PathBuf,
    words: Vec<String>,
    out: impl Write + AsFd,
) -> Result<(), String> {
    let until = Instant::now() + wait;
    let said = talk::within(wait, move || {
        let request = talk::request(&words)?;
        let mut stream = talk::reaches(&path)?;
        let _ = stream.write_all(&request);
        Ok(BufReader::new(stream))
    })?;
    let mut told = Told {
        said,
        out,
        wait,
        until: Some(until),
    };
    match told.line(talk::MAX_HEAD)? {
        Some(head) if head == WATCHING.as_bytes() => {}
        Some(head) => return told.refused(&head),
        None => return Ok(()),
    }
    loop {
        let line = match told.line(MAX_ANSWER)? {
            Some(line) if line.starts_with(b"{") => line,
            Some(head) => return told.refused(&head),
            None => return Ok(()),
        };
        if let Err(error) = told.shows(&line) {
            return unless_the_reader_went(error);
        }
        told.wants_more()?;
    }
}

#[cfg(test)]
mod tests;

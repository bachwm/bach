use std::ffi::OsString;
use std::fs::{File, TryLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use crate::naming::Naming;
use crate::say;
use crate::watch::Watching;

pub const FIRST_DISPLAY: &str = "wayland-1";
pub const MAX_CLIENTS: usize = 16;
pub const MAX_REQUEST: usize = 72 * 1024;
pub const MAX_ANSWER: usize = 16 * 1024 * 1024;
pub const MAX_HEAD: usize = 32;
pub const ASKED_WITHIN: Duration = Duration::from_secs(2);
pub const TAKEN_WITHIN: Duration = Duration::from_secs(5);
pub const READ_WITHIN: Duration = Duration::from_secs(2);
pub const CLIENT_WAITS: Duration = Duration::from_secs(10);
const AFTER_A_FAILURE: Duration = Duration::from_secs(1);
const NAMES_TRIED: usize = 16;
const DONE: &str = "done";
pub const REFUSED: &str = "refused";
const ANOTHER_BUILD: &str = "the bach-wm that runs is another build than this one: after an update, leave Bach and start it again";

type Wake = dyn Fn() + Send + Sync;
pub type Answered<T> = Result<T, String>;
pub type Answer = Answered<String>;
pub type Telling = Box<dyn FnOnce() -> Answer + Send>;

pub enum Answering {
    Text(Telling),
    Watch(Watching),
    Name(Naming),
}

pub fn path(runtime: Option<OsString>, display: Option<OsString>) -> Result<PathBuf, String> {
    let runtime = runtime
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or("XDG_RUNTIME_DIR is not set to a full path")?;
    let display = display
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| FIRST_DISPLAY.into());
    let display = display
        .to_str()
        .filter(|name| !name.contains('/'))
        .ok_or("WAYLAND_DISPLAY is not a plain name")?;
    Ok(runtime.join(format!("bach-wm-{display}.sock")))
}

pub fn own_path(runtime: Option<OsString>, display: Option<OsString>) -> Result<PathBuf, String> {
    let display = display
        .filter(|name| !name.is_empty())
        .ok_or("WAYLAND_DISPLAY does not say which Bach this is")?;
    path(runtime, Some(display))
}

pub struct Ask {
    pub words: Vec<String>,
    taken: Arc<AtomicBool>,
    answer: SyncSender<Answered<Answering>>,
}

impl Ask {
    #[cfg(test)]
    pub(crate) fn heard_by(answer: SyncSender<Answered<Answering>>) -> Ask {
        Ask {
            words: Vec::new(),
            taken: Arc::default(),
            answer,
        }
    }

    pub fn answer(self, answer: Answered<Answering>) {
        let _ = self.answer.try_send(answer);
    }
}

pub struct Door {
    asks: Receiver<Ask>,
    first: Option<Ask>,
    own: PathBuf,
    path: PathBuf,
    entry: (u64, u64),
    listener: UnixStream,
    closed: Arc<AtomicBool>,
    wake: Arc<Wake>,
    published: bool,
    locked_out: Arc<AtomicBool>,
}

fn entry(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()))
}

fn bind_beside(path: &Path) -> io::Result<(PathBuf, UnixListener)> {
    let mut tried = 0;
    loop {
        let own = path.with_file_name(format!("wm.{}-{tried}.new", std::process::id()));
        tried += 1;
        match UnixListener::bind(&own) {
            Err(error) if error.kind() == ErrorKind::AddrInUse && tried < NAMES_TRIED => {}
            bound => return bound.map(|listener| (own, listener)),
        }
    }
}

fn folder_of(path: &Path) -> io::Result<File> {
    File::open(path.parent().ok_or(ErrorKind::NotFound)?)
}

fn cannot(path: &Path, why: &dyn std::fmt::Display) -> String {
    let shown = path.display();
    format!("cannot open {shown}, so `bach-wm msg` will not work: {why}")
}

fn take_away(path: &Path, mine: (u64, u64), meanwhile: impl FnOnce()) {
    let Ok(folder) = folder_of(path) else {
        return;
    };
    if folder.try_lock().is_ok() && entry(path) == Some(mine) {
        meanwhile();
        let _ = std::fs::remove_file(path);
    }
    let _ = folder.unlock();
}

impl Door {
    pub fn open(path: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Result<Door, String> {
        let (own, listener) = bind_beside(&path).map_err(|e| cannot(&path, &e))?;
        let made = entry(&own).unwrap_or_default();
        let ready = std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o600))
            .and_then(|()| listener.try_clone());
        let again = ready.map_err(|e| {
            let _ = std::fs::remove_file(&own);
            cannot(&path, &e)
        })?;
        let (asks, heard) = sync_channel(MAX_CLIENTS);
        let closed = Arc::new(AtomicBool::new(false));
        let wake: Arc<Wake> = Arc::new(wake);
        let door = Door {
            asks: heard,
            first: None,
            own,
            path,
            entry: made,
            listener: UnixStream::from(OwnedFd::from(again)),
            closed: Arc::clone(&closed),
            wake: Arc::clone(&wake),
            published: false,
            locked_out: Arc::new(AtomicBool::new(false)),
        };
        std::thread::Builder::new()
            .name("bach-wm-listens".to_string())
            .spawn(move || listens(&listener, &closed, &asks, &wake))
            .map_err(|e| format!("cannot make the thread that hears `bach-wm msg`: {e}"))?;
        Ok(door)
    }

    pub fn publish(&mut self, in_control: impl FnOnce() -> bool) -> Result<(), String> {
        if self.published || self.locked_out.load(Ordering::Acquire) {
            return Ok(());
        }
        let folder = folder_of(&self.path).map_err(|e| cannot(&self.path, &e))?;
        match folder.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return self.waits_for(folder),
            Err(TryLockError::Error(error)) => return Err(cannot(&self.path, &error)),
        }
        let put = if in_control() {
            self.put_there()
        } else {
            Ok(())
        };
        let _ = folder.unlock();
        put
    }

    fn put_there(&mut self) -> Result<(), String> {
        if std::fs::symlink_metadata(&self.path).is_ok_and(|meta| !meta.file_type().is_socket()) {
            return Err(cannot(&self.path, &"something else than a socket is there"));
        }
        std::fs::rename(&self.own, &self.path).map_err(|e| cannot(&self.path, &e))?;
        self.published = true;
        Ok(())
    }

    fn waits_for(&self, folder: File) -> Result<(), String> {
        self.locked_out.store(true, Ordering::Release);
        let locked_out = Arc::clone(&self.locked_out);
        let wake = Arc::clone(&self.wake);
        std::thread::Builder::new()
            .name("bach-wm-waits".to_string())
            .spawn(move || {
                let _ = folder.lock();
                let _ = folder.unlock();
                locked_out.store(false, Ordering::Release);
                wake();
            })
            .map(|_| ())
            .map_err(|e| cannot(&self.path, &e))
    }

    pub fn one(&mut self) -> Option<Ask> {
        let first = self.first.take();
        first
            .into_iter()
            .chain(std::iter::from_fn(|| self.asks.try_recv().ok()))
            .find(|ask| !ask.taken.swap(true, Ordering::AcqRel))
    }

    pub fn waits(&mut self) -> bool {
        if self.first.is_none() {
            self.first = std::iter::from_fn(|| self.asks.try_recv().ok())
                .find(|ask| !ask.taken.load(Ordering::Acquire));
        }
        self.first.is_some()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.listener.shutdown(Shutdown::Both);
        take_away(&self.path, self.entry, || {});
        if entry(&self.own) == Some(self.entry) {
            let _ = std::fs::remove_file(&self.own);
        }
    }
}

struct Seat(Arc<AtomicUsize>);

impl Seat {
    fn take(taken: &Arc<AtomicUsize>) -> Option<Seat> {
        let one_more = |count: usize| (count < MAX_CLIENTS).then_some(count + 1);
        taken
            .try_update(Ordering::AcqRel, Ordering::Acquire, one_more)
            .ok()
            .map(|_| Seat(Arc::clone(taken)))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn listens(listener: &UnixListener, closed: &AtomicBool, asks: &SyncSender<Ask>, wake: &Arc<Wake>) {
    let seats = Arc::new(AtomicUsize::new(0));
    loop {
        let accepted = listener.accept();
        if closed.load(Ordering::Acquire) {
            return;
        }
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(error) => {
                say(&format!("cannot take a `bach-wm msg`: {error}"));
                std::thread::sleep(AFTER_A_FAILURE);
                continue;
            }
        };
        let Some(seat) = Seat::take(&seats) else {
            reply(
                &stream,
                &Err(format!("{MAX_CLIENTS} others are asking bach-wm just now")),
            );
            continue;
        };
        let asks = asks.clone();
        let wake = Arc::clone(wake);
        let served = std::thread::Builder::new()
            .name("bach-wm-answers".to_string())
            .spawn(
                move || match heard(&stream).and_then(|words| asked(words, &asks, &*wake)) {
                    Ok(Answering::Text(telling)) => reply(&stream, &telling()),
                    Ok(Answering::Watch(watching)) => {
                        drop(seat);
                        watching.tells(&stream);
                    }
                    Ok(Answering::Name(naming)) => {
                        drop(seat);
                        naming.tells(&stream);
                    }
                    Err(why) => reply(&stream, &Err(why)),
                },
            );
        if let Err(error) = served {
            say(&format!("cannot answer a `bach-wm msg`: {error}"));
        }
    }
}

fn whole(bytes: &[u8]) -> bool {
    bytes == b"\0" || bytes.ends_with(b"\0\0")
}

fn words(bytes: &[u8]) -> Result<Vec<String>, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| "what was asked is not UTF-8 text".to_string())?;
    let words: Vec<String> = text
        .strip_suffix('\0')
        .unwrap_or(text)
        .split_terminator('\0')
        .map(ToString::to_string)
        .collect();
    if words.iter().any(String::is_empty) {
        return Err("a word is empty".to_string());
    }
    Ok(words)
}

fn heard(mut stream: &UnixStream) -> Answered<Vec<String>> {
    let until = Instant::now() + ASKED_WITHIN;
    let mut bytes = Vec::new();
    let mut part = [0_u8; 4096];
    while !whole(&bytes) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("the question did not arrive in time".to_string());
        }
        let read = stream
            .set_read_timeout(Some(left))
            .and_then(|()| stream.read(&mut part));
        match read {
            Ok(0) => return Err("the question is not whole".to_string()),
            Ok(count) => bytes.extend_from_slice(part.get(..count).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(format!("the question cannot be read: {error}")),
        }
        if bytes.len() > MAX_REQUEST {
            return Err(format!("the question is longer than {MAX_REQUEST} bytes"));
        }
    }
    words(&bytes)
}

fn asked(words: Vec<String>, asks: &SyncSender<Ask>, wake: &Wake) -> Answered<Answering> {
    let (answer, answered) = sync_channel(1);
    let taken = Arc::new(AtomicBool::new(false));
    let ask = Ask {
        words,
        taken: Arc::clone(&taken),
        answer,
    };
    if asks.try_send(ask).is_err() {
        return Err("bach-wm has too many questions waiting".to_string());
    }
    wake();
    match answered.recv_timeout(TAKEN_WITHIN) {
        Ok(answer) => answer,
        Err(RecvTimeoutError::Timeout) if !taken.swap(true, Ordering::AcqRel) => Err(format!(
            "bach-wm had no turn from Bach within {} seconds; nothing was done",
            TAKEN_WITHIN.as_secs()
        )),
        Err(_) => answered
            .recv_timeout(TAKEN_WITHIN)
            .unwrap_or_else(|_| Err("bach-wm ended before it answered".to_string())),
    }
}

pub fn longest() -> u64 {
    u64::try_from(MAX_HEAD + MAX_ANSWER).unwrap_or(u64::MAX)
}

pub fn reply(mut stream: &UnixStream, answer: &Answer) {
    let (said, text) = match answer {
        Ok(text) => (DONE, text),
        Err(why) => (REFUSED, why),
    };
    let _ = stream
        .set_write_timeout(Some(READ_WITHIN))
        .and_then(|()| stream.write_all(format!("{said} {}\n", text.len()).as_bytes()))
        .and_then(|()| stream.write_all(text.as_bytes()));
}

pub fn request(words: &[String]) -> Answered<Vec<u8>> {
    let mut request: Vec<u8> = Vec::new();
    for word in words {
        if word.is_empty() || word.contains('\0') {
            return Err("a word is empty".to_string());
        }
        request.extend_from_slice(word.as_bytes());
        request.push(0);
    }
    request.push(0);
    Ok(request)
}

pub fn reaches(path: &Path) -> Answered<UnixStream> {
    UnixStream::connect(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => format!(
            "no bach-wm is running here: nobody listens at {}",
            path.display()
        ),
        _ => format!("cannot reach bach-wm at {}: {error}", path.display()),
    })
}

pub fn ask(path: &Path, words: &[String]) -> Answered<Answer> {
    let request = match request(words) {
        Ok(request) => request,
        Err(why) => return Ok(Err(why)),
    };
    let mut stream = reaches(path)?;
    let sent = stream.write_all(&request);
    let mut said = Vec::new();
    let read = (&stream).take(longest()).read_to_end(&mut said);
    let answer = said_whole(&said).map(|answer| answer.map_err(|why| advised(why, &stream)));
    answer.ok_or_else(|| match sent.and(read) {
        Err(error) => format!("bach-wm went away: {error}"),
        Ok(_) => "bach-wm went away before it answered".to_string(),
    })
}

pub(crate) fn advised(why: String, stream: &UnixStream) -> String {
    let runs = rustix::net::sockopt::socket_peercred(stream)
        .ok()
        .and_then(|peer| build(&peer.pid.as_raw_nonzero().to_string()));
    match (runs, build("self")) {
        (Some(runs), Some(own)) if runs != own => format!("{why}\n{ANOTHER_BUILD}"),
        _ => why,
    }
}

fn build(process: &str) -> Option<(u64, u64)> {
    let file = std::fs::metadata(format!("/proc/{process}/exe")).ok()?;
    Some((file.dev(), file.ino()))
}

pub fn said_whole(said: &[u8]) -> Option<Answer> {
    let (head, text) = std::str::from_utf8(said).ok()?.split_once('\n')?;
    let (how, length) = head.split_once(' ')?;
    if length.parse() != Ok(text.len()) {
        return None;
    }
    match how {
        DONE => Some(Ok(text.to_string())),
        REFUSED => Some(Err(text.to_string())),
        _ => None,
    }
}

pub fn ask_within(wait: Duration, path: PathBuf, words: Vec<String>) -> Answered<Answer> {
    within(wait, move || ask(&path, &words))
}

pub fn within<T: Send + 'static>(
    wait: Duration,
    work: impl FnOnce() -> Answered<T> + Send + 'static,
) -> Answered<T> {
    let (tells, told) = sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let _ = tells.send(work());
        })
        .map_err(|error| format!("cannot start a thread to ask bach-wm: {error}"))?;
    told.recv_timeout(wait)
        .unwrap_or_else(|_| Err(too_late(wait)))
}

pub fn too_late(wait: Duration) -> String {
    format!("bach-wm did not answer in {} seconds", wait.as_secs())
}

#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bach_model::{Arrangement, Connected, Key, Member, Point, Port, SCREENS, SETS, Serial, Size};

use crate::settings::{SUM_OF_NOTHING, locked, replace, slurp_own, sum};

const HEADING: &str = "bach layouts, format 1";
pub const NOT_KEPT_IN_TIME: &str = "the last write of where the screens sit did not finish within 2 seconds of the stop; the last change may not have been written down";
pub const KEPT_WITHIN: Duration = Duration::from_secs(2);
pub const RECORD_BYTES: usize = 1 << 20;
const CARD_BYTES: usize = 128;
const CHAIN: usize = 16;
const SERIAL_BYTES: usize = 64;

pub(crate) fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if text == "-" {
        return Some(Vec::new());
    }
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

fn storable(member: &Member) -> bool {
    let port = &member.monitor.port;
    let serial = match member
        .monitor
        .key
        .as_ref()
        .and_then(|key| key.serial.as_ref())
    {
        Some(Serial::Text(text)) => text.len(),
        _ => 0,
    };
    port.card.len() <= CARD_BYTES && port.chain.len() <= CHAIN && serial <= SERIAL_BYTES
}

fn key_text(key: Option<&Key>) -> String {
    let Some(key) = key else {
        return "-".to_string();
    };
    let serial = match &key.serial {
        None => "-".to_string(),
        Some(Serial::Number(number)) => format!("n{number}"),
        Some(Serial::Text(text)) => format!("t{}", hex(text.as_bytes())),
    };
    format!(
        "{}:{}:{}:{}:{serial}",
        hex(&key.maker),
        key.product,
        key.week,
        key.year
    )
}

fn key_from(text: &str) -> Option<Option<Key>> {
    if text == "-" {
        return Some(None);
    }
    let mut parts = text.split(':');
    let maker: [u8; 3] = unhex(parts.next()?)?.try_into().ok()?;
    let product = parts.next()?.parse().ok()?;
    let week = parts.next()?.parse().ok()?;
    let year = parts.next()?.parse().ok()?;
    let serial = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let serial = match serial.split_at_checked(1)? {
        ("-", "") => None,
        ("n", number) => Some(Serial::Number(number.parse().ok()?)),
        ("t", text) => {
            let bytes = unhex(text)?;
            if bytes.len() > SERIAL_BYTES {
                return None;
            }
            Some(Serial::Text(String::from_utf8(bytes).ok()?))
        }
        _ => return None,
    };
    Some(Some(Key {
        maker,
        product,
        serial,
        week,
        year,
    }))
}

fn chain_text(chain: &[u32]) -> String {
    if chain.is_empty() {
        return "-".to_string();
    }
    let hops: Vec<String> = chain.iter().map(u32::to_string).collect();
    hops.join(".")
}

fn chain_from(text: &str) -> Option<Vec<u32>> {
    if text == "-" {
        return Some(Vec::new());
    }
    let chain: Vec<u32> = text
        .split('.')
        .map(|hop| hop.parse().ok())
        .collect::<Option<_>>()?;
    (chain.len() <= CHAIN).then_some(chain)
}

fn member_line(member: &Member) -> String {
    let port = &member.monitor.port;
    format!(
        "screen {} {} {} {} {} {} {} {} {}\n",
        member.at.x,
        member.at.y,
        member.size.width,
        member.size.height,
        port.kind,
        port.number,
        chain_text(&port.chain),
        hex(port.card.as_bytes()),
        key_text(member.monitor.key.as_ref())
    )
}

fn member_from(line: &str) -> Option<Member> {
    let mut words = line.split(' ');
    if words.next()? != "screen" {
        return None;
    }
    let x = words.next()?.parse().ok()?;
    let y = words.next()?.parse().ok()?;
    let width = words.next()?.parse().ok()?;
    let height = words.next()?.parse().ok()?;
    let kind = words.next()?.parse().ok()?;
    let number = words.next()?.parse().ok()?;
    let chain = chain_from(words.next()?)?;
    let card = unhex(words.next()?)?;
    let key = key_from(words.next()?)?;
    if words.next().is_some() || card.len() > CARD_BYTES {
        return None;
    }
    Some(Member {
        monitor: Connected {
            key,
            port: Port {
                card: String::from_utf8(card).ok()?,
                kind,
                number,
                chain,
            },
        },
        at: Point { x, y },
        size: Size { width, height },
    })
}

pub fn encode(known: &[Arrangement]) -> Vec<u8> {
    let mut body = String::new();
    let fitting = known.iter().filter(|arrangement| {
        (1..=SCREENS).contains(&arrangement.members.len())
            && arrangement.members.iter().all(storable)
    });
    let skipped = fitting.clone().count().saturating_sub(SETS);
    for arrangement in fitting.skip(skipped) {
        let _ = writeln!(body, "set {}", arrangement.members.len());
        for member in &arrangement.members {
            body.push_str(&member_line(member));
        }
    }
    let length = format!("{}", body.len());
    let mut record = format!(
        "{HEADING}\n{length} {:016x}\n",
        checked(&length, body.as_bytes())
    )
    .into_bytes();
    record.extend_from_slice(body.as_bytes());
    record
}

fn checked(length: &str, body: &[u8]) -> u64 {
    sum(sum(SUM_OF_NOTHING, length.as_bytes()), body)
}

pub fn decode(record: &[u8]) -> Option<Vec<Arrangement>> {
    if record.len() > RECORD_BYTES {
        return None;
    }
    let mut parts = record.splitn(3, |byte| *byte == b'\n');
    let heading = parts.next()?;
    let numbers = std::str::from_utf8(parts.next()?).ok()?;
    let body = parts.next()?;
    if heading != HEADING.as_bytes() {
        return None;
    }
    let (length, expected) = numbers.split_once(' ')?;
    let expected = u64::from_str_radix(expected, 16).ok()?;
    if length.parse() != Ok(body.len()) || checked(length, body) != expected {
        return None;
    }
    let body = std::str::from_utf8(body).ok()?;
    let mut lines = body.split_terminator('\n');
    let mut known = Vec::new();
    while let Some(line) = lines.next() {
        let count: usize = line.strip_prefix("set ")?.parse().ok()?;
        if !(1..=SCREENS).contains(&count) || known.len() == SETS {
            return None;
        }
        let members: Vec<Member> = lines
            .by_ref()
            .take(count)
            .map(member_from)
            .collect::<Option<_>>()?;
        if members.len() != count {
            return None;
        }
        known.push(Arrangement { members });
    }
    (encode(&known) == record).then_some(known)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    Damaged(String),
    Unreadable(String),
}

pub fn read(path: &Path) -> Result<Vec<Arrangement>, Unusable> {
    let shown = path.display();
    match slurp_own(path, RECORD_BYTES) {
        Ok(None) => Ok(Vec::new()),
        Ok(Some(record)) => decode(&record).ok_or_else(|| {
            Unusable::Damaged(format!(
                "where the screens sat cannot be read from {shown} (it is damaged or of another format); starting without it"
            ))
        }),
        Err(error) => Err(Unusable::Unreadable(format!(
            "where the screens sat cannot be read from {shown} ({error}); starting without it, and leaving the file as it is in this run"
        ))),
    }
}

pub struct Keeper<R = Vec<u8>> {
    waiting: Arc<Mutex<Option<R>>>,
    stopping: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
    writer: JoinHandle<()>,
}

fn take<R>(waiting: &Mutex<Option<R>>) -> Option<R> {
    match waiting.lock() {
        Ok(mut slot) => slot.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    }
}

impl<R: Send + 'static> Keeper<R> {
    pub fn start_named(
        name: &'static str,
        complaint: &'static str,
        mut write: impl FnMut(&R) -> Result<(), String> + Send + 'static,
    ) -> Result<Keeper<R>, String> {
        let waiting: Arc<Mutex<Option<R>>> = Arc::new(Mutex::new(None));
        let stopping = Arc::new(AtomicBool::new(false));
        let (finished, done) = mpsc::sync_channel::<()>(1);
        let (slot, stop) = (Arc::clone(&waiting), Arc::clone(&stopping));
        let writer = thread::Builder::new()
            .name(name.to_string())
            .spawn(move || {
                loop {
                    let ending = stop.load(Ordering::Acquire);
                    match take(&slot) {
                        Some(record) => {
                            if let Err(error) = write(&record) {
                                crate::says::line(&format!("{complaint}: {error}"));
                            }
                        }
                        None if ending => break,
                        None => thread::park(),
                    }
                }
                let _ = finished.send(());
            })
            .map_err(|error| format!("cannot start the thread {name}: {error}"))?;
        Ok(Keeper {
            waiting,
            stopping,
            done,
            writer,
        })
    }

    pub fn put(&self, record: R) {
        match self.waiting.lock() {
            Ok(mut slot) => *slot = Some(record),
            Err(poisoned) => *poisoned.into_inner() = Some(record),
        }
        self.writer.thread().unpark();
    }

    pub fn finish(&self, patience: Duration) -> bool {
        self.stopping.store(true, Ordering::Release);
        self.writer.thread().unpark();
        self.done.recv_timeout(patience).is_ok()
    }
}

impl Keeper {
    pub fn start_with(
        mut write: impl FnMut(&[u8]) -> Result<(), String> + Send + 'static,
    ) -> Result<Keeper, String> {
        Keeper::start_named(
            "bach-layouts",
            "cannot keep where the screens sit",
            move |record: &Vec<u8>| write(record),
        )
    }

    pub fn start(path: PathBuf, new: PathBuf, lock: PathBuf) -> Result<Keeper, String> {
        Keeper::start_with(move |record| {
            let _held = locked(&lock).map_err(|error| error.to_string())?;
            replace(&path, &new, record).map_err(|error| error.to_string())
        })
    }

    pub fn keep(&self, known: &[Arrangement]) {
        self.put(encode(known));
    }
}

#[cfg(test)]
mod tests;

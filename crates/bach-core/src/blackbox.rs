use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread;
use std::time::Instant;

pub const HEADER: &str = "bach-blackbox 1";
pub const NAME: &str = "blackbox";
pub const OLD: &str = "blackbox.old";
pub const LOCK: &str = "blackbox.lock";
pub const QUEUE: usize = 1024;
pub const FILE_CAP: u64 = 4 * 1024 * 1024;
pub const TEXT_CAP: usize = 16 * 1024;
pub const CUT: &str = " [cut]";

struct Entry {
    unsent: u64,
    ms: u64,
    kind: &'static str,
    text: String,
    whole: Option<String>,
}

#[derive(Clone)]
pub struct Journal {
    line: SyncSender<Entry>,
    unsent: Arc<AtomicU64>,
    lost: Arc<AtomicU64>,
    started: Instant,
}

impl Journal {
    pub fn record(&self, kind: &'static str, text: &str) {
        self.send(kind, text, None);
    }

    pub fn record_or_whole(&self, kind: &'static str, text: &str, whole: &str) {
        self.send(kind, text, Some(clean(whole)));
    }

    fn send(&self, kind: &'static str, text: &str, whole: Option<String>) {
        let ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let entry = Entry {
            unsent: self.unsent.load(Ordering::Relaxed),
            ms,
            kind,
            text: clean(text),
            whole,
        };
        match self.line.try_send(entry) {
            Ok(()) => {}
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                self.unsent.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    pub fn dropped(&self) -> u64 {
        self.unsent
            .load(Ordering::Relaxed)
            .saturating_add(self.lost.load(Ordering::Relaxed))
    }
}

pub trait Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn rotate(&mut self) -> io::Result<()>;
    fn restart(&mut self) -> io::Result<()>;
    fn cut_back(&mut self, length: u64) -> io::Result<()>;
}

pub struct Files {
    folder: PathBuf,
    file: File,
    moved: bool,
    create: fn(&Path) -> io::Result<File>,
    _lock: File,
}

impl Files {
    pub fn open(folder: &Path) -> io::Result<Files> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(folder.join(LOCK))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    format!(
                        "another Bach already keeps its black box in {}",
                        folder.display()
                    ),
                ));
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let current = folder.join(NAME);
        if holds_a_record(&current) {
            fs::rename(&current, folder.join(OLD))?;
        }
        let file = fresh(&current)?;
        Ok(Files {
            folder: folder.to_path_buf(),
            file,
            moved: false,
            create: fresh,
            _lock: lock,
        })
    }
}

fn holds_a_record(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut start = Vec::new();
    if file
        .take(4 * TEXT_CAP as u64)
        .read_to_end(&mut start)
        .is_err()
    {
        return false;
    }
    let header = format!("{HEADER}\n");
    let Some(rest) = start.strip_prefix(header.as_bytes()) else {
        return false;
    };
    let mut lines: Vec<&[u8]> = rest.split(|byte| *byte == b'\n').collect();
    lines.pop();
    lines
        .into_iter()
        .filter_map(|line| std::str::from_utf8(line).ok())
        .any(|line| checked(line).is_some())
}

fn checked(line: &str) -> Option<&str> {
    let (body, sum) = line.rsplit_once(" #")?;
    let sum = u32::from_str_radix(sum, 16)
        .ok()
        .filter(|_| sum.len() == 8)?;
    (sum == crc32(body.as_bytes())).then_some(body)
}

fn fresh(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

impl Sink for Files {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)
    }

    fn rotate(&mut self) -> io::Result<()> {
        if !self.moved {
            fs::rename(self.folder.join(NAME), self.folder.join(OLD))?;
            self.moved = true;
        }
        self.file = (self.create)(&self.folder.join(NAME))?;
        self.moved = false;
        Ok(())
    }

    fn restart(&mut self) -> io::Result<()> {
        self.file = (self.create)(&self.folder.join(NAME))?;
        self.moved = false;
        Ok(())
    }

    fn cut_back(&mut self, length: u64) -> io::Result<()> {
        self.file.set_len(length)?;
        self.file.seek(SeekFrom::Start(length))?;
        Ok(())
    }
}

pub fn folder(state_home: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    let state = state_home.filter(|path| path.is_absolute()).or_else(|| {
        home.filter(|path| path.is_absolute())
            .map(|home| home.join(".local/state"))
    })?;
    Some(state.join("bach"))
}

pub fn start<S: Sink + Send + 'static>(
    sink: S,
    cap: u64,
    started: Instant,
) -> Result<Journal, String> {
    let (line, entries) = sync_channel(QUEUE);
    let lost = Arc::new(AtomicU64::new(0));
    let failed = Arc::clone(&lost);
    thread::Builder::new()
        .name("bach-blackbox".to_string())
        .spawn(move || write_all(sink, cap, entries, &failed))
        .map_err(|e| format!("cannot start the black box writer: {e}"))?;
    Ok(Journal {
        line,
        unsent: Arc::new(AtomicU64::new(0)),
        lost,
        started,
    })
}

fn write_all<S: Sink>(sink: S, cap: u64, entries: Receiver<Entry>, lost: &AtomicU64) {
    let mut writer = Writer {
        sink,
        cap,
        size: 0,
        headed: false,
        useful: false,
        torn: false,
        missed: false,
        expected: 1,
        arrived: 0,
        unsent: 0,
    };
    for entry in entries {
        if !writer.take(&entry) {
            lost.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct Writer<S: Sink> {
    sink: S,
    cap: u64,
    size: u64,
    headed: bool,
    useful: bool,
    torn: bool,
    missed: bool,
    expected: u64,
    arrived: u64,
    unsent: u64,
}

impl<S: Sink> Writer<S> {
    fn take(&mut self, entry: &Entry) -> bool {
        let written = self.write_down(entry);
        self.missed |= !written;
        written
    }

    fn write_down(&mut self, entry: &Entry) -> bool {
        self.arrived = self.arrived.saturating_add(1);
        self.unsent = self.unsent.max(entry.unsent);
        let seq = self.arrived.saturating_add(self.unsent);
        let gap = (seq > self.expected).then(|| {
            line(
                self.expected,
                entry.ms,
                "gap",
                &format!("{} entries were dropped", seq - self.expected),
            )
        });
        self.missed |= gap.is_some();
        let (mut record, mut whole) = self.worded(entry, seq);
        let length = gap.as_ref().map_or(0, String::len) as u64 + record.len() as u64;
        let full = self.headed && self.size.saturating_add(length) > self.cap;
        if self.torn || full {
            if !self.start_afresh() {
                return false;
            }
            (record, whole) = self.worded(entry, seq);
        }
        if !self.headed {
            if !self.put(format!("{HEADER}\n").as_bytes()) {
                return false;
            }
            self.headed = true;
        }
        if let Some(gap) = gap {
            if !self.put(gap.as_bytes()) {
                return false;
            }
            self.useful = true;
            self.expected = seq;
        }
        if !self.put(record.as_bytes()) {
            return false;
        }
        self.useful = true;
        self.missed &= !whole;
        self.expected = seq.saturating_add(1);
        true
    }

    fn worded(&self, entry: &Entry, seq: u64) -> (String, bool) {
        let whole = entry.whole.as_ref().filter(|_| self.missed);
        let text = whole.unwrap_or(&entry.text);
        (line(seq, entry.ms, entry.kind, text), whole.is_some())
    }

    fn start_afresh(&mut self) -> bool {
        let started = if self.useful {
            self.sink.rotate()
        } else {
            self.sink.restart()
        };
        if started.is_err() {
            return false;
        }
        self.size = 0;
        self.headed = false;
        self.useful = false;
        self.torn = false;
        self.missed = true;
        true
    }

    fn put(&mut self, bytes: &[u8]) -> bool {
        if self.sink.write(bytes).is_ok() {
            self.size = self.size.saturating_add(bytes.len() as u64);
            return true;
        }
        if self.sink.cut_back(self.size).is_err() {
            self.torn = true;
        }
        false
    }
}

pub fn line(seq: u64, ms: u64, kind: &str, text: &str) -> String {
    let body = format!("{seq} {ms} {kind} {text}");
    format!("{body} #{:08x}\n", crc32(body.as_bytes()))
}

fn clean(text: &str) -> String {
    let mut cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if cleaned.len() > TEXT_CAP {
        let mut end = TEXT_CAP - CUT.len();
        while !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        cleaned.truncate(end);
        cleaned.push_str(CUT);
    }
    cleaned
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    pub seq: u64,
    pub ms: u64,
    pub kind: String,
    pub text: String,
}

#[cfg(test)]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub records: Vec<Record>,
    pub damaged: usize,
    pub missing: u64,
}

#[cfg(test)]
pub fn read(text: &str) -> Result<Reading, String> {
    let mut lines = text.split_inclusive('\n');
    match lines.next() {
        Some(first) if first.trim_end_matches('\n') == HEADER => {}
        _ => return Err(format!("not a black box: the first line is not {HEADER:?}")),
    }
    let mut reading = Reading::default();
    for raw in lines {
        match parse(raw) {
            Some(record) => {
                if record.kind == "gap" {
                    reading.missing = reading.missing.saturating_add(
                        record
                            .text
                            .split(' ')
                            .next()
                            .and_then(|n| n.parse::<u64>().ok())
                            .unwrap_or(0),
                    );
                }
                reading.records.push(record);
            }
            None => reading.damaged += 1,
        }
    }
    Ok(reading)
}

#[cfg(test)]
fn parse(raw: &str) -> Option<Record> {
    let body = checked(raw.strip_suffix('\n')?)?;
    let mut parts = body.splitn(4, ' ');
    let seq = parts.next()?.parse().ok()?;
    let ms = parts.next()?.parse().ok()?;
    let kind = parts.next()?.to_string();
    let text = parts.next().unwrap_or("").to_string();
    Some(Record {
        seq,
        ms,
        kind,
        text,
    })
}

#[cfg(test)]
#[derive(Clone, Default)]
pub struct Memory {
    pub files: Arc<std::sync::Mutex<Vec<String>>>,
}

#[cfg(test)]
impl Memory {
    pub fn all(&self) -> Vec<String> {
        self.files
            .lock()
            .map(|files| files.clone())
            .unwrap_or_default()
    }

    pub fn settle(&self, records: usize) -> Reading {
        self.written(&format!("{records} records"), |reading| {
            reading.records.len() >= records
        })
    }

    pub fn counted(&self, kind: &str, count: usize) -> Reading {
        self.written(
            &format!("{count} records of the kind {kind:?}"),
            |reading| {
                reading
                    .records
                    .iter()
                    .filter(|record| record.kind == kind)
                    .count()
                    >= count
            },
        )
    }

    pub fn saying(&self, kind: &str, text: &str, count: usize) -> Reading {
        self.written(
            &format!("{count} records of the kind {kind:?} that say {text:?}"),
            |reading| {
                reading
                    .records
                    .iter()
                    .filter(|record| record.kind == kind && record.text == text)
                    .count()
                    >= count
            },
        )
    }

    pub fn until(&self, kind: &str) -> Reading {
        self.written(&format!("a record of the kind {kind:?}"), |reading| {
            reading.records.iter().any(|record| record.kind == kind)
        })
    }

    fn written(&self, what: &str, enough: impl Fn(&Reading) -> bool) -> Reading {
        for _ in 0..500 {
            let text = self.all().concat();
            if let Ok(reading) = read(&text)
                && enough(&reading)
            {
                return reading;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the writer did not write {what}");
    }
}

#[cfg(test)]
impl Sink for Memory {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut files = self.files.lock().unwrap();
        if files.is_empty() {
            files.push(String::new());
        }
        files
            .last_mut()
            .unwrap()
            .push_str(std::str::from_utf8(bytes).unwrap());
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.files.lock().unwrap().push(String::new());
        Ok(())
    }

    fn restart(&mut self) -> io::Result<()> {
        if let Some(last) = self.files.lock().unwrap().last_mut() {
            last.clear();
        }
        Ok(())
    }

    fn cut_back(&mut self, length: u64) -> io::Result<()> {
        if let Some(last) = self.files.lock().unwrap().last_mut() {
            last.truncate(length as usize);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    struct Stalled {
        inner: Memory,
        gate: Receiver<()>,
        entered: Sender<()>,
    }

    impl Sink for Stalled {
        fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
            let _ = self.entered.send(());
            let _ = self.gate.recv();
            self.inner.write(bytes)
        }

        fn rotate(&mut self) -> io::Result<()> {
            self.inner.rotate()
        }

        fn restart(&mut self) -> io::Result<()> {
            self.inner.restart()
        }

        fn cut_back(&mut self, length: u64) -> io::Result<()> {
            self.inner.cut_back(length)
        }
    }

    struct Failing {
        inner: Memory,
        failures: Arc<AtomicU64>,
        rotations: Arc<AtomicU64>,
    }

    impl Sink for Failing {
        fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
            if self.failures.load(Ordering::SeqCst) > 0 {
                self.failures.fetch_sub(1, Ordering::SeqCst);
                let half = bytes.get(..bytes.len() / 2).unwrap_or_default();
                self.inner.write(half)?;
                return Err(io::Error::other("disk full"));
            }
            self.inner.write(bytes)
        }

        fn rotate(&mut self) -> io::Result<()> {
            self.rotations.fetch_add(1, Ordering::SeqCst);
            self.inner.rotate()
        }

        fn restart(&mut self) -> io::Result<()> {
            self.inner.restart()
        }

        fn cut_back(&mut self, length: u64) -> io::Result<()> {
            self.inner.cut_back(length)
        }
    }

    #[test]
    fn writes_that_fail_are_counted_and_written_down_as_a_gap_once_the_disk_recovers() {
        let memory = Memory::default();
        let failures = Arc::new(AtomicU64::new(0));
        let rotations = Arc::new(AtomicU64::new(0));
        let sink = Failing {
            inner: memory.clone(),
            failures: Arc::clone(&failures),
            rotations: Arc::clone(&rotations),
        };
        let journal = start(sink, FILE_CAP, Instant::now()).unwrap();
        journal.record("event", "before");
        let _ = settle(&memory, 1);
        failures.store(5, Ordering::SeqCst);
        for n in 0..5 {
            journal.record("event", &format!("lost {n}"));
        }
        while failures.load(Ordering::SeqCst) > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        journal.record("event", "after");
        let reading = settle(&memory, 3);
        assert_eq!(reading.damaged, 0);
        assert_eq!(journal.dropped(), 5);
        assert_eq!(reading.missing, 5);
        assert_eq!(reading.records.last().unwrap().text, "after");
        assert_eq!(rotations.load(Ordering::SeqCst), 0);
    }

    #[derive(Default)]
    struct Scripted {
        inner: Memory,
        writes: std::collections::VecDeque<bool>,
        cut_backs: std::collections::VecDeque<bool>,
    }

    impl Sink for Scripted {
        fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
            if self.writes.pop_front().unwrap_or(true) {
                return self.inner.write(bytes);
            }
            self.inner.write(&bytes[..bytes.len() / 2])?;
            Err(io::Error::other("disk full"))
        }

        fn rotate(&mut self) -> io::Result<()> {
            self.inner.rotate()
        }

        fn restart(&mut self) -> io::Result<()> {
            self.inner.restart()
        }

        fn cut_back(&mut self, length: u64) -> io::Result<()> {
            if self.cut_backs.pop_front().unwrap_or(true) {
                return self.inner.cut_back(length);
            }
            Err(io::Error::other("read-only"))
        }
    }

    fn scripted(writes: &[bool], cut_backs: &[bool]) -> (Writer<Scripted>, Memory) {
        let memory = Memory::default();
        let sink = Scripted {
            inner: memory.clone(),
            writes: writes.iter().copied().collect(),
            cut_backs: cut_backs.iter().copied().collect(),
        };
        let writer = Writer {
            sink,
            cap: FILE_CAP,
            size: 0,
            headed: false,
            useful: false,
            torn: false,
            missed: false,
            expected: 1,
            arrived: 0,
            unsent: 0,
        };
        (writer, memory)
    }

    fn entry(ms: u64, text: &str) -> Entry {
        Entry {
            unsent: 0,
            ms,
            kind: "event",
            text: text.to_string(),
            whole: None,
        }
    }

    fn count(ms: u64) -> Entry {
        Entry {
            whole: Some(format!("whole {ms}")),
            ..entry(ms, &format!("count {ms}"))
        }
    }

    #[test]
    fn the_first_count_of_each_file_is_written_whole() {
        for turned_by_a_count in [false, true] {
            let (mut writer, memory) = scripted(&[], &[]);
            assert!(writer.take(&entry(1, "a look")));
            assert!(writer.take(&count(2)));
            writer.cap = writer.size;
            let after: Vec<Entry> = if turned_by_a_count {
                vec![count(3), count(4)]
            } else {
                vec![entry(3, "something else"), count(4), count(5)]
            };
            assert!(writer.take(&after[0]));
            writer.cap = FILE_CAP;
            for entry in &after[1..] {
                assert!(writer.take(entry));
            }
            let files = memory.all();
            let texts = |file: &str| -> Vec<String> {
                let records = read(file).unwrap().records;
                records.into_iter().map(|record| record.text).collect()
            };
            assert_eq!(files.len(), 2);
            assert_eq!(texts(&files[0]), ["a look", "count 2"]);
            let second = texts(&files[1]);
            if turned_by_a_count {
                assert_eq!(second, ["whole 3", "count 4"]);
            } else {
                assert_eq!(second, ["something else", "whole 4", "count 5"]);
            }
        }
    }

    #[test]
    fn a_count_is_written_whole_once_after_something_before_it_was_lost() {
        let (mut writer, memory) = scripted(&[true, true, true, false, false], &[]);
        assert!(writer.take(&entry(1, "a look")));
        assert!(writer.take(&count(2)));
        assert!(!writer.take(&entry(3, "a changed look")));
        assert!(!writer.take(&count(4)));
        assert!(writer.take(&entry(5, "something else")));
        assert!(writer.take(&count(6)));
        assert!(writer.take(&count(7)));
        let unsent = Entry {
            unsent: 1,
            ..count(8)
        };
        assert!(writer.take(&unsent));
        assert!(writer.take(&count(9)));
        let texts: Vec<String> = memory
            .settle(9)
            .records
            .into_iter()
            .map(|record| record.text)
            .collect();
        assert_eq!(
            texts,
            [
                "a look",
                "count 2",
                "2 entries were dropped",
                "something else",
                "whole 6",
                "count 7",
                "1 entries were dropped",
                "whole 8",
                "count 9",
            ]
        );
    }

    #[test]
    fn a_torn_write_that_cannot_be_taken_back_ends_its_file_and_no_gap_is_counted_twice() {
        let (mut writer, memory) = scripted(
            &[true, true, false, true, false, true, true, true],
            &[true, false],
        );
        assert!(writer.take(&entry(1, "kept")));
        assert!(!writer.take(&entry(2, "taken back")));
        assert!(!writer.take(&entry(3, "torn after its gap")));
        assert!(writer.take(&entry(4, "after")));
        let files = memory.all();
        assert_eq!(files.len(), 2, "{files:?}");
        let torn = read(&files[0]).unwrap();
        let fresh = read(&files[1]).unwrap();
        assert_eq!(torn.damaged, 1);
        assert_eq!(fresh.damaged, 0);
        assert_eq!(torn.missing + fresh.missing, 2);
        let texts: Vec<_> = torn
            .records
            .iter()
            .chain(&fresh.records)
            .map(|r| r.text.as_str())
            .collect();
        assert_eq!(
            texts,
            [
                "kept",
                "1 entries were dropped",
                "1 entries were dropped",
                "after"
            ]
        );
        assert_eq!(writer.size, files[1].len() as u64);
    }

    #[test]
    fn records_are_numbered_as_they_reach_the_writer_whatever_each_knew_of_dropped_ones() {
        let (mut writer, memory) = scripted(&[], &[]);
        let told = |unsent: u64, text: &str| Entry {
            unsent,
            ..entry(0, text)
        };
        assert!(writer.take(&told(0, "first")));
        assert!(writer.take(&told(2, "after two were dropped")));
        assert!(writer.take(&told(0, "from a thread that had not heard of them")));
        assert!(writer.take(&told(2, "the next")));
        assert!(writer.take(&told(3, "after one more was dropped")));
        let files = memory.all();
        assert_eq!(files.len(), 1, "{files:?}");
        let reading = read(&files[0]).unwrap();
        let written: Vec<(u64, &str)> = reading
            .records
            .iter()
            .map(|record| (record.seq, record.text.as_str()))
            .collect();
        assert_eq!(
            written,
            [
                (1, "first"),
                (2, "2 entries were dropped"),
                (4, "after two were dropped"),
                (5, "from a thread that had not heard of them"),
                (6, "the next"),
                (7, "1 entries were dropped"),
                (8, "after one more was dropped"),
            ]
        );
        assert_eq!(reading.missing, 3);
    }

    #[test]
    fn two_threads_that_record_at_once_leave_rising_numbers_and_no_gap() {
        const EACH: usize = 400;
        let memory = Memory::default();
        let journal = start(memory.clone(), FILE_CAP, Instant::now()).unwrap();
        let other = journal.clone();
        let second = thread::spawn(move || {
            for n in 0..EACH {
                other.record("stall", &format!("second {n}"));
            }
        });
        for n in 0..EACH {
            journal.record("event", &format!("first {n}"));
        }
        second.join().unwrap();
        assert_eq!(journal.dropped(), 0);
        let reading = settle(&memory, 2 * EACH);
        assert_eq!(reading.damaged, 0);
        assert_eq!(reading.missing, 0);
        let numbers: Vec<u64> = reading.records.iter().map(|record| record.seq).collect();
        assert_eq!(numbers, (1..=2 * EACH as u64).collect::<Vec<_>>());
        for who in ["first", "second"] {
            let own: Vec<&str> = reading
                .records
                .iter()
                .filter(|record| record.text.starts_with(who))
                .map(|record| record.text.as_str())
                .collect();
            let wanted: Vec<String> = (0..EACH).map(|n| format!("{who} {n}")).collect();
            assert_eq!(own, wanted);
        }
    }

    #[test]
    fn a_header_that_cannot_be_taken_back_is_begun_again_in_an_emptied_file() {
        let (mut writer, memory) = scripted(&[false, true, true], &[false]);
        assert!(!writer.take(&entry(1, "lost")));
        assert!(writer.take(&entry(2, "after")));
        let files = memory.all();
        assert_eq!(files.len(), 1, "{files:?}");
        let reading = read(&files[0]).unwrap();
        assert_eq!(reading.damaged, 0);
        assert_eq!(reading.missing, 1);
    }

    #[test]
    fn a_file_with_nothing_useful_in_it_never_replaces_the_last_useful_one() {
        let memory = Memory::default();
        let failures = Arc::new(AtomicU64::new(0));
        let rotations = Arc::new(AtomicU64::new(0));
        let sink = Failing {
            inner: memory.clone(),
            failures: Arc::clone(&failures),
            rotations: Arc::clone(&rotations),
        };
        failures.store(1, Ordering::SeqCst);
        let journal = start(sink, 120, Instant::now()).unwrap();
        for n in 0..6 {
            journal.record("event", &format!("number {n} with some words"));
        }
        journal.record("event", "last");
        for _ in 0..500 {
            if memory.all().concat().contains(" last #") {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let files = memory.all();
        for file in &files {
            let reading = read(file).unwrap();
            assert_eq!(reading.damaged, 0, "{file}");
            assert!(!reading.records.is_empty(), "{files:?}");
        }
    }

    fn settle(memory: &Memory, records: usize) -> Reading {
        memory.settle(records)
    }

    #[test]
    fn records_are_written_in_order_and_check_out() {
        let memory = Memory::default();
        let journal = start(memory.clone(), FILE_CAP, Instant::now()).unwrap();
        journal.record("event", "Hotplug");
        journal.record("remark", "two\nlines");
        let reading = settle(&memory, 2);
        assert_eq!(reading.damaged, 0);
        assert_eq!(reading.missing, 0);
        assert_eq!(reading.records[0].seq, 1);
        assert_eq!(reading.records[0].kind, "event");
        assert_eq!(reading.records[0].text, "Hotplug");
        assert_eq!(reading.records[1].text, "two lines");
    }

    #[test]
    fn a_torn_last_record_is_detected_and_skipped() {
        let mut text = format!("{HEADER}\n");
        text.push_str(&line(1, 5, "event", "Hotplug"));
        let second = line(2, 6, "event", "Paused");
        text.push_str(&second[..second.len() / 2]);
        let reading = read(&text).unwrap();
        assert_eq!(reading.records.len(), 1);
        assert_eq!(reading.damaged, 1);
    }

    #[test]
    fn a_changed_record_fails_its_check() {
        let mut text = format!("{HEADER}\n");
        text.push_str(&line(1, 5, "event", "Hotplug").replace("Hotplug", "Hotplus"));
        let reading = read(&text).unwrap();
        assert!(reading.records.is_empty());
        assert_eq!(reading.damaged, 1);
    }

    #[test]
    fn a_file_without_the_header_is_refused() {
        assert!(read(&line(1, 5, "event", "Hotplug")).is_err());
    }

    #[test]
    fn a_stalled_writer_never_makes_bach_wait_and_the_gap_is_written_down() {
        let memory = Memory::default();
        let (open, gate) = channel();
        let (entered, inside) = channel();
        let sink = Stalled {
            inner: memory.clone(),
            gate,
            entered,
        };
        let journal = start(sink, FILE_CAP, Instant::now()).unwrap();
        journal.record("event", "first");
        inside.recv().unwrap();
        let started = Instant::now();
        let sent = QUEUE + 500;
        for n in 0..sent {
            journal.record("event", &format!("number {n}"));
        }
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(journal.dropped() >= 499, "{}", journal.dropped());
        drop(open);
        let _ = settle(&memory, QUEUE - 1);
        journal.record("event", "after the stall");
        let dropped = journal.dropped();
        let reading = settle(&memory, sent - dropped as usize + 3);
        assert_eq!(reading.damaged, 0);
        assert_eq!(reading.missing, dropped);
        let last = reading.records.last().unwrap();
        assert_eq!(last.text, "after the stall");
        assert!(reading.records.iter().any(|record| record.kind == "gap"));
    }

    #[test]
    fn the_file_is_started_afresh_when_it_would_grow_past_its_cap() {
        let memory = Memory::default();
        let journal = start(memory.clone(), 400, Instant::now()).unwrap();
        for n in 0..20 {
            journal.record("event", &format!("number {n}"));
        }
        let _ = settle(&memory, 1);
        for _ in 0..500 {
            if memory
                .all()
                .last()
                .is_some_and(|file| file.contains("number 19"))
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let files = memory.all();
        assert!(files.len() > 1);
        for file in &files {
            assert!(file.len() <= 400, "{}", file.len());
            let reading = read(file).unwrap();
            assert_eq!(reading.damaged, 0);
        }
        assert!(files.last().unwrap().contains("number 19"));
    }

    #[test]
    fn the_folder_follows_the_state_directory_rules() {
        assert_eq!(
            folder(Some("/s".into()), Some("/h".into())),
            Some(PathBuf::from("/s/bach"))
        );
        assert_eq!(
            folder(Some("relative".into()), Some("/h".into())),
            Some(PathBuf::from("/h/.local/state/bach"))
        );
        assert_eq!(folder(None, None), None);
    }

    fn opened_once_free(base: &Path) -> Files {
        for _ in 0..500 {
            match Files::open(base) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                opened => return opened.unwrap(),
            }
        }
        panic!("the black box in {} never became free", base.display());
    }

    #[test]
    fn real_files_are_kept_to_their_owner_and_rotated() {
        let base = std::env::temp_dir().join(format!("bach-blackbox-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let last = format!("{HEADER}\n{}", line(1, 0, "event", "last run"));
        Files::open(&base).unwrap().write(last.as_bytes()).unwrap();
        let mut files = opened_once_free(&base);
        assert_eq!(fs::read_to_string(base.join(OLD)).unwrap(), last);
        files.write(b"one\n").unwrap();
        files.rotate().unwrap();
        files.write(b"two\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&base).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let current = base.join(NAME);
        assert_eq!(
            fs::metadata(&current).unwrap().permissions().mode() & 0o777,
            0o600
        );
        files.write(b"torn par").unwrap();
        files.cut_back(4).unwrap();
        files.write(b"three\n").unwrap();
        assert_eq!(fs::read_to_string(&current).unwrap(), "two\nthree\n");
        assert_eq!(fs::read_to_string(base.join(OLD)).unwrap(), "one\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_second_bach_never_touches_a_black_box_that_is_being_kept() {
        let base = std::env::temp_dir().join(format!("bach-blackbox-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mut first = Files::open(&base).unwrap();
        let kept = format!("{HEADER}\n{}", line(1, 0, "event", "kept"));
        first.write(kept.as_bytes()).unwrap();
        let refused = Files::open(&base).err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::WouldBlock);
        assert!(refused.to_string().contains("another Bach"));
        assert_eq!(fs::read_to_string(base.join(NAME)).unwrap(), kept);
        assert!(!base.join(OLD).exists());
        drop(first);
        drop(opened_once_free(&base));
        assert_eq!(fs::read_to_string(base.join(OLD)).unwrap(), kept);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_start_never_lets_an_empty_recording_replace_the_last_useful_one() {
        let base = std::env::temp_dir().join(format!("bach-blackbox-start-{}", std::process::id()));
        let useful = format!("{HEADER}\n{}", line(1, 0, "event", "useful"));
        for left in [
            String::new(),
            format!("{HEADER}\n"),
            format!("{HEADER}\n1 0 ev"),
            format!("{HEADER}\n1 0 event damaged #00000000\n2 0 ev"),
        ] {
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            fs::write(base.join(OLD), &useful).unwrap();
            fs::write(base.join(NAME), &left).unwrap();
            drop(Files::open(&base).unwrap());
            assert_eq!(
                fs::read_to_string(base.join(OLD)).unwrap(),
                useful,
                "{left:?}"
            );
            assert_eq!(fs::read_to_string(base.join(NAME)).unwrap(), "");
        }
        fs::write(
            base.join(NAME),
            format!("{HEADER}\n{}", line(1, 0, "event", "newer")),
        )
        .unwrap();
        drop(Files::open(&base).unwrap());
        assert!(
            fs::read_to_string(base.join(OLD))
                .unwrap()
                .contains(" newer #")
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_rotation_that_moved_the_file_but_could_not_start_a_new_one_finishes_later() {
        let base =
            std::env::temp_dir().join(format!("bach-blackbox-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mut files = Files::open(&base).unwrap();
        files.write(b"full\n").unwrap();
        files.create = |_| Err(io::Error::other("disk full"));
        assert!(files.rotate().is_err());
        assert!(!base.join(NAME).exists());
        assert_eq!(fs::read_to_string(base.join(OLD)).unwrap(), "full\n");
        assert!(files.rotate().is_err());
        files.create = fresh;
        files.rotate().unwrap();
        files.write(b"next\n").unwrap();
        assert_eq!(fs::read_to_string(base.join(OLD)).unwrap(), "full\n");
        assert_eq!(fs::read_to_string(base.join(NAME)).unwrap(), "next\n");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_text_too_long_is_cut_and_says_so() {
        let cut = clean(&"é".repeat(TEXT_CAP));
        assert!(cut.len() <= TEXT_CAP);
        assert!(cut.ends_with(CUT));
        assert_eq!(clean("short"), "short");
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}

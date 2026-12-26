use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const ROOM: usize = 256;
const STEP: Duration = Duration::from_millis(5);

static RUNNING: OnceLock<Says> = OnceLock::new();

pub fn start() {
    RUNNING.get_or_init(Says::start);
}

pub fn line(note: &str) {
    match RUNNING.get() {
        Some(says) => says.line(note),
        None => {
            let _ = print(To::Notes, note);
        }
    }
}

pub fn result(text: &str) {
    match RUNNING.get() {
        Some(says) => says.result(text),
        None => {
            let _ = print(To::Result, text);
        }
    }
}

pub fn at_last(note: &str, patience: Duration) {
    if let Some(says) = RUNNING.get() {
        says.line(note);
        says.finish(patience);
    }
}

pub fn finish(patience: Duration) -> bool {
    RUNNING.get().is_none_or(|says| says.finish(patience))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Notes,
    Result,
}

fn print(to: To, text: &str) -> io::Result<()> {
    match to {
        To::Notes => put(io::stderr().lock(), &format!("bach: {text}")),
        To::Result => put(io::stdout().lock(), text),
    }
}

fn put(mut to: impl Write, text: &str) -> io::Result<()> {
    writeln!(to, "{text}")
}

pub fn not_printed(lost: u64) -> String {
    format!("{lost} lines were not printed, because what Bach says was not read in time")
}

enum Word {
    Line(To, String),
    Flush(SyncSender<()>),
}

#[derive(Clone)]
pub struct Says {
    words: SyncSender<Word>,
    lost: Arc<AtomicU64>,
}

impl Says {
    pub fn start() -> Says {
        Says::with(ROOM, print)
    }

    pub fn with(
        room: usize,
        mut sink: impl FnMut(To, &str) -> io::Result<()> + Send + 'static,
    ) -> Says {
        let (words, queued) = mpsc::sync_channel::<Word>(room);
        let lost = Arc::new(AtomicU64::new(0));
        let missed = Arc::clone(&lost);
        let printer = std::thread::Builder::new()
            .name("bach-says".to_string())
            .spawn(move || {
                while let Ok(word) = queued.recv() {
                    let flushed = match word {
                        Word::Line(to, line) => {
                            let _ = sink(to, &line);
                            None
                        }
                        Word::Flush(done) => Some(done),
                    };
                    let missed = missed.swap(0, Ordering::AcqRel);
                    if missed > 0 {
                        let _ = sink(To::Notes, &not_printed(missed));
                    }
                    if let Some(done) = flushed {
                        let _ = done.try_send(());
                    }
                }
            });
        if let Err(error) = printer {
            let _ = print(
                To::Notes,
                &format!(
                    "cannot start the thread that prints what Bach says ({error}); nothing more is printed in this run"
                ),
            );
        }
        Says { words, lost }
    }

    pub fn line(&self, note: &str) {
        self.put(To::Notes, note);
    }

    pub fn result(&self, text: &str) {
        self.put(To::Result, text);
    }

    fn put(&self, to: To, text: &str) {
        let word = Word::Line(to, text.to_string());
        if self.words.try_send(word).is_err() {
            self.lost.fetch_add(1, Ordering::AcqRel);
        }
    }

    pub fn finish(&self, patience: Duration) -> bool {
        let until = Instant::now() + patience;
        let (done, flushed) = mpsc::sync_channel::<()>(1);
        let mut word = Word::Flush(done);
        loop {
            word = match self.words.try_send(word) {
                Ok(()) => break,
                Err(TrySendError::Full(word)) if Instant::now() < until => word,
                Err(_) => return false,
            };
            std::thread::sleep(STEP);
        }
        flushed
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .is_ok()
    }
}

#[cfg(test)]
mod tests;

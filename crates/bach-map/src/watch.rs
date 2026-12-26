use std::cell::RefCell;
use std::io::{ErrorKind, Read};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::process::{ChildStdout, Command};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bach_signs::Signs;
use bach_signs::icons::{Folders, Icons, Places};
use bach_signs::inside::{self, Names};
use bach_signs::run::Run;
use bach_signs::tmux::Beside;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

use crate::paint::GREEN_TO_VIOLET;
use crate::row::Hit;
use crate::told::{self, Shades, Told};

const PROGRAM: [&str; 1] = ["bach-wm"];
const WATCHES: [&str; 5] = ["msg", "watch", "windows", "workspaces", "monitors"];
const SETTINGS: [&str; 3] = ["msg", "--json", "settings"];
const LONGEST_LINE: usize = 16 << 20;
const PIECE: usize = 64 << 10;
const RESTS: Duration = Duration::from_secs(2);
const GOES: Duration = Duration::from_secs(5);
const SOON: Duration = Duration::from_millis(300);
const LOOKS: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub told: Option<Told>,
    pub focus: Option<Shades>,
}

fn started(program: &[&str], words: &[&str]) -> Option<(Run, ChildStdout)> {
    let (program, first) = program.split_first()?;
    Run::started(Command::new(program).args(first).args(words))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Ended,
    Late,
    Over,
}

struct Over(UnixStream);

impl Over {
    fn waits(&self, out: Option<BorrowedFd<'_>>, until: Option<Instant>) -> Heard {
        loop {
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                return Heard::Late;
            }
            let mut waits = vec![PollFd::new(&self.0, PollFlags::IN)];
            waits.extend(out.map(|out| PollFd::from_borrowed_fd(out, PollFlags::IN)));
            let left = left.and_then(|left| Timespec::try_from(left).ok());
            match poll(&mut waits, left.as_ref()) {
                Err(Errno::INTR) => {}
                Err(_) => return Heard::Over,
                Ok(0) => return Heard::Late,
                Ok(_) => {
                    let over = waits.first().is_none_or(|over| !over.revents().is_empty());
                    return if over { Heard::Over } else { Heard::Ended };
                }
            }
        }
    }

    fn reads(
        &self,
        (program, words): (&[&str], &[&str]),
        until: Option<Instant>,
        mut line: impl FnMut(Option<&str>) -> Option<Instant>,
    ) -> Heard {
        let Some((_run, mut out)) = started(program, words) else {
            return Heard::Ended;
        };
        let mut held = Vec::new();
        let mut piece = vec![0; PIECE];
        let mut next = None;
        loop {
            let first = until.into_iter().chain(next).min();
            match self.waits(Some(out.as_fd()), first) {
                Heard::Ended => {}
                Heard::Late if first != until => {
                    next = line(None);
                    continue;
                }
                Heard::Late | Heard::Over => return Heard::Over,
            }
            let read = match out.read(&mut piece) {
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Ok(read) if read > 0 => piece.get(..read).unwrap_or_default(),
                _ => return Heard::Ended,
            };
            if !takes(&mut held, read, &mut |heard| next = line(Some(heard))) {
                return Heard::Ended;
            }
        }
    }
}

fn takes(held: &mut Vec<u8>, read: &[u8], line: &mut impl FnMut(&str)) -> bool {
    for part in read.split_inclusive(|byte| *byte == b'\n') {
        if held.len() + part.len() > LONGEST_LINE {
            return false;
        }
        held.extend_from_slice(part);
        if part.ends_with(b"\n") {
            line(&String::from_utf8_lossy(held));
            held.clear();
        }
    }
    true
}

struct Worker {
    ours: Option<UnixStream>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn starts(work: impl FnOnce(&Over) + Send + 'static) -> Option<Worker> {
        let (ours, theirs) = UnixStream::pair().ok()?;
        let thread = thread::Builder::new()
            .name("bach-map".to_string())
            .spawn(move || work(&Over(theirs)))
            .ok()?;
        Some(Worker {
            ours: Some(ours),
            thread: Some(thread),
        })
    }

    fn works(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.ours = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Watch {
    program: &'static [&'static str],
    news: Arc<Mutex<News>>,
    goes: RefCell<Option<Worker>>,
    _follows: Worker,
}

impl Watch {
    pub fn starts(eyes: Option<Eyes>, tells: impl Fn() + Send + 'static) -> Option<Watch> {
        Watch::of(&PROGRAM, eyes, tells)
    }

    fn of(
        program: &'static [&'static str],
        eyes: Option<Eyes>,
        tells: impl Fn() + Send + 'static,
    ) -> Option<Watch> {
        let news = Arc::new(Mutex::new(News::default()));
        let told = Arc::clone(&news);
        let follows = Worker::starts(move |over| follow(program, over, &told, (eyes, tells)))?;
        Some(Watch {
            program,
            news,
            goes: RefCell::new(None),
            _follows: follows,
        })
    }

    pub fn news(&self) -> News {
        now(&self.news).clone()
    }

    pub fn goes_to(&self, hit: Hit) {
        let mut goes = self.goes.borrow_mut();
        if goes.as_ref().is_some_and(Worker::works) {
            return;
        }
        let program = self.program;
        *goes = Worker::starts(move |over| {
            let (action, number) = match hit {
                Hit::Window(id) => ("focus-window", id),
                Hit::Workspace(number) => ("workspace", number),
            };
            let number = number.to_string();
            let words = ["msg", action, &number];
            let until = Instant::now() + GOES;
            over.reads((program, &words), Some(until), |_| None);
        });
    }
}

fn now(news: &Mutex<News>) -> MutexGuard<'_, News> {
    news.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Eyes {
    signs: Signs,
    places: Places,
    icons: Icons,
    next: Option<Instant>,
    panes: Beside,
    asked: Option<Instant>,
}

impl Eyes {
    pub fn new(signs: Signs, places: Places) -> Eyes {
        Eyes {
            signs,
            places,
            icons: Icons::default(),
            next: None,
            panes: Beside::default(),
            asked: None,
        }
    }

    fn begins(&mut self) {
        let shipped = Arc::new(self.places.shipped());
        self.icons = Icons::of(Folders {
            own: Arc::default(),
            shipped,
        });
        self.next = None;
    }

    fn looks(&mut self) {
        if self.next.is_some_and(|next| Instant::now() < next) {
            return;
        }
        let own = self.places.own();
        if own != *self.icons.folders().own {
            self.icons = Icons::of(Folders {
                own: Arc::new(own),
                shipped: Arc::clone(&self.icons.folders().shipped),
            });
        }
        self.next = Some(Instant::now() + LOOKS);
    }

    fn sees(&mut self, told: &mut Told, new: bool) -> Option<Duration> {
        let mut any = false;
        let mut looked: Vec<(u32, Vec<Names>)> = Vec::new();
        for tenant in &mut told.tenants {
            let terminal = self.signs.is_a_terminal(&tenant.app);
            if let Some(process) = tenant.process.filter(|_| terminal) {
                any = true;
                let before = looked.iter().find(|(one, _)| *one == process);
                tenant.runs = before.map_or_else(
                    || inside::runs(process, &mut self.panes),
                    |(_, runs)| runs.clone(),
                );
                if before.is_none() {
                    looked.push((process, tenant.runs.clone()));
                }
            }
            tenant.sign = self.signs.of(tenant.known(), &self.icons);
        }
        if new || self.asked.is_none() {
            self.asked = self.panes.asks().then(Instant::now);
        } else {
            self.panes.rests();
            self.asked = self.asked.filter(|asked| asked.elapsed() < SOON);
        }
        let wait = match self.asked {
            Some(asked) => SOON.saturating_sub(asked.elapsed()),
            None if new => SOON,
            None => LOOKS,
        };
        any.then_some(wait)
    }
}

fn follow(
    program: &[&str],
    over: &Over,
    news: &Mutex<News>,
    (mut eyes, tells): (Option<Eyes>, impl Fn()),
) {
    loop {
        let colours = over.reads((program, &SETTINGS), None, |line| {
            now(news).focus = told::shades(line?);
            None
        });
        if colours == Heard::Over {
            return;
        }
        if let Some(eyes) = &mut eyes {
            eyes.begins();
        }
        let watched = over.reads((program, &WATCHES), None, |line| {
            let told = line.and_then(Told::read);
            let mut next = None;
            if let Some(eyes) = &mut eyes {
                eyes.looks();
                next = eyes.next;
            }
            let mut told = told.or_else(|| now(news).told.clone())?;
            let wait = eyes.as_mut();
            if let Some(wait) = wait.and_then(|eyes| eyes.sees(&mut told, line.is_some())) {
                next = next.min(Some(Instant::now() + wait));
            }
            let told = Some(told);
            if now(news).told != told {
                now(news).told = told;
                tells();
            }
            next
        });
        if watched == Heard::Over {
            return;
        }
        if now(news).told.take().is_some() {
            tells();
        }
        if over.waits(None, Some(Instant::now() + RESTS)) == Heard::Over {
            return;
        }
    }
}

pub fn focus(news: &News) -> Shades {
    news.focus.unwrap_or(GREEN_TO_VIOLET)
}

#[cfg(test)]
mod tests;

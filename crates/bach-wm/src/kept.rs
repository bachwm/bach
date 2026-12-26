use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bach_wm_model::{homes_joined, places_joined};
use rustix::fs::{Mode, OFlags, open};

use crate::say;

pub const HOMES: Kind = Kind {
    file: "bach-wm/homes",
    what: "which workspace belongs to which monitor",
    joined: homes_joined,
    turn_within: TURN_WITHIN,
};
pub const PLACES: Kind = Kind {
    file: "bach-wm/places",
    what: "where windows were left",
    joined: places_joined,
    turn_within: TURN_WITHIN,
};
const LEFT_BEHIND: Duration = Duration::from_secs(60 * 60);
const AGAIN: Duration = Duration::from_secs(60);
const TRIES_AGAIN: u32 = 10;
const TURN_WITHIN: Duration = Duration::from_secs(1);
const TURN_AGAIN: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug)]
pub struct Kind {
    file: &'static str,
    what: &'static str,
    joined: fn(&str, &str, &str) -> Option<String>,
    turn_within: Duration,
}

impl Kind {
    pub fn under(self, folder: &Path) -> PathBuf {
        folder.join(self.file)
    }
}

fn read(path: &Path) -> Result<String, String> {
    let bytes = bach_file::read(path)?.unwrap_or_default();
    String::from_utf8(bytes).map_err(|_| format!("{}: is not text", path.display()))
}

pub fn taken(kind: Kind, folder: &Path, takes: impl FnOnce(&str) -> bool) -> bool {
    let path = kind.under(folder);
    let foreign = || format!("{}: is not a file of this bach-wm", path.display());
    let taken = read(&path).and_then(|text| takes(&text).then_some(()).ok_or_else(foreign));
    if let Err(why) = &taken {
        say(&format!(
            "{why}; it is left as it is, and {} is not kept",
            kind.what
        ));
    }
    taken.is_ok()
}

fn joins(kind: Kind, path: &Path, before: &str, now: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let _turn = turn(
        &path.with_extension("lock"),
        kind.turn_within,
        File::try_lock,
    )?;
    let there = read(path).map_err(io::Error::other)?;
    let text = (kind.joined)(&there, before, now)
        .ok_or_else(|| io::Error::other("it is not a file of this bach-wm any more"))?;
    if text == there {
        return on_disk(path);
    }
    write(path, &text)
}

fn on_disk(path: &Path) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no folder"))?;
    File::open(folder)?.sync_all()
}

fn turn(
    path: &Path,
    within: Duration,
    locks: impl Fn(&File) -> Result<(), TryLockError>,
) -> io::Result<File> {
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let named = |error: io::Error| io::Error::other(format!("{}: {error}", path.display()));
    let lock = open(path, flags, Mode::RUSR | Mode::WUSR).map_err(|error| named(error.into()))?;
    let lock = File::from(lock);
    if !lock.metadata()?.is_file() {
        return Err(named(io::Error::other("is not a file")));
    }
    let until = Instant::now() + within;
    loop {
        match locks(&lock) {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(error)) if error.kind() == ErrorKind::Unsupported => {
                return Ok(lock);
            }
            Err(TryLockError::Error(error)) => return Err(named(error)),
            Err(TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(TURN_AGAIN);
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::other("another bach-wm is writing it"));
            }
        }
    }
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no folder"))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("the path has no name"))?;
    let start = format!("{name}.new-");
    clears(folder, &start);
    let new = folder.join(format!(
        "{start}{:016x}",
        RandomState::new().build_hasher().finish()
    ));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    let whole = fills(file, text).and_then(|()| fs::rename(&new, path));
    if whole.is_err() {
        let _ = fs::remove_file(&new);
    }
    whole?;
    on_disk(path)
}

fn fills(mut file: File, text: &str) -> io::Result<()> {
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn is_ours(name: &str, start: &str) -> bool {
    name.strip_prefix(start).is_some_and(|random| {
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        random.len() == 16 && random.bytes().all(hex)
    })
}

fn clears(folder: &Path, start: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_str().is_some_and(|name| is_ours(name, start)) {
            continue;
        }
        let file = entry.metadata().ok().filter(fs::Metadata::is_file);
        let age = file.and_then(|file| file.modified().ok()?.elapsed().ok());
        if age.is_some_and(|age| age > LEFT_BEHIND) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[derive(Default)]
struct Slot {
    waits: Option<String>,
    ends: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    told: Condvar,
}

impl Shared {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tells(&self, change: impl FnOnce(&mut Slot)) {
        change(&mut self.slot());
        self.told.notify_one();
    }

    fn next(&self, again: Option<Duration>) -> (Option<String>, bool) {
        let idle = |slot: &mut Slot| slot.waits.is_none() && !slot.ends;
        let slot = self.slot();
        let mut slot = match again {
            Some(again) => self
                .told
                .wait_timeout_while(slot, again, idle)
                .map_or_else(|poisoned| poisoned.into_inner().0, |(slot, _)| slot),
            None => self
                .told
                .wait_while(slot, idle)
                .unwrap_or_else(PoisonError::into_inner),
        };
        (slot.waits.take(), slot.ends)
    }
}

pub struct Keeper {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    kept: String,
}

impl Keeper {
    pub fn new(kind: Kind, folder: &Path, kept: String) -> Result<Keeper, String> {
        let path = kind.under(folder);
        let fails = format!("{}: {} cannot be kept", path.display(), kind.what);
        let mut before = kept.clone();
        Keeper::with(fails, kept, AGAIN, move |now| {
            joins(kind, &path, &before, now)?;
            before = now.to_string();
            Ok(())
        })
    }

    fn with(
        fails: String,
        kept: String,
        again: Duration,
        write: impl FnMut(&str) -> io::Result<()> + Send + 'static,
    ) -> Result<Keeper, String> {
        let shared = Arc::new(Shared::default());
        let theirs = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("bach-wm-keeps".to_string())
            .spawn(move || writes(&fails, &theirs, again, write))
            .map_err(|e| format!("cannot make a thread that writes a file: {e}"))?;
        Ok(Keeper {
            shared,
            thread: Some(thread),
            kept,
        })
    }

    pub fn keep(&mut self, text: String) {
        if text != self.kept {
            self.kept.clone_from(&text);
            self.shared.tells(|slot| slot.waits = Some(text));
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.shared.tells(|slot| slot.ends = true);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn writes(
    says: &str,
    shared: &Shared,
    again: Duration,
    mut write: impl FnMut(&str) -> io::Result<()>,
) {
    let mut unwritten: Option<String> = None;
    let mut fails = false;
    let mut tries = 0;
    loop {
        let timed = unwritten.is_some() && tries < TRIES_AGAIN;
        let (later, ends) = shared.next(timed.then_some(again));
        if later.is_some() {
            unwritten = later;
            tries = 0;
        } else {
            tries += 1;
        }
        if let Some(text) = &unwritten {
            match write(text) {
                Ok(()) => {
                    unwritten = None;
                    fails = false;
                }
                Err(error) if !fails => {
                    fails = true;
                    say(&format!("{says}: {error}"));
                }
                Err(_) => {}
            }
        }
        if ends {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::SystemTime;

    use rustix::fs::{CWD, mkfifoat};
    use rustix::io::Errno;

    use super::*;

    const LAST: Kind = Kind {
        file: "bach-wm/last",
        what: "the last text",
        joined: |_, _, now| Some(now.to_string()),
        turn_within: TURN_WITHIN,
    };
    const PATIENT: Kind = Kind {
        turn_within: Duration::from_secs(60),
        ..PLACES
    };

    fn state(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("bach-wm-kept-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn scratch(name: &str) -> PathBuf {
        HOMES.under(&state(name))
    }

    #[test]
    fn the_last_text_is_on_disk_once_the_keeper_is_gone_and_for_its_owner_alone() {
        let state = state("last");
        let path = LAST.under(&state);
        let mut keeper = Keeper::new(LAST, &state, String::new()).unwrap();
        for text in ["one", "two", "three"] {
            keeper.keep(text.to_string());
        }
        drop(keeper);
        assert_eq!(read(&path).as_deref(), Ok("three"));
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(beside(&path), ["last.lock"]);
    }

    fn beside(path: &Path) -> Vec<String> {
        let entries = fs::read_dir(path.parent().unwrap()).unwrap();
        entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| path.file_name().unwrap() != name.as_str())
            .collect()
    }

    #[test]
    fn a_new_file_of_another_writer_is_left_alone_unless_it_is_old() {
        let path = scratch("another");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, "one").unwrap();
        let theirs = path.with_file_name("homes.new-0123456789abcdef");
        let others = [
            "homes.new-backup",
            "homes.new-0123456789ABCDEF",
            "homes.new-0123456789abcdef0",
            "homes.old",
            "places.new-0123456789abcdef",
        ];
        let old = SystemTime::now() - LEFT_BEHIND * 2;
        let ages = |path: &Path| {
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(old).unwrap();
        };
        fs::write(&theirs, b"half").unwrap();
        for other in others {
            let other = path.with_file_name(other);
            fs::write(&other, b"kept").unwrap();
            ages(&other);
        }
        write(&path, "two").unwrap();
        assert_eq!(fs::read(&theirs).unwrap(), b"half");
        ages(&theirs);
        write(&path, "three").unwrap();
        assert!(!theirs.exists());
        assert_eq!(read(&path).as_deref(), Ok("three"));
        for other in others {
            assert_eq!(fs::read(path.with_file_name(other)).unwrap(), b"kept");
        }
    }

    #[test]
    fn two_writers_at_once_leave_a_whole_file() {
        let path = scratch("two");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let texts = ["a".repeat(5000), "b".repeat(7000)];
        std::thread::scope(|scope| {
            for text in &texts {
                scope.spawn(|| {
                    for _ in 0..40 {
                        write(&path, text).unwrap();
                        assert!(texts.contains(&read(&path).unwrap()));
                    }
                });
            }
        });
        assert_eq!(beside(&path), [""; 0]);
    }

    #[test]
    fn two_that_run_at_once_keep_what_the_other_one_changed() {
        let state = state("both");
        let header = "bach-wm places 1\n";
        let line = |app: &str, x: usize| format!("place {x} 2 30 40 main {app}\n");
        assert!(read(&PLACES.under(&state)).unwrap().is_empty());
        let mut keepers = ["a", "b"].map(|app| {
            let keeper = Keeper::new(PATIENT, &state, String::new());
            (app, keeper.unwrap())
        });
        std::thread::scope(|scope| {
            for (app, keeper) in &mut keepers {
                scope.spawn(move || {
                    let mut text = String::new();
                    for x in 0..50 {
                        text.push_str(&format!("{} {}", x + 1, line(&format!("{app}{x}"), x)));
                        keeper.keep(text.clone());
                        std::thread::sleep(Duration::from_millis(1));
                    }
                });
            }
        });
        drop(keepers);
        let text = read(&PLACES.under(&state)).unwrap();
        for app in ["a", "b"] {
            for x in 0..50 {
                assert!(text.contains(&line(&format!("{app}{x}"), x)), "{app}{x}");
            }
        }
        assert_eq!(text.lines().count(), 101);
        assert!(text.starts_with(header));
    }

    #[test]
    fn the_files_of_a_real_run_wait_a_second_for_their_turn() {
        for kind in [HOMES, PLACES] {
            assert_eq!(kind.turn_within, Duration::from_secs(1), "{}", kind.file);
        }
    }

    #[test]
    fn a_lock_that_another_one_holds_is_not_waited_for_without_end() {
        let state = state("held");
        let path = LAST.under(&state);
        assert!(joins(LAST, &path, "", "one").is_ok());
        let held = turn(&path.with_extension("lock"), TURN_WITHIN, File::try_lock).unwrap();
        let began = Instant::now();
        let why = joins(LAST, &path, "one", "two").unwrap_err().to_string();
        assert_eq!(why, "another bach-wm is writing it");
        assert!(began.elapsed() >= TURN_WITHIN);
        drop(held);
        assert!(joins(LAST, &path, "one", "two").is_ok());
        assert_eq!(read(&path).as_deref(), Ok("two"));
    }

    #[test]
    fn only_where_there_are_no_locks_is_a_file_written_without_one() {
        let state = state("locks");
        fs::create_dir_all(&state).unwrap();
        let lock = state.join("lock");
        let fails = |error: Errno| {
            turn(&lock, TURN_WITHIN, |_| {
                Err(TryLockError::Error(error.into()))
            })
            .map(drop)
        };
        assert!(fails(Errno::OPNOTSUPP).is_ok());
        for error in [Errno::NOLCK, Errno::IO] {
            assert!(fails(error).is_err());
        }
    }

    #[test]
    fn a_lock_that_is_no_file_holds_nobody_up() {
        let state = state("pipe");
        let path = LAST.under(&state);
        let lock = path.with_extension("lock");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        mkfifoat(CWD, &lock, Mode::RUSR | Mode::WUSR).unwrap();
        let reads = || open(&lock, OFlags::RDONLY | OFlags::NONBLOCK, Mode::empty()).unwrap();
        let (tells, told) = channel();
        let theirs = path.clone();
        let first = std::thread::spawn(move || tells.send(joins(LAST, &theirs, "", "one")));
        let came = told.recv_timeout(LONG);
        let _reader = reads();
        first.join().unwrap().unwrap();
        assert!(came.expect("the first write waits for a reader").is_err());
        assert!(joins(LAST, &path, "", "one").is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_file_that_a_newer_one_wrote_meanwhile_is_left_as_it_is() {
        let state = state("meanwhile");
        let path = PLACES.under(&state);
        let mut keeper = Keeper::new(PLACES, &state, String::new()).unwrap();
        let newer = "bach-wm places 2\n";
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, newer).unwrap();
        keeper.keep("1 place 1 2 3 4 main a\n".to_string());
        drop(keeper);
        assert_eq!(read(&path).as_deref(), Ok(newer));
    }

    const LONG: Duration = Duration::from_secs(5);

    type Answers = Sender<io::Result<()>>;

    fn full() -> io::Result<()> {
        Err(io::Error::other("full"))
    }

    fn slow(again: Duration) -> (Keeper, Receiver<String>, Answers) {
        let (tells, told) = channel();
        let (answers, answered) = channel();
        let keeper = Keeper::with(String::new(), String::new(), again, move |text| {
            tells.send(text.to_string()).unwrap();
            answered.recv_timeout(LONG).unwrap_or(Ok(()))
        });
        (keeper.unwrap(), told, answers)
    }

    #[test]
    fn a_slow_disk_gets_the_latest_text_and_not_the_ones_before_it() {
        let (mut keeper, told, answers) = slow(AGAIN);
        keeper.keep("0".to_string());
        assert_eq!(told.recv_timeout(LONG).unwrap(), "0");
        for change in 1..=9 {
            keeper.keep(change.to_string());
        }
        answers.send(Ok(())).unwrap();
        drop(answers);
        drop(keeper);
        assert_eq!(told.iter().collect::<Vec<_>>(), ["9"]);
    }

    #[test]
    fn a_text_that_could_not_be_written_is_tried_again_later() {
        let (mut keeper, told, answers) = slow(Duration::from_millis(10));
        keeper.keep("one".to_string());
        for _ in 0..3 {
            answers.send(full()).unwrap();
            assert_eq!(told.recv_timeout(LONG).unwrap(), "one");
        }
        answers.send(Ok(())).unwrap();
        assert_eq!(told.recv_timeout(LONG).unwrap(), "one");
        drop(answers);
        drop(keeper);
        assert_eq!(told.iter().count(), 0);
    }

    #[test]
    fn a_text_that_is_never_written_is_tried_so_often_and_then_at_a_change_and_at_the_end() {
        let (mut keeper, told, answers) = slow(Duration::from_millis(5));
        for text in ["one", "two"] {
            keeper.keep(text.to_string());
            for _ in 0..=TRIES_AGAIN {
                answers.send(full()).unwrap();
                assert_eq!(told.recv_timeout(LONG).unwrap(), text);
            }
            assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
        }
        drop(answers);
        drop(keeper);
        assert_eq!(told.iter().collect::<Vec<_>>(), ["two"]);
    }

    #[test]
    fn a_text_that_did_not_change_is_not_written() {
        let state = state("same");
        let path = HOMES.under(&state);
        let mut keeper = Keeper::new(HOMES, &state, "one".to_string()).unwrap();
        keeper.keep("one".to_string());
        drop(keeper);
        assert!(!path.exists());
        assert_eq!(read(&path).as_deref(), Ok(""));
    }

    #[test]
    fn a_folder_that_cannot_be_made_stops_nothing() {
        let state = state("blocked");
        let path = PLACES.under(&state);
        let above = path.parent().unwrap().to_path_buf();
        fs::create_dir_all(above.parent().unwrap()).unwrap();
        fs::write(&above, b"a file in the way").unwrap();
        let mut keeper = Keeper::new(PLACES, &state, String::new()).unwrap();
        keeper.keep("one".to_string());
        keeper.keep("two".to_string());
        drop(keeper);
        assert_eq!(fs::read(&above).unwrap(), b"a file in the way");
    }

    #[test]
    fn a_file_that_cannot_be_used_is_left_as_it_is() {
        let state = state("foreign");
        let path = PLACES.under(&state);
        let takes = |text: &str| text.is_empty() || text.starts_with("ours");
        assert!(taken(PLACES, &state, takes));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for (bytes, usable) in [
            (&b"ours"[..], true),
            (b"", true),
            (b"theirs", false),
            (b"ours \xff", false),
        ] {
            fs::write(&path, bytes).unwrap();
            assert_eq!(taken(PLACES, &state, takes), usable, "{bytes:?}");
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(!taken(PLACES, &state, takes));
    }
}

use std::fs::File;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::Builder;
use std::time::Duration;

use bach_config::Settings;
use bach_config::login::left_by_a_person;
use rustix::fs::{
    AtFlags, FileType, MemfdFlags, Mode, OFlags, SealFlags, fchmod, fcntl_add_seals,
    fcntl_get_seals, fstat, memfd_create, open, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use rustix::net::{SendFlags, send};

use super::lines::{Line, Lines, Said};
use crate::control::OnLogin;

pub const LOOKS: &str = "/var/lib/bach-looks";
pub(in crate::wayland) const PICTURE_BYTES: usize = (256 * 160 + 3) * 3;
const COLOURS_BYTES: usize = 3 * 3;
const WRONG_SIZE: &str = "it is not 256 by 160 dots of plain colour and three colours after them";
const WRONG_FILE: &str = "it is no plain file of at most 16 KiB";
const WRONG_WORDS: &str = "it does not say where monitors stand";
const MONITORS_BYTES_MOST: usize = 16 * 1024;
const FOR_ALL_TO_READ: u32 = 0o644;
const SETTLES_WITHIN: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Picture,
    Monitors,
}

#[derive(Clone, Debug)]
pub(super) struct Leaf {
    pub at: PathBuf,
    pub user: u32,
    pub kind: Kind,
}

impl Leaf {
    fn name(&self) -> String {
        match self.kind {
            Kind::Picture => self.user.to_string(),
            Kind::Monitors => format!("{}.monitors", self.user),
        }
    }
}

pub(super) enum Job {
    Shares(OwnedFd),
    SharesColours(OwnedFd),
    Writes(Vec<u8>),
    TakesBack(Option<String>),
}

impl Job {
    fn underway(&self) -> OnLogin {
        match self {
            Job::Shares(_) | Job::Writes(_) => {
                OnLogin::Lacks("Bach is still writing it".to_string())
            }
            Job::SharesColours(_) | Job::TakesBack(_) => {
                OnLogin::Stays("Bach is still removing it".to_string())
            }
        }
    }
}

pub(in crate::wayland) type Work = Box<dyn FnOnce() + Send>;
pub(in crate::wayland) type Begins = Box<dyn FnMut(Work) -> io::Result<()>>;

pub(in crate::wayland) fn on_a_thread() -> Begins {
    Box::new(|work| {
        let named = Builder::new().name("bach-looks".to_string());
        named.spawn(work).map(drop)
    })
}

#[derive(Default)]
struct Slot {
    next: Option<Job>,
    works: bool,
    over: bool,
    found: Option<OnLogin>,
}

#[derive(Default)]
struct Desk {
    slot: Mutex<Slot>,
    woken: Condvar,
}

impl Desk {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<Job> {
        let waits = |slot: &mut Slot| slot.next.is_none() && !slot.over;
        let slot = self.woken.wait_while(self.slot(), waits);
        let mut slot = slot.unwrap_or_else(PoisonError::into_inner);
        let next = slot.next.take();
        slot.works = next.is_some();
        next
    }

    fn has_a_newer_one(&self) -> bool {
        self.slot().next.is_some()
    }

    fn is_done(&self, found: Option<OnLogin>) {
        let mut slot = self.slot();
        slot.works = false;
        if slot.next.is_none() {
            slot.found = found;
        }
        self.woken.notify_all();
    }
}

impl Slot {
    fn is_busy(&self) -> bool {
        self.works || self.next.is_some()
    }
}

pub(super) struct Looks {
    leaf: Leaf,
    begins: Begins,
    desk: Arc<Desk>,
    line: Option<Line>,
    trouble: Option<String>,
}

impl Looks {
    pub(super) fn new(leaf: Leaf, begins: Begins) -> Looks {
        Looks {
            leaf,
            begins,
            desk: Arc::default(),
            line: None,
            trouble: None,
        }
    }

    fn has_begun(&mut self, lines: &Lines) -> Result<(), String> {
        if self.line.is_some() {
            return Ok(());
        }
        let (mut line, theirs) = Line::pair()?;
        line.runs();
        lines.listens(&line)?;
        let (desk, leaf) = (Arc::clone(&self.desk), self.leaf.clone());
        let works = move || {
            while let Some(job) = desk.next() {
                desk.is_done(does(job, &leaf, || desk.has_a_newer_one()));
                let _ = send(&theirs, b"done", SendFlags::NOSIGNAL | SendFlags::DONTWAIT);
            }
        };
        (self.begins)(Box::new(works)).map_err(|error| error.to_string())?;
        self.line = Some(line);
        Ok(())
    }

    pub(super) fn does(&mut self, job: Job, lines: &Lines) -> Result<(), String> {
        let begun = self.has_begun(lines);
        self.trouble = begun.as_ref().err().cloned();
        begun?;
        let mut slot = self.desk.slot();
        slot.found = Some(job.underway());
        slot.next = Some(job);
        self.desk.woken.notify_all();
        Ok(())
    }

    pub(super) fn hears(&mut self) {
        while let Some(Said::Text(_)) = self.line.as_mut().map(Line::hears) {}
    }

    pub(super) fn is_busy(&self) -> bool {
        self.desk.slot().is_busy()
    }

    pub(super) fn found(&self) -> Option<OnLogin> {
        match &self.trouble {
            Some(why) => Some(OnLogin::Stays(format!(
                "Bach could start no thread that looks after it: {why}"
            ))),
            None => self.desk.slot().found.clone(),
        }
    }

    pub(super) fn ends(self) -> Option<OnLogin> {
        let works = self.desk.slot();
        let settled = self
            .desk
            .woken
            .wait_timeout_while(works, SETTLES_WITHIN, |slot| slot.is_busy());
        drop(settled);
        self.found()
    }
}

impl Drop for Looks {
    fn drop(&mut self) {
        self.desk.slot().over = true;
        self.desk.woken.notify_all();
    }
}

fn does(job: Job, leaf: &Leaf, has_a_newer_one: impl Fn() -> bool) -> Option<OnLogin> {
    let bytes = match job {
        Job::Shares(file) => given(&file).map_err(Some),
        Job::SharesColours(file) => takes_back(leaf)
            .map_err(|error| error.to_string())
            .and_then(|()| given(&file).map(without_its_dots))
            .map_err(Some),
        Job::Writes(bytes) => Ok(bytes),
        Job::TakesBack(why) => Err(why),
    };
    let shared = bytes.and_then(|bytes| {
        shares(leaf, &bytes, has_a_newer_one).map_err(|error| {
            let at = leaf.at.display();
            Some(match error.kind() {
                ErrorKind::NotFound => {
                    format!("there is no {at}, which `sudo bachctl login setup gui` makes")
                }
                _ => format!("it cannot be written into {at}: {error}"),
            })
        })
    });
    let why = match shared {
        Ok(true) => return Some(OnLogin::Shown),
        Ok(false) => return None,
        Err(why) => why,
    };
    match takes_back(leaf) {
        Ok(()) => why.map(OnLogin::Lacks),
        Err(error) => Some(OnLogin::Stays(format!(
            "{} cannot be removed: {error}",
            leaf.at.join(leaf.name()).display()
        ))),
    }
}

fn given(file: &OwnedFd) -> Result<Vec<u8>, String> {
    let stays = SealFlags::SHRINK | SealFlags::WRITE;
    if !fcntl_get_seals(file).is_ok_and(|seals| seals.contains(stays)) {
        return Err("it did not come in a sealed memory file".to_string());
    }
    whole(file).map_err(|error| error.to_string())
}

fn without_its_dots(mut picture: Vec<u8>) -> Vec<u8> {
    if let Some((dots, _)) = picture.split_last_chunk_mut::<COLOURS_BYTES>() {
        dots.fill(0);
    }
    picture
}

fn whole(file: &OwnedFd) -> io::Result<Vec<u8>> {
    let about = fstat(file)?;
    let is_a_file = FileType::from_raw_mode(about.st_mode).is_file();
    if !is_a_file || usize::try_from(about.st_size) != Ok(PICTURE_BYTES) {
        return Err(io::Error::other(WRONG_SIZE));
    }
    let mut bytes = vec![0; PICTURE_BYTES];
    File::from(file.try_clone()?).read_exact_at(&mut bytes, 0)?;
    Ok(bytes)
}

fn folder(at: &Path) -> io::Result<OwnedFd> {
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    Ok(open(at, flags, Mode::empty())?)
}

fn shares(leaf: &Leaf, bytes: &[u8], has_a_newer_one: impl Fn() -> bool) -> io::Result<bool> {
    let folder = folder(&leaf.at)?;
    let new = format!(
        "{}.{:016x}",
        leaf.user,
        RandomState::new().build_hasher().finish()
    );
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
    let mode = Mode::RUSR | Mode::WUSR;
    let mut file = File::from(openat(&folder, &new, flags, mode)?);
    let mut writes = || {
        file.write_all(bytes)?;
        fchmod(&file, Mode::from_raw_mode(FOR_ALL_TO_READ))?;
        if has_a_newer_one() {
            return Ok(false);
        }
        renameat(&folder, &new, &folder, leaf.name())?;
        Ok(true)
    };
    let written = writes();
    if !matches!(written, Ok(true)) {
        let _ = unlinkat(&folder, &new, AtFlags::empty());
    }
    written
}

fn takes_back(leaf: &Leaf) -> io::Result<()> {
    let folder = match folder(&leaf.at) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        folder => folder?,
    };
    let name = leaf.name();
    match statat(&folder, &name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(about) if about.st_uid == leaf.user => Ok(unlinkat(&folder, &name, AtFlags::empty())?),
        Ok(_) | Err(Errno::NOENT) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(super) struct Found {
    pub picture: Result<Option<OwnedFd>, String>,
    pub monitors: Result<Option<Settings>, String>,
}

pub(super) struct Reading {
    line: Line,
    read: Receiver<Found>,
}

impl Reading {
    pub(super) fn begins(lines: &Lines, at: PathBuf, user: u32) -> Result<Reading, String> {
        let (mut line, theirs) = Line::pair()?;
        line.runs();
        lines.listens(&line)?;
        let (tell, read) = sync_channel(1);
        let reads = move || {
            let _ = tell.send(Found {
                picture: kept(&at, user).map_err(|error| error.to_string()),
                monitors: monitors(at, user).map_err(|error| error.to_string()),
            });
            drop(theirs);
        };
        let begun = Builder::new().name("bach-looks".to_string()).spawn(reads);
        begun.map_err(|error| error.to_string())?;
        Ok(Reading { line, read })
    }

    pub(super) fn is_over(&mut self) -> Option<Found> {
        if self.line.hears() == Said::Nothing {
            return None;
        }
        let read = self.read.try_recv();
        let gone = || "its thread went away".to_string();
        Some(read.unwrap_or_else(|_| Found {
            picture: Err(gone()),
            monitors: Err(gone()),
        }))
    }
}

fn left(leaf: &Leaf) -> io::Result<Option<OwnedFd>> {
    let flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    let opened = folder(&leaf.at).and_then(|folder| {
        let file = openat(&folder, leaf.name(), flags, Mode::empty());
        Ok(file?)
    });
    let file = match opened {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    if fstat(&file)?.st_uid != leaf.user {
        return Err(io::Error::other("it belongs to somebody else"));
    }
    Ok(Some(file))
}

fn kept(at: &Path, user: u32) -> io::Result<Option<OwnedFd>> {
    let (at, kind) = (at.to_path_buf(), Kind::Picture);
    let Some(file) = left(&Leaf { at, user, kind })? else {
        return Ok(None);
    };
    sealed(&whole(&file)?).map(Some)
}

fn monitors(at: PathBuf, user: u32) -> io::Result<Option<Settings>> {
    let kind = Kind::Monitors;
    let Some(file) = left(&Leaf { at, user, kind })? else {
        return Ok(None);
    };
    let about = fstat(&file)?;
    let is_a_file = FileType::from_raw_mode(about.st_mode).is_file();
    let bytes = usize::try_from(about.st_size).unwrap_or(usize::MAX);
    if !is_a_file || bytes > MONITORS_BYTES_MOST {
        return Err(io::Error::other(WRONG_FILE));
    }
    let mut text = vec![0; bytes];
    File::from(file).read_exact_at(&mut text, 0)?;
    let found = left_by_a_person(&text);
    found.map(Some).ok_or_else(|| io::Error::other(WRONG_WORDS))
}

pub(in crate::wayland) fn sealed(bytes: &[u8]) -> io::Result<OwnedFd> {
    let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
    let file = memfd_create("bach-picture", flags)?;
    File::from(file.as_fd().try_clone_to_owned()?).write_all(bytes)?;
    let stays = SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE | SealFlags::SEAL;
    fcntl_add_seals(&file, stays)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    use rustix::event::{PollFd, PollFlags, poll};
    use rustix::fs::mkfifoat;
    use rustix::pipe::pipe;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("bach-looks-{}-{next}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            let mut names: Vec<_> = entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        fn own(&self) -> PathBuf {
            self.0.join(me().to_string())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn me() -> u32 {
        rustix::process::geteuid().as_raw()
    }

    fn leaf(at: &Path, user: u32) -> Leaf {
        let (at, kind) = (at.to_path_buf(), Kind::Picture);
        Leaf { at, user, kind }
    }

    fn acts(job: Job, at: &Path, user: u32) -> Option<OnLogin> {
        does(job, &leaf(at, user), || false)
    }

    fn picture(dot: u8) -> Vec<u8> {
        vec![dot; PICTURE_BYTES]
    }

    fn lacks(found: Option<OnLogin>) -> String {
        match found {
            Some(OnLogin::Lacks(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    fn unsealed(bytes: &[u8]) -> OwnedFd {
        let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
        let file = memfd_create("a-picture", flags).unwrap();
        File::from(file.try_clone().unwrap())
            .write_all(bytes)
            .unwrap();
        file
    }

    #[test]
    fn a_picture_that_is_shared_is_what_the_login_reads_until_it_is_taken_back() {
        let folder = Folder::new();
        for dot in [7, 9] {
            let job = Job::Shares(sealed(&picture(dot)).unwrap());
            assert_eq!(acts(job, &folder.0, me()), Some(OnLogin::Shown));
            assert_eq!(folder.names(), [me().to_string()]);
            let about = fs::metadata(folder.own()).unwrap();
            assert_eq!(about.mode() & 0o7777, FOR_ALL_TO_READ);
            let read = kept(&folder.0, me()).unwrap().unwrap();
            assert_eq!(given(&read).unwrap(), picture(dot));
        }
        assert_eq!(acts(Job::TakesBack(None), &folder.0, me()), None);
        assert!(folder.names().is_empty());
        assert!(kept(&folder.0, me()).unwrap().is_none());
        assert_eq!(acts(Job::TakesBack(None), &folder.0, me()), None);
        let why = acts(
            Job::TakesBack(Some("it gave none".to_string())),
            &folder.0,
            me(),
        );
        assert_eq!(lacks(why), "it gave none");
    }

    #[test]
    fn a_wallpaper_from_before_goes_before_the_colours_alone_are_written() {
        let folder = Folder::new();
        let colours = || Job::SharesColours(sealed(&picture(7)).unwrap());
        fs::write(folder.own(), picture(1)).unwrap();
        assert_eq!(does(colours(), &leaf(&folder.0, me()), || true), None);
        assert!(folder.names().is_empty());
        assert_eq!(acts(colours(), &folder.0, me()), Some(OnLogin::Shown));
        let only_colours = [vec![0; PICTURE_BYTES - 9], vec![7; 9]].concat();
        assert_eq!(fs::read(folder.own()).unwrap(), only_colours);
        fs::remove_file(folder.own()).unwrap();
        fs::create_dir(folder.own()).unwrap();
        let found = acts(colours(), &folder.0, me());
        assert!(matches!(found, Some(OnLogin::Stays(_))), "{found:?}");
    }

    #[test]
    fn only_a_sealed_memory_file_of_the_right_size_is_taken_and_what_was_there_goes() {
        let folder = Folder::new();
        let short = sealed(&picture(1)[1..]).unwrap();
        let long = sealed(&[picture(1), vec![1]].concat()).unwrap();
        let half = unsealed(&picture(1));
        fcntl_add_seals(&half, SealFlags::SHRINK).unwrap();
        fs::write(folder.0.join("a-file"), picture(1)).unwrap();
        let file = File::open(folder.0.join("a-file")).unwrap();
        fs::remove_file(folder.0.join("a-file")).unwrap();
        let (reads, _writes) = pipe().unwrap();
        for (name, wrong, why) in [
            ("short", short, WRONG_SIZE),
            ("long", long, WRONG_SIZE),
            ("open", unsealed(&picture(1)), "sealed memory file"),
            ("half sealed", half, "sealed memory file"),
            ("a file", file.into(), "sealed memory file"),
            ("a pipe", reads, "sealed memory file"),
        ] {
            let right = Job::Shares(sealed(&picture(3)).unwrap());
            assert_eq!(acts(right, &folder.0, me()), Some(OnLogin::Shown));
            let said = lacks(acts(Job::Shares(wrong), &folder.0, me()));
            assert!(said.contains(why), "{name}: {said}");
            assert!(folder.names().is_empty(), "{name}");
        }
    }

    #[test]
    fn a_folder_that_is_missing_or_not_the_real_one_gets_nothing() {
        let folder = Folder::new();
        let missing = folder.0.join("looks");
        let shares = || Job::Shares(sealed(&picture(3)).unwrap());
        let why = lacks(acts(shares(), &missing, me()));
        assert!(why.contains("bachctl login setup gui"), "{why}");
        assert!(kept(&missing, me()).unwrap().is_none());
        fs::create_dir(folder.0.join("real")).unwrap();
        symlink(folder.0.join("real"), &missing).unwrap();
        assert!(matches!(
            acts(shares(), &missing, me()),
            Some(OnLogin::Stays(_))
        ));
        assert!(kept(&missing, me()).is_err());
        assert_eq!(fs::read_dir(folder.0.join("real")).unwrap().count(), 0);
    }

    #[test]
    fn a_picture_that_cannot_take_its_name_leaves_nothing_behind() {
        let folder = Folder::new();
        fs::create_dir(folder.own()).unwrap();
        let shares = Job::Shares(sealed(&picture(3)).unwrap());
        let Some(OnLogin::Stays(why)) = acts(shares, &folder.0, me()) else {
            panic!("a folder was removed");
        };
        assert!(why.contains("cannot be removed"), "{why}");
        assert_eq!(folder.names(), [me().to_string()]);
    }

    #[test]
    fn the_login_reads_only_a_plain_file_of_that_person() {
        let folder = Folder::new();
        let own = folder.own();
        let refuses = |what: &str| {
            assert!(kept(&folder.0, me()).is_err(), "{what}");
        };
        fs::write(folder.0.join("elsewhere"), picture(5)).unwrap();
        symlink("elsewhere", &own).unwrap();
        refuses("a link");
        fs::remove_file(&own).unwrap();
        mkfifoat(rustix::fs::CWD, &own, Mode::from_raw_mode(0o644)).unwrap();
        refuses("a pipe that nobody writes to");
        fs::remove_file(&own).unwrap();
        fs::create_dir(&own).unwrap();
        refuses("a folder");
        fs::remove_dir(&own).unwrap();
        for size in [0, PICTURE_BYTES - 1, PICTURE_BYTES + 1] {
            fs::write(&own, vec![1; size]).unwrap();
            refuses("another size");
        }
        fs::write(&own, picture(5)).unwrap();
        assert!(kept(&folder.0, me()).unwrap().is_some());
        let somebody = me() + 1;
        fs::write(folder.0.join(somebody.to_string()), picture(5)).unwrap();
        let error = kept(&folder.0, somebody).unwrap_err();
        assert_eq!(error.to_string(), "it belongs to somebody else");
        takes_back(&leaf(&folder.0, somebody)).unwrap();
        assert!(folder.0.join(somebody.to_string()).exists());
    }

    #[test]
    fn what_was_read_stays_as_it_was_whatever_happens_to_the_file() {
        let folder = Folder::new();
        fs::write(folder.own(), picture(5)).unwrap();
        fs::set_permissions(folder.own(), PermissionsExt::from_mode(0o600)).unwrap();
        let read = kept(&folder.0, me()).unwrap().unwrap();
        fs::write(folder.own(), b"short").unwrap();
        assert_eq!(given(&read).unwrap(), picture(5));
        let mut writes = File::from(read);
        assert!(writes.write_all(b"other").is_err());
        assert!(writes.set_len(0).is_err());
    }

    fn until<T>(mut found: impl FnMut() -> Option<T>) -> T {
        let begun = Instant::now();
        loop {
            if let Some(found) = found() {
                return found;
            }
            assert!(begun.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn begun(folder: &Folder, begins: Begins) -> (Looks, Lines) {
        let looks = Looks::new(leaf(&folder.0, me()), begins);
        (looks, Lines::default())
    }

    fn is_told(lines: &Lines) {
        let mut waits = [PollFd::from_borrowed_fd(
            lines.waits().unwrap(),
            PollFlags::IN,
        )];
        let patience = rustix::event::Timespec {
            tv_sec: 20,
            tv_nsec: 0,
        };
        assert_eq!(poll(&mut waits, Some(&patience)), Ok(1));
    }

    #[test]
    fn the_newest_picture_is_the_one_that_stays_and_the_thread_ends_with_bach() {
        let folder = Folder::new();
        let (mut looks, lines) = begun(&folder, on_a_thread());
        assert_eq!((looks.found(), looks.is_busy()), (None, false));
        for dot in 1..50 {
            let job = Job::Shares(sealed(&picture(dot)).unwrap());
            looks.does(job, &lines).unwrap();
        }
        until(|| (!looks.is_busy()).then_some(()));
        assert_eq!(looks.found(), Some(OnLogin::Shown));
        assert_eq!(fs::read(folder.own()).unwrap(), picture(49));
        is_told(&lines);
        looks.does(Job::TakesBack(None), &lines).unwrap();
        let desk = Arc::clone(&looks.desk);
        assert_eq!(looks.ends(), None);
        assert!(folder.names().is_empty());
        until(|| (Arc::strong_count(&desk) == 1).then_some(()));
    }

    #[test]
    fn a_picture_whose_end_is_wanted_while_it_is_written_never_gets_its_name() {
        let folder = Folder::new();
        let given = || Job::Shares(sealed(&picture(4)).unwrap());
        assert_eq!(does(given(), &leaf(&folder.0, me()), || true), None);
        assert!(folder.names().is_empty());
        acts(given(), &folder.0, me());
        let newer = Job::Shares(sealed(&picture(5)).unwrap());
        assert_eq!(does(newer, &leaf(&folder.0, me()), || true), None);
        assert_eq!(folder.names(), [me().to_string()]);
        assert_eq!(fs::read(folder.own()).unwrap(), picture(4));
    }

    #[test]
    fn while_a_picture_waits_nothing_is_said_of_the_one_before() {
        let folder = Folder::new();
        let (give, held) = channel::<Work>();
        let holds = move |work| give.send(work).map_err(|_| io::Error::other("gone"));
        let (mut looks, lines) = begun(&folder, Box::new(holds));
        looks
            .does(Job::Shares(sealed(&picture(4)).unwrap()), &lines)
            .unwrap();
        assert!(looks.is_busy());
        assert_eq!(lacks(looks.found()), "Bach is still writing it");
        looks.does(Job::TakesBack(None), &lines).unwrap();
        let removing = OnLogin::Stays("Bach is still removing it".to_string());
        assert_eq!(looks.found(), Some(removing.clone()));
        fs::write(folder.own(), picture(3)).unwrap();
        let work = held.recv().unwrap();
        assert!(held.try_recv().is_err());
        assert_eq!(looks.ends(), Some(removing));
        work();
        assert!(folder.names().is_empty());
    }

    #[test]
    fn a_thread_that_cannot_start_is_told_and_tried_again() {
        let folder = Folder::new();
        fs::write(folder.own(), picture(3)).unwrap();
        let mut fails = true;
        let begins = move |work: Work| match std::mem::take(&mut fails) {
            true => Err(io::Error::other("no room")),
            false => {
                work_on_a_thread(work);
                Ok(())
            }
        };
        let (mut looks, lines) = begun(&folder, Box::new(begins));
        assert!(looks.does(Job::TakesBack(None), &lines).is_err());
        let Some(OnLogin::Stays(why)) = looks.found() else {
            panic!("nobody says that it stays");
        };
        assert!(
            why.contains("no thread") && why.contains("no room"),
            "{why}"
        );
        looks.does(Job::TakesBack(None), &lines).unwrap();
        assert_eq!(looks.ends(), None);
        assert!(folder.names().is_empty());
    }

    fn work_on_a_thread(work: Work) {
        std::thread::spawn(work);
    }

    #[test]
    fn the_login_is_woken_once_the_picture_is_read() {
        let folder = Folder::new();
        for there in [false, true] {
            if there {
                fs::write(folder.own(), picture(5)).unwrap();
            }
            let lines = Lines::default();
            let mut reading = Reading::begins(&lines, folder.0.clone(), me()).unwrap();
            let waits = lines.waits().unwrap();
            let mut waits = [PollFd::from_borrowed_fd(waits, PollFlags::IN)];
            let patience = rustix::event::Timespec {
                tv_sec: 20,
                tv_nsec: 0,
            };
            assert_eq!(poll(&mut waits, Some(&patience)), Ok(1));
            let read = until(|| reading.is_over());
            assert_eq!(read.picture.unwrap().is_some(), there);
        }
    }
}

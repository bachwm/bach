use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use bach_config::{
    Locking, MAX_BYTES, MAX_ERRORS, Manager, Name, Output, Settings, Switch, Turned,
};
use bach_file::{Read as Seen, folder};
use bach_model::{Arrangement, Grace, Point, Scale, Turn, Wanted};
pub use bach_status::{Source, Trouble};
use rustix::fs::OFlags;

use crate::adapter::{Profile, Wish, stands_for};
use crate::remembered::{self, Keeper, Unusable};

const FILE: &str = "bach/config.kdl";
const KEPT: &str = "bach/settings-that-worked";
const KEPT_NEW: &str = "bach/settings-that-worked.new";
const KEPT_LOCK: &str = "bach/settings-that-worked.lock";
const LAYOUTS: &str = "bach/layouts";
const LAYOUTS_NEW: &str = "bach/layouts.new";
const LAYOUTS_LOCK: &str = "bach/layouts.lock";
const CHANGES: &str = "bach/kept-changes";
const CHANGES_NEW: &str = "bach/kept-changes.new";
const CHANGES_LOCK: &str = "bach/kept-changes.lock";
const HEADING: &str = "bach settings that worked, format 2";
const MEMORY_UNREAD: &str = "where the screens sat was not read either; it is not used, and the file is left as it is in this run";
const KEPT_BYTES: usize = MAX_BYTES + 256;
const ERRORS_SHOWN: usize = 8;
const NOT_KEPT_YET: &str = "the copy of the settings that worked is not written";
pub const PATIENCE: Duration = Duration::from_secs(5);
pub const WRITE_PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Paths {
    pub file: Option<PathBuf>,
    pub kept: Option<PathBuf>,
    pub kept_new: Option<PathBuf>,
    pub kept_lock: Option<PathBuf>,
    pub layouts: Option<PathBuf>,
    pub layouts_new: Option<PathBuf>,
    pub layouts_lock: Option<PathBuf>,
    pub changes: Option<PathBuf>,
    pub changes_new: Option<PathBuf>,
    pub changes_lock: Option<PathBuf>,
}

pub fn paths(var: impl Fn(&str) -> Option<OsString>) -> Paths {
    let config = bach_file::of_settings(&var);
    let state = folder(&var, "XDG_STATE_HOME", ".local/state");
    Paths {
        file: config.map(|folder| folder.join(FILE)),
        kept: state.as_ref().map(|folder| folder.join(KEPT)),
        kept_new: state.as_ref().map(|folder| folder.join(KEPT_NEW)),
        kept_lock: state.as_ref().map(|folder| folder.join(KEPT_LOCK)),
        layouts: state.as_ref().map(|folder| folder.join(LAYOUTS)),
        layouts_new: state.as_ref().map(|folder| folder.join(LAYOUTS_NEW)),
        layouts_lock: state.as_ref().map(|folder| folder.join(LAYOUTS_LOCK)),
        changes: state.as_ref().map(|folder| folder.join(CHANGES)),
        changes_new: state.as_ref().map(|folder| folder.join(CHANGES_NEW)),
        changes_lock: state.map(|folder| folder.join(CHANGES_LOCK)),
    }
}

pub(crate) const LINK_IN_THE_WAY: &str =
    "a link sits where the file belongs, and Bach writes neither through a link nor over one";

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.file_type().is_symlink())
}

pub(crate) fn slurp_own(path: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
    match slurp_with(path, limit, OFlags::NONBLOCK | OFlags::NOFOLLOW) {
        Err(_) if is_link(path) => Err(io::Error::other("it is a link, not a file")),
        read => read,
    }
}

fn slurp_with(path: &Path, limit: usize, flags: OFlags) -> io::Result<Option<Vec<u8>>> {
    let file = opened(path, flags)?;
    file.map(|file| all_of(file, limit)).transpose()
}

fn opened(path: &Path, flags: OFlags) -> io::Result<Option<File>> {
    let flags = i32::try_from(flags.bits())
        .map_err(|_| io::Error::other("the flags for opening the file do not fit"))?;
    let file = match OpenOptions::new().read(true).custom_flags(flags).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is not a regular file"));
    }
    Ok(Some(file))
}

fn all_of(file: File, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let most = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    file.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) const SUM_OF_NOTHING: u64 = 0xCBF2_9CE4_8422_2325;

pub(crate) fn sum(so_far: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(so_far, |sum: u64, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3)
    })
}

fn encoded(settings: &[u8]) -> Vec<u8> {
    let length = settings.len().to_string();
    let checked = sum(sum(SUM_OF_NOTHING, length.as_bytes()), settings);
    let mut record = format!("{HEADING}\n{length} {checked:016x}\n").into_bytes();
    record.extend_from_slice(settings);
    record
}

fn decoded(record: &[u8]) -> Option<Vec<u8>> {
    let settings = record.splitn(3, |byte| *byte == b'\n').nth(2)?;
    (settings.len() <= MAX_BYTES && encoded(settings) == record).then(|| settings.to_vec())
}

fn kept(paths: &Paths) -> Option<Vec<u8>> {
    let record = slurp_own(paths.kept.as_deref()?, KEPT_BYTES).ok()??;
    if record.len() > KEPT_BYTES {
        return None;
    }
    decoded(&record)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    pub source: Source,
    pub notes: Vec<String>,
    pub layouts: Option<Vec<Arrangement>>,
    pub changes: Option<crate::kept::Kept>,
    pub trouble: Option<Trouble>,
    pub seen: Option<Seen>,
    pub accepted: Option<Vec<u8>>,
    pub no_session: Option<String>,
}

#[derive(Debug)]
enum Picture {
    Own,
    Mirrored,
}

fn without_names(settings: &Settings) -> String {
    let blocks = |outputs: &[Output]| -> String {
        let blocks: Vec<String> = outputs
        .iter()
        .map(|output| {
            let picture = match output.mirror {
                Some(_) => Picture::Mirrored,
                None => Picture::Own,
            };
            let flipped = output
                .flipped
                .map(|flipped| format!(", flipped: {flipped}"))
                .unwrap_or_default();
            format!(
                "{{ scale_120: {:?}, turned: {:?}, picture: {picture:?}, mode: {:?}, position: {:?}, screen: {:?}{flipped} }}",
                output.scale_120, output.turned, output.mode, output.position, output.screen,
            )
        })
        .collect();
        blocks.join(", ")
    };
    let profiles: Vec<String> = settings
        .profiles
        .iter()
        .map(|profile| format!("[{}]", blocks(&profile.outputs)))
        .collect();
    let profiles = match profiles.len() {
        0 => String::new(),
        _ => format!(", profiles without their names: [{}]", profiles.join(", ")),
    };
    let names = match settings.names.len() {
        0 => String::new(),
        given => format!(", names given: {given}"),
    };
    let main = match settings.main_screen.len() {
        0 => String::new(),
        named => format!(", monitors in main-screen: {named}"),
    };
    let lock = match &settings.lock {
        Locking::Unsaid => String::new(),
        Locking::Never => ", lock: Never".to_string(),
        Locking::With(lock) => format!(
            ", lock without its program: {{ after_minutes: {:?}, held_off_by: {:?}, restarts: {:?}, console_keys: {:?}, show_on_login: {:?} }}",
            lock.after_minutes,
            lock.held_off_by,
            lock.restarts,
            lock.console_keys,
            lock.show_on_login
        ),
    };
    let chosen = [
        given("lid_closed_panel", settings.lid_closed_panel),
        given("lid_closed_on_battery", settings.lid_closed_on_battery),
        given("lid_closed_on_charger", settings.lid_closed_on_charger),
        given(
            "lid_closed_with_monitors",
            settings.lid_closed_with_monitors,
        ),
        given("power_button", settings.power_button),
        given("under_load", settings.under_load),
    ]
    .concat();
    format!(
        "Settings {{ grace_period_ms: {:?}, outputs without their names: [{}]{profiles}{names}{main}{lock}{chosen} }}",
        settings.grace_period_ms,
        blocks(&settings.outputs)
    )
}

fn given(name: &str, value: Option<impl std::fmt::Debug>) -> String {
    value
        .map(|value| format!(", {name}: {value:?}"))
        .unwrap_or_default()
}

pub fn grace(settings: &Settings) -> Grace {
    settings.grace_period_ms.map_or(Grace::Usual, Grace::Set)
}

fn monitors_of(names: &[Name], output: &Output) -> Vec<String> {
    stands_for(names, &output.name).map_or_else(|| vec![output.name.clone()], <[String]>::to_vec)
}

pub fn wishes(settings: &Settings) -> Vec<Wish> {
    wishes_of(&settings.names, &settings.outputs)
}

pub fn profiles(settings: &Settings) -> Vec<Profile> {
    settings
        .profiles
        .iter()
        .map(|profile| Profile {
            name: profile.name.clone(),
            called: profile
                .outputs
                .iter()
                .map(|output| output.name.clone())
                .collect(),
            monitors: profile
                .outputs
                .iter()
                .map(|output| monitors_of(&settings.names, output))
                .collect(),
            wishes: wishes_of(&settings.names, &profile.outputs),
            main: profile.main_screen.clone(),
            saved: false,
        })
        .collect()
}

fn wishes_of(names: &[Name], outputs: &[Output]) -> Vec<Wish> {
    outputs
        .iter()
        .flat_map(|output| {
            monitors_of(names, output)
                .into_iter()
                .map(move |name| (name, output))
        })
        .map(|(name, output)| Wish {
            name,
            scale: output.scale_120.and_then(Scale::new),
            turn: output.turned.map(|turned| match turned {
                Turned::Right => Turn::Right,
                Turned::Left => Turn::Left,
                Turned::UpsideDown => Turn::UpsideDown,
            }),
            mirror: output.mirror.clone(),
            mode: output.mode.map(|mode| Wanted {
                width: mode.width,
                height: mode.height,
                refresh_mhz: mode.refresh_mhz,
            }),
            position: output.position.map(|at| Point { x: at.x, y: at.y }),
            off: output.screen.map(|screen| screen == Switch::Off),
            flipped: output.flipped,
        })
        .collect()
}

impl Loaded {
    fn built_in(note: String) -> Loaded {
        Loaded {
            settings: Settings::default(),
            source: Source::BuiltIn,
            notes: vec![note],
            layouts: None,
            changes: None,
            trouble: None,
            seen: Some(Ok(None)),
            accepted: None,
            no_session: None,
        }
    }

    pub fn knows_whether_to_lock(&self) -> bool {
        self.source != Source::BuiltIn || self.trouble.is_none()
    }

    pub fn told(&self, safe_mode: bool) -> Vec<(&'static str, String)> {
        let remembered = self.layouts.as_ref().map_or(0, Vec::len);
        let mode = if safe_mode { " in safe mode" } else { "" };
        vec![(
            "settings",
            format!(
                "{} from {:?}{mode}; {remembered} remembered sets of screens; {} notes while loading, printed only",
                without_names(&self.settings),
                self.source,
                self.notes.len()
            ),
        )]
    }

    fn unread(note: String) -> Loaded {
        let mut loaded = Loaded::built_in(note);
        loaded.trouble = Some(Trouble::NotRead);
        loaded.seen = None;
        loaded.notes.push(MEMORY_UNREAD.to_string());
        loaded
    }
}

fn mistakes(shown: &str, errors: &[bach_config::Error]) -> Vec<String> {
    let mut notes: Vec<String> = errors
        .iter()
        .take(ERRORS_SHOWN)
        .map(|error| format!("{shown}:{error}"))
        .collect();
    if errors.len() > ERRORS_SHOWN {
        let least = if errors.len() >= MAX_ERRORS {
            "at least "
        } else {
            ""
        };
        notes.push(format!(
            "and {least}{} more mistakes in {shown}",
            errors.len() - ERRORS_SHOWN
        ));
    }
    notes
}

fn names_a_plain_lock(shown: &str, settings: &[u8]) -> Option<String> {
    bach_config::plain_lock(settings).map(|error| format!("{shown}:{error}"))
}

fn fall_back(paths: &Paths, trouble: Trouble, seen: Seen, notes: Vec<String>) -> Loaded {
    let mut loaded = Loaded {
        trouble: Some(trouble),
        seen: Some(seen),
        notes,
        ..Loaded::built_in(String::new())
    };
    let note = match kept(paths).map(|bytes| bach_config::read(&bytes).map_err(|_| bytes)) {
        Some(Ok(settings)) => {
            loaded.settings = settings;
            loaded.source = Source::Kept;
            "using the last settings that worked"
        }
        Some(Err(bytes)) if bach_config::plain_lock(&bytes).is_some() => {
            loaded.no_session =
                names_a_plain_lock("the copy of the last settings that worked", &bytes);
            return loaded;
        }
        _ if paths.kept.as_deref().is_some_and(is_link) => {
            "a link sits where the copy of the last settings that worked belongs, and Bach does not follow it; using the built-in settings"
        }
        _ => "no earlier settings that worked are kept; using the built-in settings",
    };
    loaded.notes.push(note.to_string());
    loaded
}

pub fn load(paths: &Paths, safe_mode: bool) -> Loaded {
    let mut loaded = load_settings(paths, safe_mode);
    if safe_mode || loaded.no_session.is_some() {
        return loaded;
    }
    match paths.layouts.as_deref().map(remembered::read) {
        Some(Ok(layouts)) => loaded.layouts = Some(layouts),
        Some(Err(Unusable::Damaged(problem))) => {
            loaded.notes.push(problem);
            loaded.layouts = Some(Vec::new());
        }
        Some(Err(Unusable::Unreadable(problem))) => loaded.notes.push(problem),
        None => {}
    }
    match paths.changes.as_deref().map(crate::kept::read) {
        Some(Ok(changes)) => loaded.changes = Some(changes),
        Some(Err(Unusable::Damaged(problem))) => {
            loaded.notes.push(problem);
            loaded.changes = Some(crate::kept::Kept::default());
        }
        Some(Err(Unusable::Unreadable(problem))) => loaded.notes.push(problem),
        None => {}
    }
    loaded
}

fn load_settings(paths: &Paths, safe_mode: bool) -> Loaded {
    if safe_mode {
        return Loaded::built_in(
            "safe mode: the settings file and what Bach remembers are ignored; using the built-in settings and no window manager"
                .to_string(),
        );
    }
    let Some(file) = paths.file.as_deref() else {
        return Loaded::built_in(
            "neither XDG_CONFIG_HOME nor HOME names a folder, so there is no settings file; using the built-in settings"
                .to_string(),
        );
    };
    let shown = file.display();
    let seen = bach_file::read(file);
    let bytes = match &seen {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Loaded::built_in(format!(
                "there is no settings file at {shown}; using the built-in settings"
            ));
        }
        Err(error) => {
            let notes = vec![error.clone()];
            return fall_back(paths, Trouble::Unreadable, seen, notes);
        }
    };
    match bach_config::read(bytes) {
        Ok(settings) => Loaded {
            settings,
            source: Source::File,
            notes: vec![format!("settings read from {shown}")],
            layouts: None,
            changes: None,
            trouble: None,
            accepted: Some(bytes.clone()),
            no_session: None,
            seen: Some(seen),
        },
        Err(errors) => {
            let shown = shown.to_string();
            let notes = mistakes(&shown, &errors);
            let trouble = Trouble::Mistakes(errors.len());
            match names_a_plain_lock(&shown, bytes) {
                None => fall_back(paths, trouble, seen, notes),
                refused => Loaded {
                    trouble: Some(trouble),
                    seen: Some(seen),
                    notes,
                    no_session: refused,
                    ..Loaded::built_in(String::new())
                },
            }
        }
    }
}

fn own_folder(path: &Path) -> io::Result<&Path> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("the path has no folder"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    Ok(folder)
}

pub(crate) fn locked(lock: &Path) -> io::Result<File> {
    own_folder(lock)?;
    let flags = i32::try_from((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits())
        .map_err(|_| io::Error::other("the flags for opening the lock do not fit"))?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(flags)
        .open(lock)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("the lock is not a regular file"));
    }
    file.lock()?;
    Ok(file)
}

pub(crate) fn replace(path: &Path, new: &Path, record: &[u8]) -> io::Result<()> {
    let folder = own_folder(path)?;
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => {
            return Err(io::Error::other(LINK_IN_THE_WAY));
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    match fs::remove_file(new) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(new)?;
    file.write_all(record)?;
    file.sync_all()?;
    drop(file);
    fs::rename(new, path)?;
    File::open(folder)?.sync_all()
}

pub type Later = Arc<AtomicBool>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Written,
    AsItWas,
    Overtaken,
}

pub fn keep_copy(paths: &Paths, settings: &[u8], overtaken: impl Fn() -> bool) -> io::Result<Kept> {
    let (Some(path), Some(new), Some(lock)) = (
        paths.kept.as_deref(),
        paths.kept_new.as_deref(),
        paths.kept_lock.as_deref(),
    ) else {
        return Err(io::Error::other(
            "neither XDG_STATE_HOME nor HOME names a folder to keep it in",
        ));
    };
    let _held = locked(lock)?;
    if overtaken() {
        return Ok(Kept::Overtaken);
    }
    if kept(paths).as_deref() == Some(settings) {
        return Ok(Kept::AsItWas);
    }
    replace(path, new, &encoded(settings))?;
    Ok(Kept::Written)
}

fn keep_watched<T: Send + 'static>(
    bytes: T,
    keep: impl FnOnce(&T) -> io::Result<Kept> + Send + 'static,
    report: impl Fn(String),
    patience: Duration,
) {
    let (tell, done) = mpsc::sync_channel::<io::Result<Kept>>(1);
    let writer = std::thread::Builder::new()
        .name("bach-settings-keep".to_string())
        .spawn(move || {
            let _ = tell.send(keep(&bytes));
        });
    if let Err(error) = writer {
        report(format!(
            "cannot start the thread that keeps a copy of the settings that worked: {error}"
        ));
        return;
    }
    let (outcome, late) = match done.recv_timeout(patience) {
        Ok(outcome) => (outcome, false),
        Err(mpsc::RecvTimeoutError::Disconnected) => return,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            report(format!(
                "{NOT_KEPT_YET} after {} seconds; until it is, a mistake in the settings file brings back older settings",
                patience.as_secs()
            ));
            match done.recv() {
                Ok(outcome) => (outcome, true),
                Err(_) => return,
            }
        }
    };
    match outcome {
        Err(error) => report(format!(
            "cannot keep a copy of the settings that worked: {error}"
        )),
        Ok(Kept::Written | Kept::AsItWas) if late => {
            report("the copy of the settings that worked is written now".to_string());
        }
        Ok(_) => {}
    }
}

fn start_with(
    load: impl FnOnce() -> Loaded + Send + 'static,
    keep: impl FnOnce(&[u8]) -> io::Result<Kept> + Send + 'static,
    report: impl Fn(String) + Send + 'static,
    patience: Duration,
    write_patience: Duration,
) -> Loaded {
    let (tell, loaded) = mpsc::sync_channel::<Loaded>(1);
    let (accept, accepted) = mpsc::sync_channel::<()>(1);
    let worker = std::thread::Builder::new()
        .name("bach-settings".to_string())
        .spawn(move || {
            let loaded = load();
            let bytes = loaded.accepted.clone();
            if tell.send(loaded).is_ok()
                && accepted.recv().is_ok()
                && let Some(bytes) = bytes
            {
                keep_watched(
                    bytes,
                    move |bytes: &Vec<u8>| keep(bytes),
                    report,
                    write_patience,
                );
            }
        });
    if let Err(error) = worker {
        return Loaded::unread(format!(
            "cannot start the thread that reads the settings ({error}); using the built-in settings"
        ));
    }
    match loaded.recv_timeout(patience) {
        Ok(loaded) => {
            let _ = accept.send(());
            loaded
        }
        Err(_) => Loaded::unread(format!(
            "the settings were not read within {} seconds; using the built-in settings",
            patience.as_secs()
        )),
    }
}

pub fn start(
    paths: Paths,
    safe_mode: bool,
    patience: Duration,
    later: Later,
    report: impl Fn(String) + Send + 'static,
) -> Loaded {
    let to_keep = paths.clone();
    let mut loaded = start_with(
        move || load(&paths, safe_mode),
        move |bytes| keep_copy(&to_keep, bytes, || later.load(Ordering::Acquire)),
        report,
        patience,
        WRITE_PATIENCE,
    );
    if safe_mode {
        loaded.settings.window_manager = Manager::Nobody;
        loaded.settings.lock = Locking::Never;
    }
    loaded
}

pub fn only_read(paths: Paths, patience: Duration) -> Loaded {
    start_with(
        move || Loaded {
            accepted: None,
            ..load(&paths, false)
        },
        |_| Ok(Kept::AsItWas),
        |_| {},
        patience,
        WRITE_PATIENCE,
    )
}

pub const COPY_NOT_KEPT_IN_TIME: &str = "the copy of the settings that worked was not written in time; the copy on disk may be the one from before";

pub fn read_again_told(settings: &Settings) -> String {
    format!("{} from File, read again", without_names(settings))
}

pub fn not_taken_told(trouble: Trouble) -> String {
    format!("read again and not taken: {trouble:?}; the settings stay as they are")
}

pub fn running_after(source: Source) -> Source {
    match source {
        Source::File => Source::Kept,
        other => other,
    }
}

pub struct Copies {
    later: Later,
    keeper: Keeper<Vec<u8>>,
    report: Arc<dyn Fn(String) + Send + Sync>,
}

impl Copies {
    pub fn start(
        paths: &Paths,
        later: Later,
        report: impl Fn(String) + Send + Sync + 'static,
    ) -> Result<Copies, String> {
        let paths = paths.clone();
        Copies::with(
            later,
            move |settings| keep_copy(&paths, settings, || false),
            report,
            WRITE_PATIENCE,
        )
    }

    fn with(
        later: Later,
        write: impl Fn(&[u8]) -> io::Result<Kept> + Send + Sync + 'static,
        report: impl Fn(String) + Send + Sync + 'static,
        patience: Duration,
    ) -> Result<Copies, String> {
        let write = Arc::new(write);
        let report: Arc<dyn Fn(String) + Send + Sync> = Arc::new(report);
        let said = Arc::clone(&report);
        let keeper = Keeper::start_named(
            "bach-settings-copy",
            "cannot keep a copy of the settings that worked",
            move |settings: &Vec<u8>| {
                let write = Arc::clone(&write);
                keep_watched(
                    settings.clone(),
                    move |settings| write(settings),
                    |note| said(note),
                    patience,
                );
                Ok(())
            },
        )?;
        Ok(Copies {
            later,
            keeper,
            report,
        })
    }

    pub fn accepted(&self, settings: Vec<u8>) {
        self.later.store(true, Ordering::Release);
        self.keeper.put(settings);
    }

    pub fn finish(&self, patience: Duration) -> bool {
        let kept = self.keeper.finish(patience);
        if !kept {
            (self.report)(COPY_NOT_KEPT_IN_TIME.to_string());
        }
        kept
    }
}

pub mod login;
pub mod watch;

#[cfg(test)]
pub(crate) const TEMPLATE: &str = include_str!("../../../share/bach/templates/config.kdl");

#[cfg(test)]
pub(crate) fn template() -> bach_config::Settings {
    bach_config::read(TEMPLATE.replace("/-", "").as_bytes()).unwrap()
}

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bach_config::{Error, MAX_BYTES};
use rustix::fs::{Mode, OFlags};

pub const LOOKS_EVERY: Duration = Duration::from_millis(500);
const NAMES_TRIED: u32 = 16;
const EMPTY: &[u8] = b"version 1\n";

pub type Read = Result<Option<Vec<u8>>, String>;

pub type Reader<T> = fn(&[u8]) -> Result<T, Vec<Error>>;

pub fn full(named: &impl Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(named(name)?)).filter(|path| path.is_absolute())
}

pub fn folder(
    named: impl Fn(&str) -> Option<OsString>,
    name: &str,
    under_home: &str,
) -> Option<PathBuf> {
    full(&named, name).or_else(|| Some(full(&named, "HOME")?.join(under_home)))
}

pub fn of_settings(named: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    folder(named, "XDG_CONFIG_HOME", ".config")
}

pub fn whole(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
    let file = File::from(rustix::fs::open(path, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let most = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub fn read(path: &Path) -> Read {
    match whole(path, MAX_BYTES) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: cannot be read: {error}", path.display())),
    }
}

pub fn told(path: &Path, errors: &[Error]) -> Vec<String> {
    let shown = path.display();
    let lines = errors.iter().map(|error| format!("{shown}:{error}"));
    lines.collect()
}

pub fn understood<T>(
    path: &Path,
    read: &Read,
    reader: impl FnOnce(&[u8]) -> Result<T, Vec<Error>>,
) -> Result<Option<T>, Vec<String>> {
    let Some(bytes) = read.as_ref().map_err(|error| vec![error.clone()])? else {
        return Ok(None);
    };
    reader(bytes)
        .map(Some)
        .map_err(|errors| told(path, &errors))
}

pub fn checked<T>(path: Option<&Path>, reader: Reader<T>) -> Result<String, Vec<String>> {
    let none = "no file to check: neither XDG_CONFIG_HOME nor HOME is set to a full path";
    let path = path.ok_or_else(|| vec![none.to_owned()])?;
    match understood(path, &read(path), reader)? {
        Some(_) => Ok(format!("{}: fine", path.display())),
        None => Err(vec![format!("{}: no such file", path.display())]),
    }
}

pub fn edits<T>(
    path: &Path,
    reader: Reader<T>,
    edit: impl FnOnce(&str) -> String,
) -> Result<(), String> {
    let bytes = read(path)?.unwrap_or_else(|| EMPTY.to_vec());
    let first = |errors: Vec<Error>| told(path, &errors).into_iter().next().unwrap_or_default();
    reader(&bytes).map_err(first)?;
    let text = edit(&String::from_utf8_lossy(&bytes));
    reader(text.as_bytes()).map_err(first)?;
    saves(path, &text).map_err(|error| format!("{}: {error}", path.display()))
}

fn saves(path: &Path, text: &str) -> io::Result<()> {
    let path = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error) if path.is_symlink() => return Err(error),
        Err(_) => path.to_owned(),
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension(format!("kdl.{}", std::process::id()));
    let old = fs::metadata(&path).map(|old| old.permissions());
    let mode = if old.is_ok() { 0o600 } else { 0o666 };
    let mut fresh = File::options();
    fresh.write(true).create_new(true).mode(mode);
    let mut file = fresh.open(&new)?;
    let written = file.write_all(text.as_bytes());
    let kept = written.and_then(|()| old.map_or(Ok(()), |old| file.set_permissions(old)));
    let saved = kept.and_then(|()| fs::rename(&new, &path));
    if saved.is_err() {
        let _ = fs::remove_file(&new);
    }
    saved
}

pub fn begins(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        let mut new = DirBuilder::new();
        new.recursive(true).mode(0o700).create(folder)?;
    }
    let (beside, mut file) = begins_beside(path)?;
    let put = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::hard_link(&beside, path));
    let _ = fs::remove_file(&beside);
    put
}

fn begins_beside(path: &Path) -> io::Result<(PathBuf, File)> {
    let own = std::process::id();
    for number in 0..NAMES_TRIED {
        let beside = path.with_extension(format!("kdl.{own}-{number}"));
        match File::create_new(&beside) {
            Ok(file) => return Ok((beside, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("every name for the copy is taken"))
}

pub struct Saved {
    path: PathBuf,
    known: Read,
    waits: Option<Read>,
}

impl Saved {
    pub fn new(path: PathBuf) -> Self {
        let known = read(&path);
        Self::known(path, known)
    }

    pub fn known(path: PathBuf, known: Read) -> Self {
        Self {
            path,
            known,
            waits: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn holds(&self) -> &Read {
        &self.known
    }

    pub fn looks(&mut self) -> bool {
        let now = read(&self.path);
        if now == self.known {
            self.waits = None;
            return false;
        }
        if self.waits.as_ref() != Some(&now) {
            self.waits = Some(now);
            return false;
        }
        self.waits = None;
        self.known = now;
        true
    }

    pub fn reads(&mut self) {
        self.waits = None;
        self.known = read(&self.path);
    }
}

pub struct Followed<T> {
    path: Option<PathBuf>,
    read: Option<Read>,
    settings: T,
    reader: Reader<T>,
}

impl<T: Default> Followed<T> {
    pub fn new(path: Option<PathBuf>, reader: Reader<T>) -> Self {
        Self {
            path,
            read: None,
            settings: T::default(),
            reader,
        }
    }

    pub fn settings(&mut self, mut say: impl FnMut(&str)) -> &T {
        let now = self.path.as_deref().map(|path| (path, read(path)));
        if let Some((path, now)) = now
            && self.read.as_ref() != Some(&now)
        {
            match understood(path, &now, self.reader) {
                Ok(Some(settings)) => self.settings = settings,
                Ok(None) => {}
                Err(problems) => {
                    problems.iter().for_each(|problem| say(problem));
                    say(if self.read.is_none() {
                        "starting with the built-in settings instead"
                    } else {
                        "going on with the settings from before"
                    });
                }
            }
            self.read = Some(now);
        }
        &self.settings
    }
}

#[cfg(test)]
mod tests;

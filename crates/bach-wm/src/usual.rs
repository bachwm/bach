use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::config::FILE;

const FOLDERS: &str = "/etc/xdg";
const TEMPLATE: &str = "/usr/share/bach/templates/wm.kdl";
const LONGEST_HEAD: usize = 16 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usual {
    pub file: PathBuf,
    pub bytes: Vec<u8>,
}

pub fn folders(config_dirs: Option<OsString>) -> Vec<PathBuf> {
    let named = config_dirs.filter(|named| !named.is_empty());
    std::env::split_paths(&named.unwrap_or_else(|| FOLDERS.into()))
        .filter(|folder| folder.is_absolute())
        .collect()
}

pub fn installed(folders: &[PathBuf]) -> Result<Option<Usual>, String> {
    for folder in folders {
        let file = folder.join(FILE);
        if let Some(bytes) = bach_file::read(&file)? {
            return Ok(Some(Usual { file, bytes }));
        }
    }
    Ok(None)
}

#[derive(Clone, Debug)]
pub struct Copy {
    file: PathBuf,
    bach: String,
}

impl Copy {
    pub fn of_this_bach(runtime: Option<OsString>, display: Option<OsString>) -> Option<Copy> {
        let runtime = runtime.map(PathBuf::from).filter(|to| to.is_absolute())?;
        let display = display.filter(|name| !name.is_empty())?;
        let display = display.to_str().filter(|name| !name.contains('/'))?;
        let socket = fs::metadata(runtime.join(display)).ok()?;
        Some(Copy {
            file: runtime.join(format!("bach-wm-{display}.default")),
            bach: format!(
                "{} {} {} {}",
                socket.dev(),
                socket.ino(),
                socket.ctime(),
                socket.ctime_nsec()
            ),
        })
    }

    pub fn read(&self) -> Option<Option<Usual>> {
        let most = bach_config::MAX_BYTES + 1 + LONGEST_HEAD;
        let mut told = Vec::new();
        File::open(&self.file)
            .and_then(|file| {
                file.take(most.try_into().unwrap_or(u64::MAX))
                    .read_to_end(&mut told)
            })
            .ok()?;
        let mut parts = told.splitn(3, |byte| *byte == b'\n');
        let bach = parts.next()?;
        let (from, bytes) = (parts.next()?, parts.next()?);
        if bach != self.bach.as_bytes() {
            return None;
        }
        Some((!from.is_empty()).then(|| Usual {
            file: OsString::from_vec(from.to_vec()).into(),
            bytes: bytes.to_vec(),
        }))
    }

    fn keep(&self, usual: Option<&Usual>) -> io::Result<()> {
        let from = usual.map_or(OsStr::new(""), |usual| usual.file.as_os_str());
        if from.as_bytes().contains(&b'\n') || from.len() + self.bach.len() + 2 > LONGEST_HEAD {
            return Err(io::Error::other("the path of the default is too odd"));
        }
        let beside = self
            .file
            .with_extension(format!("default.{}", std::process::id()));
        let _ = fs::remove_file(&beside);
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&beside)
            .and_then(|mut file| {
                file.write_all(self.bach.as_bytes())?;
                file.write_all(b"\n")?;
                file.write_all(from.as_bytes())?;
                file.write_all(b"\n")?;
                file.write_all(usual.map_or(&[], |usual| &usual.bytes))
            })
            .and_then(|()| fs::rename(&beside, &self.file));
        if written.is_err() {
            let _ = fs::remove_file(&beside);
        }
        written
    }
}

pub fn that_counts(copy: Option<&Copy>, folders: &[PathBuf]) -> Result<Option<Usual>, String> {
    match copy.and_then(Copy::read) {
        Some(usual) => Ok(usual),
        None => installed(folders),
    }
}

pub fn for_the_session(copy: Option<&Copy>, folders: &[PathBuf]) -> (Option<Usual>, Vec<String>) {
    if let Some(usual) = copy.and_then(Copy::read) {
        return (usual, Vec::new());
    }
    let mut notes = Vec::new();
    let usual = installed(folders).unwrap_or_else(|why| {
        notes.push(why);
        None
    });
    if let Some(copy) = copy
        && let Err(why) = copy.keep(usual.as_ref())
    {
        notes.push(format!(
            "{}: cannot be written, so an update can change the default settings before the next login: {why}",
            copy.file.display()
        ));
    }
    (usual, notes)
}

pub fn become_own(path: Option<&Path>, usual: Option<&Usual>) -> Result<String, String> {
    let path = path
        .ok_or("no place for the file: neither XDG_CONFIG_HOME nor HOME is set to a full path")?;
    let shown = path.display();
    let is_there = || format!("{shown} is there already and stays as it is");
    if fs::symlink_metadata(path).is_ok() {
        return Err(is_there());
    }
    let usual = usual.ok_or_else(|| {
        format!(
            "there are no default settings to copy, so bach-wm goes by its built-in ones; {TEMPLATE} explains every setting"
        )
    })?;
    if usual.bytes.len() > bach_config::MAX_BYTES {
        return Err(format!(
            "{}: is longer than a settings file may be, so it was not copied",
            usual.file.display()
        ));
    }
    match bach_file::begins(path, &usual.bytes) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Err(is_there()),
        Err(why) => return Err(format!("{shown}: cannot be written: {why}")),
    }
    Ok(format!(
        "copied {} to {shown}; from now on only this file counts, and without it the default counts again",
        usual.file.display()
    ))
}

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rustix::fs::OFlags;
use serde_json::Value;

use crate::shape::{self, Shape};
use crate::sign::{Kind, Sign, bare};

const FOLDER: &str = "bach/icons";
const NAMES: &str = "names.json";
const MOST_FILES: usize = 2048;
const MOST_NAMES: usize = 8192;
pub const LARGEST: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub name: String,
    pub shape: Arc<Shape>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub own: Option<PathBuf>,
    pub shipped: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    path: PathBuf,
    written: Option<SystemTime>,
    long: u64,
}

type Called = BTreeMap<String, String>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Names {
    icons: Vec<String>,
    programs: Called,
    apps: Called,
    sites: Called,
    starts: Called,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    files: BTreeMap<String, Found>,
    names: Names,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    pub own: Arc<Folder>,
    pub shipped: Arc<Folder>,
}

#[derive(Default)]
pub struct Icons {
    folders: Folders,
    read: RefCell<BTreeMap<String, Option<Arc<Shape>>>>,
}

impl Places {
    pub fn of_this_session() -> Places {
        Places::told(|name| env::var_os(name).map(PathBuf::from))
    }

    fn told(told: impl Fn(&str) -> Option<PathBuf>) -> Places {
        let absolute = |name: &str| told(name).filter(|path| path.is_absolute());
        let home = absolute("HOME");
        let below = |name: &str, usual: &str| {
            let usual = || home.as_ref().map(|home| home.join(usual));
            absolute(name).or_else(usual)
        };
        let shared = told("XDG_DATA_DIRS").filter(|dirs| !dirs.as_os_str().is_empty());
        let shared = shared.unwrap_or_else(|| PathBuf::from("/usr/local/share:/usr/share"));
        let shared = env::split_paths(&shared).filter(|path| path.is_absolute());
        let data = below("XDG_DATA_HOME", ".local/share");
        Places {
            own: below("XDG_CONFIG_HOME", ".config").map(|path| path.join(FOLDER)),
            shipped: data
                .into_iter()
                .chain(shared)
                .map(|path| path.join(FOLDER))
                .collect(),
        }
    }

    pub fn own(&self) -> Folder {
        self.own.as_deref().and_then(Folder::at).unwrap_or_default()
    }

    pub fn shipped(&self) -> Folder {
        let mut folders = self.shipped.iter().filter_map(|path| Folder::at(path));
        folders.next().unwrap_or_default()
    }
}

impl Folder {
    pub fn at(path: &Path) -> Option<Folder> {
        let mut folder = Folder::default();
        for entry in fs::read_dir(path).ok()?.flatten().take(MOST_FILES) {
            let path = entry.path();
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            let ending = path.extension().and_then(|ending| ending.to_str());
            let (Some(stem), Some(ending @ ("svg" | "png"))) = (stem, ending) else {
                continue;
            };
            let Some(about) = fs::metadata(&path).ok().filter(fs::Metadata::is_file) else {
                continue;
            };
            let name = plain(stem);
            if name.is_empty() || ending == "png" && folder.files.contains_key(&name) {
                continue;
            }
            let found = Found {
                written: about.modified().ok(),
                long: about.len(),
                path,
            };
            folder.files.insert(name, found);
        }
        let names = bytes_of(&path.join(NAMES)).ok();
        let names = names.and_then(|names| String::from_utf8(names).ok());
        folder.names = names.map(|names| Names::read(&names)).unwrap_or_default();
        Some(folder)
    }

    fn itself(&self, name: &str) -> Option<&str> {
        let (name, _) = self.files.get_key_value(&plain(name))?;
        let named = self.names.icons.iter().any(|icon| icon == name);
        (!named).then_some(name.as_str())
    }
}

impl Names {
    fn read(written: &str) -> Names {
        let written = serde_json::from_str::<Value>(written).ok();
        let icons = written.as_ref().and_then(Value::as_object);
        let mut names = Names::default();
        for (icon, called) in icons.into_iter().flatten().take(MOST_FILES) {
            let icon = plain(icon);
            for (key, all) in [
                ("programs", &mut names.programs),
                ("apps", &mut names.apps),
                ("sites", &mut names.sites),
                ("starts", &mut names.starts),
            ] {
                let called = called.get(key).and_then(Value::as_array);
                let called = called.into_iter().flatten().filter_map(Value::as_str);
                for name in called.take(MOST_NAMES.saturating_sub(all.len())) {
                    let name = name.trim().to_lowercase();
                    all.entry(name).or_insert_with(|| icon.clone());
                }
            }
            names.icons.push(icon);
        }
        names
    }
}

fn plain(name: &str) -> String {
    let letters = name.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

impl Icons {
    pub fn of(folders: Folders) -> Icons {
        Icons {
            folders,
            read: RefCell::default(),
        }
    }

    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    pub fn sign(&self, name: &str) -> Option<Sign> {
        let kind = Kind::named(name).map(Sign::Kind);
        let name = plain(name);
        let known = self.read.borrow().get(&name).cloned();
        let shape = known.unwrap_or_else(|| {
            let folders = [&self.folders.own, &self.folders.shipped];
            let mut files = folders
                .into_iter()
                .filter_map(|folder| folder.files.get(&name));
            let shape = files.find_map(read).map(Arc::new);
            self.read.borrow_mut().insert(name.clone(), shape.clone());
            shape
        });
        let icon = shape.map(|shape| Sign::Icon(Icon { name, shape }));
        icon.or(kind)
    }

    fn known<'a>(
        &self,
        names: impl Iterator<Item = &'a str> + Clone,
        called: impl Fn(&Names) -> &Called,
    ) -> Option<Sign> {
        let Folders { own, shipped } = &self.folders;
        let mine = names.clone().filter_map(|name| {
            let icon = called(&own.names).get(name).map(String::as_str);
            icon.or_else(|| own.itself(name))
        });
        let theirs = names.filter_map(|name| called(&shipped.names).get(name).map(String::as_str));
        mine.chain(theirs).find_map(|icon| self.sign(icon))
    }

    pub fn program(&self, name: &str) -> Option<Sign> {
        self.known([name, bare(name)].into_iter(), |names| &names.programs)
    }

    pub fn app(&self, app: &str) -> Option<Sign> {
        let words = app.split(|letter: char| !letter.is_alphanumeric());
        let words = words.rev().filter(|word| !word.is_empty());
        self.known(std::iter::once(app).chain(words), |names| &names.apps)
    }

    pub fn site(&self, last: &str) -> Option<Sign> {
        self.known(std::iter::once(last), |names| &names.sites)
    }

    pub fn start(&self, first: &str) -> Option<Sign> {
        let begun = first.split(": ").next().unwrap_or_default();
        let itself = [first, begun].into_iter();
        let itself = itself.filter_map(|name| self.folders.own.itself(name));
        let folders = [&self.folders.own, &self.folders.shipped].into_iter();
        let named = folders.filter_map(|folder| {
            let starts = folder.names.starts.iter();
            let starts = starts.filter(|(name, _)| begins(first, name));
            let longest = starts.max_by_key(|(name, _)| name.len());
            longest.map(|(_, icon)| icon.as_str())
        });
        itself.chain(named).find_map(|icon| self.sign(icon))
    }
}

fn begins(first: &str, name: &str) -> bool {
    let after = first.strip_prefix(name).map(|after| after.chars().next());
    after.is_some_and(|next| next.is_none_or(|next| !next.is_alphanumeric() && next != ' '))
}

fn bytes_of(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let never_waits = OFlags::NONBLOCK.bits() as i32;
    let mut opens = fs::File::options();
    let opened = opens.read(true).custom_flags(never_waits).open(path);
    let file = opened.map_err(|_| "it cannot be read")?;
    if !file.metadata().is_ok_and(|about| about.is_file()) {
        return Err("it is no ordinary file");
    }
    file.take(LARGEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "it cannot be read")?;
    if bytes.len() as u64 > LARGEST {
        return Err("it is larger than 1 MiB");
    }
    Ok(bytes)
}

fn read(found: &Found) -> Option<Shape> {
    match bytes_of(&found.path).and_then(|bytes| shape::read(&bytes)) {
        Ok(shape) => Some(shape),
        Err(why) => {
            let path = found.path.display();
            let _ = writeln!(std::io::stderr(), "{path} is no icon: {why}");
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

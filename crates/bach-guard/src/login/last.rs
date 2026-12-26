use std::fs::File;
use std::io::{self, Error, ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, open, openat, renameat, unlinkat};
use rustix::io::Errno;

use super::sessions::is_an_id;
use crate::service::OTHERS_MAY_WRITE;

pub const FOLDER: &str = "/var/lib/bach-login";
const FILE: &str = "last";
const NEW: &str = "last.new";
const LARGEST: u64 = 1_024;
const LONGEST_NAME: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Last {
    pub name: String,
    pub user: Option<u32>,
    pub session: String,
}

#[derive(Clone, Debug)]
pub struct Keeps {
    folder: PathBuf,
    owner: u32,
}

impl Keeps {
    pub fn at(folder: &Path, owner: u32) -> Keeps {
        Keeps {
            folder: folder.to_path_buf(),
            owner,
        }
    }

    fn folder(&self) -> io::Result<OwnedFd> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let folder = open(&self.folder, flags, Mode::empty())?;
        if self.is_ours(&fstat(&folder)?) {
            Ok(folder)
        } else {
            Err(Error::other("others can change its folder"))
        }
    }

    fn is_ours(&self, about: &Stat) -> bool {
        about.st_uid == self.owner && about.st_mode & OTHERS_MAY_WRITE == 0
    }

    pub fn reads(&self) -> Option<Last> {
        let flags =
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
        let file = openat(self.folder().ok()?, FILE, flags, Mode::empty()).ok()?;
        let about = fstat(&file).ok()?;
        if !FileType::from_raw_mode(about.st_mode).is_file() || !self.is_ours(&about) {
            return None;
        }
        let mut text = String::new();
        let file = File::from(file);
        file.take(LARGEST).read_to_string(&mut text).ok()?;
        Last::from_text(&text)
    }

    pub fn writes(&self, last: &Last) -> io::Result<()> {
        let folder = self.folder()?;
        removed(&folder, NEW)?;
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let mut file = File::from(openat(&folder, NEW, flags, Mode::RUSR | Mode::WUSR)?);
        file.write_all(last.text().as_bytes())?;
        Ok(renameat(&folder, NEW, &folder, FILE)?)
    }

    pub fn forgets(&self) -> io::Result<()> {
        let folder = match self.folder() {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            folder => folder?,
        };
        removed(&folder, NEW)?;
        removed(&folder, FILE)
    }
}

fn removed(folder: &OwnedFd, name: &str) -> io::Result<()> {
    match unlinkat(folder, name, AtFlags::empty()) {
        Err(error) if error != Errno::NOENT => Err(error.into()),
        _ => Ok(()),
    }
}

impl Last {
    fn text(&self) -> String {
        let user = self.user.map(|user| format!("user {user}\n"));
        let user = user.unwrap_or_default();
        format!("name {}\n{user}session {}\n", self.name, self.session)
    }

    fn from_text(text: &str) -> Option<Last> {
        let said = |word: &str| {
            let mut lines = text.lines();
            lines.find_map(|line| line.strip_prefix(word)?.strip_prefix(' '))
        };
        let (name, session) = (said("name")?, said("session")?);
        let is_a_name =
            (1..=LONGEST_NAME).contains(&name.len()) && !name.contains(char::is_control);
        (is_a_name && is_an_id(session)).then(|| Last {
            name: name.to_string(),
            user: said("user").and_then(|user| user.parse().ok()),
            session: session.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};

    use rustix::process::geteuid;

    use super::*;
    use crate::tests::Folder;

    fn kim() -> Last {
        Last {
            name: "kim o'hara".to_string(),
            user: Some(1000),
            session: "bach".to_string(),
        }
    }

    fn keeps(folder: &Folder) -> Keeps {
        Keeps::at(folder.path(), geteuid().as_raw())
    }

    #[test]
    fn the_last_one_is_kept_replaced_and_forgotten() {
        let folder = Folder::new();
        let keeps = keeps(&folder);
        assert_eq!(keeps.reads(), None);
        fs::write(folder.path().join(NEW), "half").expect("what a crash left");
        for last in [
            kim(),
            Last {
                user: None,
                ..kim()
            },
        ] {
            keeps.writes(&last).expect("kept");
            assert_eq!(keeps.reads(), Some(last));
        }
        let mode = fs::metadata(folder.path().join(FILE)).expect("a file");
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        for _ in 0..2 {
            keeps.forgets().expect("gone");
            assert_eq!(keeps.reads(), None);
        }
        assert_eq!(fs::read_dir(folder.path()).expect("read").count(), 0);
    }

    #[test]
    fn a_file_of_the_wrong_form_a_link_and_a_file_of_others_name_nobody() {
        let folder = Folder::new();
        let keeps = keeps(&folder);
        let file = folder.path().join(FILE);
        for text in [
            "",
            "name kim",
            "session bach",
            "name \nsession bach",
            "name kim\nsession ../x",
            "name k\u{1b}im\nsession bach",
            &format!("name {}\nsession bach", "x".repeat(256)),
        ] {
            fs::write(&file, text).expect("written");
            assert_eq!(keeps.reads(), None, "{text}");
        }
        keeps.writes(&kim()).expect("kept");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o622)).expect("its rights");
        assert_eq!(keeps.reads(), None);
        keeps.writes(&kim()).expect("kept");
        let elsewhere = folder.path().join("elsewhere");
        fs::rename(&file, &elsewhere).expect("moved");
        symlink(&elsewhere, &file).expect("a link");
        assert_eq!(keeps.reads(), None);
        keeps.writes(&kim()).expect("kept in place of the link");
        assert_eq!(keeps.reads(), Some(kim()));
        assert_eq!(
            Keeps::at(folder.path(), geteuid().as_raw() + 1).reads(),
            None
        );
    }

    fn is_left_alone(keeps: &Keeps, files: &Path) {
        for (name, text) in [(FILE, kim().text()), (NEW, "half".to_string())] {
            fs::write(files.join(name), text).expect("written");
            let own = fs::Permissions::from_mode(0o600);
            fs::set_permissions(files.join(name), own).expect("its rights");
        }
        assert_eq!(keeps.reads(), None);
        assert!(keeps.writes(&kim()).is_err());
        assert!(keeps.forgets().is_err());
        for (name, text) in [(FILE, kim().text()), (NEW, "half".to_string())] {
            assert_eq!(fs::read_to_string(files.join(name)).expect("there"), text);
        }
    }

    #[test]
    fn a_folder_that_others_can_change_is_left_alone() {
        for rights in [0o777, 0o770, 0o707] {
            let folder = Folder::new();
            let open = fs::Permissions::from_mode(rights);
            fs::set_permissions(folder.path(), open).expect("open");
            is_left_alone(&keeps(&folder), folder.path());
        }
        let folder = Folder::new();
        let of_others = Keeps::at(folder.path(), geteuid().as_raw() + 1);
        is_left_alone(&of_others, folder.path());
    }

    #[test]
    fn a_link_in_place_of_the_folder_leads_nowhere() {
        let folder = Folder::new();
        let real = folder.path().join("real");
        let mut new = fs::DirBuilder::new();
        new.mode(0o700).create(&real).expect("a folder");
        let link = folder.path().join("link");
        symlink(&real, &link).expect("a link");
        is_left_alone(&Keeps::at(&link, geteuid().as_raw()), &real);
    }

    #[test]
    fn a_folder_that_is_not_there_holds_nothing_to_forget() {
        let folder = Folder::new();
        let keeps = Keeps::at(&folder.path().join("none"), geteuid().as_raw());
        assert_eq!(keeps.reads(), None);
        keeps.forgets().expect("nothing to do");
        assert!(keeps.writes(&kim()).is_err());
    }
}

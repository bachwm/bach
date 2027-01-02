use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

static FOLDERS: AtomicU32 = AtomicU32::new(0);

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-file-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self) -> PathBuf {
        self.0.join("a.kdl")
    }

    fn holds(&self, text: &str) {
        fs::write(self.file(), text).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(read: &Read) -> Option<&[u8]> {
    read.as_ref().unwrap().as_deref()
}

#[test]
fn the_settings_lie_in_the_named_folder_or_below_home() {
    let at = |config: Option<&str>, home: Option<&str>| {
        of_settings(|name| match name {
            "XDG_CONFIG_HOME" => config.map(OsString::from),
            "HOME" => home.map(OsString::from),
            _ => None,
        })
    };
    assert_eq!(at(Some("/c"), Some("/h")), Some("/c".into()));
    assert_eq!(at(Some("c"), Some("/h")), Some("/h/.config".into()));
    assert_eq!(at(None, Some("h")), None);
}

#[test]
fn a_saved_file_counts_once_two_looks_find_the_same() {
    let home = Home::new();
    home.holds("one");
    let mut saved = Saved::new(home.file());
    assert_eq!(text(saved.holds()), Some(&b"one"[..]));
    assert!(!saved.looks());
    home.holds("tw");
    assert!(!saved.looks());
    home.holds("two");
    assert!(!saved.looks());
    assert!(saved.looks());
    assert_eq!(text(saved.holds()), Some(&b"two"[..]));
    assert!(!saved.looks() && !saved.looks());
    home.holds("three");
    assert!(!saved.looks());
    home.holds("two");
    assert!(!saved.looks() && !saved.looks());
    home.holds("four");
    saved.reads();
    assert_eq!(text(saved.holds()), Some(&b"four"[..]));
}

#[test]
fn a_file_that_comes_or_goes_and_one_behind_a_link_are_seen() {
    let home = Home::new();
    let below = home.0.join("not/there/yet.kdl");
    let mut saved = Saved::new(below.clone());
    assert_eq!(text(saved.holds()), None);
    home.holds("one");
    fs::create_dir_all(home.0.join("not/there")).unwrap();
    std::os::unix::fs::symlink(home.file(), &below).unwrap();
    assert!(!saved.looks() && saved.looks());
    home.holds("two");
    assert!(!saved.looks() && saved.looks());
    assert_eq!(text(saved.holds()), Some(&b"two"[..]));
    fs::remove_file(home.file()).unwrap();
    assert!(!saved.looks() && saved.looks());
    assert_eq!(text(saved.holds()), None);
}

#[test]
fn a_pipe_and_a_folder_hold_nobody_up_and_a_long_file_is_cut() {
    let home = Home::new();
    let pipe = home.0.join("pipe");
    let mode = Mode::RUSR | Mode::WUSR;
    rustix::fs::mkfifoat(rustix::fs::CWD, &pipe, mode).unwrap();
    for path in [&pipe, &home.0] {
        let why = read(path).unwrap_err();
        assert!(why.ends_with("cannot be read: it is not a file"), "{why}");
    }
    home.holds("0123456789");
    assert_eq!(whole(&home.file(), 8).unwrap(), b"012345678");
}

#[test]
fn a_broken_file_is_told_once_and_changes_nothing() {
    let home = Home::new();
    let mut said = Vec::new();
    let mut file = Followed::new(Some(home.file()), bach_config::power::read);
    let usual = *file.settings(|line| said.push(line.to_owned()));
    assert_eq!(usual, Default::default());
    home.holds("version 1\nbattery-low 30\n");
    assert_eq!(file.settings(|_| {}).low, 30);
    home.holds("version 1\nbattery-low lots\n");
    for _ in 0..2 {
        assert_eq!(file.settings(|line| said.push(line.to_owned())).low, 30);
    }
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("a.kdl:2:"), "{said:?}");
    assert_eq!(said[1], "going on with the settings from before");
    fs::remove_file(home.file()).unwrap();
    assert_eq!(file.settings(|_| {}).low, 30);
    home.holds("nothing");
    let mut new = Followed::new(Some(home.file()), bach_config::power::read);
    assert_eq!(*new.settings(|line| said.push(line.to_owned())), usual);
    assert_eq!(said[3], "starting with the built-in settings instead");
    let file = home.file();
    let checks = |path| checked(path, bach_config::power::read);
    assert_eq!(checks(Some(&file)).unwrap_err(), said[2..3]);
    fs::remove_file(home.file()).unwrap();
    let missing = checks(Some(&file)).unwrap_err();
    assert!(missing[0].ends_with("a.kdl: no such file"), "{missing:?}");
    home.holds("version 1\n");
    let fine = checks(Some(&file)).unwrap();
    assert!(fine.ends_with("a.kdl: fine"), "{fine}");
    assert_eq!(checks(None).unwrap_err().len(), 1);
}

#[test]
fn a_changed_file_is_read_by_the_same_people_as_before() {
    let home = Home::new();
    let reader = bach_config::power::read;
    let changes = || {
        let more = |text: &str| format!("{text}battery-low 30\n");
        fs::write(home.file(), "version 1\n").unwrap();
        edits(&home.file(), reader, more).unwrap();
        fs::metadata(home.file()).unwrap().permissions().mode() & 0o777
    };
    changes();
    for mode in [0o600, 0o640, 0o664] {
        fs::set_permissions(home.file(), PermissionsExt::from_mode(mode)).unwrap();
        assert_eq!(changes(), mode, "{mode:o}");
    }
}

#[test]
fn a_file_saved_while_the_copy_is_made_stays_and_nothing_is_left_beside_it() {
    let home = Home::new();
    let own = home.0.join("own.kdl");
    begins(&own, b"first").unwrap();
    assert_eq!(fs::read(&own).unwrap(), b"first");
    let again = begins(&own, b"second").unwrap_err();
    assert_eq!(again.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&own).unwrap(), b"first");
    let kdl = |entry: io::Result<fs::DirEntry>| {
        let name = entry.unwrap().file_name().into_string().unwrap();
        name.contains("kdl").then_some(name)
    };
    let left: Vec<_> = fs::read_dir(&home.0).unwrap().filter_map(kdl).collect();
    assert_eq!(left, ["own.kdl"]);
}

#[test]
fn a_file_with_the_name_of_the_copy_being_made_stays() {
    let home = Home::new();
    let own = home.0.join("own.kdl");
    let beside = |number: u32| {
        home.0
            .join(format!("own.kdl.{}-{number}", std::process::id()))
    };
    fs::write(beside(0), b"mine").unwrap();
    begins(&own, b"copy").unwrap();
    assert_eq!(fs::read(&own).unwrap(), b"copy");
    assert!(!beside(1).exists());
    fs::remove_file(&own).unwrap();
    for number in 0..NAMES_TRIED {
        fs::write(beside(number), b"mine").unwrap();
    }
    assert!(begins(&own, b"copy").is_err());
    assert!(!own.exists());
    for number in 0..NAMES_TRIED {
        assert_eq!(fs::read(beside(number)).unwrap(), b"mine");
    }
}

#[test]
fn a_begun_file_brings_its_folder_and_leaves_a_link_alone() {
    let home = Home::new();
    let own = home.0.join("new/folder/own.kdl");
    begins(&own, b"first").unwrap();
    let folder = fs::metadata(own.parent().unwrap()).unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
    fs::remove_file(&own).unwrap();
    std::os::unix::fs::symlink(home.0.join("nowhere"), &own).unwrap();
    assert!(begins(&own, b"second").is_err());
    assert!(!home.0.join("nowhere").exists());
}

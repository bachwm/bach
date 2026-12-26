use super::*;

const DISPLAY: &str = "wayland-7";

struct Place {
    root: PathBuf,
}

impl Place {
    fn new(name: &str) -> Place {
        let root =
            std::env::temp_dir().join(format!("bach-wm-usual-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let place = Place { root };
        fs::create_dir_all(place.root.join("run")).unwrap();
        place.starts_a_bach();
        place
    }

    fn starts_a_bach(&self) {
        let socket = self.root.join("run").join(DISPLAY);
        let _ = fs::remove_file(&socket);
        drop(std::os::unix::net::UnixListener::bind(socket).unwrap());
    }

    fn installs(&self, folder: &str, text: &str) -> PathBuf {
        let file = self.root.join(folder).join(FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }

    fn folders(&self) -> Vec<PathBuf> {
        ["first", "second"]
            .map(|name| self.root.join(name))
            .to_vec()
    }

    fn copy(&self) -> Copy {
        Copy::of_this_bach(Some(self.root.join("run").into()), Some(DISPLAY.into())).unwrap()
    }

    fn begins(&self) -> Option<String> {
        let (usual, notes) = for_the_session(Some(&self.copy()), &self.folders());
        assert_eq!(notes, Vec::<String>::new());
        usual.map(|usual| String::from_utf8(usual.bytes).unwrap())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_folders_are_those_of_the_session_or_the_usual_one() {
    let named = |text: &str| folders(Some(text.into()));
    assert_eq!(folders(None), [PathBuf::from("/etc/xdg")]);
    assert_eq!(named(""), [PathBuf::from("/etc/xdg")]);
    assert_eq!(named("/a:b:/c"), ["/a", "/c"].map(PathBuf::from));
}

#[test]
fn the_first_file_counts_whole_and_one_that_cannot_be_read_hides_the_next() {
    let place = Place::new("first");
    let folders = place.folders();
    assert_eq!(installed(&folders), Ok(None));
    let second = place.installs("second", "version 1\n");
    assert_eq!(installed(&folders).unwrap().unwrap().file, second);
    let first = place.installs("first", "version 1\ngaps inner=3\n");
    assert_eq!(installed(&folders).unwrap().unwrap().file, first);
    fs::remove_file(&first).unwrap();
    fs::create_dir(&first).unwrap();
    assert!(
        installed(&folders)
            .unwrap_err()
            .ends_with("it is not a file")
    );
}

#[test]
fn the_default_of_a_session_stays_until_another_bach_starts() {
    let place = Place::new("stays");
    let file = place.installs("first", "one\n\ntwo");
    assert_eq!(place.begins().unwrap(), "one\n\ntwo");
    fs::write(&file, "new").unwrap();
    assert_eq!(place.begins().unwrap(), "one\n\ntwo");
    fs::remove_file(&file).unwrap();
    assert_eq!(place.begins().unwrap(), "one\n\ntwo");
    let counts = that_counts(Some(&place.copy()), &place.folders());
    assert_eq!(counts.unwrap().unwrap().file, file);
    place.starts_a_bach();
    assert_eq!(that_counts(Some(&place.copy()), &place.folders()), Ok(None));
    assert_eq!(place.begins(), None);
}

#[test]
fn a_session_that_began_without_a_default_gets_none_from_an_update() {
    let place = Place::new("none");
    assert_eq!(place.begins(), None);
    place.installs("second", "version 1\n");
    assert_eq!(place.begins(), None);
    let left: Vec<_> = fs::read_dir(place.root.join("run")).unwrap().collect();
    assert_eq!(left.len(), 2, "{left:?}");
    place.starts_a_bach();
    assert_eq!(place.begins().unwrap(), "version 1\n");
}

#[test]
fn a_copy_that_is_torn_or_not_ours_does_not_count() {
    let place = Place::new("torn");
    place.installs("first", "version 1\n");
    let copy = place.copy();
    for torn in ["", "\n", "1 2 3 4\n/a\nversion 1\n", &copy.bach] {
        fs::write(&copy.file, torn).unwrap();
        assert_eq!(copy.read(), None, "{torn:?}");
    }
    assert_eq!(place.begins().unwrap(), "version 1\n");
}

#[test]
fn a_copy_that_cannot_be_written_is_said_and_the_default_counts() {
    let place = Place::new("full");
    place.installs("first", "version 1\n");
    let copy = place.copy();
    fs::create_dir(&copy.file).unwrap();
    let (usual, notes) = for_the_session(Some(&copy), &place.folders());
    assert_eq!(usual.unwrap().bytes, b"version 1\n");
    assert!(notes[0].contains("cannot be written"), "{notes:?}");
    assert_eq!(notes.len(), 1);
}

#[test]
fn own_settings_are_a_copy_where_bach_wm_looks_and_never_replace_a_file() {
    let place = Place::new("own");
    let file = place.installs("first", "version 1\ngaps inner=3\n");
    let usual = installed(&place.folders()).unwrap();
    let own = place.root.join("home/.config").join(FILE);
    let said = become_own(Some(&own), usual.as_ref()).unwrap();
    assert!(said.contains(file.to_str().unwrap()) && said.contains(own.to_str().unwrap()));
    assert_eq!(fs::read(&own).unwrap(), fs::read(&file).unwrap());
    fs::write(&own, "mine").unwrap();
    let why = become_own(Some(&own), usual.as_ref()).unwrap_err();
    assert!(
        why.ends_with("is there already and stays as it is"),
        "{why}"
    );
    assert_eq!(fs::read(&own).unwrap(), b"mine");
    fs::remove_file(&own).unwrap();
    std::os::unix::fs::symlink(place.root.join("nowhere"), &own).unwrap();
    assert!(become_own(Some(&own), usual.as_ref()).is_err());
    assert!(!place.root.join("nowhere").exists());
}

#[test]
fn a_file_saved_while_the_copy_is_made_stays_and_nothing_is_left_beside_it() {
    let place = Place::new("saved");
    let own = place.root.join("own.kdl");
    put_whole(&own, b"first").unwrap();
    assert_eq!(fs::read(&own).unwrap(), b"first");
    let again = put_whole(&own, b"second").unwrap_err();
    assert_eq!(again.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&own).unwrap(), b"first");
    let kdl = |entry: io::Result<fs::DirEntry>| {
        let name = entry.unwrap().file_name().into_string().unwrap();
        name.contains("kdl").then_some(name)
    };
    let left: Vec<_> = fs::read_dir(&place.root).unwrap().filter_map(kdl).collect();
    assert_eq!(left, ["own.kdl"]);
}

#[test]
fn a_file_with_the_name_of_the_copy_being_made_stays() {
    let place = Place::new("beside");
    let own = place.root.join("own.kdl");
    let beside = |number: u32| {
        place
            .root
            .join(format!("own.kdl.{}-{number}", std::process::id()))
    };
    fs::write(beside(0), b"mine").unwrap();
    put_whole(&own, b"copy").unwrap();
    assert_eq!(fs::read(&own).unwrap(), b"copy");
    assert!(!beside(1).exists());
    fs::remove_file(&own).unwrap();
    for number in 0..NAMES_TRIED {
        fs::write(beside(number), b"mine").unwrap();
    }
    assert!(put_whole(&own, b"copy").is_err());
    assert!(!own.exists());
    for number in 0..NAMES_TRIED {
        assert_eq!(fs::read(beside(number)).unwrap(), b"mine");
    }
}

#[test]
fn a_default_that_is_too_long_is_not_copied() {
    let place = Place::new("long");
    place.installs("first", &"x".repeat(bach_config::MAX_BYTES + 2));
    let own = place.root.join("home/.config").join(FILE);
    let (usual, _) = for_the_session(Some(&place.copy()), &place.folders());
    let kept = place.copy().read().unwrap();
    for usual in [usual, kept] {
        let why = become_own(Some(&own), usual.as_ref()).unwrap_err();
        assert!(why.contains("longer than a settings file may be"), "{why}");
    }
    assert!(!own.exists());
}

#[test]
fn without_a_default_nothing_is_made_and_the_template_is_named() {
    let place = Place::new("nothing");
    let own = place.root.join("home/.config").join(FILE);
    let why = become_own(Some(&own), None).unwrap_err();
    assert!(why.contains(TEMPLATE), "{why}");
    assert!(!place.root.join("home").exists());
    assert!(become_own(None, None).unwrap_err().contains("HOME"));
}

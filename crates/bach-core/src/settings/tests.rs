use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rustix::fs::{CWD, FileType, Mode, mknodat};

use std::time::Instant;

use super::*;

const SLOW_DISK: Duration = Duration::from_secs(60);

static NEXT: AtomicU32 = AtomicU32::new(0);

fn keep(paths: &Paths, accepted: &[u8]) -> io::Result<bool> {
    keep_copy(paths, accepted, || false).map(|kept| kept == Kept::Written)
}

struct Home {
    root: PathBuf,
    paths: Paths,
}

impl Home {
    fn new() -> Home {
        let root = std::env::temp_dir().join(format!(
            "bach-settings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("config/bach")).unwrap();
        let home = root.clone();
        let paths = paths(move |name| match name {
            "XDG_CONFIG_HOME" => Some(home.join("config").into_os_string()),
            "XDG_STATE_HOME" => Some(home.join("state").into_os_string()),
            _ => None,
        });
        Home { root, paths }
    }

    fn file(&self) -> PathBuf {
        self.root.join("config/bach/config.kdl")
    }

    fn kept(&self) -> PathBuf {
        self.root.join("state/bach/settings-that-worked")
    }

    fn write(&self, text: &str) {
        fs::write(self.file(), text).unwrap();
    }

    fn accept(&self, text: &str) -> Loaded {
        self.write(text);
        let loaded = load(&self.paths, false);
        assert_eq!(loaded.source, Source::File, "{:?}", loaded.notes);
        assert_eq!(loaded.trouble, None);
        keep(&self.paths, loaded.accepted.as_deref().unwrap()).unwrap();
        loaded
    }

    fn copy(&self) -> Option<Vec<u8>> {
        decoded(&fs::read(self.kept()).ok()?)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn var(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        pairs
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, value)| OsString::from(value))
    }
}

#[test]
fn the_file_and_the_kept_copy_are_found_the_xdg_way() {
    let both = paths(var(&[
        ("XDG_CONFIG_HOME", "/c"),
        ("XDG_STATE_HOME", "/s"),
        ("HOME", "/home/k"),
    ]));
    assert_eq!(both.file, Some(PathBuf::from("/c/bach/config.kdl")));
    assert_eq!(
        both.kept,
        Some(PathBuf::from("/s/bach/settings-that-worked"))
    );
    assert_eq!(
        both.kept_new,
        Some(PathBuf::from("/s/bach/settings-that-worked.new"))
    );
    assert_eq!(
        both.kept_lock,
        Some(PathBuf::from("/s/bach/settings-that-worked.lock"))
    );

    let home = paths(var(&[("HOME", "/home/k")]));
    assert_eq!(
        home.file,
        Some(PathBuf::from("/home/k/.config/bach/config.kdl"))
    );
    assert_eq!(
        home.kept,
        Some(PathBuf::from(
            "/home/k/.local/state/bach/settings-that-worked"
        ))
    );

    let relative = paths(var(&[
        ("XDG_CONFIG_HOME", "c"),
        ("XDG_STATE_HOME", ""),
        ("HOME", "/home/k"),
    ]));
    assert_eq!(relative, home);

    assert_eq!(paths(var(&[])), Paths::default());
    assert_eq!(paths(var(&[("HOME", "k")])), Paths::default());
}

#[test]
fn without_a_file_bach_uses_its_built_in_settings() {
    let home = Home::new();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(loaded.trouble, None);
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.accepted, None);
    assert_eq!(loaded.notes.len(), 1);
    assert!(loaded.notes[0].starts_with("there is no settings file at "));
    assert!(loaded.notes[0].ends_with("config/bach/config.kdl; using the built-in settings"));

    let nowhere = load(&Paths::default(), false);
    assert_eq!(nowhere.source, Source::BuiltIn);
    assert!(nowhere.notes[0].starts_with("neither XDG_CONFIG_HOME nor HOME"));
}

#[test]
fn only_a_broken_file_without_a_copy_leaves_open_whether_to_lock() {
    let home = Home::new();
    let knows = || load(&home.paths, false).knows_whether_to_lock();
    assert!(knows());
    home.write("version 1\nlock {\n");
    assert!(!knows());
    home.accept("version 1\ngrace-period-ms 4500\n");
    assert!(knows());
    home.write("version 1\nlock {\n");
    assert!(knows());
    fs::remove_file(home.kept()).unwrap();
    assert!(!knows());
}

#[test]
fn a_good_file_gives_its_settings() {
    let home = Home::new();
    home.write("version 1\ngrace-period-ms 4500\n");
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::File);
    assert_eq!(loaded.settings.grace_period_ms, Some(4_500));
    assert_eq!(
        loaded.accepted.as_deref(),
        Some("version 1\ngrace-period-ms 4500\n".as_bytes())
    );
    assert_eq!(
        loaded.notes,
        [format!("settings read from {}", home.file().display())]
    );
    assert!(!home.kept().exists());
}

#[test]
fn a_file_with_mistakes_and_nothing_kept_gives_the_built_in_settings_and_names_each_mistake() {
    let home = Home::new();
    home.write("version 1\ngrace-period-ms 99999\nsnap on\n");
    let loaded = load(&home.paths, false);
    let file = home.file();
    assert_eq!(loaded.source, Source::BuiltIn);
    assert!(matches!(loaded.trouble, Some(Trouble::Mistakes(n)) if n > 0));
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.accepted, None);
    assert_eq!(
        loaded.notes,
        [
            format!(
                "{}:2:17: `grace-period-ms` takes one whole number from 0 to 60000",
                file.display()
            ),
            format!("{}:3:1: Bach has no setting `snap`", file.display()),
            "no earlier settings that worked are kept; using the built-in settings".to_string(),
        ]
    );
    assert!(!home.kept().exists());
}

#[test]
fn a_file_with_many_mistakes_names_the_first_eight() {
    let home = Home::new();
    home.write(&format!("version 1\n{}", "snap on\n".repeat(20)));
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.notes.len(), 10);
    assert!(loaded.notes[8].starts_with("and 12 more mistakes in "));
}

#[test]
fn past_the_most_mistakes_the_reader_lists_the_count_of_the_rest_is_a_least() {
    let home = Home::new();
    home.write(&format!(
        "version 1\n{}",
        "snap on\n".repeat(MAX_ERRORS - 1)
    ));
    let loaded = load(&home.paths, false);
    assert!(
        loaded.notes[8].starts_with(&format!("and {} more mistakes in ", MAX_ERRORS - 9)),
        "{:?}",
        loaded.notes[8]
    );

    home.write(&format!(
        "version 1\n{}",
        "snap on\n".repeat(MAX_ERRORS + 8)
    ));
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.notes.len(), 10);
    assert!(
        loaded.notes[8].starts_with(&format!(
            "and at least {} more mistakes in ",
            MAX_ERRORS - 8
        )),
        "{:?}",
        loaded.notes[8]
    );
}

#[test]
fn a_file_with_mistakes_falls_back_to_the_last_settings_that_worked() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    let before = fs::read(home.kept()).unwrap();

    home.write("version 1\ngrace-period-ms soon\n");
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::Kept);
    assert!(matches!(loaded.trouble, Some(Trouble::Mistakes(n)) if n > 0));
    assert_eq!(loaded.settings.grace_period_ms, Some(4_500));
    assert_eq!(loaded.accepted, None);
    assert_eq!(loaded.notes.len(), 2);
    assert_eq!(loaded.notes[1], "using the last settings that worked");
    assert_eq!(fs::read(home.kept()).unwrap(), before);

    home.write("{ \"grace\": 1 }");
    assert_eq!(
        load(&home.paths, false).settings.grace_period_ms,
        Some(4_500)
    );
    home.write("");
    assert_eq!(
        load(&home.paths, false).settings.grace_period_ms,
        Some(4_500)
    );
    fs::write(home.file(), [0xFF, 0xFE, 0x00]).unwrap();
    assert_eq!(
        load(&home.paths, false).settings.grace_period_ms,
        Some(4_500)
    );
    assert_eq!(fs::read(home.kept()).unwrap(), before);
}

#[test]
fn a_deleted_file_means_the_built_in_settings_even_when_a_copy_is_kept() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    fs::remove_file(home.file()).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(loaded.trouble, None);
    assert_eq!(loaded.settings, Settings::default());
}

const PLAIN: [&str; 3] = [
    "version 1\ngrace-period-ms 4500\nlock {\n    program \"my-lock\"\n    contract \"plain\"\n}\n",
    "version 1\ngrace-period-ms 4500\nlock {\n    program \"my-lock\"\n    contract \"plain\"\n    fallback yes\n}\n",
    "version 1\ngrace-period-ms 4500\nlock {\n    program \"my-lock\"\n    contract \"plain\"\n}\nmouse {\n",
];

#[test]
fn a_start_with_a_plain_lock_program_begins_no_session_and_names_the_line() {
    for text in PLAIN {
        let home = Home::new();
        home.accept("version 1\ngrace-period-ms 4000\n");
        home.write(text);
        let loaded = load(&home.paths, false);
        let why = loaded.no_session.unwrap();
        let line = format!("{}:5:", home.file().display());
        assert!(why.starts_with(&line), "{why}");
        assert!(loaded.layouts.is_none() && loaded.changes.is_none());
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.accepted, None);
        assert_eq!(load(&home.paths, true).no_session, None);
    }
}

#[test]
fn a_start_with_a_plain_lock_program_in_the_kept_copy_begins_no_session_either() {
    for text in PLAIN {
        let home = Home::new();
        home.accept("version 1\n");
        keep(&home.paths, text.as_bytes()).unwrap();
        home.write("version 1\ngrace-period-ms soon\n");
        let why = load(&home.paths, false).no_session.unwrap();
        let line = "the copy of the last settings that worked:5:";
        assert!(why.starts_with(line), "{why}");
        home.write("version 1\n");
        assert_eq!(load(&home.paths, false).no_session, None);
    }
}

#[test]
fn a_file_from_before_with_a_guarded_lock_program_starts_as_it_did() {
    let home = Home::new();
    let text = PLAIN[0].replace("plain", "guarded 1");
    let loaded = home.accept(&text);
    assert_eq!(loaded.no_session, None);
    let program = loaded.settings.lock.block().unwrap().program.as_ref();
    assert_eq!(program.unwrap().program, "my-lock");
}

#[test]
fn safe_mode_reads_neither_the_file_nor_the_kept_copy_and_changes_neither() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    home.write("version 1\ngrace-period-ms 100\n");
    let before = fs::read(home.kept()).unwrap();
    let loaded = load(&home.paths, true);
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(loaded.trouble, None);
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.accepted, None);
    assert!(loaded.notes[0].starts_with("safe mode: "));
    assert_eq!(fs::read(home.kept()).unwrap(), before);

    let started = start(home.paths.clone(), true, PATIENCE, Later::default(), |_| {});
    assert_eq!(started.source, Source::BuiltIn);
    assert_eq!(started.trouble, None);
    assert_eq!(started.settings.window_manager, Manager::Nobody);
    let late = start(
        home.paths.clone(),
        true,
        Duration::ZERO,
        Later::default(),
        |_| {},
    );
    assert_eq!(late.settings.window_manager, Manager::Nobody);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(fs::read(home.kept()).unwrap(), before);
}

#[test]
fn a_file_that_is_too_large_is_refused_without_reading_all_of_it() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    let mut text = String::from("version 1\n");
    text.push_str(&"// filler\n".repeat(MAX_BYTES / 5));
    home.write(&text);
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::Kept);
    assert!(loaded.notes[0].ends_with(":1:1: the file is larger than 262144 bytes"));
    assert_eq!(
        bach_file::read(&home.file()).unwrap().unwrap().len(),
        MAX_BYTES + 1
    );
}

#[test]
fn a_settings_file_that_is_a_folder_a_pipe_or_a_device_is_refused_without_waiting() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");

    fs::remove_file(home.file()).unwrap();
    fs::create_dir(home.file()).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::Kept);
    assert!(
        loaded.notes[0].ends_with("cannot be read: it is not a file"),
        "{:?}",
        loaded.notes
    );

    fs::remove_dir(home.file()).unwrap();
    mknodat(
        CWD,
        home.file(),
        FileType::Fifo,
        Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    let loaded = start(
        home.paths.clone(),
        false,
        PATIENCE,
        Later::default(),
        |_| {},
    );
    assert_eq!(loaded.source, Source::Kept);
    assert!(
        loaded.notes[0].ends_with("it is not a file"),
        "{:?}",
        loaded.notes
    );

    fs::remove_file(home.file()).unwrap();
    std::os::unix::fs::symlink("/dev/zero", home.file()).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::Kept);
    assert!(
        loaded.notes[0].ends_with("it is not a file"),
        "{:?}",
        loaded.notes
    );

    fs::remove_file(home.file()).unwrap();
    std::os::unix::fs::symlink(home.root.join("config/elsewhere.kdl"), home.file()).unwrap();
    fs::write(
        home.root.join("config/elsewhere.kdl"),
        "version 1\ngrace-period-ms 7\n",
    )
    .unwrap();
    assert_eq!(load(&home.paths, false).settings.grace_period_ms, Some(7));
}

#[test]
fn the_kept_copy_holds_the_settings_running_now() {
    let home = Home::new();
    let first = "version 1\ngrace-period-ms 1\n";
    let second = "version 1\ngrace-period-ms 2\n";

    home.accept(first);
    assert_eq!(home.copy(), Some(first.into()));
    assert_eq!(
        fs::metadata(home.kept()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(home.root.join("state/bach"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );

    home.accept(second);
    assert_eq!(home.copy(), Some(second.into()));
    assert!(
        !home
            .root
            .join("state/bach/settings-that-worked.new")
            .exists()
    );
}

#[test]
fn accepting_the_same_settings_again_writes_nothing() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 1\n");
    home.accept("version 1\ngrace-period-ms 2\n");
    let before = fs::read(home.kept()).unwrap();
    let written = fs::metadata(home.kept()).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        keep(&home.paths, b"version 1\ngrace-period-ms 2\n").ok(),
        Some(false)
    );
    home.accept("version 1\ngrace-period-ms 2\n");
    assert_eq!(fs::read(home.kept()).unwrap(), before);
    assert_eq!(
        fs::metadata(home.kept()).unwrap().modified().unwrap(),
        written
    );
}

#[test]
fn a_kept_copy_that_is_cut_short_or_damaged_is_not_used() {
    let settings = b"version 1\ngrace-period-ms 4500\n";
    let record = encoded(settings);
    assert_eq!(decoded(&record), Some(settings.to_vec()));
    assert_eq!(decoded(&encoded(b"")), Some(Vec::new()));
    for length in 0..record.len() {
        assert_eq!(decoded(&record[..length]), None, "cut to {length} bytes");
    }
    for at in 0..record.len() {
        for bit in 0..8 {
            let mut damaged = record.clone();
            damaged[at] ^= 1 << bit;
            assert_eq!(decoded(&damaged), None, "bit {bit} of byte {at}");
        }
    }
    let mut longer = record.clone();
    longer.push(b'\n');
    assert_eq!(decoded(&longer), None);
    assert_eq!(decoded(&encoded(&vec![b' '; MAX_BYTES + 1])), None);
}

#[test]
fn a_kept_copy_with_more_bytes_than_a_settings_file_may_have_is_not_used() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    home.write("version 1\ngrace-period-ms soon\n");
    assert_eq!(load(&home.paths, false).source, Source::Kept);

    let mut long = encoded(b"version 1\ngrace-period-ms 4500\n");
    long.resize(KEPT_BYTES + 1, b' ');
    fs::write(home.kept(), &long).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(
        loaded.notes.last().unwrap(),
        "no earlier settings that worked are kept; using the built-in settings"
    );
}

#[test]
fn a_damaged_or_wrong_kept_copy_means_the_built_in_settings() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 4500\n");
    home.write("version 1\ngrace-period-ms soon\n");
    let good = fs::read(home.kept()).unwrap();

    let mut cut = good.clone();
    cut.truncate(good.len() - 3);
    let mut flipped = good.clone();
    let last = flipped.len() - 2;
    flipped[last] ^= 1;
    let stale = encoded(b"version 7\nfuture-setting on\n");
    let huge = vec![b'x'; KEPT_BYTES + 10];
    for bad in [cut, flipped, stale, huge, Vec::new(), b"nonsense".to_vec()] {
        fs::write(home.kept(), &bad).unwrap();
        let loaded = load(&home.paths, false);
        assert_eq!(loaded.source, Source::BuiltIn);
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(
            loaded.notes.last().unwrap(),
            "no earlier settings that worked are kept; using the built-in settings"
        );
        assert_eq!(fs::read(home.kept()).unwrap(), bad);
    }

    fs::remove_file(home.kept()).unwrap();
    fs::create_dir(home.kept()).unwrap();
    assert_eq!(load(&home.paths, false).source, Source::BuiltIn);
}

#[test]
fn a_good_file_replaces_a_damaged_kept_copy() {
    let home = Home::new();
    fs::create_dir_all(home.root.join("state/bach")).unwrap();
    fs::write(home.kept(), b"nonsense").unwrap();
    fs::write(
        home.root.join("state/bach/settings-that-worked.new"),
        b"left over",
    )
    .unwrap();
    home.accept("version 1\ngrace-period-ms 9\n");
    assert_eq!(
        home.copy(),
        Some(b"version 1\ngrace-period-ms 9\n".to_vec())
    );
    assert!(
        !home
            .root
            .join("state/bach/settings-that-worked.new")
            .exists()
    );
}

#[test]
fn a_file_left_where_the_copy_is_prepared_is_never_written_through() {
    let home = Home::new();
    let folder = home.root.join("state/bach");
    fs::create_dir_all(&folder).unwrap();
    let staging = folder.join("settings-that-worked.new");
    let settings = "version 1\ngrace-period-ms 9\n";
    home.write(settings);
    std::os::unix::fs::symlink(home.file(), &staging).unwrap();
    home.accept(settings);
    assert_eq!(fs::read_to_string(home.file()).unwrap(), settings);
    assert!(fs::symlink_metadata(&staging).is_err());
    assert_eq!(home.copy().unwrap(), settings.as_bytes());

    fs::write(&staging, b"left over, readable by all").unwrap();
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o644)).unwrap();
    let next = "version 1\ngrace-period-ms 10\n";
    home.accept(next);
    assert_eq!(home.copy().unwrap(), next.as_bytes());
    assert_eq!(
        fs::metadata(home.kept()).unwrap().permissions().mode() & 0o777,
        0o600
    );

    fs::create_dir(&staging).unwrap();
    assert!(keep(&home.paths, b"version 1\n").is_err());
    assert_eq!(home.copy().unwrap(), next.as_bytes());
    assert!(staging.is_dir());
}

#[test]
fn a_lock_that_is_a_link_is_refused_and_what_it_points_at_is_left_alone() {
    let home = Home::new();
    let folder = home.root.join("state/bach");
    fs::create_dir_all(&folder).unwrap();
    home.write("version 1\n");
    std::os::unix::fs::symlink(home.file(), folder.join("settings-that-worked.lock")).unwrap();
    assert!(keep(&home.paths, b"version 1\n").is_err());
    assert_eq!(fs::read_to_string(home.file()).unwrap(), "version 1\n");
    assert_eq!(home.copy(), None);
}

#[test]
fn a_link_where_the_copy_belongs_is_neither_followed_nor_replaced() {
    let home = Home::new();
    let elsewhere = home.root.join("elsewhere");
    fs::create_dir_all(home.kept().parent().unwrap()).unwrap();

    std::os::unix::fs::symlink(&elsewhere, home.kept()).unwrap();
    let refused = keep(&home.paths, b"version 1\n").unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("a link sits where the file belongs")
    );
    assert!(
        fs::symlink_metadata(home.kept())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!elsewhere.exists());

    let copy = encoded(b"version 1\ngrace-period-ms 4000\n");
    fs::write(&elsewhere, &copy).unwrap();
    home.write("version 1\ngrace-period-ms nonsense\n");
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(
        loaded.notes.last().map(String::as_str),
        Some(
            "a link sits where the copy of the last settings that worked belongs, and Bach does not follow it; using the built-in settings"
        )
    );
    assert!(keep(&home.paths, b"version 1\n").is_err());
    assert!(
        fs::symlink_metadata(home.kept())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&elsewhere).unwrap(), copy);
}

#[test]
fn keeping_a_copy_waits_for_another_bach_that_is_keeping_its_own() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 1\n");
    let lock = File::open(home.root.join("state/bach/settings-that-worked.lock")).unwrap();
    lock.lock().unwrap();
    let paths = home.paths.clone();
    let (tell, done) = mpsc::channel();
    let waiting = std::thread::spawn(move || {
        tell.send(keep(&paths, b"version 1\ngrace-period-ms 2\n").ok())
            .unwrap();
    });
    assert!(done.recv_timeout(Duration::from_millis(200)).is_err());
    assert_eq!(home.copy().unwrap(), b"version 1\ngrace-period-ms 1\n");
    lock.unlock().unwrap();
    assert_eq!(done.recv_timeout(PATIENCE).unwrap(), Some(true));
    waiting.join().unwrap();
    assert_eq!(
        home.copy(),
        Some(b"version 1\ngrace-period-ms 2\n".to_vec())
    );
}

#[test]
fn several_at_once_leave_a_whole_copy_at_every_moment() {
    let home = Home::new();
    home.accept("version 1\ngrace-period-ms 0\n");
    let texts: Vec<String> = (1..=4)
        .map(|writer| format!("version 1\ngrace-period-ms {writer}\n"))
        .collect();
    let writing = Arc::new(AtomicBool::new(true));
    let reader = {
        let kept = home.kept();
        let writing = Arc::clone(&writing);
        std::thread::spawn(move || {
            let mut reads = 0;
            while writing.load(Ordering::SeqCst) {
                let record = fs::read(&kept).unwrap();
                assert!(decoded(&record).is_some(), "a torn copy was seen");
                reads += 1;
            }
            reads
        })
    };
    let writers: Vec<_> = texts
        .iter()
        .cloned()
        .map(|text| {
            let paths = home.paths.clone();
            std::thread::spawn(move || {
                for _ in 0..25 {
                    keep(&paths, text.as_bytes()).unwrap();
                    keep(&paths, b"version 1\n").unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    writing.store(false, Ordering::SeqCst);
    assert!(reader.join().unwrap() > 0);
    assert_eq!(home.copy().unwrap(), b"version 1\n");
    assert!(
        !home
            .root
            .join("state/bach/settings-that-worked.new")
            .exists()
    );
}

#[test]
fn a_copy_that_cannot_be_written_is_an_error_and_changes_nothing() {
    let home = Home::new();
    fs::write(
        home.root.join("state"),
        b"a file where the folder should be",
    )
    .unwrap();
    assert!(keep(&home.paths, b"version 1\n").is_err());

    let started = {
        home.write("version 1\ngrace-period-ms 8\n");
        start(
            home.paths.clone(),
            false,
            PATIENCE,
            Later::default(),
            |_| {},
        )
    };
    assert_eq!(started.source, Source::File);
    assert_eq!(started.settings.grace_period_ms, Some(8));
}

#[test]
fn starting_reads_the_file_and_then_keeps_a_copy_of_it() {
    let home = Home::new();
    home.write("version 1\ngrace-period-ms 4500\n");
    let loaded = start(
        home.paths.clone(),
        false,
        PATIENCE,
        Later::default(),
        |_| {},
    );
    assert_eq!(loaded.source, Source::File);
    assert_eq!(loaded.settings.grace_period_ms, Some(4_500));
    for _ in 0..6000 {
        if home.copy().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        home.copy(),
        Some(b"version 1\ngrace-period-ms 4500\n".to_vec())
    );

    home.write("version 1\ngrace-period-ms 4500 4600\n");
    let fallen = start(
        home.paths.clone(),
        false,
        PATIENCE,
        Later::default(),
        |_| {},
    );
    assert_eq!(fallen.source, Source::Kept);
    assert_eq!(fallen.settings.grace_period_ms, Some(4_500));
}

#[test]
fn who_only_reads_the_settings_keeps_no_copy() {
    let home = Home::new();
    home.write("version 1\ngrace-period-ms 4500\n");
    let loaded = only_read(home.paths.clone(), PATIENCE);
    assert_eq!(loaded.source, Source::File);
    assert_eq!(loaded.settings.grace_period_ms, Some(4_500));
    assert!(loaded.accepted.is_none());
    assert_eq!(home.copy(), None);
}

#[test]
fn settings_that_come_too_late_are_not_used_and_not_kept() {
    let kept = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&kept);
    let loaded = start_with(
        || {
            std::thread::sleep(Duration::from_millis(300));
            Loaded {
                no_session: None,
                settings: Settings {
                    grace_period_ms: Some(1),
                    ..Settings::default()
                },
                source: Source::File,
                notes: Vec::new(),
                layouts: None,
                changes: None,
                trouble: None,
                seen: Some(Ok(None)),
                accepted: Some(b"version 1\ngrace-period-ms 1\n".to_vec()),
            }
        },
        move |_| {
            seen.store(true, Ordering::SeqCst);
            Ok(Kept::Written)
        },
        |_| {},
        Duration::from_millis(30),
        PATIENCE,
    );
    assert_eq!(loaded.source, Source::BuiltIn);
    assert_eq!(loaded.trouble, Some(Trouble::NotRead));
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(
        loaded.notes,
        [
            "the settings were not read within 0 seconds; using the built-in settings",
            "where the screens sat was not read either; it is not used, and the file is left as it is in this run"
        ]
    );
    assert_eq!(loaded.layouts, None);
    std::thread::sleep(Duration::from_millis(600));
    assert!(!kept.load(Ordering::SeqCst));
}

#[test]
fn settings_that_come_in_time_are_kept_once() {
    let (tell, told) = mpsc::channel();
    let (say, said) = mpsc::channel();
    let loaded = start_with(
        || Loaded {
            no_session: None,
            settings: Settings {
                grace_period_ms: Some(1),
                ..Settings::default()
            },
            source: Source::File,
            notes: Vec::new(),
            layouts: None,
            changes: None,
            trouble: None,
            seen: Some(Ok(None)),
            accepted: Some(b"one".to_vec()),
        },
        move |bytes| {
            tell.send(bytes.to_vec()).unwrap();
            Ok(Kept::Written)
        },
        move |note| say.send(note).unwrap(),
        PATIENCE,
        PATIENCE,
    );
    assert_eq!(loaded.settings.grace_period_ms, Some(1));
    assert_eq!(told.recv_timeout(PATIENCE).unwrap(), b"one");
    assert!(told.recv_timeout(Duration::from_millis(100)).is_err());
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());
}

fn accepted(bytes: &[u8]) -> Loaded {
    Loaded {
        no_session: None,
        settings: Settings {
            grace_period_ms: Some(1),
            ..Settings::default()
        },
        source: Source::File,
        notes: Vec::new(),
        layouts: None,
        changes: None,
        trouble: None,
        seen: Some(Ok(None)),
        accepted: Some(bytes.to_vec()),
    }
}

#[test]
fn a_copy_that_is_not_written_in_time_is_reported_without_waiting_for_it() {
    let (say, said) = mpsc::channel();
    let (let_go, held) = mpsc::channel::<()>();
    let asked = Instant::now();
    let loaded = start_with(
        || accepted(b"one"),
        move |_| {
            let _ = held.recv();
            Ok(Kept::Written)
        },
        move |note| say.send(note).unwrap(),
        PATIENCE,
        Duration::from_millis(50),
    );
    assert_eq!(loaded.settings.grace_period_ms, Some(1));
    assert!(asked.elapsed() < PATIENCE);
    assert_eq!(
        said.recv_timeout(PATIENCE).unwrap(),
        "the copy of the settings that worked is not written after 0 seconds; until it is, a mistake in the settings file brings back older settings"
    );
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());
    let_go.send(()).unwrap();
    assert_eq!(
        said.recv_timeout(PATIENCE).unwrap(),
        "the copy of the settings that worked is written now"
    );
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn a_copy_that_cannot_be_written_is_reported_also_when_that_shows_late() {
    let (say, said) = mpsc::channel();
    start_with(
        || accepted(b"one"),
        |_| Err(io::Error::other("the disk is full")),
        move |note| say.send(note).unwrap(),
        PATIENCE,
        PATIENCE,
    );
    assert_eq!(
        said.recv_timeout(PATIENCE).unwrap(),
        "cannot keep a copy of the settings that worked: the disk is full"
    );
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());

    let (say, said) = mpsc::channel();
    let (let_go, held) = mpsc::channel::<()>();
    start_with(
        || accepted(b"one"),
        move |_| {
            let _ = held.recv();
            Err(io::Error::other("the disk is full"))
        },
        move |note| say.send(note).unwrap(),
        PATIENCE,
        Duration::from_millis(50),
    );
    assert!(
        said.recv_timeout(PATIENCE)
            .unwrap()
            .starts_with("the copy of the settings that worked is not written after 0 seconds")
    );
    let_go.send(()).unwrap();
    assert_eq!(
        said.recv_timeout(PATIENCE).unwrap(),
        "cannot keep a copy of the settings that worked: the disk is full"
    );
    assert!(said.recv_timeout(Duration::from_millis(100)).is_err());
}

#[test]
fn settings_that_cannot_be_kept_anywhere_are_used_and_that_is_reported() {
    let home = Home::new();
    home.write("version 1\ngrace-period-ms 8\n");
    let only_the_file = Paths {
        file: home.paths.file.clone(),
        ..Paths::default()
    };
    let config = home.root.join("config").into_os_string();
    assert_eq!(
        paths(move |name| (name == "XDG_CONFIG_HOME").then(|| config.clone())),
        only_the_file
    );
    let (say, said) = mpsc::channel();
    let to_keep = only_the_file.clone();
    let loaded = start_with(
        move || load(&only_the_file, false),
        move |bytes| keep_copy(&to_keep, bytes, || false),
        move |note| say.send(note).unwrap(),
        PATIENCE,
        PATIENCE,
    );
    assert_eq!(loaded.source, Source::File);
    assert_eq!(loaded.settings.grace_period_ms, Some(8));
    assert_eq!(
        said.recv_timeout(PATIENCE).unwrap(),
        "cannot keep a copy of the settings that worked: neither XDG_STATE_HOME nor HOME names a folder to keep it in"
    );
    assert!(!home.root.join("state").exists());
}

fn one_screen() -> Vec<Arrangement> {
    use bach_model::{Connected, Member, Point, Port, Size};
    vec![Arrangement {
        members: vec![Member {
            monitor: Connected {
                key: None,
                port: Port {
                    card: "card".to_string(),
                    kind: 10,
                    number: 1,
                    chain: Vec::new(),
                },
            },
            at: Point { x: 0, y: 0 },
            size: Size {
                width: 1920,
                height: 1080,
            },
        }],
    }]
}

#[test]
fn where_the_screens_sat_is_read_with_the_settings() {
    let home = Home::new();
    let layouts = home.paths.layouts.clone().unwrap();
    assert_eq!(layouts, home.root.join("state/bach/layouts"));
    assert_eq!(
        home.paths.layouts_new.clone().unwrap(),
        home.root.join("state/bach/layouts.new")
    );
    assert_eq!(
        home.paths.layouts_lock.clone().unwrap(),
        home.root.join("state/bach/layouts.lock")
    );
    assert_eq!(load(&home.paths, false).layouts, Some(Vec::new()));

    fs::create_dir_all(layouts.parent().unwrap()).unwrap();
    fs::write(&layouts, remembered::encode(&one_screen())).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.layouts, Some(one_screen()));
    assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
}

#[test]
fn a_damaged_memory_is_started_afresh_and_one_that_cannot_be_read_is_left_alone() {
    let home = Home::new();
    let layouts = home.paths.layouts.clone().unwrap();
    fs::create_dir_all(layouts.parent().unwrap()).unwrap();

    fs::write(&layouts, b"bach layouts, format 9\n").unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.layouts, Some(Vec::new()));
    let said = loaded.notes.last().unwrap();
    assert!(
        said.contains("it is damaged or of another format"),
        "{said}"
    );
    assert!(said.ends_with("starting without it"), "{said}");

    fs::remove_file(&layouts).unwrap();
    fs::create_dir(&layouts).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.layouts, None);
    let said = loaded.notes.last().unwrap();
    assert!(said.contains(&layouts.display().to_string()), "{said}");
    assert!(
        said.ends_with("leaving the file as it is in this run"),
        "{said}"
    );

    fs::remove_dir(&layouts).unwrap();
    std::os::unix::fs::symlink(home.root.join("not-there"), &layouts).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.layouts, None);
    let said = loaded.notes.last().unwrap();
    assert!(said.contains("it is a link, not a file"), "{said}");
    assert!(
        fs::symlink_metadata(&layouts)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn the_changes_kept_with_bachctl_are_read_with_the_settings_except_in_safe_mode() {
    let home = Home::new();
    let changes = home.paths.changes.clone().unwrap();
    assert_eq!(changes, home.root.join("state/bach/kept-changes"));
    assert_eq!(
        home.paths.changes_new.clone().unwrap(),
        home.root.join("state/bach/kept-changes.new")
    );
    assert_eq!(
        home.paths.changes_lock.clone().unwrap(),
        home.root.join("state/bach/kept-changes.lock")
    );
    assert_eq!(
        load(&home.paths, false).changes,
        Some(crate::kept::Kept::default())
    );

    let kept = crate::kept::Kept {
        without: vec![("CMN-1417".to_string(), bach_model::Setting::Off(true))],
        ..Default::default()
    };
    fs::create_dir_all(changes.parent().unwrap()).unwrap();
    fs::write(&changes, crate::kept::encode(&kept)).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.changes, Some(kept));
    assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
    assert_eq!(load(&home.paths, true).changes, None);

    fs::write(&changes, b"nonsense").unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.changes, Some(crate::kept::Kept::default()));
    let said = loaded.notes.last().unwrap();
    assert!(said.ends_with("starting without them"), "{said}");

    fs::remove_file(&changes).unwrap();
    fs::create_dir(&changes).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.changes, None);
    let said = loaded.notes.last().unwrap();
    assert!(
        said.ends_with("leaving the file as it is in this run"),
        "{said}"
    );
}

#[test]
fn safe_mode_and_a_home_without_a_state_folder_have_no_memory_to_write() {
    let home = Home::new();
    let layouts = home.paths.layouts.clone().unwrap();
    fs::create_dir_all(layouts.parent().unwrap()).unwrap();
    fs::write(&layouts, remembered::encode(&one_screen())).unwrap();
    assert_eq!(load(&home.paths, true).layouts, None);
    let nowhere = Paths {
        file: home.paths.file.clone(),
        ..Paths::default()
    };
    assert_eq!(load(&nowhere, false).layouts, None);
}

#[test]
fn blocks_for_monitors_become_what_is_wished_for_each_name() {
    let home = Home::new();
    home.write(
        "version 1\noutput \"left\" { scale 1.5 }\noutput \"right\" { turned right }\noutput \"both\" { scale 3; turned upside-down }\noutput \"none\" { }\noutput \"flipped\" { turned left; flipped yes }\noutput \"unflipped\" { flipped no }\n",
    );
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.source, Source::File);
    let wish = |name: &str, scale: Option<u32>, turn| Wish {
        name: name.to_string(),
        scale: scale.and_then(Scale::new),
        turn,
        mirror: None,
        mode: None,
        position: None,
        off: None,
        flipped: None,
    };
    assert_eq!(
        wishes(&loaded.settings),
        vec![
            wish("left", Some(180), None),
            wish("right", None, Some(Turn::Right)),
            wish("both", Some(360), Some(Turn::UpsideDown)),
            wish("none", None, None),
            Wish {
                flipped: Some(true),
                ..wish("flipped", None, Some(Turn::Left))
            },
            Wish {
                flipped: Some(false),
                ..wish("unflipped", None, None)
            },
        ]
    );
    home.write("version 1\noutput \"left\" { turned left }\n");
    assert_eq!(
        wishes(&load(&home.paths, false).settings),
        vec![wish("left", None, Some(Turn::Left))]
    );
    home.write(
        "version 1\n\n// longer than the built-in 3000\ngrace-period-ms 6000\n\noutput \"port:Virtual-2\" { scale 1.5 }\noutput \"port:Virtual-3\" { turned right }\n",
    );
    assert_eq!(
        wishes(&load(&home.paths, false).settings),
        vec![
            wish("port:Virtual-2", Some(180), None),
            wish("port:Virtual-3", None, Some(Turn::Right))
        ]
    );
    home.write(
        "version 1\nname \"big\" \"A\" \"B\"\nname \"tv\" \"T\"\noutput \"big\" { scale 1.5 }\noutput \"C\" { turned left }\noutput \"tv\" { mirror \"big\" }\n",
    );
    assert_eq!(
        wishes(&load(&home.paths, false).settings),
        vec![
            wish("A", Some(180), None),
            wish("B", Some(180), None),
            wish("C", None, Some(Turn::Left)),
            Wish {
                mirror: Some("big".to_string()),
                ..wish("T", None, None)
            },
        ],
        "a block for a name is a block for each monitor it stands for"
    );
    assert_eq!(wishes(&Settings::default()), Vec::new());
    assert_eq!(wishes(&load(&home.paths, true).settings), Vec::new());
}

#[test]
fn a_mirror_line_becomes_the_wish_to_mirror_that_monitor() {
    let home = Home::new();
    let file = "version 1\noutput \"projector\" { mirror \"laptop\"; turned upside-down }\noutput \"laptop\" { scale 1.5 }\n";
    let loaded = home.accept(file);
    assert_eq!(
        wishes(&loaded.settings),
        vec![
            Wish {
                name: "projector".to_string(),
                scale: None,
                turn: Some(Turn::UpsideDown),
                mirror: Some("laptop".to_string()),
                mode: None,
                position: None,
                off: None,
                flipped: None,
            },
            Wish {
                name: "laptop".to_string(),
                scale: Scale::new(180),
                turn: None,
                mirror: None,
                mode: None,
                position: None,
                off: None,
                flipped: None,
            },
        ]
    );
    assert_eq!(home.copy(), Some(file.as_bytes().to_vec()));
    assert_eq!(wishes(&load(&home.paths, true).settings), Vec::new());
    home.write("version 1\noutput \"a\" { mirror \"a\" }\n");
    let refused = load(&home.paths, false);
    assert_eq!(refused.source, Source::Kept);
    assert_eq!(refused.trouble, Some(Trouble::Mistakes(1)));
    assert_eq!(
        wishes(&refused.settings)[0].mirror.as_deref(),
        Some("laptop")
    );
}

#[test]
fn every_scale_the_settings_file_may_name_is_a_scale_of_the_model() {
    for (text, in_120ths) in bach_config::SCALES {
        let settings = Settings {
            outputs: vec![bach_config::Output {
                name: "a".to_string(),
                scale_120: Some(in_120ths),
                turned: None,
                mirror: None,
                mode: None,
                position: None,
                screen: None,
                flipped: None,
            }],
            ..Settings::default()
        };
        let wished = wishes(&settings);
        assert_eq!(
            wished[0].scale.map(Scale::in_120ths),
            Some(in_120ths),
            "{text}"
        );
    }
}

#[test]
fn a_mode_a_position_and_the_switch_become_wishes_for_that_monitor() {
    let read = |text: &str| bach_config::read(text.as_bytes()).unwrap();
    let wished = wishes(&read(
        "version 1\noutput \"a\" { mode \"2560x1440@143.912\"; position x=-1920 y=360 }\noutput \"b\" { mode \"1280x720\"; screen off }\noutput \"c\" { screen on }\n",
    ));
    let plain = |name: &str| Wish {
        name: name.to_string(),
        scale: None,
        turn: None,
        mirror: None,
        mode: None,
        position: None,
        off: None,
        flipped: None,
    };
    assert_eq!(
        wished,
        vec![
            Wish {
                mode: Some(Wanted {
                    width: 2560,
                    height: 1440,
                    refresh_mhz: Some(143_912),
                }),
                position: Some(Point { x: -1920, y: 360 }),
                ..plain("a")
            },
            Wish {
                mode: Some(Wanted {
                    width: 1280,
                    height: 720,
                    refresh_mhz: None,
                }),
                off: Some(true),
                ..plain("b")
            },
            Wish {
                off: Some(false),
                ..plain("c")
            },
        ]
    );
}

#[test]
fn the_black_box_is_told_which_settings_were_used_where_they_came_from_and_why() {
    let mut loaded = Loaded::built_in("unknown setting private-project-name".to_string());
    loaded.settings = Settings {
        grace_period_ms: Some(500),
        names: vec![bach_config::Name {
            name: "private-given-name".to_string(),
            monitors: vec!["private-named-monitor".to_string()],
        }],
        profiles: vec![bach_config::Profile {
            name: "private-profile-name".to_string(),
            outputs: vec![bach_config::Output {
                name: "private-profile-monitor".to_string(),
                scale_120: Some(240),
                turned: None,
                mirror: None,
                mode: None,
                position: None,
                screen: None,
                flipped: None,
            }],
            main_screen: vec!["private-profile-monitor".to_string()],
        }],
        main_screen: vec!["private-main-monitor".to_string()],
        outputs: vec![
            bach_config::Output {
                name: "private-monitor-name".to_string(),
                scale_120: Some(180),
                turned: None,
                mirror: None,
                mode: None,
                position: None,
                screen: None,
                flipped: None,
            },
            bach_config::Output {
                name: "another-private-name".to_string(),
                scale_120: None,
                turned: Some(bach_config::Turned::Right),
                mirror: Some("private-monitor-name".to_string()),
                mode: None,
                position: None,
                screen: None,
                flipped: None,
            },
            bach_config::Output {
                name: "a-third-private-name".to_string(),
                scale_120: None,
                turned: None,
                mirror: Some("a-private-name-without-a-block".to_string()),
                mode: None,
                position: None,
                screen: None,
                flipped: None,
            },
            bach_config::Output {
                name: "a-fourth-private-name".to_string(),
                scale_120: None,
                turned: None,
                mirror: None,
                mode: Some(bach_config::Mode {
                    width: 2560,
                    height: 1440,
                    refresh_mhz: Some(143_912),
                }),
                position: Some(bach_config::Position { x: 2560, y: -360 }),
                screen: Some(bach_config::Switch::Off),
                flipped: None,
            },
        ],
        keyboard: None,
        touchpad: None,
        mouse: None,
        tablet: None,
        drawing_card: None,
        x11_apps: None,
        lid_closed_panel: None,
        lid_closed_on_battery: None,
        lid_closed_on_charger: Some(bach_config::LidClosed::StayAwake),
        lid_closed_with_monitors: None,
        power_button: Some(bach_config::PowerButton::Ask),
        under_load: Some(bach_config::UnderLoad::KeepAll),
        screens_off_after_minutes: None,
        screens_off_on_battery_after_minutes: None,
        window_manager: Manager::Named(bach_config::Command {
            program: "/home/private-user/wm".to_string(),
            args: vec!["--private-flag".to_string()],
        }),
        emergency_terminal: Some(bach_config::Command {
            program: "private-terminal".to_string(),
            args: Vec::new(),
        }),
        lock: Locking::With(bach_config::Lock {
            program: Some(bach_config::Command {
                program: "private-lock".to_string(),
                args: vec!["--private-flag".to_string()],
            }),
            key: bach_config::LOCK_KEY,
            after_minutes: None,
            held_off_by: Some(bach_config::HeldOffBy::Nothing),
            restarts: Some(3),
            console_keys: Some(false),
            show_on_login: true,
        }),
    };
    loaded.source = Source::Kept;
    let told = loaded.told(false);
    assert_eq!(
        told,
        [
            (
                "settings",
                "Settings { grace_period_ms: Some(500), outputs without their names: [{ scale_120: Some(180), turned: None, picture: Own, mode: None, position: None, screen: None }, { scale_120: None, turned: Some(Right), picture: Mirrored, mode: None, position: None, screen: None }, { scale_120: None, turned: None, picture: Mirrored, mode: None, position: None, screen: None }, { scale_120: None, turned: None, picture: Own, mode: Some(Mode { width: 2560, height: 1440, refresh_mhz: Some(143912) }), position: Some(Position { x: 2560, y: -360 }), screen: Some(Off) }], profiles without their names: [[{ scale_120: Some(240), turned: None, picture: Own, mode: None, position: None, screen: None }]], names given: 1, monitors in main-screen: 1, lock without its program: { after_minutes: None, held_off_by: Some(Nothing), restarts: Some(3), console_keys: Some(false), show_on_login: true }, lid_closed_on_charger: StayAwake, power_button: Ask, under_load: KeepAll } from Kept; 0 remembered sets of screens; 1 notes while loading, printed only"
                    .to_string()
            ),
        ]
    );
    assert!(!format!("{told:?}").contains("private-project-name"));
    assert!(!format!("{told:?}").contains("private-monitor-name"));
    assert!(!format!("{told:?}").contains("another-private-name"));
    assert!(!format!("{told:?}").contains("private-given-name"));
    assert!(!format!("{told:?}").contains("private-named-monitor"));
    assert!(!format!("{told:?}").contains("private-main-monitor"));
    assert!(!format!("{told:?}").contains("private-name"));
    assert!(!format!("{told:?}").contains("private-user"));
    assert!(!format!("{told:?}").contains("private-flag"));
    assert!(!format!("{told:?}").contains("private-terminal"));
    assert!(!format!("{told:?}").contains("private-lock"));
    let safe = Loaded::built_in("safe mode".to_string()).told(true);
    assert!(safe[0].1.contains("from BuiltIn in safe mode"), "{safe:?}");
    assert!(
        safe[0].1.starts_with(
            "Settings { grace_period_ms: None, outputs without their names: [] } from"
        ),
        "{safe:?}"
    );
}

#[test]
fn the_start_remembers_what_it_saw_at_the_path_for_the_watcher() {
    let home = Home::new();
    assert_eq!(load(&home.paths, false).seen, Some(Ok(None)));

    let good = "version 1\ngrace-period-ms 4000\n";
    home.write(good);
    assert_eq!(
        load(&home.paths, false).seen,
        Some(Ok(Some(good.as_bytes().to_vec())))
    );

    let broken = "version 1\ngrace-period-ms \"long\"\n";
    home.write(broken);
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.trouble, Some(Trouble::Mistakes(1)));
    assert_eq!(loaded.seen, Some(Ok(Some(broken.as_bytes().to_vec()))));

    fs::remove_file(home.file()).unwrap();
    fs::create_dir(home.file()).unwrap();
    let loaded = load(&home.paths, false);
    assert_eq!(loaded.trouble, Some(Trouble::Unreadable));
    assert!(matches!(loaded.seen, Some(Err(_))), "{:?}", loaded.seen);

    let late = Loaded::unread("too late".to_string());
    assert_eq!(late.seen, None);
}

#[test]
fn what_the_black_box_is_told_of_a_reload_holds_no_name() {
    let settings = bach_config::read(
        b"version 1\noutput \"DEL-U2720Q-7K3\" { screen off; mirror \"BOE-0A1B\" }\noutput \"BOE-0A1B\" { flipped yes }\n",
    )
    .unwrap();
    let told = read_again_told(&settings);
    assert_eq!(
        told,
        "Settings { grace_period_ms: None, outputs without their names: [{ scale_120: None, turned: None, picture: Mirrored, mode: None, position: None, screen: Some(Off) }, { scale_120: None, turned: None, picture: Own, mode: None, position: None, screen: None, flipped: true }] } from File, read again"
    );
    assert!(!told.contains("DEL") && !told.contains("BOE"));
    assert_eq!(
        not_taken_told(Trouble::Mistakes(3)),
        "read again and not taken: Mistakes(3); the settings stay as they are"
    );
    assert_eq!(
        not_taken_told(Trouble::Gone),
        "read again and not taken: Gone; the settings stay as they are"
    );
}

#[test]
fn after_a_save_that_is_not_taken_the_file_is_no_longer_what_runs() {
    assert_eq!(running_after(Source::File), Source::Kept);
    assert_eq!(running_after(Source::Kept), Source::Kept);
    assert_eq!(running_after(Source::BuiltIn), Source::BuiltIn);
}

const FIRST: &[u8] = b"version 1\ngrace-period-ms 4000\n";
const SECOND: &[u8] = b"version 1\ngrace-period-ms 5000\n";
const THIRD: &[u8] = b"version 1\ngrace-period-ms 6000\n";
const FOURTH: &[u8] = b"version 1\ngrace-period-ms 7000\n";

fn started_with_the_first(home: &Home) -> Copies {
    home.accept(std::str::from_utf8(FIRST).unwrap());
    Copies::start(&home.paths, Later::default(), |_| {}).unwrap()
}

fn the_lock(home: &Home) -> File {
    let lock = File::open(home.root.join("state/bach/settings-that-worked.lock")).unwrap();
    lock.lock().unwrap();
    lock
}

#[test]
fn a_file_that_is_read_again_is_kept() {
    let home = Home::new();
    let copies = started_with_the_first(&home);
    copies.accepted(SECOND.to_vec());
    assert!(copies.finish(SLOW_DISK));
    assert_eq!(home.copy().unwrap(), SECOND);
}

#[test]
fn of_the_saves_taken_while_a_write_waits_the_last_is_kept() {
    let home = Home::new();
    let copies = started_with_the_first(&home);
    let lock = the_lock(&home);
    copies.accepted(SECOND.to_vec());
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(home.copy().unwrap(), FIRST, "the write waits");
    copies.accepted(THIRD.to_vec());
    copies.accepted(FOURTH.to_vec());
    lock.unlock().unwrap();
    assert!(copies.finish(SLOW_DISK));
    assert_eq!(home.copy().unwrap(), FOURTH);
}

#[test]
fn the_copy_of_the_start_never_overwrites_the_copy_of_a_later_save() {
    let home = Home::new();
    let later = Later::default();
    assert_eq!(
        keep_copy(&home.paths, FIRST, || later.load(Ordering::Acquire)).ok(),
        Some(Kept::Written)
    );
    assert_eq!(home.copy().unwrap(), FIRST);

    let home = Home::new();
    let later = Later::default();
    let copies = Copies::start(&home.paths, later.clone(), |_| {}).unwrap();
    copies.accepted(SECOND.to_vec());
    assert!(copies.finish(SLOW_DISK));
    assert_eq!(home.copy().unwrap(), SECOND);
    assert_eq!(
        keep_copy(&home.paths, FIRST, || later.load(Ordering::Acquire)).ok(),
        Some(Kept::Overtaken)
    );
    assert_eq!(home.copy().unwrap(), SECOND);
}

#[test]
fn the_copy_of_the_start_and_of_a_later_save_end_in_the_order_they_were_taken() {
    for _ in 0..8 {
        let home = Home::new();
        fs::create_dir_all(home.root.join("state/bach")).unwrap();
        home.accept("version 1\n");
        let lock = the_lock(&home);
        let later = Later::default();
        let (paths, flag) = (home.paths.clone(), later.clone());
        let start = std::thread::spawn(move || {
            keep_copy(&paths, FIRST, || flag.load(Ordering::Acquire)).ok()
        });
        let copies = Copies::start(&home.paths, later, |_| {}).unwrap();
        copies.accepted(SECOND.to_vec());
        std::thread::sleep(Duration::from_millis(50));
        lock.unlock().unwrap();
        assert!(copies.finish(SLOW_DISK));
        assert!(start.join().unwrap().is_some());
        assert_eq!(home.copy().unwrap(), SECOND);
    }
}

#[test]
fn a_copy_that_waits_is_reported_while_bach_runs_and_again_when_it_is_written() {
    let home = Home::new();
    home.accept(std::str::from_utf8(FIRST).unwrap());
    let (say, said) = mpsc::channel();
    let paths = home.paths.clone();
    let copies = Copies::with(
        Later::default(),
        move |settings| keep_copy(&paths, settings, || false),
        move |note| say.send(note).unwrap(),
        Duration::from_millis(100),
    )
    .unwrap();
    let lock = the_lock(&home);
    copies.accepted(SECOND.to_vec());
    let waiting = said.recv_timeout(SLOW_DISK).unwrap();
    assert!(waiting.starts_with(NOT_KEPT_YET), "{waiting}");
    assert_eq!(home.copy().unwrap(), FIRST, "it still waits");
    assert!(said.recv_timeout(Duration::from_millis(300)).is_err());
    lock.unlock().unwrap();
    assert_eq!(
        said.recv_timeout(SLOW_DISK).unwrap(),
        "the copy of the settings that worked is written now"
    );
    assert!(copies.finish(SLOW_DISK));
    assert_eq!(home.copy().unwrap(), SECOND);
}

#[test]
fn a_copy_of_the_start_that_a_later_save_overtook_is_not_said_to_be_written() {
    let home = Home::new();
    home.accept(std::str::from_utf8(SECOND).unwrap());
    let before = home.copy();
    let lock = the_lock(&home);
    let later = Later::default();
    let (say, said) = mpsc::channel();
    let (paths, flag) = (home.paths.clone(), later.clone());
    let start = std::thread::spawn(move || {
        keep_watched(
            FIRST.to_vec(),
            move |bytes: &Vec<u8>| keep_copy(&paths, bytes, || flag.load(Ordering::Acquire)),
            move |note| say.send(note).unwrap(),
            Duration::from_millis(100),
        );
    });
    let waiting = said.recv_timeout(SLOW_DISK).unwrap();
    assert!(waiting.starts_with(NOT_KEPT_YET), "{waiting}");
    later.store(true, Ordering::Release);
    lock.unlock().unwrap();
    start.join().unwrap();
    assert_eq!(said.try_recv().ok(), None, "nothing of it was written");
    assert_eq!(home.copy(), before);
}

#[test]
fn a_copy_that_was_there_already_is_said_to_be_written_when_it_was_late() {
    let home = Home::new();
    home.accept(std::str::from_utf8(FIRST).unwrap());
    let before = home.copy();
    let lock = the_lock(&home);
    let (say, said) = mpsc::channel();
    let paths = home.paths.clone();
    let start = std::thread::spawn(move || {
        keep_watched(
            FIRST.to_vec(),
            move |bytes: &Vec<u8>| keep_copy(&paths, bytes, || false),
            move |note| say.send(note).unwrap(),
            Duration::from_millis(100),
        );
    });
    let waiting = said.recv_timeout(SLOW_DISK).unwrap();
    assert!(waiting.starts_with(NOT_KEPT_YET), "{waiting}");
    lock.unlock().unwrap();
    start.join().unwrap();
    assert_eq!(
        said.try_recv().ok().as_deref(),
        Some("the copy of the settings that worked is written now")
    );
    assert_eq!(home.copy(), before);
}

#[test]
fn the_end_waits_neither_for_a_copy_that_hangs_nor_for_a_reader_that_stopped() {
    let home = Home::new();
    home.accept(std::str::from_utf8(FIRST).unwrap());
    let (reach, reached) = mpsc::channel();
    let (open, opened) = mpsc::channel::<()>();
    let (print, printed) = mpsc::channel();
    let says = crate::says::Says::with(8, move |_, line| {
        let _ = reach.send(());
        let _ = opened.recv();
        print.send(line.to_string()).map_err(io::Error::other)
    });
    says.line("the reader stops here");
    reached.recv_timeout(SLOW_DISK).unwrap();
    let (said, paths) = (says.clone(), home.paths.clone());
    let (warn, warned) = mpsc::channel();
    let copies = Copies::with(
        Later::default(),
        move |settings| keep_copy(&paths, settings, || false),
        move |note| {
            said.line(&note);
            let _ = warn.send(());
        },
        Duration::from_millis(50),
    )
    .unwrap();
    let lock = the_lock(&home);
    copies.accepted(SECOND.to_vec());
    warned.recv_timeout(SLOW_DISK).unwrap();

    let before = Instant::now();
    assert!(!copies.finish(Duration::from_millis(100)));
    assert!(!says.finish(Duration::from_millis(100)));
    assert!(before.elapsed() < Duration::from_secs(2));
    assert_eq!(printed.try_recv().ok(), None);

    drop(open);
    lock.unlock().unwrap();
    assert!(copies.finish(SLOW_DISK));
    assert!(says.finish(SLOW_DISK));
    assert_eq!(home.copy().unwrap(), SECOND);
    let lines: Vec<String> = printed.try_iter().collect();
    assert!(lines.len() >= 3, "{lines:?}");
    assert_eq!(lines[0], "the reader stops here");
    assert!(lines[1].starts_with(NOT_KEPT_YET), "{lines:?}");
    assert_eq!(lines[2], COPY_NOT_KEPT_IN_TIME);
}

#[test]
fn a_copy_that_cannot_be_written_is_reported_while_bach_runs() {
    let home = Home::new();
    let (say, said) = mpsc::channel();
    let copies = Copies::with(
        Later::default(),
        |_| Err(io::Error::other("the disk is full")),
        move |note| say.send(note).unwrap(),
        Duration::from_secs(5),
    )
    .unwrap();
    copies.accepted(SECOND.to_vec());
    assert_eq!(
        said.recv_timeout(SLOW_DISK).unwrap(),
        "cannot keep a copy of the settings that worked: the disk is full"
    );
    assert!(copies.finish(SLOW_DISK));
    assert_eq!(home.copy(), None);
}

#[test]
fn the_template_says_example_wherever_no_test_holds_it_to_what_bach_does() {
    let (mut example, mut in_text) = (false, false);
    let mut held = Vec::new();
    for line in TEMPLATE.lines() {
        let text = line.starts_with("//");
        if text {
            example = (example && in_text) || line.contains("Example");
        } else if let (Some(node), false) = (line.strip_prefix("/-"), example) {
            held.extend(node.split(' ').next());
        }
        in_text = text;
    }
    assert_eq!(
        held,
        [
            "window-manager",
            "x11-apps",
            "keyboard",
            "touchpad",
            "drawing-card",
            "grace-period-ms",
            "lid-closed-panel",
            "screens-off-after-minutes",
            "under-load",
            "lid-closed-on-battery",
            "lid-closed-on-charger",
            "lid-closed-with-monitors",
            "power-button",
            "lock",
        ]
    );
    assert_eq!(template().grace_period_ms, Some(bach_model::GRACE));
    assert_eq!(
        template().window_manager.command(),
        Manager::Usual.command()
    );
}

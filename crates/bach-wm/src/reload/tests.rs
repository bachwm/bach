use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

use super::*;

const WAIT: Duration = Duration::from_secs(10);

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bach-wm-reload-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn source(path: &Path) -> Source {
    let (_, _, source) = Source::begin(Some(path.to_path_buf()), None, vec!["foot".to_string()]);
    source.unwrap()
}

fn gaps(read: Option<Read>) -> Option<i32> {
    read?.settings.map(|settings| settings.gaps_inner)
}

fn save(path: &Path, text: &str) {
    let beside = path.with_extension("new");
    let _ = std::fs::write(&beside, text);
    let _ = std::fs::rename(&beside, path);
}

#[test]
fn a_saved_file_is_read_once_it_stands_still_and_only_once() {
    let dir = scratch("saved");
    let path = dir.join("wm.kdl");
    save(&path, "version 1\ngaps inner=1\n");
    let mut source = source(&path);
    assert_eq!(source.look(), None);
    save(&path, "version 1\ngaps inner=2\n");
    assert_eq!(source.look(), None);
    save(&path, "version 1\ngaps inner=33\n");
    assert_eq!(source.look(), None);
    assert_eq!(gaps(source.look()), Some(33));
    assert_eq!(source.look(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_broken_save_and_a_file_that_goes_give_no_settings_and_say_why() {
    let dir = scratch("broken");
    let path = dir.join("wm.kdl");
    save(&path, "version 1\n");
    let mut source = source(&path);
    save(&path, "version 1\ngaps inner=900\n");
    source.look();
    let read = source.look().unwrap_or(Read {
        settings: None,
        how: How::Read,
        notes: Vec::new(),
    });
    assert_eq!(read.settings, None);
    let kept = How::Refused {
        kept: true,
        problems: read.notes[..1].to_vec(),
    };
    assert_eq!(read.how, kept);
    assert_eq!(read.notes.len(), 2);
    assert!(read.notes[0].contains("wm.kdl:2:"), "{:?}", read.notes);
    assert!(read.notes[1].ends_with(KEEPS), "{:?}", read.notes);
    let _ = std::fs::remove_file(&path);
    source.look();
    let read = source.look();
    let read = read.map(|read| (read.settings, read.how, read.notes.len()));
    assert_eq!(read, Some((None, How::Gone, 1)));
    save(&path, "version 1\ngaps inner=3\n");
    source.look();
    assert_eq!(gaps(source.look()), Some(3));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_default_counts_until_there_is_an_own_file_and_again_when_that_is_gone() {
    let dir = scratch("default");
    let path = dir.join("wm.kdl");
    let usual = |text: &str| Usual {
        file: PathBuf::from("/etc/xdg/bach/wm.kdl"),
        bytes: text.as_bytes().to_vec(),
    };
    let begin = |text: &str| Source::begin(Some(path.clone()), Some(usual(text)), Vec::new());
    let (settings, standing, fine) = begin("version 1\ngaps inner=4\n");
    assert_eq!((settings.gaps_inner, standing.how), (4, How::Usual));
    let (_, standing, broken) = begin("version 1\ngaps inner=900\n");
    assert_eq!(standing.usual, None);
    let (mut fine, mut broken) = (fine.unwrap(), broken.unwrap());
    assert_eq!(fine.look(), None);
    save(&path, "version 1\ngaps inner=6\n");
    fine.look();
    broken.look();
    assert_eq!(gaps(fine.look()), Some(6));
    assert_eq!(gaps(broken.look()), Some(6));
    let _ = std::fs::remove_file(&path);
    fine.look();
    broken.look();
    let read = fine.look().unwrap();
    assert_eq!((read.how.clone(), gaps(Some(read))), (How::Usual, Some(4)));
    let read = broken.look().unwrap();
    assert_eq!((read.settings, read.how), (None, How::Gone));
    assert!(
        read.notes[0].starts_with("/etc/xdg/bach/wm.kdl:2:"),
        "{:?}",
        read.notes
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_refused_save_does_not_change_which_file_counts() {
    let dir = scratch("counts");
    let path = dir.join("wm.kdl");
    let file = PathBuf::from("/etc/xdg/bach/wm.kdl");
    let usual = Usual {
        file: file.clone(),
        bytes: b"version 1\n".to_vec(),
    };
    let (_, standing, source) = Source::begin(Some(path.clone()), Some(usual), Vec::new());
    assert_eq!(standing.usual.as_ref(), Some(&file));
    let mut source = source.unwrap();
    let mut saves = |text: &str| {
        save(&path, text);
        source.look();
        let how = source.look().unwrap().how;
        source.standing(how).usual
    };
    assert_eq!(saves("version 1\ngaps inner=900\n"), Some(file));
    assert_eq!(saves("version 1\ngaps inner=6\n"), None);
    assert_eq!(saves("version 1\ngaps inner=901\n"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pipe_in_the_files_place_is_not_waited_for() {
    let dir = scratch("pipe");
    let path = dir.join("wm.kdl");
    save(&path, "version 1\n");
    let mut source = source(&path);
    let _ = std::fs::remove_file(&path);
    let made = std::process::Command::new("mkfifo").arg(&path).status();
    assert!(made.is_ok_and(|status| status.success()));
    let (looked, looks) = channel();
    std::thread::spawn(move || {
        source.look();
        let read = source.look();
        let _ = looked.send((source, read));
    });
    let Ok((mut source, read)) = looks.recv_timeout(WAIT) else {
        panic!("the reader waits for the pipe");
    };
    assert_eq!(
        read.map(|read| (read.settings, read.notes.len())),
        Some((None, 2))
    );
    save(&path, "version 1\ngaps inner=8\n");
    assert_eq!(source.look(), None);
    assert_eq!(gaps(source.look()), Some(8));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_theme_is_told_with_its_colours() {
    let dir = scratch("theme");
    let home = dir.clone();
    let theme =
        Followed::named(move |name| (name == "XDG_CONFIG_HOME").then(|| home.clone().into()));
    let (wakes, woken) = channel();
    let wake = move || wakes.send(()).unwrap_or(());
    let watcher = Watcher::new(None, Some(theme), wake).unwrap();
    std::fs::create_dir_all(dir.join("bach")).unwrap();
    save(&dir.join("bach/theme.kdl"), "version 1\nmode light\n");
    assert_eq!(woken.recv_timeout(WAIT), Ok(()));
    let news = watcher.news();
    assert_eq!(news.colours, Some(bach_theme::BUILT_IN.light));
    assert_eq!((news.settings, news.standing), (None, None));
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_thread_hands_over_the_latest_settings_and_ends_with_the_watcher() {
    let dir = scratch("thread");
    let path = dir.join("wm.kdl");
    let (woke, woken) = channel();
    let watcher = Watcher::new(Some(source(&path)), None, move || {
        let _ = woke.send(());
    });
    let Ok(watcher) = watcher else {
        panic!("no thread");
    };
    assert_eq!(watcher.news(), News::default());
    save(&path, "version 1\ngaps inner=4\n");
    assert_eq!(woken.recv_timeout(WAIT), Ok(()));
    let news = watcher.news().settings.map(|settings| settings.gaps_inner);
    assert_eq!(news, Some(4));
    assert_eq!(watcher.news(), News::default());
    drop(watcher);
    assert_eq!(
        woken.recv_timeout(WAIT),
        Err(RecvTimeoutError::Disconnected)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

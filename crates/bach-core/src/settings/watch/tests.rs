use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use super::*;

static NEXT: AtomicU32 = AtomicU32::new(0);

const GOOD: &str = "version 1\ngrace-period-ms 4000\n";
const OTHER: &str = "version 1\ngrace-period-ms 5000\n";
const BROKEN: &str = "version 1\ngrace-period-ms \"long\"\n";

const PATIENCE: Duration = Duration::from_secs(60);
const SOON: Duration = Duration::from_millis(20);
const NEVER: Duration = Duration::from_secs(3600);

struct Folder {
    root: PathBuf,
}

impl Folder {
    fn new() -> Folder {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-watch-{}-{number}", std::process::id());
        let root = std::env::temp_dir().join(name);
        fs::create_dir_all(&root).unwrap();
        Folder { root }
    }

    fn file(&self) -> PathBuf {
        self.root.join("config.kdl")
    }

    fn looks(&self) -> [Saved; 2] {
        LOCK_LOOKS.map(|name| Saved::new(self.root.join(name)))
    }

    fn save(&self, text: &str) {
        let new = self.root.join("config.kdl.new");
        fs::write(&new, text).unwrap();
        fs::rename(new, self.file()).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn holds(text: &str) -> Read {
    Ok(Some(text.as_bytes().to_vec()))
}

fn taken_grace(taken: &Taken) -> Option<u64> {
    match taken {
        Taken::Accepted { settings, .. } => settings.grace_period_ms,
        _ => panic!("not taken: {taken:?}"),
    }
}

fn why(taken: Taken) -> Trouble {
    match taken {
        Taken::Kept { trouble } => trouble,
        _ => panic!("taken: {taken:?}"),
    }
}

struct Watcher {
    asks: Asking,
    said: mpsc::Receiver<String>,
    told: mpsc::Receiver<Taken>,
    thread: JoinHandle<()>,
}

impl Watcher {
    fn new(saved: Saved, looks: [Saved; 2], every: Duration) -> Self {
        let (asks, asked) = sync_channel(1);
        let (say, said) = mpsc::channel();
        let (tell, told) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let says = |note: &str| say.send(note.to_owned()).unwrap();
            watch(saved, looks, (&asked, every), says, |taken| {
                tell.send(taken).is_ok()
            });
        });
        Self {
            asks: Asking(asks),
            said,
            told,
            thread,
        }
    }

    fn hears(&self) -> Taken {
        self.told.recv_timeout(PATIENCE).unwrap()
    }

    fn notes(&self) -> Vec<String> {
        self.said.try_iter().collect()
    }
}

#[test]
fn what_is_read_is_taken_with_its_bytes_or_told_with_its_reason() {
    let path = Path::new("/a/config.kdl");
    let (notes, taken) = news(path, &holds(OTHER), "read again from");
    assert_eq!(notes, ["read again from /a/config.kdl"]);
    assert_eq!(taken_grace(&taken), Some(5000));
    let Taken::Accepted { bytes, .. } = taken else {
        panic!()
    };
    assert_eq!(bytes, OTHER.as_bytes());

    let (notes, taken) = news(path, &holds(BROKEN), "read again from");
    assert_eq!(why(taken), Trouble::Mistakes(1));
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].starts_with("/a/config.kdl:2:"), "{notes:?}");
    assert_eq!(
        notes[1],
        "the settings file was not taken; Bach goes on with the settings it has"
    );

    let (notes, taken) = news(path, &Ok(None), "read again from");
    assert_eq!(why(taken), Trouble::Gone);
    assert_eq!(
        notes,
        ["the settings file /a/config.kdl is gone; Bach goes on with the settings it has"]
    );

    let unread = Err("/a/config.kdl: cannot be read: it is not a file".to_owned());
    let (notes, taken) = news(path, &unread, "read again from");
    assert_eq!(why(taken), Trouble::Unreadable);
    assert_eq!(
        notes,
        ["/a/config.kdl: cannot be read: it is not a file; Bach goes on with the settings it has"]
    );
}

#[test]
fn each_save_is_told_once_and_the_watcher_ends_when_nobody_listens() {
    let folder = Folder::new();
    folder.save(OTHER);
    let watcher = Watcher::new(
        Saved::known(folder.file(), holds(GOOD)),
        folder.looks(),
        SOON,
    );
    assert_eq!(taken_grace(&watcher.hears()), Some(5000), "saved before");
    let shown = folder.file().display().to_string();
    assert_eq!(
        watcher.notes(),
        [format!("settings read again from {shown}")]
    );

    folder.save(BROKEN);
    assert_eq!(why(watcher.hears()), Trouble::Mistakes(1));
    assert_eq!(watcher.notes().len(), 2, "said before it is handed over");

    fs::remove_file(folder.file()).unwrap();
    assert_eq!(why(watcher.hears()), Trouble::Gone);

    folder.save(GOOD);
    assert_eq!(taken_grace(&watcher.hears()), Some(4000));
    std::thread::sleep(SOON * 10);
    assert!(watcher.told.try_recv().is_err(), "nothing changed");

    drop(watcher.told);
    folder.save(OTHER);
    watcher.thread.join().unwrap();
}

#[test]
fn a_saved_theme_or_lock_wallpaper_is_told_once_and_leaves_the_settings_alone() {
    let folder = Folder::new();
    folder.save(GOOD);
    let watcher = Watcher::new(Saved::new(folder.file()), folder.looks(), SOON);
    for name in ["theme.kdl", "lock.kdl"] {
        fs::write(folder.root.join(name), "version 1\n").unwrap();
        assert_eq!(watcher.hears(), Taken::LockLooks);
    }
    std::thread::sleep(SOON * 10);
    assert!(watcher.told.try_recv().is_err(), "nothing changed");
    assert_eq!(watcher.notes(), [""; 0]);
}

#[test]
fn what_the_start_did_not_read_is_looked_at_and_not_taken() {
    let folder = Folder::new();
    folder.save(GOOD);
    let (say, _said) = mpsc::channel::<String>();
    let (tell, told) = mpsc::channel();
    let asks = start(
        folder.file(),
        None,
        move |note| say.send(note.to_owned()).unwrap(),
        move |taken| tell.send(taken).is_ok(),
    )
    .unwrap();
    std::thread::sleep(LOOKS_EVERY * 3);
    assert!(told.try_recv().is_err());
    folder.save(OTHER);
    assert_eq!(
        taken_grace(&told.recv_timeout(PATIENCE).unwrap()),
        Some(5000)
    );
    drop(asks);
    assert_eq!(
        told.recv_timeout(PATIENCE),
        Err(RecvTimeoutError::Disconnected),
        "the watcher ends with the one who asks"
    );
}

#[test]
fn a_watcher_that_is_asked_reads_at_once_whether_the_file_changed_or_not() {
    let folder = Folder::new();
    let missing = Saved::known(folder.file(), Ok(None));
    let watcher = Watcher::new(missing, folder.looks(), NEVER);
    assert!(watcher.asks.ask());
    let said = watcher.said.recv_timeout(PATIENCE).unwrap();
    assert!(said.contains("there is no settings file at"), "{said}");

    folder.save(GOOD);
    for _ in 0..2 {
        assert!(watcher.asks.ask());
        assert_eq!(taken_grace(&watcher.hears()), Some(4000));
        let shown = folder.file().display().to_string();
        assert_eq!(
            watcher.notes(),
            [format!(
                "settings read again as bachctl asked, from {shown}"
            )]
        );
    }
    folder.save(BROKEN);
    assert!(watcher.asks.ask());
    assert_eq!(why(watcher.hears()), Trouble::Mistakes(1));
    fs::remove_file(folder.file()).unwrap();
    assert!(watcher.asks.ask());
    assert_eq!(why(watcher.hears()), Trouble::Gone);
}

#[test]
fn asking_twice_before_the_watcher_wakes_is_asking_once() {
    let (asks, asked) = sync_channel(1);
    let asks = Asking(asks);
    assert!(asks.ask() && asks.ask());
    assert_eq!(asked.try_iter().count(), 1);
    drop(asked);
    assert!(!asks.ask(), "nobody reads the file any more");
}

#[test]
fn saves_are_taken_while_nobody_reads_what_bach_says() {
    let folder = Folder::new();
    folder.save(GOOD);
    let (reach, reached) = mpsc::channel();
    let (open, opened) = mpsc::channel::<()>();
    let (print, printed) = mpsc::channel();
    let says = crate::says::Says::with(1, move |_, line| {
        let _ = reach.send(());
        let _ = opened.recv();
        print.send(line.to_string()).map_err(std::io::Error::other)
    });
    says.line("the reader stops here");
    reached.recv_timeout(PATIENCE).unwrap();
    let (tell, told) = mpsc::channel();
    let said = says.clone();
    let _asks = start(
        folder.file(),
        Some(holds(GOOD)),
        move |note| said.line(note),
        move |taken| tell.send(taken).is_ok(),
    )
    .unwrap();
    folder.save(BROKEN);
    let taken = told.recv_timeout(PATIENCE).unwrap();
    assert_eq!(why(taken), Trouble::Mistakes(1));
    folder.save(OTHER);
    let taken = told.recv_timeout(PATIENCE).unwrap();
    assert_eq!(taken_grace(&taken), Some(5000));
    assert_eq!(printed.try_recv().ok(), None, "the reader still stands");
    drop(open);
    assert!(says.finish(Duration::from_secs(5)));
    let lines: Vec<String> = printed.try_iter().collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "the reader stops here");
    assert!(lines[1].ends_with("was not read in time"), "{lines:?}");
}

#[test]
fn a_save_with_a_plain_lock_program_is_not_taken_and_says_which_line_to_change() {
    let path = Path::new("/a/config.kdl");
    for fallback in ["", "    fallback yes\n"] {
        let text = format!(
            "version 1\nlock {{\n    program \"my-lock\"\n    contract \"plain\"\n{fallback}}}\n"
        );
        let (notes, taken) = news(path, &holds(&text), "read again from");
        let mistakes = 1 + usize::from(!fallback.is_empty());
        assert_eq!(why(taken), Trouble::Mistakes(mistakes), "{notes:?}");
        assert!(notes[0].starts_with("/a/config.kdl:4:"), "{notes:?}");
    }
}

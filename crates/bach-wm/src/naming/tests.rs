use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

use bach_wm_model::state::{WindowState, WorkspaceState};

use super::*;
use crate::watch::Board;

const WAIT: Duration = Duration::from_secs(10);

fn names() -> (Names, Arc<AtomicUsize>) {
    let woken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&woken);
    let wake = move || {
        count.fetch_add(1, Ordering::SeqCst);
    };
    (Names::new(wake), woken)
}

fn window(app_id: &str, workspace: u32) -> WindowState {
    WindowState {
        app_id: app_id.to_string(),
        title: "a\ttitle\\n\r\nof two\r".to_string(),
        workspace: Some(workspace),
        focused: app_id == "vim",
        fake_fullscreen: app_id == "vim",
        ..WindowState::default()
    }
}

fn state(app_ids: &[&str]) -> State {
    let mut windows: Vec<WindowState> = app_ids.iter().map(|app_id| window(app_id, 2)).collect();
    windows.push(WindowState {
        behind: Some(7),
        ..window("hidden", 2)
    });
    windows.push(WindowState {
        workspace: None,
        ..window("away", 2)
    });
    State {
        windows,
        workspaces: [1, 2]
            .map(|number| WorkspaceState {
                number,
                focused: number == 2,
                ..WorkspaceState::default()
            })
            .to_vec(),
        ..State::default()
    }
}

fn news(names: &Names) -> Given {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(news) = names.news() {
            return news;
        }
        assert!(Instant::now() < until, "no names came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn given(list: &[(u32, &str)]) -> Given {
    let names = list
        .iter()
        .map(|(number, name)| (*number, name.to_string()));
    names.collect()
}

fn socket(name: &str) -> (PathBuf, UnixListener) {
    let path = std::env::temp_dir().join(format!("bach-names-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    (path, listener)
}

fn serves(listener: &UnixListener, naming: Naming) -> JoinHandle<()> {
    let (mut stream, _) = listener.accept().unwrap();
    let mut asked = [0; 7];
    stream.read_exact(&mut asked).unwrap();
    assert_eq!(&asked, b"names\0\0");
    std::thread::spawn(move || naming.tells(&stream))
}

fn called(
    path: PathBuf,
    name: impl FnMut(Vec<Room>) -> Given + Send + 'static,
) -> Receiver<Result<(), String>> {
    let (tells, told) = sync_channel(1);
    std::thread::spawn(move || tells.send(name_all(&path, || {}, name)));
    told
}

#[test]
fn a_program_names_the_workspaces_after_each_change_until_bach_wm_ends() {
    let (wakes, woken) = sync_channel(8);
    let names = Names::new(move || wakes.send(()).unwrap());
    let board = Board::default();
    let naming = names.naming(|| board.watch(Vec::new(), state(&["vim"])));
    let (path, listener) = socket("after-each");
    let (saw, seen) = sync_channel(8);
    let ended = called(path.clone(), move |rooms| {
        let apps: Vec<String> = rooms[1]
            .windows
            .iter()
            .map(|one| one.app_id.clone())
            .collect();
        saw.send(rooms).unwrap();
        Given::from([(2, apps.join("+"))])
    });
    let served = serves(&listener, naming.unwrap());
    assert_eq!(news(&names), given(&[(2, "vim")]));
    let rooms = seen.recv_timeout(WAIT).unwrap();
    let vim = Tenant {
        focused: true,
        fullscreen: true,
        app_id: "vim".to_string(),
        title: "a\ttitle\\n\r\nof two\r".to_string(),
    };
    let empty = Room {
        number: 1,
        ..Room::default()
    };
    let full = Room {
        number: 2,
        focused: true,
        windows: vec![vim],
    };
    assert_eq!(rooms, [empty, full]);
    board.post(|| state(&["vim", "web"]));
    assert_eq!(news(&names), given(&[(2, "vim+web")]));
    assert_eq!(names.news(), None);
    for _ in 0..2 {
        woken.recv_timeout(WAIT).unwrap();
    }
    assert!(woken.try_recv().is_err());
    drop(board);
    let ended = ended.recv_timeout(WAIT).unwrap();
    assert_eq!(ended, Err("bach-wm ended".to_string()));
    served.join().unwrap();
    woken.recv_timeout(WAIT).unwrap();
    assert_eq!(names.news(), Some(Given::new()));
    let _ = std::fs::remove_file(path);
}

#[test]
fn the_names_go_with_the_program_and_another_may_come() {
    let (names, _) = names();
    let board = Board::default();
    let watch = || board.watch(Vec::new(), state(&["vim"]));
    let naming = names.naming(watch).unwrap();
    let refused = names.naming(watch).err();
    assert_eq!(
        refused.as_deref(),
        Some("another program names the workspaces already")
    );
    let (ours, theirs) = UnixStream::pair().unwrap();
    let served = std::thread::spawn(move || naming.tells(&theirs));
    (&ours).write_all(b"name 1 one\n").unwrap();
    (&ours).write_all(b"name 2 two words\n\n").unwrap();
    assert_eq!(news(&names), given(&[(1, "one"), (2, "two words")]));
    drop(ours);
    served.join().unwrap();
    assert_eq!(news(&names), Given::new());
    assert!(names.naming(watch).is_ok());
}

#[test]
fn an_answer_that_is_no_names_ends_the_naming() {
    let long = format!("name 1 {}\n\n", "x".repeat(65)).into_bytes();
    let endless = vec![b'x'; MAX_NAMES + 1];
    let mut one_too_many = b"name 1 12345678\n".repeat(MAX_NAMES / 16);
    assert_eq!(one_too_many.len(), MAX_NAMES);
    one_too_many.push(b'\n');
    let bad: [&[u8]; 7] = [
        b"hello\n\n",
        b"name 0 x\n\n",
        b"name 257 x\n\n",
        b"name 1 \xff\n\n",
        &long,
        &endless,
        &one_too_many,
    ];
    for said in bad {
        let (names, woken) = names();
        let board = Board::default();
        let naming = names.naming(|| board.watch(Vec::new(), state(&[])));
        let naming = naming.unwrap();
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (tells, told) = sync_channel(1);
        std::thread::spawn(move || {
            naming.tells(&theirs);
            drop(naming);
            tells.send(()).unwrap();
        });
        let _ = (&ours).write_all(said);
        told.recv_timeout(WAIT).unwrap();
        assert_eq!(names.news(), None);
        assert_eq!(woken.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn no_names_and_names_that_bach_would_refuse_are_an_answer_too() {
    assert_eq!(names_in(b"\n"), Some(Given::new()));
    let names = given(&[(1, " \n "), (2, "a\nname 3 b"), (4, &"é".repeat(60))]);
    let written = names_written(&names);
    let read = names_in(written.as_bytes()).unwrap();
    assert_eq!(read, given(&[(2, "aname 3 b"), (4, &"é".repeat(32))]));
}

#[test]
fn a_bach_wm_that_opens_its_socket_a_little_later_is_waited_for() {
    let (path, listener) = socket("later");
    drop(listener);
    std::fs::remove_file(&path).unwrap();
    let late = path.clone();
    let opens = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        UnixListener::bind(late).unwrap()
    });
    let at = path.clone();
    assert!(reached(WAIT, move || talk::reaches(&at)).is_ok());
    drop(opens.join().unwrap());
    let (wait, until) = (Duration::from_millis(500), Instant::now() + WAIT);
    let gone = loop {
        let at = path.clone();
        match reached(wait, move || talk::reaches(&at)) {
            Err(gone) if gone != talk::too_late(wait) => break gone,
            other => assert!(Instant::now() < until, "{other:?}"),
        }
    };
    assert!(gone.starts_with("no bach-wm is running here"), "{gone}");
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_connection_that_never_comes_about_is_given_up_in_time() {
    let (keeps, kept) = sync_channel::<()>(1);
    let kept = std::sync::Mutex::new(kept);
    let (tells, told) = sync_channel(1);
    std::thread::spawn(move || {
        tells.send(reached(Duration::from_millis(50), move || {
            let _ = kept.lock().unwrap().recv();
            Err("let go".to_string())
        }))
    });
    let gone = told.recv_timeout(WAIT).unwrap().unwrap_err();
    assert!(gone.starts_with("bach-wm did not answer"), "{gone}");
    drop(keeps);
}

#[test]
fn a_refusal_reaches_the_program() {
    let (path, listener) = socket("refusal");
    let ended = called(path.clone(), |_| Given::new());
    let (mut stream, _) = listener.accept().unwrap();
    let mut asked = [0; 7];
    stream.read_exact(&mut asked).unwrap();
    talk::reply(&stream, &Err("not now".to_string()));
    let ended = ended.recv_timeout(WAIT).unwrap();
    assert_eq!(ended, Err("not now".to_string()));
    let _ = std::fs::remove_file(path);
}

#[test]
fn what_is_no_list_of_workspaces_is_not_taken() {
    let odd = [
        "naming\nhello\n\n",
        "naming\nwindow\ta\tb\n\n",
        "workspace 1\n\n",
        "naming\nwork",
    ];
    for (at, said) in odd.into_iter().enumerate() {
        let (path, listener) = socket(&format!("odd-{at}"));
        let ended = called(path.clone(), |_| Given::new());
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = [0; 7];
        stream.read_exact(&mut asked).unwrap();
        stream.write_all(said.as_bytes()).unwrap();
        drop(stream);
        let ended = ended.recv_timeout(WAIT).unwrap();
        assert_eq!(
            ended,
            Err("bach-wm did not answer as it should".to_string())
        );
        let _ = std::fs::remove_file(path);
    }
}

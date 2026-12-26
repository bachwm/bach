use std::sync::atomic::AtomicU32;

use super::*;

static FOLDERS: AtomicU32 = AtomicU32::new(0);

fn folder() -> PathBuf {
    let number = FOLDERS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("bach-wm-talk-{}-{number}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn said(words: &[&str]) -> Vec<String> {
    words.iter().map(ToString::to_string).collect()
}

fn open(path: &Path) -> (Door, Receiver<()>) {
    let (wakes, woken) = sync_channel(64);
    let door = Door::open(path.to_path_buf(), move || {
        let _ = wakes.try_send(());
    });
    let mut door = door.unwrap();
    door.publish(|| true).unwrap();
    assert_eq!(entry(path), Some(door.entry));
    (door, woken)
}

fn names(path: &Path) -> Vec<String> {
    let folder = std::fs::read_dir(path.parent().unwrap()).unwrap();
    let name = |entry: std::io::Result<std::fs::DirEntry>| entry.unwrap().file_name();
    let mut names: Vec<String> = folder
        .map(|entry| name(entry).into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn next(door: &mut Door, woken: &Receiver<()>) -> Ask {
    woken.recv_timeout(CLIENT_WAITS).unwrap();
    door.one().unwrap()
}

fn tells(answer: Answer) -> Answered<Answering> {
    answer.map(|text| Answering::Text(Box::new(move || Ok(text))))
}

fn asks(path: &Path, words: &[&str]) -> std::thread::JoinHandle<Answered<Answer>> {
    let (path, words) = (path.to_path_buf(), said(words));
    std::thread::spawn(move || ask(&path, &words))
}

#[test]
fn the_socket_is_named_after_the_display_in_the_runtime_folder() {
    let at = |runtime: Option<&str>, display: Option<&str>| {
        path(runtime.map(Into::into), display.map(Into::into))
    };
    let run = Some("/run/user/7");
    let named = |name: &str| Ok(PathBuf::from("/run/user/7").join(name));
    assert_eq!(at(run, Some("wayland-3")), named("bach-wm-wayland-3.sock"));
    assert_eq!(at(run, None), named("bach-wm-wayland-1.sock"));
    assert_eq!(at(run, Some("")), named("bach-wm-wayland-1.sock"));
    assert!(at(run, Some("/tmp/other")).is_err());
    assert!(at(Some("run"), None).is_err());
    assert!(at(None, None).is_err());
}

#[test]
fn words_arrive_whole_and_the_answer_comes_back_whole() {
    let path = folder().join("here.sock");
    let (mut door, woken) = open(&path);
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let words = ["run", "sh", "-c", "echo a\necho \u{fc}"];
    let long = "a line\nand another\n".repeat(20_000);
    for answer in [Ok(String::new()), Ok(long), Err("no\nnever".to_string())] {
        let asking = asks(&path, &words);
        let ask = next(&mut door, &woken);
        assert_eq!(ask.words, words);
        ask.answer(tells(answer.clone()));
        assert_eq!(asking.join().unwrap(), Ok(answer));
    }
    assert!(door.one().is_none());
}

#[test]
fn the_longest_answer_still_arrives_whole() {
    let path = folder().join("here.sock");
    let (mut door, woken) = open(&path);
    let longest = "a".repeat(MAX_ANSWER);
    for answer in [Ok(longest.clone()), Err(longest)] {
        let asking = asks(&path, &["windows"]);
        next(&mut door, &woken).answer(tells(answer.clone()));
        assert!(asking.join().unwrap() == Ok(answer));
    }
    let asking = asks(&path, &["windows"]);
    let refuses: Telling = Box::new(|| Err("too long".to_string()));
    next(&mut door, &woken).answer(Ok(Answering::Text(refuses)));
    assert_eq!(asking.join().unwrap(), Ok(Err("too long".to_string())));
}

#[test]
fn nobody_there_is_said_and_a_door_that_closes_takes_its_socket_away() {
    let path = folder().join("here.sock");
    let nobody = |path: &Path| {
        let until = Instant::now() + CLIENT_WAITS;
        let asks = || {
            let left = until.saturating_duration_since(Instant::now());
            ask_within(left, path.to_path_buf(), said(&["close"])).unwrap_err()
        };
        let mut why = asks();
        while why.starts_with("bach-wm went away") && Instant::now() < until {
            why = asks();
        }
        assert!(why.starts_with("no bach-wm is running here"), "{why}");
    };
    nobody(&path);
    let (door, _woken) = open(&path);
    drop(door);
    assert!(!path.exists());
    drop(UnixListener::bind(&path).unwrap());
    nobody(&path);
    let (_door, woken) = open(&path);
    let asking = asks(&path, &["close"]);
    woken.recv_timeout(CLIENT_WAITS).unwrap();
    drop(_door);
    let why = asking.join().unwrap().unwrap().unwrap_err();
    assert_eq!(why, "bach-wm ended before it answered");
}

#[test]
fn a_new_bach_wm_takes_the_socket_over_and_the_old_one_leaves_it() {
    let path = folder().join("here.sock");
    let (old, _) = open(&path);
    let (mut new, woken) = open(&path);
    drop(old);
    let asking = asks(&path, &["close"]);
    next(&mut new, &woken).answer(tells(Ok("new".to_string())));
    assert_eq!(asking.join().unwrap(), Ok(Ok("new".to_string())));
    assert_eq!(names(&path), ["here.sock"]);
}

#[test]
fn a_file_in_the_sockets_place_stays() {
    let path = folder().join("here.sock");
    std::fs::write(&path, "mine").unwrap();
    let mut door = Door::open(path.clone(), || {}).unwrap();
    let why = door.publish(|| true).unwrap_err();
    assert!(
        why.ends_with("something else than a socket is there"),
        "{why}"
    );
    drop(door);
    assert_eq!(names(&path), ["here.sock"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn a_question_that_is_not_right_is_refused_before_bach_wm_hears_it() {
    let path = folder().join("here.sock");
    let (mut door, _woken) = open(&path);
    let answered = |bytes: &[u8], ends: bool| {
        let mut stream = UnixStream::connect(&path).unwrap();
        let _ = stream.write_all(bytes);
        if ends {
            stream.shutdown(Shutdown::Write).unwrap();
        }
        let mut said = Vec::new();
        let _ = stream.read_to_end(&mut said);
        said_whole(&said).unwrap().unwrap_err()
    };
    assert_eq!(answered(b"close\0", true), "the question is not whole");
    assert_eq!(
        answered(b"close\0", false),
        "the question did not arrive in time"
    );
    assert_eq!(answered(b"run\0\0foot\0\0", false), "a word is empty");
    assert_eq!(
        answered(b"run\0\xff\0\0", false),
        "what was asked is not UTF-8 text"
    );
    let long = answered(&vec![b'x'; MAX_REQUEST + 1], false);
    assert!(long.starts_with("the question is longer than"), "{long}");
    let empty = ask(&path, &said(&["run", ""])).unwrap();
    assert_eq!(empty, Err("a word is empty".to_string()));
    assert!(door.one().is_none());
}

#[test]
fn one_more_than_the_most_is_turned_away_and_a_free_place_is_used_again() {
    let path = folder().join("here.sock");
    let (mut door, woken) = open(&path);
    let silent: Vec<UnixStream> = (0..MAX_CLIENTS)
        .map(|_| UnixStream::connect(&path).unwrap())
        .collect();
    let why = ask(&path, &said(&["close"])).unwrap().unwrap_err();
    assert!(why.contains("others are asking"), "{why}");
    drop(silent);
    let until = Instant::now() + CLIENT_WAITS;
    loop {
        let asking = asks(&path, &["close"]);
        while !asking.is_finished() {
            if woken.recv_timeout(Duration::from_millis(10)).is_ok() {
                door.one().unwrap().answer(tells(Ok("closed".to_string())));
            }
            assert!(Instant::now() < until);
        }
        match asking.join().unwrap().unwrap() {
            Ok(text) => {
                assert_eq!(text, "closed");
                return;
            }
            Err(why) => assert!(why.contains("others are asking"), "{why}"),
        }
    }
}

#[test]
fn questions_come_one_at_a_time_and_a_withdrawn_one_is_passed_over() {
    let (asks, heard) = sync_channel(MAX_CLIENTS);
    let path = folder().join("here.sock");
    let (mut door, _) = open(&path);
    door.asks = heard;
    let ask = |word: &str, withdrawn: bool| {
        let (answer, _) = sync_channel(1);
        let ask = Ask {
            words: said(&[word]),
            taken: Arc::new(AtomicBool::new(withdrawn)),
            answer,
        };
        asks.try_send(ask).unwrap();
    };
    assert!(!door.waits());
    ask("one", false);
    ask("late", true);
    ask("two", false);
    assert!(door.waits());
    assert_eq!(door.one().unwrap().words, ["one"]);
    assert!(door.waits());
    let taken = Arc::clone(&door.first.as_ref().unwrap().taken);
    taken.store(true, Ordering::Release);
    ask("three", false);
    assert_eq!(door.one().unwrap().words, ["three"]);
    assert!(!door.waits());
    assert!(door.one().is_none());
}

#[test]
fn a_new_socket_that_comes_while_the_old_one_is_taken_away_stays() {
    let path = folder().join("here.sock");
    let (old, _) = open(&path);
    let mine = old.entry;
    let (wakes, woken) = sync_channel(64);
    let wakes = move || {
        let _ = wakes.try_send(());
    };
    let mut new = Door::open(path.clone(), wakes).unwrap();
    take_away(&path, mine, || {
        new.publish(|| panic!("the folder is not locked")).unwrap();
        assert_eq!(entry(&path), Some(mine));
    });
    assert!(!path.exists());
    woken.recv_timeout(CLIENT_WAITS).unwrap();
    new.publish(|| true).unwrap();
    let asking = asks(&path, &["close"]);
    next(&mut new, &woken).answer(tells(Ok("new".to_string())));
    assert_eq!(asking.join().unwrap(), Ok(Ok("new".to_string())));
    drop(old);
    assert_eq!(names(&path), ["here.sock"]);
    drop(new);
    assert!(names(&path).is_empty());
}

#[test]
fn a_socket_is_neither_put_there_nor_taken_away_while_another_bach_wm_has_the_lock() {
    let path = folder().join("here.sock");
    let (old, _) = open(&path);
    let other = folder_of(&path).unwrap();
    other.lock().unwrap();
    let mine = old.entry;
    drop(old);
    assert_eq!(entry(&path), Some(mine));
    let (wakes, woken) = sync_channel(64);
    let wakes = move || {
        let _ = wakes.try_send(());
    };
    let mut new = Door::open(path.clone(), wakes).unwrap();
    for _ in 0..3 {
        new.publish(|| panic!("the folder is not locked")).unwrap();
    }
    assert!(woken.recv_timeout(Duration::from_millis(100)).is_err());
    assert_eq!(entry(&path), Some(mine));
    drop(other);
    woken.recv_timeout(CLIENT_WAITS).unwrap();
    new.publish(|| true).unwrap();
    assert_eq!(entry(&path), Some(new.entry));
    assert_eq!(names(&path), ["here.sock"]);
    assert!(woken.try_recv().is_err());
}

#[test]
fn a_bach_wm_that_lost_bach_before_its_socket_was_there_leaves_the_next_ones_alone() {
    let path = folder().join("here.sock");
    let mut early = Door::open(path.clone(), || {}).unwrap();
    let (mut late, woken) = open(&path);
    early.publish(|| false).unwrap();
    assert_eq!(entry(&path), Some(late.entry));
    for early in [Some(early), None] {
        let asking = asks(&path, &["close"]);
        next(&mut late, &woken).answer(tells(Ok("late".to_string())));
        assert_eq!(asking.join().unwrap(), Ok(Ok("late".to_string())));
        drop(early);
    }
    assert_eq!(names(&path), ["here.sock"]);
    drop(late);
    assert!(names(&path).is_empty());
}

#[test]
fn files_that_have_the_names_used_on_the_way_stay() {
    let path = folder().join("here.sock");
    let taken =
        |tried: usize| path.with_file_name(format!("wm.{}-{tried}.new", std::process::id()));
    std::fs::write(taken(0), "mine").unwrap();
    std::os::unix::fs::symlink("nowhere", taken(1)).unwrap();
    let (door, _) = open(&path);
    assert!(path.exists());
    drop(door);
    assert!(!path.exists());
    assert_eq!(names(&path).len(), 2);
    assert_eq!(std::fs::read_to_string(taken(0)).unwrap(), "mine");
    for tried in 2..NAMES_TRIED {
        std::fs::write(taken(tried), "mine").unwrap();
    }
    assert!(Door::open(path.clone(), || {}).is_err());
    assert_eq!(names(&path).len(), NAMES_TRIED);
}

#[test]
fn a_folder_whose_name_leaves_just_enough_room_for_the_socket_is_fine() {
    let short = folder();
    let name = "bach-wm-wayland-1.sock";
    let room = 107 - short.as_os_str().len() - name.len() - 2;
    let folder = short.join("n".repeat(room));
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join(name);
    assert_eq!(path.as_os_str().len(), 107);
    let (mut door, woken) = open(&path);
    let asking = asks(&path, &["close"]);
    next(&mut door, &woken).answer(tells(Ok("closed".to_string())));
    assert_eq!(asking.join().unwrap(), Ok(Ok("closed".to_string())));
}

#[test]
fn a_question_nobody_took_in_time_is_never_acted_on() {
    let path = folder().join("here.sock");
    let (mut door, _woken) = open(&path);
    let why = ask(&path, &said(&["close"])).unwrap().unwrap_err();
    assert!(why.ends_with("nothing was done"), "{why}");
    assert!(door.one().is_none());
}

#[test]
fn an_answer_that_was_cut_short_is_no_answer() {
    assert_eq!(said_whole(b"done 2\nok"), Some(Ok("ok".to_string())));
    assert_eq!(said_whole(b"refused 0\n"), Some(Err(String::new())));
    for cut in ["", "done", "done 2", "done 2\n", "done 2\no", "maybe 2\nok"] {
        assert_eq!(said_whole(cut.as_bytes()), None, "{cut:?}");
    }
}

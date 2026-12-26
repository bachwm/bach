use std::fs;
use std::io::ErrorKind;
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

use bach_model::Layouts;

use super::*;

const SLOW_DISK: Duration = Duration::from_secs(60);

fn key(serial: Option<Serial>) -> Option<Key> {
    Some(Key {
        maker: *b"DEL",
        product: 0xA0C4,
        serial,
        week: 51,
        year: 2025,
    })
}

fn member(key: Option<Key>, card: &str, number: u32, chain: &[u32], x: i32, y: i32) -> Member {
    Member {
        monitor: Connected {
            key,
            port: Port {
                card: card.to_string(),
                kind: 10,
                number,
                chain: chain.to_vec(),
            },
        },
        at: Point { x, y },
        size: Size {
            width: 1920,
            height: 1080,
        },
    }
}

fn every_kind() -> Vec<Arrangement> {
    vec![
        Arrangement {
            members: vec![member(None, "", 1, &[], 0, 0)],
        },
        Arrangement {
            members: vec![
                member(
                    key(Some(Serial::Text("7XYZ 123".to_string()))),
                    "pci-0000:00:02.0",
                    1,
                    &[],
                    0,
                    0,
                ),
                member(
                    key(Some(Serial::Number(4_000_000_000))),
                    "pci-0000:00:02.0",
                    2,
                    &[1, 8],
                    1920,
                    0,
                ),
                member(key(None), "platform-vkms", 3, &[2], 640, 1080),
                member(None, "pci 0000:05:00.0 \n", 4, &[], -1920, 0),
            ],
        },
    ]
}

fn single(n: u32) -> Arrangement {
    Arrangement {
        members: vec![member(key(Some(Serial::Number(n))), "card", 1, &[], 0, 0)],
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "bach-remembered-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn what_is_written_down_is_read_back_the_same() {
    let known = every_kind();
    let record = encode(&known);
    assert!(record.starts_with(b"bach layouts, format 1\n"));
    assert!(record.is_ascii());
    assert_eq!(decode(&record), Some(known));
    assert_eq!(decode(&encode(&[])), Some(Vec::new()));
}

#[test]
fn a_record_reads_the_same_text_every_time() {
    let record = String::from_utf8(encode(&every_kind())).unwrap();
    let lines: Vec<&str> = record.lines().collect();
    assert_eq!(lines[2], "set 1");
    assert_eq!(lines[3], "screen 0 0 1920 1080 10 1 - - -");
    assert_eq!(lines[4], "set 4");
    assert_eq!(
        lines[5],
        "screen 0 0 1920 1080 10 1 - 7063692d303030303a30303a30322e30 44454c:41156:51:2025:t3758595a20313233"
    );
    assert!(
        lines[6]
            .ends_with(" 2 1.8 7063692d303030303a30303a30322e30 44454c:41156:51:2025:n4000000000")
    );
    assert!(lines[7].ends_with(" 44454c:41156:51:2025:-"));
    assert!(lines[8].starts_with("screen -1920 0 "));
}

#[test]
fn any_damage_makes_the_whole_record_unusable() {
    let record = encode(&every_kind());
    for at in 0..record.len() {
        let mut damaged = record.clone();
        damaged[at] ^= 0x01;
        assert_eq!(decode(&damaged), None, "byte {at} flipped");
    }
    for length in 0..record.len() {
        assert_eq!(decode(&record[..length]), None, "cut to {length} bytes");
    }
    let mut longer = record.clone();
    longer.push(b'\n');
    assert_eq!(decode(&longer), None);
    assert_eq!(decode(b""), None);
    assert_eq!(
        decode(b"bach layouts, format 2\n0 cbf29ce484222325\n"),
        None
    );
}

fn sealed_as(length: &str, body: &str) -> Vec<u8> {
    format!(
        "{HEADING}\n{length} {:016x}\n{body}",
        checked(length, body.as_bytes())
    )
    .into_bytes()
}

fn sealed(body: &str) -> Vec<u8> {
    sealed_as(&body.len().to_string(), body)
}

#[test]
fn a_record_bach_would_not_have_written_that_way_is_unusable() {
    let good = "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n";
    assert!(decode(&sealed(good)).is_some());
    assert_eq!(encode(&decode(&sealed(good)).unwrap()), sealed(good));
    for body in [
        "set 01\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set +1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen +0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen 0 -0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen 0 0 01920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen 0 0 1920 1080 010 1 2.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen 0 0 1920 1080 10 1 02.3 6361726431 44454c:7:1:2025:t6162\n",
        "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454C:7:1:2025:t6162\n",
        "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:07:1:2025:t6162\n",
        "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:n+5\n",
        "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t\n",
        "set 1\nscreen 0 0 1920 1080 10 1 2.3 6361726431 44454c:7:1:2025:t6162\n\n",
    ] {
        assert_eq!(decode(&sealed(body)), None, "{body:?}");
    }
    let length = good.len();
    for other in [format!("0{length}"), format!("+{length}")] {
        assert_eq!(decode(&sealed_as(&other, good)), None, "{other:?}");
    }
}

#[test]
fn the_sum_covers_the_length_too() {
    let body = "set 1\nscreen 0 0 1920 1080 10 1 - - -\n";
    let whole = sealed(body);
    let cut = &body[..body.len() - 1];
    let forged = format!(
        "{HEADING}\n{} {:016x}\n{cut}",
        cut.len(),
        checked(&body.len().to_string(), cut.as_bytes())
    );
    assert!(decode(&whole).is_some());
    assert_eq!(decode(forged.as_bytes()), None);
}

#[test]
fn a_record_with_a_true_sum_and_a_wrong_body_is_unusable_too() {
    let good = "set 1\nscreen 0 0 1920 1080 10 1 - - -\n";
    assert!(decode(&sealed(good)).is_some());
    for body in [
        "set 0\n",
        "set 2\nscreen 0 0 1920 1080 10 1 - - -\n",
        "set 17\n",
        "set one\nscreen 0 0 1920 1080 10 1 - - -\n",
        "screen 0 0 1920 1080 10 1 - - -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - - -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - -\nscreen 0 0 1920 1080 10 2 - - -\n",
        "set 1\nscreen x 0 1920 1080 10 1 - - -\n",
        "set 1\nscreen 0 0 -1 1080 10 1 - - -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 1..2 - -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - zz -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - abc -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - ff -\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - 44454c:1:1:2025\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - 44454c:1:1:2025:x\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - 4445:1:1:2025:-\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - 44454c:1:1:2025:-:\n",
        "set 1\nscreen 0 0 1920 1080 10 1 - - 44454c:70000:1:2025:-\n",
        "set 1\nscreen  0 0 1920 1080 10 1 - - -\n",
    ] {
        assert_eq!(decode(&sealed(body)), None, "{body:?}");
    }
    let chain: Vec<String> = (0..17).map(|hop| hop.to_string()).collect();
    let long_chain = format!("set 1\nscreen 0 0 1920 1080 10 1 {} - -\n", chain.join("."));
    assert_eq!(decode(&sealed(&long_chain)), None);
    let long_card = format!(
        "set 1\nscreen 0 0 1920 1080 10 1 - {} -\n",
        "61".repeat(129)
    );
    assert_eq!(decode(&sealed(&long_card)), None);
    let long_serial = format!(
        "set 1\nscreen 0 0 1920 1080 10 1 - - 44454c:1:1:2025:t{}\n",
        "61".repeat(65)
    );
    assert_eq!(decode(&sealed(&long_serial)), None);
}

#[test]
fn no_more_sets_are_written_or_read_than_bach_remembers() {
    let many: Vec<Arrangement> = (0..u32::try_from(SETS).unwrap() + 2).map(single).collect();
    let read = decode(&encode(&many)).unwrap();
    assert_eq!(read.len(), SETS);
    assert_eq!(read[0], single(2));

    let body: String = (0..SETS + 1)
        .map(|_| "set 1\nscreen 0 0 1920 1080 10 1 - - -\n")
        .collect();
    assert_eq!(decode(&sealed(&body)), None);
}

#[test]
fn a_set_that_cannot_be_written_down_is_left_out() {
    let fine = single(1);
    let long_card = Arrangement {
        members: vec![member(None, &"c".repeat(129), 1, &[], 0, 0)],
    };
    let long_chain = Arrangement {
        members: vec![member(None, "card", 1, &[1; 17], 0, 0)],
    };
    let long_serial = Arrangement {
        members: vec![member(
            key(Some(Serial::Text("s".repeat(65)))),
            "card",
            1,
            &[],
            0,
            0,
        )],
    };
    let empty = Arrangement {
        members: Vec::new(),
    };
    let crowd = Arrangement {
        members: (0..17)
            .map(|n| member(None, "card", n, &[], 0, 0))
            .collect(),
    };
    let record = encode(&[
        long_card,
        fine.clone(),
        long_chain,
        long_serial,
        empty,
        crowd,
    ]);
    assert_eq!(decode(&record), Some(vec![fine]));
}

#[test]
fn the_largest_record_bach_writes_fits_what_it_reads() {
    let widest = |n: u32| {
        member(
            key(Some(Serial::Text("s".repeat(64)))),
            &"c".repeat(128),
            u32::MAX - n,
            &[u32::MAX; 16],
            i32::MIN,
            i32::MIN,
        )
    };
    let full = Arrangement {
        members: (0..u32::try_from(SCREENS).unwrap()).map(widest).collect(),
    };
    let record = encode(&vec![full; SETS]);
    assert!(record.len() <= RECORD_BYTES, "{}", record.len());
    assert_eq!(decode(&record).map(|known| known.len()), Some(SETS));
}

#[test]
fn what_is_read_back_goes_through_the_same_checks_as_any_arrangement() {
    let apart = "set 2\nscreen 0 0 1920 1080 10 1 - - -\nscreen 5000 0 1920 1080 10 2 - - -\n";
    let read = decode(&sealed(apart)).unwrap();
    assert_eq!(read.len(), 1);
    assert!(Layouts::new(read).known().is_empty());
}

#[test]
fn a_missing_file_is_no_memory_and_a_damaged_one_is_said() {
    let folder = Folder::new();
    let path = folder.0.join("layouts");
    assert_eq!(read(&path), Ok(Vec::new()));

    fs::write(&path, encode(&every_kind())).unwrap();
    assert_eq!(read(&path), Ok(every_kind()));

    fs::write(&path, b"version 1\n").unwrap();
    let Err(Unusable::Damaged(problem)) = read(&path) else {
        panic!("a damaged file was read");
    };
    assert!(problem.contains(&path.display().to_string()), "{problem}");
    assert!(problem.ends_with("starting without it"), "{problem}");

    fs::write(&path, vec![b'x'; RECORD_BYTES + 5]).unwrap();
    assert!(matches!(read(&path), Err(Unusable::Damaged(_))));

    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let Err(Unusable::Unreadable(problem)) = read(&path) else {
        panic!("a folder was read");
    };
    assert!(problem.contains(&path.display().to_string()), "{problem}");
    assert!(
        problem.ends_with("leaving the file as it is in this run"),
        "{problem}"
    );
}

#[test]
fn the_keeper_writes_the_file_whole_and_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let path = folder.0.join("state/bach/layouts");
    let new = folder.0.join("state/bach/layouts.new");
    let lock = folder.0.join("state/bach/layouts.lock");
    let keeper = Keeper::start(path.clone(), new.clone(), lock).unwrap();
    keeper.keep(&every_kind());
    assert!(keeper.finish(SLOW_DISK));
    assert_eq!(read(&path), Ok(every_kind()));
    assert!(!new.exists());
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn the_keeper_writes_only_while_it_holds_the_lock() {
    let folder = Folder::new();
    let path = folder.0.join("state/bach/layouts");
    let new = folder.0.join("state/bach/layouts.new");
    let lock = folder.0.join("state/bach/layouts.lock");
    let held = locked(&lock).unwrap();
    let keeper = Keeper::start(path.clone(), new.clone(), lock.clone()).unwrap();
    keeper.keep(&[single(1)]);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!path.exists());
    assert!(!new.exists());
    keeper.keep(&[single(2)]);
    drop(held);
    let before = Instant::now();
    while read(&path) != Ok(vec![single(2)]) {
        assert!(before.elapsed() < SLOW_DISK, "never written");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(keeper.finish(SLOW_DISK));
    assert_eq!(read(&path), Ok(vec![single(2)]));
}

#[test]
fn the_keeper_at_the_end_does_not_wait_long_for_a_lock_someone_holds() {
    let folder = Folder::new();
    let path = folder.0.join("state/bach/layouts");
    let new = folder.0.join("state/bach/layouts.new");
    let lock = folder.0.join("state/bach/layouts.lock");
    let held = locked(&lock).unwrap();
    let keeper = Keeper::start(path.clone(), new, lock).unwrap();
    keeper.keep(&[single(1)]);
    let before = Instant::now();
    assert!(!keeper.finish(Duration::from_millis(200)));
    assert!(before.elapsed() < Duration::from_secs(2));
    assert!(!path.exists());
    drop(held);
    assert!(keeper.finish(SLOW_DISK));
    assert_eq!(read(&path), Ok(vec![single(1)]));
}

#[test]
fn a_link_where_the_file_should_be_is_not_followed_and_not_replaced() {
    let folder = Folder::new();
    let state = folder.0.join("state/bach");
    fs::create_dir_all(&state).unwrap();
    let path = state.join("layouts");
    let elsewhere = folder.0.join("elsewhere");

    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    let Err(Unusable::Unreadable(problem)) = read(&path) else {
        panic!("a link that leads nowhere was taken for no file");
    };
    assert!(problem.contains("it is a link, not a file"), "{problem}");
    assert!(
        problem.ends_with("leaving the file as it is in this run"),
        "{problem}"
    );

    fs::write(&elsewhere, encode(&[single(1)])).unwrap();
    assert!(matches!(read(&path), Err(Unusable::Unreadable(_))));
    assert!(
        fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        decode(&fs::read(&elsewhere).unwrap()),
        Some(vec![single(1)])
    );
}

fn until(what: &str, mut holds: impl FnMut() -> bool) {
    for _ in 0..6000 {
        if holds() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{what} did not happen within 5 seconds");
}

#[test]
fn a_link_put_where_the_file_belongs_while_bach_runs_is_not_written_over() {
    let folder = Folder::new();
    let path = folder.0.join("state/bach/layouts");
    let new = folder.0.join("state/bach/layouts.new");
    let lock = folder.0.join("state/bach/layouts.lock");
    let elsewhere = folder.0.join("elsewhere");
    let is_link = |path: &Path| fs::symlink_metadata(path).unwrap().file_type().is_symlink();

    let keeper = Keeper::start(path.clone(), new.clone(), lock.clone()).unwrap();
    keeper.keep(&[single(1)]);
    until("the first write", || read(&path) == Ok(vec![single(1)]));
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    keeper.keep(&[single(2)]);
    assert!(keeper.finish(SLOW_DISK));
    assert!(is_link(&path));
    assert!(!elsewhere.exists());
    assert!(!new.exists());

    fs::write(&elsewhere, encode(&[single(3)])).unwrap();
    let keeper = Keeper::start(path.clone(), new.clone(), lock).unwrap();
    keeper.keep(&[single(4)]);
    assert!(keeper.finish(SLOW_DISK));
    assert!(is_link(&path));
    assert_eq!(
        decode(&fs::read(&elsewhere).unwrap()),
        Some(vec![single(3)])
    );
    assert!(!new.exists());
}

#[test]
fn a_place_that_cannot_be_looked_at_is_not_written_to() {
    let folder = Folder::new();
    let state = folder.0.join("state/bach");
    let path = state.join("l".repeat(300));
    let new = state.join("layouts.new");
    fs::create_dir_all(&state).unwrap();
    assert!(
        fs::symlink_metadata(&path).is_err_and(|error| error.kind() != ErrorKind::NotFound),
        "this test needs a name the file system refuses to look up"
    );
    assert!(replace(&path, &new, b"record").is_err());
    assert!(state.is_dir());
    assert!(!new.exists());
}

#[test]
fn what_someone_left_under_the_staging_name_is_not_written_through() {
    let folder = Folder::new();
    let state = folder.0.join("state/bach");
    fs::create_dir_all(&state).unwrap();
    let path = state.join("layouts");
    let new = state.join("layouts.new");
    let lock = state.join("layouts.lock");
    let elsewhere = folder.0.join("elsewhere");
    fs::write(&elsewhere, b"untouched").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &new).unwrap();
    let keeper = Keeper::start(path.clone(), new.clone(), lock).unwrap();
    keeper.keep(&[single(1)]);
    assert!(keeper.finish(SLOW_DISK));
    assert_eq!(fs::read(&elsewhere).unwrap(), b"untouched");
    assert_eq!(read(&path), Ok(vec![single(1)]));
    assert!(!fs::symlink_metadata(&path).unwrap().is_symlink());
    assert!(!new.exists());
}

#[test]
fn of_several_records_waiting_only_the_newest_is_written() {
    let (written, seen) = mpsc::channel::<Vec<u8>>();
    let (go, gate) = mpsc::channel::<()>();
    let keeper = Keeper::start_with(move |record| {
        written.send(record.to_vec()).unwrap();
        gate.recv().map_err(|error| error.to_string())
    })
    .unwrap();
    keeper.keep(&[single(1)]);
    assert_eq!(seen.recv_timeout(SLOW_DISK).unwrap(), encode(&[single(1)]));
    keeper.keep(&[single(2)]);
    keeper.keep(&[single(3)]);
    keeper.keep(&[single(4)]);
    go.send(()).unwrap();
    assert_eq!(seen.recv_timeout(SLOW_DISK).unwrap(), encode(&[single(4)]));
    go.send(()).unwrap();
    assert!(keeper.finish(SLOW_DISK));
    assert!(seen.try_recv().is_err());
}

#[test]
fn keeping_never_waits_for_a_write_and_the_end_waits_only_so_long() {
    let (go, gate) = mpsc::channel::<()>();
    let keeper = Keeper::start_with(move |_| {
        let _ = gate.recv();
        Ok(())
    })
    .unwrap();
    let before = Instant::now();
    for n in 0..100 {
        keeper.keep(&[single(n)]);
    }
    assert!(before.elapsed() < Duration::from_secs(2));
    let before = Instant::now();
    assert!(!keeper.finish(Duration::from_millis(100)));
    assert!(before.elapsed() < Duration::from_secs(2));
    drop(go);
}

#[test]
fn a_write_that_fails_does_not_stop_the_next_one() {
    let (written, seen) = mpsc::channel::<Vec<u8>>();
    let mut failed = false;
    let keeper = Keeper::start_with(move |record| {
        if !failed {
            failed = true;
            return Err("the disk is full".to_string());
        }
        written
            .send(record.to_vec())
            .map_err(|error| error.to_string())
    })
    .unwrap();
    keeper.keep(&[single(1)]);
    std::thread::sleep(Duration::from_millis(100));
    keeper.keep(&[single(2)]);
    assert_eq!(seen.recv_timeout(SLOW_DISK).unwrap(), encode(&[single(2)]));
    assert!(keeper.finish(SLOW_DISK));
}

#[test]
fn a_keeper_started_under_a_name_writes_ready_bytes_on_a_thread_of_that_name() {
    let (say, said) = mpsc::channel::<(Option<String>, Vec<u8>)>();
    let keeper = Keeper::start_named(
        "bach-settings-copy",
        "cannot keep it",
        move |record: &Vec<u8>| {
            let name = std::thread::current().name().map(str::to_string);
            say.send((name, record.to_vec())).map_err(|e| e.to_string())
        },
    )
    .unwrap();
    keeper.put(b"ready".to_vec());
    assert!(keeper.finish(SLOW_DISK));
    assert_eq!(
        said.recv_timeout(SLOW_DISK).unwrap(),
        (Some("bach-settings-copy".to_string()), b"ready".to_vec())
    );
}

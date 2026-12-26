use std::fs::File;
use std::os::unix::net::UnixListener;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::Instant;

use bach_wm_model::state::{MonitorState, WorkspaceState};

use super::*;

const WAIT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(200);

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(ToString::to_string).collect()
}

fn state(mode: &str, workspace: u32) -> State {
    State {
        mode: mode.to_string(),
        workspaces: vec![WorkspaceState {
            number: workspace,
            ..WorkspaceState::default()
        }],
        ..State::default()
    }
}

fn watching(board: &Board, topics: &[Question], now: State) -> UnixStream {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let watching = board.watch(topics.to_vec(), now).unwrap();
    std::thread::spawn(move || watching.tells(&theirs));
    ours
}

fn lines(stream: &UnixStream) -> Receiver<String> {
    let (tells, told) = sync_channel(1000);
    let mut hears = stream.try_clone().unwrap();
    let stream = stream.try_clone().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            tells.send(line).unwrap();
            let _ = hears.write_all(b"\n");
        }
    });
    told
}

fn mode(name: &str) -> String {
    format!("{{\"mode\":\"{name}\"}}")
}

#[test]
fn watch_takes_what_changes_by_itself_and_all_of_it_when_nothing_is_named() {
    assert!(asks_to_watch(&words("watch")));
    assert!(asks_to_watch(&words("--json watch mode")));
    assert!(!asks_to_watch(&words("windows")));
    assert!(!asks_to_watch(&words("run watch")));
    assert_eq!(topics(&words("watch")).unwrap(), WATCHED);
    assert_eq!(topics(&words("watch --json")).unwrap(), WATCHED);
    let some = topics(&words("watch mode windows mode")).unwrap();
    assert_eq!(some, [Question::Windows, Question::Mode]);
    for wrong in ["watch settings", "watch rules", "watch it", "watch watch"] {
        let why = topics(&words(wrong)).unwrap_err();
        assert!(why.starts_with("`watch` takes any of"), "{why}");
    }
}

#[test]
fn a_watcher_is_told_the_state_at_once_and_again_when_its_part_changes() {
    let board = Board::default();
    board.post(|| unreachable!());
    let stream = watching(&board, &[Question::Mode], state("default", 1));
    let told = lines(&stream);
    assert_eq!(told.recv_timeout(WAIT).unwrap(), WATCHING.trim_end());
    assert_eq!(told.recv_timeout(WAIT).unwrap(), mode("default"));
    board.post(|| state("default", 1));
    board.post(|| state("default", 2));
    assert!(told.recv_timeout(QUIET).is_err());
    board.post(|| state("resize", 2));
    assert_eq!(told.recv_timeout(WAIT).unwrap(), mode("resize"));
    drop(board);
    assert!(told.recv_timeout(WAIT).is_err());
}

#[test]
fn all_four_stand_in_one_line() {
    let mut now = state("default", 3);
    now.monitors.push(MonitorState::default());
    let line = tell::watched(&now, &WATCHED).unwrap();
    let empty = "{\"x\":0,\"y\":0,\"width\":0,\"height\":0}";
    assert_eq!(
        line,
        format!(
            "{{\"windows\":[],\"workspaces\":[{{\"number\":3,\"name\":null,\"given_name\":null,\"monitor\":null,\"monitor_index\":null,\"shown\":false,\"focused\":false,\"urgent\":false,\"layout\":\"dwindle\",\"windows\":0}}],\"monitors\":[{{\"name\":null,\"own_name\":null,\"workspace\":null,\"focused\":false,\"held\":false,\"rect\":{empty},\"free\":{empty}}}],\"mode\":\"default\"}}\n"
        )
    );
}

#[test]
fn a_state_too_long_for_a_line_ends_the_watch_and_says_why() {
    let long = "x".repeat(MAX_ANSWER);
    let (path, listener) = at("long");
    for first in [&long, "short"] {
        let board = Board::default();
        let watched = board.watch(vec![Question::Mode], state(first, 1)).unwrap();
        let (out, shown) = UnixStream::pair().unwrap();
        let ended = std::thread::scope(|scope| {
            scope.spawn(|| watched.tells(&listener.accept().unwrap().0));
            let reader = scope.spawn(|| watch(WAIT, path.clone(), words("watch mode"), out));
            let mut line = String::new();
            let mut shown = BufReader::new(shown);
            shown.read_line(&mut line).unwrap();
            if first == "short" {
                assert_eq!(line, format!("{}\n", mode("short")));
                board.post(|| state(&long, 1));
            } else {
                assert_eq!(line, "");
            }
            reader.join().unwrap()
        });
        let too_long = format!("the answer is longer than {MAX_ANSWER} bytes");
        assert_eq!(ended, Err(too_long));
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn many_changes_are_told_as_few_lines_and_the_last_one_always_is() {
    let board = Board::default();
    let stream = watching(&board, &[Question::Mode], state("start", 1));
    let told = lines(&stream);
    let began = Instant::now();
    for number in 0..400 {
        board.post(|| state(&format!("m{number}"), 1));
        std::thread::sleep(Duration::from_millis(1));
    }
    board.post(|| state("end", 1));
    let mut count = 0;
    while told.recv_timeout(WAIT).unwrap() != mode("end") {
        count += 1;
    }
    let most = began.elapsed().as_millis() / LINE_EVERY.as_millis() + 3;
    assert!(count <= most, "{count} lines, at most {most}");
}

#[test]
fn a_watcher_that_does_not_read_holds_up_nobody_and_gets_the_latest_when_it_does() {
    let board = Board::default();
    let slow = watching(&board, &[Question::Mode], state("start", 1));
    let mut said = begun(&slow, "start");
    let quick = lines(&watching(&board, &[Question::Mode], state("start", 1)));
    let large = "x".repeat(200_000);
    for number in 0..20 {
        let name = format!("{number}{large}");
        board.post(|| state(&name, 1));
        while quick.recv_timeout(WAIT).unwrap() != mode(&name) {}
    }
    board.post(|| state("end", 1));
    while quick.recv_timeout(WAIT).unwrap() != mode("end") {}
    (&slow).write_all(b"\n").unwrap();
    assert!(said.next().unwrap().unwrap() == mode("end"));
}

fn begun(stream: &UnixStream, first: &str) -> impl Iterator<Item = std::io::Result<String>> {
    let mut said = BufReader::new(stream.try_clone().unwrap()).lines();
    assert_eq!(said.next().unwrap().unwrap(), WATCHING.trim_end());
    assert_eq!(said.next().unwrap().unwrap(), mode(first));
    said
}

#[test]
fn a_watcher_that_pauses_hears_nothing_from_the_time_in_between() {
    let board = Board::default();
    let stream = watching(&board, &[Question::Mode], state("start", 1));
    let mut said = begun(&stream, "start");
    for number in 0..6 {
        board.post(|| state(&format!("m{number}"), 1));
        std::thread::sleep(LINE_EVERY + Duration::from_millis(5));
    }
    (&stream).write_all(b"\n").unwrap();
    assert_eq!(said.next().unwrap().unwrap(), mode("m5"));
}

fn at(name: &str) -> (PathBuf, UnixListener) {
    let path = std::env::temp_dir().join(format!("bach-wm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    (path, listener)
}

#[test]
fn a_watch_ends_when_whoever_reads_it_goes_though_nothing_changes() {
    let (path, listener) = at("reader");
    let board = Board::default();
    let watched = board.watch(vec![Question::Mode], state("a", 1)).unwrap();
    let (shown, out) = std::io::pipe().unwrap();
    let (tells, told) = sync_channel(1);
    std::thread::scope(|scope| {
        scope.spawn(move || watched.tells(&listener.accept().unwrap().0));
        scope.spawn(|| {
            let ended = watch(WAIT, path.clone(), words("watch mode"), out);
            tells.send(ended).unwrap();
        });
        let mut line = String::new();
        let mut shown = BufReader::new(shown);
        shown.read_line(&mut line).unwrap();
        assert_eq!(line, format!("{}\n", mode("a")));
        let early = told.recv_timeout(QUIET);
        drop(shown);
        let ended = told.recv_timeout(WAIT);
        drop(board);
        assert_eq!(early, Err(RecvTimeoutError::Timeout));
        assert_eq!(ended, Ok(Ok(())));
    });
    let _ = std::fs::remove_file(&path);
}

fn after_a_line(
    name: &str,
    wait: Duration,
    parts: &[&str],
    pause: Duration,
) -> (Result<(), String>, String) {
    let (path, listener) = at(name);
    let (mut shown, out) = std::io::pipe().unwrap();
    let ended = std::thread::scope(|scope| {
        scope.spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            let first = format!("{WATCHING}{}\n", mode("a"));
            stream.write_all(first.as_bytes()).unwrap();
            let mut heard = Vec::new();
            while !heard.ends_with(b"\0\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                heard.extend(byte);
            }
            for part in parts {
                std::thread::sleep(pause);
                let _ = stream.write_all(part.as_bytes());
            }
        });
        watch(wait, path.clone(), words("watch mode"), out)
    });
    let _ = std::fs::remove_file(&path);
    let mut text = String::new();
    shown.read_to_string(&mut text).unwrap();
    (ended, text)
}

#[test]
fn a_line_may_come_late_but_not_stop_halfway() {
    let wait = Duration::from_secs(1);
    let late = Duration::from_millis(1500);
    let whole = format!("{}\n", mode("b"));
    let bits: Vec<&str> = whole.split_inclusive(|_: char| true).collect();
    let cases: [(&str, &[&str], Duration, &str, &str); 3] = [
        ("late", &[&whole], late, ENDED, &whole),
        ("stalls", &["{\"mode\":", ""], late, "", ""),
        ("drips", &bits, Duration::from_millis(150), "", ""),
    ];
    std::thread::scope(|scope| {
        for (name, parts, pause, why, more) in cases {
            scope.spawn(move || {
                let (ended, text) = after_a_line(name, wait, parts, pause);
                let too_late = "bach-wm did not answer in 1 seconds";
                let why = if why.is_empty() { too_late } else { why };
                assert_eq!(ended, Err(why.to_string()), "{name}");
                assert_eq!(text, format!("{}\n{more}", mode("a")), "{name}");
            });
        }
    });
}

#[test]
fn what_comes_after_the_time_is_over_is_not_taken() {
    let (ours, mut theirs) = UnixStream::pair().unwrap();
    let mut told = Told {
        said: BufReader::new(ours),
        out: File::open("/dev/null").unwrap(),
        wait: WAIT,
        until: Some(Instant::now()),
    };
    theirs.write_all(b"{}\n").unwrap();
    assert_eq!(told.line(MAX_ANSWER), Err(talk::too_late(WAIT)));
    told.until = None;
    assert_eq!(told.line(MAX_ANSWER), Ok(Some(b"{}\n".to_vec())));
}

#[test]
fn a_refusal_is_told_also_when_bach_wm_never_read_the_question() {
    let (path, listener) = at("unread");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let (mut stream, _) = listener.accept().unwrap();
            stream.write_all(b"refused 8\ntoo many").unwrap();
        });
        let many = vec!["watch".to_string(); 100_000];
        let out = File::open("/dev/null").unwrap();
        let ended = watch(WAIT, path.clone(), many, out);
        assert_eq!(ended, Err("too many".to_string()));
    });
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_bach_wm_that_hears_no_more_has_ended() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    theirs.shutdown(Shutdown::Read).unwrap();
    let mut told = Told {
        said: BufReader::new(ours),
        out: File::open("/dev/null").unwrap(),
        wait: WAIT,
        until: None,
    };
    assert_eq!(told.wants_more(), Err(ENDED.to_string()));
}

#[test]
fn what_is_no_state_never_reaches_the_reader_as_a_line() {
    for (said, why) in [
        ("refused 4\nlong", "long"),
        ("refused 12\nshort", ENDED),
        ("refused 12\n", ENDED),
        ("refused 99999999999\nlong", NOT_AS_IT_SHOULD),
        ("refused \n", NOT_AS_IT_SHOULD),
        ("done 0\n", NOT_AS_IT_SHOULD),
        ("\n", NOT_AS_IT_SHOULD),
        ("{\"mode\":", ENDED),
    ] {
        let (ended, text) = after_a_line("no-state", WAIT, &[said], Duration::ZERO);
        assert_eq!(ended, Err(why.to_string()), "{said:?}");
        assert_eq!(text, format!("{}\n", mode("a")), "{said:?}");
    }
}

#[test]
fn a_bach_wm_that_says_too_little_is_waited_for_only_so_long() {
    let wait = Duration::from_secs(1);
    let little: [&[&str]; 3] = [&[], &[WATCHING], &["wat", "ch", "i", "n", "g", "\n", "{"]];
    let (path, listener) = at("little");
    for parts in little {
        std::thread::scope(|scope| {
            let (over, waits) = sync_channel::<()>(1);
            let listener = &listener;
            scope.spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                for part in parts {
                    let _ = stream.write_all(part.as_bytes());
                    std::thread::sleep(Duration::from_millis(300));
                }
                let _ = waits.recv_timeout(WAIT);
            });
            let began = Instant::now();
            let ended = watch(
                wait,
                path.clone(),
                words("watch"),
                File::open("/dev/null").unwrap(),
            );
            assert_eq!(
                ended,
                Err("bach-wm did not answer in 1 seconds".to_string())
            );
            assert!(began.elapsed() < wait * 3);
            drop(over);
        });
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn an_answer_that_is_no_watch_is_not_read_for_ever() {
    let (path, listener) = at("other");
    for said in ["x", "refused 99999999999\n", "refused two\n", "done 0\n"] {
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let (mut stream, _) = listener.accept().unwrap();
                while stream.write_all(said.as_bytes()).is_ok() {}
            });
            let ended = watch(
                WAIT,
                path.clone(),
                words("watch"),
                File::open("/dev/null").unwrap(),
            );
            assert_eq!(ended, Err(NOT_AS_IT_SHOULD.to_string()), "{said:?}");
        });
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn nothing_is_kept_once_the_last_watcher_went() {
    let board = Board::default();
    let watch = |mode: &str| board.watch(WATCHED.to_vec(), state(mode, 1)).unwrap();
    let (first, second) = (watch("a"), watch("b"));
    let kept = || board.shared.now().state.mode.clone();
    drop(first);
    assert_eq!(kept(), "b");
    drop(second);
    assert_eq!(kept(), "");
    board.post(|| unreachable!());
    let third = watch("a");
    assert_eq!(third.next(None).unwrap().1.mode, "a");
}

#[test]
fn a_watcher_that_goes_frees_its_place_without_a_change() {
    let board = Board::default();
    let mut all: Vec<UnixStream> = (0..MAX_WATCHERS)
        .map(|_| watching(&board, &WATCHED, State::default()))
        .collect();
    let one_more = |board: &Board| board.watch(WATCHED.to_vec(), State::default()).err();
    let why = one_more(&board).unwrap();
    assert!(why.contains("others are watching"), "{why}");
    drop(all.pop());
    let until = Instant::now() + WAIT;
    while one_more(&board).is_some() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}

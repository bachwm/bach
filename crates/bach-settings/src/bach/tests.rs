use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::told::Turn;

const GREETING: &str = "{\"bach-control\":1,\"speaks\":[1],\"run\":\"00ff\"}\n";
const STATE: &str = concat!(
    r#"{"state":{"monitors":[],"more_monitors":0,"trial":null,"screens":"on","#,
    r#""settings":{"source":"none","safe_mode":false,"trouble":null,"mistakes":0},"#,
    r#""session":{"locked":false},"captured":[],"captured_windows":0,"#,
    r#""window_manager":"none"}}"#,
    "\n"
);

struct Place {
    path: PathBuf,
    listener: UnixListener,
}

impl Place {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("bach-settings-line-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        Self { path, listener }
    }

    fn hears(&self, wanted: &str) -> UnixStream {
        let (mut stream, _) = self.listener.accept().unwrap();
        reads(&mut stream, wanted);
        stream
    }

    fn watched(&self, now: Instant) -> (Bach, UnixStream) {
        let mut bach = Bach::at(self.path.clone(), now);
        assert_eq!(bach.goes_on(now), []);
        let mut stream = self.hears("bach-control 1\nwatch\n");
        says(&mut stream, &format!("{GREETING}{STATE}"));
        assert!(matches!(bach.goes_on(now)[..], [News::State(_)]));
        reads(&mut stream, "next\n");
        (bach, stream)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn reads(stream: &mut UnixStream, wanted: &str) {
    let mut heard = vec![0; wanted.len()];
    stream.read_exact(&mut heard).unwrap();
    assert_eq!(String::from_utf8(heard).unwrap(), wanted);
}

fn says(stream: &mut UnixStream, told: &str) {
    stream.write_all(told.as_bytes()).unwrap();
}

fn padded(length: usize) -> String {
    let state = STATE.trim_end();
    format!("{state}{}", " ".repeat(length - state.len()))
}

fn lost(why: &'static str) -> [News; 1] {
    [News::Lost(why)]
}

#[test]
fn a_state_is_heard_in_pieces_and_the_next_one_is_asked_for_only_after_it() {
    let place = Place::new();
    let now = Instant::now();
    let mut bach = Bach::at(place.path.clone(), now);
    assert_eq!(bach.wakes_at(), Some(now));
    assert_eq!(bach.goes_on(now), []);
    let mut stream = place.hears("bach-control 1\nwatch\n");
    says(&mut stream, GREETING);
    assert_eq!(bach.goes_on(now), []);
    let (first, rest) = STATE.split_at(40);
    says(&mut stream, first);
    assert_eq!(bach.goes_on(now), []);
    stream.set_nonblocking(true).unwrap();
    assert!(stream.read(&mut [0; 1]).is_err());
    stream.set_nonblocking(false).unwrap();
    says(&mut stream, rest);
    assert!(matches!(bach.goes_on(now)[..], [News::State(_)]));
    reads(&mut stream, "next\n");
    assert_eq!(bach.wakes_at(), None);
    assert_eq!(bach.lines().count(), 1);
}

#[test]
fn a_bach_that_is_gone_is_called_again_after_a_second() {
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, stream) = place.watched(now);
    drop(stream);
    assert_eq!(bach.goes_on(now), lost(SILENT));
    assert_eq!(bach.wakes_at(), Some(now + AGAIN_AFTER));
    assert_eq!(bach.goes_on(now), []);
    assert_eq!(bach.lines().count(), 0);
    let later = now + AGAIN_AFTER;
    assert_eq!(bach.goes_on(later), []);
    let mut stream = place.hears("bach-control 1\nwatch\n");
    says(&mut stream, &format!("{GREETING}{STATE}"));
    assert!(matches!(bach.goes_on(later)[..], [News::State(_)]));
}

#[test]
fn a_bach_that_is_not_there_is_said_each_time_it_was_looked_for() {
    let now = Instant::now();
    let path = std::env::temp_dir().join("bach-settings-nobody-listens");
    let mut bach = Bach::at(path, now);
    assert_eq!(bach.goes_on(now), lost(SILENT));
    assert_eq!(bach.goes_on(now + AGAIN_AFTER), lost(SILENT));
}

#[test]
fn what_bach_says_instead_of_its_state_is_put_in_words() {
    let refused = |code: &str| format!("{{\"refused\":{{\"code\":\"{code}\",\"text\":\"\"}}}}\n");
    let greeted = |told: &str| format!("{GREETING}{told}\n");
    for (told, why) in [
        (refused("busy"), BUSY),
        (greeted(refused("busy").trim_end()), BUSY),
        (refused("version"), OTHER),
        (refused("silent"), SILENT),
        ("bach 0.1, place 1 is lit\n".to_owned(), OTHER),
        ("{}\n".to_owned(), OTHER),
        (greeted("{\"state\":{}}"), STRANGE),
        ("x".repeat(LONGEST_LINE + 1), STRANGE),
        (greeted(&padded(LONGEST_LINE + 1)), STRANGE),
    ] {
        let place = Place::new();
        let now = Instant::now();
        let mut bach = Bach::at(place.path.clone(), now);
        assert_eq!(bach.goes_on(now), []);
        let mut stream = place.hears("bach-control 1\nwatch\n");
        let speaks = std::thread::spawn(move || {
            let _ = stream.write_all(told.as_bytes());
            stream
        });
        let begun = Instant::now();
        let news = loop {
            let news = bach.goes_on(now);
            if !news.is_empty() {
                break news;
            }
            assert!(begun.elapsed() < Duration::from_secs(10), "{why}");
        };
        assert_eq!(news, lost(why));
        drop(speaks.join().unwrap());
    }
}

#[test]
fn a_line_of_the_longest_length_is_heard() {
    let place = Place::new();
    let now = Instant::now();
    let mut bach = Bach::at(place.path.clone(), now);
    assert_eq!(bach.goes_on(now), []);
    let mut stream = place.hears("bach-control 1\nwatch\n");
    let told = format!("{GREETING}{}\n", padded(LONGEST_LINE));
    let speaks = std::thread::spawn(move || {
        says(&mut stream, &told);
        stream
    });
    let begun = Instant::now();
    let news = loop {
        let news = bach.goes_on(now);
        if !news.is_empty() {
            break news;
        }
        assert!(begun.elapsed() < Duration::from_secs(10));
    };
    assert!(matches!(news[..], [News::State(_)]));
    drop(speaks.join().unwrap());
}

#[test]
fn a_bach_that_says_no_state_in_time_is_called_again_and_a_quiet_one_is_not() {
    for says_first in ["", GREETING] {
        let place = Place::new();
        let now = Instant::now();
        let mut bach = Bach::at(place.path.clone(), now);
        assert_eq!(bach.goes_on(now), []);
        let mut stream = place.hears("bach-control 1\nwatch\n");
        says(&mut stream, says_first);
        assert_eq!(bach.goes_on(now), []);
        let late = now + ANSWERS_WITHIN;
        assert_eq!(bach.wakes_at(), Some(late));
        assert_eq!(bach.goes_on(late), lost(SILENT));
        assert_eq!(bach.wakes_at(), Some(late + AGAIN_AFTER));
    }
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, _stream) = place.watched(now);
    assert_eq!(bach.wakes_at(), None);
    assert_eq!(bach.goes_on(now + ANSWERS_WITHIN * 100), []);
}

#[test]
fn a_request_names_the_run_and_its_answer_is_told_once() {
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, _watched) = place.watched(now);
    for (does, request, answer, told) in [
        (Does::Keep(7), "keep 7\n", r#"{"done":{"trial":7}}"#, None),
        (
            Does::Revert(8),
            "revert 8\n",
            r#"{"refused":{"code":"trial","text":"another trial runs"}}"#,
            Some("another trial runs"),
        ),
    ] {
        bach.asks(&does, now).unwrap();
        assert_eq!(bach.goes_on(now), []);
        assert_eq!(bach.lines().count(), 2);
        let mut asked = place.hears(&format!("bach-control 1 00ff\n{request}"));
        says(&mut asked, GREETING);
        assert_eq!(bach.goes_on(now), []);
        says(&mut asked, &format!("{answer}\n"));
        let told = told.map(|text| Refused::new("trial", text));
        assert_eq!(bach.goes_on(now), [News::Answered(told)]);
        assert_eq!(bach.goes_on(now), []);
        assert_eq!(bach.lines().count(), 1);
    }
}

#[test]
fn a_turned_tablet_is_kept_and_both_answers_are_awaited() {
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, _watched) = place.watched(now);
    let done = "{\"done\":{}}\n";
    bach.asks(&Does::Rotate(Turn::Left), now).unwrap();
    assert_eq!(bach.goes_on(now), []);
    let mut asked = place.hears("bach-control 1 00ff\ntablet turned left\ntablet keep\n");
    says(&mut asked, &format!("{GREETING}{done}"));
    assert_eq!(bach.goes_on(now), []);
    says(&mut asked, done);
    assert_eq!(bach.goes_on(now), [News::Answered(None)]);
}

#[test]
fn a_request_without_an_answer_ends_after_a_while_or_when_the_line_closes() {
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, _watched) = place.watched(now);
    let unanswered = [News::Answered(Some(Refused::new(NO_ANSWER, "")))];
    bach.asks(&Does::Keep(1), now).unwrap();
    assert_eq!(bach.wakes_at(), Some(now + ANSWERS_WITHIN));
    assert_eq!(bach.goes_on(now), []);
    assert_eq!(bach.goes_on(now + ANSWERS_WITHIN), unanswered);
    drop(place.listener.accept().unwrap());
    bach.asks(&Does::Keep(1), now).unwrap();
    assert_eq!(bach.goes_on(now), []);
    let mut asked = place.hears("bach-control 1 00ff\nkeep 1\n");
    says(&mut asked, GREETING);
    drop(asked);
    assert_eq!(bach.goes_on(now), unanswered);
}

#[test]
fn nothing_is_asked_of_a_bach_that_did_not_greet() {
    let place = Place::new();
    let now = Instant::now();
    let mut bach = Bach::at(place.path.clone(), now);
    assert_eq!(
        bach.asks(&Does::Keep(1), now),
        Err(Refused::new(NO_ANSWER, ""))
    );
}

#[test]
fn what_is_asked_of_a_profile_is_one_line_whatever_was_typed() {
    let place = Place::new();
    let now = Instant::now();
    let (mut bach, _watched) = place.watched(now);
    let name = |name: &str| name.to_owned();
    for (does, line) in [
        (
            Does::Use {
                name: Some(name("Desk")),
                trial: None,
            },
            "profile use none \"Desk\"",
        ),
        (
            Does::Use {
                name: None,
                trial: Some(7),
            },
            "profile automatic 7",
        ),
        (Does::Save(name("Büro 2")), "profile save \"Büro 2\""),
        (Does::Save(name("a\" \"b\n")), "profile save \"a' 'b'\""),
        (
            Does::Rename(name("Desk"), name("Work")),
            "profile rename \"Desk\" \"Work\"",
        ),
        (Does::Delete(name("Desk")), "profile delete \"Desk\""),
    ] {
        bach.asks(&does, now).unwrap();
        assert_eq!(bach.goes_on(now), []);
        let mut asked = place.hears(&format!("bach-control 1 00ff\n{line}\n"));
        says(&mut asked, &format!("{GREETING}{{\"done\":{{}}}}\n"));
        assert_eq!(bach.goes_on(now), [News::Answered(None)]);
    }
}

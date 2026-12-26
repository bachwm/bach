#![expect(
    clippy::unwrap_used,
    reason = "a failure in a helper of this test fails the test"
)]

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

const GREETING: &str = r#"{"bach-control":1,"speaks":[1],"run":"00ff"}"#;
const SOON: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(5);
const PIECES: usize = 64;
const SCALE: &str = r#"{"setting":"scale","value":"1.5","from":"trial"}"#;
const GLOW: &str = r#"{"setting":"glow","value":"very \u001b[31m","from":"trial"}"#;
const PROMPT: &str = "Keep these settings?";

struct Stand {
    folder: PathBuf,
    listener: UnixListener,
    child: Child,
    out: Receiver<Vec<u8>>,
    read: Vec<u8>,
}

impl Stand {
    fn runs(name: &str, words: &[&str]) -> Stand {
        let folder =
            std::env::temp_dir().join(format!("bach-example-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let listener = UnixListener::bind(folder.join("bach.sock")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/bach-monitors.py");
        let mut child = Command::new("python3")
            .arg("-B")
            .arg(example)
            .args(words)
            .env("BACH_SOCKET", folder.join("bach.sock"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let (tell, out) = sync_channel(PIECES);
        spawn(move || {
            let mut piece = [0; 1024];
            while let Ok(length) = stdout.read(&mut piece) {
                let read = piece.get(..length).unwrap_or_default();
                if read.is_empty() || tell.send(read.to_vec()).is_err() {
                    return;
                }
            }
        });
        Stand {
            folder,
            listener,
            child,
            out,
            read: Vec::new(),
        }
    }

    fn connects(&mut self) -> Asks {
        let until = Instant::now() + SOON;
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(SOON)).unwrap();
                    stream.set_write_timeout(Some(SOON)).unwrap();
                    return Asks(BufReader::new(stream));
                }
                Err(e) => assert_eq!(e.kind(), ErrorKind::WouldBlock),
            }
            let over = self.child.try_wait().unwrap();
            assert_eq!(over, None, "the program ended before it connected");
            assert!(Instant::now() < until, "the program did not connect");
            sleep(SHORT);
        }
    }

    fn hears(&mut self, first: &str) -> Asks {
        let mut asks = self.connects();
        asks.told(&[first], GREETING);
        asks
    }

    fn until(&mut self, wanted: &str) -> String {
        let until = Instant::now() + SOON;
        loop {
            let read = String::from_utf8_lossy(&self.read).into_owned();
            if let Some(at) = read.find(wanted) {
                let through = at + wanted.len();
                self.read.drain(..through);
                return read.get(..through).unwrap().to_string();
            }
            let left = until.saturating_duration_since(Instant::now());
            let more = self.out.recv_timeout(left);
            assert!(more.is_ok(), "the program did not say {wanted:?}: {read:?}");
            self.read.extend(more.unwrap());
        }
    }

    fn answers(&mut self, answer: &str) {
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(answer.as_bytes()).unwrap();
    }

    fn signal(&self, name: &str) {
        let sent = Command::new("sh")
            .args(["-c", &format!("kill -{name} {}", self.child.id())])
            .status()
            .unwrap();
        assert!(sent.success());
    }

    fn stands_still(&self) {
        self.signal("STOP");
        let until = Instant::now() + SOON;
        let stat = format!("/proc/{}/stat", self.child.id());
        while !std::fs::read_to_string(&stat).unwrap().contains(") T ") {
            assert!(Instant::now() < until, "the program did not stand still");
            sleep(SHORT);
        }
    }

    fn ended(mut self) -> (bool, String, String) {
        let until = Instant::now() + SOON;
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < until, "the program did not end");
            sleep(SHORT);
        };
        while let Ok(more) = self.out.recv_timeout(SOON) {
            self.read.extend(more);
        }
        let told = String::from_utf8_lossy(&self.read).into_owned();
        (status.success(), told, self.complaint())
    }

    fn complaint(&mut self) -> String {
        let mut complaint = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut complaint);
        }
        complaint
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if std::thread::panicking() {
            eprintln!("the program complained: {}", self.complaint());
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

struct Asks(BufReader<UnixStream>);

impl Asks {
    fn heard(&mut self, lines: &[&str]) {
        for wanted in lines {
            let mut line = String::new();
            self.0.read_line(&mut line).unwrap();
            assert_eq!(line.trim_end(), *wanted);
        }
    }

    fn says(&mut self, answer: &str) {
        writeln!(self.0.get_mut(), "{answer}").unwrap();
    }

    fn told(&mut self, lines: &[&str], answer: &str) {
        self.heard(lines);
        self.says(answer);
    }
}

fn state_with(trial: Option<u64>, settings: &str, stands: bool) -> String {
    let trial = trial.map_or("null".to_string(), |number| {
        format!(r#"{{"number":{number},"left_ms":14000,"clock":1,"stands":{stands}}}"#)
    });
    format!(
        r#"{{"state":{{"monitors":[{{"id":3,"place":1,"name":"DEL-1","given":null,"port":"DP-1","plugged":true,"standing":"lit","why":null,"shows":null,"modes":[],"more_modes":0,"settings":[{settings}],"a later name":1}}],"more_monitors":0,"trial":{trial},"screens":"on","settings":{{}},"session":{{"locked":false}},"captured":[],"window_manager":null}}}}"#
    )
}

fn state(trial: Option<u64>, settings: &str) -> String {
    state_with(trial, settings, false)
}

fn scaled(name: &str) -> (Stand, Asks) {
    let mut stand = Stand::runs(name, &["set", "3@00ff", "scale", "1.5"]);
    let mut asking = stand.hears("bach-control 1 00ff");
    asking.told(&["state"], &state(None, ""));
    asking.told(
        &["change none", "monitor 3 scale 1.5", "apply"],
        r#"{"done":{"trial":7}}"#,
    );
    (stand, asking)
}

#[test]
fn the_example_joins_the_trial_it_saw_and_keeps_only_what_it_showed() {
    let mut stand = Stand::runs("keeps", &["set", "3@00ff", "scale", "1.5"]);
    let mut asking = stand.hears("bach-control 1 00ff");
    asking.told(&["state"], &state(Some(4), GLOW));
    asking.told(
        &["change 4", "monitor 3 scale 1.5", "apply"],
        r#"{"done":{"trial":7}}"#,
    );
    let mut watching = asking;
    let both = format!("{SCALE},{GLOW}");
    watching.told(&["watch"], &state(Some(7), &both));
    watching.heard(&["next"]);
    let shown = stand.until(PROMPT);
    for wanted in [
        r#"monitor 3@00ff "DEL-1""#,
        r#"scale "1.5" (trial)"#,
        r#"glow "very \u001b[31m" (trial)"#,
    ] {
        assert!(shown.contains(wanted), "{shown}");
    }
    stand.until("They go back in 14 s: ");
    watching.says(&state_with(Some(8), SCALE, true));
    watching.heard(&["next"]);
    let shown = stand.until(PROMPT);
    assert!(!shown.contains("glow"), "{shown}");
    stand.until("They stay while nobody can see the screens: ");
    stand.answers("what\n");
    stand.until("Please answer y or n: ");
    stand.answers("y\n");
    stand
        .hears("bach-control 1 00ff")
        .told(&["keep 8"], r#"{"done":{}}"#);
    let (well, _, complaint) = stand.ended();
    assert!(well, "{complaint}");
}

#[test]
fn the_example_takes_an_answer_for_the_trial_it_was_given_to() {
    let (mut stand, mut watching) = scaled("answer");
    watching.told(&["watch"], &state(Some(7), SCALE));
    watching.heard(&["next"]);
    stand.until("They go back in 14 s: ");
    stand.stands_still();
    stand.answers("y\n");
    watching.says(&state(Some(8), GLOW));
    stand.signal("CONT");
    stand.hears("bach-control 1 00ff").told(
        &["keep 7"],
        r#"{"refused":{"code":"trial","text":"another one runs","line":null}}"#,
    );
    let (well, _, complaint) = stand.ended();
    assert!(!well);
    assert!(complaint.contains("refused (trial)"), "{complaint}");
}

#[test]
fn the_example_settles_nothing_when_nobody_can_answer() {
    let (mut stand, mut watching) = scaled("closed");
    drop(stand.child.stdin.take());
    watching.told(&["watch"], &state(Some(8), GLOW));
    watching.heard(&["next"]);
    let mut more = String::new();
    watching.0.read_to_string(&mut more).unwrap();
    assert_eq!(more, "");
    let asks_more = stand.listener.accept().is_ok();
    let (well, told, complaint) = stand.ended();
    assert!(well, "{complaint}");
    assert!(!asks_more);
    assert!(told.contains("nobody answers"), "{told}");
}

#[test]
fn the_example_reverts_when_the_person_says_no() {
    let (mut stand, mut watching) = scaled("no");
    watching.told(&["watch"], &state(Some(7), SCALE));
    stand.until("They go back in 14 s: ");
    stand.answers("n\n");
    stand
        .hears("bach-control 1 00ff")
        .told(&["revert 7"], r#"{"done":{}}"#);
    let (well, _, complaint) = stand.ended();
    assert!(well, "{complaint}");
}

#[test]
fn the_example_hides_no_word_too_many_from_bach() {
    let words = ["set", "3@00ff", "mirror", "9@00ff", "10@00ff", "--keep"];
    let mut stand = Stand::runs("many", &words);
    stand.hears("bach-control 1 00ff").told(
        &["change none", "monitor 3 mirror 9 10@00ff", "apply"],
        r#"{"refused":{"code":"setting","text":"one monitor","line":1}}"#,
    );
    let (well, _, complaint) = stand.ended();
    assert!(!well);
    assert!(complaint.contains("refused (setting)"), "{complaint}");
}

#[test]
fn the_example_keeps_unasked_only_what_it_changed_itself() {
    let words = ["set", "3@00ff", "mirror", "9@00ff", "--keep"];
    let mut stand = Stand::runs("alone", &words);
    let mut asking = stand.hears("bach-control 1 00ff");
    let change = ["change none", "monitor 3 mirror 9", "apply"];
    asking.told(&change, r#"{"done":{"trial":7}}"#);
    asking.told(&["keep 7"], r#"{"done":{}}"#);
    let (well, told, complaint) = stand.ended();
    assert!(well, "{complaint}");
    assert_eq!(told, "kept\n");

    let mut stand = Stand::runs("joined", &words);
    stand.hears("bach-control 1 00ff").told(
        &change,
        r#"{"refused":{"code":"trial","text":"another one runs","line":null}}"#,
    );
    let (well, _, complaint) = stand.ended();
    assert!(!well);
    assert!(
        complaint.contains("refused (trial): another one runs"),
        "{complaint}"
    );
}

#[test]
fn the_example_changes_nothing_with_a_number_of_another_run() {
    let mut stand = Stand::runs("run", &["set", "3@00aa", "scale", "1.5", "--keep"]);
    let mut asking = stand.connects();
    asking.told(
        &["bach-control 1 00aa"],
        r#"{"refused":{"code":"run","text":"this is another run","line":null}}"#,
    );
    let mut more = String::new();
    asking.0.read_to_string(&mut more).unwrap();
    assert_eq!(more, "");
    let (well, _, complaint) = stand.ended();
    assert!(!well);
    assert!(complaint.contains("refused (run)"), "{complaint}");

    for words in [
        ["set", "3@00ff", "mirror", "9@00aa"],
        ["set", "3", "scale", "1.5"],
        ["set", "3@00ff", "mirror", "9"],
    ] {
        let (well, _, complaint) = Stand::runs("id", &words).ended();
        assert!(!well);
        assert!(complaint.contains("list"), "{complaint}");
    }
}

#[test]
fn the_example_ends_when_the_trial_is_over() {
    let (stand, mut watching) = scaled("over");
    watching.told(&["watch"], &state(None, ""));
    let (well, told, complaint) = stand.ended();
    assert!(well, "{complaint}");
    assert!(told.contains("nothing is on trial any more"), "{told}");

    let (mut stand, mut watching) = scaled("later");
    watching.told(&["watch"], &state(Some(7), SCALE));
    stand.until(PROMPT);
    watching.told(&["next"], &state(None, ""));
    let (well, told, complaint) = stand.ended();
    assert!(well, "{complaint}");
    assert!(told.contains("nothing is on trial any more"), "{told}");
}

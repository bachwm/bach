use std::io::IsTerminal;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::json::Json;
use crate::{FIRST_VERSION, Talk};

const ASK: &str = "logout ask\n";
const OPEN: &str = "logout open\n";
const END: &str = "logout end\n";
const END_ANYWAY: &str = "logout end anyway\n";
const DONE: &str = "{\"done\":";
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
const NAMED_MOST: usize = 20;
const IN_A_TERMINAL: &str = "your apps are asked to close, this terminal too; you are logged out once all are closed, or stay logged in when one is still open after a minute\n";
const IN_A_TERMINAL_ANYWAY: &str = "your apps are asked to close, this terminal too; you are logged out once all are closed, and in 10 seconds in any case: what is not saved by then is lost\n";
const ENDS: &str = "you are being logged out\n";

pub struct Patience {
    pub begins_after: Duration,
    pub looks_every: Duration,
    pub waits: Duration,
    pub answers_within: Duration,
}

impl Patience {
    fn usual(anyway: bool) -> Patience {
        Patience {
            begins_after: Duration::from_millis(300),
            looks_every: Duration::from_millis(200),
            waits: Duration::from_secs(if anyway { 10 } else { 60 }),
            answers_within: ANSWERS_WITHIN,
        }
    }
}

pub fn log_out(path: &Path, anyway: bool) -> Result<String, String> {
    if std::io::stdout().is_terminal() {
        let now = Talk::begin_within(path, FIRST_VERSION, Some(ANSWERS_WITHIN))?.says(OPEN)?;
        told_open(&now)?;
        return goes_on_alone(path, anyway);
    }
    waits_and_ends(path, anyway, &Patience::usual(anyway))
}

fn goes_on_alone(path: &Path, anyway: bool) -> Result<String, String> {
    let failed = |error| format!("cannot go on without the terminal: {error}");
    let mut command = Command::new(std::env::current_exe().map_err(failed)?);
    command.arg("logout");
    if anyway {
        command.arg("--anyway");
    }
    command
        .arg("--socket")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(failed)?;
    let told = if anyway {
        IN_A_TERMINAL_ANYWAY
    } else {
        IN_A_TERMINAL
    };
    Ok(told.to_string())
}

fn waits_and_ends(path: &Path, anyway: bool, patience: &Patience) -> Result<String, String> {
    std::thread::sleep(patience.begins_after);
    let within = Some(patience.answers_within);
    let mut talk = Talk::begin_within(path, FIRST_VERSION, within)?;
    told_open(&talk.says(ASK)?)?;
    let asked = Instant::now();
    loop {
        let late = asked.elapsed() >= patience.waits;
        let ended = talk.says(if late && anyway { END_ANYWAY } else { END })?;
        if ended.starts_with(DONE) {
            return Ok(ENDS.to_string());
        }
        let open = told_open(&ended)?;
        if late {
            return Err(format!(
                "still open, so you stay logged in: {}; `bachctl logout --anyway` does not wait for them",
                open.join(", ")
            ));
        }
        std::thread::sleep(patience.looks_every);
    }
}

fn told_open(answer: &str) -> Result<Vec<String>, String> {
    let told = Json::read(answer).ok_or_else(|| refusal(answer))?;
    let Some(Json::List(open)) = told.get("open") else {
        return Err(refusal(answer));
    };
    let named = |window: &Json| {
        let word = |name| window.get(name).and_then(Json::text).unwrap_or_default();
        match (word("title"), word("app")) {
            ("", "") => "a window without a name".to_string(),
            ("", name) | (name, _) => name.to_string(),
        }
    };
    Ok(open.iter().take(NAMED_MOST).map(named).collect())
}

fn refusal(answer: &str) -> String {
    let told = Json::read(answer);
    let text = told
        .as_ref()
        .and_then(|told| told.get("refused")?.get("text")?.text());
    format!(
        "Bach did not log out: {}",
        text.unwrap_or(answer.trim_end())
    )
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};

    use super::*;

    const GREETING: &str = "{\"bach-control\":1,\"speaks\":[1],\"run\":\"1\"}";
    const NOTES: &str = "{\"open\":[{\"title\":\"notes.md\",\"app\":\"edit\"},{\"title\":\"\",\"app\":\"mail\"}],\"more_open\":0}";
    const LOCKED: &str = "{\"refused\":{\"code\":\"locked\",\"text\":\"it is locked\"}}";

    fn talk(name: &str, anyway: bool, answers: &[&str]) -> (Result<String, String>, Vec<String>) {
        let own = std::process::id();
        let path = std::env::temp_dir().join(format!("bachctl-logout-{own}-{name}"));
        let _ = std::fs::remove_file(&path);
        let heard = UnixListener::bind(&path).unwrap();
        let answers: Vec<String> = answers.iter().map(|line| format!("{line}\n")).collect();
        let bach = std::thread::spawn(move || {
            let mut stream = BufReader::new(heard.accept().unwrap().0);
            let mut asked = Vec::new();
            let mut answers = answers.into_iter();
            let mut line = String::new();
            while stream.read_line(&mut line).unwrap_or(0) > 0 {
                asked.push(std::mem::take(&mut line).trim_end().to_string());
                let answer = answers.next().unwrap_or_else(|| format!("{NOTES}\n"));
                stream.get_mut().write_all(answer.as_bytes()).unwrap();
            }
            asked
        });
        let patience = Patience {
            begins_after: Duration::ZERO,
            looks_every: Duration::from_millis(1),
            waits: Duration::from_millis(50),
            answers_within: Duration::from_millis(500),
        };
        let ended = waits_and_ends(&path, anyway, &patience);
        std::fs::remove_file(&path).unwrap();
        (ended, bach.join().unwrap())
    }

    #[test]
    fn bach_ends_once_the_last_window_is_closed() {
        let answers = [GREETING, NOTES, NOTES, NOTES, "{\"done\":{}}"];
        let (ended, asked) = talk("closes", false, &answers);
        assert_eq!(ended, Ok(ENDS.to_string()));
        let words = ["bach-control 1", "logout ask", "logout end"];
        assert_eq!(asked, [&words[..], &["logout end"; 2]].concat());
    }

    #[test]
    fn a_window_that_stays_is_named_and_bach_goes_on() {
        let (ended, asked) = talk("stays", false, &[GREETING]);
        let why = ended.unwrap_err();
        assert!(why.contains("notes.md, mail"), "{why}");
        assert!(!asked.contains(&"logout end anyway".to_string()));
        assert_eq!(asked.iter().filter(|line| *line == "logout ask").count(), 1);
    }

    #[test]
    fn with_anyway_a_window_that_stays_is_asked_first_and_then_not_waited_for() {
        let (_, asked) = talk("anyway", true, &[GREETING]);
        assert_eq!(asked.get(1).map(String::as_str), Some("logout ask"));
        assert_eq!(asked.last().map(String::as_str), Some("logout end anyway"));
    }

    #[test]
    fn a_bach_that_does_not_answer_is_not_waited_for() {
        let greeting = format!("{GREETING}\n");
        for (name, greeting, millis, heard) in [
            ("mute", "", 20, "bach-control 1\n"),
            ("stuck", &*greeting, 500, "bach-control 1\nlogout ask\n"),
        ] {
            let own = std::process::id();
            let path = std::env::temp_dir().join(format!("bachctl-logout-{own}-{name}"));
            let _ = std::fs::remove_file(&path);
            let hears = UnixListener::bind(&path).unwrap();
            let greeting = greeting.to_string();
            let bach = std::thread::spawn(move || {
                let mut stream = BufReader::new(hears.accept().unwrap().0);
                let mut lines = String::new();
                stream.read_line(&mut lines).unwrap();
                stream.get_mut().write_all(greeting.as_bytes()).unwrap();
                while stream.read_line(&mut lines).unwrap_or(0) > 0 {}
                lines
            });
            let patience = Patience {
                begins_after: Duration::ZERO,
                looks_every: Duration::from_millis(1),
                waits: Duration::from_secs(60),
                answers_within: Duration::from_millis(millis),
            };
            assert!(waits_and_ends(&path, true, &patience).is_err());
            std::fs::remove_file(&path).unwrap();
            assert_eq!(bach.join().unwrap(), heard);
        }
    }

    #[test]
    fn the_time_for_the_apps_begins_once_they_are_asked() {
        let path = std::env::temp_dir().join(format!("bachctl-logout-{}-slow", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let hears = UnixListener::bind(&path).unwrap();
        let bach = std::thread::spawn(move || {
            let mut stream = BufReader::new(hears.accept().unwrap().0);
            let mut line = String::new();
            let mut answers = |stream: &mut BufReader<UnixStream>, answer: &str| {
                line.clear();
                stream.read_line(&mut line).unwrap();
                let answer = format!("{answer}\n");
                stream.get_mut().write_all(answer.as_bytes()).unwrap();
                line.clone()
            };
            std::thread::sleep(Duration::from_millis(100));
            answers(&mut stream, GREETING);
            std::thread::sleep(Duration::from_millis(100));
            let asked = Instant::now();
            answers(&mut stream, NOTES);
            while answers(&mut stream, NOTES) == "logout end\n" {}
            asked.elapsed()
        });
        let patience = Patience {
            begins_after: Duration::ZERO,
            looks_every: Duration::from_millis(1),
            waits: Duration::from_millis(100),
            answers_within: Duration::from_secs(5),
        };
        let _ = waits_and_ends(&path, true, &patience);
        std::fs::remove_file(&path).unwrap();
        assert!(bach.join().unwrap() >= Duration::from_millis(100));
    }

    #[test]
    fn a_refusal_is_told_in_its_own_words() {
        for answers in [&[GREETING, LOCKED][..], &[GREETING, NOTES, LOCKED]] {
            let (ended, _) = talk("locked", false, answers);
            let why = "Bach did not log out: it is locked".to_string();
            assert_eq!(ended, Err(why));
        }
    }
}

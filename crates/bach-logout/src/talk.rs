use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

const ANSWERS_WITHIN: Duration = Duration::from_secs(2);
const LONGEST: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub window: u64,
    pub title: String,
    pub app: String,
}

pub struct Session {
    line: BufReader<UnixStream>,
}

impl Session {
    pub fn reached(socket: &Path) -> Result<Self, String> {
        let failed = |error| format!("cannot reach Bach: {error}");
        let line = UnixStream::connect(socket).map_err(failed)?;
        line.set_read_timeout(Some(ANSWERS_WITHIN))
            .map_err(failed)?;
        line.set_write_timeout(Some(ANSWERS_WITHIN))
            .map_err(failed)?;
        let line = BufReader::new(line);
        let mut session = Self { line };
        session.says("bach-control 1")?;
        Ok(session)
    }

    fn says(&mut self, asked: &str) -> Result<Value, String> {
        let failed = |error| format!("Bach does not answer: {error}");
        let asked = format!("{asked}\n");
        let line = self.line.get_mut();
        line.write_all(asked.as_bytes()).map_err(failed)?;
        let mut answer = Vec::new();
        let mut one = self.line.by_ref().take(LONGEST);
        one.read_until(b'\n', &mut answer).map_err(failed)?;
        let told: Value = serde_json::from_slice(&answer)
            .map_err(|_| "Bach gave no answer that can be read".to_owned())?;
        let refused = told.get("refused").and_then(|refused| refused.get("text"));
        match refused.and_then(Value::as_str) {
            Some(why) => Err(why.to_owned()),
            None => Ok(told),
        }
    }

    fn told(&mut self, asked: &str) -> Result<Option<Vec<Open>>, String> {
        let told = self.says(asked)?;
        if told.get("done").is_some() {
            return Ok(None);
        }
        let open = told.get("open").and_then(Value::as_array);
        let open = open.ok_or("Bach did not say what is open")?.iter();
        let word = |window: &Value, name: &str| {
            let word = window.get(name).and_then(Value::as_str);
            word.unwrap_or_default().to_owned()
        };
        let named = open.map(|window| Open {
            window: window.get("window").and_then(Value::as_u64).unwrap_or(0),
            title: word(window, "title"),
            app: word(window, "app"),
        });
        Ok(Some(named.collect()))
    }

    pub fn asks_all(&mut self) -> Result<(), String> {
        self.told("logout ask").map(drop)
    }

    pub fn open(&mut self) -> Result<Vec<Open>, String> {
        self.told("logout open").map(Option::unwrap_or_default)
    }

    pub fn goes_to(&mut self, window: u64) -> Result<(), String> {
        self.told(&format!("logout show {window}")).map(drop)
    }

    pub fn ends(&mut self) -> Result<Option<Vec<Open>>, String> {
        self.told("logout end")
    }

    pub fn ends_anyway(&mut self) -> Result<(), String> {
        self.told("logout end anyway").map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::thread;

    use super::*;

    #[test]
    fn what_bach_tells_is_read_and_a_refusal_keeps_its_words() {
        let answers = [
            ("bach-control 1", r#"{"bach-control":1,"speaks":[1]}"#),
            (
                "logout end",
                r#"{"open":[{"window":4,"title":"a","app":"b"}],"more_open":0}"#,
            ),
            ("logout show 4", r#"{"open":[],"more_open":0}"#),
            ("logout end", r#"{"done":{}}"#),
            (
                "logout open",
                r#"{"refused":{"code":"locked","text":"no"}}"#,
            ),
        ];
        let path = std::env::temp_dir().join(format!("bach-logout-talk-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let hears = UnixListener::bind(&path).unwrap();
        let bach = thread::spawn(move || {
            let mut line = BufReader::new(hears.accept().unwrap().0);
            for (asked, answer) in answers {
                let mut heard = String::new();
                line.read_line(&mut heard).unwrap();
                assert_eq!(heard.trim_end(), asked);
                let answer = format!("{answer}\n");
                line.get_mut().write_all(answer.as_bytes()).unwrap();
            }
        });
        let mut session = Session::reached(&path).unwrap();
        let open = session.ends().unwrap().unwrap();
        let first = &open[0];
        assert_eq!((first.window, &*first.title, &*first.app), (4, "a", "b"));
        session.goes_to(4).unwrap();
        assert_eq!(session.ends(), Ok(None));
        assert_eq!(session.open(), Err("no".to_owned()));
        bach.join().unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}

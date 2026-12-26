use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use bach_screenshot::pick::{Area, Window};
use serde_json::Value;

const ASKS: &[u8] = b"bach-control 1\n";
const WINDOWS: &[u8] = b"windows\n";
const ANSWERS_WITHIN: Duration = Duration::from_secs(1);
const LONGEST: u64 = 1 << 20;

fn windows_in(answer: &Value) -> Option<Vec<Window>> {
    let windows = answer.get("windows")?.as_array()?.iter();
    let seen = windows.filter_map(|window| {
        let seen = window.get("seen")?;
        let part = |name: &str| seen.get(name)?.as_f64();
        Some(Window {
            area: Area {
                x: part("x")?,
                y: part("y")?,
                width: part("width")?,
                height: part("height")?,
            },
            active: window.get("active").and_then(Value::as_bool) == Some(true),
        })
    });
    Some(seen.collect())
}

pub fn windows(socket: &Path) -> Option<Vec<Window>> {
    let mut line = UnixStream::connect(socket).ok()?;
    line.set_read_timeout(Some(ANSWERS_WITHIN)).ok()?;
    line.set_write_timeout(Some(ANSWERS_WITHIN)).ok()?;
    let mut answers = BufReader::new(line.try_clone().ok()?);
    let mut says = |asked: &[u8]| {
        line.write_all(asked).ok()?;
        let mut answer = Vec::new();
        let mut one = answers.by_ref().take(LONGEST);
        one.read_until(b'\n', &mut answer).ok()?;
        serde_json::from_slice::<Value>(&answer).ok()
    };
    says(ASKS)?;
    windows_in(&says(WINDOWS)?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::thread;

    use super::*;

    fn answered(answer: String) -> Option<Vec<Window>> {
        let name = format!(
            "bach-screenshot-told-{}-{}",
            std::process::id(),
            answer.len()
        );
        let path = std::env::temp_dir().join(name);
        let listener = UnixListener::bind(&path).unwrap();
        let bach = thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            assert_eq!(lines.next().unwrap().unwrap(), "bach-control 1");
            stream.write_all(b"{\"bach-control\":1}\n").unwrap();
            assert_eq!(lines.next().unwrap().unwrap(), "windows");
            stream.write_all(answer.as_bytes()).unwrap();
        });
        let told = windows(&path);
        bach.join().unwrap();
        fs::remove_file(path).unwrap();
        told
    }

    #[test]
    fn the_windows_that_can_be_seen_are_read_as_the_page_of_interfaces_shows_them() {
        let page = include_str!("../../../docs/interfaces.md");
        let mut examples = page.split("```json\n").skip(1);
        let example = examples
            .find(|example| example.starts_with("{\"windows\""))
            .unwrap();
        let example = example.split("```").next().unwrap().replace('\n', "");
        let notes = Window {
            area: Area {
                x: 0.0,
                y: 24.0,
                width: 960.0,
                height: 1056.0,
            },
            active: true,
        };
        assert_eq!(answered(example + "\n"), Some(vec![notes]));
    }

    #[test]
    fn an_answer_without_windows_tells_none() {
        assert_eq!(answered("{\"refused\":{}}\n".to_owned()), None);
        assert_eq!(answered("nonsense".to_owned()), None);
        assert_eq!(windows(Path::new("/nowhere")), None);
    }
}

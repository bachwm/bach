use super::changing::{self, Done};
use super::json;
use super::spoken::{Code, refused_at};
use super::windows::WINDOWS_MOST;
use crate::wayland::OpenTold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    Ask,
    Open,
    Show(u64),
    End,
    EndAnyway,
}

impl Leaving {
    pub fn ends(self, all_closed: bool) -> bool {
        match self {
            Self::Ask | Self::Open | Self::Show(_) => false,
            Self::End => all_closed,
            Self::EndAnyway => true,
        }
    }
}

pub fn asked(line: &[u8]) -> Option<Leaving> {
    match line {
        b"logout ask" => Some(Leaving::Ask),
        b"logout open" => Some(Leaving::Open),
        b"logout end" => Some(Leaving::End),
        b"logout end anyway" => Some(Leaving::EndAnyway),
        _ => {
            let window = line.strip_prefix(b"logout show ")?;
            let digits = window.iter().all(u8::is_ascii_digit);
            let window = str::from_utf8(window).ok().filter(|_| digits)?;
            window.parse().ok().map(Leaving::Show)
        }
    }
}

pub fn answered(asked: Leaving, windows: &[OpenTold]) -> (String, bool) {
    if asked.ends(windows.is_empty()) {
        (ends(), true)
    } else {
        (open(windows), false)
    }
}

pub fn open(windows: &[OpenTold]) -> String {
    let mut line = String::new();
    json::object(&mut line, |object| {
        object.list("open", |list| {
            for window in windows.iter().take(WINDOWS_MOST) {
                list.object(|object| {
                    object.number("window", Some(window.window));
                    object.text("title", Some(&window.title));
                    object.text("app", Some(&window.app));
                });
            }
        });
        let more = windows.len().saturating_sub(WINDOWS_MOST);
        object.count("more_open", more);
    });
    line.push('\n');
    line
}

pub fn ends() -> String {
    changing::answer(Ok(Done::Settled))
}

pub fn locked() -> String {
    refused_at(
        Code::Locked,
        None,
        "the session is locked, and logging out waits until it is open",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_opens_at_the_last_moment_keeps_the_session() {
        let ends = |line: &[u8], all_closed| asked(line).unwrap().ends(all_closed);
        assert!(ends(b"logout end", true));
        assert!(!ends(b"logout end", false));
        assert!(ends(b"logout end anyway", false));
        for line in [&b"logout ask"[..], b"logout open", b"logout show 4"] {
            assert!(!ends(line, true));
        }
    }
}

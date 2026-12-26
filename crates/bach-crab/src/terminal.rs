use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::{OptionalActions, Termios, tcgetattr, tcgetwinsize, tcsetattr};

const MOST_COLUMNS: usize = 1000;
const MOST_ROWS: usize = 500;
const REST_OF_A_KEY: Duration = Duration::from_millis(60);
const LONGEST_KEY: usize = 64;
const OPENS: &str = "\u{1b}[?1049h\u{1b}[?25l\u{1b}[?7l";
const CLOSES: &str = "\u{1b}[0m\u{1b}[?7h\u{1b}[?25h\u{1b}[?1049l";
const FRAME_BEGINS: &str = "\u{1b}[?2026h";
const FRAME_ENDS: &str = "\u{1b}[?2026l";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Jump,
    Pause,
    Quiet,
    Leave,
}

pub struct Terminal {
    before: Termios,
    begun: Vec<u8>,
    since: Instant,
}

impl Terminal {
    pub fn open() -> Result<Terminal, String> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err("the crab needs a terminal to live in".to_string());
        }
        let failed = |e: rustix::io::Errno| format!("cannot set the terminal up: {e}");
        let before = tcgetattr(io::stdin()).map_err(failed)?;
        let mut raw = before.clone();
        raw.make_raw();
        tcsetattr(io::stdin(), OptionalActions::Flush, &raw).map_err(failed)?;
        let terminal = Terminal {
            before,
            begun: Vec::new(),
            since: Instant::now(),
        };
        put(OPENS).map_err(|e| format!("cannot write to the terminal: {e}"))?;
        Ok(terminal)
    }

    pub fn size(&self) -> (usize, usize) {
        tcgetwinsize(io::stdout()).map_or((80, 24), |size| {
            bounded(size.ws_col.into(), size.ws_row.into())
        })
    }

    pub fn show(&self, frame: &str) -> io::Result<()> {
        if frame.is_empty() {
            return Ok(());
        }
        put(&format!("{FRAME_BEGINS}{frame}{FRAME_ENDS}"))
    }

    pub fn keys(&mut self, wait: Duration) -> Vec<Key> {
        let input = io::stdin();
        let mut asked = [PollFd::new(&input, PollFlags::IN)];
        let wait = Timespec {
            tv_sec: i64::try_from(wait.as_secs()).unwrap_or(0),
            tv_nsec: i64::from(wait.subsec_nanos()),
        };
        match poll(&mut asked, Some(&wait)) {
            Ok(0) => {
                let waited = self.since.elapsed() > REST_OF_A_KEY;
                return if waited {
                    left_alone(&mut self.begun)
                } else {
                    Vec::new()
                };
            }
            Err(rustix::io::Errno::INTR) => return Vec::new(),
            Ok(_) => {}
            Err(_) => return vec![Key::Leave],
        }
        let mut bytes = [0_u8; 256];
        match rustix::io::read(&input, &mut bytes) {
            Ok(0) => vec![Key::Leave],
            Ok(count) => {
                self.since = Instant::now();
                self.begun
                    .extend_from_slice(bytes.get(..count).unwrap_or_default());
                pressed(&mut self.begun)
            }
            Err(rustix::io::Errno::INTR | rustix::io::Errno::AGAIN) => Vec::new(),
            Err(_) => vec![Key::Leave],
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = put(CLOSES);
        let _ = tcsetattr(io::stdin(), OptionalActions::Flush, &self.before);
    }
}

fn put(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

fn bounded(columns: usize, rows: usize) -> (usize, usize) {
    (columns.min(MOST_COLUMNS), rows.min(MOST_ROWS))
}

fn left_alone(begun: &mut Vec<u8>) -> Vec<Key> {
    let escape = begun.as_slice() == [0x1b];
    begun.clear();
    escape.then_some(Key::Leave).into_iter().collect()
}

fn pressed(begun: &mut Vec<u8>) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut bytes = begun.as_slice();
    loop {
        let (key, rest) = match bytes {
            [] | [0x1b] => break,
            [0x1b, b'[' | b'O', rest @ ..] => {
                let Some(end) = rest.iter().position(|byte| (0x40..=0x7e).contains(byte)) else {
                    break;
                };
                let up = rest.get(..=end) == Some(b"A");
                let rest = rest.get(end.saturating_add(1)..).unwrap_or_default();
                (up.then_some(Key::Jump), rest)
            }
            [0x1b, _, rest @ ..] => (None, rest),
            [byte, rest @ ..] => (named(*byte), rest),
        };
        keys.extend(key);
        bytes = rest;
    }
    let rest = bytes.to_vec();
    *begun = if rest.len() > LONGEST_KEY {
        Vec::new()
    } else {
        rest
    };
    keys
}

fn named(byte: u8) -> Option<Key> {
    match byte {
        b' ' | b'\r' | b'k' | b'w' => Some(Key::Jump),
        b'p' => Some(Key::Pause),
        b'm' => Some(Key::Quiet),
        b'q' | 0x03 | 0x04 => Some(Key::Leave),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(bytes: &[u8]) -> Vec<Key> {
        let mut begun = bytes.to_vec();
        let mut keys = pressed(&mut begun);
        keys.extend(left_alone(&mut begun));
        keys
    }

    #[test]
    fn keys_are_told_apart_also_when_they_come_together() {
        assert_eq!(told(b" "), [Key::Jump]);
        assert_eq!(told(b"\x1b[A"), [Key::Jump]);
        assert_eq!(told(b"\x1bOA"), [Key::Jump]);
        assert_eq!(told(b"\x1b"), [Key::Leave]);
        assert_eq!(told(b"\x03"), [Key::Leave]);
        assert_eq!(
            told(b"\x1b[Bp\x1b[1;5C m"),
            [Key::Pause, Key::Jump, Key::Quiet]
        );
        assert_eq!(told(b"\x1b[200"), []);
        assert_eq!(told(b"\x1bqx"), []);
    }

    #[test]
    fn an_arrow_that_comes_in_two_pieces_is_still_an_arrow() {
        for cut in [1, 2] {
            let (first, second) = b"\x1b[A".split_at(cut);
            let mut begun = first.to_vec();
            assert_eq!(pressed(&mut begun), []);
            begun.extend_from_slice(second);
            assert_eq!(pressed(&mut begun), [Key::Jump]);
            assert!(begun.is_empty());
        }
    }

    #[test]
    fn a_key_that_never_ends_is_forgotten() {
        let mut begun = b"\x1b[".to_vec();
        begun.extend_from_slice(&[b'1'; 200]);
        assert_eq!(pressed(&mut begun), []);
        assert!(begun.is_empty());
    }

    #[test]
    fn a_terminal_that_claims_to_be_huge_gets_a_bounded_picture() {
        assert_eq!(bounded(10_000, 10_000), (MOST_COLUMNS, MOST_ROWS));
        assert_eq!(bounded(120, 40), (120, 40));
    }
}

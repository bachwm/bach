use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;
use std::str::{self, FromStr};

use bach_secret::LONGEST;

use super::rules::{Kind, Word};

const LONGEST_NAME: usize = 255;
const WRONG_FORM: &str = "it sent a message in the wrong form";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FromBach {
    Login { remembers: bool, guard: PathBuf },
    Program(u64),
}

pub fn from_bach(message: &[u8]) -> Option<FromBach> {
    let (word, rest) = str::from_utf8(message).ok()?.split_once(' ')?;
    if word == "program" {
        return number(rest).map(FromBach::Program);
    }
    let (remembers, guard) = match (word, rest.split_once(' ')?) {
        ("login", ("remembers", guard)) => (true, guard),
        ("login", ("forgets", guard)) => (false, guard),
        _ => return None,
    };
    let guard = PathBuf::from(guard);
    guard
        .is_absolute()
        .then_some(FromBach::Login { remembers, guard })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromProgram<'a> {
    Name(u32, &'a [u8]),
    Answer(u32, &'a [u8]),
    Choose(u32, usize),
    Cancel,
}

pub fn from_program(message: &[u8], sessions: usize) -> Result<FromProgram<'_>, &'static str> {
    if message == b"cancel" {
        return Ok(FromProgram::Cancel);
    }
    let mut parts = message.splitn(3, |byte| *byte == b' ');
    let mut part = || parts.next().ok_or(WRONG_FORM);
    let word = part()?;
    if ![&b"name"[..], b"answer", b"choose"].contains(&word) {
        return Err("it said a word that the guard does not know");
    }
    let question = str::from_utf8(part()?).ok().and_then(number);
    let question = question.ok_or(WRONG_FORM)?;
    let typed = part()?;
    let is_text = |longest| typed.len() <= longest && !typed.contains(&0);
    let text = str::from_utf8(typed).map_err(|_| WRONG_FORM)?;
    match word {
        b"name" if is_text(LONGEST_NAME) && !text.contains(char::is_control) => {
            Ok(FromProgram::Name(question, typed))
        }
        b"answer" if is_text(LONGEST) => Ok(FromProgram::Answer(question, typed)),
        b"choose" => match number(text) {
            Some(choice) if (1..=sessions).contains(&choice) => {
                Ok(FromProgram::Choose(question, choice))
            }
            _ => Err("it chose a session that is not on the list"),
        },
        _ => Err(WRONG_FORM),
    }
}

fn number<N: FromStr>(digits: &str) -> Option<N> {
    let all = digits.bytes().all(|digit| digit.is_ascii_digit());
    all.then(|| digits.parse().ok())?
}

impl Display for Word {
    fn fmt(&self, to: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Word::Ask { number, kind, text } => {
                let kind = match kind {
                    Kind::Name => "name",
                    Kind::Secret => "secret",
                    Kind::Open => "open",
                    Kind::Session => "session",
                };
                write!(to, "ask {number} {kind}")?;
                if !text.is_empty() {
                    write!(to, " {text}")?;
                }
                Ok(())
            }
            Word::Checking => to.write_str("checking"),
            Word::Wrong(why) => write!(to, "wrong {why}"),
            Word::Says(text) => write!(to, "says {text}"),
            Word::Starting => to.write_str("starting"),
            Word::Unable(why) => write!(to, "unable {why}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_program_says_four_things() {
        for (message, meant) in [
            ("name 1 kim", FromProgram::Name(1, b"kim")),
            ("name 1 ", FromProgram::Name(1, b"")),
            (
                "answer 2  two  words ",
                FromProgram::Answer(2, b" two  words "),
            ),
            ("answer 2 ", FromProgram::Answer(2, b"")),
            ("choose 4294967295 64", FromProgram::Choose(u32::MAX, 64)),
            ("cancel", FromProgram::Cancel),
        ] {
            assert_eq!(from_program(message.as_bytes(), 64), Ok(meant));
        }
        let longest = [b"answer 7 ", &[b'x'; LONGEST][..]].concat();
        assert!(from_program(&longest, 1).is_ok());
    }

    #[test]
    fn everything_else_breaks_the_contract_and_is_never_repeated() {
        let long = |word: &[u8], length| [word, &vec![b'x'; length][..]].concat();
        let (answer, name) = (
            long(b"answer 1 ", LONGEST + 1),
            long(b"name 1 ", LONGEST_NAME + 1),
        );
        for message in [
            &b""[..],
            b"name",
            b"name kim",
            b"name x hunter2",
            b"name -1 kim",
            b"name +1 kim",
            b"name  kim",
            b"name 4294967296 kim",
            b"name 1 hunter2\n",
            b"answer",
            b"answer 1",
            b"answer 1 a\0b",
            b"answer 1 \xff",
            b"choose 1",
            b"choose 1 0",
            b"choose 1 3",
            b"choose 1 two",
            b"choose 1 1 1",
            b"cancel ",
            b"password hunter2",
            &answer,
            &name,
        ] {
            let why = from_program(message, 2).expect_err("a message that breaks the contract");
            assert!(!why.contains("hunter2"), "{why}");
        }
    }

    #[test]
    fn bach_says_how_to_begin_and_which_program_comes() {
        let login = |remembers| FromBach::Login {
            remembers,
            guard: PathBuf::from("/a b/bach-guard"),
        };
        for (message, meant) in [
            ("login remembers /a b/bach-guard", Some(login(true))),
            ("login forgets /a b/bach-guard", Some(login(false))),
            ("program 9", Some(FromBach::Program(9))),
            ("login", None),
            ("login remembers", None),
            ("login remembers bach-guard", None),
            ("login keeps /x", None),
            ("program", None),
            ("program x", None),
            ("lock 1 1", None),
        ] {
            assert_eq!(from_bach(message.as_bytes()), meant, "{message}");
        }
    }

    #[test]
    fn a_question_is_written_with_its_number() {
        let ask = |kind, text: &str| {
            let text = text.to_string();
            let number = 7;
            Word::Ask { number, kind, text }.to_string()
        };
        assert_eq!(ask(Kind::Name, ""), "ask 7 name");
        assert_eq!(ask(Kind::Session, ""), "ask 7 session");
        assert_eq!(ask(Kind::Secret, "Password:"), "ask 7 secret Password:");
        assert_eq!(ask(Kind::Open, ""), "ask 7 open");
        assert_eq!(Word::Checking.to_string(), "checking");
        assert_eq!(Word::Starting.to_string(), "starting");
    }
}

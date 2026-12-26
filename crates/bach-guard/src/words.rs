use std::str;

use bach_secret::LONGEST;

use crate::rules::Note;

pub const MESSAGE: usize = 1_024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromProgram<'a> {
    Password(&'a [u8]),
    Typing,
    Empty(u32),
}

pub fn from_program(message: &[u8]) -> Result<FromProgram<'_>, &'static str> {
    if message == b"typing" {
        return Ok(FromProgram::Typing);
    }
    if let Some(password) = message.strip_prefix(b"password ") {
        let good = (1..=LONGEST).contains(&password.len())
            && !password.contains(&0)
            && str::from_utf8(password).is_ok();
        return good
            .then_some(FromProgram::Password(password))
            .ok_or("it sent a password in the wrong form");
    }
    if let Some(serial) = message.strip_prefix(b"empty ") {
        return number(serial)
            .and_then(|serial| u32::try_from(serial).ok())
            .map(FromProgram::Empty)
            .ok_or("it said `empty` in the wrong form");
    }
    Err("it said a word that the guard does not know")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromBach {
    Lock { lock: u64, sleep: u64, note: Note },
    Program(u64),
    Sleeps(u64),
}

pub fn from_bach(message: &[u8]) -> Option<FromBach> {
    let (word, rest) = str::from_utf8(message).ok()?.split_once(' ')?;
    match word {
        "lock" => {
            let mut parts = rest.splitn(3, ' ');
            Some(FromBach::Lock {
                lock: number(parts.next()?.as_bytes())?,
                sleep: number(parts.next()?.as_bytes())?,
                note: match parts.next() {
                    Some(note) => Note::read(note)?,
                    None => Note::default(),
                },
            })
        }
        "program" => number(rest.as_bytes()).map(FromBach::Program),
        "sleeps" => number(rest.as_bytes()).map(FromBach::Sleeps),
        _ => None,
    }
}

fn number(digits: &[u8]) -> Option<u64> {
    let digits = str::from_utf8(digits).ok()?;
    let all = digits.bytes().all(|digit| digit.is_ascii_digit());
    all.then(|| digits.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_says_three_things() {
        assert_eq!(from_program(b"typing"), Ok(FromProgram::Typing));
        assert_eq!(from_program(b"empty 0"), Ok(FromProgram::Empty(0)));
        assert_eq!(
            from_program(b"empty 4294967295"),
            Ok(FromProgram::Empty(u32::MAX))
        );
        assert_eq!(
            from_program("password  zwei Wörter ".as_bytes()),
            Ok(FromProgram::Password(" zwei Wörter ".as_bytes()))
        );
        let longest = [b"password ", &[b'x'; LONGEST][..]].concat();
        assert_eq!(
            from_program(&longest),
            Ok(FromProgram::Password(&[b'x'; LONGEST]))
        );
    }

    #[test]
    fn everything_else_breaks_the_contract_and_is_never_repeated() {
        let too_long = [b"password ", &[b'x'; LONGEST + 1][..]].concat();
        for message in [
            &b""[..],
            b"typing ",
            b"typing\n",
            b"Typing",
            b"empty",
            b"empty ",
            b"empty -1",
            b"empty +1",
            b"empty 4294967296",
            b"empty 1 ",
            b"password",
            b"password ",
            b"password a\0b",
            b"password \xff\xfe",
            b"passwort hunter2",
            b"hunter2",
            &too_long,
        ] {
            let why = from_program(message).expect_err("a message that breaks the contract");
            assert!(!why.contains("hunter2"), "{why}");
        }
    }

    #[test]
    fn bach_says_the_lock_a_program_and_a_sleep() {
        let note = Note {
            wrong: 5,
            until: 77_000,
            checking: true,
        };
        for (message, meant) in [
            (
                "lock 7 2".to_string(),
                FromBach::Lock {
                    lock: 7,
                    sleep: 2,
                    note: Note::default(),
                },
            ),
            (
                format!("lock 7 2 {note}"),
                FromBach::Lock {
                    lock: 7,
                    sleep: 2,
                    note,
                },
            ),
            ("program 9".to_string(), FromBach::Program(9)),
            ("sleeps 3".to_string(), FromBach::Sleeps(3)),
        ] {
            assert_eq!(from_bach(message.as_bytes()), Some(meant), "{message}");
        }
        for message in [
            "",
            "lock",
            "lock 1",
            "lock 1 x",
            "lock 1 2 3",
            "lock 1 2 3 4 5",
            "lock 1 2 3 4 waiting 5",
            "program",
            "program x",
            "sleeps -1",
            "opens 1",
        ] {
            assert_eq!(from_bach(message.as_bytes()), None, "{message}");
        }
    }
}

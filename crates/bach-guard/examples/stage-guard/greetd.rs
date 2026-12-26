use std::io::{self, Error, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use super::{Told, told};

const LONGEST: usize = 16 * 1024;
const SUCCESS: &str = r#"{"type":"success"}"#;
const CONFIGURED: &str = "a session is already being configured";
const SCHEDULED: &str = "a session is already scheduled";
const NOT_CONFIGURED: &str = "no session under configuration";
const NOT_ASKED: &str = "session has no pending questions";
const NOT_READY: &str = "session is not ready";
const NOT_ACTIVE: &str = "no session active";
const PASSWORD: &str = "Password: ";
const CODE: &str = "Code, here 1234: ";
const RIGHT_CODE: &str = "1234";
const RUN_OUT: &[&str] = &["Your password has run out. Please choose a new one."];
const NEW: &str = "New password: ";
const AGAIN: &str = "The new password once more: ";

#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Nobody,
    LoggedIn,
    Refused,
    Started,
    Password,
    Code,
    New,
    Again(String),
    Notice(&'static [&'static str], Then),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Ends { after_ms: u64, how: &'static str },
    AsksForANewOne,
}

pub fn answers(mut line: UnixStream, waits: impl Fn(Duration)) -> io::Result<()> {
    let mut asked = Asked::Nobody;
    loop {
        let mut length = [0; 4];
        line.read_exact(&mut length)?;
        let length = usize::try_from(u32::from_ne_bytes(length)).map_err(Error::other)?;
        if length > LONGEST {
            return Err(Error::other("a message to greetd is too long"));
        }
        let mut message = vec![0; length];
        line.read_exact(&mut message)?;
        let message = String::from_utf8(message).map_err(Error::other)?;
        let (reply, next) = replies(&message, asked, &waits)?;
        let length = u32::try_from(reply.len()).map_err(Error::other)?;
        line.write_all(&length.to_ne_bytes())?;
        line.write_all(reply.as_bytes())?;
        asked = next;
    }
}

fn replies(message: &str, asked: Asked, waits: &impl Fn(Duration)) -> io::Result<(String, Asked)> {
    let kind = |name: &str| message.starts_with(&format!(r#"{{"type":"{name}""#));
    if kind("create_session") {
        return Ok(match asked {
            Asked::Nobody => (question("secret", PASSWORD), Asked::Password),
            Asked::Started => (error(SCHEDULED), asked),
            _ => (error(CONFIGURED), asked),
        });
    }
    if kind("cancel_session") {
        let next = if asked == Asked::Started {
            asked
        } else {
            Asked::Nobody
        };
        return Ok((SUCCESS.to_string(), next));
    }
    if kind("start_session") {
        return Ok(match asked {
            Asked::LoggedIn => (SUCCESS.to_string(), Asked::Started),
            Asked::Nobody | Asked::Started => (error(NOT_ACTIVE), asked),
            _ => (error(NOT_READY), Asked::Nobody),
        });
    }
    if !kind("post_auth_message_response") {
        return Err(Error::other("greetd knows no such message"));
    }
    Ok(match asked {
        Asked::Nobody | Asked::Started => (error(NOT_CONFIGURED), asked),
        Asked::LoggedIn => (error(NOT_ASKED), asked),
        Asked::Refused => ends("no"),
        Asked::Password => match answer(message) {
            "code" => (question("visible", CODE), Asked::Code),
            "new" => says(RUN_OUT, Then::AsksForANewOne, waits),
            password => {
                let Told {
                    says: texts,
                    after_ms,
                    ends: how,
                } = told(password.as_bytes());
                says(texts, Then::Ends { after_ms, how }, waits)
            }
        },
        Asked::Code => ends(is_right(answer(message) == RIGHT_CODE)),
        Asked::New => {
            let first = answer(message).to_string();
            (question("secret", AGAIN), Asked::Again(first))
        }
        Asked::Again(first) => ends(is_right(answer(message) == first)),
        Asked::Notice(rest, then) => says(rest, then, waits),
    })
}

fn says(texts: &'static [&'static str], then: Then, waits: &impl Fn(Duration)) -> (String, Asked) {
    if let Some((first, rest)) = texts.split_first() {
        return (question("info", first), Asked::Notice(rest, then));
    }
    match then {
        Then::AsksForANewOne => (question("secret", NEW), Asked::New),
        Then::Ends { after_ms, how } => {
            waits(Duration::from_millis(after_ms));
            ends(how)
        }
    }
}

fn answer(message: &str) -> &str {
    let told = message.split_once(r#""response":""#);
    told.and_then(|(_, rest)| rest.strip_suffix(r#""}"#))
        .unwrap_or_default()
}

fn is_right(right: bool) -> &'static str {
    if right { "yes" } else { "no" }
}

fn question(kind: &str, text: &str) -> String {
    format!(r#"{{"type":"auth_message","auth_message_type":"{kind}","auth_message":"{text}"}}"#)
}

fn error(why: &str) -> String {
    fails("error", why)
}

fn fails(kind: &str, why: &str) -> String {
    format!(r#"{{"type":"error","error_type":"{kind}","description":"{why}"}}"#)
}

fn ends(how: &str) -> (String, Asked) {
    match how.strip_prefix("unable ") {
        Some(why) => (error(why), Asked::Refused),
        None if how == "yes" => (SUCCESS.to_string(), Asked::LoggedIn),
        None => (
            fails("auth_error", "pam_authenticate: AUTH_ERR"),
            Asked::Refused,
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn asked(words: &[&str]) -> (Vec<String>, u64) {
        let waited = Cell::new(0);
        let waits = |time: Duration| waited.set(waited.get() + time.as_secs());
        let mut asked = Asked::Nobody;
        let mut told = Vec::new();
        let begins = [r#"{"type":"create_session","username":"kim"}"#.to_string()];
        let answers = words.iter().map(|word| match *word {
            "" => r#"{"type":"post_auth_message_response","response":null}"#.to_string(),
            word => format!(r#"{{"type":"post_auth_message_response","response":"{word}"}}"#),
        });
        for message in begins.into_iter().chain(answers) {
            let (reply, next) = replies(&message, asked, &waits).expect("a reply");
            told.push(reply);
            asked = next;
        }
        assert_eq!(told.remove(0), question("secret", PASSWORD));
        (told, waited.get())
    }

    #[test]
    fn each_word_shows_one_way_in_which_a_login_can_go() {
        let (yes, no) = (ends("yes").0, ends("no").0);
        assert_eq!(asked(&["bach"]), (vec![yes.clone()], 0));
        assert_eq!(asked(&["slow"]), (vec![yes.clone()], 5));
        assert_eq!(asked(&["Bach"]), (vec![no.clone()], 1));
        let (broken, _) = asked(&["broken"]);
        assert!(broken[0].contains(r#""error_type":"error""#), "{broken:?}");
        let (talk, _) = asked(&["talk", "", ""]);
        assert!(talk[0].contains("3 days") && talk[1].contains("closed"));
        assert_eq!(talk[2], yes);
        let code = question("visible", CODE);
        assert_eq!(asked(&["code", "1234"]).0, [code.clone(), yes.clone()]);
        assert_eq!(asked(&["code", "4321"]).0, [code, no.clone()]);
        let new = |last: &str| asked(&["new", "", "a b", last]).0;
        assert_eq!(
            new("a b")[1..],
            [question("secret", NEW), question("secret", AGAIN), yes]
        );
        assert_eq!(new("a c")[3], no);
    }

    #[test]
    fn it_speaks_as_greetd_does_and_starts_only_what_was_let_in() {
        let (mut ours, theirs) = UnixStream::pair().expect("a pair");
        let greetd = std::thread::spawn(move || answers(theirs, |_| {}));
        let mut says = |message: &str| {
            let length = u32::try_from(message.len()).expect("a length");
            ours.write_all(&length.to_ne_bytes()).expect("sent");
            ours.write_all(message.as_bytes()).expect("sent");
            let mut length = [0; 4];
            ours.read_exact(&mut length).expect("a length");
            let mut reply = vec![0; u32::from_ne_bytes(length) as usize];
            ours.read_exact(&mut reply).expect("a reply");
            String::from_utf8(reply).expect("a text")
        };
        let creates = r#"{"type":"create_session","username":"kim"}"#;
        let cancels = r#"{"type":"cancel_session"}"#;
        let starts = r#"{"type":"start_session","cmd":["a"],"env":[]}"#;
        let answers =
            |word: &str| format!(r#"{{"type":"post_auth_message_response","response":"{word}"}}"#);
        assert_eq!(says(starts), error(NOT_ACTIVE));
        for word in ["", "wrong", "bach"] {
            assert_eq!(says(creates), question("secret", PASSWORD));
            if !word.is_empty() {
                says(&answers(word));
                assert_eq!(says(creates), error(CONFIGURED));
            }
            assert_eq!(says(cancels), SUCCESS);
            assert_eq!(says(starts), error(NOT_ACTIVE));
            assert_eq!(says(&answers("bach")), error(NOT_CONFIGURED));
        }
        says(creates);
        assert_eq!(says(starts), error(NOT_READY));
        says(creates);
        assert_eq!(says(&answers("bach")), SUCCESS);
        assert_eq!(says(&answers("bach")), error(NOT_ASKED));
        assert_eq!(says(starts), SUCCESS);
        assert_eq!(says(creates), error(SCHEDULED));
        drop(ours);
        assert!(greetd.join().expect("an end").is_err());
    }
}

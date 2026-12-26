use std::io::{self, Error, ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

use bach_secret::Secret;

const SOCKET: &str = "GREETD_SOCK";
const HEAD: usize = 4;
const LONGEST: usize = 16 * 1024;
const PIECE: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    Create(&'a [u8]),
    Answer(&'a [u8]),
    Nothing,
    Start {
        command: &'a [String],
        told: &'a [String],
    },
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Success,
    Question { secret: bool, text: String },
    Notice(String),
    No(String),
    Error(String),
}

pub fn from_environment() -> io::Result<Greetd> {
    let socket = std::env::var_os(SOCKET)
        .ok_or_else(|| Error::other("a login is started by greetd, which is not there"))?;
    Greetd::at(Path::new(&socket))
        .map_err(|error| Error::other(format!("greetd cannot be reached: {error}")))
}

pub struct Greetd {
    line: UnixStream,
    came: Vec<u8>,
}

impl Greetd {
    fn at(path: &Path) -> io::Result<Greetd> {
        Greetd::over(UnixStream::connect(path)?)
    }

    pub fn over(line: UnixStream) -> io::Result<Greetd> {
        line.set_nonblocking(true)?;
        Ok(Greetd {
            line,
            came: Vec::new(),
        })
    }

    pub fn sends(&mut self, request: Request<'_>) -> io::Result<()> {
        let mut length = 0;
        request.writes(&mut |piece| {
            length += piece.len();
            Ok(())
        })?;
        if length > LONGEST {
            return Err(Error::other("a message to greetd would be too long"));
        }
        let length = u32::try_from(length).map_err(Error::other)?;
        self.line.write_all(&length.to_ne_bytes())?;
        let line = &mut self.line;
        request.writes(&mut |piece| line.write_all(piece))
    }

    pub fn hears(&mut self) -> io::Result<Option<Said>> {
        loop {
            let wanted = self.wanted()?;
            if self.came.len() == wanted {
                let said = self.came.get(HEAD..).and_then(said);
                self.came.clear();
                let broken = || Error::other("greetd said something that nobody understands");
                return said.ok_or_else(broken).map(Some);
            }
            let missing = wanted - self.came.len();
            match (&self.line)
                .take(missing as u64)
                .read_to_end(&mut self.came)
            {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    if self.came.len() < self.wanted()? {
                        return Ok(None);
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn wanted(&self) -> io::Result<usize> {
        let Some(head) = self.came.first_chunk::<HEAD>() else {
            return Ok(HEAD);
        };
        match usize::try_from(u32::from_ne_bytes(*head)) {
            Ok(length @ 1..=LONGEST) => Ok(HEAD + length),
            _ => Err(Error::other("greetd sent a message of a wrong length")),
        }
    }
}

impl AsFd for Greetd {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.line.as_fd()
    }
}

type Writes<'a> = dyn FnMut(&[u8]) -> io::Result<()> + 'a;

impl Request<'_> {
    fn writes(self, to: &mut Writes<'_>) -> io::Result<()> {
        match self {
            Request::Create(name) => {
                to(b"{\"type\":\"create_session\",\"username\":")?;
                text(name, to)?;
            }
            Request::Answer(answer) => {
                to(b"{\"type\":\"post_auth_message_response\",\"response\":")?;
                text(answer, to)?;
            }
            Request::Nothing => {
                to(b"{\"type\":\"post_auth_message_response\",\"response\":null")?;
            }
            Request::Start { command, told } => {
                to(b"{\"type\":\"start_session\",\"cmd\":")?;
                list(command, to)?;
                to(b",\"env\":")?;
                list(told, to)?;
            }
            Request::Cancel => to(b"{\"type\":\"cancel_session\"")?,
        }
        to(b"}")
    }
}

fn list(texts: &[String], to: &mut Writes<'_>) -> io::Result<()> {
    to(b"[")?;
    for (number, one) in texts.iter().enumerate() {
        if number > 0 {
            to(b",")?;
        }
        text(one.as_bytes(), to)?;
    }
    to(b"]")
}

fn text(bytes: &[u8], to: &mut Writes<'_>) -> io::Result<()> {
    to(b"\"")?;
    let mut piece = Secret::empty();
    for part in bytes.chunks(PIECE) {
        piece.filled(|room| escaped(part, room).ok_or(ErrorKind::OutOfMemory))?;
        to(piece.bytes())?;
    }
    to(b"\"")
}

fn escaped(bytes: &[u8], room: &mut [u8]) -> Option<usize> {
    let mut at = 0;
    for byte in bytes {
        let digit = |four: u8| {
            if four < 10 {
                b'0' + four
            } else {
                b'a' + four - 10
            }
        };
        let code = [b'\\', b'u', b'0', b'0', digit(byte >> 4), digit(byte & 15)];
        let written: &[u8] = match byte {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            0..0x20 | 0x7f => &code,
            _ => std::slice::from_ref(byte),
        };
        room.get_mut(at..at + written.len())?
            .copy_from_slice(written);
        at += written.len();
    }
    Some(at)
}

#[derive(Debug, PartialEq, Eq)]
enum Value {
    Text(String),
    Other,
}

fn said(message: &[u8]) -> Option<Said> {
    let pairs = Reader::new(std::str::from_utf8(message).ok()?).object()?;
    let named = |name: &str| {
        let mut pairs = pairs.iter();
        pairs.find_map(|(key, value)| match value {
            Value::Text(text) if key == name => Some(text.clone()),
            _ => None,
        })
    };
    Some(match named("type")?.as_str() {
        "success" => Said::Success,
        "error" => {
            let why = named("description")?;
            match named("error_type")?.as_str() {
                "auth_error" => Said::No(why),
                _ => Said::Error(why),
            }
        }
        "auth_message" => {
            let text = named("auth_message")?;
            match named("auth_message_type")?.as_str() {
                "secret" => Said::Question { secret: true, text },
                "visible" => Said::Question {
                    secret: false,
                    text,
                },
                "info" | "error" => Said::Notice(text),
                _ => return None,
            }
        }
        _ => return None,
    })
}

struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn new(rest: &'a str) -> Reader<'a> {
        Reader { rest }
    }

    fn object(mut self) -> Option<Vec<(String, Value)>> {
        let mut pairs: Vec<(String, Value)> = Vec::new();
        self.mark('{')?;
        if self.mark('}').is_none() {
            loop {
                let key = self.text()?;
                self.mark(':')?;
                if pairs.iter().any(|(before, _)| *before == key) {
                    return None;
                }
                pairs.push((key, self.value()?));
                if self.mark(',').is_none() {
                    break;
                }
            }
            self.mark('}')?;
        }
        self.space();
        self.rest.is_empty().then_some(pairs)
    }

    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\n', '\r']);
    }

    fn mark(&mut self, mark: char) -> Option<()> {
        self.space();
        self.rest = self.rest.strip_prefix(mark)?;
        Some(())
    }

    fn value(&mut self) -> Option<Value> {
        self.space();
        if self.rest.starts_with('"') {
            return self.text().map(Value::Text);
        }
        let plain = |letter: char| letter.is_ascii_alphanumeric() || "+-.".contains(letter);
        let after = self.rest.trim_start_matches(plain);
        let word = self.rest.strip_suffix(after)?;
        self.rest = after;
        (["true", "false", "null"].contains(&word) || is_a_number(word)).then_some(Value::Other)
    }

    fn text(&mut self) -> Option<String> {
        self.mark('"')?;
        let mut text = String::new();
        loop {
            match self.letter()? {
                '"' => return Some(text),
                '\\' => text.push(match self.letter()? {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' => self.code()?,
                    letter @ ('"' | '\\' | '/') => letter,
                    _ => return None,
                }),
                letter if letter < ' ' => return None,
                letter => text.push(letter),
            }
        }
    }

    fn letter(&mut self) -> Option<char> {
        let mut letters = self.rest.chars();
        let letter = letters.next()?;
        self.rest = letters.as_str();
        Some(letter)
    }

    fn code(&mut self) -> Option<char> {
        let first = self.four()?;
        if !(0xd800..0xe000).contains(&first) {
            return char::from_u32(first);
        }
        self.rest = self.rest.strip_prefix("\\u")?;
        let second = self.four()?;
        let halves = (0xd800..0xdc00).contains(&first) && (0xdc00..0xe000).contains(&second);
        halves.then(|| char::from_u32(0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00)))?
    }

    fn four(&mut self) -> Option<u32> {
        let digits = self.rest.get(..4)?;
        self.rest = self.rest.get(4..)?;
        let all = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        all.then(|| u32::from_str_radix(digits, 16).ok())?
    }
}

fn is_a_number(word: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let word = word.strip_prefix('-').unwrap_or(word);
    let (word, power) = match word.split_once(['e', 'E']) {
        Some((word, power)) => (word, power.strip_prefix(['+', '-']).unwrap_or(power)),
        None => (word, "0"),
    };
    let (whole, part) = word.split_once('.').unwrap_or((word, "0"));
    digits(whole) && digits(part) && digits(power) && (whole == "0" || !whole.starts_with('0'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Shutdown;

    fn written(request: Request<'_>) -> String {
        let (mut theirs, ours) = UnixStream::pair().expect("a line");
        let mut greetd = Greetd::over(ours).expect("a line that never waits");
        greetd.sends(request).expect("room in the line");
        drop(greetd);
        let mut bytes = Vec::new();
        theirs.read_to_end(&mut bytes).expect("a message");
        let (head, message) = bytes.split_first_chunk::<HEAD>().expect("a length");
        assert_eq!(u32::from_ne_bytes(*head) as usize, message.len());
        String::from_utf8(message.to_vec()).expect("a text")
    }

    #[test]
    fn requests_are_written_as_greetd_reads_them() {
        assert_eq!(
            written(Request::Create("jörg".as_bytes())),
            r#"{"type":"create_session","username":"jörg"}"#
        );
        assert_eq!(
            written(Request::Answer(b"a\"b\\c\td\x7f")),
            r#"{"type":"post_auth_message_response","response":"a\"b\\c\u0009d\u007f"}"#
        );
        assert_eq!(
            written(Request::Nothing),
            r#"{"type":"post_auth_message_response","response":null}"#
        );
        assert_eq!(written(Request::Cancel), r#"{"type":"cancel_session"}"#);
        let command = ["'/usr/bin/x'".to_string(), "--begin".to_string()];
        assert_eq!(
            written(Request::Start {
                command: &command,
                told: &["A=1".to_string()]
            }),
            r#"{"type":"start_session","cmd":["'/usr/bin/x'","--begin"],"env":["A=1"]}"#
        );
    }

    #[test]
    fn the_longest_answer_arrives_whole_however_it_is_written() {
        for letter in ["\u{1}", "\"", "x", "я"] {
            let answer = letter.repeat(bach_secret::LONGEST / letter.len());
            let message = written(Request::Answer(answer.as_bytes()));
            let pairs = Reader::new(&message).object().expect("an object");
            assert_eq!(pairs[1], ("response".to_string(), Value::Text(answer)));
        }
    }

    #[test]
    fn a_request_that_is_too_long_is_not_begun() {
        let (mut theirs, ours) = UnixStream::pair().expect("a line");
        let mut greetd = Greetd::over(ours).expect("a line that never waits");
        let told = ["x".repeat(LONGEST)];
        let command = [];
        let request = Request::Start {
            command: &command,
            told: &told,
        };
        assert!(greetd.sends(request).is_err());
        drop(greetd);
        let mut bytes = Vec::new();
        theirs.read_to_end(&mut bytes).expect("the end");
        assert!(bytes.is_empty());
    }

    fn heard(messages: &[&[u8]]) -> (UnixStream, Greetd) {
        let (mut theirs, ours) = UnixStream::pair().expect("a line");
        for message in messages {
            theirs.write_all(message).expect("room in the line");
        }
        (theirs, Greetd::over(ours).expect("a line"))
    }

    fn whole(message: &str) -> Vec<u8> {
        let length = u32::try_from(message.len()).expect("a short text");
        [&length.to_ne_bytes()[..], message.as_bytes()].concat()
    }

    #[test]
    fn what_greetd_says_is_understood() {
        for (message, meant) in [
            (r#"{"type":"success"}"#, Said::Success),
            (
                r#" { "auth_message" : "Password: " , "type":"auth_message","auth_message_type":"secret", "later": 12.5e3, "more":null,"much":-0.10E+2,"none":0 } "#,
                Said::Question {
                    secret: true,
                    text: "Password: ".to_string(),
                },
            ),
            (
                r#"{"type":"auth_message","auth_message_type":"visible","auth_message":"\u041a\u043e\u0434 \ud83e\udd80\n\"1\""}"#,
                Said::Question {
                    secret: false,
                    text: "Код 🦀\n\"1\"".to_string(),
                },
            ),
            (
                r#"{"type":"auth_message","auth_message_type":"info","auth_message":"Hello"}"#,
                Said::Notice("Hello".to_string()),
            ),
            (
                r#"{"type":"auth_message","auth_message_type":"error","auth_message":"Oh"}"#,
                Said::Notice("Oh".to_string()),
            ),
            (
                r#"{"type":"error","error_type":"auth_error","description":"no"}"#,
                Said::No("no".to_string()),
            ),
            (
                r#"{"type":"error","error_type":"error","description":"busy"}"#,
                Said::Error("busy".to_string()),
            ),
        ] {
            let (_theirs, mut greetd) = heard(&[&whole(message)]);
            assert_eq!(greetd.hears().expect("a message"), Some(meant), "{message}");
            assert_eq!(greetd.hears().expect("nothing more"), None);
        }
    }

    #[test]
    fn a_message_that_comes_in_pieces_is_put_together() {
        let message = [
            whole(r#"{"type":"success"}"#),
            whole(r#"{"type":"success"}"#),
        ]
        .concat();
        let (mut theirs, mut greetd) = heard(&[]);
        let mut heard = 0;
        for byte in message {
            assert!(greetd.hears().expect("not yet").is_none());
            theirs.write_all(&[byte]).expect("room");
            heard += usize::from(greetd.hears().expect("a piece").is_some());
        }
        assert_eq!(heard, 2);
        theirs.shutdown(Shutdown::Both).expect("an end");
        let gone = greetd.hears().expect_err("greetd is gone");
        assert_eq!(gone.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn what_nobody_understands_is_an_error_and_never_a_yes() {
        let long = u32::try_from(LONGEST + 1).expect("a number").to_ne_bytes();
        let broken = [
            "x",
            "[]",
            "{}",
            r#""success""#,
            r#"{"type":"success""#,
            r#"{"type":"success"} x"#,
            r#"{"type":"success",}"#,
            r#"{"type":success}"#,
            r#"{"type":"later"}"#,
            r#"{"type":"error","description":"no"}"#,
            r#"{"type":"auth_message","auth_message_type":"other","auth_message":"x"}"#,
            r#"{"type":"success","x":"\ud800"}"#,
            r#"{"type":"success","x":"\ud800\u0041"}"#,
            r#"{"type":"success","x":"\u+041"}"#,
            r#"{"type":"success","x":"\x"}"#,
            r#"{"type":"success","x":{"y":1}}"#,
            r#"{"type":"success","x":}"#,
            r#"{"type":"success","x":oops}"#,
            r#"{"type":"success","x":01}"#,
            r#"{"type":"success","x":1.}"#,
            r#"{"type":"success","x":+1}"#,
            r#"{"type":"success","x":1e}"#,
            r#"{"type":"success","x":-}"#,
            r#"{"type":"success","type":"error"}"#,
            r#"{"type":"error","type":"success"}"#,
            r#"{"type":1,"type":"success"}"#,
            r#"{"type":"success","type":null}"#,
        ];
        let broken = broken.iter().map(|message| whole(message));
        for message in broken.chain([vec![0; HEAD], long.to_vec()]) {
            let (_theirs, mut greetd) = heard(&[&message]);
            assert!(greetd.hears().is_err(), "{message:?}");
        }
    }
}

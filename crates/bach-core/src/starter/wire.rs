pub const MESSAGE_MOST: usize = 64 * 1024;
pub const ARGS_MOST: usize = 256;
pub const ENV_MOST: usize = 64;
pub const TEXT_MOST: usize = 4096;
pub const WHY_MOST: usize = 512;

const START: u8 = 1;
const STARTED: u8 = 2;
const FAILED: u8 = 3;
const ENDED_CODE: u8 = 4;
const ENDED_SIGNAL: u8 = 5;
const END: u8 = 6;
const START_BOUND: u8 = 7;
const START_GUARD: u8 = 8;
const KILL: u8 = 9;
const START_OWN_LOCK: u8 = 10;
const START_LISTENER: u8 = 11;
const START_LOOK: u8 = 12;
const START_LOGIN_GUARD: u8 = 13;
const START_OWN_LOGIN: u8 = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandedAs {
    Variable(String),
    Argument(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    Lock,
    Login,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Loose,
    Bound,
    Own(Own),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub id: u64,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub without: Vec<String>,
    pub handed_as: Option<HandedAs>,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helper {
    Guard,
    LoginGuard,
    Look,
    Listener,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Start(Ask),
    Help(u64, Helper),
    End(u64),
    Kill(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Started { id: u64, pid: u32 },
    Failed { id: u64, why: String },
    Ended { id: u64, how: Ending },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Code(i32),
    Signal(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    TooLong,
    TooMany,
    Short,
    Unknown,
    Text,
    Trailing,
}

impl HandedAs {
    fn text(&self) -> &String {
        match self {
            HandedAs::Variable(text) | HandedAs::Argument(text) => text,
        }
    }
}

impl Kind {
    fn mark(self) -> u8 {
        match self {
            Kind::Loose => START,
            Kind::Bound => START_BOUND,
            Kind::Own(Own::Lock) => START_OWN_LOCK,
            Kind::Own(Own::Login) => START_OWN_LOGIN,
        }
    }

    fn marked(mark: u8) -> Option<Kind> {
        match mark {
            START => Some(Kind::Loose),
            START_BOUND => Some(Kind::Bound),
            START_OWN_LOCK => Some(Kind::Own(Own::Lock)),
            START_OWN_LOGIN => Some(Kind::Own(Own::Login)),
            _ => None,
        }
    }
}

impl Helper {
    fn mark(self) -> u8 {
        match self {
            Helper::Guard => START_GUARD,
            Helper::LoginGuard => START_LOGIN_GUARD,
            Helper::Look => START_LOOK,
            Helper::Listener => START_LISTENER,
        }
    }
}

impl Ask {
    pub fn check(&self) -> Result<(), Wrong> {
        let names = self.env.len().max(self.without.len());
        if self.args.len() > ARGS_MOST || names > ENV_MOST {
            return Err(Wrong::TooMany);
        }
        let texts = std::iter::once(&self.program)
            .chain(&self.args)
            .chain(self.env.iter().flat_map(|(key, value)| [key, value]))
            .chain(&self.without)
            .chain(self.handed_as.as_ref().map(HandedAs::text));
        for text in texts {
            if text.len() > TEXT_MOST || text.contains('\0') {
                return Err(Wrong::Text);
            }
        }
        let handed = match &self.handed_as {
            Some(HandedAs::Variable(name)) => Some(name),
            _ => None,
        };
        let told = self.env.iter().map(|(key, _)| key);
        let names = told.chain(&self.without).chain(handed);
        for name in names {
            if name.is_empty() || name.contains('=') {
                return Err(Wrong::Text);
            }
        }
        if self.program.is_empty() {
            return Err(Wrong::Text);
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, Wrong> {
        self.check()?;
        let mut out = vec![self.kind.mark()];
        out.extend(self.id.to_le_bytes());
        text(&mut out, &self.program);
        count(&mut out, self.args.len());
        for arg in &self.args {
            text(&mut out, arg);
        }
        count(&mut out, self.env.len());
        for (key, value) in &self.env {
            text(&mut out, key);
            text(&mut out, value);
        }
        count(&mut out, self.without.len());
        for name in &self.without {
            text(&mut out, name);
        }
        match &self.handed_as {
            None => out.push(0),
            Some(HandedAs::Variable(name)) => {
                out.push(1);
                text(&mut out, name);
            }
            Some(HandedAs::Argument(flag)) => {
                out.push(2);
                text(&mut out, flag);
            }
        }
        if out.len() > MESSAGE_MOST {
            return Err(Wrong::TooLong);
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Ask, Wrong> {
        let mut read = Reader::new(bytes)?;
        let kind = Kind::marked(read.byte()?).ok_or(Wrong::Unknown)?;
        let id = read.u64()?;
        let program = read.text(TEXT_MOST)?;
        let args = (0..read.count(ARGS_MOST)?)
            .map(|_| read.text(TEXT_MOST))
            .collect::<Result<Vec<_>, _>>()?;
        let env = (0..read.count(ENV_MOST)?)
            .map(|_| Ok((read.text(TEXT_MOST)?, read.text(TEXT_MOST)?)))
            .collect::<Result<Vec<_>, _>>()?;
        let without = (0..read.count(ENV_MOST)?)
            .map(|_| read.text(TEXT_MOST))
            .collect::<Result<Vec<_>, _>>()?;
        let handed_as = match read.byte()? {
            0 => None,
            1 => Some(HandedAs::Variable(read.text(TEXT_MOST)?)),
            2 => Some(HandedAs::Argument(read.text(TEXT_MOST)?)),
            _ => return Err(Wrong::Unknown),
        };
        read.end()?;
        let ask = Ask {
            id,
            program,
            args,
            env,
            without,
            handed_as,
            kind,
        };
        ask.check()?;
        Ok(ask)
    }
}

impl Asked {
    pub fn end(id: u64) -> Vec<u8> {
        Asked::plain(END, id)
    }

    pub fn help(id: u64, helper: Helper) -> Vec<u8> {
        Asked::plain(helper.mark(), id)
    }

    pub fn kill(id: u64) -> Vec<u8> {
        Asked::plain(KILL, id)
    }

    fn plain(kind: u8, id: u64) -> Vec<u8> {
        let mut out = vec![kind];
        out.extend(id.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Asked, Wrong> {
        match bytes.first() {
            Some(&mark) if Kind::marked(mark).is_some() => Ask::decode(bytes).map(Asked::Start),
            Some(&mark) => {
                let asked: fn(u64) -> Asked = match mark {
                    END => Asked::End,
                    KILL => Asked::Kill,
                    START_GUARD => |id| Asked::Help(id, Helper::Guard),
                    START_LOGIN_GUARD => |id| Asked::Help(id, Helper::LoginGuard),
                    START_LOOK => |id| Asked::Help(id, Helper::Look),
                    START_LISTENER => |id| Asked::Help(id, Helper::Listener),
                    _ => return Err(Wrong::Unknown),
                };
                let mut read = Reader::new(bytes)?;
                read.byte()?;
                let id = read.u64()?;
                read.end()?;
                Ok(asked(id))
            }
            None => Err(Wrong::Short),
        }
    }
}

impl Heard {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Heard::Started { id, pid } => {
                out.push(STARTED);
                out.extend(id.to_le_bytes());
                out.extend(pid.to_le_bytes());
            }
            Heard::Failed { id, why } => {
                out.push(FAILED);
                out.extend(id.to_le_bytes());
                text(&mut out, cut(why, WHY_MOST));
            }
            Heard::Ended { id, how } => {
                let (kind, value) = match how {
                    Ending::Code(code) => (ENDED_CODE, code),
                    Ending::Signal(signal) => (ENDED_SIGNAL, signal),
                };
                out.push(kind);
                out.extend(id.to_le_bytes());
                out.extend(value.to_le_bytes());
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Heard, Wrong> {
        let mut read = Reader::new(bytes)?;
        let kind = read.byte()?;
        let id = read.u64()?;
        let heard = match kind {
            STARTED => Heard::Started {
                id,
                pid: read.u32()?,
            },
            FAILED => Heard::Failed {
                id,
                why: read.text(WHY_MOST)?,
            },
            ENDED_CODE => Heard::Ended {
                id,
                how: Ending::Code(read.i32()?),
            },
            ENDED_SIGNAL => Heard::Ended {
                id,
                how: Ending::Signal(read.i32()?),
            },
            _ => return Err(Wrong::Unknown),
        };
        read.end()?;
        Ok(heard)
    }
}

pub fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

fn text(out: &mut Vec<u8>, text: &str) {
    count(out, text.len());
    out.extend(text.as_bytes());
}

fn count(out: &mut Vec<u8>, count: usize) {
    out.extend(u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, Wrong> {
        if bytes.len() > MESSAGE_MOST {
            return Err(Wrong::TooLong);
        }
        Ok(Reader { rest: bytes })
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], Wrong> {
        let (head, rest) = self.rest.split_first_chunk::<N>().ok_or(Wrong::Short)?;
        self.rest = rest;
        Ok(*head)
    }

    fn byte(&mut self) -> Result<u8, Wrong> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn u32(&mut self) -> Result<u32, Wrong> {
        self.take().map(u32::from_le_bytes)
    }

    fn i32(&mut self) -> Result<i32, Wrong> {
        self.take().map(i32::from_le_bytes)
    }

    fn u64(&mut self) -> Result<u64, Wrong> {
        self.take().map(u64::from_le_bytes)
    }

    fn count(&mut self, most: usize) -> Result<usize, Wrong> {
        let count = usize::try_from(self.u32()?).map_err(|_| Wrong::TooMany)?;
        if count > most {
            return Err(Wrong::TooMany);
        }
        Ok(count)
    }

    fn text(&mut self, most: usize) -> Result<String, Wrong> {
        let length = self.count(most).map_err(|_| Wrong::Text)?;
        let bytes = self.rest.get(..length).ok_or(Wrong::Short)?;
        self.rest = self.rest.get(length..).unwrap_or_default();
        String::from_utf8(bytes.to_vec()).map_err(|_| Wrong::Text)
    }

    fn end(&self) -> Result<(), Wrong> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(Wrong::Trailing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> Ask {
        Ask {
            id: 7,
            program: "foot".into(),
            args: vec!["-e".into(), "htop".into()],
            env: vec![("WAYLAND_DISPLAY".into(), "wayland-1".into())],
            without: vec!["WAYLAND_DEBUG".into()],
            handed_as: Some(HandedAs::Variable("WAYLAND_SOCKET".into())),
            kind: Kind::Bound,
        }
    }

    #[test]
    fn an_ask_comes_back_as_it_went() {
        let bytes = ask().encode().unwrap();
        assert_eq!(Ask::decode(&bytes), Ok(ask()));
        let plain = Ask {
            handed_as: None,
            env: Vec::new(),
            without: Vec::new(),
            args: Vec::new(),
            kind: Kind::Loose,
            ..ask()
        };
        assert_eq!(plain.encode().unwrap().first(), Some(&START));
        assert_eq!(bytes.first(), Some(&START_BOUND));
        assert_eq!(Ask::decode(&plain.encode().unwrap()), Ok(plain));
        for (own, mark) in [(Own::Lock, START_OWN_LOCK), (Own::Login, START_OWN_LOGIN)] {
            let own = Ask {
                kind: Kind::Own(own),
                ..ask()
            };
            assert_eq!(own.encode().unwrap().first(), Some(&mark));
            assert_eq!(Asked::decode(&own.encode().unwrap()), Ok(Asked::Start(own)));
        }
        let flag = Ask {
            handed_as: Some(HandedAs::Argument("-listenfd".into())),
            ..ask()
        };
        assert_eq!(Ask::decode(&flag.encode().unwrap()), Ok(flag));
    }

    #[test]
    fn the_longest_command_that_the_settings_take_fits_into_one_ask() {
        let word = "a".repeat(bach_config::MAX_COMMAND_BYTES / bach_config::MAX_COMMAND_WORDS);
        let path = "a".repeat(108);
        let names = ["WAYLAND_DISPLAY", "DISPLAY", "BACH_SOCKET"];
        let ask = Ask {
            program: word.clone(),
            args: vec![word; bach_config::MAX_COMMAND_WORDS - 1],
            env: names.map(|name| (name.to_string(), path.clone())).to_vec(),
            ..ask()
        };
        assert_eq!(Ask::decode(&ask.encode().unwrap()), Ok(ask));
    }

    #[test]
    fn a_short_ask_comes_back_as_it_went_and_nothing_else_reads_as_one() {
        for helper in [
            Helper::Guard,
            Helper::LoginGuard,
            Helper::Look,
            Helper::Listener,
        ] {
            let help = Asked::help(3, helper);
            assert_eq!(Asked::decode(&help), Ok(Asked::Help(3, helper)));
            assert_eq!(Asked::decode(&help[..8]), Err(Wrong::Short));
        }
        assert_eq!(Asked::decode(&Asked::kill(4)), Ok(Asked::Kill(4)));
        let bytes = Asked::end(u64::MAX);
        assert_eq!(Asked::decode(&bytes), Ok(Asked::End(u64::MAX)));
        assert_eq!(
            Asked::decode(&ask().encode().unwrap()),
            Ok(Asked::Start(ask()))
        );
        for end in 0..bytes.len() {
            assert!(Asked::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Asked::decode(&longer), Err(Wrong::Trailing));
        assert_eq!(Asked::decode(&[STARTED, 0, 0]), Err(Wrong::Unknown));
        assert_eq!(Ask::decode(&bytes), Err(Wrong::Unknown));
    }

    #[test]
    fn every_answer_comes_back_as_it_went() {
        for heard in [
            Heard::Started { id: 1, pid: 4242 },
            Heard::Failed {
                id: 2,
                why: "no such file".into(),
            },
            Heard::Ended {
                id: 3,
                how: Ending::Code(-1),
            },
            Heard::Ended {
                id: u64::MAX,
                how: Ending::Signal(9),
            },
        ] {
            assert_eq!(Heard::decode(&heard.encode()), Ok(heard));
        }
    }

    #[test]
    fn a_long_reason_is_cut_on_a_character() {
        let why = "й".repeat(WHY_MOST);
        let heard = Heard::Failed { id: 1, why };
        let Ok(Heard::Failed { why, .. }) = Heard::decode(&heard.encode()) else {
            panic!();
        };
        assert_eq!(why.len(), WHY_MOST);
        assert!(why.chars().all(|c| c == 'й'));
    }

    #[test]
    fn what_cannot_be_started_is_never_sent() {
        let cases = [
            Ask {
                program: String::new(),
                ..ask()
            },
            Ask {
                program: "a\0b".into(),
                ..ask()
            },
            Ask {
                env: vec![("A=B".into(), "c".into())],
                ..ask()
            },
            Ask {
                env: vec![(String::new(), "c".into())],
                ..ask()
            },
            Ask {
                without: vec!["A=B".into()],
                ..ask()
            },
            Ask {
                handed_as: Some(HandedAs::Variable("X=Y".into())),
                ..ask()
            },
            Ask {
                args: vec!["x".repeat(TEXT_MOST + 1)],
                ..ask()
            },
        ];
        for case in cases {
            assert_eq!(case.encode(), Err(Wrong::Text), "{case:?}");
        }
        let many = Ask {
            args: vec!["a".into(); ARGS_MOST + 1],
            ..ask()
        };
        assert_eq!(many.encode(), Err(Wrong::TooMany));
        let many = Ask {
            without: vec!["A".into(); ENV_MOST + 1],
            ..ask()
        };
        assert_eq!(many.encode(), Err(Wrong::TooMany));
        let long = Ask {
            args: vec!["a".repeat(TEXT_MOST); ARGS_MOST],
            ..ask()
        };
        assert_eq!(long.encode(), Err(Wrong::TooLong));
    }

    #[test]
    fn a_broken_message_is_refused_and_never_read_past_its_end() {
        let bytes = ask().encode().unwrap();
        for end in 0..bytes.len() {
            assert!(Ask::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Ask::decode(&longer), Err(Wrong::Trailing));
        let mut unknown = bytes.clone();
        unknown[0] = 99;
        assert_eq!(Ask::decode(&unknown), Err(Wrong::Unknown));
        let mut huge = vec![START];
        huge.extend(1u64.to_le_bytes());
        huge.extend(u32::MAX.to_le_bytes());
        assert_eq!(Ask::decode(&huge), Err(Wrong::Text));
        assert_eq!(Heard::decode(&[STARTED, 1]), Err(Wrong::Short));
        assert_eq!(Ask::decode(&vec![0; MESSAGE_MOST + 1]), Err(Wrong::TooLong));
    }
}

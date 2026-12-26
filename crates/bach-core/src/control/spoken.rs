use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{RecvFlags, recv};

use super::changing::{self, Begins, Changing, LINES_MOST, No, Tried};
use super::json;
use super::leaving;
use super::state::differ;
use super::{REQUEST_LONGEST, REQUEST_WITHIN, Request, Said};

pub const VERSION: &str = "1";
pub const NAME: &str = "bach-control";
pub const SPEAKING_AT_ONCE: usize = 8;
pub const LISTENING_AT_ONCE: usize = 16;
pub const SILENT_LONGEST: Duration = Duration::from_secs(10);
pub const STATE_EVERY: Duration = Duration::from_millis(50);
pub const ANSWER_LONGEST: usize = 1024 * 1024;
const LEFT_UNREAD: usize = 4096;
const UNKNOWN: &str = "Bach does not know this request";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    Version,
    Run,
    Unknown,
    Limit,
    Busy,
    Trial,
    Monitor,
    Ambiguous,
    Setting,
    Full,
    Name,
    Taken,
    Profile,
    Fits,
    File,
    Locked,
}

impl Code {
    fn told(self) -> &'static str {
        match self {
            Code::Version => "version",
            Code::Run => "run",
            Code::Unknown => "unknown",
            Code::Limit => "limit",
            Code::Busy => "busy",
            Code::Trial => "trial",
            Code::Monitor => "monitor",
            Code::Ambiguous => "ambiguous",
            Code::Setting => "setting",
            Code::Full => "full",
            Code::Name => "name",
            Code::Taken => "taken",
            Code::Profile => "profile",
            Code::Fits => "fits",
            Code::File => "file",
            Code::Locked => "locked",
        }
    }
}

#[cfg(test)]
pub fn codes() -> Vec<&'static str> {
    [
        Code::Version,
        Code::Run,
        Code::Unknown,
        Code::Limit,
        Code::Busy,
        Code::Trial,
        Code::Monitor,
        Code::Ambiguous,
        Code::Setting,
        Code::Full,
        Code::Name,
        Code::Taken,
        Code::Profile,
        Code::Fits,
        Code::File,
        Code::Locked,
    ]
    .map(Code::told)
    .to_vec()
}

pub fn new_run() -> String {
    format!("{:016x}", RandomState::new().build_hasher().finish())
}

pub fn greets(line: &[u8]) -> bool {
    line.split(|byte| *byte == b' ').next() == Some(NAME.as_bytes())
}

fn speaks(object: &mut json::Object<'_>) {
    object.list("speaks", |list| list.number(1_u32));
}

fn refused(code: Code, text: &str) -> String {
    refused_at(code, None, text)
}

pub fn refused_at(code: Code, at: Option<usize>, text: &str) -> String {
    let mut line = String::new();
    json::object(&mut line, |object| {
        object.object("refused", |object| {
            object.text("code", Some(code.told()));
            object.text("text", Some(text));
            if let Some(at) = at {
                object.count("line", at);
            }
        });
        if code == Code::Version {
            speaks(object);
        }
    });
    line.push('\n');
    line
}

fn greeting(line: &[u8], run: &str) -> Result<String, String> {
    let words: Vec<&[u8]> = line.split(|byte| *byte == b' ').collect();
    match words.as_slice() {
        [_, version, rest @ ..] if *version == VERSION.as_bytes() => match rest {
            [] => Ok(()),
            [named] if *named == run.as_bytes() => Ok(()),
            [_] => Err(refused(
                Code::Run,
                "Bach was started anew; what you knew of it no longer holds",
            )),
            _ => Err(refused(
                Code::Unknown,
                "the first line is `bach-control 1` or `bach-control 1 RUN`",
            )),
        },
        _ => Err(refused(Code::Version, "this Bach speaks bach-control 1")),
    }?;
    let mut line = String::new();
    json::object(&mut line, |object| {
        object.number(NAME, Some(1_u32));
        speaks(object);
        object.text("run", Some(run));
    });
    line.push('\n');
    Ok(line)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Answering {
    text: Arc<str>,
    sent: usize,
    closes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    State,
    Watch,
    Next,
}

pub struct Speaker {
    stream: UnixStream,
    heard: Vec<u8>,
    begun: Option<Instant>,
    since: Instant,
    ended: bool,
    wants: Option<Want>,
    sent: Option<Arc<str>>,
    changing: Option<Changing>,
    answering: Option<Answering>,
}

enum Line {
    Whole(Vec<u8>),
    TooLong,
    More,
}

impl Speaker {
    fn answers(&mut self, text: Arc<str>, closes: bool, now: Instant) {
        self.answering = Some(Answering {
            text,
            sent: 0,
            closes,
        });
        self.since = now;
    }

    fn refuses(&mut self, code: Code, why: &str, now: Instant) {
        self.answers(refused(code, why).into(), true, now);
    }

    fn tells(&mut self, said: Said, now: Instant) {
        match said {
            Said::Told(told) => self.answers(told.into(), false, now),
            Said::Now(_)
            | Said::Tried(_)
            | Said::Later
            | Said::Locking
            | Said::Checking
            | Said::Taking => self.refuses(Code::Unknown, UNKNOWN, now),
        }
    }

    fn line(&mut self) -> Line {
        match self.heard.iter().position(|byte| *byte == b'\n') {
            Some(end) if end <= REQUEST_LONGEST => {
                let rest = self.heard.split_off(end.saturating_add(1));
                let mut line = std::mem::replace(&mut self.heard, rest);
                line.pop();
                Line::Whole(line)
            }
            None if self.heard.len() <= REQUEST_LONGEST => Line::More,
            _ => Line::TooLong,
        }
    }

    fn listens(&mut self) -> bool {
        let mut more = [0_u8; REQUEST_LONGEST + 1];
        match self.stream.read(&mut more) {
            Ok(0) => {
                self.ended = true;
                false
            }
            Ok(read) => {
                self.heard
                    .extend_from_slice(more.get(..read).unwrap_or_default());
                true
            }
            Err(error) if waits(&error) => false,
            Err(_) => {
                self.ended = true;
                false
            }
        }
    }

    fn writes(&mut self, now: Instant) -> bool {
        let Some(answering) = &mut self.answering else {
            return true;
        };
        while let Some(rest) = answering
            .text
            .as_bytes()
            .get(answering.sent..)
            .filter(|rest| !rest.is_empty())
        {
            match self.stream.write(rest) {
                Ok(0) => return false,
                Ok(sent) => {
                    answering.sent = answering.sent.saturating_add(sent);
                    self.since = now;
                }
                Err(error) if waits(&error) => {
                    return (self.sent.is_some() && !answering.closes)
                        || now.saturating_duration_since(self.since) < SILENT_LONGEST;
                }
                Err(_) => return false,
            }
        }
        let closes = answering.closes;
        self.answering = None;
        self.since = now;
        self.begun = None;
        if closes {
            let mut left = [0_u8; LEFT_UNREAD];
            let _ = self.stream.read(&mut left);
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
        }
        !closes
    }

    fn listener(&self) -> bool {
        self.sent.is_some()
    }

    fn watches(&self) -> bool {
        self.listener() || self.wants == Some(Want::Watch)
    }

    fn went(&self) -> bool {
        let mut stream = [PollFd::new(&self.stream, PollFlags::empty())];
        poll(&mut stream, Some(&Timespec::default())).is_ok_and(|found| found > 0)
    }

    fn done(&self) -> bool {
        if self.answering.is_some() || self.wants.is_some() {
            return self.went();
        }
        let mut next = [0_u8; 1];
        self.heard.is_empty()
            && match recv(
                &self.stream,
                &mut next,
                RecvFlags::PEEK | RecvFlags::DONTWAIT,
            ) {
                Ok((read, _)) => read == 0,
                Err(error) => !waits(&error.into()),
            }
    }

    fn waits_for(&mut self, want: Want, now: Instant) -> bool {
        self.wants = Some(want);
        self.begun = None;
        self.since = now;
        true
    }

    fn tries(
        &mut self,
        tried: Result<Tried, No>,
        now: Instant,
        answer: &mut impl FnMut(Request) -> Said,
    ) {
        let done = tried.and_then(|tried| match answer(Request::Try(tried)) {
            Said::Tried(done) => done,
            Said::Now(_)
            | Said::Told(_)
            | Said::Later
            | Said::Locking
            | Said::Checking
            | Said::Taking => Err(No {
                code: Code::Unknown,
                line: None,
                text: UNKNOWN.to_string(),
            }),
        });
        self.answers(changing::answer(done).into(), false, now);
    }

    fn changes(&mut self, now: Instant, answer: &mut impl FnMut(Request) -> Said) -> bool {
        let late = self.changing.as_ref().is_some_and(|changing| {
            now.saturating_duration_since(changing.begun) >= REQUEST_WITHIN
        });
        if late {
            self.refuses(
                Code::Limit,
                "a change has to be whole within one second",
                now,
            );
            return self.writes(now);
        }
        loop {
            let line = match self.line() {
                Line::More if !self.ended && self.listens() => continue,
                line => line,
            };
            let Some(changing) = &mut self.changing else {
                return true;
            };
            match line {
                Line::Whole(line) if line == b"apply" => {
                    let tried = self.changing.take().map(Changing::applied);
                    if let Some(tried) = tried {
                        self.tries(tried, now, answer);
                    }
                }
                Line::Whole(_) if changing.full() => self.refuses(
                    Code::Limit,
                    &format!("a change has at most {LINES_MOST} lines"),
                    now,
                ),
                Line::Whole(line) => {
                    changing.takes(&line);
                    continue;
                }
                Line::TooLong => self.refuses(Code::Limit, &too_long(), now),
                Line::More if self.ended => return false,
                Line::More => return true,
            }
            return self.writes(now);
        }
    }

    fn turn(
        &mut self,
        now: Instant,
        room: &mut usize,
        answer: &mut impl FnMut(Request) -> Said,
    ) -> bool {
        if self.answering.is_some() {
            return self.writes(now);
        }
        if self.wants.is_some() {
            return !self.went();
        }
        if self.changing.is_some() {
            return self.changes(now, answer);
        }
        let late = self
            .begun
            .is_some_and(|begun| now.saturating_duration_since(begun) >= REQUEST_WITHIN);
        if late {
            self.refuses(Code::Limit, "a line has to be whole within one second", now);
            return self.writes(now);
        }
        let line = match self.line() {
            Line::More if !self.ended && self.listens() => self.line(),
            line => line,
        };
        match line {
            Line::Whole(line) => match line.as_slice() {
                b"next" if self.listener() => return self.waits_for(Want::Next, now),
                b"state" if !self.listener() => return self.waits_for(Want::State, now),
                b"windows" if !self.listener() => self.tells(answer(Request::Windows), now),
                b"watch" if !self.listener() && self.went() => return false,
                b"watch" if !self.listener() && *room == 0 => self.refuses(
                    Code::Busy,
                    &format!("{LISTENING_AT_ONCE} programs are listening already"),
                    now,
                ),
                b"watch" if !self.listener() => {
                    *room = room.saturating_sub(1);
                    return self.waits_for(Want::Watch, now);
                }
                line if !self.listener() && leaving::asked(line).is_some() => {
                    if self.went() {
                        return false;
                    }
                    if let Some(asked) = leaving::asked(line) {
                        self.tells(answer(Request::Logout(asked)), now);
                    }
                }
                line => match changing::begins(line, self.begun.unwrap_or(now)) {
                    Some(Begins::Change(changing)) if !self.listener() => {
                        self.changing = Some(changing);
                        return self.changes(now, answer);
                    }
                    Some(Begins::Whole(tried)) if !self.listener() => {
                        self.tries(Ok(tried), now, answer);
                    }
                    _ => self.refuses(Code::Unknown, UNKNOWN, now),
                },
            },
            Line::TooLong => self.refuses(Code::Limit, &too_long(), now),
            Line::More if self.ended => return false,
            Line::More if self.heard.is_empty() => {
                return self.listener()
                    || now.saturating_duration_since(self.since) < SILENT_LONGEST;
            }
            Line::More => {
                self.begun.get_or_insert(now);
                return true;
            }
        }
        self.writes(now)
    }
}

fn too_long() -> String {
    format!("a line is at most {REQUEST_LONGEST} bytes long")
}

fn waits(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

pub struct Speakers {
    run: String,
    speaking: Vec<Speaker>,
    made: Option<Instant>,
}

impl Speakers {
    pub fn new() -> Speakers {
        Speakers {
            run: new_run(),
            speaking: Vec::new(),
            made: None,
        }
    }

    pub fn count(&self) -> usize {
        self.speaking.len()
    }

    fn asking(&self) -> usize {
        self.speaking.len().saturating_sub(self.listening())
    }

    fn listening(&self) -> usize {
        self.speaking
            .iter()
            .filter(|speaker| speaker.watches())
            .count()
    }

    pub fn greet(&mut self, stream: UnixStream, line: &[u8], heard: Vec<u8>, now: Instant) -> bool {
        let mut speaker = Speaker {
            stream,
            heard,
            begun: None,
            since: now,
            ended: false,
            wants: None,
            sent: None,
            changing: None,
            answering: None,
        };
        if self.asking() >= SPEAKING_AT_ONCE {
            self.speaking.retain(|speaker| !speaker.done());
        }
        let taken = match greeting(line, &self.run) {
            Ok(_) if self.asking() >= SPEAKING_AT_ONCE => {
                speaker.refuses(
                    Code::Busy,
                    &format!("{SPEAKING_AT_ONCE} programs are asking already"),
                    now,
                );
                false
            }
            Ok(greeting) => {
                speaker.answers(greeting.into(), false, now);
                true
            }
            Err(refused) => {
                speaker.answers(refused.into(), true, now);
                false
            }
        };
        if speaker.writes(now) && taken {
            self.speaking.push(speaker);
        }
        taken
    }

    pub fn serve(&mut self, now: Instant, mut answer: impl FnMut(Request) -> Said) {
        self.speaking
            .retain(|speaker| !(speaker.watches() && speaker.went()));
        self.speaking
            .retain_mut(|speaker| !speaker.listener() || speaker.turn(now, &mut 0, &mut answer));
        let mut room = LISTENING_AT_ONCE.saturating_sub(self.listening());
        self.speaking
            .retain_mut(|speaker| speaker.listener() || speaker.turn(now, &mut room, &mut answer));
        let rested = self
            .made
            .is_none_or(|made| now.saturating_duration_since(made) >= STATE_EVERY);
        if !rested || !self.speaking.iter().any(|speaker| speaker.wants.is_some()) {
            return;
        }
        self.made = Some(now);
        let line = match answer(Request::State) {
            Said::Told(told) => told,
            Said::Now(_)
            | Said::Tried(_)
            | Said::Later
            | Said::Locking
            | Said::Checking
            | Said::Taking => return,
        };
        if line.len() > ANSWER_LONGEST {
            let why = format!("the state is longer than {ANSWER_LONGEST} bytes");
            self.speaking.retain_mut(|speaker| {
                if speaker.wants.take().is_none() {
                    return true;
                }
                speaker.refuses(Code::Limit, &why, now);
                speaker.writes(now)
            });
            return;
        }
        let line = self.shared(line);
        self.speaking.retain_mut(|speaker| {
            let news = match speaker.wants {
                None => false,
                Some(Want::State | Want::Watch) => true,
                Some(Want::Next) => speaker.sent.as_ref().is_none_or(|sent| differ(sent, &line)),
            };
            if !news {
                return true;
            }
            if speaker.wants.take() != Some(Want::State) {
                speaker.sent = Some(Arc::clone(&line));
            }
            speaker.answers(Arc::clone(&line), false, now);
            speaker.writes(now)
        });
    }

    fn shared(&self, line: String) -> Arc<str> {
        self.speaking
            .iter()
            .filter_map(|speaker| speaker.sent.as_ref())
            .find(|sent| ***sent == *line)
            .map_or_else(|| line.into(), Arc::clone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_is_read_slowly_is_kept_as_long_as_some_of_it_is_taken() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        ours.set_nonblocking(true).unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(&ours, 8_192).unwrap();
        let mut nothing = |_: Request| -> Said { unreachable!() };
        let start = Instant::now();
        let mut speaker = Speaker {
            stream: ours,
            heard: Vec::new(),
            begun: None,
            since: start,
            ended: false,
            wants: None,
            changing: None,
            sent: None,
            answering: None,
        };
        speaker.answers("a".repeat(200_000).into(), false, start);
        assert!(speaker.turn(start, &mut 0, &mut nothing));
        let mut now = start;
        let mut part = vec![0_u8; 20_000];
        for turn in 1..=4 {
            let mut taken = 0;
            while taken < part.len() {
                taken += theirs.read(&mut part[taken..]).unwrap();
                assert!(speaker.turn(now, &mut 0, &mut nothing));
            }
            now += SILENT_LONGEST / 2;
            assert!(speaker.turn(now, &mut 0, &mut nothing), "turn {turn}");
            assert!(speaker.answering.is_some(), "turn {turn}");
        }
        assert!(
            !speaker.turn(now + SILENT_LONGEST, &mut 0, &mut nothing),
            "nothing is read"
        );
    }

    #[test]
    fn those_who_watch_share_equal_states_and_keep_one_each() {
        let mut speakers = Speakers::new();
        let mut now = Instant::now();
        let mut watching = Vec::new();
        for _ in 0..2 {
            let (ours, theirs) = UnixStream::pair().unwrap();
            ours.set_nonblocking(true).unwrap();
            assert!(speakers.greet(ours, b"bach-control 1", b"watch\n".to_vec(), now));
            watching.push(theirs);
        }
        let mut turn = |speakers: &mut Speakers, state: &str| {
            now += STATE_EVERY;
            speakers.serve(now, |_| Said::Told(state.to_string()));
            let sent = |at: usize| speakers.speaking[at].sent.clone().unwrap();
            (sent(0), sent(1))
        };
        turn(&mut speakers, "a\n");
        let (quick, slow) = turn(&mut speakers, "a\n");
        assert!(Arc::ptr_eq(&quick, &slow));
        for state in ["b\n", "a\n"] {
            watching[0].write_all(b"next\n").unwrap();
            let (quick, now_slow) = turn(&mut speakers, state);
            assert_eq!(*quick, *state);
            assert!(Arc::ptr_eq(&slow, &now_slow));
        }
        let (quick, slow) = turn(&mut speakers, "c\n");
        assert!(Arc::ptr_eq(&quick, &slow), "the state came back");
    }

    #[test]
    fn a_listener_that_does_not_read_costs_one_line_and_then_hears_the_latest() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        ours.set_nonblocking(true).unwrap();
        theirs.set_nonblocking(true).unwrap();
        rustix::net::sockopt::set_socket_send_buffer_size(&ours, 8_192).unwrap();
        let mut speakers = Speakers::new();
        let mut now = Instant::now();
        assert!(speakers.greet(ours, b"bach-control 1", b"watch\nnext\n".to_vec(), now));
        let states = ["a", "b"].map(|state| format!("{}\n", state.repeat(200_000)));
        let mut made = 0;
        for turn in 0..1_000 {
            now += STATE_EVERY;
            speakers.serve(now, |_| {
                made += 1;
                Said::Told(states[turn % 2].clone())
            });
            assert_eq!(speakers.count(), 1);
            if made == 1 {
                assert!(speakers.speaking[0].answering.is_some(), "turn {turn}");
            }
        }
        assert_eq!(made, 1, "no state is made for a program that does not read");
        let first = speakers.speaking[0].sent.clone().unwrap();
        let latest = states.iter().find(|state| ***state != *first).unwrap();
        let mut read = Vec::new();
        let mut part = vec![0_u8; 20_000];
        for _ in 0..1_000 {
            match theirs.read(&mut part) {
                Ok(some) => read.extend_from_slice(&part[..some]),
                Err(error) => assert!(waits(&error), "{error}"),
            }
            now += STATE_EVERY;
            speakers.serve(now, |_| Said::Told(latest.clone()));
        }
        let read = String::from_utf8(read).unwrap();
        let (_, lines) = read.split_once('\n').unwrap();
        assert!(lines == format!("{first}{latest}"), "{}", lines.len());
    }
}

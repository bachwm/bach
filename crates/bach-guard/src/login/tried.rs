use std::ffi::CString;
use std::io::{self, Error, ErrorKind, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use bach_secret::Secret;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::{Errno, read};
use rustix::process::{DumpableBehavior, geteuid, set_dumpable_behavior};
use rustix::termios::isatty;

use super::front::{Front, Typed};
use super::rules::Kind;
use super::text::Console;
use crate::answer::{TEXTS, shown};
use crate::check::pam_says;
use crate::pam::{self, Answers, Entry};
use crate::service::{FOLDERS, ROOT, checks_by_itself};

pub const SERVICE: &str = "bach-login";
pub const NEXT: &str = "bach-login.new";
const NOT_LET_IN: u8 = 1;
const NOT_TRIED: u8 = 2;
const MOST_QUESTIONS: usize = 16;
const LONGEST_WAIT: Duration = Duration::from_secs(300);
const GIVES_UP: [u8; 2] = [0x03, 0x04];
const THE_USUAL: &str = "Password:";

pub fn once(name: &str, service: &str) -> ExitCode {
    let (input, mut output, mut errors) = (io::stdin(), io::stdout(), io::stderr());
    let is_seen = isatty(&output) || isatty(&errors);
    let output: &mut dyn Write = if isatty(&output) {
        &mut output
    } else {
        &mut errors
    };
    let mut person = AtTheTerminal::new(name, input.as_fd(), output);
    let (code, why) = match entry(name, service, is_seen, &mut person) {
        Ok(entry) => judged(entry, name, service, person.gave_up),
        Err(why) => (NOT_TRIED, why),
    };
    if !why.is_empty() {
        let _ = writeln!(io::stderr(), "{why}");
    }
    ExitCode::from(code)
}

fn entry<F: AsFd>(
    name: &str,
    service: &str,
    is_seen: bool,
    person: &mut AtTheTerminal<'_, F>,
) -> Result<Entry, String> {
    if !isatty(&person.input) || !is_seen {
        return Err("a password is asked for only at a terminal".to_string());
    }
    if geteuid().as_raw() != ROOT {
        return Err("only root can try the login of somebody".to_string());
    }
    set_dumpable_behavior(DumpableBehavior::NotDumpable)
        .map_err(|e| format!("others could read the password: {e}"))?;
    checks_by_itself(&FOLDERS.map(Path::new), service, ROOT)?;
    let nobody = || format!("this computer knows nobody called {}", shown(name));
    let user = CString::new(name).map_err(|_| nobody())?;
    pam::number_of(&user).ok_or_else(nobody)?;
    let service = CString::new(service).map_err(|e| e.to_string())?;
    Ok(pam::lets_in(&service, &user, person))
}

fn judged(entry: Entry, name: &str, service: &str, gave_up: Option<&str>) -> (u8, String) {
    let name = shown(name);
    match (entry, gave_up) {
        (_, Some(why)) => (NOT_TRIED, why.to_string()),
        (Entry::Open, None) => (0, String::new()),
        (Entry::Wrong, None) => (NOT_LET_IN, "That was not right.".to_string()),
        (Entry::NeedsANewPassword, None) => (
            NOT_LET_IN,
            format!("The password is right, but {name} has to change it first, with `passwd`."),
        ),
        (Entry::NotAllowed(why), None) => (
            NOT_LET_IN,
            format!(
                "The password is right, but {name} may not log in here: {}",
                shown(&why)
            ),
        ),
        (Entry::OpenUnasked, None) => (
            NOT_TRIED,
            format!(
                "the PAM service `{service}` let {name} in without asking for a password, so none could be tried"
            ),
        ),
        (Entry::Trouble(why), None) => (NOT_TRIED, pam_says(&shown(&why))),
    }
}

struct AtTheTerminal<'a, F: AsFd> {
    name: String,
    input: F,
    output: &'a mut dyn Write,
    texts: usize,
    questions: usize,
    until: Instant,
    gave_up: Option<&'static str>,
}

impl<'a, F: AsFd> AtTheTerminal<'a, F> {
    fn new(name: &str, input: F, output: &'a mut dyn Write) -> AtTheTerminal<'a, F> {
        AtTheTerminal {
            name: shown(name),
            input,
            output,
            texts: 0,
            questions: 0,
            until: Instant::now() + LONGEST_WAIT,
            gave_up: None,
        }
    }

    fn shows(&mut self, text: &str) -> io::Result<()> {
        self.output.write_all(text.as_bytes())?;
        self.output.flush()
    }

    fn asks(&mut self, question: &str, kind: Kind) -> io::Result<Secret> {
        let question = match shown(question) {
            usual if usual == THE_USUAL => {
                format!("Password of {}, to try it with Bach's login:", self.name)
            }
            other => other,
        };
        let input = self.input.as_fd().try_clone_to_owned()?;
        let console = Console::borrowed(&input)?;
        let mut front = Front::new();
        front.asks(kind);
        self.shows(&format!("{question} "))?;
        let answer = loop {
            let byte = self.key(&console)?;
            if GIVES_UP.contains(&byte) {
                break Err(ErrorKind::Interrupted.into());
            }
            let output = &mut self.output;
            let typed = front.takes(byte, &mut |text| {
                let _ = output.write_all(text.as_bytes());
            });
            self.output.flush()?;
            match typed {
                Typed::Nothing => {}
                Typed::Entry => match front.gives() {
                    nothing if kind == Kind::Secret && nothing.bytes().is_empty() => {
                        self.shows(&format!("\n{question} "))?;
                    }
                    answer => break Ok(answer),
                },
                Typed::TooLong => {
                    self.shows(&format!(
                        "\nThat was too long. Nothing of it counts.\n{question} "
                    ))?;
                }
            }
        };
        self.shows("\n")?;
        answer
    }

    fn key(&self, console: &Console<impl AsFd + Copy>) -> io::Result<u8> {
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            let limit = Timespec::try_from(left).map_err(Error::other)?;
            let mut polled = [PollFd::new(&console.input, PollFlags::IN)];
            match poll(&mut polled, Some(&limit)) {
                Ok(0) | Err(Errno::INTR) => continue,
                Ok(_) => {}
                Err(error) => return Err(error.into()),
            }
            let mut byte = [0];
            match read(console.input, &mut byte[..]) {
                Ok(1) => return Ok(byte[0]),
                Ok(_) => return Err(Error::other("the terminal is gone")),
                Err(Errno::INTR | Errno::AGAIN) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl<F: AsFd> Answers for AtTheTerminal<'_, F> {
    fn hears(&mut self, text: &str) {
        let text = shown(text);
        if self.texts < TEXTS && !text.is_empty() {
            self.texts += 1;
            let _ = self.shows(&format!("{text}\n"));
        }
    }

    fn answers(&mut self, question: &str, is_hidden: bool) -> Option<Secret> {
        if self.gave_up.is_some() {
            return None;
        }
        self.questions += 1;
        if self.questions > MOST_QUESTIONS {
            self.gave_up = Some("PAM asks without an end");
            return None;
        }
        let kind = if is_hidden { Kind::Secret } else { Kind::Open };
        match self.asks(question, kind) {
            Ok(answer) => Some(answer),
            Err(error) => {
                self.gave_up = Some(match error.kind() {
                    ErrorKind::Interrupted => "nothing was tried",
                    ErrorKind::TimedOut => "nobody answered for five minutes",
                    _ => "the terminal cannot be read",
                });
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::OwnedFd;
    use std::thread::spawn;

    use rustix::termios::{
        InputModes, LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr,
    };

    use super::super::text::tests::console;
    use super::*;

    fn modes(console: &OwnedFd) -> Termios {
        tcgetattr(console).expect("its modes")
    }

    fn seen_until(keys: &mut File, text: &str) -> String {
        let mut seen = String::new();
        let mut bytes = [0; 512];
        while !seen.contains(text) {
            let read = keys.read(&mut bytes).expect("the screen");
            assert!(read > 0, "{seen}");
            seen.push_str(&String::from_utf8_lossy(&bytes[..read]));
        }
        seen
    }

    type Answered = (Option<Vec<u8>>, Option<&'static str>, String, String);

    fn answered(question: &'static str, is_hidden: bool, keys: &'static str) -> Answered {
        answered_at(|_| {}, question, is_hidden, keys)
    }

    fn answered_at(
        settings: impl Fn(&mut Termios),
        question: &'static str,
        is_hidden: bool,
        keys: &'static str,
    ) -> Answered {
        let (ours, console) = console();
        let mut own = modes(&console);
        settings(&mut own);
        tcsetattr(&console, OptionalActions::Now, &own).expect("set");
        let before = format!("{:?}", modes(&console));
        let mut ours = File::from(ours);
        let input = console.try_clone().expect("a copy");
        let asked = spawn(move || {
            let mut output = File::from(input.try_clone().expect("a copy"));
            let mut person = AtTheTerminal::new("kim", &input, &mut output);
            let answer = person.answers(question, is_hidden);
            let answer = answer.map(|answer| answer.bytes().to_vec());
            let gave_up = person.gave_up;
            person.hears("the end");
            (answer, gave_up)
        });
        let prompt = seen_until(&mut ours, ": ");
        let quiet = modes(&console).local_modes;
        assert!(!quiet.intersects(LocalModes::ECHO | LocalModes::ECHONL | LocalModes::ICANON));
        ours.write_all(keys.as_bytes()).expect("typed");
        let shown = seen_until(&mut ours, "the end");
        let (answer, gave_up) = asked.join().expect("no panic");
        assert_eq!(format!("{:?}", modes(&console)), before, "{keys:?}");
        (answer, gave_up, prompt, shown)
    }

    #[test]
    fn a_password_is_asked_for_by_name_and_never_shown() {
        let (answer, gave_up, prompt, shown) = answered("Password: ", true, "häse\u{7f}n\r");
        assert_eq!(answer.as_deref(), Some("häsn".as_bytes()));
        assert_eq!(gave_up, None);
        assert!(prompt.ends_with("Password of kim, to try it with Bach's login: "));
        assert!(
            !shown.contains('h') || shown.starts_with("\r\nthe end"),
            "{shown}"
        );
    }

    #[test]
    fn another_question_is_asked_in_its_own_words_and_shown_when_it_is_open() {
        let (answer, _, prompt, shown) = answered("Your\u{1b}[2J code: ", false, "77\r");
        assert_eq!(answer.as_deref(), Some(&b"77"[..]));
        assert!(
            !prompt.contains('\u{1b}') && prompt.contains("code: "),
            "{prompt}"
        );
        assert!(shown.starts_with("77"), "{shown}");
    }

    #[test]
    fn the_terminal_is_as_before_when_somebody_gives_up() {
        for keys in ["\u{3}", "wor\u{3}", "wor\u{4}"] {
            let (answer, gave_up, _, shown) = answered("Password: ", true, keys);
            assert_eq!((answer, gave_up), (None, Some("nothing was tried")));
            assert!(!shown.contains("wor"), "{shown}");
        }
    }

    #[test]
    fn a_terminal_that_goes_away_or_an_endless_question_is_no_answer() {
        let (ours, console) = console();
        let mut output = Vec::new();
        let mut person = AtTheTerminal::new("kim", &console, &mut output);
        drop(ours);
        assert!(person.answers("Password: ", true).is_none());
        assert_eq!(person.gave_up, Some("the terminal cannot be read"));
        (person.questions, person.gave_up) = (MOST_QUESTIONS, None);
        assert!(person.answers("Password: ", true).is_none());
        assert_eq!(person.gave_up, Some("PAM asks without an end"));
    }

    #[test]
    fn nobody_waits_for_an_answer_for_ever() {
        let (_ours, console) = console();
        let mut output = Vec::new();
        let mut person = AtTheTerminal::new("kim", &console, &mut output);
        person.until = Instant::now() + Duration::from_millis(20);
        assert!(person.answers("Password: ", true).is_none());
        assert_eq!(person.gave_up, Some("nobody answered for five minutes"));
        assert!(modes(&console).local_modes.contains(LocalModes::ECHO));
    }

    #[test]
    fn enter_alone_is_no_password_but_an_answer_to_an_open_question() {
        let (answer, gave_up, _, shown) = answered("Password: ", true, "\r\rword\r");
        assert_eq!((answer.as_deref(), gave_up), (Some(&b"word"[..]), None));
        assert_eq!(shown.matches("Password of kim").count(), 2, "{shown}");
        let (answer, gave_up, _, _) = answered("Your code: ", true, "\r\u{3}");
        assert_eq!((answer, gave_up), (None, Some("nothing was tried")));
        let (answer, gave_up, _, _) = answered("Your floor: ", false, "\r");
        assert_eq!((answer.as_deref(), gave_up), (Some(&b""[..]), None));
    }

    #[test]
    fn whoever_gave_up_is_asked_nothing_more() {
        let (_ours, console) = console();
        let mut output = Vec::new();
        let mut person = AtTheTerminal::new("kim", &console, &mut output);
        person.gave_up = Some("nothing was tried");
        assert!(person.answers("Your code: ", false).is_none());
        assert_eq!(person.gave_up, Some("nothing was tried"));
        assert!(output.is_empty());
    }

    #[test]
    fn a_terminal_with_settings_of_its_own_gets_exactly_these_back() {
        let own = |modes: &mut Termios| {
            modes.local_modes -= LocalModes::ECHO | LocalModes::ICANON;
            modes.local_modes |= LocalModes::ECHONL;
            modes.input_modes |= InputModes::ISTRIP | InputModes::BRKINT;
            modes.special_codes[SpecialCodeIndex::VMIN] = 0;
            modes.special_codes[SpecialCodeIndex::VTIME] = 7;
        };
        for (keys, answer) in [("word\r", Some(&b"word"[..])), ("wor\u{3}", None)] {
            let (given, ..) = answered_at(own, "Password: ", true, keys);
            assert_eq!(given.as_deref(), answer);
        }
    }

    #[test]
    fn only_an_open_login_is_a_yes() {
        let why = || "why\u{7}".to_string();
        assert_eq!(
            judged(Entry::Open, "kim", SERVICE, None),
            (0, String::new())
        );
        for (entry, code) in [
            (Entry::Wrong, NOT_LET_IN),
            (Entry::NeedsANewPassword, NOT_LET_IN),
            (Entry::NotAllowed(why()), NOT_LET_IN),
            (Entry::OpenUnasked, NOT_TRIED),
            (Entry::Trouble(why()), NOT_TRIED),
        ] {
            let (told, text) = judged(entry, "kim", SERVICE, None);
            assert_eq!(told, code, "{text}");
            assert!(!text.is_empty() && !text.contains('\u{7}'), "{text}");
        }
        for entry in [Entry::Open, Entry::Wrong, Entry::NotAllowed(why())] {
            let told = judged(entry, "kim", SERVICE, Some("nothing was tried"));
            assert_eq!(told, (NOT_TRIED, "nothing was tried".to_string()));
        }
    }
}
